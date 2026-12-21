//! The host dialog: authentication, 连接方式 (jump hosts and proxies),
//! 备注, passwords in the keychain and 测试连接.

use crate::support::*;
use shellrs::host::{Backspace, IdleKeepalive, IdleSend, SendDelay, SerialSettings};

#[gpui_kit::test]
async fn a_host_without_a_password_says_what_it_tries_and_is_saved_as_such(
    cx: &mut TestAppContext,
) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        // A new host logs in with a password.
        let sources = window.within("host-auth-source");
        assert_eq!(sources.find(0usize).selected(), Some(true));
        assert!(window.find("host-password").visible());
        assert!(window.try_find("host-no-password-note").is_none());
        window.click("host-name", cx);
        window.input("box", cx);
        window.click("host-address", cx);
        window.input("10.0.0.9", cx);
        window.within("host-auth-source").click(2usize, cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert!(window.find("host-user").visible());
        assert!(window.try_find("host-password").is_none());
        assert!(window.try_find("host-credential").is_none());
        assert_eq!(
            window.find("host-no-password-note").label(),
            Some("依次尝试免认证、SSH Agent 和 ~/.ssh 的默认私钥。")
        );
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        let host = &store.hosts()[0];
        assert_eq!(host.auth, AuthKind::NoPassword);
        assert_eq!(host.credential, None);
        assert_eq!(
            store.login(host.id).unwrap().method,
            LoginMethod::NoPassword
        );
    });
}

/// The user name sits beside the password or the credential, and takes
/// the row alone when there is neither.
#[gpui_kit::test]
async fn the_user_sits_beside_the_password_or_the_credential(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    let beside = |window: &mut gpui_kit::Window, left: &'static str, right: &'static str| {
        let (left, right) = (window.find(left).bounds(), window.find(right).bounds());
        assert_eq!(left.origin.y, right.origin.y, "same row");
        assert!(
            left.origin.x + left.size.width <= right.origin.x,
            "left of it"
        );
        left.size.width
    };
    let mut half = gpui_kit::px(0.);
    in_frame(cx, handle, |window, cx| {
        half = beside(window, "host-user", "host-password");
        window.within("host-auth-source").click(1usize, cx);
    });
    in_frame(cx, handle, |window, cx| {
        beside(window, "host-credential-user", "host-credential");
        window.within("host-auth-source").click(2usize, cx);
    });
    in_frame(cx, handle, |window, _| {
        let user = window.find("host-user").bounds();
        assert!(user.size.width > half * 1.8, "{user:?} against {half:?}");
        // As wide as the address and its port together.
        let address = window.find("host-address").bounds();
        let port = window.find("host-port").bounds();
        assert_eq!(user.origin.x, address.origin.x);
        assert_eq!(
            user.origin.x + user.size.width,
            port.origin.x + port.size.width
        );
    });
}

/// A store with three hosts to jump through or to, in this order:
/// 阿里云99, 禅道 and 内网库.
fn store_with_jump_hosts() -> (HostStore, [HostId; 3]) {
    let mut store = HostStore::empty();
    let ids = [
        ("阿里云99", "120.25.220.186"),
        ("禅道", "8.138.95.125"),
        ("内网库", "10.0.0.5"),
    ]
    .map(|(name, host)| {
        store.insert_unnotified(HostDraft::new(
            name,
            host,
            22,
            "root",
            AuthKind::Password,
            None,
        ))
    });
    (store, ids)
}

/// Pick the host called `name` with the jump-host picker, the way a person
/// with many hosts would: by searching for it.
fn add_jump_host(cx: &mut TestAppContext, handle: WindowHandle<Root>, name: &str) {
    in_frame(cx, handle, |window, cx| {
        window.click("jump-add-trigger", cx)
    });
    in_frame(cx, handle, |window, cx| window.input(name, cx));
    in_frame(cx, handle, |window, cx| window.press("enter", cx));
}

fn chain(window: &mut gpui_kit::Window) -> Option<String> {
    window.find("host-route-chain").label().map(str::to_string)
}

#[gpui_kit::test]
async fn a_host_goes_through_the_jump_hosts_it_lists_in_order(cx: &mut TestAppContext) {
    let (store, [aliyun, zentao, _]) = store_with_jump_hosts();
    let (handle, workspace) = open_workspace_with_store(cx, store);
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        // A new host connects directly, with nothing more to fill in.
        let routes = window.within("host-route");
        assert_eq!(routes.find(0usize).selected(), Some(true));
        assert!(window.try_find("host-route-chain").is_none());
        window.click("host-name", cx);
        window.input("db", cx);
        window.click("host-address", cx);
        window.input("10.0.9.9", cx);
        window.within("host-route").click(1usize, cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(chain(window).as_deref(), Some("本机 → 当前主机"));
        assert_eq!(
            window.find("host-route-note").label(),
            Some("按顺序经过跳板连接。")
        );
        window.click("commit", cx);
    });
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("form-error").label(), Some("请添加跳板主机"));
    });

    add_jump_host(cx, handle, "阿里云");
    add_jump_host(cx, handle, "禅道");
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            chain(window).as_deref(),
            Some("本机 → 阿里云99 → 禅道 → 当前主机")
        );
        assert_eq!(
            window.find(("jump-hop", aliyun.0)).label(),
            Some("阿里云99")
        );
        assert!(window.find(("jump-hop", zentao.0)).visible());
        // Taking the first one off and adding it back puts it last.
        window.click(("remove-jump-hop", 0usize), cx);
    });
    in_frame(cx, handle, |window, _| {
        assert_eq!(chain(window).as_deref(), Some("本机 → 禅道 → 当前主机"));
        assert!(window.try_find(("jump-hop", aliyun.0)).is_none());
    });
    // Searching by address finds it too.
    add_jump_host(cx, handle, "120.25");
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            chain(window).as_deref(),
            Some("本机 → 禅道 → 阿里云99 → 当前主机")
        );
        // Off the picker first: a focused picker opens on the commit.
        window.click("host-name", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        let created = store.hosts().last().unwrap();
        assert_eq!(created.name.as_ref(), "db");
        assert_eq!(created.route, Route::Jump(vec![Some(zentao), Some(aliyun)]));
    });
}

#[gpui_kit::test]
async fn a_deleted_jump_host_keeps_its_place_until_it_is_removed(cx: &mut TestAppContext) {
    let (mut store, [aliyun, zentao, inner]) = store_with_jump_hosts();
    store.update_unnotified(
        inner,
        HostDraft::new("内网库", "10.0.0.5", 22, "root", AuthKind::Password, None)
            .with_route(Route::Jump(vec![Some(aliyun)])),
    );
    store.remove_unnotified(aliyun);
    let (handle, workspace) = open_workspace_with_store(cx, store);
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(EditHost(inner)), cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.within("host-route").find(1usize).selected(),
            Some(true)
        );
        assert_eq!(
            chain(window).as_deref(),
            Some("本机 → 已删除的主机 → 当前主机")
        );
        assert_eq!(
            window.find(("jump-hop-deleted", 0usize)).label(),
            Some("已删除的主机")
        );
        window.click("commit", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find("form-error").label(),
            Some("请移除已删除的跳板主机")
        );
        window.click(("remove-jump-hop", 0usize), cx);
    });
    add_jump_host(cx, handle, "禅道");
    in_frame(cx, handle, |window, cx| {
        assert_eq!(chain(window).as_deref(), Some("本机 → 禅道 → 当前主机"));
        window.click("host-name", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert_eq!(
            store.host(inner).unwrap().route,
            Route::Jump(vec![Some(zentao)])
        );
    });
}

