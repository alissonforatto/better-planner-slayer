//! Colors by meaning, light and dark. Views read [`Palette`]; the component library gets the same values.

use gpui_kit::component::{Theme, ThemeMode, input::CursorBlink};
use gpui_kit::{App, Background, Global, Hsla, WindowAppearance, linear_color_stop, linear_gradient, px, rgb};
use planner_core::settings::{Sidebar, ThemeChoice};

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
    pub style: ThemeChoice,
    pub sidebar: Sidebar,
    pub font: &'static str,
    pub radius: f32,
    wash: Option<Hsla>,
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
    /// Outline of a field or a secondary button: visible, but quieter than the text inside.
    pub control_line: Hsla,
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
            sidebar: Sidebar::Theme,
            style: ThemeChoice::Light,
            font: SANS,
            radius: 6.,
            wash: None,
            ground: c(0xf3f5f4),
            surface: c(0xffffff),
            field: c(0xffffff),
            hover: c(0xebefed),
            inverse: c(0x18181b),
            inverse_fg: c(0xfafafa),
            fg: c(0x18181b),
            muted: c(0x4b5450),
            subtle: c(0x5e6763),
            line: c(0xdde3e0),
            line_strong: c(0x858f8a),
            control_line: c(0xb3bdb8),
            accent: c(0x13743c),
            accent_hover: c(0x10602f),
            accent_fg: c(0xffffff),
            focus: c(0x13743c),
            accented: tone(0x10602f, 0xe3f7e9, 0x98d9ac),
            danger: tone(0xb91c1c, 0xfef2f2, 0xfecaca),
            warn: tone(0xa16207, 0xfefce8, 0xfde68a),
            ok: tone(0x15803d, 0xf0fdf4, 0xbbf7d0),
            neutral: tone(0x4b5450, 0xebefed, 0xdde3e0),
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

    pub fn left_panel(self) -> bool {
        match self.sidebar {
            Sidebar::Left => true,
            Sidebar::Right => false,
            Sidebar::Theme => matches!(self.style, ThemeChoice::Nord | ThemeChoice::Matrix | ThemeChoice::Blueprint),
        }
    }
    pub fn compact(self) -> bool {
        matches!(self.style, ThemeChoice::Matrix | ThemeChoice::Cyberpunk | ThemeChoice::Blueprint)
    }
    pub fn heading(self, title: &str) -> String {
        use ThemeChoice::*;
        match self.style {
            Matrix => format!("> {}", title.to_uppercase()),
            Cyberpunk => format!("// {}", title.to_uppercase()),
            Blueprint => title.to_uppercase(),
            _ => title.to_string(),
        }
    }
    /// Light surfaces lift off the ground with a soft shadow; dark and compact themes use their borders alone.
    pub fn raised(&self) -> bool {
        !self.dark && !self.compact()
    }
    pub fn panel_radius(&self) -> f32 {
        if self.radius < 4. {
            self.radius * 2.
        } else {
            (self.radius + 4.).min(16.)
        }
    }

    pub fn workspace_background(&self) -> Background {
        let Some(wash) = self.wash else {
            return self.ground.into();
        };
        linear_gradient(145., linear_color_stop(wash, 0.), linear_color_stop(self.ground, 1.))
    }

    fn dark() -> Self {
        Self {
            dark: true,
            sidebar: Sidebar::Theme,
            style: ThemeChoice::Dark,
            font: SANS,
            radius: 6.,
            wash: None,
            ground: c(0x0e1315),
            surface: c(0x171e21),
            field: c(0x11171a),
            hover: c(0x242f33),
            inverse: c(0xf1f7f5),
            inverse_fg: c(0x18181b),
            fg: c(0xf1f7f5),
            muted: c(0xb4c3c1),
            subtle: c(0x94a5a3),
            line: c(0x29353a),
            line_strong: c(0x647a7e),
            control_line: c(0x435459),
            accent: c(0x13743c),
            accent_hover: c(0x158044),
            accent_fg: c(0xffffff),
            focus: c(0x7dec9f),
            accented: tone(0x7dec9f, 0x14362a, 0x2c6b4e),
            danger: tone(0xf87171, 0x392326, 0x5c2a2c),
            warn: tone(0xfbbf24, 0x342d1b, 0x5c4a14),
            ok: tone(0x4ade80, 0x122e24, 0x23543f),
            neutral: tone(0xb4c3c1, 0x242f33, 0x29353a),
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

pub const THEMES: &[(ThemeChoice, &str, &str)] = &[
    (ThemeChoice::System, "Sistema", "theme-system"),
    (ThemeChoice::Light, "Claro", "theme-light"),
    (ThemeChoice::Dark, "Escuro", "theme-dark"),
    (ThemeChoice::Dracula, "Dracula", "theme-dracula"),
    (ThemeChoice::Nord, "Nord", "theme-nord"),
    (ThemeChoice::Cyberpunk, "Cyberpunk 2077", "theme-cyberpunk"),
    (ThemeChoice::Matrix, "Matrix", "theme-matrix"),
    (ThemeChoice::Solarized, "Solarized Light", "theme-solarized"),
    (ThemeChoice::Candy, "Candy Pop", "theme-candy"),
    (ThemeChoice::Blueprint, "Blueprint", "theme-blueprint"),
    (ThemeChoice::Slayer, "Slayer", "theme-slayer"),
    (ThemeChoice::Gruvbox, "Gruvbox", "theme-gruvbox"),
    (ThemeChoice::TokyoNight, "Tokyo Night", "theme-tokyonight"),
    (ThemeChoice::RosePine, "Rosé Pine Dawn", "theme-rosepine"),
    (ThemeChoice::Newsprint, "Jornal", "theme-newsprint"),
];

pub fn palette(choice: ThemeChoice, system: WindowAppearance) -> Palette {
    use ThemeChoice::*;
    let (radius, [ground, surface, field, hover, fg, muted, line, accent, pressed, soft]) = match choice {
        System => {
            return if matches!(system, WindowAppearance::Dark | WindowAppearance::VibrantDark) {
                Palette::dark()
            } else {
                Palette::light()
            };
        }
        Light => return Palette::light(),
        Dark => return Palette::dark(),
        Dracula => (
            6.,
            [
                0x191a26, 0x282a36, 0x21222c, 0x37394d, 0xf8f8f2, 0xbdbdda, 0x494c65, 0xbd93f9, 0xd5baff, 0x422f59,
            ],
        ),
        Nord => (
            4.,
            [
                0x242933, 0x2e3440, 0x282e39, 0x3b4252, 0xeceff4, 0xb9c5d8, 0x485367, 0x88c0d0, 0xa3dbe8, 0x304957,
            ],
        ),
        Cyberpunk => (
            0.,
            [
                0x100920, 0x231333, 0x180e29, 0x392050, 0xfdf4ff, 0xcfaddf, 0x623877, 0xfcee09, 0xffae00, 0x50334f,
            ],
        ),
        Matrix => (
            0.,
            [
                0x030b06, 0x091910, 0x061109, 0x10331d, 0xd6ffe0, 0x89c9a0, 0x215030, 0x49ff75, 0x98ffb1, 0x103c20,
            ],
        ),
        Solarized => (
            3.,
            [
                0xfdf6e3, 0xeee8d5, 0xfffbed, 0xe6dfc8, 0x073642, 0x4d6165, 0xcfc6a9, 0x1266a3, 0x074f85, 0xd9e8e6,
            ],
        ),
        Candy => (
            13.,
            [
                0xfff3f9, 0xffe5f2, 0xfffbfe, 0xfbd5e9, 0x461635, 0x88466b, 0xecb6d4, 0xb20d66, 0x900452, 0xffd6e9,
            ],
        ),
        Blueprint => (
            1.,
            [
                0xeff6ff, 0xdbeafe, 0xffffff, 0xcfe2fc, 0x112d59, 0x405d85, 0x9fbce5, 0x174bc5, 0x103998, 0xc9dfff,
            ],
        ),
        Slayer => (
            2.,
            [
                0x0c0a0b, 0x181314, 0x100d0e, 0x2b2022, 0xf3ebe0, 0xbcaca5, 0x45302f, 0xff5a52, 0xff8a82, 0x45191b,
            ],
        ),
        Gruvbox => (
            4.,
            [
                0x1d2021, 0x282828, 0x1f2122, 0x3c3836, 0xebdbb2, 0xbdae93, 0x504945, 0xfe8019, 0xffa04d, 0x4b2f18,
            ],
        ),
        TokyoNight => (
            8.,
            [
                0x16161e, 0x1f2335, 0x1a1b26, 0x2f354f, 0xc8d3f5, 0xa3add2, 0x3b4261, 0x7aa2f7, 0x9bbaff, 0x28376a,
            ],
        ),
        RosePine => (
            10.,
            [
                0xfaf4ed, 0xfffaf3, 0xfffdf9, 0xf2e9e1, 0x464261, 0x67627f, 0xdfd4ce, 0x74549a, 0x604482, 0xece2f3,
            ],
        ),
        Newsprint => (
            0.,
            [
                0xebe8e1, 0xf7f5f0, 0xffffff, 0xe2dfd6, 0x161513, 0x55514a, 0xbdb8ac, 0x1d1c1a, 0x45423c, 0xdedacf,
            ],
        ),
    };
    let dark = matches!(choice, Dracula | Nord | Cyberpunk | Matrix | Slayer | Gruvbox | TokyoNight);
    let base = if dark { Palette::dark() } else { Palette::light() };
    Palette {
        style: choice,
        radius,
        font: if matches!(choice, Matrix | Blueprint) { MONO } else { SANS },
        wash: dark.then(|| c(surface)),
        ground: c(ground),
        surface: c(surface),
        field: c(field),
        hover: c(hover),
        fg: c(fg),
        muted: c(muted),
        subtle: c(muted),
        line: c(line),
        line_strong: c(muted),
        control_line: c(muted).opacity(0.5),
        inverse: c(fg),
        inverse_fg: c(ground),
        accent: c(accent),
        accent_hover: c(pressed),
        accent_fg: if dark { c(ground) } else { c(0xffffff) },
        focus: c(accent),
        accented: tone(accent, soft, accent),
        neutral: tone(muted, hover, line),
        // Tinted light surfaces need a darker amber than white does to stay readable.
        warn: if dark { base.warn } else { tone(0x8a5a06, 0xfefce8, 0xfde68a) },
        // Slayer's own accent is red, so errors move to orange to stay distinct.
        danger: if choice == Slayer {
            tone(0xff9f5a, 0x3d2513, 0x6b4322)
        } else {
            base.danger
        },
        ..base
    }
}

/// Applies the owner's choice, or the desktop's appearance when they made none.
pub fn apply(choice: ThemeChoice, sidebar: Sidebar, system: WindowAppearance, cx: &mut App) {
    let mut p = palette(choice, system);
    p.sidebar = sidebar;
    let dark = p.dark;
    cx.set_global(p);
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
        theme.cursor_blink = CursorBlink::steady();
        theme.font_family = p.font.into();
        theme.mono_font_family = MONO.into();
        // The rem size. Views set their own text sizes; 16 keeps spacing on the same scale as the web app.
        theme.font_size = px(16.);
        theme.radius = px(p.radius);
        theme.radius_lg = px(p.panel_radius());
        let colors = &mut theme.colors;
        colors.title_bar = p.surface;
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
        colors.input = p.control_line;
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
