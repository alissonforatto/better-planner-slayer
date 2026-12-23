//! The window's root: which day and tab are shown, the settings, and the keyboard actions.

use planner_core::i18n::tr;
use std::time::Duration;

use gpui_kit::component::TitleBar;
use gpui_kit::component::calendar::{CalendarEvent, CalendarState, Date as CalendarDate};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, Entity, FocusHandle, Font, FontFeatures, SharedString, Subscription, SystemNotificationResponse, Task,
    TestSupportExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};
use jiff::ToSpan as _;
use jiff::civil::{Date, DateTime};
use planner_core::clock::{self, DeadlineState, Reminder};
use planner_core::settings::{AppState, Settings, Sidebar, ThemeChoice};
use planner_core::store::Store;

use crate::assist::{ContextState, DraftState, GradeState, REMINDER_TAG};
use crate::document::{Document, SaveState};
use crate::history::HistoryView;
use crate::keys::*;
use crate::plan::PlanView;
use crate::review::ReviewView;
use crate::setup::{SetupEvent, SetupView};
use crate::theme::{self, Palette};
use crate::todo::TodoView;
use crate::widgets::{Kind, text_button};

mod view;

const TICK: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Plan,
    Todo,
    Review,
    History,
}

pub struct Workspace {
    pub store: Store,
    pub doc: Entity<Document>,
    pub settings: Settings,
    pub configured: bool,
    /// Set when the settings file cannot be read; it is then never rewritten.
    pub settings_error: Option<SharedString>,
    pub app_state: AppState,
    pub tab: Tab,
    pub clock: DateTime,
    pub context: ContextState,
    pub grade: GradeState,
    pub draft: DraftState,
    /// Counts day changes, so an answer for a day no longer shown is dropped.
    pub day_seq: u64,
    pub copy_feedback: Option<(bool, Task<()>)>,
    pub plan: Entity<PlanView>,
    todo: Option<Entity<TodoView>>,
    review: Option<Entity<ReviewView>>,
    pub history: Entity<HistoryView>,
    pub setup: Option<(Entity<SetupView>, Subscription)>,
    /// Whether the settings page is the one on screen. Its view outlives this while it holds unsaved edits.
    settings_open: bool,
    pub calendar: Entity<CalendarState>,
    pub calendar_open: bool,

    pub reminder: Option<(Date, Reminder)>,
    title: String,
    focus: FocusHandle,
    pub tab_focus: [FocusHandle; 4],
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

pub fn open(cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(860.)), cx))),
        window_min_size: Some(size(px(480.), px(600.))),
        titlebar: Some(TitlebarOptions {
            title: Some("PLANNERSLAYER".into()),
            ..TitleBar::title_bar_options()
        }),
        app_id: Some("plannerslayer".into()),
        ..TitleBar::window_options()
    };
    gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Workspace::new(window, cx))).detach();
}

impl Workspace {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        if std::env::var_os("PLANNERSLAYER_LOG_GPU").is_some() {
            if let Some(gpu) = window.gpu_specs() {
                eprintln!(
                    "Renderer: {} ({}, software={})",
                    gpu.device_name, gpu.driver_name, gpu.is_software_emulated
                );
            } else {
                eprintln!("Renderer: unavailable");
            }
        }
        let store = Store::from_env();
        let (settings, configured, settings_error) = match store.load_settings() {
            Ok(loaded) => (loaded.settings, loaded.configured, None),
            Err(error) => (Settings::default(), false, Some(SharedString::from(error.to_string()))),
        };
        let app_state = store.load_state();
        theme::apply(app_state.theme, app_state.sidebar, window.appearance(), cx);