#[gpui_kit::test]
async fn testing_a_connection_through_a_jump_host_sends_its_login(cx: &mut TestAppContext) {
    let (store, _) = store_with_jump_hosts();
    let tester = Arc::new(FakeConnectionTester::default());
    let (handle, _) = open_workspace_with_tester(cx, store, tester.clone());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        window.click("host-name", cx);
        window.input("db", cx);
        window.click("host-address", cx);
        window.input("10.0.9.9", cx);
        window.within("host-route").click(1usize, cx);
    });
    add_jump_host(cx, handle, "阿里云");
    in_frame(cx, handle, |window, cx| {
        window.click("host-name", cx);
        window.click("test-connection", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    let routes = tester.routes();
    let [(LoginRoute::Jump(hops), None)] = routes.as_slice() else {
        panic!("not one test through a jump host: {routes:?}");
    };
    let [JumpLogin::Host { name, login }] = hops.as_slice() else {
        panic!("not one jump host: {hops:?}");
    };
    assert_eq!(name, "阿里云99");
    assert_eq!(
        **login,
        HostLogin::manual("120.25.220.186", 22, "root", AuthKind::Password)
    );
}

#[gpui_kit::test]
async fn a_hosts_notes_take_several_lines_and_come_back_when_edited(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        window.click("host-name", cx);
        window.input("db", cx);
        window.click("host-address", cx);
        window.input("10.0.9.9", cx);
        window.click("host-notes", cx);
        window.input("机房 A", cx);
        // Enter starts a new line; it does not submit the dialog.
        window.press("enter", cx);
        window.input("负责人：张三", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert!(window.find("commit").visible());
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let id = cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        let host = &store.hosts()[0];
        assert_eq!(host.notes.as_ref(), "机房 A\n负责人：张三");
        host.id
    });

    // Edited, the notes are there to change. The closed dialog took the
    // focus with it, so the list takes it back first.
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", id.0), cx);
        window.dispatch_action(Box::new(EditHost(id)), cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.click("host-notes", cx);
        window.press("secondary-a", cx);
        window.input("已下线", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert_eq!(store.host(id).unwrap().notes.as_ref(), "已下线");
    });
}

#[gpui_kit::test]
async fn deleting_a_jump_host_leaves_the_connection_behind_it_alone(cx: &mut TestAppContext) {
    let (mut store, [aliyun, _, inner]) = store_with_jump_hosts();
    store.update_unnotified(
        inner,
        HostDraft::new("内网库", "10.0.0.5", 22, "root", AuthKind::Password, None)
            .with_route(Route::Jump(vec![Some(aliyun)])),
    );
    let remote = Arc::new(RecordingRemoteProvider::default());
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        store,
        remote.clone(),
        Arc::new(FakeConnectionTester::default()),
    );
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ConnectHost(inner)), cx)
    });
    // The terminal is given the way there, jump host and all.
    let logins = remote.logins();
    let [login] = logins.as_slice() else {
        panic!("not one connection: {logins:?}");
    };
    assert!(
        matches!(&login.route, LoginRoute::Jump(hops)
            if matches!(hops.as_slice(), [JumpLogin::Host { name, .. }] if name == "阿里云99")),
        "{:?}",
        login.route
    );

    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(DeleteHost(aliyun)), cx)
    });
    in_frame(cx, handle, |window, cx| window.click("ok", cx));
    cx.run_until_parked();
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert!(store.host(aliyun).is_none());
        assert_eq!(store.host(inner).unwrap().route, Route::Jump(vec![None]));
    });
    // Not reconnected: that would only fail now.
    assert_eq!(remote.logins().len(), 1);
}

#[gpui_kit::test]
async fn a_host_reached_through_a_proxy_command_keeps_the_command(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        window.click("host-name", cx);
        window.input("app", cx);
        window.click("host-address", cx);
        window.input("app.example.com", cx);
        window.within("host-route").click(3usize, cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find("host-route-note").label(),
            Some("同 OpenSSH 的 ProxyCommand，可用 %h、%p、%r。")
        );
        window.click("commit", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("form-error").label(), Some("请填写代理命令"));
        window.click("host-proxy-command", cx);
        window.input("cloudflared access ssh --hostname %h", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert_eq!(
            store.hosts()[0].route,
            Route::ProxyCommand(shellrs::host::ProxyCommandSettings::new(
                "cloudflared access ssh --hostname %h"
            ))
        );
    });
}

#[gpui_kit::test]
async fn a_telnet_host_is_offered_no_proxy_command(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        assert!(window.within("host-route").try_find(3usize).is_some());
        window.within("host-route").click(3usize, cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert!(window.find("host-proxy-command").visible());
        window.within("host-protocol").click(1usize, cx);
    });
    in_frame(cx, handle, |window, _| {
        // Back to direct: what a Telnet host can take.
        let routes = window.within("host-route");
        assert!(routes.try_find(3usize).is_none());
        assert_eq!(routes.find(0usize).selected(), Some(true));
        assert!(window.try_find("host-proxy-command").is_none());
    });
}

#[gpui_kit::test]
async fn a_host_behind_a_proxy_keeps_the_proxys_password_in_the_keychain(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let tester = Arc::new(FakeConnectionTester::default());
    let (handle, workspace) = open_workspace_with_tester(
        cx,
        HostStore::empty().with_secrets(secrets.clone()),
        tester.clone(),
    );
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        window.click("host-name", cx);
        window.input("abroad", cx);
        window.click("host-address", cx);
        window.input("203.0.113.7", cx);
        window.within("host-route").click(2usize, cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-proxy-kind").value(), Some("HTTP 代理"));
        window.click("commit", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("form-error").label(), Some("请输入代理地址"));
        window.within("host-proxy-kind").click("input", cx);
    });
    for key in ["down", "enter"] {
        in_frame(cx, handle, |window, cx| window.press(key, cx));
    }
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-proxy-kind").value(), Some("SOCKS5 代理"));
        window.click("host-proxy-host", cx);
        window.input("127.0.0.1", cx);
        window.click("host-proxy-port", cx);
        window.input("7890", cx);
        // The proxy's login is below the window's fold.
        let position = window.find("host-proxy-port").bounds().center();
        window.dispatch_event(
            gpui_kit::ScrollEvent {
                position,
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-300.))),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                source: gpui_kit::ScrollSource::Pointer,
            }
            .to_platform_input(),
            cx,
        );
    });
    in_frame(cx, handle, |window, cx| {
        window.click("host-proxy-password", cx);
        window.input("hunter2", cx);
        window.click("commit", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find("form-error").label(),
            Some("填写代理密码时请同时填写用户名")
        );
        window.click("host-proxy-user", cx);
        window.input("me", cx);
        window.click("test-connection", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    let proxy = ProxySettings::new(ProxyKind::Socks5, "127.0.0.1", 7890).with_user("me");
    // The test takes the password from the form, saved or not.
    assert_eq!(
        tester.routes(),
        [(
            LoginRoute::Proxy((&proxy).into()),
            Some("hunter2".to_string())
        )]
    );
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    wait_for_dialog_to_close(cx, handle).await;

    assert_eq!(
        secrets
            .get(&SecretRef::proxy("me", "127.0.0.1", 7890))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some("hunter2")
    );
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert_eq!(store.hosts()[0].route, Route::Proxy(proxy));
    });
}

