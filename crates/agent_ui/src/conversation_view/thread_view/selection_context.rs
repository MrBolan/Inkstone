use super::ThreadView;
use crate::message_editor::MessageEditor;
use agent_client_protocol::v2::schema as acp;
use editor::{Editor, EditorEvent};
use gpui::{Entity, EntityId, Subscription};
use language::Buffer;
use repl::notebook::NotebookEditor;
use std::ops::Range;
use text::{Point, ToPoint};
use ui::{Tooltip, prelude::*};
use workspace::Workspace;

#[derive(Default)]
pub(super) struct SelectionContext {
    shown: Option<Selection>,
    dismissed: Option<Selection>,
    observers: Vec<Subscription>,
}

impl SelectionContext {
    fn preview(&mut self, current: Option<Selection>) -> Option<&Selection> {
        if self.dismissed != current {
            self.dismissed = None;
        }
        self.shown = current.filter(|selection| Some(selection) != self.dismissed.as_ref());
        self.shown.as_ref()
    }

    fn dismiss(&mut self) {
        self.dismissed = self.shown.take();
    }
}

#[derive(Clone, PartialEq)]
struct Selection {
    editor: EntityId,
    version: clock::Global,
    path: String,
    cell: Option<(usize, String)>,
    range: Range<Point>,
}

impl Selection {
    fn current(workspace: &Workspace, cx: &App) -> Option<(Self, Entity<Buffer>)> {
        let item = workspace.active_item(cx)?;
        let (editor, cell) = if let Some(notebook) = item.downcast::<NotebookEditor>() {
            let cell = notebook.read(cx).active_cell_editor(cx)?;
            (cell.editor, Some((cell.number, cell.id)))
        } else {
            (item.downcast::<Editor>()?, None)
        };

        let source = editor.read(cx);
        // A drag is still changing. Only quote a settled, unambiguous selection.
        if source.selections.pending_anchor().is_some() {
            return None;
        }
        let [selection] = source.selections.disjoint_anchors() else {
            return None;
        };
        let multi_buffer = source.buffer().read(cx);
        let buffer = multi_buffer.as_singleton()?;
        let snapshot = multi_buffer.snapshot(cx);
        let (start, text) = snapshot.anchor_to_buffer_anchor(selection.start)?;
        let (end, _) = snapshot.anchor_to_buffer_anchor(selection.end)?;
        let range = start.to_point(text)..end.to_point(text);
        if range.is_empty() || buffer.read(cx).file().is_some_and(|file| file.is_private()) {
            return None;
        }

        let project_path = item.project_path(cx)?;
        let project = workspace.project().read(cx);
        let worktree = project.worktree_for_id(project_path.worktree_id, cx)?;
        let worktree = worktree.read(cx);
        if worktree
            .as_local()
            .is_some_and(|local| local.is_path_private(&project_path.path))
            || worktree
                .entry_for_path(&project_path.path)
                .is_some_and(|entry| entry.is_private)
        {
            return None;
        }
        let path = project.short_full_path_for_project_path(&project_path, cx)?;
        let path = if path.is_empty() {
            worktree.root_name_str().to_owned()
        } else {
            path
        };
        Some((
            Self {
                editor: editor.entity_id(),
                version: text.version().clone(),
                path,
                cell,
                range,
            },
            buffer,
        ))
    }

    fn location(&self) -> String {
        let start = self.range.start.row + 1;
        // The end is exclusive. A selection ending at column zero excludes that line.
        let end = self.range.end.row + u32::from(self.range.end.column != 0);
        let lines = if start == end {
            format!("L{start}")
        } else {
            format!("L{start}–{end}")
        };
        match &self.cell {
            Some((number, id)) => format!("Cell {number} · {lines} · ID {id}"),
            None => lines,
        }
    }

    fn content(&self, buffer: &Buffer) -> acp::ContentBlock {
        let mut content = format!(
            "\n\nEditor selection in {:?} · {}:\n",
            self.path,
            self.location()
        );
        content.extend(buffer.snapshot().text_for_range(self.range.clone()));
        acp::ContentBlock::Text(acp::TextContent::new(content))
    }
}

impl ThreadView {
    fn is_codex_thread(&self) -> bool {
        matches!(
            self.agent_id.as_ref(),
            agent_servers::CODEX_ID | "codex" | "Codex" | "Codex CLI"
        )
    }

    // The dock is cached separately from the center pane. Invalidate it on
    // source changes even if the user never focuses the composer.
    fn observe_selection_source(&mut self, cx: &mut Context<Self>) {
        if !self.is_codex_thread() || !self.selection_context.observers.is_empty() {
            return;
        }
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let observers = &mut self.selection_context.observers;
        observers.push(cx.subscribe(&workspace, |this, _, event, cx| {
            if matches!(
                event,
                workspace::Event::ActiveItemChanged | workspace::Event::ItemRemoved { .. }
            ) {
                this.selection_context.observers.clear();
                cx.notify();
            }
        }));
        let Some(item) = workspace.read(cx).active_item(cx) else {
            return;
        };
        let editor = if let Some(notebook) = item.downcast::<NotebookEditor>() {
            observers.push(cx.observe(&notebook, |this, _, cx| {
                this.selection_context.observers.clear();
                cx.notify();
            }));
            notebook
                .read(cx)
                .active_cell_editor(cx)
                .map(|cell| cell.editor)
        } else {
            item.downcast::<Editor>()
        };
        if let Some(editor) = editor {
            observers.push(cx.subscribe(&editor, |_, _, event, cx| {
                if matches!(
                    event,
                    EditorEvent::SelectionsChanged { .. }
                        | EditorEvent::BufferEdited
                        | EditorEvent::FileHandleChanged
                ) {
                    cx.notify();
                }
            }));
        }
    }

