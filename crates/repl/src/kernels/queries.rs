use super::Kernel;
use futures::{
    FutureExt as _,
    channel::{mpsc, oneshot},
};
use gpui::{App, Task};
use jupyter_protocol::{
    Channel, CompleteReply, CompleteRequest, ExecutionState, InspectReply, InspectRequest,
    JupyterMessage, JupyterMessageContent, ReplyStatus,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const QUERY_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(crate) struct KernelQueries {
    completions: RefCell<QueryQueue<CompleteReply>>,
    inspections: RefCell<QueryQueue<InspectReply>>,
}

impl KernelQueries {
    pub(crate) fn complete(
        &self,
        kernel: &Kernel,
        code: String,
        cursor_pos: usize,
        cx: &App,
    ) -> Task<Option<CompleteReply>> {
        self.completions
            .borrow_mut()
            .request(kernel, CompleteRequest { code, cursor_pos }, cx)
    }

    pub(crate) fn inspect(
        &self,
        kernel: &Kernel,
        code: String,
        cursor_pos: usize,
        cx: &App,
    ) -> Task<Option<InspectReply>> {
        self.inspections.borrow_mut().request(
            kernel,
            InspectRequest {
                code,
                cursor_pos,
                detail_level: Some(0),
            },
            cx,
        )
    }

    pub(crate) fn clear(&self) {
        self.completions.take();
        self.inspections.take();
    }

    pub(crate) fn route(&self, message: &JupyterMessage) -> bool {
        let Some(parent) = &message.parent_header else {
            return false;
        };
        match &message.content {
            JupyterMessageContent::CompleteReply(reply) => self.completions.borrow().resolve(
                &parent.msg_id,
                (reply.status == ReplyStatus::Ok).then_some(reply),
            ),
            JupyterMessageContent::InspectReply(reply) => self.inspections.borrow().resolve(
                &parent.msg_id,
                (reply.status == ReplyStatus::Ok && reply.found).then_some(reply),
            ),
            // Busy/idle are sent on IOPub, independently of the shell reply. Even
            // after a timeout or a kernel change they must not affect execution.
            _ => {
                return matches!(
                    parent.msg_type.as_str(),
                    "complete_request" | "inspect_request"
                );
            }
        }
        true
    }
}

// Dropping a completion task cannot cancel a request already sent to Jupyter.
// Keep a single request in flight per kind, retaining only the newest input
// while the kernel is working so an execution never queues behind every key.
#[derive(Default)]
struct QueryQueue<T> {
    worker: Option<Task<()>>,
    current: Rc<RefCell<Option<(String, oneshot::Sender<T>)>>>,
    next: Rc<RefCell<Option<(JupyterMessage, oneshot::Sender<T>)>>>,
}

impl<T: Clone + 'static> QueryQueue<T> {
    fn request(
        &mut self,
        kernel: &Kernel,
        request: impl Into<JupyterMessage>,
        cx: &App,
    ) -> Task<Option<T>> {
        let Kernel::RunningKernel(kernel) = kernel else {
            return Task::ready(None);
        };
        if !matches!(kernel.execution_state(), ExecutionState::Idle) {
            return Task::ready(None);
        }
        self.enqueue(kernel.request_tx(), request.into(), cx)
    }

    fn enqueue(
        &mut self,
        mut requests: mpsc::Sender<JupyterMessage>,
        message: JupyterMessage,
        cx: &App,
    ) -> Task<Option<T>> {
        let (result, receiver) = oneshot::channel();
        self.next.replace(Some((message, result)));
        if self.worker.as_ref().is_none_or(Task::is_ready) {
            let current = self.current.clone();
            let next = self.next.clone();
            self.worker = Some(cx.spawn(async move |cx| {
                while let Some((message, result)) = next.take() {
                    if result.is_canceled() {
                        continue;
                    }
                    let id = message.header.msg_id.clone();
                    if let Err(error) = requests.try_send(message.with_channel(Channel::Shell)) {
                        log::debug!("Cannot send kernel query: {error}");
                        continue;
                    }
                    let (sender, response) = oneshot::channel();
                    current.replace(Some((id, sender)));
                    let response = futures::select_biased! {
                        reply = response.fuse() => reply.ok(),
                        _ = cx.background_executor().timer(QUERY_TIMEOUT).fuse() => None,
                    };
                    current.take();
                    if next.borrow().is_none()
                        && let Some(response) = response
                    {
                        // The editor may have closed the menu in the meantime.
                        result.send(response).ok();
                    }
                }
            }));
        }
        cx.spawn(async move |_| receiver.await.ok())
    }

    fn resolve(&self, parent_id: &str, reply: Option<&T>) {
        let mut current = self.current.borrow_mut();
        if current.as_ref().is_some_and(|(id, _)| id == parent_id)
            && let Some((_, sender)) = current.take()
            && let Some(reply) = reply
        {
            sender.send(reply.clone()).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use jupyter_protocol::{ExecuteRequest, Status};

    fn enqueue(
        queries: &KernelQueries,
        sender: &mpsc::Sender<JupyterMessage>,
        code: &str,
        cx: &TestAppContext,
    ) -> Task<Option<CompleteReply>> {
        let request = CompleteRequest {
            code: code.into(),
            cursor_pos: code.chars().count(),
        };
        cx.update(|cx| {
            queries
                .completions
                .borrow_mut()
                .enqueue(sender.clone(), request.into(), cx)
        })
    }

    #[gpui::test]
    async fn queries_do_not_change_execution_status_and_match_only_their_parent(
        cx: &mut TestAppContext,
    ) {
        let queries = KernelQueries::default();
        let (sender, mut messages) = mpsc::channel(4);
        let completing = enqueue(&queries, &sender, "values.", cx);
        let inspecting = cx.update(|cx| {
            queries.inspections.borrow_mut().enqueue(
                sender.clone(),
                InspectRequest::default().into(),
                cx,
            )
        });
        cx.run_until_parked();
        for _ in 0..2 {
            let request = messages.try_recv().expect("a shell request");
            assert!(matches!(request.channel, Some(Channel::Shell)));
            assert!(queries.route(&Status::busy().as_child_of(&request)));
            match &request.content {
                JupyterMessageContent::CompleteRequest(_) => {
                    let unrelated = CompleteRequest::default().into();
                    queries.route(&CompleteReply::default().as_child_of(&unrelated));
                    let reply = CompleteReply {
                        matches: vec!["append".into()],
                        ..Default::default()
                    };
                    assert!(queries.route(&reply.as_child_of(&request)));
                }
                JupyterMessageContent::InspectRequest(_) => {
                    let reply = InspectReply {
                        found: true,
                        ..Default::default()
                    };
                    assert!(queries.route(&reply.as_child_of(&request)));
                }
                _ => panic!("unexpected request"),
            }
            assert!(queries.route(&Status::idle().as_child_of(&request)));
        }
        assert_eq!(completing.await.expect("matched reply").matches, ["append"]);
        assert!(inspecting.await.is_some());
        let executing = ExecuteRequest::default().into();
        assert!(!queries.route(&Status::busy().as_child_of(&executing)));
    }

    #[gpui::test]
    async fn queries_coalesce_bursts_and_cancel_on_kernel_change(cx: &mut TestAppContext) {
        let queries = KernelQueries::default();
        let (sender, mut messages) = mpsc::channel(4);
        let first = enqueue(&queries, &sender, "values.", cx);
        cx.run_until_parked();
        let request = messages.try_recv().expect("first request");
        let middle = enqueue(&queries, &sender, "values.a", cx);
        let last = enqueue(&queries, &sender, "values.ap", cx);
        cx.run_until_parked();
        assert!(messages.try_recv().is_err());
        queries.route(&CompleteReply::default().as_child_of(&request));
        cx.run_until_parked();
        assert!(first.await.is_none());
        assert!(middle.await.is_none());
        let request = messages.try_recv().expect("only the latest input");
        assert!(matches!(
            &request.content,
            JupyterMessageContent::CompleteRequest(content) if content.code == "values.ap"
        ));
        queries.clear();
        queries.route(&CompleteReply::default().as_child_of(&request));
        assert!(last.await.is_none());
    }

    #[gpui::test]
    async fn timeout_releases_queue_and_error_replies_have_no_candidates(cx: &mut TestAppContext) {
        let queries = KernelQueries::default();
        let (sender, mut messages) = mpsc::channel(4);
        let pending = enqueue(&queries, &sender, "values.", cx);
        cx.run_until_parked();
        let timed_out = messages.try_recv().expect("first request");
        cx.executor().advance_clock(QUERY_TIMEOUT);
        assert!(pending.await.is_none());
        let second = enqueue(&queries, &sender, "values.a", cx);
        cx.run_until_parked();
        let request = messages.try_recv().expect("retried request");
        queries.route(&CompleteReply::default().as_child_of(&timed_out));
        let error = CompleteReply {
            status: ReplyStatus::Error,
            ..Default::default()
        };
        queries.route(&error.as_child_of(&request));
        assert!(second.await.is_none());
        assert!(
            cx.update(|cx| queries.complete(&Kernel::Shutdown, "x".into(), 1, cx))
                .await
                .is_none()
        );
    }
}
