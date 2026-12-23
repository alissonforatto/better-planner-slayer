//! The shown day's plan: the only place that changes it and writes it to disk.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, EventEmitter, SharedString, Task};
use jiff::civil::Date;
use planner_core::checks::{Pending, check_plan};
use planner_core::i18n::{Language, language};
use planner_core::plan::{Plan, Removed, RowId};
use planner_core::store::{Loaded, Revision, Store, StoreError};

const DEBOUNCE: Duration = Duration::from_millis(700);
const UNDO_WINDOW: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveState {
    Saved,
    Dirty,
    Saving,
    Failed(SharedString),
    /// The file changed outside the app while there was something to save. Nothing is written until the owner picks.
    Conflict,
}

pub enum DocumentEvent {
    /// Something inside the plan changed. Inputs keep their text.
    Edited,
    /// The whole plan was swapped: inputs are rebuilt from it.
    Replaced,
}

/// What this day's writes share. Holding the lock is what keeps two saves from overlapping, and `written` is what
/// keeps an older snapshot from landing after a newer one.
struct Disk {
    revision: Revision,
    written: u64,
}

type SharedDisk = Arc<Mutex<Disk>>;

fn lock(disk: &SharedDisk) -> MutexGuard<'_, Disk> {
    disk.lock().unwrap_or_else(PoisonError::into_inner)
}

fn write(store: &Store, disk: &SharedDisk, plan: &Plan, generation: u64) -> Result<(), StoreError> {
    let mut disk = lock(disk);
    if generation > disk.written {
        disk.revision = store.save(plan, &disk.revision)?;
        disk.written = generation;
    }
    Ok(())
}

enum Content {
    Open {
        plan: Arc<Plan>,
        disk: SharedDisk,
    },
    /// The file exists and cannot be read: there is no plan to edit, so nothing can overwrite it.
    Unreadable(SharedString),
}

pub struct Removal {
    pub seq: u64,
    pub removed: Removed,
    _expiry: Task<()>,
}

pub struct Document {
    store: Store,
    date: Date,
    content: Content,
    grade_signature: OnceCell<String>,
    positions: OnceCell<HashMap<RowId, usize>>,
    checks: RefCell<Option<(Language, Rc<Pending>)>>,
    save: SaveState,
    generation: u64,
    debounce: Option<Task<()>>,
    checking: bool,
    removals: Vec<Removal>,
    next_removal: u64,
}

impl EventEmitter<DocumentEvent> for Document {}

impl Document {
    pub fn new(store: Store, date: Date) -> Self {
        let mut document = Self {
            content: Content::Unreadable(SharedString::default()),
            grade_signature: OnceCell::new(),
            positions: OnceCell::new(),
            checks: RefCell::default(),
            save: SaveState::Saved,
            generation: 0,
            debounce: None,
            checking: false,
            removals: Vec::new(),
            next_removal: 0,
            date,
            store,
        };
        document.content = document.read();
        document
    }

    pub fn date(&self) -> Date {
        self.date
    }

    fn invalidate_plan_caches(&mut self) {
        self.positions.take();
        self.checks.take();
        self.grade_signature.take();
    }

    pub fn grade_is_stale(&self, signature: &str) -> bool {
        self.plan()
            .is_some_and(|plan| self.grade_signature.get_or_init(|| plan.grade_signature()) != signature)
    }

    /// Shared by editor rows, pending links and focus jumps for this revision.
    pub fn position(&self, id: RowId) -> Option<usize> {
        let plan = self.plan()?;
        self.positions
            .get_or_init(|| plan.entries.iter().enumerate().map(|(index, entry)| (entry.id, index)).collect())
            .get(&id)
            .copied()
    }

    pub fn checks(&self) -> Rc<Pending> {
        let locale = language();
        let mut cache = self.checks.borrow_mut();
        if let Some((cached_locale, pending)) = &*cache
            && *cached_locale == locale
        {
            return pending.clone();
        }
        let pending = Rc::new(self.plan().map(check_plan).unwrap_or_default());
        *cache = Some((locale, pending.clone()));
        pending
    }

