//! Plans and settings on disk. Writes are atomic, and a save never overwrites a change made by another program.

use std::fs;
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use jiff::civil::Date;

use crate::i18n::Language;
use crate::message::{plan_message, review_message};
use crate::plan::{Plan, Status};
use crate::schedule::{Routine, Schedule};
use crate::settings::{AppState, Provider, Settings};

const DEFAULT_DIR: &str = "~/.local/share/daily-plan";
const SETTINGS_FILE: &str = ".plannerslayer.json";
const TASK_FILE: &str = ".plannerslayer-tasks.json";
const SCHEDULE_FILE: &str = ".plannerslayer-meetings.json";
const LANGUAGE_FILE: &str = ".plannerslayer-language";
const STATE_FILE: &str = ".plannerslayer-native.json";

/// What the plan file contained when it was read or written. Differs as soon as another program changes the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision(Option<u64>);

impl Revision {
    /// False when the day has no saved plan yet.
    pub fn exists(&self) -> bool {
        self.0.is_some()
    }
}

#[derive(Debug)]
pub enum StoreError {
    Conflict(Date),
    Unreadable { path: PathBuf, reason: String },
    Unwritable { path: PathBuf, reason: String },
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::Conflict(date) => crate::trf!(
                "O plano de {date} mudou fora do app.",
                "The plan for {date} changed outside the app."
            ),
            Self::Unreadable { path, reason } => {
                crate::trf!("Não foi possível ler {}: {reason}", "Could not read {}: {reason}", path.display())
            }
            Self::Unwritable { path, reason } => crate::trf!(
                "Não foi possível salvar {}: {reason}",
                "Could not save {}: {reason}",
                path.display()
            ),
        };
        f.write_str(&message)
    }
}

