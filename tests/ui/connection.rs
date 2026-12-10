//! Connecting a host: login questions, its connection state, the tabs it
//! opens, and the system and latency found on the way.

use crate::support::*;

#[derive(Clone, Copy)]
enum PromptBehavior {
    Authentication,
    UnknownHost,
    HostKeyChanged,
}

struct PromptTerminalFactory {
    behavior: PromptBehavior,
    accepted: Arc<AtomicUsize>,
    canceled: Arc<AtomicUsize>,
}

impl PromptTerminalFactory {
    fn new(behavior: PromptBehavior) -> Self {
        Self {
            behavior,
            accepted: Arc::new(AtomicUsize::new(0)),
            canceled: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl TerminalTransportFactory for PromptTerminalFactory {
    fn create(&self) -> Box<dyn TerminalTransport> {
        Box::new(PromptTerminalTransport {
            behavior: self.behavior,
            accepted: self.accepted.clone(),
            canceled: self.canceled.clone(),
        })
    }
}

struct PromptTerminalTransport {
    behavior: PromptBehavior,
    accepted: Arc<AtomicUsize>,
    canceled: Arc<AtomicUsize>,
}

impl TerminalTransport for PromptTerminalTransport {
    fn run(
        self: Box<Self>,
        _: TerminalSize,
        commands: mpsc::Receiver<TerminalTransportCommand>,
        events: async_channel::Sender<TerminalTransportEvent>,
    ) -> anyhow::Result<()> {
        let request_id = 9001;
        let kind = match self.behavior {
            PromptBehavior::Authentication => {
                ConnectionPromptKind::authentication(AuthenticationRequest::Password {
                    saved_rejected: false,
                })
            }
            PromptBehavior::UnknownHost => ConnectionPromptKind::unknown_host(
                "example.test",
                22,
                "ssh-ed25519",
                "SHA256:test-fingerprint",
            ),
            PromptBehavior::HostKeyChanged => ConnectionPromptKind::host_key_changed(
                "example.test",
                22,
                "ssh-ed25519",
                vec!["SHA256:old-fingerprint".into()],
                "SHA256:new-fingerprint",
            ),
        };
        events.send_blocking(TerminalTransportEvent::Prompt(ConnectionPrompt::new(
            request_id, kind,
        )))?;
        loop {
            match commands.recv()? {
                TerminalTransportCommand::PromptReply {
                    request_id: reply_id,
                    reply,
                } if reply_id == request_id => match reply {
                    ConnectionPromptReply::TrustAndSave
                        if matches!(
                            self.behavior,
                            PromptBehavior::UnknownHost | PromptBehavior::HostKeyChanged
                        ) =>
                    {
                        self.accepted.fetch_add(1, Ordering::SeqCst);
                        break;
                    }
                    ConnectionPromptReply::Answers(answers)
                        if matches!(self.behavior, PromptBehavior::Authentication)
                            && answers.len() == 1 =>
                    {
                        self.accepted.fetch_add(1, Ordering::SeqCst);
                        break;
                    }
                    ConnectionPromptReply::Cancel => {
                        self.canceled.fetch_add(1, Ordering::SeqCst);
                        events
                            .send_blocking(TerminalTransportEvent::Failed("认证已取消".into()))?;
                        return Ok(());
                    }
                    _ => {}
                },
                TerminalTransportCommand::Shutdown => return Ok(()),
                _ => {}
            }
        }
        events.send_blocking(TerminalTransportEvent::Started)?;
        while let Ok(command) = commands.recv() {
            if matches!(command, TerminalTransportCommand::Shutdown) {
                break;
            }
        }
        Ok(())
    }
}

#[gpui_kit::test]
async fn authentication_prompt_is_masked_and_drives_connected_state(cx: &mut TestAppContext) {
    let (store, id) = one_host_store(AuthKind::Password);
    let factory = Arc::new(PromptTerminalFactory::new(PromptBehavior::Authentication));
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
        window.try_find("ssh-auth-submit").is_some()
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("status-connection", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("ssh-auth-submit").is_some(),
            "点击对话框外部不应取消认证"
        );
    })
    .unwrap();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            mark_state(window, ("terminal-tab-os", 1u64)).as_deref(),
            Some("连接中")
        );
        let password = window.find(("ssh-auth-answer", 0usize));
        assert_eq!(
            password.value(),
            None,
            "masked input must not expose its value"
        );
        window.click(("ssh-auth-answer", 0usize), cx);
        window.input("test-password", cx);
        window.click("ssh-auth-submit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 prompt-host")
            && mark_state(window, ("terminal-tab-os", 1u64)).is_none()
    })
    .await;

    assert_eq!(factory.accepted.load(Ordering::SeqCst), 1);
    assert!(workspace.read_with(cx, |workspace, cx| { workspace.has_connection(id, cx) }));
}

#[gpui_kit::test]
async fn a_changed_host_key_is_updated_from_its_question(cx: &mut TestAppContext) {
    let (store, id) = one_host_store(AuthKind::Password);
    let factory = Arc::new(PromptTerminalFactory::new(PromptBehavior::HostKeyChanged));
    let (handle, _) = open_workspace_with_remote_factory(cx, store, factory.clone());

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", id.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("ok").is_some()
    })
    .await;
    // Two ways out: keep the saved key, or update it and go on.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("ok").label(), Some("更新并连接"));
        assert!(window.try_find("cancel").is_some());
        window.click("ok", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 prompt-host")
    })
    .await;
    assert_eq!(factory.accepted.load(Ordering::SeqCst), 1);
    assert_eq!(factory.canceled.load(Ordering::SeqCst), 0);
}

#[gpui_kit::test]
async fn canceling_unknown_host_prompt_keeps_host_disconnected(cx: &mut TestAppContext) {
    let (store, id) = one_host_store(AuthKind::Password);
    let factory = Arc::new(PromptTerminalFactory::new(PromptBehavior::UnknownHost));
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
        window.try_find("cancel").is_some()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("status-connection", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("cancel").is_some(),
            "点击对话框外部不应取消主机指纹确认"
        );
    })
    .unwrap();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("cancel", cx);
    })
    .unwrap();
    // The window says so at once; the transport hears of the cancel on its
    // own thread, a moment later.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("未连接 prompt-host")
            && mark_state(window, ("terminal-tab-os", 1u64)).as_deref() == Some("未连接")
            && factory.canceled.load(Ordering::SeqCst) == 1
    })
    .await;

    assert_eq!(factory.accepted.load(Ordering::SeqCst), 0);
    assert_eq!(factory.canceled.load(Ordering::SeqCst), 1);
    assert!(!workspace.read_with(cx, |workspace, cx| { workspace.has_connection(id, cx) }));

    // The failed terminal tab remains visible, but connecting the host
    // again must start a fresh transport instead of only activating that tab.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", id.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("cancel").is_some()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("cancel", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        factory.canceled.load(Ordering::SeqCst) == 2
    })
    .await;

    // The context-menu item dispatches this same command, so it must also
    // restart the exited transport instead of merely activating the tab.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(ConnectHost(id)), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("cancel").is_some()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("cancel", cx);
    })
    .unwrap();
}

