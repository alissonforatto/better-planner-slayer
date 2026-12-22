//! Puts HTML and its plain-text equivalent on the clipboard in one copy.
//!
//! Linux has its own implementation because arboard 3.7 advertises `text/plain` types it then refuses to
//! serve, so Wayland programs pasting plain text got nothing. X11 also covers GNOME on Wayland: it has no
//! data-control protocol, and its compositor hands the XWayland clipboard to Wayland programs.

#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
pub use x11::RichClipboard;

#[cfg(not(target_os = "linux"))]
pub struct RichClipboard(arboard::Clipboard);

#[cfg(not(target_os = "linux"))]
impl RichClipboard {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self(arboard::Clipboard::new()?))
    }

    pub fn set(&mut self, html: String, plain: String) -> anyhow::Result<()> {
        Ok(self.0.set_html(html, Some(plain))?)
    }
}
