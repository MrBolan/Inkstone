use std::{rc::Rc, time::Duration};

use anyhow::Result;
use editor::{CompletionContext, CompletionProvider, Editor};
use gpui::{App, Context, Entity, Task, WeakEntity, Window};
use jupyter_protocol::{CompleteReply, MediaType};
use language::{Anchor, Buffer, CodeLabel, TextBufferSnapshot, ToOffset};
use project::{
    Completion, CompletionDisplayOptions, CompletionResponse, CompletionSource,
    lsp_command::SignatureHelp, lsp_store::CompletionDocumentation,
};

use super::NotebookEditor;

struct RuntimeCompletion {
    notebook: WeakEntity<NotebookEditor>,
}

impl NotebookEditor {
    pub(super) fn invalidate_runtime_completion(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kernel_queries.clear();
        if let Some(cell) = self.active_cell_editor(cx) {
            cell.editor.update(cx, |editor, cx| {
                editor.invalidate_completion_context(window, cx);
            });
        }
    }

    pub(super) fn attach_runtime_completion(editor: &Entity<Editor>, cx: &mut Context<Self>) {
        let notebook = cx.weak_entity();
        editor.update(cx, |editor, _| {
            editor.set_completion_provider(Some(Rc::new(RuntimeCompletion { notebook })));
            editor.set_show_completions_on_input(Some(true));
            // Buffer words include definitions which have never been executed.
            editor.disable_word_completions();
        });
    }
}

impl CompletionProvider for RuntimeCompletion {
    fn is_completion_trigger(
        &self,
        _: &Entity<Buffer>,
        _: Anchor,
        text: &str,
        _: bool,
        _: &mut Context<Editor>,
    ) -> bool {
        text == "." || (!text.is_empty() && text.chars().all(identifier_char))
    }

    fn completions(
        &self,
        buffer: &Entity<Buffer>,
        position: Anchor,
        _: CompletionContext,
        window: &mut Window,
        cx: &mut Context<Editor>,
    ) -> Task<Result<Vec<CompletionResponse>>> {
        let notebook = self.notebook.clone();
        let buffer = buffer.clone();
        let snapshot = buffer.read(cx).text_snapshot();
        let cursor = position.to_offset(&snapshot);
        cx.spawn_in(window, async move |editor, cx| {
            // The editor drops superseded tasks during a burst of typing.
            cx.background_executor()
                .timer(Duration::from_millis(70))
                .await;
            let is_current =
                |editor: &mut Editor, window: &mut Window, cx: &mut Context<Editor>| {
                    editor.is_focused(window)
                        && &buffer.read(cx).version() == snapshot.version()
                        && editor.selections.count() == 1
                        && editor
                            .buffer()
                            .read(cx)
                            .text_anchor_for_position(editor.selections.newest_anchor().head(), cx)
                            .is_some_and(|(current, anchor)| {
                                current == buffer && anchor.to_offset(&snapshot) == cursor
                            })
                };
            if !editor.update_in(cx, is_current).unwrap_or(false) {
                return Ok(Vec::new());
            }
            let prefix = snapshot.text_for_range(0..cursor).collect::<String>();
            let Some(expression) = completion_expression(&prefix) else {
                return Ok(Vec::new());
            };
            let Ok(task) = notebook.read_with(cx, |notebook, cx| {
                notebook.kernel_queries.complete(
                    &notebook.kernel,
                    expression.to_owned(),
                    expression.chars().count(),
                    cx,
                )
            }) else {
                return Ok(Vec::new());
            };
            let Some(reply) = task.await else {
                return Ok(Vec::new());
            };
            if !editor.update_in(cx, is_current).unwrap_or(false) {
                return Ok(Vec::new());
            }
            Ok(completion_response(&snapshot, cursor, expression, reply)
                .into_iter()
                .collect())
        })
    }

    fn is_signature_help_trigger(&self, text: &str) -> bool {
        matches!(text, "(" | ",")
    }

