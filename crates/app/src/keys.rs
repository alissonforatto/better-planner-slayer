//! Every keyboard shortcut. Each is also bound inside text fields, so it works while typing.

use gpui_kit::{App, KeyBinding, actions};

actions!(
    planner,
    [
        TabPlan,
        TabTodo,
        TabReview,
        TabHistory,
        CopyMessage,
        NewItem,
        MoveItemUp,
        MoveItemDown,
        PreviousDay,
        NextDay,
        GoToday,
        OpenSettings,
        SaveNow,
        Quit,
        NextField,
        PreviousField,
        Dismiss
    ]
);

/// A shortcut on Ctrl, or Cmd on a Mac.
macro_rules! primary {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

pub fn bind(cx: &mut App) {
    for context in [None, Some("Input")] {
        cx.bind_keys([
            KeyBinding::new(primary!("1"), TabPlan, context),
            KeyBinding::new(primary!("2"), TabTodo, context),
            KeyBinding::new(primary!("3"), TabReview, context),
            KeyBinding::new(primary!("4"), TabHistory, context),
            KeyBinding::new(primary!("enter"), CopyMessage, context),
            KeyBinding::new(primary!("n"), NewItem, context),
            KeyBinding::new("alt-up", MoveItemUp, context),
            KeyBinding::new("alt-down", MoveItemDown, context),
            KeyBinding::new(primary!("pageup"), PreviousDay, context),
            KeyBinding::new(primary!("pagedown"), NextDay, context),
            KeyBinding::new(primary!("t"), GoToday, context),
            KeyBinding::new(primary!(","), OpenSettings, context),
            KeyBinding::new(primary!("s"), SaveNow, context),
            KeyBinding::new(primary!("q"), Quit, context),
        ]);
    }
    // A multi-line field would otherwise type the tab instead of moving on.
    cx.bind_keys([
        KeyBinding::new("tab", NextField, Some("Input")),
        KeyBinding::new("shift-tab", PreviousField, Some("Input")),
        KeyBinding::new("escape", Dismiss, Some("Setup")),
        KeyBinding::new("escape", Dismiss, Some("Setup > Input")),
    ]);
}
