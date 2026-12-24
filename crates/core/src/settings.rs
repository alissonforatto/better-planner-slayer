//! Who the owner is, where the review repository lives, which assistant to use. Same file as the web app.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Codex,
    Claude,
    Copilot,
    Anthropic,
    #[default]
    None,
}

impl Provider {
    pub const CLIS: [Provider; 3] = [Provider::Codex, Provider::Claude, Provider::Copilot];

    pub fn label(self) -> &'static str {
        match self {
            Provider::Codex => "Codex",
            Provider::Claude => "Claude Code",
            Provider::Copilot => "GitHub Copilot",
            Provider::Anthropic => crate::i18n::tr("API da Anthropic", "Anthropic API"),
            Provider::None => crate::i18n::tr("Sem IA", "No AI"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub user: String,
    /// Empty when no review repository is connected. May start with `~`.
    pub repo: String,
    pub provider: Provider,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
    Dracula,
    Nord,
    Cyberpunk,
    Matrix,
    Solarized,
    Candy,
    Blueprint,
    Slayer,
    Gruvbox,
    TokyoNight,
    RosePine,
    Newsprint,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sidebar {
    #[default]
    Theme,
    Left,
    Right,
}

/// Facts only this app keeps, in its own file so the web app's formats stay untouched.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub theme: ThemeChoice,
    pub sidebar: Sidebar,
    /// The last day whose plan was copied for Slack. Reminders stop once it is today.
    pub copied_on: Option<Date>,
}