    fn current_selection(&self, cx: &App) -> Option<(Selection, Entity<Buffer>)> {
        if !self.is_codex_thread() {
            return None;
        }
        let workspace = self.workspace.upgrade()?;
        Selection::current(workspace.read(cx), cx)
    }

    pub(super) fn selection_for_send(
        &self,
        composer: &Entity<MessageEditor>,
        cx: &App,
    ) -> Option<acp::ContentBlock> {
        // History edits, queued prompts and automatic submissions must never pick up
        // context the user did not see in this composer.
        let shown = self.selection_context.shown.as_ref()?;
        if composer != &self.message_editor || !composer.read(cx).allows_auto_selection(cx) {
            return None;
        }
        let (current, buffer) = self.current_selection(cx)?;
        (shown == &current).then(|| current.content(buffer.read(cx)))
    }

    pub(super) fn render_selection_context(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.observe_selection_source(cx);
        let current = self.current_selection(cx).map(|(selection, _)| selection);
        if current.is_some() && !self.message_editor.read(cx).allows_auto_selection(cx) {
            self.selection_context.shown = None;
            return None;
        }
        let selection = self.selection_context.preview(current)?;
        let label = format!("{} · {}", selection.path, selection.location());
        Some(
            h_flex()
                .w_full()
                .min_w_0()
                .mb_1()
                .gap_1()
                .px_1()
                .rounded_sm()
                .bg(cx.theme().colors().element_background)
                .child(
                    Icon::new(IconName::Reader)
                        .size(IconSize::Small)
                        .color(Color::Muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Label::new(label.clone()).size(LabelSize::Small).truncate()),
                )
                .child(
                    IconButton::new("dismiss-editor-selection", IconName::Close)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text("Remove selection from prompt"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selection_context.dismiss();
                            cx.stop_propagation();
                            cx.notify();
                        })),
                )
                .id("editor-selection")
                .tooltip(Tooltip::text(label))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    async fn test_codex_selection_dismissal_and_cell_content(cx: &mut TestAppContext) {
        use project::{Project, ProjectItem};
        use repl::notebook::NotebookItem;
        use serde_json::json;
        use util::path;

        crate::conversation_view::tests::init_test(cx);
        let fs = fs::FakeFs::new(cx.executor());
        let contents = json!({
            "metadata": {}, "nbformat": 4, "nbformat_minor": 5,
            "cells": [
                {"cell_type": "markdown", "id": "note", "metadata": {}, "source": ["not selected"]},
                {"cell_type": "code", "id": "source-id", "metadata": {}, "outputs": [],
                 "execution_count": null, "source": ["before\nx = 42\nprint(x)\nafter"]}
            ]
        });
        fs.insert_tree(path!("/dir"), json!({"data.ipynb": contents.to_string()}))
            .await;
        let path = std::path::Path::new(path!("/dir/data.ipynb"));
        let project = Project::test(fs.clone(), [path], cx).await;
        let item = cx
            .update(|cx| {
                repl::init(fs, cx);
                let path = project
                    .read(cx)
                    .project_path_for_absolute_path(path, cx)
                    .expect("project path");
                NotebookItem::try_open(&project, &path, cx).expect("Notebook handler")
            })
            .await
            .expect("open notebook");
        // Keep the animated kernel indicator out of the deterministic event loop.
        let cx = cx.add_empty_window();
        cx.executor().allow_parking();
        let workspace =
            cx.new_window_entity(|window, cx| Workspace::test_new(project.clone(), window, cx));
        let notebook =
            cx.new_window_entity(|window, cx| NotebookEditor::new(project, item, window, cx));
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.add_item_to_active_pane(Box::new(notebook.clone()), None, true, window, cx);
        });
        let editor = notebook.update_in(cx, |notebook, window, cx| {
            notebook.set_selected_index(1, false, window, cx);
            notebook.active_cell_editor(cx).expect("second cell").editor
        });
        editor.update_in(cx, |editor, window, cx| {
            editor.change_selections(Default::default(), window, cx, |selections| {
                selections.select_ranges([Point::new(1, 0)..Point::new(2, 8)]);
            });
        });
        let (selection, buffer) = workspace
            .read_with(cx, Selection::current)
            .expect("active selection");
        let mut state = SelectionContext::default();
        let shown = state
            .preview(Some(selection.clone()))
            .expect("visible selection");
        assert_eq!(
            buffer.read_with(cx, |buffer, _| shown.content(buffer)),
            acp::ContentBlock::from(
                "\n\nEditor selection in \"data.ipynb\" · Cell 2 · L2–3 · ID source-id:\nx = 42\nprint(x)"
            )
        );
        state.dismiss();
        assert!(state.shown.is_none());
        assert!(state.preview(Some(selection.clone())).is_none());
        editor.update_in(cx, |editor, window, cx| {
            editor.change_selections(Default::default(), window, cx, |selections| {
                selections.select_ranges([Point::new(1, 4)..Point::new(1, 6)]);
            });
        });
        let (changed, _) = workspace
            .read_with(cx, Selection::current)
            .expect("new selection");
        assert_eq!(
            state.preview(Some(changed)).expect("new range").location(),
            "Cell 2 · L2 · ID source-id"
        );
        notebook.update_in(cx, |notebook, window, cx| {
            notebook.set_selected_index(0, false, window, cx);
        });
        assert!(workspace.read_with(cx, Selection::current).is_none());
    }
}
