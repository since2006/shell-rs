//! 应用 › 网络: choosing the proxy of ShellRS's own requests (issue #204),
//! and keeping the [`AppProxy`] they go through in line with the settings.

use std::sync::Arc;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use super::Workspace;
use crate::app::{EditProxyServer, SetProxyMode};
use crate::i18n::t;
use crate::network::{
    AppProxy, InMemoryProxyPassword, KeychainProxyPassword, NetworkSettings, ProxyMode, ProxySaved,
    ProxyTester, open_proxy_dialog,
};

/// What 应用 › 网络 works with.
#[derive(Clone)]
pub struct NetworkServices {
    pub proxy: AppProxy,
    pub tester: ProxyTester,
}

impl NetworkServices {
    /// The keychain, and 测试 against the real update server.
    pub(super) fn system(settings: NetworkSettings) -> Self {
        Self {
            proxy: AppProxy::new(Arc::new(KeychainProxyPassword), settings),
            tester: Arc::new(|proxy| {
                crate::update::check_proxy(proxy).map_err(|error| error.to_string())
            }),
        }
    }

    /// No keychain and no network, as the UI tests start.
    pub(super) fn offline(settings: NetworkSettings) -> Self {
        Self {
            proxy: AppProxy::new(Arc::new(InMemoryProxyPassword::default()), settings),
            tester: Arc::new(|_| Err("offline".into())),
        }
    }
}

impl Workspace {
    pub fn set_network_services(&mut self, services: NetworkServices) {
        self.network = services;
    }

    /// The settings changed: requests go by them from now on.
    pub(super) fn sync_network(&self, cx: &App) {
        self.network
            .proxy
            .set(&self.settings().read(cx).settings().network);
    }

    /// 手动设置 without a server yet asks for one first, and is on once that
    /// is saved.
    pub(super) fn on_set_proxy_mode(
        &mut self,
        action: &SetProxyMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mode = action.0;
        let network = NetworkSettings {
            proxy: mode,
            ..self.settings().read(cx).settings().network
        };
        if network.mode() != mode {
            self.on_edit_proxy_server(&EditProxyServer, window, cx);
            return;
        }
        self.settings().clone().update(cx, |settings, cx| {
            settings.update(|settings| settings.network = network, cx)
        });
    }

    pub(super) fn on_edit_proxy_server(
        &mut self,
        _: &EditProxyServer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.weak_entity();
        open_proxy_dialog(
            self.settings().read(cx).settings().network.server,
            self.network.proxy.clone(),
            self.network.tester.clone(),
            move |saved, window, cx| {
                let _ = this.update(cx, |this, cx| this.save_proxy(saved, window, cx));
            },
            window,
            cx,
        );
    }

    /// The password is in use at once; the keychain takes it in the
    /// background, and one it refuses still serves until ShellRS quits.
    fn save_proxy(&mut self, saved: ProxySaved, window: &mut Window, cx: &mut Context<Self>) {
        let ProxySaved { server, password } = saved;
        if let Some(password) = password {
            let had_login = self
                .settings()
                .read(cx)
                .settings()
                .network
                .server
                .is_some_and(|server| server.user.is_some());
            let writes = had_login || password.is_some();
            let proxy = self.network.proxy.clone();
            proxy.use_password(password);
            // Nothing kept and nothing to keep: the keychain is left alone.
            if writes {
                cx.spawn_in(window, async move |_, cx| {
                    let saved = cx
                        .background_executor()
                        .spawn(async move { proxy.save_password() })
                        .await;
                    if let Err(error) = saved {
                        let _ = cx.update(|window, cx| {
                            window.push_notification(
                                Notification::error(error.to_string())
                                    .title(t!("network.proxy.password_not_saved")),
                                cx,
                            )
                        });
                    }
                })
                .detach();
            }
        }
        self.settings().clone().update(cx, |settings, cx| {
            settings.update(
                |settings| {
                    settings.network = NetworkSettings {
                        proxy: ProxyMode::Manual,
                        server: Some(server),
                    }
                },
                cx,
            )
        });
    }
}