impl std::error::Error for StoreError {}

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
        let dir = non_empty_env("PLANS_DIR").unwrap_or_else(|| DEFAULT_DIR.into());
        Self::new(resolve_path(&dir))
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// An existing file that does not parse is an error, never an empty plan: saving over it would lose it.
    pub fn load(&self, date: Date) -> Result<Loaded, StoreError> {
        let path = self.plan_path(date);
        let Some(bytes) = read(&path)? else {
            let mut plan = Plan::with_schedule(date, &self.load_schedule()?);
            self.load_routine(Routine::Tasks)?.fill_tasks(&mut plan);
            return Ok(Loaded {
                plan,
                revision: Revision(None),
            });
        };
        let mut plan: Plan = serde_json::from_slice(&bytes).map_err(|e| unreadable(&path, json_reason(&e)))?;
        // The file name says which day this is. A file copied from another day must not save over that day.
        plan.date = date;
        Ok(Loaded {
            plan,
            revision: Revision::of(&bytes),
        })
    }
    pub fn revision(&self, date: Date) -> Result<Revision, StoreError> {
        Ok(read(&self.plan_path(date))?.map_or(Revision(None), |bytes| Revision::of(&bytes)))
    }
    /// Saves unless the file changed since `base`, in which case it is a `Conflict` and nothing is written.
    pub fn save(&self, plan: &Plan, base: &Revision) -> Result<Revision, StoreError> {
        if self.revision(plan.date)? != *base {
            return Err(StoreError::Conflict(plan.date));
        }
        let path = self.plan_path(plan.date);
        let json = serde_json::to_string_pretty(plan).map_err(|e| unwritable(&path, json_reason(&e)))?;
        // The copies go first: the JSON is the commit point, so an error always leaves `base` valid for a retry.
        self.write(&format!("{}.md", plan.date), &plan_message(plan).mrkdwn(), None)?;
        if plan.entries.iter().any(|e| e.review.status != Status::Unset) {
            let review = review_message(plan).map(|m| m.mrkdwn()).unwrap_or_default();
            self.write(&format!("{}-review.md", plan.date), &review, None)?;
        }
        self.write(&format!("{}.json", plan.date), &json, None)?;
        Ok(Revision::of(json.as_bytes()))
    }
    /// The most recent readable plan strictly before `date`.
    pub fn previous(&self, date: Date) -> Option<Plan> {
        let mut earlier: Vec<Date> = fs::read_dir(&self.dir)
            .ok()?
            .filter_map(|file| {
                let name = file.ok()?.file_name().into_string().ok()?;
                let day = name.strip_suffix(".json").filter(|day| day.len() == 10)?;
                day.parse().ok().filter(|d| *d < date)
            })
            .collect();
        earlier.sort_unstable_by(|a, b| b.cmp(a));
        earlier.into_iter().find_map(|day| self.load(day).ok().map(|loaded| loaded.plan))
    }

    pub fn load_settings(&self) -> Result<SettingsLoaded, StoreError> {
        let path = self.dir.join(SETTINGS_FILE);
        let Some(bytes) = read(&path)? else {
            return Ok(SettingsLoaded {
                settings: first_run(&non_empty_env),
                configured: false,
            });
        };
        let mut settings: Settings = serde_json::from_slice(&bytes).map_err(|e| unreadable(&path, json_reason(&e)))?;
        settings.user = settings.user.trim().into();
        settings.repo = settings.repo.trim().into();
        Ok(SettingsLoaded {
            settings,
            configured: true,
        })
    }
    pub fn save_settings(&self, settings: &Settings) -> Result<(), StoreError> {
        let path = self.dir.join(SETTINGS_FILE);
        let settings = Settings {
            user: settings.user.trim().into(),
            repo: settings.repo.trim().into(),
            provider: settings.provider,
        };
        // The web app rejects the file without a name.
        if settings.user.is_empty() {
            return Err(unwritable(
                &path,
                crate::i18n::tr("informe seu nome ou ID do Slack", "enter your name or Slack ID").into(),
            ));
        }
        let json = serde_json::to_string_pretty(&settings).map_err(|e| unwritable(&path, json_reason(&e)))?;
        self.write(SETTINGS_FILE, &json, Some(0o600))
    }

    /// Missing or unreadable state is the default state.
    pub fn load_state(&self) -> AppState {
        fs::read(self.dir.join(STATE_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
    pub fn save_state(&self, state: &AppState) -> Result<(), StoreError> {
        let json = serde_json::to_string_pretty(state).map_err(|e| unwritable(&self.dir.join(STATE_FILE), json_reason(&e)))?;
        self.write(STATE_FILE, &json, None)
    }

    pub fn load_language(&self) -> Language {
        match fs::read_to_string(self.dir.join(LANGUAGE_FILE)).as_deref().map(str::trim) {
            Ok("en") => Language::En,
            _ => Language::Pt,
        }
    }

    pub fn save_language(&self, language: Language) -> Result<(), StoreError> {
        let value = match language {
            Language::Pt => "pt\n",
            Language::En => "en\n",
        };
        self.write(LANGUAGE_FILE, value, Some(0o600))
    }

    pub fn load_schedule(&self) -> Result<Schedule, StoreError> {
        self.load_routine(Routine::Meetings)
    }
    pub fn load_routine(&self, kind: Routine) -> Result<Schedule, StoreError> {
        let path = self.dir.join(match kind {
            Routine::Meetings => SCHEDULE_FILE,
            Routine::Tasks => TASK_FILE,
        });
        let Some(bytes) = read(&path)? else {
            return Ok(kind.initial());
        };
        let schedule: Schedule = serde_json::from_slice(&bytes).map_err(|e| unreadable(&path, json_reason(&e)))?;
        schedule.validate().map_err(|e| unreadable(&path, e))?;
        Ok(schedule)
    }

    pub fn save_schedule(&self, schedule: &Schedule, original: &Schedule) -> Result<(), StoreError> {
        self.save_routine(Routine::Meetings, schedule, original)
    }
    pub fn save_routine(&self, kind: Routine, schedule: &Schedule, original: &Schedule) -> Result<(), StoreError> {
        let file = match kind {
            Routine::Meetings => SCHEDULE_FILE,
            Routine::Tasks => TASK_FILE,
        };
        let path = self.dir.join(file);
        schedule.validate().map_err(|e| unwritable(&path, e))?;
        if self.load_routine(kind)? != *original {
            return Err(unwritable(
                &path,
                crate::i18n::tr(
                    "A rotina mudou. Feche e abra novamente para revisar.",
                    "The routine changed. Close and reopen it to review the changes.",
                )
                .into(),
            ));
        }
        let json = serde_json::to_string_pretty(schedule).map_err(|e| unwritable(&path, json_reason(&e)))?;
        self.write(file, &json, Some(0o600))
    }

    fn plan_path(&self, date: Date) -> PathBuf {
        self.dir.join(format!("{date}.json"))
    }

    fn write(&self, name: &str, contents: &str, mode: Option<u32>) -> Result<(), StoreError> {
        let path = self.dir.join(name);
        fs::create_dir_all(&self.dir)
            .and_then(|()| write_atomic(&path, contents.as_bytes(), mode))
            .map_err(|e| unwritable(&path, io_reason(&e)))
    }
}

impl Revision {
    fn of(bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        hasher.write(bytes);
        Self(Some(hasher.finish()))
    }
}

/// `None` when the file does not exist.
fn read(path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(unreadable(path, io_reason(&e))),
    }
}

/// Readers see the old contents or the new ones, never part of a file. `mode` of `None` keeps the file's own.
fn write_atomic(path: &Path, contents: &[u8], mode: Option<u32>) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".").suffix(".tmp");
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(mode.unwrap_or(0o666)));
    let mut temp = builder.tempfile_in(dir)?;
    if mode.is_none()
        && let Ok(existing) = fs::metadata(path)
    {
        temp.as_file().set_permissions(existing.permissions())?;
    }
    temp.write_all(contents)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    // Makes the rename itself survive a power cut. Not every filesystem allows it, and the data is already safe.
    let _ = fs::File::open(dir).and_then(|dir| dir.sync_all());
    Ok(())
}