#[gpui_kit::test]
async fn opening_sftp_updates_connection_state_without_terminal(cx: &mut TestAppContext) {
    let (store, id) = one_host_store(AuthKind::Password);
    let (handle, workspace) = open_workspace_with_store(cx, store);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(OpenExplorer(id)), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        workspace.read(cx).has_connection(id, cx)
    })
    .await;

    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert_eq!(workspace.explorers_of(id, cx).len(), 1);
        assert!(workspace.has_connection(id, cx));
    });
}

#[gpui_kit::test]
async fn double_click_on_host_opens_terminal_and_updates_status(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // Hosts seeded as connected already have terminal tabs.
        assert!(window.find(("terminal", INITIAL_WEB_TERMINAL)).visible());
        assert!(window.try_find(("terminal", FIRST_NEW_TERMINAL)).is_none());

        window
            .within("host-tree")
            .double_click(("host-row", DB_01), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 db-01")
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("terminal", FIRST_NEW_TERMINAL)).visible());
        assert_eq!(
            window.find("status-connection").label(),
            Some("已连接 db-01")
        );
    })
    .unwrap();

    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.terminal(HostId(DB_01), cx).is_some());
        assert!(workspace.has_connection(HostId(DB_01), cx));
    });
}

#[gpui_kit::test]
async fn connected_host_opens_an_independent_terminal_each_time(cx: &mut TestAppContext) {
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
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", id.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        factory.starts() == 2
    })
    .await;

    // The right-click menu's “连接” item dispatches this same action.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(ConnectHost(id)), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        factory.starts() == 3 && workspace.read(cx).has_connection(id, cx)
    })
    .await;

    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert_eq!(workspace.terminal_count(id, cx), 3);
        assert!(workspace.remote_terminal(RemoteTerminalId(1)).is_some());
        assert!(workspace.remote_terminal(RemoteTerminalId(2)).is_some());
        assert!(workspace.remote_terminal(RemoteTerminalId(3)).is_some());
    });

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("close-terminal", 3_u64), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        let workspace = workspace.read(cx);
        workspace.terminal_count(id, cx) == 2 && workspace.has_connection(id, cx)
    })
    .await;
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert_eq!(workspace.terminal_count(id, cx), 2);
        assert!(workspace.has_connection(id, cx));
    });
}

#[gpui_kit::test]
async fn disconnecting_one_tab_leaves_the_other_tabs_of_its_host(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    let second = RemoteTerminalId(FIRST_NEW_TERMINAL);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(ConnectHost(HostId(WEB_01))), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(&workspace, second, cx) == TerminalLifecycle::Running
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // Connected tabs show their mark in colour.
        for id in [INITIAL_WEB_TERMINAL, second.0] {
            assert_eq!(mark_state(window, ("terminal-tab-os", id)), None);
        }
        window.dispatch_action(Box::new(DisconnectTerminal(second)), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update(|cx| {
        assert!(!remote_lifecycle(&workspace, second, cx).accepts_input());
        assert_eq!(
            remote_lifecycle(&workspace, RemoteTerminalId(INITIAL_WEB_TERMINAL), cx),
            TerminalLifecycle::Running
        );
        let workspace = workspace.read(cx);
        assert!(workspace.has_connection(HostId(WEB_01), cx));
        let screen = workspace
            .remote_terminal(second)
            .unwrap()
            .read(cx)
            .terminal()
            .read(cx)
            .screen_text(cx);
        assert!(screen.contains("已断开连接"));
    });

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(mark_state(window, ("terminal-tab-os", INITIAL_WEB_TERMINAL)).is_none());
        // The disconnected tab's mark goes grey and says why, where it was.
        assert_eq!(
            window.find(("terminal-tab-os", second.0)).label(),
            Some("未探测到系统 · 未连接")
        );
        let mark = window.find(("terminal-tab-os", second.0)).bounds();
        let title = window.find(("terminal-tab", second.0)).bounds();
        let close = window.find(("close-terminal", second.0)).bounds();
        assert_eq!(mark.center().y, close.center().y);
        assert_eq!(mark.center().y, title.center().y);
        window.click(("terminal", second.0), cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        remote_lifecycle(&workspace, second, cx) == TerminalLifecycle::Running
            && mark_state(window, ("terminal-tab-os", second.0)).is_none()
    })
    .await;
}

#[gpui_kit::test]
async fn failed_connection_tab_reports_disconnected_then_recovers(cx: &mut TestAppContext) {
    let (store, host_id) = one_host_store(AuthKind::Password);
    let factory = Arc::new(FakeTerminalFactory::fail_first());
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory);
    let terminal_id = RemoteTerminalId(1);
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ConnectHost(host_id)), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        matches!(
            remote_lifecycle(&workspace, terminal_id, cx),
            TerminalLifecycle::Failed(_)
        ) && mark_state(window, ("terminal-tab-os", terminal_id.0)).as_deref() == Some("未连接")
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ReconnectTerminal(terminal_id)), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        remote_lifecycle(&workspace, terminal_id, cx) == TerminalLifecycle::Running
            && mark_state(window, ("terminal-tab-os", terminal_id.0)).is_none()
    })
    .await;
}

#[gpui_kit::test]
async fn connecting_marks_the_host_with_the_host_operating_system(cx: &mut TestAppContext) {
    let (store, id) = one_host_store(AuthKind::Password);
    let factory = Arc::new(FakeTerminalFactory::reports_os(HostOs::Fedora));
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("host-os", id.0)).label(), Some("未探测到系统"));
        window
            .within("host-tree")
            .double_click(("host-row", id.0), cx);
    })
    .unwrap();
    // The engine batches transport events on a 16ms timer, so the mark
    // changes a frame or two after the tab opens.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find(("host-os", id.0)).label() == Some("Fedora")
    })
    .await;

    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert_eq!(store.host(id).unwrap().os, Some(HostOs::Fedora));
    });
}