#[gpui_kit::test]
async fn an_edit_leaves_open_tabs_as_they_took_the_host(cx: &mut TestAppContext) {
    let (store, id) = one_host_store(AuthKind::Password);
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", id.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        factory.starts() == 1
            && window.find("status-connection").label() == Some("已连接 prompt-host")
    })
    .await;

    cx.update(|cx| {
        let store = workspace.read(cx).store().clone();
        store.update(cx, |store, cx| {
            let mut draft = store.host(id).unwrap().draft();
            draft.address = "new.example.test".into();
            draft.name = "renamed".into();
            assert!(store.update(id, draft, cx));
        });
    });
    cx.run_until_parked();
    // The tab keeps its name and connection; the host list has the new.
    in_frame(cx, handle, |window, _| {
        assert_eq!(factory.starts(), 1, "still the old connection");
        assert_eq!(
            window.find("status-connection").label(),
            Some("已连接 prompt-host")
        );
        assert_eq!(
            window.find(("terminal-tab", 1_u64)).label(),
            Some("prompt-host")
        );
        assert!(
            window
                .within("host-tree")
                .try_find(("host-row", id.0))
                .is_some()
        );
    });

    dispatch_from_workspace(cx, handle, ReconnectTerminal(RemoteTerminalId(1)));
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.starts() == 2
    })
    .await;
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        let tab = workspace.terminal(id, cx).unwrap().read(cx);
        assert_eq!(tab.host().address.as_ref(), "example.test");
    });
}

#[gpui_kit::test]
async fn an_edit_changes_the_protocol_unless_something_holds_it(cx: &mut TestAppContext) {
    let mut store = HostStore::empty();
    let jump = store.insert_unnotified(HostDraft::new(
        "jump",
        "10.0.0.1",
        22,
        "root",
        AuthKind::Password,
        None,
    ));
    let behind = store.insert_unnotified(
        HostDraft::new("db", "10.0.0.2", 22, "root", AuthKind::Password, None)
            .with_route(Route::Jump(vec![Some(jump)])),
    );
    let (handle, workspace) = open_workspace_with_store(cx, store);

    // Another host goes through the jump host: it stays SSH.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(EditHost(jump)), cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.within("host-protocol").click(1usize, cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.within("host-protocol").find(0usize).selected(),
            Some(true)
        );
        window.click("cancel", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;

    // The host behind it is free: SSH to Telnet, the port following.
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", behind.0), cx);
        window.dispatch_action(Box::new(EditHost(behind)), cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.within("host-protocol").click(1usize, cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-port").value(), Some("23"));
        assert_eq!(window.find("host-address").value(), Some("10.0.0.2"));
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        let host = store.host(behind).unwrap();
        assert!(host.protocol.telnet().is_some());
        assert_eq!((host.address.as_ref(), host.port), ("10.0.0.2", 23));
        assert_eq!(host.route, Route::Jump(vec![Some(jump)]));
    });
}

/// A serial or Telnet host made SSH starts with a new SSH host's login,
/// a password as root: a serial host keeps none, and a Telnet host's
/// 自动登录 (here with a credential) is not one.
#[gpui_kit::test]
async fn a_host_made_ssh_starts_with_a_new_hosts_login(cx: &mut TestAppContext) {
    let mut store = HostStore::empty();
    let credential = store.insert_credential_unnotified(CredentialDraft::new(
        "交换机",
        CredentialKind::Password,
        "admin",
    ));
    let serial = store.insert_unnotified(HostDraft::serial(
        "console",
        "/dev/ttyUSB0",
        SerialSettings::default(),
        None,
    ));
    let telnet = store.insert_unnotified(
        HostDraft::telnet("switch", "10.0.0.5", 23, None).with_credential(credential),
    );
    let (handle, workspace) = open_workspace_with_store(cx, store);

    for id in [serial, telnet] {
        in_frame(cx, handle, |window, cx| {
            window.click(("host-row", id.0), cx);
            window.dispatch_action(Box::new(EditHost(id)), cx)
        });
        in_frame(cx, handle, |window, cx| {
            window.within("host-protocol").click(0usize, cx)
        });
        in_frame(cx, handle, |window, cx| {
            let sources = window.within("host-auth-source");
            assert_eq!(sources.find(0usize).selected(), Some(true));
            assert_eq!(window.find("host-user").value(), Some("root"));
            if id == serial {
                window.click("host-address", cx);
                window.input("10.0.0.9", cx);
            }
            window.click("commit", cx);
        });
        wait_for_dialog_to_close(cx, handle).await;
        cx.update(|cx| {
            let store = workspace.read(cx).store().read(cx);
            let host = store.host(id).unwrap();
            assert!(host.is_ssh());
            assert_eq!(
                (host.user.as_ref(), host.auth, host.credential),
                ("root", AuthKind::Password, None)
            );
        });
    }
}

/// The error is painted above the dialog and its backdrop, not under them:
/// a click on it reaches it, and puts it away, instead of landing on the
/// backdrop.
#[gpui_kit::test]
async fn a_form_error_sits_above_the_dialog_and_a_click_puts_it_away(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        window.click("host-name", cx);
        window.click("commit", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("form-error").is_some()
    })
    .await;

    in_frame(cx, handle, |window, cx| window.click("form-error", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).is_empty()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        assert!(window.find("commit").visible(), "the dialog stays open");
    });
}

#[gpui_kit::test]
async fn a_host_without_an_address_is_not_saved(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    for (name, address) in [("", ""), ("", "   "), ("web-01", "")] {
        in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
        in_frame(cx, handle, |window, cx| {
            window.click("host-name", cx);
            window.input(name, cx);
            window.click("host-address", cx);
            window.input(address, cx);
            window.click("commit", cx);
        });
        in_frame(cx, handle, |window, _| {
            assert!(window.find("commit").visible());
            assert_eq!(window.find("form-error").label(), Some("请输入地址"));
        });
        cx.update(|cx| assert!(workspace.read(cx).store().read(cx).hosts().is_empty()));
        in_frame(cx, handle, |window, cx| window.press("escape", cx));
        wait_for_dialog_to_close(cx, handle).await;
    }
}