fn unreadable(path: &Path, reason: String) -> StoreError {
    StoreError::Unreadable { path: path.into(), reason }
}

fn unwritable(path: &Path, reason: String) -> StoreError {
    StoreError::Unwritable { path: path.into(), reason }
}

pub(crate) fn io_reason(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => crate::i18n::tr("arquivo ou pasta não encontrado", "file or folder not found").into(),
        io::ErrorKind::PermissionDenied => crate::i18n::tr("sem permissão", "permission denied").into(),
        io::ErrorKind::StorageFull => crate::i18n::tr("disco cheio", "disk full").into(),
        io::ErrorKind::ReadOnlyFilesystem => crate::i18n::tr("sistema de arquivos somente leitura", "read-only file system").into(),
        io::ErrorKind::NotADirectory => {
            crate::i18n::tr("um dos itens do caminho não é uma pasta", "a component of the path is not a folder").into()
        }
        io::ErrorKind::IsADirectory => crate::i18n::tr("o caminho é uma pasta", "the path is a folder").into(),
        _ => match error.raw_os_error() {
            Some(code) => crate::trf!("erro de E/S {code}", "I/O error {code}"),
            None => crate::i18n::tr("erro de E/S", "I/O error").into(),
        },
    }
}

pub(crate) fn json_reason(error: &serde_json::Error) -> String {
    crate::trf!(
        "conteúdo JSON inválido (linha {}, coluna {})",
        "invalid JSON (line {}, column {})",
        error.line(),
        error.column()
    )
}

pub(crate) fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Expands a leading `~` and makes the path absolute.
pub(crate) fn resolve_path(path: &str) -> PathBuf {
    let expanded = match (path.strip_prefix('~'), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    };
    std::path::absolute(&expanded).unwrap_or(expanded)
}

fn git_user_name(repo: Option<&Path>) -> Option<String> {
    let mut git = Command::new("git");
    if let Some(repo) = repo {
        git.arg("-C").arg(repo);
    }
    let output = git.args(["config", "user.name"]).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string()).filter(|name| !name.is_empty())
}

/// The settings offered before any were saved. `env` yields only non-empty values.
fn first_run(env: &dyn Fn(&str) -> Option<String>) -> Settings {
    let repo = env("PLAN_REVIEWS_REPO").map(|repo| resolve_path(&repo));
    let tracked = repo.as_deref().filter(|repo| repo.join("portfolio.json").exists());
    let user = env("PLANNER_USER")
        .or_else(|| tracked.and_then(|repo| git_user_name(Some(repo))))
        .or_else(|| git_user_name(None))
        .unwrap_or_default();
    Settings {
        user,
        repo: repo.map(|repo| repo.display().to_string()).unwrap_or_default(),
        provider: if env("ANTHROPIC_API_KEY").is_some() {
            Provider::Anthropic
        } else {
            Provider::None
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_reads_the_environment() {
        let settings = first_run(&|name| match name {
            "PLAN_REVIEWS_REPO" => Some("/tmp/synthetic-reviews".into()),
            "PLANNER_USER" => Some("Pessoa Exemplo".into()),
            "ANTHROPIC_API_KEY" => Some("test-key".into()),
            _ => None,
        });
        assert_eq!(
            settings,
            Settings {
                user: "Pessoa Exemplo".into(),
                repo: "/tmp/synthetic-reviews".into(),
                provider: Provider::Anthropic
            }
        );
    }

    #[test]
    fn first_run_without_variables_connects_nothing() {
        let settings = first_run(&|_| None);
        assert_eq!((settings.repo.as_str(), settings.provider), ("", Provider::None));
    }
}
