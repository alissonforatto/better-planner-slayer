//! Fonts, icons and images compiled into the binary.

use std::borrow::Cow;

use gpui_kit::{App, AssetSource, Result, SharedString};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "assets"]
#[include = "icons/*.svg"]
#[include = "images/*"]
struct Files;

#[derive(RustEmbed)]
#[folder = "assets/fonts"]
#[include = "*.ttf"]
struct Fonts;

/// Our files first, then the component library's own icons.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Files::get(path) {
            Some(file) => Ok(Some(file.data)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

pub fn load_fonts(cx: &App) -> Result<()> {
    let fonts = Fonts::iter().filter_map(|name| Fonts::get(&name)).map(|file| file.data).collect();
    cx.text_system().add_fonts(fonts)
}