#[gpui_kit::test]
async fn a_blank_host_name_uses_the_address_and_is_saved(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("shellrs.db");
    let store = HostStore::load(HostDatabase::open(&path).unwrap()).unwrap();
    let (handle, workspace) = open_workspace_with_store(cx, store);
    for (name, address) in [("", "example.com"), ("   ", "10.0.0.2")] {
        in_frame(cx, handle, |window, cx| {
            // Saving closes the dialog and leaves focus outside the host panel.
            window.click("host-search", cx);
            window.click("new-host-panel", cx);
        });
        in_frame(cx, handle, |window, cx| {
            window.click("host-name", cx);
            window.input(name, cx);
            window.click("host-address", cx);
            window.input(&format!(" {address} "), cx);
            window.click("commit", cx);
        });
        wait_for_dialog_to_close(cx, handle).await;
        cx.update(|cx| {
            let store = workspace.read(cx).store().read(cx);
            let host = store
                .hosts()
                .iter()
                .find(|host| host.address == address)
                .unwrap();
            assert_eq!(host.name.as_ref(), address);
        });
    }
    let saved = HostDatabase::open(&path).unwrap().load().unwrap();
    assert_eq!(saved.hosts.len(), 2);
    for host in saved.hosts {
        assert_eq!(host.name, host.address);
    }
}

#[gpui_kit::test]
async fn new_host_dialog_validates_then_inserts(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-host-panel", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("commit").visible());
        assert!(window.try_find("form-error").is_none());

        // The address and its port share a row, and so do the user name and
        // its password below them; the name above takes the row's whole
        // width.
        let [name, host, port, user, password] = [
            "host-name",
            "host-address",
            "host-port",
            "host-user",
            "host-password",
        ]
        .map(|id| window.find(id).bounds());
        assert_eq!(host.top(), port.top());
        assert!(host.right() < port.left() && host.size.width > port.size.width);
        assert!(name.bottom() < host.top() && user.top() > host.bottom());
        assert_eq!((name.left(), name.right()), (host.left(), port.right()));
        assert_eq!(user.top(), password.top());
        assert_eq!((user.left(), password.right()), (name.left(), name.right()));
        assert!(user.right() < password.left());

        // An empty form is rejected and the dialog stays open. The commit
        // action is dispatched deferred, so the error shows after effects run.
        // The dialog's focus trap owns focus until a field is clicked.
        window.click("host-name", cx);
        assert_eq!(window.find("host-name").focused(), Some(true));
        window.click("commit", cx);
    })
    .unwrap();
    // The commit action is dispatched deferred; wait for its error line.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find("form-error")
            .is_some_and(|error| error.visible())
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("commit").visible());
        // The error pops up as a notification over the dialog, not as a line
        // at the bottom of the form.
        assert_eq!(window.notifications(cx).len(), 1);
        assert_eq!(window.find("form-error").label(), Some("请输入地址"));
        window.click("commit", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // Trying again replaces it instead of stacking another.
        assert_eq!(window.notifications(cx).len(), 1);

        window.click("host-name", cx);
        window.input("db-02", cx);
        window.click("host-address", cx);
        window.input("10.0.3.7", cx);
        window.click("commit", cx);
    })
    .unwrap();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    // The error was about the dialog, which is gone: so is the error.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).is_empty() && window.try_find("form-error").is_none()
    })
    .await;

    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        let created = store
            .hosts()
            .iter()
            .find(|host| host.name == "db-02")
            .expect("db-02 inserted");
        assert_eq!(created.address.as_ref(), "10.0.3.7");
        assert_eq!(created.port, 22);
    });
}

/// What the user reported: the keychain has the working password, the edit
/// dialog's field has been changed to a wrong one, and 「测试连接」 must try the
/// field — without saving anything.
#[gpui_kit::test]
async fn testing_a_connection_logs_in_with_what_the_form_shows(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let (store, id, endpoint) = store_with_secrets(secrets.clone());
    secrets.set(&endpoint, "hunter2").unwrap();
    let tester = Arc::new(FakeConnectionTester::failing("用户名或密码错误"));
    let (handle, workspace) = open_workspace_with_tester(cx, store, tester.clone());

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(EditHost(id)), cx);
    })
    .unwrap();
    // The saved password is read on a background thread, then fills the field.
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("host-password", cx);
        window.press("secondary-a", cx);
        window.input("wrong-password", cx);
        window.click("host-port", cx);
        window.press("secondary-a", cx);
        window.input("2222", cx);
        window.click("test-connection", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;

    assert_eq!(
        tester.requests(),
        [(
            "10.0.2.5".to_string(),
            2222,
            "postgres".to_string(),
            Some("wrong-password".to_string())
        )]
    );
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // Nothing was saved, and the dialog stays open to fix the field.
        assert!(window.find("commit").visible());
    })
    .unwrap();
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert_eq!(store.host(id).unwrap().port, 22);
    });
    assert_eq!(
        secrets
            .get(&endpoint)
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some("hunter2"),
        "测试连接不写钥匙串"
    );
}

#[gpui_kit::test]
async fn a_connection_test_needs_a_host_and_a_user_first(cx: &mut TestAppContext) {
    let tester = Arc::new(FakeConnectionTester::default());
    let (handle, _) = open_workspace_with_tester(cx, HostStore::empty(), tester.clone());

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-host-panel", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let test = window.find("test-connection").bounds();
        let cancel = window.find("cancel").bounds();
        let commit = window.find("commit").bounds();
        assert!(test.right() < cancel.left());
        assert!(cancel.right() < commit.left());
        assert!(window.notifications(cx).is_empty());
        window.click("test-connection", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // Reported at once as a failed test; the form shows no result of its own.
        assert_eq!(window.notifications(cx).len(), 1);
        assert!(window.try_find("form-error").is_none());
        window.click("host-address", cx);
        window.input("10.0.3.7", cx);
        window.click("host-user", cx);
        #[cfg(target_os = "macos")]
        window.press("secondary-a", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("ctrl-a", cx);
        window.press("backspace", cx);
        window.click("test-connection", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.notifications(cx).len(), 2, "没有用户名也不该去连");
    })
    .unwrap();
    assert!(tester.requests().is_empty());
}

#[gpui_kit::test]
async fn a_first_seen_host_key_is_put_to_the_user_above_the_host_dialog(cx: &mut TestAppContext) {
    let tester = Arc::new(FakeConnectionTester::asking_trust());
    let (store, id) = one_host_store(AuthKind::Password);
    let (handle, _) = open_workspace_with_tester(cx, store, tester.clone());

    // Trust: the question reaches the tester as a yes.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(EditHost(id)), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("test-connection", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        window.try_find("ok").is_some()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("ok", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    assert_eq!(tester.trust_answers(), [true]);

    // Escape dismisses the question, which declines it; the host dialog
    // underneath stays open.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("ok").is_none());
        window.click("test-connection", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        window.try_find("ok").is_some()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 2
    })
    .await;
    assert_eq!(tester.trust_answers(), [true, false]);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("commit").visible());
    })
    .unwrap();
}

