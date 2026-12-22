//! The window's root: which day and tab are shown, the settings, and the keyboard actions.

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
use planner_core::clock::{self, Reminder};
use planner_core::settings::{AppState, Settings, ThemeChoice};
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
    pub todo: Entity<TodoView>,
    pub review: Entity<ReviewView>,
    pub history: Entity<HistoryView>,
    pub setup: Option<(Entity<SetupView>, Subscription)>,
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
        let store = Store::from_env();
        let (settings, configured, settings_error) = match store.load_settings() {
            Ok(loaded) => (loaded.settings, loaded.configured, None),
            Err(error) => (Settings::default(), false, Some(SharedString::from(error.to_string()))),
        };
        let app_state = store.load_state();
        theme::apply(app_state.theme, window.appearance(), cx);

        let now = clock::now();
        let doc = cx.new(|_| Document::new(store.clone(), now.date()));
        let this = cx.weak_entity();
        let plan = cx.new(|cx| PlanView::new(doc.clone(), this.clone(), window, cx));
        let todo = cx.new(|cx| TodoView::new(doc.clone(), this.clone(), window, cx));
        let review = cx.new(|cx| ReviewView::new(doc.clone(), this.clone(), window, cx));
        let history = cx.new(|_| HistoryView::new(this.clone()));
        let calendar = cx.new(|cx| CalendarState::new(window, cx));
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let subscriptions = vec![
            cx.observe(&doc, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |this, window, cx| {
                theme::apply(this.app_state.theme, window.appearance(), cx)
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
            todo,
            review,
            history,
            setup: None,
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
            this.open_setup(window, cx);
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
        self.todo.update(cx, |view, cx| view.reset(cx));
        self.review.update(cx, |view, _| view.reset_scroll());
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

    pub fn cycle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.app_state.theme = match self.app_state.theme {
            ThemeChoice::System => ThemeChoice::Light,
            ThemeChoice::Light => ThemeChoice::Dark,
            ThemeChoice::Dark => ThemeChoice::System,
        };
        theme::apply(self.app_state.theme, window.appearance(), cx);
        self.save_state();
        cx.notify();
    }

    /// Losing this file only brings back the default theme or one more reminder, so a failure is not reported.
    pub fn save_state(&self) {
        let _ = self.store.save_state(&self.app_state);
    }

    pub fn open_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.setup.is_some() || self.settings_error.is_some() || self.draft.busy || self.grade.busy {
            return;
        }
        let (store, settings, configured) = (self.store.clone(), self.settings.clone(), self.configured);
        let view = cx.new(|cx| SetupView::new(store, settings, configured, window, cx));
        let subscription = cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            this.setup = None;
            this.focus.focus(window, cx);
            if let SetupEvent::Saved(settings) = event {
                this.settings = settings.clone();
                this.configured = true;
                this.grade = GradeState::default();
                this.context = ContextState::default();
                this.load_context(cx);
            }
            cx.notify();
        });
        self.setup = Some((view, subscription));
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

    /// Runs a keyboard action unless the setup dialog is in front.
    fn unless_setup<A: 'static>(
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            if this.setup.is_none() {
                run(this, window, cx);
            }
        })
    }

    fn render_content(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        if self.tab == Tab::History {
            return self.history.clone().into_any_element();
        }
        let doc = self.doc.read(cx);
        if let Some(error) = doc.load_error() {
            let p = Palette::of(cx);
            let message = format!("Não foi possível carregar o plano de {}. {error}", doc.date());
            return div()
                .size_full()
                .flex()
                .justify_center()
                .p(px(20.))
                .child(
                    div()
                        .id("load-error")
                        .test_support()
                        .role(gpui_kit::Role::Alert)
                        .aria_label(SharedString::from(message.clone()))
                        .w_full()
                        .max_w(px(720.))
                        .h_auto()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.))
                        .self_start()
                        .p(px(12.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(p.danger.line)
                        .bg(p.danger.soft)
                        .text_color(p.danger.fg)
                        .text_size(px(13.))
                        .child(div().w_full().child(message))
                        .child(
                            text_button("retry-load", None, "Tentar de novo", Kind::Secondary, cx)
                                .on_click(cx.listener(|this, _, window, cx| this.retry_load(window, cx))),
                        ),
                )
                .into_any_element();
        }
        match self.tab {
            Tab::Plan => self.plan.clone().into_any_element(),
            Tab::Todo => self.todo.clone().into_any_element(),
            Tab::Review => self.review.clone().into_any_element(),
            Tab::History => unreachable!("handled above"),
        }
    }

    /// Removed items and meetings waiting to be put back.
    fn render_toasts(&self, cx: &mut Context<Self>) -> Option<gpui_kit::Div> {
        let p = Palette::of(cx);
        let toasts: Vec<(u64, &'static str)> = self
            .doc
            .read(cx)
            .removals()
            .iter()
            .rev()
            .map(|removal| {
                let text = match removal.removed {
                    planner_core::plan::Removed::Entry { .. } => "Item removido",
                    planner_core::plan::Removed::Meeting { .. } => "Reunião removida",
                };
                (removal.seq, text)
            })
            .collect();
        if toasts.is_empty() {
            return None;
        }
        Some(
            div()
                .absolute()
                .left(px(16.))
                .bottom(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(toasts.into_iter().map(|(seq, text)| {
                    div()
                        .id(("toast", seq))
                        .test_support()
                        .role(gpui_kit::Role::Status)
                        .aria_label(text)
                        .occlude()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .py(px(6.))
                        .pl(px(12.))
                        .pr(px(6.))
                        .rounded(px(8.))
                        .bg(p.inverse)
                        .text_color(p.inverse_fg)
                        .text_size(px(13.))
                        .shadow_lg()
                        .child(text)
                        .child(
                            text_button(("undo", seq), Some("undo"), "Desfazer", Kind::Secondary, cx)
                                .h(px(28.))
                                .px(px(8.))
                                .on_click(cx.listener(move |this, _, _, cx| this.doc.update(cx, |doc, cx| doc.undo(seq, cx)))),
                        )
                })),
        )
    }

    fn update_title(&mut self, window: &mut Window) {
        let title = self.window_title();
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    pub fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clock = clock::now();
        self.remind(cx);
        self.update_title(window);
        cx.notify();
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::of(cx);
        // Copying the plan changes the title at once rather than at the next tick.
        self.update_title(window);
        let top_bar = self.render_top_bar(window, cx);
        let strips = self.render_strips(cx);
        let content = self.render_content(cx);
        let toasts = self.render_toasts(cx);
        let font = Font {
            features: FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])),
            ..gpui_kit::font(theme::SANS)
        };

        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.ground)
            .text_color(p.fg)
            .font(font)
            .text_size(px(14.))
            .line_height(px(20.))
            .on_action(Self::unless_setup::<TabPlan>(cx, |this, window, cx| {
                this.select_tab(Tab::Plan, window, cx)
            }))
            .on_action(Self::unless_setup::<TabTodo>(cx, |this, window, cx| {
                this.select_tab(Tab::Todo, window, cx)
            }))
            .on_action(Self::unless_setup::<TabReview>(cx, |this, window, cx| {
                this.select_tab(Tab::Review, window, cx)
            }))
            .on_action(Self::unless_setup::<TabHistory>(cx, |this, window, cx| {
                this.select_tab(Tab::History, window, cx)
            }))
            .on_action(Self::unless_setup::<CopyMessage>(cx, |this, _, cx| this.copy_current(cx)))
            .on_action(Self::unless_setup::<NewItem>(cx, |this, window, cx| {
                this.select_tab(Tab::Plan, window, cx);
                this.plan.update(cx, |view, cx| view.new_item(window, cx));
            }))
            .on_action(Self::unless_setup::<MoveItemUp>(cx, |this, window, cx| {
                this.move_item(-1, window, cx)
            }))
            .on_action(Self::unless_setup::<MoveItemDown>(cx, |this, window, cx| {
                this.move_item(1, window, cx)
            }))
            .on_action(Self::unless_setup::<PreviousDay>(cx, |this, window, cx| {
                this.step_day(-1, window, cx)
            }))
            .on_action(Self::unless_setup::<NextDay>(cx, |this, window, cx| this.step_day(1, window, cx)))
            .on_action(Self::unless_setup::<GoToday>(cx, |this, window, cx| {
                this.go_to(this.clock.date(), window, cx)
            }))
            .on_action(Self::unless_setup::<OpenSettings>(cx, |this, window, cx| {
                this.open_setup(window, cx)
            }))
            .on_action(Self::unless_setup::<SaveNow>(cx, |this, _, cx| this.save_now(cx)))
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                if this.can_close(window, cx) {
                    cx.quit();
                }
            }))
            // The root's own Tab handling knows about focus traps; a text field must not swallow the key first.
            .on_action(cx.listener(|_, _: &NextField, window, cx| {
                if let Ok(action) = cx.build_action("root::Tab", None) {
                    window.dispatch_action(action, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &PreviousField, window, cx| {
                if let Ok(action) = cx.build_action("root::TabPrev", None) {
                    window.dispatch_action(action, cx);
                }
            }))
            .child(top_bar)
            .children(strips)
            .child(
                // The dialog covers the content only, so the window's own controls stay in reach.
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(content)
                    .children(self.setup.as_ref().map(|(view, _)| view.clone())),
            )
            .children(toasts)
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
            SaveState::Saved => ("salvo", false),
            SaveState::Saving => ("salvando…", false),
            SaveState::Dirty => ("editando…", false),
            SaveState::Failed(_) | SaveState::Conflict => ("Não salvou", true),
        }
    }
}

fn from_calendar(date: jiff1::civil::Date) -> Option<Date> {
    Date::new(date.year(), date.month(), date.day()).ok()
}

fn to_calendar(date: Date) -> Option<jiff1::civil::Date> {
    jiff1::civil::Date::new(date.year(), date.month(), date.day()).ok()
}
