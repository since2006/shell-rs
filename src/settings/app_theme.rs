//! The app's colors from the chosen theme, so the window around a terminal
//! matches it: gpui-kit's default light or dark theme, recolored. Each gray
//! keeps its place between the default's background and text, now between
//! the theme's; each color becomes the theme's ANSI color of its hue. What
//! gpui-kit derives from these (hover, active, tab bar, status bar …)
//! follows. ShellRS Light is gpui-kit's light theme unchanged, ShellRS Dark
//! its dark theme with the grays lifted off black.
//!
//! The code's colors (the editor's background and text, and the syntax
//! highlighting) come from the terminals' theme even while the app keeps
//! its own (issue #231): a file opened beside a Solarized terminal is
//! Solarized, a light one light while the app is dark. gpui-kit keeps them
//! apart from the rest (`highlight`), one set for every code editor and code
//! block, so they are built the same way from the terminals' theme and put
//! in the app's. Its editor writes in the app's text color: the editors set
//! the code's (`editor.foreground`) on themselves.

use std::rc::Rc;

use gpui_kit::component::{ThemeConfig, ThemeMode, ThemeRegistry, try_parse_color};
use gpui_kit::*;

use crate::terminal::TerminalTheme;

/// The name the app's theme has while its colors come from `app` and its
/// code's from `code`, to tell whether it is already in effect without
/// building it again.
pub(super) fn ui_theme_name(
    app: &'static TerminalTheme,
    code: &'static TerminalTheme,
    cx: &App,
) -> SharedString {
    let name = if is_gpui_kits(app) {
        default_config(app.mode(), cx).name.clone()
    } else {
        app.name().into()
    };
    if code == app {
        name
    } else {
        format!("{name} · {}", code.name()).into()
    }
}

/// The app's theme with its colors from `app` and its code's from `code`,
/// each in the colors made for its own appearance.
pub(super) fn ui_theme(
    app: &'static TerminalTheme,
    code: &'static TerminalTheme,
    cx: &App,
) -> Rc<ThemeConfig> {
    let config = colored(app, cx);
    if code == app {
        return config;
    }
    let mut config = (*config).clone();
    config.highlight = colored(code, cx).highlight.clone();
    config.name = ui_theme_name(app, code, cx);
    Rc::new(config)
}

/// gpui-kit's theme for `theme`'s appearance, in `theme`'s colors.
fn colored(theme: &'static TerminalTheme, cx: &App) -> Rc<ThemeConfig> {
    let default = default_config(theme.mode(), cx);
    if is_gpui_kits(theme) {
        default.clone()
    } else if theme == TerminalTheme::default_for(ThemeMode::Dark) {
        Rc::new(soften(default, theme))
    } else {
        Rc::new(recolor(default, theme))
    }
}

/// ShellRS Light: the app is gpui-kit's light theme as it is.
fn is_gpui_kits(theme: &'static TerminalTheme) -> bool {
    theme == TerminalTheme::default_for(ThemeMode::Light)
}

/// ShellRS Dark's grays, from WeChat's dark mode, which is easy on the eyes
/// where gpui-kit's near black glares: each of gpui-kit's neutral grays (by
/// value) and what it becomes. Grays between two are mixed from them.
const SOFT_DARK: [(u8, u32); 13] = [
    // Overlays stay black.
    (0x00, 0x000000),
    // neutral-950: the background, sidebars, dialogs.
    (0x0a, 0x1e1e1f),
    // neutral-900: the title, tab and status bars.
    (0x17, 0x2f2f30),
    // neutral-800: borders, hover, selected tabs and rows.
    (0x26, 0x3b3b3d),
    (0x40, 0x48484a),
    // neutral-600: scrollbars.
    (0x52, 0x626263),
    // neutral-500: the focus ring.
    (0x73, 0x7b7b7f),
    // neutral-400: secondary text, lighter than WeChat's to stay readable.
    (0xa3, 0x929296),
    (0xd4, 0xc4c4c8),
    (0xe5, 0xd2d2d6),
    (0xf5, 0xdcdce0),
    // neutral-50: the text.
    (0xfa, 0xe0e0e4),
    (0xff, 0xe8e8ec),
];