/// A store holding one host, wired to a keychain the test can inspect.
fn store_with_secrets(secrets: Arc<InMemorySecretStore>) -> (HostStore, HostId, SecretRef) {
    let mut store = HostStore::empty();
    let id = store.insert_unnotified(HostDraft::new(
        "db-01",
        "10.0.2.5",
        22,
        "postgres",
        AuthKind::Password,
        None,
    ));
    let endpoint = store.host(id).unwrap().password_secret();
    (store.with_secrets(secrets), id, endpoint)
}

#[gpui_kit::test]
async fn a_new_host_saves_its_password_to_the_keychain(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let (handle, workspace) =
        open_workspace_with_store(cx, HostStore::empty().with_secrets(secrets.clone()));

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-host-panel", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("host-name", cx);
        window.input("db-02", cx);
        window.click("host-address", cx);
        window.input("10.0.3.7", cx);
        window.click("host-password", cx);
        window.input("hunter2", cx);
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    cx.run_until_parked();

    assert_eq!(
        secrets
            .get(&SecretRef::password("root", "10.0.3.7", 22))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some("hunter2")
    );

    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        let created = store
            .hosts()
            .iter()
            .find(|host| host.name == "db-02")
            .expect("db-02 inserted");
        assert!(
            !format!("{created:?}").contains("hunter2"),
            "主机本身不该带着密码"
        );
    });
}

#[gpui_kit::test]
async fn editing_the_host_moves_the_saved_password_with_it(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let (store, id, endpoint) = store_with_secrets(secrets.clone());
    secrets.set(&endpoint, "hunter2").unwrap();
    let (handle, _) = open_workspace_with_store(cx, store);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(EditHost(id)), cx);
    })
    .unwrap();
    // The saved password is read on a background thread, then fills the field.
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("host-password").visible());
        window.click("host-address", cx);
        window.press("secondary-a", cx);
        window.input("10.9.9.9", cx);
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    cx.run_until_parked();

    assert_eq!(
        secrets
            .get(&SecretRef::password("postgres", "10.9.9.9", 22))
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some("hunter2"),
        "预填的密码应当跟着主机搬到新端点"
    );
    assert_eq!(
        secrets
            .get(&endpoint)
            .unwrap()
            .as_deref()
            .map(String::as_str),
        None,
        "没有主机再用旧端点了，旧条目应当被清掉"
    );
}

#[gpui_kit::test]
async fn clearing_the_password_field_forgets_the_saved_password(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let (store, id, endpoint) = store_with_secrets(secrets.clone());
    secrets.set(&endpoint, "hunter2").unwrap();
    let (handle, _) = open_workspace_with_store(cx, store);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(EditHost(id)), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("host-password", cx);
        window.press("secondary-a", cx);
        window.press("backspace", cx);
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    cx.run_until_parked();

    assert_eq!(
        secrets
            .get(&endpoint)
            .unwrap()
            .as_deref()
            .map(String::as_str),
        None,
        "清空字段就是要删掉已保存的密码"
    );
}

#[gpui_kit::test]
async fn deleting_the_last_host_on_an_endpoint_forgets_its_password(cx: &mut TestAppContext) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let (store, id, endpoint) = store_with_secrets(secrets.clone());
    secrets.set(&endpoint, "hunter2").unwrap();
    let (handle, _) = open_workspace_with_store(cx, store);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(DeleteHost(id)), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("ok", cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        secrets
            .get(&endpoint)
            .unwrap()
            .as_deref()
            .map(String::as_str),
        None,
        "最后一个用这个端点的主机没了，密码也该没了"
    );
}

#[gpui_kit::test]
async fn a_dialogs_choices_are_equal_segments_of_one_track(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_credentials(
        cx,
        HostStore::seed(),
        Arc::new(RecordingRemoteProvider::default()),
        Arc::new(FakeConnectionTester::default()),
    );
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        let name = window.find("host-name").bounds();
        let mut group = window.within("host-auth-source");
        let segments = [0usize, 1, 2].map(|ix| group.find(ix));
        let selected: Vec<_> = segments.iter().map(|segment| segment.selected()).collect();
        assert_eq!(selected, [Some(true), Some(false), Some(false)]);
        let [password, saved, keyless] = segments.map(|segment| segment.bounds());
        // Side by side in one row, sharing the track equally (to the
        // layout's rounding). The track spans the form like the name field
        // above it, and the segments fill it but for its inset.
        for segment in [saved, keyless] {
            assert_eq!(segment.top(), password.top());
            assert_eq!(segment.size.height, password.size.height);
            assert!((segment.size.width - password.size.width).abs() <= px(1.));
        }
        assert!(password.right() <= saved.left() && saved.right() <= keyless.left());
        assert!(name.left() < password.left() && keyless.right() < name.right());
        assert!(password.size.width * 3. > name.size.width * 0.95);
        group.click(1usize, cx);
    });
    in_frame(cx, handle, |window, _| {
        let group = window.within("host-auth-source");
        assert_eq!(group.find(1usize).selected(), Some(true));
        assert_eq!(group.find(0usize).selected(), Some(false));
        assert!(window.find("host-credential").visible());
    });
}

/// Scroll the host dialog's body down, from over `anchor`: what is below
/// the window's fold comes up.
fn scroll_dialog_down(window: &mut gpui_kit::Window, anchor: &'static str, cx: &mut App) {
    let position = window.find(anchor).bounds().center();
    window.dispatch_event(
        gpui_kit::ScrollEvent {
            position,
            delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-600.))),
            modifiers: gpui_kit::Modifiers::default(),
            touch_phase: gpui_kit::TouchPhase::Moved,
            source: gpui_kit::ScrollSource::Pointer,
        }
        .to_platform_input(),
        cx,
    );
}