#[gpui_kit::test]
async fn a_windows_host_updates_the_tree_tab_and_recent_marks(cx: &mut TestAppContext) {
    let (store, id) = one_host_store(AuthKind::Password);
    let factory = Arc::new(FakeTerminalFactory::reports_os(HostOs::Windows));
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory);
    let terminal = 1_u64;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("host-os", id.0)).label(), Some("未探测到系统"));
        window
            .within("host-tree")
            .double_click(("host-row", id.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find(("host-os", id.0)).label() == Some("Windows")
            && window
                .try_find(("terminal-tab-os", terminal))
                .is_some_and(|mark| mark.label() == Some("Windows"))
    })
    .await;
    cx.update(|cx| {
        assert_eq!(
            workspace.read(cx).store().read(cx).host(id).unwrap().os,
            Some(HostOs::Windows)
        );
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(mark_state(window, ("terminal-tab-os", terminal)), None);
        window.click(("close-terminal", terminal), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find(("recent-host-os", id.0))
            .is_some_and(|mark| mark.label() == Some("Windows"))
    })
    .await;
}

#[gpui_kit::test]
async fn the_tab_bar_shows_the_connection_latency_while_it_runs(cx: &mut TestAppContext) {
    let (store, id) = one_host_store(AuthKind::Password);
    let factory = Arc::new(FakeTerminalFactory::reports_latency(Latency::Measured(
        Duration::from_millis(32),
    )));
    let (handle, _) = open_workspace_with_remote_factory(cx, store, factory);
    // The first terminal of a store with nothing connected.
    let terminal = 1_u64;
    let latency = ("terminal-latency", terminal);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", id.0), cx);
    })
    .unwrap();
    // Transport events reach the engine on its 16ms batching timer.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find(latency)
            .is_some_and(|element| element.label() == Some("32 ms"))
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("close-terminal", terminal), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(latency).is_none());
    })
    .unwrap();
}

/// The first terminal and the first host of an empty store, which a link
/// opens.
const LINK_TERMINAL: u64 = 1;
const LINK_HOST: HostId = HostId(1);

fn open_link(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    workspace: &Entity<Workspace>,
    url: &str,
    tab: Option<&str>,
) {
    let link = shellrs::cli::OpenLink {
        url: url.into(),
        tab: tab.map(str::to_string),
        session: None,
    };
    cx.update_window(handle.into(), |_, window, cx| {
        workspace.update(cx, |workspace, cx| workspace.open_link(link, window, cx));
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn a_link_opens_a_terminal_to_a_host_that_goes_with_its_last_tab(cx: &mut TestAppContext) {
    use shellrs::app::{CloseExplorer, CloseTerminal};
    use shellrs::host::BookmarkSide;

    let data = tempfile::tempdir().unwrap();
    let path = data.path().join("shellrs.db");
    let keychain = Arc::new(InMemorySecretStore::default());
    let store = HostStore::load(HostDatabase::open(&path).unwrap())
        .unwrap()
        .with_secrets(keychain.clone());
    let remote = Arc::new(RecordingRemoteProvider::default());
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        store,
        remote.clone(),
        Arc::new(FakeConnectionTester::default()),
    );

    open_link(
        cx,
        handle,
        &workspace,
        "ssh://token:p%40ss@10.0.0.9:2222",
        Some("db-prod"),
    );
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 db-prod")
    })
    .await;

    let login = remote.logins().pop().expect("connected");
    assert_eq!(
        (login.host.as_str(), login.port, login.user.as_str()),
        ("10.0.0.9", 2222, "token")
    );
    assert_eq!(login.method, LoginMethod::Password);
    assert_eq!(login.route, LoginRoute::Direct);
    assert_eq!(login.password, SecretRef::temporary(LINK_HOST.0));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("terminal-tab", LINK_TERMINAL)).label(),
            Some("db-prod")
        );
        // Not saved, and across the window: the hosts made way.
        assert!(window.try_find(("host-row", LINK_HOST.0)).is_none());
        assert_eq!(window.find("show-hosts").checked(), Some(false));
        assert!(window.try_find("host-search").is_none());
        // The bastion host gets the terminal alone: of the tools, only the
        // snippets, which type into it.
        assert!(window.try_find("tool-snippets").is_some());
        for tool in ["tool-history", "tool-files", "tool-docker", "tool-monitor"] {
            assert!(window.try_find(tool).is_none(), "{tool}");
        }
    })
    .unwrap();
    assert!(login.shell_only);
    let store = workspace.read_with(cx, |workspace, _| workspace.store().clone());
    store.read_with(cx, |store, _| {
        assert!(store.is_temporary(LINK_HOST));
        assert!(store.hosts().is_empty());
        assert!(store.recent_hosts().next().is_none());
        // The link's password is in memory, not in the keychain.
        assert_eq!(
            store
                .secrets()
                .get(&SecretRef::temporary(LINK_HOST.0))
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("p@ss")
        );
    });
    assert!(keychain.is_empty());

    // There is nothing to edit.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(EditHost(LINK_HOST)), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("host-name").is_none());
    })
    .unwrap();

    // Its SFTP tab works, bookmarks and all, without writing to disk.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(OpenExplorer(LINK_HOST)), cx);
    })
    .unwrap();
    cx.run_until_parked();
    store.update(cx, |store, cx| {
        assert!(store.add_bookmark(LINK_HOST, BookmarkSide::Remote, "/var/log", cx));
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.notifications(cx).is_empty());
    })
    .unwrap();

    // The host stays while a tab of it does.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(CloseTerminal(RemoteTerminalId(LINK_TERMINAL))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(store.read_with(cx, |store, _| store.host(LINK_HOST).is_some()));
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(CloseExplorer(ExplorerId(SFTP_TAB))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    store.read_with(cx, |store, _| {
        assert!(store.host(LINK_HOST).is_none());
        assert!(
            store
                .secrets()
                .get(&SecretRef::temporary(LINK_HOST.0))
                .unwrap()
                .is_none()
        );
    });

    let saved = HostStore::load(HostDatabase::open(&path).unwrap()).unwrap();
    assert!(saved.hosts().is_empty());
    assert!(saved.recent_hosts().next().is_none());
    assert!(saved.bookmarks(LINK_HOST, BookmarkSide::Remote).is_empty());
}