/// ShellRS Dark: gpui-kit's dark theme with its grays moved onto
/// `SOFT_DARK`, the editor's too. Its colors (selection, success, danger,
/// the syntax highlighting …) stay gpui-kit's, made for these grays.
fn soften(default: &ThemeConfig, theme: &TerminalTheme) -> ThemeConfig {
    let mut config = serde_json::to_value(default).expect("a theme is plain data");
    config["name"] = theme.name().into();
    config["is_default"] = false.into();
    if let Some(colors) = config["colors"].as_object_mut() {
        for value in colors.values_mut() {
            let Some(color) = value.as_str().and_then(|text| try_parse_color(text).ok()) else {
                continue;
            };
            let color = color.to_rgb();
            if is_gray(color) {
                *value = hex(soft_gray(color)).into();
            }
        }
    }
    recolor_highlight(&mut config, |key, color| {
        editor_color(key, theme).or_else(|| is_gray(color).then(|| soft_gray(color)))
    });
    serde_json::from_value(config).expect("written from a theme")
}

fn soft_gray(color: Rgba) -> Rgba {
    let value = gray_value(color) * 255.;
    let pair = SOFT_DARK
        .windows(2)
        .find(|pair| value <= f32::from(pair[1].0))
        .unwrap_or(&SOFT_DARK[SOFT_DARK.len() - 2..]);
    let ((from, from_color), (to, to_color)) = (pair[0], pair[1]);
    let t = (value - f32::from(from)) / f32::from(to - from);
    let mut soft = mix(rgb(from_color), rgb(to_color), t);
    soft.a = color.a;
    soft
}

fn default_config(mode: ThemeMode, cx: &App) -> &Rc<ThemeConfig> {
    let registry = ThemeRegistry::global(cx);
    match mode {
        ThemeMode::Light => registry.default_light_theme(),
        ThemeMode::Dark => registry.default_dark_theme(),
    }
}

/// `default` with its colors moved onto `theme`, the editor's and the
/// syntax highlighting's too. Everything else (radius, shadow, fonts)
/// stays the default's.
fn recolor(default: &ThemeConfig, theme: &TerminalTheme) -> ThemeConfig {
    let mut config = serde_json::to_value(default).expect("a theme is plain data");
    config["name"] = theme.name().into();
    config["is_default"] = false.into();
    let Some(colors) = config["colors"].as_object_mut() else {
        return serde_json::from_value(config).expect("written from a theme");
    };
    let color = |key: &str| {
        colors
            .get(key)
            .and_then(|value| value.as_str())
            .and_then(|value| try_parse_color(value).ok())
            .map(|color| color.to_rgb())
    };
    let (Some(background), Some(foreground)) = (color("background"), color("foreground")) else {
        return serde_json::from_value(config).expect("written from a theme");
    };
    let line = Line {
        from: (background, foreground),
        to: (theme.background().to_rgb(), theme.foreground().to_rgb()),
    };
    colors.retain(|key, value| {
        let Some(color) = value.as_str().and_then(|text| try_parse_color(text).ok()) else {
            return true;
        };
        match recolor_one(key, color.to_rgb(), &line, theme) {
            Some(color) => {
                *value = hex(color).into();
                true
            }
            // Left to what gpui-kit derives in its place.
            None => false,
        }
    });
    // The editor's grays fall on the same line, its background the app's;
    // each syntax color becomes the theme's ANSI color of its hue, as a
    // program's output in the terminal beside it is colored.
    recolor_highlight(&mut config, |key, color| {
        editor_color(key, theme).or_else(|| recolor_one(key, color, &line, theme))
    });
    serde_json::from_value(config).expect("written from a theme")
}

/// The editor's background and text: the terminal's own, so a file reads
/// as the terminal beside it does.
fn editor_color(key: &str, theme: &TerminalTheme) -> Option<Rgba> {
    match key {
        "editor.background" => Some(theme.background().to_rgb()),
        "editor.foreground" => Some(theme.foreground().to_rgb()),
        _ => None,
    }
}

