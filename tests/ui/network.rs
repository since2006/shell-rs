//! 应用 › 网络 › 代理 (issue #204): the proxy of ShellRS's own requests.
//! Nothing here reaches a network: 测试 is answered by the test.

use std::sync::Mutex;

use crate::support::*;
use shellrs::app::{EditProxyServer, SetProxyMode};
use shellrs::network::{
    AppProxy, InMemoryProxyPassword, NetworkSettings, ProxyMode, ProxyPasswordStore, ProxyProtocol,
    ProxyServer,
};
use shellrs::workspace::NetworkServices;

struct Fixture {
    handle: WindowHandle<Root>,
    workspace: Entity<Workspace>,
    proxy: AppProxy,
    keychain: Arc<InMemoryProxyPassword>,
    /// The passwords 测试 was run with.
    tested: Arc<Mutex<Vec<Option<String>>>>,
}

/// With 设置 › 应用 open, and 测试 passing for the password `secret`.
fn open_network_settings(cx: &mut TestAppContext) -> Fixture {
    let (handle, workspace) = open_workspace(cx);
    let keychain = Arc::new(InMemoryProxyPassword::default());
    let proxy = AppProxy::new(keychain.clone(), NetworkSettings::default());
    let tested = Arc::new(Mutex::new(Vec::new()));
    let services = NetworkServices {
        proxy: proxy.clone(),
        tester: Arc::new({
            let tested = tested.clone();
            move |proxy: AppProxy| {
                let password = proxy
                    .password()
                    .unwrap()
                    .map(|password| password.to_string());
                let passes = password.as_deref() == Some("secret");
                tested.lock().unwrap().push(password);
                if passes { Ok(()) } else { Err("407".into()) }
            }
        }),
    };
    workspace.update(cx, |workspace, _| workspace.set_network_services(services));
    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-8", cx)
    });
    Fixture {
        handle,
        workspace,
        proxy,
        keychain,
        tested,
    }
}

impl Fixture {
    fn saved(&self, cx: &mut TestAppContext) -> NetworkSettings {
        cx.update(|cx| {
            let workspace = self.workspace.read(cx);
            workspace.settings().read(cx).settings().network
        })
    }

    fn dispatch(&self, cx: &mut TestAppContext, action: impl gpui_kit::Action) {
        in_frame(cx, self.handle, |window, cx| {
            window.dispatch_action(Box::new(action), cx)
        });
    }

    fn type_into(&self, cx: &mut TestAppContext, field: &'static str, text: &str) {
        in_frame(cx, self.handle, |window, cx| {
            window.click(field, cx);
            window.input(text, cx);
        });
    }

    /// Choose the `nth` of 代理's dropdown, with the keyboard.
    fn choose(&self, cx: &mut TestAppContext, nth: usize) {
        in_frame(cx, self.handle, |window, cx| {
            window.click("settings-proxy", cx)
        });
        for key in std::iter::repeat_n("down", nth).chain(["enter"]) {
            in_frame(cx, self.handle, |window, cx| window.press(key, cx));
        }
    }

    fn shown_mode(&self, cx: &mut TestAppContext) -> Option<String> {
        in_frame(cx, self.handle, |window, _| {
            dropdown_value(window.find("settings-proxy").label())
        })
    }

    async fn test_result(&self, cx: &mut TestAppContext, wanted: &'static str) {
        in_frame(cx, self.handle, |window, cx| window.click("proxy-test", cx));
        cx.wait_for(
            self.handle.into(),
            Duration::from_secs(2),
            move |window, cx| {
                window.render_frame(cx);
                window
                    .try_find("proxy-test-result")
                    .is_some_and(|result| result.label() == Some(wanted))
            },
        )
        .await;
    }
}

fn server(user: Option<&str>) -> ProxyServer {
    ProxyServer {
        protocol: ProxyProtocol::Http,
        host: "10.0.0.1".into(),
        port: 8080,
        user: user.map(str::to_owned),
    }
}