#[gpui_kit::test]
async fn an_sftp_link_opens_an_sftp_tab_across_the_window(cx: &mut TestAppContext) {
    use shellrs::app::CloseExplorer;

    let remote = Arc::new(RecordingRemoteProvider::default());
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        HostStore::empty(),
        remote.clone(),
        Arc::new(FakeConnectionTester::default()),
    );
    // How JumpServer opens WinSCP: the link alone.
    open_link(
        cx,
        handle,
        &workspace,
        "sftp://token:p%40ss@10.0.0.9:2222",
        None,
    );
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 10.0.0.9")
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("explorer-tab", SFTP_TAB)).label(),
            Some("10.0.0.9 · SFTP")
        );
        // An SFTP tab alone, across the window.
        assert!(window.try_find(("terminal", LINK_TERMINAL)).is_none());
        assert_eq!(window.find("show-hosts").checked(), Some(false));
        assert!(window.try_find(("host-row", LINK_HOST.0)).is_none());
    })
    .unwrap();
    assert!(remote.logins().is_empty());
    let store = workspace.read_with(cx, |workspace, _| workspace.store().clone());
    store.read_with(cx, |store, _| {
        assert!(store.is_external(LINK_HOST));
        let login = store.login(LINK_HOST).unwrap();
        assert_eq!(
            (login.host.as_str(), login.port, login.user.as_str()),
            ("10.0.0.9", 2222, "token")
        );
        assert_eq!(login.password, SecretRef::temporary(LINK_HOST.0));
    });

    // It goes with its tab.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(CloseExplorer(ExplorerId(SFTP_TAB))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    store.read_with(cx, |store, _| assert!(store.host(LINK_HOST).is_none()));
}

/// The title bar's 临时连接: a host's login without its group, route or
/// notes, connected to with every feature and saved nowhere.
#[gpui_kit::test]
async fn a_temporary_connection_has_every_feature_and_saves_nothing(cx: &mut TestAppContext) {
    use shellrs::app::CloseTerminal;

    let data = tempfile::tempdir().unwrap();
    let path = data.path().join("shellrs.db");
    let keychain = Arc::new(InMemorySecretStore::default());
    let store = HostStore::load(HostDatabase::open(&path).unwrap())
        .unwrap()
        .with_secrets(keychain.clone());
    let remote = Arc::new(RecordingRemoteProvider::default());
    let tester = Arc::new(FakeConnectionTester::default());
    let (handle, workspace) =
        open_workspace_with_credentials(cx, store, remote.clone(), tester.clone());

    in_frame(cx, handle, |window, cx| {
        window.click("temporary-connection", cx)
    });
    in_frame(cx, handle, |window, cx| {
        // Only what a login needs.
        assert!(window.try_find("host-route").is_none());
        assert!(window.try_find("host-notes").is_none());
        assert!(window.try_find("host-advanced").is_none());
        assert!(window.try_find("test-connection").is_some());
        assert_eq!(
            window.find("temporary-note").label(),
            Some("仅当前使用的临时会话，不会保存到主机列表。")
        );
        // The name may be left out.
        window.click("host-address", cx);
        window.input("10.0.0.9", cx);
        window.click("host-port", cx);
        window.press("secondary-a", cx);
        window.input("2222", cx);
        window.click("host-user", cx);
        window.press("secondary-a", cx);
        window.input("deploy", cx);
        window.click("host-password", cx);
        window.input("p@ss", cx);
        window.click("test-connection", cx);
    });
    // 测试连接 tries it as it would connect: directly.
    cx.wait_for(handle.into(), Duration::from_secs(3), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    assert_eq!(tester.routes(), [(LoginRoute::Direct, None)]);
    in_frame(cx, handle, |window, cx| window.click("commit", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 10.0.0.9")
    })
    .await;

    let login = remote.logins().pop().expect("connected");
    assert_eq!(
        (login.host.as_str(), login.port, login.user.as_str()),
        ("10.0.0.9", 2222, "deploy")
    );
    assert_eq!(login.method, LoginMethod::Password);
    assert_eq!(login.route, LoginRoute::Direct);
    assert_eq!(login.password, SecretRef::temporary(LINK_HOST.0));
    // Every channel it likes, unlike a bastion host's link.
    assert!(!login.shell_only);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("terminal-tab", LINK_TERMINAL)).label(),
            Some("10.0.0.9")
        );
        assert!(window.try_find(("host-row", LINK_HOST.0)).is_none());
        // The hosts stay where they were.
        assert_eq!(window.find("show-hosts").checked(), Some(true));
        for tool in [
            "tool-snippets",
            "tool-history",
            "tool-files",
            "tool-docker",
            "tool-monitor",
        ] {
            assert!(window.try_find(tool).is_some(), "{tool}");
        }
    })
    .unwrap();
    let store = workspace.read_with(cx, |workspace, _| workspace.store().clone());
    store.read_with(cx, |store, _| {
        assert!(store.is_temporary(LINK_HOST));
        assert!(!store.is_external(LINK_HOST));
        assert!(store.hosts().is_empty());
        assert!(store.recent_hosts().next().is_none());
        assert_eq!(
            store
                .secrets()
                .get(&SecretRef::temporary(LINK_HOST.0))
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("p@ss")
        );
    });
    assert!(keychain.is_empty());

    // It goes with its tab, password and all.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(CloseTerminal(RemoteTerminalId(LINK_TERMINAL))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    store.read_with(cx, |store, _| {
        assert!(store.host(LINK_HOST).is_none());
        assert!(
            store
                .secrets()
                .get(&SecretRef::temporary(LINK_HOST.0))
                .unwrap()
                .is_none()
        );
    });
    let saved = HostStore::load(HostDatabase::open(&path).unwrap()).unwrap();
    assert!(saved.hosts().is_empty());
}

/// A server of old algorithms only (issue #4): a login that does not offer
/// them fails as the SSH transport fails, saying so first; one that does
/// gets the shell.
#[derive(Default)]
struct OldServer {
    logins: Mutex<Vec<shellrs::host::HostLogin>>,
}

impl OldServer {
    /// Whether each connection offered the old algorithms, in order.
    fn offered(&self) -> Vec<bool> {
        self.logins
            .lock()
            .unwrap()
            .iter()
            .map(|login| login.legacy_algorithms)
            .collect()
    }
}

impl RemoteTerminalTransportProvider for OldServer {
    fn factory_for(
        &self,
        login: &shellrs::host::HostLogin,
        _: &RememberedSecrets,
    ) -> SharedTerminalTransportFactory {
        self.logins.lock().unwrap().push(login.clone());
        Arc::new(OldServerLogin(login.legacy_algorithms))
    }
}

struct OldServerLogin(bool);

impl TerminalTransportFactory for OldServerLogin {
    fn create(&self) -> Box<dyn TerminalTransport> {
        Box::new(OldServerLogin(self.0))
    }
}