/// Each color of the theme's `highlight`: the editor's own (background,
/// text, line numbers, the current line, diff and diagnostic marks), then
/// every syntax style's, through `change`. What it gives `None` for stays.
fn recolor_highlight(
    config: &mut serde_json::Value,
    mut change: impl FnMut(&str, Rgba) -> Option<Rgba>,
) {
    let Some(highlight) = config
        .get_mut("highlight")
        .and_then(|highlight| highlight.as_object_mut())
    else {
        return;
    };
    let mut one = |key: &str, value: &mut serde_json::Value| {
        let Some(color) = value.as_str().and_then(|text| try_parse_color(text).ok()) else {
            return;
        };
        if let Some(color) = change(key, color.to_rgb()) {
            *value = hex(color).into();
        }
    };
    for (key, value) in highlight.iter_mut() {
        if key == "syntax" {
            for (name, style) in value.as_object_mut().into_iter().flatten() {
                if let Some(color) = style.get_mut("color") {
                    one(name, color);
                }
            }
        } else {
            one(key, value);
        }
    }
}

/// The line from background to text, in the default and in the theme.
struct Line {
    from: (Rgba, Rgba),
    to: (Rgba, Rgba),
}

/// How much of its text's contrast a theme keeps for the default's readable
/// grays, such as secondary text, at most what reads well anywhere.
const TEXT_CONTRAST_SHARE: f32 = 0.8;
const READABLE_CONTRAST: f32 = 4.5;

/// One of the default's colors in the theme, or `None` to leave it to
/// gpui-kit: the lighter versions of the base colors, and colored text on a
/// colored background, which in the theme could be the same color.
fn recolor_one(key: &str, color: Rgba, line: &Line, theme: &TerminalTheme) -> Option<Rgba> {
    let ansi = |index: u8| {
        let mut ansi = theme.indexed(index).to_rgb();
        ansi.a = color.a;
        Some(ansi)
    };
    if let Some(base) = key.strip_prefix("base.") {
        return match base {
            "red" => ansi(1),
            "green" => ansi(2),
            "yellow" => ansi(3),
            "blue" => ansi(4),
            "magenta" => ansi(5),
            "cyan" => ansi(6),
            _ => None,
        };
    }
    if is_gray(color) {
        let (background, foreground) = line.to;
        let (from_background, from_foreground) = line.from;
        let mut t = (gray_value(color) - gray_value(from_background))
            / (gray_value(from_foreground) - gray_value(from_background));
        // A gray the default gives text to read on its background stays
        // readable even where the theme's own text is soft.
        if contrast(color, from_background) >= READABLE_CONTRAST {
            let floor =
                (contrast(foreground, background) * TEXT_CONTRAST_SHARE).min(READABLE_CONTRAST);
            t = least_reaching(background, foreground, t, floor);
        }
        let mut mixed = mix(background, foreground, t);
        mixed.a = color.a;
        return Some(mixed);
    }
    if key.ends_with("foreground") {
        return None;
    }
    ansi(ansi_of_hue(color))
}

/// The ANSI color (red 1 … cyan 6) nearest in hue: 60° each, centered on
/// red at 0°, yellow, green, cyan, blue, magenta.
fn ansi_of_hue(color: Rgba) -> u8 {
    let hue = Hsla::from(color).h * 360.;
    match ((hue + 30.) / 60.).floor() as i32 % 6 {
        0 => 1,
        1 => 3,
        2 => 2,
        3 => 6,
        4 => 4,
        _ => 5,
    }
}

fn is_gray(color: Rgba) -> bool {
    let high = color.r.max(color.g).max(color.b);
    let low = color.r.min(color.g).min(color.b);
    high - low < 0.02
}

fn gray_value(color: Rgba) -> f32 {
    (color.r + color.g + color.b) / 3.
}

/// `t` of the way from `from` to `to`, past either end if `t` is.
fn mix(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let channel = |a: f32, b: f32| (a + (b - a) * t).clamp(0., 1.);
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: 1.,
    }
}

