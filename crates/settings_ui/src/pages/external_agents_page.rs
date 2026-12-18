use gpui::{ScrollHandle, prelude::*};
use project::DisableAiSettings;
use settings::Settings as _;
use ui::prelude::*;

use crate::SettingsWindow;

pub(crate) fn render_codex_page(
    settings_window: &SettingsWindow,
    scroll_handle: &ScrollHandle,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let instructions = if DisableAiSettings::get_global(cx).disable_ai {
        "Turn off Disable AI in Settings to use Codex."
    } else if settings_window
        .active_project(cx)
        .is_some_and(|project| project.read(cx).is_via_collab())
    {
        "Codex is unavailable to guests in a shared project."
    } else {
        "Open a project and start a thread in the Agent Panel. Sign in to Codex if prompted."
    };

    v_flex()
        .id("codex-page")
        .size_full()
        .pt_2p5()
        .px_8()
        .pb_16()
        .gap_2()
        .track_scroll(scroll_handle)
        .overflow_y_scroll()
        .child(Label::new("Getting started"))
        .child(Label::new(instructions).color(Color::Muted))
        .child(Label::new("Model and permissions"))
        .child(
            Label::new("Choose a model and an approval mode in the Codex thread.")
                .color(Color::Muted),
        )
        .into_any_element()
}
