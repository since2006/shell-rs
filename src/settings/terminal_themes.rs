//! 外观 → 主题: a column for the light appearance and one for the dark,
//! side by side, a card each showing a few lines of a shell in its colors,
//! the one in use marked. Each column lists its appearance's themes, then
//! the other's under their name (issue #223: a light interface with a dark
//! terminal, as in Xshell). Choosing a card writes the settings at once;
//! which column is in effect follows the app's appearance, and the
//! terminals take its colors, the app too when it follows a theme made for
//! its appearance.

use gpui_kit::base::{Radio, RadioGroup};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, ThemeMode, h_flex,
    scroll::ScrollableElement as _,
    setting::{SettingField, SettingItem},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::i18n::t;
use crate::terminal::{TerminalFont, TerminalTheme};

use super::settings_panel::keywords;
use super::{SettingsStore, TerminalThemeSettings};

/// How tall each column's list is, in rems: about three cards, the third
/// cut off so the list shows that it scrolls.
const LIST_HEIGHT: f32 = 24.;

/// What a card shows: a prompt and `ls -l`, as Debian colors them, in the
/// theme's green, blue and cyan. Each part names the ANSI color it is
/// drawn in, or the theme's text color.
const SAMPLE: &[&[(&str, Option<u8>)]] = &[
    &[
        ("root@shellrs", Some(2)),
        (":", None),
        ("~", Some(4)),
        ("$ ls -l", None),
    ],
    &[("drwxr-xr-x 2 root  ", None), ("boot", Some(4))],
    &[
        ("lrwxrwxrwx 1 root  ", None),
        ("bin", Some(6)),
        (" -> usr/bin", None),
    ],
];

/// The group's one item: both columns, and the page's 重置 putting both
/// back to the defaults.
pub(super) fn terminal_theme_item(store: &Entity<SettingsStore>) -> SettingItem {
    let (reader, dirty, reset) = (store.clone(), store.clone(), store.clone());
    SettingItem::render(move |_, _, cx| {
        let chosen = reader.read(cx).settings().terminal_theme;
        h_flex()
            .w_full()
            .items_start()
            .gap_4()
            .child(column(ThemeMode::Light, &chosen, &reader, cx))
            .child(column(ThemeMode::Dark, &chosen, &reader, cx))
    })
    .keywords(
        keywords(t!("settings.theme.keywords"))
            .into_iter()
            .chain(TerminalTheme::all().iter().map(|theme| theme.name().into())),
    )
    .on_reset(
        move |cx| !dirty.read(cx).settings().terminal_theme.is_default_choice(),
        move |_, cx| {
            reset.update(cx, |store, cx| {
                store.update(|settings| settings.terminal_theme.reset_choice(), cx)
            });
        },
    )
}

/// 界面跟随主题: off, the app is neutral, gpui-kit's own black, white and
/// grays, and only the terminals take the theme's colors.
pub(super) fn app_follows_item(store: &Entity<SettingsStore>) -> SettingItem {
    let (reader, writer) = (store.clone(), store.clone());
    SettingItem::new(
        t!("settings.theme.app_follows"),
        SettingField::switch(
            move |cx| reader.read(cx).settings().terminal_theme.app_follows,
            move |on, cx| {
                writer.update(cx, |store, cx| {
                    store.update(|settings| settings.terminal_theme.app_follows = on, cx)
                });
            },
        )
        .default_value(false),
    )
    .description(t!("settings.theme.app_follows_description"))
}

/// One appearance's choice under its name, scrolling on its own: the
/// themes made for it, then those made for the other one.
fn column(
    mode: ThemeMode,
    chosen: &TerminalThemeSettings,
    store: &Entity<SettingsStore>,
    cx: &App,
) -> impl IntoElement {
    let title = match mode {
        ThemeMode::Light => t!("settings.appearance.light"),
        ThemeMode::Dark => t!("settings.appearance.dark"),
    };
    let chosen = chosen.theme(mode);
    let (other, other_title) = match mode {
        ThemeMode::Light => (ThemeMode::Dark, t!("settings.theme.dark_themes")),
        ThemeMode::Dark => (ThemeMode::Light, t!("settings.theme.light_themes")),
    };
    let own: Vec<_> = TerminalTheme::for_mode(mode).collect();
    let others: Vec<_> = TerminalTheme::for_mode(other).collect();
    let total = own.len() + others.len();
    let entry = |(ix, theme): (usize, &'static TerminalTheme)| {
        card(mode, theme, theme == chosen, (ix + 1, total), store, cx)
    };
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .child(div().text_sm().font_medium().child(title))
        .child(
            div()
                .id(column_id("terminal-themes", mode))
                .w_full()
                .h(rems(LIST_HEIGHT))
                .child(
                    RadioGroup::new(column_id("terminal-theme-group", mode))
                        .axis(Axis::Vertical)
                        .flex()
                        .flex_col()
                        .gap_1()
                        // The scrollbar's lane, so it never covers a card's
                        // check mark.
                        .pr_3()
                        .children(own.iter().copied().enumerate().map(entry))
                        .child(
                            div()
                                .pt_2()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(other_title),
                        )
                        .children(
                            others
                                .iter()
                                .copied()
                                .enumerate()
                                .map(|(ix, theme)| entry((own.len() + ix, theme))),
                        ),
                )
                .overflow_y_scrollbar()
                .id(column_id("terminal-themes-scroll", mode)),
        )
}