impl TerminalTransport for OldServerLogin {
    fn run(
        self: Box<Self>,
        _: TerminalSize,
        commands: mpsc::Receiver<TerminalTransportCommand>,
        events: async_channel::Sender<TerminalTransportEvent>,
    ) -> anyhow::Result<()> {
        if !self.0 {
            events.send_blocking(TerminalTransportEvent::NeedsLegacyAlgorithms)?;
            anyhow::bail!("服务器只支持旧的加密算法 aes128-cbc");
        }
        events.send_blocking(TerminalTransportEvent::Started)?;
        while commands.recv().is_ok() {}
        Ok(())
    }
}

/// The notification's button, as a click on it dispatches it.
fn allow_legacy_algorithms(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    terminal: RemoteTerminalId,
) {
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.notifications(cx).len(), 1);
        window.dispatch_action(Box::new(AllowLegacyAlgorithms(terminal)), cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn a_server_of_old_algorithms_is_reached_once_its_host_allows_them(cx: &mut TestAppContext) {
    let server = Arc::new(OldServer::default());
    let (store, host) = one_host_store(AuthKind::Password);
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        store,
        server.clone(),
        Arc::new(FakeConnectionTester::default()),
    );
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    let terminal = RemoteTerminalId(1);
    allow_legacy_algorithms(cx, handle, terminal);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 prompt-host")
    })
    .await;
    // The same tab, the old algorithms offered; and the host keeps them,
    // as its 高级设置 shows.
    assert_eq!(server.offered(), [false, true]);
    let store = workspace.read_with(cx, |workspace, _| workspace.store().clone());
    assert!(store.read_with(cx, |store, _| store.host(host).unwrap().legacy_algorithms));
    // Its notification is gone with it.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).is_empty()
    })
    .await;
}

#[gpui_kit::test]
async fn a_bastion_host_of_old_algorithms_is_allowed_them_once_for_good(cx: &mut TestAppContext) {
    use shellrs::app::CloseTerminal;

    let server = Arc::new(OldServer::default());
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        HostStore::empty(),
        server.clone(),
        Arc::new(FakeConnectionTester::default()),
    );
    // OSMS's bastion host (issue #4), opened as Xshell is.
    open_link(
        cx,
        handle,
        &workspace,
        "ssh://ops@10.0.0.9:50022",
        Some("测试会话"),
    );
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    allow_legacy_algorithms(cx, handle, RemoteTerminalId(LINK_TERMINAL));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 测试会话")
    })
    .await;
    assert_eq!(server.offered(), [false, true]);

    // The tab goes, and its host with it; the bastion host opens ShellRS
    // again, and it connects at once.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(CloseTerminal(RemoteTerminalId(LINK_TERMINAL))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |workspace, cx| {
        workspace.store().read(cx).host(LINK_HOST).is_none()
    }));
    open_link(
        cx,
        handle,
        &workspace,
        "ssh://ops@10.0.0.9:50022",
        Some("测试会话"),
    );
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 测试会话")
    })
    .await;
    assert_eq!(server.offered(), [false, true, true]);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).is_empty()
    })
    .await;
    // Another port of the address is another server.
    open_link(cx, handle, &workspace, "ssh://ops@10.0.0.9:22", None);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    assert_eq!(server.offered(), [false, true, true, false]);
}

#[gpui_kit::test]
async fn an_xshell_session_file_opens_a_terminal_as_a_link_does(cx: &mut TestAppContext) {
    let remote = Arc::new(RecordingRemoteProvider::default());
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        HostStore::empty(),
        remote.clone(),
        Arc::new(FakeConnectionTester::default()),
    );
    // What OSMSApploader writes (issue #3): the password in Base64, and
    // a user name with `#` in it.
    let text = "[CONNECTION]\r\nPort=50022\r\nProtocol=SSH\r\nHost=10.0.0.9\r\n\
        [CONNECTION:AUTHENTICATION]\r\nPassword=dGVzdC1wYXNzd29yZA==\r\nMethod=2\r\n\
        UserName=test-user#test-verification\r\n";
    let link = shellrs::cli::OpenLink {
        url: String::new(),
        tab: Some("测试会话".into()),
        session: Some(shellrs::host::SessionFile::from_read(
            r"C:\Temp\nsfocus\Sessions\test.xsh",
            Ok(text.into()),
        )),
    };
    cx.update_window(handle.into(), |_, window, cx| {
        workspace.update(cx, |workspace, cx| workspace.open_link(link, window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 测试会话")
    })
    .await;

    let login = remote.logins().pop().expect("connected");
    assert_eq!(
        (login.host.as_str(), login.port, login.user.as_str()),
        ("10.0.0.9", 50022, "test-user#test-verification")
    );
    assert_eq!(login.method, LoginMethod::Password);
    assert!(login.shell_only);
    let store = workspace.read_with(cx, |workspace, _| workspace.store().clone());
    store.read_with(cx, |store, _| {
        assert!(store.is_temporary(LINK_HOST));
        assert!(store.hosts().is_empty());
        assert_eq!(
            store
                .secrets()
                .get(&SecretRef::temporary(LINK_HOST.0))
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("test-password")
        );
    });
}

#[gpui_kit::test]
async fn a_session_file_that_cannot_be_read_says_why_and_opens_nothing(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        HostStore::empty(),
        Arc::new(RecordingRemoteProvider::default()),
        Arc::new(FakeConnectionTester::default()),
    );
    let link = shellrs::cli::OpenLink {
        url: String::new(),
        tab: None,
        session: Some(shellrs::host::SessionFile::from_read(
            "gone.xsh",
            Err(std::io::ErrorKind::NotFound.into()),
        )),
    };
    cx.update_window(handle.into(), |_, window, cx| {
        workspace.update(cx, |workspace, cx| workspace.open_link(link, window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.notifications(cx).len(), 1);
        assert!(window.try_find(("terminal", LINK_TERMINAL)).is_none());
        assert_eq!(window.find("show-hosts").checked(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
async fn a_link_that_cannot_be_read_says_why_and_opens_nothing(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        HostStore::empty(),
        Arc::new(RecordingRemoteProvider::default()),
        Arc::new(FakeConnectionTester::default()),
    );
    open_link(cx, handle, &workspace, "ssh://10.0.0.9:2222", None);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.notifications(cx).len(), 1);
        assert!(window.try_find(("terminal", LINK_TERMINAL)).is_none());
        // Nothing opened, so the hosts stay.
        assert_eq!(window.find("show-hosts").checked(), Some(true));
    })
    .unwrap();
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.store().read(cx).host(LINK_HOST).is_none());
    });
}

