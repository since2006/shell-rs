//! 外观 → 标题栏功能 (issue #228): which buttons the title bar shows, as two
//! rows of their icons, the buttons it shows above and the rest below, as
//! 侧栏功能 has the right sidebar's tools. A click on an icon moves it across.
//! The title bar keeps its own order, so there is no dragging. 设置 is not
//! among them: it always shows, the way back here.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    setting::{SettingGroup, SettingItem},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{CatalogIcon, STATUS_ICON};
use crate::i18n::t;

use super::settings_panel::keywords;
use super::{SettingsStore, TitleBarButton};

/// The group: its one item is both rows, with 恢复默认 for them alone; the
/// page's 重置 puts them back too.
pub(super) fn title_bar_group(store: &Entity<SettingsStore>) -> SettingGroup {
    let (reader, dirty, reset) = (store.clone(), store.clone(), store.clone());
    let item = SettingItem::render(move |_, _, cx| {
        let buttons = reader.read(cx).settings().title_bar;
        let (shown, hidden): (Vec<TitleBarButton>, Vec<TitleBarButton>) = TitleBarButton::ALL
            .into_iter()
            .partition(|button| buttons.shows(*button));
        let restore = reader.clone();
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .child(t!("settings.title_bar.shown")),
                    )
                    .child(
                        Button::new("title-bar-buttons-reset")
                            .ghost()
                            .xsmall()
                            .label(t!("settings.sidebar_tools.reset"))
                            .disabled(buttons.is_default())
                            .on_click(move |_, _, cx| {
                                restore.update(cx, |store, cx| {
                                    store.update(|settings| settings.title_bar.reset(), cx)
                                });
                            }),
                    ),
            )
            .child(row(true, &shown, &reader, cx))
            .child(
                div()
                    .pt_2()
                    .text_sm()
                    .child(t!("settings.sidebar_tools.hidden")),
            )
            .child(row(false, &hidden, &reader, cx))
    })
    .keywords(
        keywords(t!("settings.title_bar.keywords"))
            .into_iter()
            .chain(TitleBarButton::ALL.iter().map(|button| label(*button))),
    )
    .on_reset(
        move |cx| !dirty.read(cx).settings().title_bar.is_default(),
        move |_, cx| {
            reset.update(cx, |store, cx| {
                store.update(|settings| settings.title_bar.reset(), cx)
            });
        },
    );
    SettingGroup::new()
        .title(t!("settings.title_bar.title"))
        .description(t!("settings.title_bar.description"))
        .item(item)
}

/// A row: the buttons that are `shown`, or those that are not, in the
/// title bar's order.
fn row(
    shown: bool,
    buttons: &[TitleBarButton],
    store: &Entity<SettingsStore>,
    cx: &App,
) -> impl IntoElement {
    let empty = if shown {
        t!("settings.title_bar.shown_empty")
    } else {
        t!("settings.title_bar.hidden_empty")
    };
    div()
        .id(if shown {
            "title-bar-buttons-shown"
        } else {
            "title-bar-buttons-hidden"
        })
        .test_support()
        .w_full()
        .min_h_20()
        .p_1p5()
        .flex()
        .flex_wrap()
        .items_start()
        .gap_1()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        // The buttons not shown wait in a box of their own.
        .when(!shown, |row| row.border_dashed())
        .map(|row| {
            if buttons.is_empty() {
                row.items_center().child(
                    div()
                        .px_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(empty),
                )
            } else {
                row.children(buttons.iter().map(|button| tile(*button, shown, store, cx)))
            }
        })
}

/// A button in its row: its icon, as the title bar shows it, over its
/// name; a click moves it to the other row. Pointing at it says what a
/// click does.
fn tile(
    button: TitleBarButton,
    shown: bool,
    store: &Entity<SettingsStore>,
    cx: &App,
) -> impl IntoElement {
    let toggle = store.clone();
    let hover = cx.theme().accent;
    v_flex()
        .id(SharedString::from(format!(
            "title-bar-button-{}",
            button.key()
        )))
        .test_support()
        .aria_label(label(button))
        .w_24()
        .py_2()
        .px_1()
        .gap_1()
        .items_center()
        .rounded(cx.theme().radius)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(icon(button, cx).text_color(cx.theme().foreground))
        .child(
            div()
                .w_full()
                .text_center()
                .line_clamp(2)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(label(button)),
        )
        .tooltip(move |window, cx| {
            Tooltip::element(move |_, cx| {
                v_flex()
                    .max_w_72()
                    .gap_1()
                    .child(div().font_weight(FontWeight::MEDIUM).child(label(button)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(if shown {
                                t!("settings.title_bar.click_to_hide")
                            } else {
                                t!("settings.title_bar.click_to_show")
                            }),
                    )
            })
            .build(window, cx)
        })
        .on_click(move |_, _, cx| {
            toggle.update(cx, |store, cx| {
                store.update(|settings| settings.title_bar.set(button, !shown), cx)
            });
        })
}

/// The button's icon, the title bar's.
fn icon(button: TitleBarButton, cx: &App) -> Icon {
    match button {
        TitleBarButton::Hosts => CatalogIcon::Server.into(),
        TitleBarButton::Forwards => CatalogIcon::ArrowLeftRight.into(),
        TitleBarButton::Credentials => CatalogIcon::KeyRound.into(),
        TitleBarButton::Status => Icon::default().path(STATUS_ICON),
        TitleBarButton::LocalTerminal => CatalogIcon::Terminal.into(),
        TitleBarButton::LocalShells => IconName::ChevronDown.into(),
        TitleBarButton::QuickConnect => IconName::Search.into(),
        TitleBarButton::TemporaryConnection => CatalogIcon::Zap.into(),
        TitleBarButton::Theme if cx.theme().is_dark() => IconName::Sun.into(),
        TitleBarButton::Theme => IconName::Moon.into(),
    }
}

/// The button's name, as its tooltip in the title bar has it.
fn label(button: TitleBarButton) -> SharedString {
    match button {
        TitleBarButton::Hosts => t!("workspace.title_bar.hosts"),
        TitleBarButton::Forwards => t!("workspace.title_bar.forwards"),
        TitleBarButton::Credentials => t!("workspace.title_bar.credentials"),
        TitleBarButton::Status => t!("workspace.title_bar.status"),
        TitleBarButton::LocalTerminal => t!("workspace.title_bar.new_local_terminal"),
        TitleBarButton::LocalShells => t!("workspace.title_bar.choose_shell"),
        TitleBarButton::QuickConnect => t!("settings.title_bar.quick_connect"),
        TitleBarButton::TemporaryConnection => t!("settings.title_bar.temporary_connection"),
        TitleBarButton::Theme => t!("settings.title_bar.theme"),
    }
}
