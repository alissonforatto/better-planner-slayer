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
use planner_core::i18n::{Language, set_language};
use planner_core::{store::Store, trf};

fn apply_language(language: Language) {
    set_language(language);
    gpui_kit::component::set_locale(match language {
        Language::Pt => "pt-BR",
        Language::En => "en",
    });
}

fn main() {
    gpui_kit::application().with_assets(assets::Assets).run(|cx: &mut App| {
        gpui_kit::init(cx);
        apply_language(Store::from_env().load_language());
        if let Err(error) = assets::load_fonts(cx) {
            eprintln!(
                "{}",
                trf!(
                    "plannerslayer: não foi possível carregar as fontes: {error:#}",
                    "plannerslayer: could not load fonts: {error:#}"
                )
            );
        }
        cx.set_app_identity("plannerslayer", "PLANNERSLAYER");
        keys::bind(cx);
        workspace::open(cx);
    });
}
