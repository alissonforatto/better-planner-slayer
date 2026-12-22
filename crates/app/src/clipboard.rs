//! Copies a message as rich text. GPUI's clipboard has no `text/html`, which Slack needs to keep links and lists.

use arboard::Clipboard;
use gpui_kit::{App, Global};
use planner_core::message::Message;

/// Kept for the life of the app: on Linux the copying program serves the paste.
struct RichClipboard(Clipboard);

impl Global for RichClipboard {}

pub fn copy_message(message: &Message, cx: &mut App) -> anyhow::Result<()> {
    if !cx.has_global::<RichClipboard>() {
        cx.set_global(RichClipboard(Clipboard::new()?));
    }
    cx.global_mut::<RichClipboard>().0.set_html(message.html(), Some(message.plain()))?;
    Ok(())
}