/// 手动设置 is on once a server is saved, not when it is chosen.
#[gpui_kit::test]
async fn choosing_a_manual_proxy_asks_for_its_server(cx: &mut TestAppContext) {
    let fixture = open_network_settings(cx);
    let handle = fixture.handle;
    assert_eq!(fixture.shown_mode(cx).as_deref(), Some("跟随系统"));
    fixture.dispatch(cx, SetProxyMode(ProxyMode::Manual));
    in_frame(cx, handle, |window, cx| window.click("cancel", cx));
    wait_for_dialog_to_close(cx, handle).await;
    assert_eq!(fixture.saved(cx), NetworkSettings::default());

    fixture.dispatch(cx, SetProxyMode(ProxyMode::Manual));
    // An address with more in it is turned down, and the dialog stays.
    fixture.type_into(cx, "proxy-host", "http://10.0.0.1");
    fixture.type_into(cx, "proxy-port", "8080");
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find("form-error").label(),
            Some("代理地址只填主机名或 IP，不带 http:// 和端口")
        );
        window.click("proxy-host", cx);
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-a"
            } else {
                "ctrl-a"
            },
            cx,
        );
        window.input("10.0.0.1", cx);
    });
    fixture.type_into(cx, "proxy-user", "me");
    fixture.type_into(cx, "proxy-password", "wrong");
    fixture.test_result(cx, "407").await;
    in_frame(cx, handle, |window, cx| {
        window.click("proxy-password", cx);
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-a"
            } else {
                "ctrl-a"
            },
            cx,
        );
        window.input("secret", cx);
    });
    in_frame(cx, handle, |window, _| {
        assert!(
            window.try_find("proxy-test-result").is_none(),
            "what was tested is no longer what is typed"
        );
    });
    fixture.test_result(cx, "代理可用").await;
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    wait_for_dialog_to_close(cx, handle).await;

    let saved = fixture.saved(cx);
    assert_eq!(saved.mode(), ProxyMode::Manual);
    assert_eq!(saved.server, Some(server(Some("me"))));
    assert_eq!(
        fixture.keychain.read().unwrap().unwrap().as_str(),
        "secret",
        "in the keychain, not in the settings"
    );
    assert_eq!(fixture.shown_mode(cx).as_deref(), Some("手动设置"));
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find("proxy-server").label(),
            Some("HTTP 代理 · me@10.0.0.1:8080")
        );
    });

    // Another choice is on at once and keeps the server for later.
    let version = fixture.proxy.version();
    fixture.choose(cx, 2);
    assert_eq!(fixture.saved(cx).mode(), ProxyMode::Off);
    assert_ne!(fixture.proxy.version(), version, "requests go by it");
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("proxy-server").is_none())
    });
    fixture.choose(cx, 3);
    assert_eq!(fixture.saved(cx).mode(), ProxyMode::Manual);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("commit").is_none(), "nothing to ask")
    });
}

/// Editing starts from the password saved, and taking the login out of the
/// form takes it out of the keychain.
#[gpui_kit::test]
async fn the_saved_password_is_edited_and_goes_with_the_login(cx: &mut TestAppContext) {
    let fixture = open_network_settings(cx);
    let handle = fixture.handle;
    fixture.keychain.write(Some("secret")).unwrap();
    cx.update(|cx| {
        let settings = fixture.workspace.read(cx).settings().clone();
        settings.update(cx, |settings, cx| {
            settings.update(
                |settings| {
                    settings.network = NetworkSettings {
                        proxy: ProxyMode::Manual,
                        server: Some(server(Some("me"))),
                    }
                },
                cx,
            )
        });
    });
    cx.run_until_parked();

    fixture.dispatch(cx, EditProxyServer);
    fixture.test_result(cx, "代理可用").await;
    assert_eq!(
        *fixture.tested.lock().unwrap(),
        [Some("secret".to_string())]
    );
    let select_all = if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    for field in ["proxy-user", "proxy-password"] {
        in_frame(cx, handle, |window, cx| {
            window.click(field, cx);
            window.press(select_all, cx);
            window.press("backspace", cx);
        });
    }
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    wait_for_dialog_to_close(cx, handle).await;
    assert_eq!(fixture.saved(cx).server, Some(server(None)));
    assert!(fixture.keychain.read().unwrap().is_none());
}