    fn signature_help_anchor(
        &self,
        buffer: &Entity<Buffer>,
        position: Anchor,
        cx: &App,
    ) -> Option<Anchor> {
        let snapshot = buffer.read(cx).text_snapshot();
        let prefix = snapshot
            .text_for_range(0..position.to_offset(&snapshot))
            .collect::<String>();
        let call = current_call(&prefix)?;
        Some(snapshot.anchor_after(call.open))
    }

    fn signature_help(
        &self,
        buffer: &Entity<Buffer>,
        position: Anchor,
        cx: &mut Context<Editor>,
    ) -> Option<Task<Option<Vec<SignatureHelp>>>> {
        let snapshot = buffer.read(cx).text_snapshot();
        let prefix = snapshot
            .text_for_range(0..position.to_offset(&snapshot))
            .collect::<String>();
        let Some(call) = current_call(&prefix) else {
            return Some(Task::ready(None));
        };
        let Some(notebook) = self.notebook.upgrade() else {
            return Some(Task::ready(None));
        };
        let notebook = notebook.read(cx);
        let task = notebook.kernel_queries.inspect(
            &notebook.kernel,
            call.name.to_owned(),
            call.name.chars().count(),
            cx,
        );
        let parameter = call.parameter;
        Some(cx.spawn(async move |_, cx| {
            let reply = task.await?;
            let plain = reply
                .data
                .content
                .into_iter()
                .find_map(|media| match media {
                    MediaType::Plain(text) => Some(text),
                    _ => None,
                })?;
            let help = parse_signature(&terminal::strip_ansi_text(plain.as_bytes()), parameter)?;
            cx.update(|cx| SignatureHelp::new(help, None, None, cx).map(|help| vec![help]))
        }))
    }
}

fn identifier_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

// Keep earlier statements (including assignments in this very cell) out of Jedi's
// static analysis. Asking about a dotted name never sends a call or assignment.
fn dotted_name(prefix: &str) -> Option<&str> {
    let name = prefix.rsplit(|c| !identifier_char(c) && c != '.').next()?;
    let base = name.strip_suffix('.').unwrap_or(name);
    base.split('.')
        .all(|part| part.starts_with(|c: char| c == '_' || c.is_alphabetic()))
        .then_some(name)
}

fn completion_expression(prefix: &str) -> Option<&str> {
    let name = dotted_name(prefix)?;
    scan(prefix, |_, _| {})?;
    Some(name)
}

fn completion_response(
    snapshot: &TextBufferSnapshot,
    cursor: usize,
    expression: &str,
    reply: CompleteReply,
) -> Option<CompletionResponse> {
    // Jupyter indices are Unicode scalar counts; GPUI text anchors use UTF-8 bytes.
    let start = cursor.checked_sub(expression.len())?;
    let offset = |index| {
        expression
            .char_indices()
            .map(|(offset, _)| start + offset)
            .chain(std::iter::once(cursor))
            .nth(index)
    };
    let from = offset(reply.cursor_start)?;
    let to = offset(reply.cursor_end)?;
    if from > to || to != cursor {
        return None;
    }
    let replace_range = snapshot.anchor_before(from)..snapshot.anchor_after(to);
    let details = reply
        .metadata
        .get("_jupyter_types_experimental")
        .and_then(|items| items.as_array());
    let completions = reply
        .matches
        .into_iter()
        .enumerate()
        .filter_map(|(index, name)| {
            if name.is_empty() || name.contains(['\n', '\r', '\0']) {
                return None;
            }
            let detail = details.and_then(|items| items.get(index)).filter(|item| {
                item.get("text").and_then(|value| value.as_str()) == Some(name.as_str())
            });
            let signature = detail
                .and_then(|item| item.get("signature")?.as_str())
                .unwrap_or_default();
            let label = if signature.starts_with('(') {
                format!("{name}{signature}")
            } else {
                name.clone()
            };
            let documentation = detail
                .and_then(|item| item.get("type")?.as_str())
                .filter(|kind| !kind.is_empty() && *kind != "<unknown>")
                .map(|kind| CompletionDocumentation::SingleLine(kind.to_owned().into()));
            Some(Completion {
                replace_range: replace_range.clone(),
                label: CodeLabel::plain(label, Some(&name)),
                new_text: name,
                documentation,
                source: CompletionSource::Custom,
                match_start: Some(replace_range.start),
                icon_path: None,
                icon_color: None,
                snippet_deduplication_key: None,
                insert_text_mode: None,
                confirm: None,
                group: None,
            })
        })
        .collect();
    Some(CompletionResponse {
        completions,
        display_options: CompletionDisplayOptions::default(),
        is_incomplete: false,
    })
}

