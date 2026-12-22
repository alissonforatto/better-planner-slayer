//! Text inputs bound to one fact in the plan. Typing writes into the [`Document`]; the plan only writes back
//! into an input through [`Field::seed`], which callers use when the plan was replaced, never while typing.

use gpui_kit::base::input::InputBaseState;
use gpui_kit::component::input::{InputEvent, InputModeKind, InputState, TextareaState};
use gpui_kit::{App, AppContext as _, Context, Entity, SharedString, Subscription, Window};
use planner_core::plan::Plan;

use crate::document::Document;

pub struct Field<M: InputModeKind> {
    pub state: Entity<InputBaseState<M>>,
    _changes: Subscription,
}

impl<M: InputModeKind> Field<M> {
    /// Runs `changed` with the new text after every change the owner makes.
    pub fn watch<V: 'static>(
        state: Entity<InputBaseState<M>>,
        window: &mut Window,
        cx: &mut Context<V>,
        changed: impl Fn(&mut V, String, &mut Window, &mut Context<V>) + 'static,
    ) -> Self {
        let _changes = cx.subscribe_in(&state, window, move |view, state, event, window, cx| {
            if let InputEvent::Change = event {
                let text = state.read(cx).value().to_string();
                changed(view, text, window, cx);
            }
        });
        Self { state, _changes }
    }

    /// Writes every change into the plan.
    pub fn bind<V: 'static>(
        state: Entity<InputBaseState<M>>,
        doc: &Entity<Document>,
        window: &mut Window,
        cx: &mut Context<V>,
        apply: impl Fn(&mut Plan, String) + 'static,
    ) -> Self {
        let doc = doc.clone();
        Self::watch(state, window, cx, move |_, text, _, cx| {
            doc.update(cx, |doc, cx| doc.edit(cx, |plan| apply(plan, text)))
        })
    }

    pub fn placeholder(&self, text: &'static str, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| state.set_placeholder(text, window, cx));
    }

    pub fn seed(&self, value: &str, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).value().as_ref() != value {
            self.state.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            state.focus(window, cx);
            let end = state.value().len();
            state.set_selected_range(end..end, cx);
        });
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        use gpui_kit::Focusable as _;
        self.state.read(cx).focus_handle(cx).is_focused(window)
    }
}

pub fn line(value: &str, placeholder: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let (value, placeholder) = (value.to_string(), placeholder.into());
    cx.new(|cx| InputState::new(window, cx).default_value(value).placeholder(placeholder))
}

pub fn area(
    value: &str,
    placeholder: impl Into<SharedString>,
    rows: (usize, usize),
    window: &mut Window,
    cx: &mut App,
) -> Entity<TextareaState> {
    let (value, placeholder) = (value.to_string(), placeholder.into());
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(rows.0, rows.1)
            .default_value(value)
            .placeholder(placeholder)
    })
}

/// Keeps a minutes input to a whole number of at most four digits.
pub fn digits(text: &str, _: &mut App) -> bool {
    text.len() <= 4 && text.chars().all(|c| c.is_ascii_digit())
}
