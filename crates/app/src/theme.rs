//! Colors by meaning, light and dark. Views read [`Palette`]; the component library gets the same values.

use gpui_kit::component::{Theme, ThemeMode, input::CursorBlink};
use gpui_kit::{App, Background, Global, Hsla, WindowAppearance, linear_color_stop, linear_gradient, px, rgb};
use planner_core::settings::ThemeChoice;

pub const SANS: &str = "Geist";
pub const MONO: &str = "Geist Mono";

/// Foreground, soft background and border of one status color.
#[derive(Clone, Copy, PartialEq)]
pub struct Tone {
    pub fg: Hsla,
    pub soft: Hsla,
    pub line: Hsla,
}

/// The message preview mimics Slack, so it has its own colors.
#[derive(Clone, Copy)]
pub struct SlackColors {
    pub bg: Hsla,
    pub fg: Hsla,
    pub muted: Hsla,
    pub link: Hsla,
    pub code: Hsla,
    pub code_bg: Hsla,
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub ground: Hsla,
    pub surface: Hsla,
    /// Inside of a text field.
    pub field: Hsla,
    pub hover: Hsla,
    pub inverse: Hsla,
    pub inverse_fg: Hsla,
    pub fg: Hsla,
    pub muted: Hsla,
    pub subtle: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_fg: Hsla,
    pub focus: Hsla,
    /// Selected or suggested, in the accent color.
    pub accented: Tone,
    pub danger: Tone,
    pub warn: Tone,
    pub ok: Tone,
    pub neutral: Tone,
    pub slack: SlackColors,
}

impl Global for Palette {}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn tone(fg: u32, soft: u32, line: u32) -> Tone {
    Tone {
        fg: c(fg),
        soft: c(soft),
        line: c(line),
    }
}

impl Palette {
    pub fn of(cx: &App) -> Self {
        *cx.global::<Self>()
    }

    fn light() -> Self {
        Self {
            dark: false,
            ground: c(0xffffff),
            surface: c(0xfafafa),
            field: c(0xffffff),
            hover: c(0xf4f4f5),
            inverse: c(0x18181b),
            inverse_fg: c(0xfafafa),
            fg: c(0x18181b),
            muted: c(0x52525b),
            subtle: c(0x6a6a73),
            line: c(0xe4e4e7),
            line_strong: c(0x8f8f98),
            accent: c(0x13743c),
            accent_hover: c(0x10602f),
            accent_fg: c(0xffffff),
            focus: c(0x13743c),
            accented: tone(0x10602f, 0xe3f7e9, 0x98d9ac),
            danger: tone(0xb91c1c, 0xfef2f2, 0xfecaca),
            warn: tone(0xa16207, 0xfefce8, 0xfde68a),
            ok: tone(0x15803d, 0xf0fdf4, 0xbbf7d0),
            neutral: tone(0x52525b, 0xf4f4f5, 0xe4e4e7),
            slack: SlackColors {
                bg: c(0xffffff),
                fg: c(0x1d1c1d),
                muted: c(0x616061),
                link: c(0x146535),
                code: c(0xc01343),
                code_bg: c(0xf8f8f8),
            },
        }
    }

    pub fn workspace_background(&self) -> Background {
        if !self.dark {
            return self.ground.into();
        }
        linear_gradient(145., linear_color_stop(rgb(0x19332f), 0.), linear_color_stop(self.ground, 1.))
    }

    fn dark() -> Self {
        Self {
            dark: true,
            ground: c(0x11191e),
            surface: c(0x202e34),
            field: c(0x19262b),
            hover: c(0x2c3d42),
            inverse: c(0xf1f7f5),
            inverse_fg: c(0x18181b),
            fg: c(0xf1f7f5),
            muted: c(0xb8c9c8),
            subtle: c(0xa2b6b6),
            line: c(0x37494e),
            line_strong: c(0x758e91),
            accent: c(0x13743c),
            accent_hover: c(0x158044),
            accent_fg: c(0xffffff),
            focus: c(0x7dec9f),
            accented: tone(0x7dec9f, 0x183e31, 0x327655),
            danger: tone(0xf87171, 0x392326, 0x5c2a2c),
            warn: tone(0xfbbf24, 0x342d1b, 0x5c4a14),
            ok: tone(0x4ade80, 0x15372b, 0x29624b),
            neutral: tone(0xb8c9c8, 0x2c3d42, 0x37494e),
            slack: SlackColors {
                bg: c(0x1a1d21),
                fg: c(0xd1d2d3),
                muted: c(0xababad),
                link: c(0x62d88e),
                code: c(0xe8912d),
                code_bg: c(0x222529),
            },
        }
    }
}

/// Applies the owner's choice, or the desktop's appearance when they made none.
pub fn apply(choice: ThemeChoice, system: WindowAppearance, cx: &mut App) {
    let dark = match choice {
        ThemeChoice::Light => false,
        ThemeChoice::Dark => true,
        ThemeChoice::System => matches!(system, WindowAppearance::Dark | WindowAppearance::VibrantDark),
    };
    let p = if dark { Palette::dark() } else { Palette::light() };
    cx.set_global(p);
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
        theme.cursor_blink = CursorBlink::steady();
        theme.font_family = SANS.into();
        theme.mono_font_family = MONO.into();
        // The rem size. Views set their own text sizes; 16 keeps spacing on the same scale as the web app.
        theme.font_size = px(16.);
        theme.radius = px(6.);
        theme.radius_lg = px(16.);
        let colors = &mut theme.colors;
        colors.title_bar = p.ground;
        colors.title_bar_border = p.line;
        colors.background = p.ground;
        colors.foreground = p.fg;
        colors.muted = p.hover;
        colors.muted_foreground = p.subtle;
        colors.accent = p.accented.soft;
        colors.accent_foreground = p.accented.fg;
        colors.secondary = p.hover;
        colors.secondary_hover = p.hover;
        colors.secondary_active = p.hover;
        colors.secondary_foreground = p.fg;
        colors.border = p.line;
        colors.input = p.line_strong;
        colors.ring = p.focus;
        colors.caret = p.focus;
        colors.selection = p.accent.opacity(0.28);
        colors.primary = p.accent;
        colors.primary_hover = p.accent_hover;
        colors.primary_active = p.accent_hover;
        colors.primary_foreground = p.accent_fg;
        colors.button_primary = p.accent;
        colors.button_primary_hover = p.accent_hover;
        colors.button_primary_active = p.accent_hover;
        colors.button_primary_foreground = p.accent_fg;
        colors.danger = p.danger.fg;
        colors.popover = p.surface;
        colors.popover_foreground = p.fg;
        colors.scrollbar_thumb = p.line_strong.opacity(0.5);
        colors.scrollbar_thumb_hover = p.line_strong;
    });
    cx.refresh_windows();
}
