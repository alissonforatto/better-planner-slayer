use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Pt,
    En,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn language() -> Language {
    if ENGLISH.load(Ordering::Relaxed) {
        Language::En
    } else {
        Language::Pt
    }
}

pub fn set_language(language: Language) {
    ENGLISH.store(language == Language::En, Ordering::Relaxed);
}

pub fn tr<'a>(pt: &'a str, en: &'a str) -> &'a str {
    match language() {
        Language::Pt => pt,
        Language::En => en,
    }
}

#[macro_export]
macro_rules! trf {
    ($pt:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::language() {
            $crate::i18n::Language::Pt => format!($pt $(, $arg)*),
            $crate::i18n::Language::En => format!($en $(, $arg)*),
        }
    };
}
