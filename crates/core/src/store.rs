//! Plans and settings on disk. Writes are atomic, and a save never overwrites a change made by another program.

use std::path::{Path, PathBuf};

use jiff::civil::Date;

use crate::plan::Plan;
use crate::settings::{AppState, Settings};

/// What the plan file contained when it was read or written. Differs as soon as another program changes the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision(Option<u64>);

impl Revision {
    /// False when the day has no saved plan yet.
    pub fn exists(&self) -> bool {
        self.0.is_some()
    }
}

/// Every message is pt-BR text the UI shows as-is.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("O plano de {0} mudou fora do app.")]
    Conflict(Date),
    #[error("Não foi possível ler {path}: {reason}")]
    Unreadable { path: PathBuf, reason: String },
    #[error("Não foi possível salvar {path}: {reason}")]
    Unwritable { path: PathBuf, reason: String },
}

pub struct Loaded {
    /// The saved plan, or an empty one when the day has none.
    pub plan: Plan,
    pub revision: Revision,
}

pub struct SettingsLoaded {
    pub settings: Settings,
    /// False on first run: the settings are defaults and the setup dialog should open.
    pub configured: bool,
}

#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }
    /// `$PLANS_DIR`, else `~/.local/share/daily-plan`.
    pub fn from_env() -> Self {
        todo!()
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// An existing file that does not parse is an error, never an empty plan: saving over it would lose it.
    pub fn load(&self, _date: Date) -> Result<Loaded, StoreError> {
        todo!()
    }
    pub fn revision(&self, _date: Date) -> Result<Revision, StoreError> {
        todo!()
    }
    /// Saves unless the file changed since `base`, in which case it is a `Conflict` and nothing is written.
    pub fn save(&self, _plan: &Plan, _base: &Revision) -> Result<Revision, StoreError> {
        todo!()
    }
    /// The most recent readable plan strictly before `date`.
    pub fn previous(&self, _date: Date) -> Option<Plan> {
        todo!()
    }

    pub fn load_settings(&self) -> Result<SettingsLoaded, StoreError> {
        todo!()
    }
    pub fn save_settings(&self, _settings: &Settings) -> Result<(), StoreError> {
        todo!()
    }

    /// Missing or unreadable state is the default state.
    pub fn load_state(&self) -> AppState {
        todo!()
    }
    pub fn save_state(&self, _state: &AppState) -> Result<(), StoreError> {
        todo!()
    }
}