/// The smallest step at or past `t` toward the text whose mix reaches
/// `target` contrast with the background; the text itself if none does.
fn least_reaching(background: Rgba, foreground: Rgba, t: f32, target: f32) -> f32 {
    let reaches = |t: f32| contrast(mix(background, foreground, t), background) >= target;
    if reaches(t) {
        return t;
    }
    let (mut low, mut high) = (t, 1.);
    for _ in 0..24 {
        let middle = (low + high) / 2.;
        if reaches(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    high
}

/// WCAG relative luminance.
fn luminance(color: Rgba) -> f32 {
    let linear = |value: f32| {
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `#rrggbbaa`, as gpui-kit reads it.
fn hex(color: Rgba) -> String {
    let byte = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        byte(color.r),
        byte(color.g),
        byte(color.b),
        byte(color.a)
    )
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
    use gpui_kit::{App, Rgba, TestAppContext, rgb};

    use super::{READABLE_CONTRAST, ansi_of_hue, contrast, ui_theme, ui_theme_name};
    use crate::terminal::TerminalTheme;

    fn color(value: u32) -> Rgba {
        rgb(value)
    }

    /// The same color within a step of 8-bit rounding: colors pass through
    /// hex and HSL on their way into the theme.
    fn assert_close(a: Rgba, b: Rgba, what: &str) {
        let near = |x: f32, y: f32| (x - y).abs() <= 1.5 / 255.;
        assert!(
            near(a.r, b.r) && near(a.g, b.g) && near(a.b, b.b),
            "{what}: {a:?} is not {b:?}"
        );
    }

    #[test]
    fn colors_go_to_the_ansi_color_of_their_hue() {
        // What the default themes use besides their base colors: Tailwind's
        // red, yellow, green, cyan and blue, the selection's blue.
        let cases = [
            (0xef4444, 1),
            (0xf87171, 1),
            (0xeab308, 3),
            (0xfacc15, 3),
            (0x22c55e, 2),
            (0x4ade80, 2),
            (0x06b6d4, 6),
            (0x22d3ee, 6),
            (0x55a0fc, 4),
            (0x1d4ed8, 4),
            (0x60a5fa, 4),
        ];
        for (value, ansi) in cases {
            assert_eq!(ansi_of_hue(color(value)), ansi, "{value:06x}");
        }
    }

    fn apply(theme: &'static TerminalTheme, cx: &mut App) {
        apply_both(theme, theme, cx);
    }

    fn apply_both(app: &'static TerminalTheme, code: &'static TerminalTheme, cx: &mut App) {
        let theme = app;
        let config = ui_theme(app, code, cx);
        assert_eq!(config.name, ui_theme_name(app, code, cx));
        let global = Theme::global_mut(cx);
        match theme.mode() {
            ThemeMode::Light => global.light_theme = config,
            ThemeMode::Dark => global.dark_theme = config,
        }
        Theme::change(theme.mode(), None, cx);
    }

    #[gpui_kit::test]
    fn the_app_takes_each_themes_colors_and_keeps_text_readable(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::component::init(cx);
            for theme in TerminalTheme::all() {
                apply(theme, cx);
                let app = cx.theme();
                assert_eq!(app.mode, theme.mode());
                let name = theme.name();
                assert_close(app.background.to_rgb(), theme.background().to_rgb(), name);
                assert_close(app.foreground.to_rgb(), theme.foreground().to_rgb(), name);
                let text = contrast(theme.foreground().to_rgb(), theme.background().to_rgb());
                let muted = contrast(app.muted_foreground.to_rgb(), app.background.to_rgb());
                assert!(
                    muted >= (text * 0.8).min(READABLE_CONTRAST) - 0.05,
                    "{}: secondary text {muted:.2}",
                    theme.name()
                );
                // The editor sits in the app's background, its text as
                // readable as the app's (issue #231).
                let editor = &app.highlight_theme.style;
                let editor_background = editor.editor_background.expect("set").to_rgb();
                assert_close(editor_background, app.background.to_rgb(), name);
                let editor_text = editor.editor_foreground.expect("set").to_rgb();
                assert!(
                    contrast(editor_text, editor_background)
                        >= (text * 0.8).min(READABLE_CONTRAST) - 0.05,
                    "{name}: editor text"
                );
                // The default keeps gpui-kit's own colors; the rest are the
                // theme's, the syntax highlighting's too.
                if theme != TerminalTheme::default_for(theme.mode()) {
                    assert_close(app.danger.to_rgb(), theme.indexed(1).to_rgb(), name);
                    assert_close(app.success.to_rgb(), theme.indexed(2).to_rgb(), name);
                    let syntax = |token: &str| {
                        editor
                            .syntax
                            .style(token)
                            .and_then(|style| style.color)
                            .map(|color| color.to_rgb())
                    };
                    assert_close(
                        syntax("string").expect("string"),
                        theme.indexed(2).to_rgb(),
                        name,
                    );
                    assert_close(
                        syntax("keyword").expect("keyword"),
                        theme.indexed(4).to_rgb(),
                        name,
                    );
                    // Every colored token takes one of the theme's colors.
                    for token in ["number", "function", "type", "constant", "tag"] {
                        let color = syntax(token).expect(token);
                        let near = |ansi: Rgba| {
                            [ansi.r - color.r, ansi.g - color.g, ansi.b - color.b]
                                .iter()
                                .all(|delta| delta.abs() <= 1.5 / 255.)
                        };
                        assert!(
                            (1..=6).any(|index| near(theme.indexed(index).to_rgb())),
                            "{name}: {token} {color:?}"
                        );
                    }
                }
            }
        });
    }

    #[gpui_kit::test]
    fn the_light_default_is_gpui_kits_own(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::component::init(cx);
            let white = cx.theme().background;
            apply(&TerminalTheme::all()[1], cx);
            assert_ne!(cx.theme().background, white);
            apply(TerminalTheme::default_for(ThemeMode::Light), cx);
            assert_eq!(cx.theme().theme_name().as_ref(), "Default Light");
            assert_eq!(cx.theme().background, white);
        });
    }

    #[gpui_kit::test]
    fn the_dark_default_is_charcoal_with_gpui_kits_colors(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::component::init(cx);
            apply(TerminalTheme::default_for(ThemeMode::Dark), cx);
            let app = cx.theme();
            assert_eq!(app.theme_name().as_ref(), "ShellRS Dark");
            // Bars a step lighter than the background, borders another.
            assert_close(app.background.to_rgb(), color(0x1e1e1f), "background");
            assert_close(app.title_bar.to_rgb(), color(0x2f2f30), "title bar");
            assert_close(app.border.to_rgb(), color(0x3b3b3d), "border");
            assert_close(app.foreground.to_rgb(), color(0xe0e0e4), "text");
            assert_close(app.selection.to_rgb(), color(0x1d4ed8), "selection");
            assert_close(app.danger.to_rgb(), color(0xf87171), "danger");
            // The editor in the same charcoal, not gpui-kit's near black,
            // with gpui-kit's syntax colors (issue #231).
            let editor = &app.highlight_theme.style;
            let background = editor.editor_background.expect("set").to_rgb();
            assert_close(background, color(0x1e1e1f), "editor");
            let string = editor.syntax.style("string").and_then(|style| style.color);
            assert_close(string.expect("string").to_rgb(), color(0xa3e09f), "string");
        });
    }

    /// The app in its own charcoal, a file in the terminals' Solarized
    /// (issue #231).
    #[gpui_kit::test]
    fn the_code_takes_the_terminals_theme_when_the_app_does_not(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::component::init(cx);
            let solarized = TerminalTheme::all()
                .iter()
                .find(|theme| theme.name() == "Solarized Dark")
                .expect("built in");
            apply_both(TerminalTheme::default_for(ThemeMode::Dark), solarized, cx);
            let app = cx.theme();
            assert_close(app.background.to_rgb(), color(0x1e1e1f), "the app");
            let code = &app.highlight_theme.style;
            let background = code.editor_background.expect("set").to_rgb();
            assert_close(background, solarized.background().to_rgb(), "the editor");
            let string = code.syntax.style("string").and_then(|style| style.color);
            assert_close(
                string.expect("string").to_rgb(),
                solarized.indexed(2).to_rgb(),
                "string",
            );
            // A light theme for the code while the app is dark: light.
            let light = TerminalTheme::all()
                .iter()
                .find(|theme| theme.name() == "Solarized Light")
                .expect("built in");
            apply_both(TerminalTheme::default_for(ThemeMode::Dark), light, cx);
            let app = cx.theme();
            assert!(app.is_dark());
            let code = &app.highlight_theme.style;
            let background = code.editor_background.expect("set").to_rgb();
            assert_close(background, light.background().to_rgb(), "light editor");
            let text = code.editor_foreground.expect("set").to_rgb();
            assert_close(text, light.foreground().to_rgb(), "light editor text");
            apply_both(TerminalTheme::default_for(ThemeMode::Dark), solarized, cx);
            let app = cx.theme();
            // Another theme for the code is another app theme.
            assert_ne!(
                app.theme_name().clone(),
                ui_theme_name(
                    TerminalTheme::default_for(ThemeMode::Dark),
                    TerminalTheme::default_for(ThemeMode::Dark),
                    cx
                )
            );
        });
    }
}