/// Initial errors and later exits both retain their tab and retry through
/// that tab's regular reconnect action, without leaking Enter to the shell.
async fn enter_reconnects_stopped_remote(
    cx: &mut TestAppContext,
    factory: Arc<FakeTerminalFactory>,
) {
    let (store, host) = one_host_store(AuthKind::Password);
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    let terminal = RemoteTerminalId(1);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(
            remote_lifecycle(&workspace, terminal, cx),
            TerminalLifecycle::Failed(_) | TerminalLifecycle::Exited { .. }
        )
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let screen = workspace
            .read(cx)
            .remote_terminal(terminal)
            .unwrap()
            .read(cx)
            .terminal()
            .read(cx)
            .screen_text(cx);
        assert!(
            screen.contains("[按 Enter 重新连接，按 Space 关闭标签页]"),
            "{screen}"
        );
        window.click(("terminal", terminal.0), cx);
        for key in ["shift-enter", "ctrl-enter", "alt-enter", "shift-space"] {
            window.press(key, cx);
        }
        cx.write_to_clipboard(ClipboardItem::new_string("\n".into()));
        window.dispatch_action(Box::new(shellrs::app::PasteTerminal), cx);
        window.dispatch_action(Box::new(FindInTerminal), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("terminal-find", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        factory.starts(),
        1,
        "modifiers, paste and find must not reconnect"
    );
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal", terminal.0), cx);
        window.press("enter", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(&workspace, terminal, cx) == TerminalLifecycle::Running
    })
    .await;
    assert_eq!(factory.starts(), 2);
    assert_eq!(
        factory.written_text(),
        "",
        "reconnect Enter must not reach the new shell"
    );
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("terminal", terminal.0)).focused(), Some(true));
        window.press("enter", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "\r"
    })
    .await;
    assert_eq!(factory.starts(), 2, "connected Enter is ordinary input");
}

/// A host whose devices take Ctrl+H for Backspace (issue #102) has its
/// terminal send that.
#[gpui_kit::test]
async fn backspace_sends_what_the_host_says(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let mut store = HostStore::empty();
    let host = store.insert_unnotified(
        HostDraft::new("switch", "10.0.0.5", 22, "admin", AuthKind::Password, None)
            .with_backspace(shellrs::host::Backspace::ControlH),
    );
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    let terminal = RemoteTerminalId(1);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(&workspace, terminal, cx) == TerminalLifecycle::Running
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal", terminal.0), cx);
        window.press("backspace", cx);
        window.press("ctrl-backspace", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "\x08\x7f"
    })
    .await;
}

/// A host in GBK (编码格式, issue #117) shows its Chinese as Chinese, and
/// what is pasted goes to it in GBK.
#[gpui_kit::test]
async fn a_terminal_reads_and_types_in_the_host_s_charset(cx: &mut TestAppContext) {
    // 中文 in GBK.
    let factory = Arc::new(FakeTerminalFactory::printing_bytes(b"\xd6\xd0\xce\xc4"));
    let mut store = HostStore::empty();
    let host = store.insert_unnotified(
        HostDraft::new("old", "10.0.0.5", 22, "admin", AuthKind::Password, None)
            .with_charset(shellrs::host::Charset::Gbk),
    );
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    let terminal = RemoteTerminalId(1);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        let screen = workspace
            .read(cx)
            .remote_terminal(terminal)
            .unwrap()
            .read(cx)
            .terminal()
            .read(cx)
            .screen_text(cx);
        remote_lifecycle(&workspace, terminal, cx) == TerminalLifecycle::Running
            && screen.contains("中文")
    })
    .await;
    let keys = shellrs::app::Shortcut::find("terminal-paste")
        .unwrap()
        .default_keys();
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("ls 文件".into())));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal", terminal.0), cx);
        window.press(keys, cx);
    })
    .unwrap();
    // 文件 in GBK.
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_bytes() == b"ls \xce\xc4\xbc\xfe"
    })
    .await;
}

/// A host whose device drops what comes too fast (行延迟) has its terminal
/// send a paste and the compose pane's lines one at a time, each after the
/// wait; a key typed meanwhile stops the rest.
#[gpui_kit::test]
async fn pasting_waits_after_each_line_as_the_host_says(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let mut store = HostStore::empty();
    let host = store.insert_unnotified(
        HostDraft::new("switch", "10.0.0.5", 22, "admin", AuthKind::Password, None)
            .with_send_delay(shellrs::host::SendDelay::new(500, 0)),
    );
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    let terminal = RemoteTerminalId(1);
    in_frame(cx, handle, |window, cx| {
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(&workspace, terminal, cx) == TerminalLifecycle::Running
    })
    .await;
    let written = |text: &'static str| {
        let factory = factory.clone();
        move |_: &mut gpui_kit::Window, _: &mut App| factory.written_text() == text
    };
    let half_a_second = |cx: &mut TestAppContext| {
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    };

    in_frame(cx, handle, |window, cx| {
        window.click(("terminal", terminal.0), cx);
        cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo\n".into()));
        window.dispatch_action(Box::new(shellrs::app::PasteTerminal), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(1), written("one\r"))
        .await;
    half_a_second(cx);
    cx.wait_for(handle.into(), Duration::from_secs(1), written("one\rtwo\r"))
        .await;

    // The compose pane's lines wait the same way.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(shellrs::app::ToggleComposePane), cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.click("compose-pane", cx);
        window.input("three", cx);
        window.press("shift-enter", cx);
        window.input("four", cx);
    });
    in_frame(cx, handle, |window, cx| window.click("compose-send", cx));
    cx.wait_for(
        handle.into(),
        Duration::from_secs(1),
        written("one\rtwo\rthree\r"),
    )
    .await;
    half_a_second(cx);
    cx.wait_for(
        handle.into(),
        Duration::from_secs(1),
        written("one\rtwo\rthree\rfour\r"),
    )
    .await;

    // Ctrl+C in the terminal stops what is left of a paste.
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal", terminal.0), cx);
        cx.write_to_clipboard(ClipboardItem::new_string("five\nsix\n".into()));
        window.dispatch_action(Box::new(shellrs::app::PasteTerminal), cx);
    });
    cx.wait_for(
        handle.into(),
        Duration::from_secs(1),
        written("one\rtwo\rthree\rfour\rfive\r"),
    )
    .await;
    in_frame(cx, handle, |window, cx| window.press("ctrl-c", cx));
    cx.wait_for(
        handle.into(),
        Duration::from_secs(1),
        written("one\rtwo\rthree\rfour\rfive\r\x03"),
    )
    .await;
    half_a_second(cx);
    half_a_second(cx);
    assert_eq!(factory.written_text(), "one\rtwo\rthree\rfour\rfive\r\x03");
}

