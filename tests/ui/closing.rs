//! 关闭标签前确认 (issue #205): closing a terminal or an SFTP tab asks
//! first, unless that is turned off. The fixtures of the other modules turn
//! it off, so they close tabs in one step.

use crate::support::*;
use gpui_kit::Focusable as _;
use shellrs::app::{CloseExplorer, CloseLocalTerminal, DeleteSavedTerminal, NewSavedTerminal};

fn set_confirm_close(workspace: &Entity<Workspace>, on: bool, cx: &mut TestAppContext) {
    cx.update(|cx| {
        workspace
            .read(cx)
            .settings()
            .clone()
            .update(cx, |store, cx| {
                store.update(
                    |settings| settings.terminal_interaction.confirm_close = on,
                    cx,
                );
            });
    });
}

/// web-01 and staging-api open, as `HostStore::seed` starts, asking.
fn open_asking(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<Workspace>) {
    let (handle, workspace) = open_workspace(cx);
    set_confirm_close(&workspace, true, cx);
    (handle, workspace)
}

fn dispatch(cx: &mut TestAppContext, handle: WindowHandle<Root>, action: impl gpui_kit::Action) {
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(action), cx)
    });
}

/// Whether 关闭标签前确认 asks now.
fn asks(cx: &mut TestAppContext, handle: WindowHandle<Root>) -> bool {
    in_frame(cx, handle, |window, _| {
        window
            .try_find("ok")
            .is_some_and(|ok| ok.label() == Some("关闭"))
    })
}

/// Answer the question, and wait until it is off the screen.
async fn answer(cx: &mut TestAppContext, handle: WindowHandle<Root>, button: &'static str) {
    in_frame(cx, handle, |window, cx| window.click(button, cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("ok").is_none()
    })
    .await;
    cx.run_until_parked();
}

fn has_remote(workspace: &Entity<Workspace>, id: u64, cx: &mut TestAppContext) -> bool {
    cx.update(|cx| {
        workspace
            .read(cx)
            .remote_terminal(RemoteTerminalId(id))
            .is_some()
    })
}

fn remote_has_focus(
    workspace: &Entity<Workspace>,
    id: u64,
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
) -> bool {
    in_frame(cx, handle, |window, cx| {
        let panel = workspace
            .read(cx)
            .remote_terminal(RemoteTerminalId(id))
            .unwrap()
            .clone();
        panel.read(cx).focus_handle(cx).contains_focused(window, cx)
    })
}

#[gpui_kit::test]
async fn closing_a_terminal_asks_and_focus_stays_with_the_tabs(cx: &mut TestAppContext) {
    let (handle, workspace) = open_asking(cx);
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal", INITIAL_WEB_TERMINAL), cx)
    });
    assert!(remote_has_focus(
        &workspace,
        INITIAL_WEB_TERMINAL,
        cx,
        handle
    ));

    // A stray click on ×: cancelled, the terminal goes on, typing in it too.
    in_frame(cx, handle, |window, cx| {
        window.click(("close-terminal", INITIAL_WEB_TERMINAL), cx)
    });
    assert!(asks(cx, handle));
    assert!(has_remote(&workspace, INITIAL_WEB_TERMINAL, cx));
    answer(cx, handle, "cancel").await;
    assert!(has_remote(&workspace, INITIAL_WEB_TERMINAL, cx));
    assert!(remote_has_focus(
        &workspace,
        INITIAL_WEB_TERMINAL,
        cx,
        handle
    ));

    // Agreed to, it closes, and the tab beside it takes the keyboard.
    in_frame(cx, handle, |window, cx| {
        window.click(("close-terminal", INITIAL_WEB_TERMINAL), cx)
    });
    answer(cx, handle, "ok").await;
    assert!(!has_remote(&workspace, INITIAL_WEB_TERMINAL, cx));
    assert!(remote_has_focus(
        &workspace,
        INITIAL_STAGING_TERMINAL,
        cx,
        handle
    ));

    // So does the last one, and the workspace still hears its commands.
    in_frame(cx, handle, |window, cx| {
        window.click(("close-terminal", INITIAL_STAGING_TERMINAL), cx)
    });
    answer(cx, handle, "ok").await;
    assert!(!has_remote(&workspace, INITIAL_STAGING_TERMINAL, cx));
    dispatch(cx, handle, NewLocalTerminal);
    cx.update(|cx| {
        assert!(
            workspace
                .read(cx)
                .local_terminal(LocalTerminalId(1))
                .is_some()
        )
    });
}