#[gpui_kit::test]
async fn one_time_codes_are_folded_under_advanced_and_kept_in_the_keychain(
    cx: &mut TestAppContext,
) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let tester = Arc::new(FakeConnectionTester::default());
    let (handle, workspace) = open_workspace_with_tester(
        cx,
        HostStore::empty().with_secrets(secrets.clone()),
        tester.clone(),
    );
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        // Folded away at first.
        assert!(window.try_find("host-advanced").is_some());
        assert!(window.try_find("host-totp").is_none());
        window.click("host-name", cx);
        window.input("bastion", cx);
        window.click("host-address", cx);
        window.input("10.0.0.9", cx);
        window.click("host-password", cx);
        window.input("hunter2", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-totp").checked(), Some(false));
        assert!(window.try_find("host-totp-secret").is_none());
        // What unfolded is below the fold.
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-totp", cx));
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-totp").checked(), Some(true));
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert!(window.find("host-totp-prompt").visible());
        window.click("commit", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("form-error").label(), Some("填写 OTP 密钥"));
        window.click("host-totp-secret", cx);
        window.input("JBSW1Y3DP", cx);
        window.click("commit", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find("form-error").label(),
            Some("OTP 密钥不是有效的 Base32")
        );
        window.click("host-totp-secret", cx);
        window.press("secondary-a", cx);
        window.input("jbsw y3dp ehpk 3pxp", cx);
        window.click("host-totp-prompt", cx);
        window.input("OTP verification code", cx);
        window.click("test-connection", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        tester.totps().len() == 1
    })
    .await;
    // 测试连接 fills in codes from the secret typed, saved or not.
    let tested = tester.totps();
    let [(Some(totp), Some(typed))] = tested.as_slice() else {
        panic!("the test fills in no codes: {tested:?}");
    };
    assert_eq!(totp.prompt.as_deref(), Some("OTP verification code"));
    assert_eq!(typed, "JBSWY3DPEHPK3PXP");

    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    wait_for_dialog_to_close(cx, handle).await;
    let host = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].clone());
    assert_eq!(
        host.totp,
        Some(TotpSettings {
            prompt: Some("OTP verification code".into()),
        })
    );
    // Written as it is kept, and only in the keychain.
    assert_eq!(
        secrets
            .get(&host.totp_secret())
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some("JBSWY3DPEHPK3PXP")
    );
    assert!(!format!("{host:?}").contains("JBSWY3DP"));
    let login = cx.update(|cx| workspace.read(cx).store().read(cx).login(host.id).unwrap());
    assert_eq!(login.totp.unwrap().secret, host.totp_secret());
}

#[gpui_kit::test]
async fn a_host_with_one_time_codes_opens_unfolded_and_turning_them_off_forgets_the_secret(
    cx: &mut TestAppContext,
) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let mut store = HostStore::empty();
    let id = store.insert_unnotified(
        HostDraft::new("bastion", "10.0.0.9", 22, "root", AuthKind::Password, None).with_totp(
            Some(TotpSettings {
                prompt: Some("OTP verification code".into()),
            }),
        ),
    );
    let secret = store.host(id).unwrap().totp_secret();
    secrets.set(&secret, "JBSWY3DPEHPK3PXP").unwrap();
    let (handle, workspace) = open_workspace_with_store(cx, store.with_secrets(secrets.clone()));

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(EditHost(id)), cx);
    })
    .unwrap();
    // The saved secret is read on a background thread, then fills the field.
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-totp").checked(), Some(true));
        assert_eq!(
            window.find("host-totp-prompt").value(),
            Some("OTP verification code")
        );
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-totp", cx));
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find("host-totp-secret").is_none());
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert_eq!(store.host(id).unwrap().totp, None);
    });
    assert!(secrets.get(&secret).unwrap().is_none());
}

/// 「高级设置」 holds what the protocol has: one-time codes and login
/// commands for SSH, login rules for Telnet, and what Backspace sends for
/// every host.
#[gpui_kit::test]
async fn advanced_settings_are_the_protocol_s(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_store(cx, HostStore::empty());
    for (protocol, codes, rules) in [
        (1usize, false, true),
        (2usize, false, false),
        (0usize, true, false),
    ] {
        in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
        in_frame(cx, handle, |window, cx| {
            window.within("host-protocol").click(protocol, cx)
        });
        in_frame(cx, handle, |window, cx| {
            scroll_dialog_down(window, "host-notes", cx)
        });
        in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
        in_frame(cx, handle, |window, cx| {
            scroll_dialog_down(window, "host-notes", cx)
        });
        in_frame(cx, handle, |window, _| {
            assert!(window.try_find("host-advanced").is_some(), "{protocol}");
            // DEL and UTF-8 to begin with, side by side.
            assert_eq!(
                window.find("host-backspace").value(),
                Some("DEL（默认）"),
                "{protocol}"
            );
            assert_eq!(
                window.find("host-charset").value(),
                Some("UTF-8（默认）"),
                "{protocol}"
            );
            let (backspace, charset) = (
                window.find("host-backspace").bounds(),
                window.find("host-charset").bounds(),
            );
            assert_eq!(backspace.origin.y, charset.origin.y, "{protocol}");
            assert!(backspace.origin.x < charset.origin.x, "{protocol}");
            assert_eq!(window.try_find("host-totp").is_some(), codes, "{protocol}");
            assert_eq!(
                window.try_find("host-login-commands").is_some(),
                codes,
                "{protocol}"
            );
            assert_eq!(
                window.try_find("host-login-rule-add").is_some(),
                rules,
                "{protocol}"
            );
            assert_eq!(
                window.try_find("host-x11-forwarding").is_some(),
                codes,
                "{protocol}"
            );
        });
        in_frame(cx, handle, |window, cx| window.press("escape", cx));
        wait_for_dialog_to_close(cx, handle).await;
    }
}

/// Issue #188 and #102: a Telnet switch's `enable`, its password kept in
/// the keychain only, and Backspace as Ctrl+H.
#[gpui_kit::test]
async fn a_telnet_host_s_login_rules_wait_send_and_keep_a_password_in_the_keychain(
    cx: &mut TestAppContext,
) {
    let secrets = Arc::new(InMemorySecretStore::default());
    let (handle, workspace) =
        open_workspace_with_store(cx, HostStore::empty().with_secrets(secrets.clone()));
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        window.within("host-protocol").click(1usize, cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.click("host-address", cx);
        window.input("10.0.0.5", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find("host-login-rules-empty").label(),
            Some("还没有命令")
        );
        window.click("host-login-rule-add", cx);
    });
    in_frame(cx, handle, |window, cx| {
        window.click("host-login-rule-add", cx)
    });
    // Typed in the wrong order, then the second moved up.
    in_frame(cx, handle, |window, cx| {
        window.click(("host-login-rule-expect", 0_u64), cx);
        window.input("Password:", cx);
        window.click(("host-login-rule-hidden", 0_u64), cx);
        window.click(("host-login-rule-expect", 1_u64), cx);
        window.input("Switch>", cx);
        window.click(("host-login-rule-send", 1_u64), cx);
        window.input("enable", cx);
        window.click(("host-login-rule-up", 1_u64), cx);
    });
    in_frame(cx, handle, |window, cx| {
        window.within("host-backspace").click("input", cx)
    });
    for key in ["down", "enter"] {
        in_frame(cx, handle, |window, cx| window.press(key, cx));
    }
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-backspace").value(), Some("Ctrl+H"));
        window.click("commit", cx);
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find("form-error").label(),
            Some("第 2 条命令勾选了「密码」，填写要发送的密码")
        );
        window.click(("host-login-rule-send", 0_u64), cx);
        window.input("en4ble", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let host = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].clone());
    let rules: Vec<_> = host
        .login_rules
        .iter()
        .map(|rule| (rule.expect.to_string(), rule.send.to_string(), rule.hidden))
        .collect();
    assert_eq!(
        rules,
        [
            ("Switch>".to_string(), "enable".to_string(), false),
            ("Password:".to_string(), String::new(), true),
        ]
    );
    assert_eq!(host.backspace, Backspace::ControlH);
    // Only in the keychain.
    let secret = host.login_rule_secret(&host.login_rules[1].id);
    assert_eq!(
        secrets.get(&secret).unwrap().as_deref().map(String::as_str),
        Some("en4ble")
    );
    assert!(!format!("{host:?}").contains("en4ble"));

    // It opens unfolded with the rules; an edit keeps the password, and
    // deleting its rule takes it from the keychain.
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", host.id.0), cx);
        window.dispatch_action(Box::new(EditHost(host.id)), cx)
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find(("host-login-rule-hidden", 1_u64)).checked(),
            Some(true)
        );
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    assert!(secrets.get(&secret).unwrap().is_some());
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", host.id.0), cx);
        window.dispatch_action(Box::new(EditHost(host.id)), cx)
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-backspace").value(), Some("Ctrl+H"));
        window.click(("host-login-rule-remove", 1_u64), cx);
        window.within("host-backspace").click("input", cx);
    });
    for key in ["up", "enter"] {
        in_frame(cx, handle, |window, cx| window.press(key, cx));
    }
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    wait_for_dialog_to_close(cx, handle).await;
    let host = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].clone());
    assert_eq!(host.login_rules.len(), 1);
    assert_eq!(host.backspace, Backspace::Delete);
    cx.run_until_parked();
    assert!(secrets.get(&secret).unwrap().is_none());
}

