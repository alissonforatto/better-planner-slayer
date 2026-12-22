mod assets;
mod assist;
mod clipboard;
mod document;
mod fields;
mod history;
mod item_editor;
mod keys;
mod panels;
mod plan;
mod plan_main;
mod plan_summary;
mod review;
mod schedule;
mod setup;
mod slack;
mod theme;
mod todo;
mod topbar;
mod widgets;
mod workspace;

use gpui_kit::App;

fn main() {
    gpui_kit::application().with_assets(assets::Assets).run(|cx: &mut App| {
        gpui_kit::init(cx);
        gpui_kit::component::set_locale("pt-BR");
        if let Err(error) = assets::load_fonts(cx) {
            eprintln!("plannerslayer: não foi possível carregar as fontes: {error:#}");
        }
        cx.set_app_identity("plannerslayer", "PLANNERSLAYER");
        keys::bind(cx);
        workspace::open(cx);
    });
}