#[gpui_kit::test]
async fn local_terminals_and_sftp_tabs_ask_too_and_other_tabs_do_not(cx: &mut TestAppContext) {
    let (handle, workspace) = open_asking(cx);
    dispatch(cx, handle, NewLocalTerminal);
    dispatch(cx, handle, CloseLocalTerminal(LocalTerminalId(1)));
    assert!(asks(cx, handle));
    answer(cx, handle, "ok").await;

    dispatch(cx, handle, OpenExplorer(HostId(WEB_01)));
    dispatch(cx, handle, CloseExplorer(ExplorerId(SFTP_TAB)));
    assert!(asks(cx, handle));
    answer(cx, handle, "ok").await;
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.local_terminal(LocalTerminalId(1)).is_none());
        assert!(workspace.explorer(ExplorerId(SFTP_TAB)).is_none());
    });

    dispatch(cx, handle, OpenSettings);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("settings").is_some())
    });
    dispatch(cx, handle, shellrs::app::CloseSettings);
    assert!(!asks(cx, handle));
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("settings").is_none())
    });
}

/// 关闭全部 asks once for all of them.
#[gpui_kit::test]
async fn closing_several_tabs_asks_once(cx: &mut TestAppContext) {
    let (handle, workspace) = open_asking(cx);
    dispatch(cx, handle, NewLocalTerminal);
    let close_all = || CloseTabs {
        tab: CenterTab::Terminal(RemoteTerminalId(INITIAL_WEB_TERMINAL)),
        scope: CloseScope::All,
    };
    dispatch(cx, handle, close_all());
    assert!(asks(cx, handle));
    answer(cx, handle, "cancel").await;
    assert!(has_remote(&workspace, INITIAL_WEB_TERMINAL, cx));

    dispatch(cx, handle, close_all());
    answer(cx, handle, "ok").await;
    assert!(!asks(cx, handle), "asked once");
    in_frame(cx, handle, |window, _| {
        assert!(window.find("recent-hosts").visible(), "all closed")
    });
}

/// The terminal offers Space itself, with nothing left to end.
#[gpui_kit::test]
async fn space_closes_an_ended_terminal_without_asking(cx: &mut TestAppContext) {
    let (store, host) = one_host_store(AuthKind::Password);
    let factory = Arc::new(FakeTerminalFactory::exit_first());
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory);
    set_confirm_close(&workspace, true, cx);
    dispatch(cx, handle, ConnectHost(host));
    let terminal = RemoteTerminalId(1);
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(
            remote_lifecycle(&workspace, terminal, cx),
            TerminalLifecycle::Exited { .. }
        )
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal", terminal.0), cx);
        window.press("space", cx);
    });
    assert!(!asks(cx, handle));
    assert!(!has_remote(&workspace, terminal.0, cx));
}

/// Deleting an open terminal of 项目 asks about the deletion alone.
#[gpui_kit::test]
async fn deleting_an_open_saved_terminal_asks_once(cx: &mut TestAppContext) {
    let (handle, workspace) = open_asking(cx);
    dispatch(cx, handle, NewSavedTerminal(None));
    let saved = cx.update(|cx| workspace.read(cx).store().read(cx).saved_terminals()[0].id);
    dispatch(cx, handle, DeleteSavedTerminal(saved));
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("ok").label(), Some("删除"))
    });
    answer(cx, handle, "ok").await;
    assert!(!asks(cx, handle));
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.local_terminal(LocalTerminalId(1)).is_none());
        assert!(workspace.store().read(cx).saved_terminals().is_empty());
    });
}