/// 编码格式 (issue #117): chosen under 高级设置, kept with the host, and
/// shown again, unfolded, when it is edited.
#[gpui_kit::test]
async fn a_host_s_charset_is_chosen_under_advanced_and_kept(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        window.click("host-address", cx);
        window.input("10.0.0.5", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.within("host-charset").click("input", cx)
    });
    for key in ["down", "enter"] {
        in_frame(cx, handle, |window, cx| window.press(key, cx));
    }
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-charset").value(), Some("GBK（简体中文）"));
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let host = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].clone());
    assert_eq!(host.charset, shellrs::host::Charset::Gbk);

    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", host.id.0), cx);
        window.dispatch_action(Box::new(EditHost(host.id)), cx)
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-charset").value(), Some("GBK（简体中文）"));
        window.within("host-charset").click("input", cx);
    });
    for key in ["up", "enter"] {
        in_frame(cx, handle, |window, cx| window.press(key, cx));
    }
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    wait_for_dialog_to_close(cx, handle).await;
    let host = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].clone());
    assert_eq!(host.charset, shellrs::host::Charset::Utf8);
}

#[gpui_kit::test]
async fn old_algorithms_are_allowed_under_advanced_tested_and_kept(cx: &mut TestAppContext) {
    let tester = Arc::new(FakeConnectionTester::default());
    let (handle, workspace) = open_workspace_with_tester(cx, HostStore::empty(), tester.clone());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find("host-legacy-algorithms").is_none());
        window.click("host-address", cx);
        window.input("10.0.0.9", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-legacy-algorithms").checked(), Some(false));
        window.click("host-legacy-algorithms", cx);
    });
    // 测试连接 offers them as saving would.
    in_frame(cx, handle, |window, cx| window.click("test-connection", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        !tester.legacy_algorithms().is_empty()
    })
    .await;
    assert_eq!(tester.legacy_algorithms(), [true]);
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    wait_for_dialog_to_close(cx, handle).await;
    let allowed = |cx: &mut TestAppContext| {
        cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].legacy_algorithms)
    };
    assert!(allowed(cx));

    // A host that allows them opens with 「高级设置」 unfolded, ticked.
    let id = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].id);
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", id.0), cx);
        window.dispatch_action(Box::new(EditHost(id)), cx)
    });
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-legacy-algorithms").checked(), Some(true));
        window.click("host-legacy-algorithms", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    assert!(!allowed(cx));
}

/// 网络设备 / 受限 Shell under 「高级设置」, kept, and its host's
/// connections told (issue #102).
#[gpui_kit::test]
async fn a_network_device_opens_its_shell_alone(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find("host-shell-only").is_none());
        window.click("host-address", cx);
        window.input("10.0.0.5", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-shell-only").checked(), Some(false));
        window.click("host-shell-only", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let host = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].clone());
    assert!(host.shell_only);
    let login = cx.update(|cx| workspace.read(cx).store().read(cx).login(host.id).unwrap());
    assert!(login.shell_only);

    // It opens unfolded, ticked.
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", host.id.0), cx);
        window.dispatch_action(Box::new(EditHost(host.id)), cx)
    });
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("host-shell-only").checked(), Some(true));
    });
}

/// 启用 X11 转发 under 「高级设置」, below 网络设备 / 受限 Shell: kept and
/// told to the host's connections.
#[gpui_kit::test]
async fn x11_forwarding_is_kept_and_told_to_the_connections(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find("host-x11-forwarding").is_none());
        window.click("host-address", cx);
        window.input("10.0.0.7", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        let shell_only = window.find("host-shell-only").bounds();
        let x11 = window.find("host-x11-forwarding");
        assert!(x11.bounds().origin.y > shell_only.origin.y);
        assert_eq!(x11.checked(), Some(false));
        window.click("host-x11-forwarding", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let host = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].clone());
    assert!(host.x11_forwarding);
    assert!(!host.shell_only);
    let login = cx.update(|cx| workspace.read(cx).store().read(cx).login(host.id).unwrap());
    assert!(login.x11_forwarding);

    // It opens unfolded, ticked.
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", host.id.0), cx);
        window.dispatch_action(Box::new(EditHost(host.id)), cx)
    });
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-x11-forwarding").checked(), Some(true));
        window.click("host-x11-forwarding", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let host = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].clone());
    assert!(!host.x11_forwarding);
}