/// Visit punctuation outside Python comments and strings. A cursor still
/// inside either is not a place to start a kernel query.
fn scan(source: &str, mut visit: impl FnMut(usize, char)) -> Option<()> {
    let mut chars = source.char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        match ch {
            '#' => {
                chars.find(|(_, c)| *c == '\n')?;
            }
            '\'' | '"' => {
                let delimiter = if ch == '"' { "\"\"\"" } else { "'''" };
                let triple = source.get(offset..)?.starts_with(delimiter);
                if triple {
                    chars.nth(1)?;
                }
                loop {
                    let (index, c) = chars.next()?;
                    if c == '\\' {
                        chars.next()?;
                    } else if c == ch {
                        if !triple {
                            break;
                        }
                        if source.get(index..)?.starts_with(delimiter) {
                            chars.nth(1)?;
                            break;
                        }
                    } else if !triple && c == '\n' {
                        break;
                    }
                }
            }
            _ => visit(offset, ch),
        }
    }
    Some(())
}

struct Call<'a> {
    name: &'a str,
    open: usize,
    parameter: u32,
}

fn current_call(prefix: &str) -> Option<Call<'_>> {
    let mut stack = Vec::new();
    // An unfinished quoted argument still belongs to the enclosing call.
    let _outside_literal = scan(prefix, |offset, ch| match ch {
        '(' | '[' | '{' => stack.push((ch, offset, 0)),
        ')' | ']' | '}' => {
            stack.pop();
        }
        ',' => {
            if let Some((_, _, count)) = stack.last_mut() {
                *count += 1;
            }
        }
        _ => {}
    });
    let (_, open, parameter) = stack
        .into_iter()
        .rev()
        .find(|(bracket, _, _)| *bracket == '(')?;
    let before = prefix.get(..open)?.trim_end();
    let name = dotted_name(before)?;
    let preceding = before.strip_suffix(name)?.split_whitespace().next_back();
    if name.ends_with('.') || matches!(preceding, Some("def" | "class")) {
        return None;
    }
    Some(Call {
        name,
        open,
        parameter,
    })
}