#[gpui_kit::test]
async fn enter_reconnects_failed_remote(cx: &mut TestAppContext) {
    enter_reconnects_stopped_remote(cx, Arc::new(FakeTerminalFactory::fail_first())).await;
}

#[gpui_kit::test]
async fn enter_reconnects_exited_remote(cx: &mut TestAppContext) {
    enter_reconnects_stopped_remote(cx, Arc::new(FakeTerminalFactory::exit_first())).await;
}

/// Reconnecting in the tab keeps what the terminal showed (issue #162):
/// the old connection's output and how it ended, the new one below.
#[gpui_kit::test]
async fn a_reconnected_terminal_keeps_what_it_showed(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::exit_first());
    let (store, host) = one_host_store(AuthKind::Password);
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    let terminal = RemoteTerminalId(1);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(
            remote_lifecycle(&workspace, terminal, cx),
            TerminalLifecycle::Exited { .. }
        )
    })
    .await;
    let text = |cx: &mut TestAppContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .remote_terminal(terminal)
                .unwrap()
                .read(cx)
                .terminal()
                .read(cx)
                .recent_text(100, cx)
                .text
        })
    };
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal", terminal.0), cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(&workspace, terminal, cx) == TerminalLifecycle::Running
            && workspace
                .read(cx)
                .remote_terminal(terminal)
                .unwrap()
                .read(cx)
                .terminal()
                .read(cx)
                .recent_text(100, cx)
                .text
                .contains("run:2$")
    })
    .await;
    let lines: Vec<String> = text(cx)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    assert_eq!(
        lines,
        [
            "run:1$ alpha.txt 会议纪要.md",
            "[进程已退出，退出码 9]",
            "[按 Enter 重新连接，按 Space 关闭标签页]",
            "run:2$ alpha.txt 会议纪要.md",
        ],
        "{lines:#?}"
    );
}

/// Space closes a remote terminal whose connection ended, as the terminal
/// offers; while connected it is typed into the shell.
#[gpui_kit::test]
async fn space_closes_an_ended_remote_terminal(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::exit_first());
    let (store, host) = one_host_store(AuthKind::Password);
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    let terminal = RemoteTerminalId(1);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(
            remote_lifecycle(&workspace, terminal, cx),
            TerminalLifecycle::Exited { .. }
        )
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal", terminal.0), cx);
        window.press("space", cx);
    })
    .unwrap();
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.remote_terminal(terminal).is_none());
    });
    assert_eq!(factory.starts(), 1, "Space closes, it does not reconnect");
}