        let now = clock::now();
        let doc = cx.new(|_| Document::new(store.clone(), now.date()));
        let this = cx.weak_entity();
        let plan = cx.new(|cx| PlanView::new(doc.clone(), this.clone(), window, cx));
        let history = cx.new(|_| HistoryView::new(this.clone()));
        let calendar = cx.new(|cx| CalendarState::new(window, cx));
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let subscriptions = vec![
            cx.observe(&doc, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |this, window, cx| {
                theme::apply(this.app_state.theme, this.app_state.sidebar, window.appearance(), cx)
            }),
            cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
            cx.subscribe_in(&calendar, window, |this, _, event, window, cx| {
                let CalendarEvent::Selected(CalendarDate::Single(Some(date))) = event else {
                    return;
                };
                this.calendar_open = false;
                if let Some(date) = from_calendar(*date) {
                    this.go_to(date, window, cx);
                }
            }),
        ];

        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.can_close(window, cx)).unwrap_or(true)
        });
        let quitting = cx.on_app_quit(|this: &mut Self, cx| {
            // Too late to stop the quit, so this is only the last attempt; closing and Ctrl+Q check first.
            let _ = this.doc.update(cx, |doc, cx| doc.flush(cx));
            async {}
        });

        let handle = window.window_handle();
        let weak = cx.weak_entity();
        cx.on_system_notification_response(move |response: SystemNotificationResponse, cx| {
            if response.tag.as_ref() != REMINDER_TAG {
                return;
            }
            cx.activate(true);
            let weak = weak.clone();
            handle
                .update(cx, |_, window, cx| {
                    window.activate_window();
                    weak.update(cx, |this, cx| {
                        this.select_tab(Tab::Plan, window, cx);
                        this.go_to(clock::today(), window, cx);
                    })
                    .ok();
                })
                .ok();
        });

        let tasks = vec![
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if this.update_in(cx, |this, window, cx| this.tick(window, cx)).is_err() {
                        break;
                    }
                }
            }),
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(POLL).await;
                    if this
                        .update(cx, |this, cx| this.doc.update(cx, |doc, cx| doc.check_disk(cx)))
                        .is_err()
                    {
                        break;
                    }
                }
            }),
        ];

        let mut this = Self {
            store,
            doc,
            settings,
            configured,
            settings_error,
            app_state,
            tab: Tab::Plan,
            clock: now,
            context: ContextState::default(),
            grade: GradeState::default(),
            draft: DraftState::default(),
            day_seq: 0,
            copy_feedback: None,
            plan,
            todo: None,
            review: None,
            history,
            setup: None,
            settings_open: false,
            calendar,
            calendar_open: false,

            reminder: None,
            title: String::new(),
            focus,
            tab_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            _tasks: tasks,
            _subscriptions: subscriptions.into_iter().chain([quitting]).collect(),
        };
        this.load_context(cx);
        this.tick(window, cx);
        if !this.configured && this.settings_error.is_none() {
            this.show_settings(false, window, cx);
        }
        this
    }

    pub fn is_today(&self, cx: &App) -> bool {
        self.doc.read(cx).date() == self.clock.date()
    }

    pub fn copied_today(&self) -> bool {
        self.app_state.copied_on == Some(self.clock.date())
    }

    pub fn select_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_settings(window, cx);
        if self.tab != tab {
            self.tab = tab;
            self.copy_feedback = None;
            // The field that had focus is no longer on screen.
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    /// Moves to another day. Refused while the shown one cannot be saved.
    pub fn go_to(&mut self, date: Date, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_settings(window, cx);
        if date == self.doc.read(cx).date() {
            return;
        }
        if !self.doc.update(cx, |doc, cx| doc.open_day(date, cx)) {
            cx.notify();
            return;
        }
        // Before the rows are rebuilt, so the caret does not carry over into another day's item.
        self.focus.focus(window, cx);
        self.day_changed(window, cx);
    }

    pub fn retry_load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.doc.update(cx, |doc, cx| doc.reload(cx));
        self.day_changed(window, cx);
    }

    /// Everything that belonged to the previous day goes, except the notes typed for the AI draft.
    fn day_changed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.day_seq += 1;
        self.grade = GradeState::default();
        self.draft = DraftState::default();
        self.copy_feedback = None;
        self.plan.update(cx, |view, _| view.reset_scroll());
        if let Some(todo) = &self.todo {
            todo.update(cx, |view, cx| view.reset(cx));
        }
        if let Some(review) = &self.review {
            review.update(cx, |view, _| view.reset_scroll());
        }
        self.context.value = None;
        self.load_context(cx);
        cx.notify();
    }

    fn step_day(&mut self, days: i64, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(date) = self.doc.read(cx).date().checked_add(days.days()) {
            self.go_to(date, window, cx);
        }
    }

    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self.doc.update(cx, |doc, cx| {
            let _ = doc.flush(cx);
        });
    }

    /// Whether closing loses nothing. A failed save keeps the window open, with the error on screen.
    pub fn can_close(&mut self, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let saved = self.doc.update(cx, |doc, cx| doc.flush(cx)).is_ok();
        cx.notify();
        saved
    }

    pub fn select_theme(&mut self, choice: ThemeChoice, sidebar: Sidebar, window: &mut Window, cx: &mut Context<Self>) {
        self.app_state.theme = choice;
        self.app_state.sidebar = sidebar;
        theme::apply(self.app_state.theme, self.app_state.sidebar, window.appearance(), cx);
        self.save_state();
        cx.notify();
    }

    /// Losing this file only brings back the default theme or one more reminder, so a failure is not reported.
    pub fn save_state(&self) {
        let _ = self.store.save_state(&self.app_state);
    }

    pub(super) fn settings_page(&self, cx: &App) -> Option<Entity<SetupView>> {
        let (view, _) = self.setup.as_ref()?;
        (self.settings_open && view.read(cx).is_page()).then(|| view.clone())
    }

    /// Takes the settings page off screen. Unsaved edits wait there until they are saved or cancelled.
    fn leave_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.settings_page(cx) else { return };
        self.settings_open = false;
        if !view.read(cx).has_unsaved(cx) {
            self.setup = None;
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub fn open_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_settings(true, window, cx);
    }

    fn show_settings(&mut self, standard: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_error.is_some() || self.draft.busy || self.grade.busy || self.grade.improving {
            return;
        }
        if let Some((view, _)) = &self.setup {
            // Back to a page that was left with unsaved edits.
            if standard && !self.settings_open && view.read(cx).is_page() {
                self.settings_open = true;
                view.clone().update(cx, |view, cx| view.resume(window, cx));
                cx.notify();
            }
            return;
        }
        let (store, settings) = (self.store.clone(), self.settings.clone());
        let view = cx.new(|cx| SetupView::new(self.doc.clone(), store, settings, standard, self.app_state.theme, window, cx));
        let subscription = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            if let SetupEvent::Theme(choice, sidebar) = event {
                this.select_theme(*choice, *sidebar, window, cx);
                return;
            }
            this.setup = None;
            // A save can finish after the page was left; the caret then stays where it is.
            if std::mem::take(&mut this.settings_open) || !standard {
                this.focus.focus(window, cx);
            }
            if let SetupEvent::Saved(settings) = event {
                this.settings = settings.clone();
                this.configured = true;
                this.grade = GradeState::default();
                this.context.value = None;
                this.context.refreshed_at = None;
                this.load_context(cx);
            }
            cx.notify();
        });
        self.setup = Some((view, subscription));
        self.settings_open = standard;
        cx.notify();
    }

    pub fn toggle_calendar(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.calendar_open = open;
        if open {
            let date = self.doc.read(cx).date();
            self.calendar.update(cx, |calendar, cx| {
                calendar.set_date(CalendarDate::Single(to_calendar(date)), window, cx)
            });
        }
        cx.notify();
    }

    /// Runs a keyboard action on the plan's pages, not over settings or first-time setup.
    fn unless_setup<A: 'static>(
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            if !this.in_wizard(cx) && this.settings_page(cx).is_none() {
                run(this, window, cx);
            }
        })
    }

    /// Runs a keyboard action that also leaves the settings page, such as switching tabs.
    fn unless_wizard<A: 'static>(
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            if !this.in_wizard(cx) {
                run(this, window, cx);
            }
        })
    }

    fn in_wizard(&self, cx: &App) -> bool {
        self.setup.as_ref().is_some_and(|(view, _)| !view.read(cx).is_page())
    }

    fn update_title(&mut self, window: &mut Window) {
        let title = self.window_title();
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    pub fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.clock;
        self.clock = clock::now();
        self.remind(cx);
        self.update_title(window);
        if previous.date() != self.clock.date()
            || (self.is_today(cx)
                && !self.copied_today()
                && DeadlineState::at(previous.time()).label() != DeadlineState::at(self.clock.time()).label())
        {
            cx.notify();
        }
    }
}

impl Workspace {
    fn move_item(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == Tab::Plan {
            self.plan.update(cx, |view, cx| view.move_focused(by, window, cx));
        }
    }

    pub fn save_state_label(&self, cx: &App) -> (&'static str, bool) {
        match self.doc.read(cx).save_state() {
            SaveState::Saved => (tr("salvo", "saved"), false),
            SaveState::Saving => (tr("salvando…", "saving…"), false),
            SaveState::Dirty => (tr("editando…", "editing…"), false),
            SaveState::Failed(_) | SaveState::Conflict => (tr("Não salvou", "Save failed"), true),
        }
    }
}

fn from_calendar(date: jiff1::civil::Date) -> Option<Date> {
    Date::new(date.year(), date.month(), date.day()).ok()
}

fn to_calendar(date: Date) -> Option<jiff1::civil::Date> {
    jiff1::civil::Date::new(date.year(), date.month(), date.day()).ok()
}