/// `prefix-light` or `prefix-dark`.
pub(super) fn column_id(prefix: &str, mode: ThemeMode) -> ElementId {
    SharedString::from(format!("{prefix}-{}", mode.name())).into()
}

/// A theme's name over its sample, in `mode`'s column. The chosen one
/// stands out like a chosen segment and carries the check mark.
fn card(
    mode: ThemeMode,
    theme: &'static TerminalTheme,
    checked: bool,
    (position, total): (usize, usize),
    store: &Entity<SettingsStore>,
    cx: &App,
) -> impl IntoElement {
    let colors = cx.theme();
    let store = store.clone();
    // Each theme is in both columns: the id says which.
    Radio::new(SharedString::from(format!(
        "terminal-theme-{}-{}",
        mode.name(),
        theme.key()
    )))
    .checked(checked)
    .accessibility_label(theme.name())
    .set_position(position, total)
    .w_full()
    .flex()
    .flex_col()
    .gap_2()
    .p_3()
    .rounded(colors.radius_lg)
    // Every card has the border, so choosing one moves nothing.
    .border_1()
    .border_color(colors.transparent)
    .styles(|styles| styles.checked(|style| style.bg(colors.accent)))
    // Half of what choosing it would show.
    .when(!checked, |radio| {
        radio.hover(|style| style.bg(colors.accent.opacity(0.5)))
    })
    .focus_visible(|style| style.border_color(colors.ring))
    // A click chooses without taking the keyboard from where it was,
    // as gpui-component's radios do.
    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
    .on_change(move |_, _, _, cx| {
        store.update(cx, |store, cx| {
            store.update(|settings| settings.terminal_theme.choose(mode, theme), cx)
        });
    })
    .child(
        h_flex()
            .w_full()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .child(theme.name()),
            )
            // A fixed slot, so the name does not move with the mark: a disc
            // in the theme's blue, the hue of selection, the check in the
            // page's color so it shows on the disc in light and dark.
            .child(
                div()
                    .flex_shrink_0()
                    .size_5()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(colors.radius_full())
                    .when(checked, |slot| {
                        slot.bg(colors.blue).child(
                            Icon::new(IconName::Check)
                                .xsmall()
                                .text_color(colors.background),
                        )
                    }),
            ),
    )
    .child(sample(theme, cx))
}

/// The sample lines in the terminal font and the theme's colors, framed by
/// a hairline so a background like the page's still shows its edge.
fn sample(theme: &'static TerminalTheme, cx: &App) -> impl IntoElement {
    v_flex()
        .w_full()
        .px_3()
        .py_2()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(theme.background())
        .overflow_hidden()
        .children(sample_lines(theme, cx))
}

/// A prompt and `ls -l` in the terminal font and `theme`'s text colors, on
/// whatever is under them.
pub(super) fn sample_lines(
    theme: &'static TerminalTheme,
    cx: &App,
) -> impl Iterator<Item = Div> + use<> {
    let family = TerminalFont::current(cx).family(cx);
    SAMPLE.iter().map(move |parts| {
        let mut text = String::new();
        let mut highlights = Vec::new();
        for (part, color) in parts.iter() {
            if let Some(color) = color {
                highlights.push((
                    text.len()..text.len() + part.len(),
                    HighlightStyle {
                        color: Some(theme.indexed(*color)),
                        ..HighlightStyle::default()
                    },
                ));
            }
            text.push_str(part);
        }
        div()
            .whitespace_nowrap()
            .font_family(family.clone())
            .text_sm()
            .text_color(theme.foreground())
            .child(StyledText::new(text).with_highlights(highlights))
    })
}