#[gpui_kit::test]
async fn enter_retries_canceled_authentication_in_the_same_tab(cx: &mut TestAppContext) {
    let (store, host) = one_host_store(AuthKind::Password);
    let factory = Arc::new(PromptTerminalFactory::new(PromptBehavior::Authentication));
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("ssh-auth-submit").is_some()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        matches!(
            remote_lifecycle(&workspace, RemoteTerminalId(1), cx),
            TerminalLifecycle::Exited { .. }
        ) && window.try_find("ssh-auth-submit").is_none()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal", 1_u64), cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("ssh-auth-submit").is_some()
    })
    .await;
    cx.update(|cx| {
        assert_eq!(
            remote_lifecycle(&workspace, RemoteTerminalId(1), cx),
            TerminalLifecycle::Starting
        );
        assert!(
            workspace
                .read(cx)
                .remote_terminal(RemoteTerminalId(2))
                .is_none()
        );
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Exercise the production title in the same TabBar used by the dock, with
/// and without a connection state. Geometry must be invariant under
/// state/selection.
struct TabStatusLayout {
    state: ConnectionState,
    selected: usize,
    rem: f32,
}

impl gpui_kit::Render for TabStatusLayout {
    fn render(
        &mut self,
        window: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::component::{
            Sizable as _,
            tab::{Tab, TabBar},
        };
        use gpui_kit::{InteractiveElement as _, ParentElement as _};
        use shellrs::shared::{ClosableTabTitle, HostMark};
        window.set_rem_size(px(self.rem));
        let title = |id, state: Option<ConnectionState>| {
            let mark = HostMark::new(
                ("layout-mark", id),
                "host",
                "10.0.0.1",
                Some(HostOs::Ubuntu),
            );
            let mark = match state {
                Some(state) => mark.connection_state(state),
                None => mark,
            };
            let title = ClosableTabTitle::new(("layout-title", id), mark.small(), "host")
                .closable(("layout-close", id), Box::new(shellrs::app::CloseActiveTab));
            match state {
                Some(state) => title.connection_state(state),
                None => title,
            }
        };
        TabBar::new("layout-tabs")
            .selected_index(self.selected)
            .child(
                Tab::new()
                    .debug_selector(|| "plain-tab".into())
                    .child(title(0u64, None)),
            )
            .child(
                Tab::new()
                    .debug_selector(|| "status-tab".into())
                    .child(title(1u64, Some(self.state))),
            )
    }
}

#[gpui_kit::test]
fn a_tabs_connection_state_keeps_its_mark_and_label_in_place(cx: &mut TestAppContext) {
    init_app(cx);
    let (view, cx) = cx.add_window_view(|_, _| TabStatusLayout {
        state: ConnectionState::Connected,
        selected: 0,
        rem: 16.,
    });
    // The headless platform fixes device scaling at 2x; vary rem sizing too.
    for rem in [12., 14., 16., 18.] {
        for selected in [0, 1] {
            for state in [
                ConnectionState::Connected,
                ConnectionState::Connecting,
                ConnectionState::Disconnected,
            ] {
                view.update(cx, |view, cx| {
                    view.rem = rem;
                    view.selected = selected;
                    view.state = state;
                    cx.notify();
                });
                cx.run_until_parked();
                cx.update(|window, cx| window.render_frame(cx));
                let clipped_tab = cx.debug_bounds("status-tab").unwrap();
                cx.update(|window, _| {
                    let plain = window.find(("layout-title", 0u64)).bounds();
                    let title = window.find(("layout-title", 1u64)).bounds();
                    let plain_mark = window.find(("layout-mark", 0u64)).bounds();
                    let mark = window.find(("layout-mark", 1u64)).bounds();
                    let close = window.find(("layout-close", 1u64)).bounds();
                    assert_eq!(title.size, plain.size, "state must not affect title layout");
                    assert_eq!(mark.size, plain_mark.size, "state must not shrink the icon");
                    assert_eq!(
                        mark.center() - title.origin,
                        plain_mark.center() - plain.origin
                    );
                    assert_eq!(mark.center().y, close.center().y);
                    assert_eq!(mark.center().y, title.center().y);
                    assert!(
                        mark.bottom() <= clipped_tab.bottom(),
                        "mark must fit the tab"
                    );
                    // A connection that is up is the normal state, in colour.
                    let expected = match state {
                        ConnectionState::Connected => None,
                        _ => Some(state.label().to_string()),
                    };
                    assert_eq!(mark_state(window, ("layout-mark", 1u64)), expected);
                });
            }
        }
    }
}

#[gpui_kit::test]
async fn reconnect_toolbar_works_without_window_focus(cx: &mut TestAppContext) {
    let (store, host) = one_host_store(AuthKind::Password);
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    in_frame(cx, handle, |window, cx| {
        window
            .within("host-tree")
            .double_click(("host-row", host.0), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        workspace
            .read(cx)
            .remote_terminal(RemoteTerminalId(1))
            .unwrap()
            .read(cx)
            .lifecycle(cx)
            == TerminalLifecycle::Running
    })
    .await;
    let starts = factory.starts();
    in_frame(cx, handle, |window, cx| window.blur(cx));
    in_frame(cx, handle, |window, cx| {
        assert!(window.focused(cx).is_none());
        window.click(("reconnect", 1u64), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        factory.starts() > starts
            && workspace
                .read(cx)
                .remote_terminal(RemoteTerminalId(1))
                .unwrap()
                .read(cx)
                .lifecycle(cx)
                == TerminalLifecycle::Running
    })
    .await;
    assert_eq!(factory.starts(), starts + 1);
}

/// A workspace of the seeded hosts whose remote terminals and SFTP tabs
/// record what they were given.
fn open_workspace_recording(
    cx: &mut TestAppContext,
    remote: Arc<RecordingRemoteProvider>,
    sftp: Arc<FakeSftpProvider>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    init_app(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut workspace = None;
    let handle = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
        let store = cx.new(|_| HostStore::seed());
        let view = cx.new(|cx| {
            Workspace::new_with_services(
                store,
                cx.new(|_| settings_store()),
                remote.clone(),
                fake_telnet_terminals(),
                fake_serial_terminals(),
                fake_local_terminals(),
                sftp.clone(),
                Arc::new(FakeLocalDirectory::default()),
                Arc::new(FakeConnectionTester::default()),
                Arc::new(FakeForwardProvider::default()),
                window,
                cx,
            )
        });
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    (handle, workspace.expect("workspace created"))
}

/// Issue #156: a host that saves no password is asked for it when its
/// terminal connects, and not again by what is opened from that tab, as
/// Xshell's sessions and Xftp do not: 打开 SFTP (and another SFTP tab from
/// that one), 复制会话, 重新连接, ⌘⇧S. A new connection from the host list
/// is asked as ever.
#[gpui_kit::test]
async fn what_a_terminal_was_typed_goes_to_the_tabs_opened_from_it(cx: &mut TestAppContext) {
    use shellrs::app::{
        DuplicateTerminal, OpenFrontTerminalSftp, OpenSftpFromExplorer, OpenSftpFromTerminal,
    };
    use shellrs::secrets::KeychainSource;

    let remote = Arc::new(RecordingRemoteProvider::default());
    let sftp = Arc::new(FakeSftpProvider::default());
    let (handle, _) = open_workspace_recording(cx, remote.clone(), sftp.clone());
    let dispatch = |cx: &mut TestAppContext, action: Box<dyn gpui_kit::Action>| {
        in_frame(cx, handle, |window, cx| window.dispatch_action(action, cx));
    };
    // The seeded workspace has web-01's terminal open, and staging's.
    let terminal = RemoteTerminalId(INITIAL_WEB_TERMINAL);
    let login = remote.logins()[0].clone();
    assert_eq!(login.host, "10.0.1.12");
    // What a tab's memory gives a login for the host's password: the
    // keychain has none.
    let over_keychain = |remembered: &RememberedSecrets| {
        remembered.over(KeychainSource::shared(Arc::new(
            InMemorySecretStore::default(),
        )))
    };
    let password = |remembered: &RememberedSecrets| {
        over_keychain(remembered)
            .secret(&login.password)
            .unwrap()
            .map(|password| password.to_string())
    };
    let sftp_logins = || sftp.remembered.lock().unwrap().clone();

    // The terminal's login asked, and the server took what was typed.
    let typed = remote.remembered()[0].clone();
    assert!(typed.is_empty());
    over_keychain(&typed).accepted(&login.password, "typed");

    // 打开 SFTP from the terminal: the tab's login has it.
    dispatch(cx, Box::new(OpenSftpFromTerminal(terminal)));
    assert_eq!(sftp_logins().len(), 1);
    assert_eq!(password(&sftp_logins()[0]).as_deref(), Some("typed"));
    // A copy: what that tab is typed later is its own.
    over_keychain(&sftp_logins()[0]).accepted(&login.password, "changed");
    assert_eq!(password(&typed).as_deref(), Some("typed"));
    // Another SFTP tab opened from that one takes what it has.
    dispatch(cx, Box::new(OpenSftpFromExplorer(ExplorerId(SFTP_TAB))));
    assert_eq!(password(&sftp_logins()[1]).as_deref(), Some("changed"));
    // From the host list, a connection of its own is asked.
    dispatch(cx, Box::new(OpenExplorer(HostId(WEB_01))));
    assert_eq!(password(&sftp_logins()[2]), None);

    // 复制会话 and 重新连接 log in with it too.
    let before = remote.remembered().len();
    dispatch(cx, Box::new(DuplicateTerminal(terminal)));
    dispatch(cx, Box::new(ReconnectTerminal(terminal)));
    let started = remote.remembered()[before..].to_vec();
    assert_eq!(started.len(), 2);
    assert_eq!(password(&started[0]).as_deref(), Some("typed"));
    assert_eq!(password(&started[1]).as_deref(), Some("typed"));
    // ⌘⇧S opens SFTP from the terminal in front: the copy.
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", FIRST_NEW_TERMINAL), cx)
    });
    dispatch(cx, Box::new(OpenFrontTerminalSftp));
    assert_eq!(sftp_logins().len(), 4);
    assert_eq!(password(&sftp_logins()[3]).as_deref(), Some("typed"));
    // And so does the tab's SFTP button.
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", FIRST_NEW_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.click(("sftp", FIRST_NEW_TERMINAL), cx)
    });
    assert_eq!(sftp_logins().len(), 5);
    assert_eq!(password(&sftp_logins()[4]).as_deref(), Some("typed"));

    // Connecting the host anew from the list is asked.
    dispatch(cx, Box::new(ConnectHost(HostId(WEB_01))));
    assert_eq!(password(remote.remembered().last().unwrap()), None);
}