fn parse_signature(plain: &str, parameter: u32) -> Option<lsp::SignatureHelp> {
    let mut signature = Vec::new();
    let mut documentation = Vec::new();
    let mut in_docstring = false;
    for line in plain.lines() {
        let line = line.trim();
        if let Some(value) = line
            .strip_prefix("Signature:")
            .or_else(|| line.strip_prefix("Init signature:"))
        {
            signature.push(value.trim());
        } else if let Some(doc) = line
            .strip_prefix("Docstring:")
            .or_else(|| line.strip_prefix("Class docstring:"))
        {
            in_docstring = true;
            documentation.push(doc.trim());
        } else if ["File:", "Type:", "Source:", "Subclass", "Init docstring:"]
            .iter()
            .any(|header| line.starts_with(header))
        {
            if !signature.is_empty() || in_docstring {
                break;
            }
        } else if in_docstring {
            if documentation.len() < 10 {
                documentation.push(line);
            }
        } else if !signature.is_empty() {
            signature.push(line);
        }
    }
    let mut label = signature.join(" ");
    if label.is_empty() {
        // Some builtins put the only available signature on the first line.
        label = documentation
            .iter()
            .copied()
            .find(|s| !s.is_empty())
            .or_else(|| plain.lines().next())?
            .to_owned();
    }
    let open = label.find('(')?;
    let close = label.rfind(')')?;
    let args = label.get(open + 1..close)?;
    let mut depth = 0_usize;
    let mut boundaries = Vec::new();
    scan(args, |offset, ch| match ch {
        '(' | '[' | '{' => depth += 1,
        ')' | ']' | '}' => depth = depth.saturating_sub(1),
        ',' if depth == 0 => boundaries.push(offset),
        _ => {}
    })?;
    let mut start = 0;
    let mut parameters = Vec::new();
    for end in boundaries.into_iter().chain(std::iter::once(args.len())) {
        let value = args.get(start..end)?;
        let trimmed = value.trim();
        if !matches!(trimmed, "" | "*" | "/") {
            let byte_start = open + 1 + start + value.len() - value.trim_start().len();
            let from = label.get(..byte_start)?.encode_utf16().count() as u32;
            let to = from + trimmed.encode_utf16().count() as u32;
            parameters.push(lsp::ParameterInformation {
                label: lsp::ParameterLabel::LabelOffsets([from, to]),
                documentation: None,
            });
        }
        start = end + 1;
    }
    let doc = documentation.join("\n");
    let doc = doc.trim();
    Some(lsp::SignatureHelp {
        signatures: vec![lsp::SignatureInformation {
            label,
            documentation: (!doc.is_empty())
                .then(|| lsp::Documentation::String(doc.chars().take(1000).collect())),
            parameters: Some(parameters),
            active_parameter: Some(parameter),
        }],
        active_signature: Some(0),
        active_parameter: Some(parameter),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_only_runtime_names() {
        for (prefix, expected) in [
            ("unrun = 2\nru", "ru"),
            ("other = None; print(运行数据.mo", "运行数据.mo"),
            ("panel = frame.", "frame."),
            ("a = '猫'\nutil.scale", "util.scale"),
            ("# explanation\nobj.attr_", "obj.attr_"),
        ] {
            assert_eq!(completion_expression(prefix), Some(expected));
        }
        for invalid in [
            "# obj.",
            "print('foo.",
            "a = \"\"\"abc\nfoo.",
            "123.",
            "x..",
            ".",
            "foo().",
            "",
        ] {
            assert!(completion_expression(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn call_context_ignores_inner_commas_and_quoted_brackets() {
        let call = current_call("对象.函数([1, 2], inner(3, 4), 'a, )', ").expect("active call");
        assert_eq!((call.name, call.parameter), ("对象.函数", 3));
        let call = current_call("fn_name(2, ['a,b").expect("unfinished argument");
        assert_eq!((call.name, call.parameter), ("fn_name", 1));
        for invalid in [
            "def example(",
            "class Example(",
            "x = (",
            "f(x)",
            "# fake(",
            "x = 'fake(",
        ] {
            assert!(current_call(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn ipython_signature_preserves_doc_and_parameter_boundaries() {
        let text = "\x1b[31mSignature:\x1b[0m 函数(值: tuple[int, str], /, mode='a,b', *, size=1)\nDocstring: Useful details.\nFile: /private/example.py\nType: function";
        let help =
            parse_signature(&terminal::strip_ansi_text(text.as_bytes()), 1).expect("signature");
        let first = help.signatures.first().expect("first signature");
        assert_eq!(first.active_parameter, Some(1));
        let params = first.parameters.as_ref().expect("parameters");
        assert_eq!(params.len(), 3);
        let lsp::ParameterLabel::LabelOffsets([from, to]) = params[1].label else {
            panic!("offset label")
        };
        let units = first
            .label
            .encode_utf16()
            .skip(from as usize)
            .take((to - from) as usize)
            .collect::<Vec<_>>();
        assert_eq!(String::from_utf16(&units).expect("utf16"), "mode='a,b'");
        assert!(
            matches!(&first.documentation, Some(lsp::Documentation::String(doc)) if doc=="Useful details.")
        );
        assert!(parse_signature("Type: int\nString form: 12", 0).is_none());
    }
}
