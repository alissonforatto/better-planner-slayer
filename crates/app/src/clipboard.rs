//! Copies a message as rich text. GPUI's clipboard has no `text/html`, which Slack needs to keep links and lists.

use gpui_kit::{App, Global};
use planner_core::message::Message;
use rich_clipboard::RichClipboard;

/// Kept for the life of the app: on Linux the copying program serves the paste.
struct Held(RichClipboard);

impl Global for Held {}

pub fn copy_message(message: &Message, cx: &mut App) -> anyhow::Result<()> {
    if !cx.has_global::<Held>() {
        cx.set_global(Held(RichClipboard::new()?));
    }
    cx.global_mut::<Held>().0.set(message.html(), message.plain())
}