    pub fn snapshot(&self) -> Option<Arc<Plan>> {
        match &self.content {
            Content::Open { plan, .. } => Some(Arc::clone(plan)),
            Content::Unreadable(_) => None,
        }
    }

    pub fn plan(&self) -> Option<&Plan> {
        match &self.content {
            Content::Open { plan, .. } => Some(plan),
            Content::Unreadable(_) => None,
        }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn pristine(&self) -> bool {
        matches!(&self.content, Content::Open { disk, .. } if !lock(disk).revision.exists()) && self.save == SaveState::Saved
    }

    pub fn refresh_default_greeting(&mut self, previous: &str, cx: &mut Context<Self>) {
        if self.pristine()
            && let Content::Open { plan, .. } = &mut self.content
            && plan.greeting == previous
        {
            Arc::make_mut(plan).greeting = planner_core::plan::default_greeting().into();
            self.invalidate_plan_caches();
            cx.emit(DocumentEvent::Replaced);
            cx.notify();
        }
    }

    pub fn load_error(&self) -> Option<&SharedString> {
        match &self.content {
            Content::Open { .. } => None,
            Content::Unreadable(error) => Some(error),
        }
    }

    pub fn save_state(&self) -> &SaveState {
        &self.save
    }

    pub fn removals(&self) -> &[Removal] {
        &self.removals
    }

    pub fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Plan)) {
        let Content::Open { plan, .. } = &mut self.content else { return };
        change(Arc::make_mut(plan));
        self.touched(cx);
        cx.emit(DocumentEvent::Edited);
    }

    /// Swaps in another plan for the same day (an AI draft, or its undo) and saves it.
    pub fn replace(&mut self, new: Plan, cx: &mut Context<Self>) {
        let Content::Open { plan, .. } = &mut self.content else { return };
        *plan = Arc::new(new);
        self.removals.clear();
        self.touched(cx);
        cx.emit(DocumentEvent::Replaced);
    }

    fn touched(&mut self, cx: &mut Context<Self>) {
        self.invalidate_plan_caches();
        self.generation += 1;
        if self.save != SaveState::Conflict {
            self.save = SaveState::Dirty;
            self.debounce = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DEBOUNCE).await;
                this.update(cx, |this, cx| this.save_in_background(cx)).ok();
            }));
        }
        cx.notify();
    }

    fn save_in_background(&mut self, cx: &mut Context<Self>) {
        if matches!(self.save, SaveState::Saved | SaveState::Conflict) {
            return;
        }
        let Content::Open { plan, disk } = &self.content else { return };
        let (store, plan, disk, generation) = (self.store.clone(), plan.clone(), disk.clone(), self.generation);
        self.save = SaveState::Saving;
        cx.notify();
        let written = disk.clone();
        let task = cx.background_spawn(async move { write(&store, &written, &plan, generation) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let same_day = matches!(&this.content, Content::Open { disk: current, .. } if Arc::ptr_eq(current, &disk));
                // A success that newer edits have overtaken leaves them marked dirty.
                if same_day && (result.is_err() || generation == this.generation) {
                    this.settle(result);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn settle(&mut self, result: Result<(), StoreError>) {
        self.save = match result {
            Ok(()) => SaveState::Saved,
            Err(StoreError::Conflict(_)) => SaveState::Conflict,
            Err(error) => SaveState::Failed(error.to_string().into()),
        };
    }

    /// Writes what is pending before returning. Waits for a save already running.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> Result<(), SharedString> {
        self.debounce = None;
        if self.save == SaveState::Saved {
            return Ok(());
        }
        let Content::Open { plan, disk } = &self.content else {
            return Ok(());
        };
        if self.save != SaveState::Conflict {
            let result = write(&self.store, disk, plan, self.generation);
            self.settle(result);
            cx.notify();
        }
        match &self.save {
            SaveState::Failed(error) => Err(error.clone()),
            SaveState::Conflict => Err(StoreError::Conflict(self.date).to_string().into()),
            _ => Ok(()),
        }
    }

    /// Shows another day. Stays put, and returns false, when this one cannot be saved.
    pub fn open_day(&mut self, date: Date, cx: &mut Context<Self>) -> bool {
        if self.flush(cx).is_err() {
            return false;
        }
        self.date = date;
        self.reload(cx);
        true
    }

    /// Takes the plan as the disk has it, dropping anything unsaved.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let content = self.read();
        self.show(content, cx);
    }

    fn read(&self) -> Content {
        self.content_of(self.store.load(self.date))
    }

    fn content_of(&self, loaded: Result<Loaded, StoreError>) -> Content {
        match loaded {
            Ok(Loaded { plan, revision }) => Content::Open {
                plan: Arc::new(plan),
                disk: Arc::new(Mutex::new(Disk {
                    revision,
                    written: self.generation,
                })),
            },
            Err(error) => Content::Unreadable(error.to_string().into()),
        }
    }

    fn show(&mut self, content: Content, cx: &mut Context<Self>) {
        self.invalidate_plan_caches();
        self.content = content;
        self.save = SaveState::Saved;
        self.debounce = None;
        self.removals.clear();
        cx.emit(DocumentEvent::Replaced);
        cx.notify();
    }

    /// Writes this app's version over whatever the other program saved.
    pub fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let Content::Open { disk, .. } = &self.content else { return };
        match self.store.revision(self.date) {
            Ok(revision) => {
                lock(disk).revision = revision;
                self.generation += 1;
                self.save = SaveState::Dirty;
                let _ = self.flush(cx);
            }
            Err(error) => self.save = SaveState::Failed(error.to_string().into()),
        }
        cx.notify();
    }

    /// Looks, off the UI thread, for a change made by another program.
    pub fn check_disk(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        let (store, date) = (self.store.clone(), self.date);
        let disk = match &self.content {
            Content::Open { disk, .. } => Some(disk.clone()),
            Content::Unreadable(_) => None,
        };
        let seen = disk.clone();
        let task = cx.background_spawn(async move {
            match &seen {
                Some(disk) => {
                    // Under the lock, so one of our own saves in progress is never mistaken for someone else's.
                    let disk = lock(disk);
                    match store.revision(date) {
                        Ok(now) if now != disk.revision => Some(store.load(date)),
                        _ => None,
                    }
                }
                None => store.load(date).ok().map(Ok),
            }
        });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                this.checking = false;
                if let Some(found) = found {
                    this.changed_on_disk(date, disk, found, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn changed_on_disk(&mut self, date: Date, seen: Option<SharedDisk>, found: Result<Loaded, StoreError>, cx: &mut Context<Self>) {
        let current = match &self.content {
            Content::Open { disk, .. } => Some(disk),
            Content::Unreadable(_) => None,
        };
        let same_content = match (current, &seen) {
            (Some(current), Some(seen)) => Arc::ptr_eq(current, seen),
            (None, None) => true,
            _ => false,
        };
        if date != self.date || !same_content {
            return;
        }
        if let (Some(current), Ok(loaded)) = (current, &found) {
            // A save of ours may have landed since the look.
            if loaded.revision == lock(current).revision {
                return;
            }
        }
        // A deleted file never takes what is on screen with it without a click.
        let deleted = current.is_some() && matches!(&found, Ok(loaded) if !loaded.revision.exists());
        if self.save != SaveState::Saved || deleted {
            self.debounce = None;
            self.save = SaveState::Conflict;
            cx.notify();
            return;
        }
        let content = self.content_of(found);
        self.show(content, cx);
    }

    /// Takes something out of the plan and holds it for a few seconds so it can be put back.
    pub fn remove(&mut self, cx: &mut Context<Self>, take: impl FnOnce(&mut Plan) -> Option<Removed>) {
        let mut removed = None;
        self.edit(cx, |plan| removed = take(plan));
        let Some(removed) = removed else { return };
        self.next_removal += 1;
        let seq = self.next_removal;
        let expiry = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(UNDO_WINDOW).await;
            this.update(cx, |this, cx| {
                this.removals.retain(|removal| removal.seq != seq);
                cx.notify();
            })
            .ok();
        });
        self.removals.push(Removal {
            seq,
            removed,
            _expiry: expiry,
        });
    }

    pub fn undo(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some(at) = self.removals.iter().position(|removal| removal.seq == seq) else {
            return;
        };
        let removal = self.removals.remove(at);
        self.edit(cx, |plan| plan.restore(removal.removed));
    }
}
