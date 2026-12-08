//! 应用 › 网络: the proxy ShellRS's own requests go through (issue #204).

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::Button,
    h_flex,
    menu::DropdownMenu as _,
    setting::{SettingField, SettingGroup, SettingItem},
};
use gpui_kit::*;

use super::assistant_page::dropdown_button;
use super::{Choice as _, SettingsStore};
use crate::app::{EditProxyServer, SetProxyMode};
use crate::i18n::t;
use crate::network::ProxyMode;

pub(super) fn network_group(store: &Entity<SettingsStore>, cx: &App) -> SettingGroup {
    let network = store.read(cx).settings().network;
    let mode = network.mode();
    let (dirty, reset) = (store.clone(), store.clone());
    // Not a `SettingField::dropdown`: that one writes the choice at once,
    // and 手动设置 asks for the server first. It is drawn the same way.
    let proxy = SettingItem::new(
        t!("settings.network.proxy"),
        SettingField::render(move |options, _, _| {
            dropdown_button(
                "settings-proxy",
                t!("settings.network.proxy"),
                mode.label(),
                options,
            )
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                for choice in ProxyMode::ALL {
                    menu = menu.menu_with_check(
                        choice.label(),
                        *choice == mode,
                        Box::new(SetProxyMode(*choice)),
                    );
                }
                menu
            })
        })
        .on_reset(
            move |cx| dirty.read(cx).settings().network.proxy != ProxyMode::default(),
            move |_, cx| {
                reset.update(cx, |store, cx| {
                    store.update(|settings| settings.network.proxy = ProxyMode::default(), cx)
                })
            },
        ),
    )
    .description(t!("settings.network.proxy_description"));
    let group = SettingGroup::new()
        .title(t!("settings.network.title"))
        .item(proxy);
    let Some(server) = network.manual() else {
        return group;
    };
    let summary = server.summary();
    group.item(SettingItem::new(
        t!("network.proxy.server"),
        SettingField::render(move |options, _, cx| {
            h_flex()
                .gap_2()
                .child(
                    div()
                        .id("proxy-server")
                        .test_support()
                        .aria_label(summary.clone())
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(summary.clone()),
                )
                .child(
                    Button::new("edit-proxy-server")
                        .outline()
                        .with_size(options.size())
                        .label(t!("settings.network.edit"))
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(EditProxyServer), cx)
                        }),
                )
        }),
    ))
}
