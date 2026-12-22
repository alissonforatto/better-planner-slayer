//! Read-only view of the bot's planning-review repository: ratings, coaching, memory and rubric.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;

use jiff::civil::Date;
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

use crate::plan::{Plan, Status};
use crate::proc;
use crate::settings::Settings;
use crate::store::{Store, io_reason, json_reason, resolve_path};

const REVIEW_LIMIT: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Quality {
    Strong,
    Adequate,
    Weak,
    /// Whatever else the report says; may be empty.
    Other(String),
}

#[derive(Clone, Debug)]
pub struct DayReview {
    pub date: Date,
    /// False when the report says no plan was submitted.
    pub submitted: bool,
    /// `None` when the report does not say.
    pub on_time: Option<bool>,
    pub quality: Quality,
    pub coaching: String,
}

#[derive(Clone, Debug, Default)]
pub struct MemoryNote {
    pub description: String,
    pub status: String,
    pub carry_over_count: u32,
    pub next_step: String,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub plans_expected: Option<u32>,
    pub plans_submitted: Option<u32>,
    pub plans_on_time: Option<u32>,
    pub late_plans: Option<u32>,
    pub reviews_submitted: Option<u32>,
    pub missing_reviews: Option<u32>,
    /// As written by the bot.
    pub average_predictability: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Memory {
    pub date: String,
    pub stats: Stats,
    pub open_items: Vec<MemoryNote>,
    pub coaching: Vec<MemoryNote>,
    pub patterns: Vec<MemoryNote>,
    pub positive: Vec<MemoryNote>,
}

#[derive(Clone, Debug)]
pub struct Posted {
    /// "2026-03-10 09:41", Brasília time.
    pub at: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarrySource {
    Plan(Date),
    BotMemory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarryOver {
    pub title: String,
    pub url: String,
    pub source: CarrySource,
    pub note: String,
}

/// The owner as the connected repository tracks them.
#[derive(Clone, Debug)]
pub struct Tracked {
    pub repo: PathBuf,
    pub user_id: String,
    pub name: String,
    pub target_id: String,
    pub channel: String,
    pub other_targets: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Context {
    /// `None` when no repository is connected.
    pub tracked: Option<Tracked>,
    /// Oldest first, at most 20.
    pub reviews: Vec<DayReview>,
    pub memory: Option<Memory>,
    pub last_posted: Option<Posted>,
    pub carry: Vec<CarryOver>,
}

/// Localized text the UI shows as-is.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct RepoError(pub String);

/// Blocking. Reads several megabytes of JSON; call it off the UI thread.
pub fn load_context(settings: &Settings, store: &Store, date: Date) -> Result<Context, RepoError> {
    let tracked = if settings.repo.trim().is_empty() {
        None
    } else {
        Some(find_user(settings)?)
    };
    let (reviews, memory, last_posted) = match &tracked {
        Some(tracked) => {
            let (memory, last_posted) = read_state(tracked);
            (read_reviews(tracked)?, memory, last_posted)
        }
        None => Default::default(),
    };
    let carry = carry_overs(store.previous(date).as_ref(), memory.as_ref());
    Ok(Context {
        tracked,
        reviews,
        memory,
        last_posted,
        carry,
    })
}

/// `git pull --ff-only` in the review repository. Blocking, up to 30 seconds.
pub fn pull(settings: &Settings) -> Result<(), RepoError> {
    if settings.repo.trim().is_empty() {
        return Err(RepoError(
            crate::i18n::tr("Configure o repositório primeiro.", "Configure the repository first.").into(),
        ));
    }
    let mut git = Command::new("git");
    git.arg("-C")
        .arg(resolve_path(settings.repo.trim()))
        .args(["pull", "--ff-only", "--no-rebase", "--no-autostash"]);
    git.env("GIT_TERMINAL_PROMPT", "0");
    proc::run(git, "", Duration::from_secs(30)).map(drop).map_err(|_| {
        RepoError(
            crate::i18n::tr("Não foi possível atualizar. Verifique a conexão e o acesso ao Git ou rode git pull --ff-only no repositório de avaliações.", "Could not update. Check your connection and Git access or run git pull --ff-only in the reviews repository.")
                .into(),
        )
    })
}

/// The parts of DAY_INSTRUCTIONS.md that define plan quality, plus project-specific instructions.
pub fn rubric(repo: &Path, target_id: &str) -> Result<String, RepoError> {
    let text = read_text(&repo.join("DAY_INSTRUCTIONS.md"))?;
    let between = |start: &str, end: &str| {
        let Some(from) = text.find(start) else { return String::new() };
        let after = from + start.len();
        let to = text[after..].find(end).map_or(text.len(), |at| after + at);
        text[from..to].trim().to_string()
    };
    let mut parts = vec![
        between("#### 3. Identify the Quality of a Plan", "#### 4."),
        between("##### Reviews", "##### Completion"),
        between("### Planning Window", "### Collaboration"),
    ];
    if let Ok(custom) = fs::read_to_string(repo.join("custom-prompts").join(format!("{target_id}.md")))
        && !custom.trim().is_empty()
    {
        parts.push(format!("## Project-specific instructions\n{}", custom.trim()));
    }
    parts.retain(|part| !part.is_empty());
    Ok(parts.join("\n\n"))
}

fn cannot_read(path: &Path, reason: String) -> RepoError {
    RepoError(crate::trf!(
        "Não foi possível ler {}: {reason}",
        "Could not read {}: {reason}",
        path.display()
    ))
}

fn read_text(path: &Path) -> Result<String, RepoError> {
    let bytes = fs::read(path).map_err(|e| cannot_read(path, io_reason(&e)))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// A target of the portfolio where the owner is listed, with the channel that lists them.
struct Membership {
    target_id: String,
    channel: String,
    user_id: String,
    name: String,
}

fn find_user(settings: &Settings) -> Result<Tracked, RepoError> {
    let repo = resolve_path(settings.repo.trim());
    let path = repo.join("portfolio.json");
    let portfolio: Value = serde_json::from_str(&read_text(&path)?).map_err(|e| cannot_read(&path, json_reason(&e)))?;
    let who = settings.user.trim();
    let mut found = Vec::new();
    collect_memberships(&portfolio["analyses"], who, &mut HashSet::new(), &mut found);
    let mut found = found.into_iter();
    let first = found.next().ok_or_else(|| {
        RepoError(crate::trf!(
            "Usuário \"{who}\" não encontrado em portfolio.json. Confira o nome ou ID do Slack.",
            "User \"{who}\" was not found in portfolio.json. Check the name or Slack ID."
        ))
    })?;
    Ok(Tracked {
        repo,
        user_id: first.user_id,
        name: first.name,
        target_id: first.target_id,
        channel: first.channel,
        other_targets: found.map(|m| m.target_id).collect(),
    })
}

/// Targets are any objects with an `id` and an `analysisConfig`, however deep.
fn collect_memberships(node: &Value, who: &str, seen: &mut HashSet<String>, out: &mut Vec<Membership>) {
    match node {
        Value::Array(values) => values.iter().for_each(|v| collect_memberships(v, who, seen, out)),
        Value::Object(map) => {
            let active = map
                .get("status")
                .and_then(Value::as_str)
                .is_none_or(|s| s.is_empty() || s == "active");
            if active && let (Some(config), Some(target_id)) = (map.get("analysisConfig"), map.get("id").and_then(Value::as_str)) {
                for channel in config["channels"].as_array().into_iter().flatten() {
                    for user in channel["users"].as_array().into_iter().flatten() {
                        let (id, name) = (user["id"].as_str().unwrap_or_default(), user["name"].as_str().unwrap_or_default());
                        if (id == who || name.to_lowercase() == who.to_lowercase()) && seen.insert(target_id.to_string()) {
                            let channel = channel["name"].as_str().or(channel["id"].as_str()).unwrap_or_default();
                            out.push(Membership {
                                target_id: target_id.into(),
                                channel: channel.into(),
                                user_id: id.into(),
                                name: name.into(),
                            });
                        }
                    }
                }
            }
            map.values().for_each(|v| collect_memberships(v, who, seen, out));
        }
        _ => {}
    }
}

fn read_reviews(tracked: &Tracked) -> Result<Vec<DayReview>, RepoError> {
    let dir = tracked.repo.join("reports");
    let cannot_list = |e: io::Error| cannot_read(&dir, io_reason(&e));
    let mut days = Vec::new();
    for folder in fs::read_dir(&dir).map_err(cannot_list)? {
        let name = folder.map_err(cannot_list)?.file_name().into_string().unwrap_or_default();
        if name.len() == 10
            && let Ok(date) = name.parse::<Date>()
        {
            days.push((date, name));
        }
    }
    days.sort_unstable_by(|a, b| b.cmp(a));
    let report = format!("{}.md", tracked.target_id);
    let mut out: Vec<DayReview> = days
        .into_iter()
        .filter_map(|(date, name)| {
            let bytes = fs::read(dir.join(name).join(&report)).ok()?;
            let section = user_section(&String::from_utf8_lossy(&bytes), &tracked.user_id);
            (!section.is_empty()).then(|| day_review(date, &section))
        })
        .take(REVIEW_LIMIT)
        .collect();
    out.reverse();
    Ok(out)
}

fn user_section(report: &str, user_id: &str) -> String {
    let marker = format!("[{user_id}]");
    let mut inside = false;
    let mut out = Vec::new();
    for line in report.lines() {
        if line.starts_with("## User:") {
            inside = line.contains(&marker);
            continue;
        }
        if line.starts_with("# ") || line.starts_with("## ") {
            inside = false;
        }
        if inside {
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

fn day_review(date: Date, section: &str) -> DayReview {
    static SUBMITTED: LazyLock<Regex> = LazyLock::new(|| field_regex(r"Plan submitted: ([^\n\[]+)"));
    static ON_TIME: LazyLock<Regex> = LazyLock::new(|| field_regex(r"Submitted on time: (\S+ \S+)"));
    static QUALITY: LazyLock<Regex> = LazyLock::new(|| field_regex(r"Planning quality: ([^\n—]+)"));
    static COACHING: LazyLock<Regex> = LazyLock::new(|| field_regex(r"Planning coaching: ([^\n]+)"));
    static LINK_TARGET: LazyLock<Regex> = LazyLock::new(|| field_regex(r"\]\([^)]*\)"));
    let field = |pattern: &Regex| {
        let value = pattern.captures(section).map_or("", |c| c.get(1).map_or("", |m| m.as_str()));
        LINK_TARGET.replace_all(value, "]").trim().to_string()
    };
    let on_time = field(&ON_TIME);
    let quality = field(&QUALITY);
    let lower = quality.to_lowercase();
    DayReview {
        date,
        submitted: !field(&SUBMITTED).starts_with('❌'),
        on_time: (!on_time.is_empty()).then(|| on_time.starts_with('✅')),
        quality: if lower.contains("strong") {
            Quality::Strong
        } else if lower.contains("adequate") {
            Quality::Adequate
        } else if lower.contains("weak") {
            Quality::Weak
        } else {
            Quality::Other(quality)
        },
        coaching: field(&COACHING),
    }
}

fn field_regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid pattern")
}

#[derive(Deserialize)]
struct StateFile {
    #[serde(default)]
    runs: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Run {
    #[serde(default)]
    memories: Option<Vec<MemoryBlob>>,
    #[serde(default)]
    evidence_messages: Option<Vec<Message>>,
}

#[derive(Deserialize)]
struct MemoryBlob {
    /// An object, or the same object encoded as a JSON string.
    #[serde(default)]
    content: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    ts: String,
    thread_ts: Option<String>,
    user_id: Option<String>,
    text: Option<String>,
}

#[derive(Deserialize)]
struct MemoryContent {
    memory_date: Option<String>,
    #[serde(default)]
    users: Vec<MemoryUser>,
}

#[derive(Deserialize)]
struct MemoryUser {
    user: Option<UserRef>,
    planning_stats: Option<RawStats>,
    open_items: Option<Vec<RawNote>>,
    coaching_opportunities: Option<Vec<RawNote>>,
    planning_patterns: Option<Vec<RawNote>>,
    positive_patterns: Option<Vec<RawNote>>,
}

#[derive(Deserialize)]
struct UserRef {
    id: Option<String>,
}

/// Counters arrive as numbers or strings.
#[derive(Default, Deserialize)]
#[serde(default)]
struct RawStats {
    plans_expected: Value,
    plans_submitted: Value,
    plans_on_time: Value,
    late_plan_count: Value,
    reviews_submitted: Value,
    missing_review_count: Value,
    average_predictability: Value,
}

#[derive(Deserialize)]
struct RawNote {
    description: Option<String>,
    status: Option<String>,
    #[serde(default)]
    carry_over_count: Value,
    last_known_next_step: Option<String>,
}

fn count(value: &Value) -> Option<u32> {
    match value {
        Value::Number(n) => n.as_u64().and_then(|n| n.try_into().ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

impl From<RawStats> for Stats {
    fn from(raw: RawStats) -> Self {
        Self {
            plans_expected: count(&raw.plans_expected),
            plans_submitted: count(&raw.plans_submitted),
            plans_on_time: count(&raw.plans_on_time),
            late_plans: count(&raw.late_plan_count),
            reviews_submitted: count(&raw.reviews_submitted),
            missing_reviews: count(&raw.missing_review_count),
            average_predictability: match raw.average_predictability {
                Value::String(s) => Some(s),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            },
        }
    }
}

fn notes(raw: Option<Vec<RawNote>>) -> Vec<MemoryNote> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| field_regex(r"\[([^\]]+)\]\([^)]*\)"));
    let note = |raw: RawNote| MemoryNote {
        description: LINK.replace_all(&raw.description.unwrap_or_default(), "$1").into_owned(),
        status: raw.status.unwrap_or_default(),
        carry_over_count: count(&raw.carry_over_count).unwrap_or_default(),
        next_step: raw.last_known_next_step.unwrap_or_default(),
    };
    raw.unwrap_or_default().into_iter().map(note).collect()
}

/// The bot's memory and the owner's last posted message. A missing or unreadable state file yields neither.
fn read_state(tracked: &Tracked) -> (Option<Memory>, Option<Posted>) {
    let path = tracked.repo.join("state").join(format!("{}.json", tracked.target_id));
    let Some(state) = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<StateFile>(&bytes).ok())
    else {
        return (None, None);
    };
    let mut memory = None;
    let mut messages = BTreeMap::new();
    for run in state.runs.into_iter().rev() {
        if memory.is_none() {
            memory = run
                .memories
                .into_iter()
                .flatten()
                .find_map(|blob| memory_of(blob.content, &tracked.user_id));
        }
        for message in run.evidence_messages.into_iter().flatten() {
            if message.user_id.as_deref() == Some(&tracked.user_id) && message.text.as_ref().is_some_and(|t| !t.is_empty()) {
                // Newest run first, so the first copy of a message is its latest version.
                messages.entry(message.ts.clone()).or_insert(message);
            }
        }
    }
    (memory, last_posted(messages.into_values().collect()))
}

fn memory_of(content: Value, user_id: &str) -> Option<Memory> {
    let content: MemoryContent = match content {
        Value::String(json) => serde_json::from_str(&json).ok()?,
        object => serde_json::from_value(object).ok()?,
    };
    let user = content
        .users
        .into_iter()
        .find(|u| u.user.as_ref().and_then(|u| u.id.as_deref()) == Some(user_id))?;
    Some(Memory {
        date: content.memory_date.unwrap_or_default(),
        stats: user.planning_stats.unwrap_or_default().into(),
        open_items: notes(user.open_items),
        coaching: notes(user.coaching_opportunities),
        patterns: notes(user.planning_patterns),
        positive: notes(user.positive_patterns),
    })
}

/// The newest top-level message among the last two days the owner wrote anything.
fn last_posted(messages: Vec<Message>) -> Option<Posted> {
    let zone = jiff::tz::TimeZone::get(crate::clock::TZ).expect("the time zone database is bundled");
    let mut dated: Vec<(f64, String, Message)> = messages
        .into_iter()
        .filter_map(|m| {
            let seconds: f64 = m.ts.parse().ok()?;
            let at = jiff::Timestamp::from_second(seconds as i64).ok()?.to_zoned(zone.clone());
            Some((seconds, at.strftime("%Y-%m-%d %H:%M").to_string(), m))
        })
        .collect();
    dated.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut days: Vec<String> = dated.iter().map(|(_, at, _)| at[..10].to_string()).collect();
    days.dedup();
    let since = days.len().checked_sub(2).map_or(String::new(), |at| days.swap_remove(at));
    dated
        .into_iter()
        .rev()
        .find(|(_, at, m)| at[..10] >= *since && m.thread_ts.as_ref().is_none_or(|t| t.is_empty() || *t == m.ts))
        .map(|(_, at, m)| Posted {
            at,
            text: m.text.unwrap_or_default(),
        })
}

/// Unfinished items of the previous saved plan, then the bot's open items.
fn carry_overs(previous: Option<&Plan>, memory: Option<&Memory>) -> Vec<CarryOver> {
    let mut out = Vec::new();
    if let Some(plan) = previous {
        for (_, entry) in plan.titled().filter(|(_, e)| e.review.status != Status::Done) {
            let note = [&entry.review.next, &entry.review.note, &entry.item.end_state]
                .into_iter()
                .find(|s| !s.is_empty());
            out.push(CarryOver {
                title: entry.item.title.clone(),
                url: entry.item.url.clone(),
                source: CarrySource::Plan(plan.date),
                note: note.cloned().unwrap_or_default(),
            });
        }
    }
    let open = memory
        .into_iter()
        .flat_map(|m| &m.open_items)
        .filter(|n| n.status != "done" && n.status != "dropped");
    out.extend(open.map(|n| CarryOver {
        title: n.description.clone(),
        url: String::new(),
        source: CarrySource::BotMemory,
        note: n.next_step.clone(),
    }));
    out
}