#[gpui_kit::test]
async fn login_commands_are_folded_under_advanced_and_come_back_when_edited(
    cx: &mut TestAppContext,
) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find("host-login-commands").is_none());
        window.click("host-address", cx);
        window.input("10.0.0.9", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    in_frame(cx, handle, |window, cx| {
        scroll_dialog_down(window, "host-notes", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert!(window.find("host-login-commands").visible());
        window.click("host-login-commands", cx);
        // Enter starts a new line; it does not submit the dialog.
        window.press("enter", cx);
        window.input("sudo -i", cx);
        window.press("enter", cx);
        window.input("cd /srv/app", cx);
        window.press("enter", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let typed = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let store = workspace.read(cx).store().read(cx);
            store.hosts()[0].login_commands.to_string()
        })
    };
    // Without the blank lines around them.
    assert_eq!(typed(cx), "sudo -i\ncd /srv/app");
    let id = cx.update(|cx| workspace.read(cx).store().read(cx).hosts()[0].id);
    let edit = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, cx| {
            window.click(("host-row", id.0), cx);
            window.dispatch_action(Box::new(EditHost(id)), cx)
        });
        in_frame(cx, handle, |window, cx| {
            scroll_dialog_down(window, "host-notes", cx)
        });
    };

    // A host that types something opens with 「高级设置」 unfolded, and
    // what it types in the field: saved untouched, it stays.
    edit(cx);
    in_frame(cx, handle, |window, cx| {
        assert!(window.find("host-login-commands").visible());
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    assert_eq!(typed(cx), "sudo -i\ncd /srv/app");

    edit(cx);
    in_frame(cx, handle, |window, cx| {
        window.click("host-login-commands", cx);
        window.press("secondary-a", cx);
        window.press("backspace", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    assert_eq!(typed(cx), "");
}

/// 行延迟 and 字符延迟 under 「高级设置」: refused out of range, the
/// section unfolded to put them right; kept; and a host that waits opens
/// with them shown.
#[gpui_kit::test]
async fn send_delays_are_set_under_advanced_and_kept(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    let saved = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .store()
                .read(cx)
                .hosts()
                .first()
                .map(|host| (host.id, host.send_delay))
        })
    };
    let to_the_end = |cx: &mut TestAppContext| {
        for _ in 0..2 {
            in_frame(cx, handle, |window, cx| {
                scroll_dialog_down(window, "host-notes", cx)
            });
        }
    };
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find("host-line-delay").is_none());
        window.click("host-address", cx);
        window.input("10.0.0.5", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    to_the_end(cx);
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-line-delay").value(), Some(""));
        window.click("host-line-delay", cx);
        window.input("20000", cx);
        window.click("host-character-delay", cx);
        window.input("10", cx);
        window.click("commit", cx);
    });
    cx.run_until_parked();
    // Over the limit: nothing saved, the field still there.
    assert_eq!(saved(cx), None);
    in_frame(cx, handle, |window, cx| {
        assert!(window.find("host-line-delay").visible());
        window.click("host-line-delay", cx);
        window.press("secondary-a", cx);
        window.input("200", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let (id, delay) = saved(cx).unwrap();
    assert_eq!(delay, SendDelay::new(200, 10));

    // A host that waits opens with 「高级设置」 unfolded; emptied, it waits no
    // more.
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", id.0), cx);
        window.dispatch_action(Box::new(EditHost(id)), cx)
    });
    cx.run_until_parked();
    to_the_end(cx);
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-line-delay").value(), Some("200"));
        assert_eq!(window.find("host-character-delay").value(), Some("10"));
        for field in ["host-line-delay", "host-character-delay"] {
            window.click(field, cx);
            window.press("secondary-a", cx);
            window.press("backspace", cx);
        }
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    assert_eq!(saved(cx).unwrap().1, SendDelay::default());
}

/// 空闲保活 (issue #128) under 「高级设置」: off, it shows only its
/// interval; a command is asked for before it is saved; and a host that has
/// it opens with it shown.
#[gpui_kit::test]
async fn what_an_idle_terminal_sends_is_chosen_under_advanced_and_kept(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_store(cx, HostStore::empty());
    let saved = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let store = workspace.read(cx).store().read(cx);
            store
                .hosts()
                .first()
                .map(|host| (host.id, host.idle_keepalive.clone()))
        })
    };
    let to_the_end = |cx: &mut TestAppContext| {
        for _ in 0..2 {
            in_frame(cx, handle, |window, cx| {
                scroll_dialog_down(window, "host-notes", cx)
            });
        }
    };
    let choose = |cx: &mut TestAppContext, select: &'static str, keys: &[&str]| {
        in_frame(cx, handle, |window, cx| {
            window.within(select).click("input", cx)
        });
        for key in keys {
            in_frame(cx, handle, |window, cx| window.press(key, cx));
        }
        to_the_end(cx);
    };
    in_frame(cx, handle, |window, cx| window.click("new-host-panel", cx));
    in_frame(cx, handle, |window, cx| {
        window.click("host-address", cx);
        window.input("10.0.0.5", cx);
        scroll_dialog_down(window, "host-notes", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("host-advanced", cx));
    to_the_end(cx);
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("host-idle-minutes").value(), Some("关闭"));
        assert!(window.try_find("host-idle-send").is_none());
        assert!(window.try_find("host-idle-command").is_none());
    });

    // 10 minutes, after 1 and 5; Enter until something else is chosen.
    choose(cx, "host-idle-minutes", &["down", "down", "down", "enter"]);
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("host-idle-minutes").value(), Some("10 分钟"));
        assert_eq!(window.find("host-idle-send").value(), Some("回车（CR）"));
        // Side by side.
        let (minutes, send) = (
            window.find("host-idle-minutes").bounds(),
            window.find("host-idle-send").bounds(),
        );
        assert_eq!(minutes.top(), send.top());
        assert!(minutes.right() < send.left());
        assert!(window.try_find("host-idle-command").is_none());
    });
    // `uptime` is there to choose, nothing to type.
    choose(cx, "host-idle-send", &["down", "down", "enter"]);
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("host-idle-send").value(), Some("uptime"));
        assert!(window.try_find("host-idle-command").is_none());
    });
    choose(cx, "host-idle-send", &["down", "enter"]);
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-idle-send").value(), Some("自定义命令"));
        assert_eq!(window.find("host-idle-command").value(), Some(""));
        window.click("commit", cx);
    });
    cx.run_until_parked();
    // Nothing to send: nothing saved, the field still there.
    assert_eq!(saved(cx), None);
    in_frame(cx, handle, |window, cx| {
        window.click("host-idle-command", cx);
        window.input(" date ", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    let (id, keepalive) = saved(cx).unwrap();
    // The space in front stays.
    assert_eq!(
        keepalive,
        Some(IdleKeepalive::new(10, IdleSend::Command(" date".into())))
    );

    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", id.0), cx);
        window.dispatch_action(Box::new(EditHost(id)), cx)
    });
    cx.run_until_parked();
    to_the_end(cx);
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("host-idle-minutes").value(), Some("10 分钟"));
        assert_eq!(window.find("host-idle-send").value(), Some("自定义命令"));
        assert_eq!(window.find("host-idle-command").value(), Some(" date"));
    });
    // `uptime` instead, which opens again as the choice it is.
    choose(cx, "host-idle-send", &["up", "enter"]);
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find("host-idle-command").is_none());
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    assert_eq!(
        saved(cx).unwrap().1,
        Some(IdleKeepalive::new(10, IdleSend::Command(" uptime".into())))
    );

    // Off again.
    in_frame(cx, handle, |window, cx| {
        window.click(("host-row", id.0), cx);
        window.dispatch_action(Box::new(EditHost(id)), cx)
    });
    cx.run_until_parked();
    to_the_end(cx);
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("host-idle-send").value(), Some("uptime"));
        assert!(window.try_find("host-idle-command").is_none());
    });
    choose(cx, "host-idle-minutes", &["up", "up", "up", "enter"]);
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("host-idle-minutes").value(), Some("关闭"));
        assert!(window.try_find("host-idle-send").is_none());
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    assert_eq!(saved(cx).unwrap().1, None);
}
