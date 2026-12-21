//! The window around the features: tabs and closing them, the start page,
//! the title bar and dialogs in general.

use crate::support::*;
use gpui_kit::component::{
    Placement,
    dock::{DockPlacement, InsertTarget, PanelId},
};
use shellrs::app::{Shortcut, ShowTab};
use shellrs::shared::TabStrip;

#[gpui_kit::test]
fn tab_close_button_closes_the_terminal_and_disconnects(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", DB_01), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("terminal", FIRST_NEW_TERMINAL)).visible());
        window.click(("close-terminal", FIRST_NEW_TERMINAL), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("terminal", FIRST_NEW_TERMINAL)).is_none());
        assert!(
            window
                .try_find(("close-terminal", FIRST_NEW_TERMINAL))
                .is_none()
        );
        // The other seeded tabs are untouched.
        assert!(
            window
                .find(("close-terminal", INITIAL_WEB_TERMINAL))
                .visible()
        );
    })
    .unwrap();

    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.terminal(HostId(DB_01), cx).is_none());
        assert!(!workspace.has_connection(HostId(DB_01), cx));
    });
}

#[gpui_kit::test]
async fn closing_every_tab_shows_the_recent_hosts(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // While tabs are open the start page stays out of the way.
        assert!(window.try_find("recent-hosts").is_none());
        window.click(("close-terminal", INITIAL_WEB_TERMINAL), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(("terminal", INITIAL_WEB_TERMINAL))
                .is_none()
        );
        assert!(window.try_find("recent-hosts").is_none());
        // The last tab closes too (the tab group alone would refuse).
        window.click(("close-terminal", INITIAL_STAGING_TERMINAL), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(("terminal", INITIAL_STAGING_TERMINAL))
                .is_none()
        );
        assert!(window.find("recent-hosts").visible());
        // The page takes the focus the closed tab held.
        assert_eq!(window.find("recent-hosts").focused(), Some(true));
        // Both hosts had been connected, so both are listed.
        assert!(window.find(("recent-host", WEB_01)).visible());
        assert!(window.find(("recent-host", STAGING_API)).visible());
        assert_eq!(window.find("status-connection").label(), Some("未连接"));

        window.click(("recent-host", WEB_01), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("recent-hosts").visible());
        assert!(window.try_find(("terminal", FIRST_NEW_TERMINAL)).is_none());
        window.double_click(("recent-host", WEB_01), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 web-01")
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("terminal", FIRST_NEW_TERMINAL)).visible());
        assert!(window.try_find("recent-hosts").is_none());
        assert_eq!(
            window.find("status-connection").label(),
            Some("已连接 web-01")
        );
    })
    .unwrap();

    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        let recent: Vec<_> = store
            .recent_hosts()
            .map(|host| host.name.to_string())
            .collect();
        // Reconnecting moved web-01 to the front.
        assert_eq!(recent, ["web-01", "staging-api"]);
    });

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("close-terminal", FIRST_NEW_TERMINAL), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("recent-hosts").visible());
        // Reopening the page must not reconnect the old selection on Enter.
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("recent-hosts").visible());
        assert!(
            window
                .try_find(("terminal", FIRST_NEW_TERMINAL + 1))
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
async fn enter_connects_the_selected_recent_host(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("close-terminal", INITIAL_WEB_TERMINAL), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("close-terminal", INITIAL_STAGING_TERMINAL), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("recent-host", STAGING_API), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("recent-hosts").visible());
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 staging-api")
    })
    .await;
}

/// 快速连接 on the start page: search the saved hosts and connect to one
/// with Enter. (Choosing several is switched off for now.)
#[gpui_kit::test]
async fn quick_connect_finds_saved_hosts_and_connects_one(cx: &mut TestAppContext) {
    use shellrs::host::GroupDraft;

    let mut store = HostStore::empty();
    let group = store.insert_group_unnotified(GroupDraft::new("数据库", None));
    let [web, db, cache] = [
        ("web-01", "10.0.0.1", None),
        ("db-01", "10.0.0.2", Some(group)),
        ("cache", "10.0.0.3", None),
    ]
    .map(|(name, address, group)| {
        store.insert_unnotified(HostDraft::new(
            name,
            address,
            22,
            "root",
            AuthKind::Password,
            group,
        ))
    });
    let (handle, _) = open_workspace_with_store(cx, store);
    let row = |id: HostId| ("quick-connect-host", id.0);

    in_frame(cx, handle, |window, cx| {
        // The lists, then a new local terminal beside them on the left
        // (issue #170); on the right the connections, the theme and 设置.
        let controls = [
            "show-hosts",
            "show-forwards",
            "show-credentials",
            "new-local-terminal",
            "title-quick-connect",
            "temporary-connection",
            "theme-toggle",
            "open-settings",
        ]
        .map(|id| window.find(id).bounds());
        for pair in controls.windows(2) {
            assert!(pair[0].right() <= pair[1].left(), "{pair:?}");
            assert_eq!(pair[0].size, pair[1].size);
        }
        // Medium buttons at the chrome's own rem: 32 pixels with 16-pixel
        // icons, on Windows too since PR #182.
        assert_eq!(controls[0].size.height, px(32.));
        // Up in the title bar, the window's commands at its far end.
        let sidebar = window.find("workspace-sidebar").bounds();
        assert!(
            controls
                .iter()
                .all(|button| button.bottom() <= sidebar.top())
        );
        assert!(controls[4].left() > sidebar.right());
        assert_eq!(
            window.find("title-quick-connect").label(),
            Some("快速连接…")
        );
        assert_eq!(
            window.find("temporary-connection").label(),
            Some("临时连接…")
        );
        assert_eq!(window.find("new-local-terminal").label(), Some("本地终端"));
        window.click("title-quick-connect", cx)
    });
    in_frame(cx, handle, |window, cx| {
        // Every saved host, by name while none has been connected to.
        let tops: Vec<f32> = [cache, db, web]
            .map(|id| window.find(row(id)).bounds().origin.y.into())
            .to_vec();
        assert!(tops.is_sorted(), "{tops:?}");
        assert_eq!(
            window.find(row(db)).label(),
            Some("db-01 · 数据库 · root@10.0.0.2:22")
        );
        // The search box has the keys: a group's name finds its hosts.
        window.input("数据", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find(row(web)).is_none()
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find(row(db)).is_some());
        window.press("enter", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find(("terminal-tab", 1u64))
            .is_some_and(|tab| tab.label() == Some("db-01"))
    })
    .await;
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("quick-connect").is_none());
    });
}

/// The start page's row menu is the host tree's menu. Menus are not
/// driven here, so this dispatches what its items dispatch, from the page:
/// the page is drawn deferred over the dock, and its actions must still
/// reach the workspace.
#[gpui_kit::test]
async fn recent_host_menu_commands_work_from_the_start_page(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace(cx);
    for terminal in [INITIAL_WEB_TERMINAL, INITIAL_STAGING_TERMINAL] {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("close-terminal", terminal), cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("recent-hosts").focused(), Some(true));
        window.dispatch_action(Box::new(EditHost(HostId(STAGING_API))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("host-name").value(), Some("staging-api"));
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();

    // A closed dialog leaves nothing focused; clicking the row focuses the
    // page again, as a right click would.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("recent-host", WEB_01), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(DeleteHost(HostId(WEB_01))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("ok", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("recent-host", WEB_01)).is_none());
        assert!(window.find(("recent-host", STAGING_API)).visible());
    })
    .unwrap();
}

/// The default keys, ⌘W or Ctrl+Shift+W, close a tab from inside a terminal
/// too: Ctrl with a letter alone would be the shell's there.
#[gpui_kit::test]
fn close_shortcut_closes_the_displayed_tab_down_to_none(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace(cx);
    let close = Shortcut::find("close-tab")
        .expect("the close-tab shortcut")
        .default_keys();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", DB_01), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // The new tab is displayed, with its input focused.
        assert!(window.find(("terminal", FIRST_NEW_TERMINAL)).visible());
        window.press(close, cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("terminal", FIRST_NEW_TERMINAL)).is_none());
        assert!(window.try_find("recent-hosts").is_none());
        // Keep closing whichever tab the dock displays next.
        window.press(close, cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press(close, cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(("terminal", INITIAL_WEB_TERMINAL))
                .is_none()
        );
        assert!(
            window
                .try_find(("terminal", INITIAL_STAGING_TERMINAL))
                .is_none()
        );
        assert!(window.find("recent-hosts").visible());
        // With nothing open the shortcut does nothing.
        window.press(close, cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("recent-hosts").visible());
    })
    .unwrap();
}

/// A host's terminal and SFTP tabs sit side by side in the center, and
/// only the active one renders. The tab going inactive used to keep the
/// window focus, which took its focus handle out of the dispatch tree and
/// left every 「×」 dead.
#[gpui_kit::test]
fn both_tabs_of_one_host_stay_closable(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", DB_01), cx);
    })
    .unwrap();
    cx.run_until_parked();

    // The terminal tab is active and focused; opening SFTP puts a second tab
    // for the same host beside it and activates that one.
    dispatch_from_workspace(
        cx,
        handle,
        OpenSftpFromTerminal(RemoteTerminalId(FIRST_NEW_TERMINAL)),
    );

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("explorer", SFTP_TAB)).visible());
        window.click(("close-explorer", SFTP_TAB), cx);
    })
    .unwrap();
    cx.run_until_parked();

    // The SFTP tab is gone and the terminal tab, now active again, still closes.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("close-explorer", SFTP_TAB)).is_none());
        assert!(window.find(("terminal", FIRST_NEW_TERMINAL)).visible());
        window.click(("close-terminal", FIRST_NEW_TERMINAL), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find(("close-terminal", FIRST_NEW_TERMINAL))
                .is_none()
        );
    })
    .unwrap();

    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.explorer(ExplorerId(SFTP_TAB)).is_none());
        assert!(workspace.terminal(HostId(DB_01), cx).is_none());
    });
}

/// Double-clicking a tab's title shows or hides the host sidebar; a
/// single click only selects the tab.
#[gpui_kit::test]
async fn double_clicking_a_tab_toggles_the_host_sidebar(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    cx.run_until_parked();
    let sidebar_shown = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window
                .try_find("host-search")
                .is_some_and(|search| search.visible())
        })
        .unwrap()
    };
    assert!(sidebar_shown(cx));
    for shown in [false, true] {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.double_click(("terminal-tab", INITIAL_WEB_TERMINAL), cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(sidebar_shown(cx), shown);
        cx.update(|cx| {
            assert_eq!(
                workspace
                    .read(cx)
                    .settings()
                    .read(cx)
                    .settings()
                    .sidebar_collapsed,
                !shown
            );
        });
    }
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal-tab", INITIAL_STAGING_TERMINAL), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(sidebar_shown(cx));
}

/// Both states survive a fresh settings load and workspace, including the
/// search/list commands that reopen a hidden sidebar. An empty start still
/// has a keyboard dispatch path when the sidebar starts hidden.
#[gpui_kit::test]
fn the_left_sidebar_keeps_its_visibility_after_reopening(cx: &mut TestAppContext) {
    use shellrs::app::ToggleForwardList;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let open = |cx: &mut TestAppContext, hosts| {
        let (mut settings, problem) = SettingsStore::load(path.clone());
        assert!(problem.is_none());
        settings
            .update_unnotified(|settings| settings.language = InterfaceLanguage::SimplifiedChinese);
        open_workspace_with_settings_and_tester(
            cx,
            hosts,
            settings,
            Arc::new(FakeConnectionTester::default()),
        )
    };
    let assert_shown = |cx: &mut TestAppContext, handle, shown: bool| {
        in_frame(cx, handle, |window, _| {
            assert_eq!(
                window
                    .try_find("workspace-sidebar")
                    .is_some_and(|sidebar| sidebar.visible()),
                shown
            );
            // Hidden, the sidebar marks no list.
            let marked = ["show-hosts", "show-forwards", "show-credentials"]
                .iter()
                .any(|id| window.find(*id).checked() == Some(true));
            assert_eq!(marked, shown);
        });
        let (settings, problem) = SettingsStore::load(path.clone());
        assert!(problem.is_none());
        assert_eq!(settings.settings().sidebar_collapsed, !shown);
    };

    let (handle, _) = open(cx, HostStore::empty());
    assert_shown(cx, handle, true);
    in_frame(cx, handle, |window, cx| window.click("show-hosts", cx));
    assert_shown(cx, handle, false);

    let (handle, _) = open(cx, HostStore::empty());
    assert_shown(cx, handle, false);
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("recent-hosts").focused(), Some(true));
        window.dispatch_action(Box::new(ToggleHostPanel), cx);
    });
    assert_shown(cx, handle, true);

    let (handle, _) = open(cx, HostStore::seed());
    assert_shown(cx, handle, true);
    in_frame(cx, handle, |window, cx| window.click("show-hosts", cx));
    assert_shown(cx, handle, false);

    let (handle, _) = open(cx, HostStore::seed());
    assert_shown(cx, handle, false);
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ToggleForwardList), cx);
    });
    assert_shown(cx, handle, true);
}

/// 紧凑模式 (PR #182): a shorter title bar and status bar, a narrower tool
/// switch and smaller buttons; off again, everything as it was.
#[gpui_kit::test]
fn compact_mode_shortens_the_bars_and_narrows_the_tool_switch(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    let compact = |on: bool, cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .settings()
                .clone()
                .update(cx, |store, cx| {
                    store.update(|settings| settings.interface.compact_mode = on, cx)
                });
        });
        cx.run_until_parked();
    };
    // What is below the title bar moves up with it; the status bar starts
    // where the dock area ends.
    let measure = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            let title = window.find("workspace-sidebar").bounds().top();
            let status = window.viewport_size().height - window.find("dock-area").bounds().bottom();
            let switch = window.find("tool-switch").bounds().size.width;
            let button = window.find("show-hosts").bounds().size.width;
            let tool = window.find("tool-snippets").bounds().size.width;
            (title, status, switch, button, tool)
        })
    };
    let usual = measure(cx);
    compact(true, cx);
    let tight = measure(cx);
    // 34 pixels down to 28, the status bar 6 shorter, and small buttons of
    // 24 in the chrome.
    assert_eq!(usual.0 - tight.0, px(6.), "{usual:?} {tight:?}");
    assert_eq!(usual.1 - tight.1, px(6.), "{usual:?} {tight:?}");
    assert!(tight.2 < usual.2, "{usual:?} {tight:?}");
    assert_eq!((tight.3, tight.4), (px(24.), px(24.)), "{tight:?}");
    compact(false, cx);
    assert_eq!(measure(cx), usual);
}

/// 设置 › 外观 › 标题栏功能 (issue #228), the page's second group: a click on
/// a button's icon takes it out of the title bar, and the lists left keep
/// their own; 恢复默认 brings them all back. 设置 is never among them.
#[gpui_kit::test]
fn the_settings_take_buttons_out_of_the_title_bar(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    cx.simulate_window_resize(handle.into(), size(px(1280.), px(1400.)));
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(OpenSettings), cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-0", cx)
    });
    // The group's entry under 外观 in the left column, which scrolls to it.
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-0-1", cx)
    });
    let hidden = |cx: &mut TestAppContext| {
        workspace.read_with(cx, |workspace, cx| {
            serde_json::to_value(workspace.settings().read(cx).settings().title_bar).unwrap()
        })
    };
    in_frame(cx, handle, |window, cx| {
        assert!(
            window
                .within("title-bar-buttons-shown")
                .try_find("title-bar-button-forwards")
                .is_some()
        );
        assert!(window.try_find("title-bar-button-settings").is_none());
        assert!(!enabled(&window.find("title-bar-buttons-reset")));
        assert_eq!(
            window.find("title-bar-button-local-shells").label(),
            Some("更多本地终端")
        );
        window.click("title-bar-button-forwards", cx);
    });
    in_frame(cx, handle, |window, cx| {
        window.click("title-bar-button-local-shells", cx)
    });
    assert_eq!(
        hidden(cx),
        serde_json::json!({"hidden": ["forwards", "local-shells"]})
    );
    in_frame(cx, handle, |window, cx| {
        assert!(
            window
                .within("title-bar-buttons-hidden")
                .try_find("title-bar-button-forwards")
                .is_some()
        );
        // Out of the title bar; its neighbours stay.
        assert!(window.try_find("show-forwards").is_none());
        assert!(window.try_find("choose-local-shell").is_none());
        assert!(window.find("new-local-terminal").visible());
        assert!(window.find("open-settings").visible());
        // The lists left are told apart by what they are, not where.
        window.click("show-credentials", cx);
    });
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("show-credentials").checked(), Some(true));
        assert_eq!(window.find("show-hosts").checked(), Some(false));
        assert!(window.find("credential-search").visible());
    });

    // All of them out, the title bar keeps 设置.
    for button in [
        "hosts",
        "credentials",
        "status",
        "local-terminal",
        "quick-connect",
        "temporary-connection",
        "theme",
    ] {
        in_frame(cx, handle, |window, cx| {
            window.click(format!("title-bar-button-{button}"), cx)
        });
    }
    in_frame(cx, handle, |window, _| {
        for id in [
            "sidebar-mode",
            "show-hosts",
            "open-status",
            "new-local-terminal",
            "title-quick-connect",
            "temporary-connection",
            "theme-toggle",
        ] {
            assert!(window.try_find(id).is_none(), "{id}");
        }
        assert!(window.find("open-settings").visible());
        assert!(
            window
                .within("title-bar-buttons-shown")
                .try_find("title-bar-button-hosts")
                .is_none()
        );
    });

    // 恢复默认.
    in_frame(cx, handle, |window, cx| {
        window.click("title-bar-buttons-reset", cx)
    });
    assert_eq!(hidden(cx), serde_json::json!({"hidden": []}));
    in_frame(cx, handle, |window, _| {
        for id in ["show-forwards", "choose-local-shell", "theme-toggle"] {
            assert!(window.find(id).visible(), "{id}");
        }
    });
}

/// The window chrome, the title bar's and the tool switch's controls, is laid
/// out at a rem of its own (issue #170, PR #182): the same 32-pixel buttons
/// on every platform and at every 界面字号, inside the bar, while the rest of
/// the window follows it.
#[gpui_kit::test]
fn the_title_bar_keeps_its_size_at_any_interface_font_size(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    let mut searches = Vec::new();
    for font_size in [12., 20.] {
        cx.update(|cx| {
            workspace
                .read(cx)
                .settings()
                .clone()
                .update(cx, |store, cx| {
                    store.update(|settings| settings.interface.font_size = font_size, cx);
                });
        });
        cx.run_until_parked();
        in_frame(cx, handle, |window, _| {
            let below_bar = window.find("workspace-sidebar").bounds().top();
            for id in [
                "show-hosts",
                "new-local-terminal",
                "title-quick-connect",
                "open-settings",
            ] {
                let button = window.find(id).bounds();
                assert_eq!(button.size, size(px(32.), px(32.)), "{id} at {font_size}");
                assert!(button.bottom() <= below_bar, "{id} at {font_size}");
            }
            let tool = window.find("tool-snippets").bounds();
            assert_eq!(tool.size, size(px(32.), px(32.)), "tool at {font_size}");
            // Two pixels either side of the buttons, and its border.
            let switch = window.find("tool-switch").bounds();
            assert_eq!(switch.size.width, px(37.), "tool switch at {font_size}");
            searches.push(window.find("host-search").bounds().size.height);
        });
    }
    assert!(searches[1] > searches[0], "{searches:?}");
}

/// Each list's button in the title bar shows its list, or hides the sidebar
/// when its list is up (issue #170). ⌘B hides it as well and brings back
/// the list it last showed, and the keys still work with the sidebar gone.
#[gpui_kit::test]
fn a_list_button_hides_the_sidebar_showing_its_list(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    let state = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, cx| {
            let open = workspace
                .read(cx)
                .dock_area()
                .read(cx)
                .is_dock_open(DockPlacement::Left);
            let marked = ["show-hosts", "show-forwards", "show-credentials"]
                .map(|id| window.find(id).checked() == Some(true));
            assert_eq!(marked.contains(&true), open, "{marked:?}");
            let showing = |id| window.try_find(id).is_some_and(|it| it.visible());
            (
                open,
                marked,
                showing("host-search"),
                showing("credential-search"),
            )
        })
    };
    assert_eq!(state(cx), (true, [true, false, false], true, false));

    // Another list's button switches; the one up hides the sidebar.
    in_frame(cx, handle, |window, cx| {
        window.click("show-credentials", cx)
    });
    assert_eq!(state(cx), (true, [false, false, true], false, true));
    in_frame(cx, handle, |window, cx| {
        window.click("show-credentials", cx)
    });
    assert_eq!(state(cx), (false, [false; 3], false, false));

    // ⌘B, from the keyboard, brings the credentials back, and hides them.
    for open in [true, false] {
        in_frame(cx, handle, |window, cx| {
            window.dispatch_action(Box::new(ToggleHostPanel), cx);
        });
        assert_eq!(state(cx), (open, [false, false, open], false, open));
    }

    // Hidden, a list's button shows that list, not the last one.
    in_frame(cx, handle, |window, cx| window.click("show-hosts", cx));
    assert_eq!(state(cx), (true, [true, false, false], true, false));
    in_frame(cx, handle, |window, cx| window.click("show-hosts", cx));
    assert_eq!(state(cx), (false, [false; 3], false, false));

    // 设置 is in the title bar, there with the sidebar hidden.
    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    in_frame(cx, handle, |window, _| {
        assert!(window.find("settings").visible());
        assert_eq!(window.find("settings-tab").label(), Some("设置"));
    });
}

/// A middle click on a tab's title closes the tab, as its × does; the
/// other tabs stay.
#[gpui_kit::test]
async fn middle_clicking_a_tab_closes_it(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let title = window
            .find(("terminal-tab", INITIAL_WEB_TERMINAL))
            .bounds()
            .center();
        button_click_at(
            window,
            title,
            MouseButton::Middle,
            gpui_kit::Modifiers::default(),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(
            workspace
                .remote_terminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))
                .is_none()
        );
        assert!(
            workspace
                .remote_terminal(RemoteTerminalId(INITIAL_STAGING_TERMINAL))
                .is_some()
        );
    });
}

/// A mouse wheel brings back tabs scrolled out of view, though the tab bar
/// scrolls only sideways and a wheel turns only vertically (#66).
#[gpui_kit::test]
fn the_mouse_wheel_scrolls_the_tabs(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace(cx);
    for _ in 0..30 {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.dispatch_action(Box::new(ConnectHost(HostId(WEB_01))), cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    // The bar and where the first tab starts.
    let layout = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let bar = window.find("center-tab-bar").bounds();
            let tab = window.find(("terminal-tab", INITIAL_WEB_TERMINAL)).bounds();
            (bar, tab.left())
        })
        .unwrap()
    };

    // The last tab opened is shown, the first scrolled out to the left.
    let (bar, before) = layout(cx);
    assert!(before < bar.left());

    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_event(
            gpui_kit::ScrollEvent {
                position: bar.center(),
                delta: gpui_kit::ScrollDelta::Lines(point(0., 3.)),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                source: gpui_kit::ScrollSource::Pointer,
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    let (_, after) = layout(cx);
    assert!(
        after > before,
        "the tabs did not scroll: {before:?} → {after:?}"
    );
}

/// The tabs that do not fit are listed at the end of the bar, and picking
/// one shows it (#210). While every tab fits there is no list.
#[gpui_kit::test]
fn the_tabs_that_do_not_fit_are_listed(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    // The bar goes by where the titles were drawn the frame before.
    let render = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
        })
        .unwrap();
    };
    render(cx);
    cx.update_window(handle.into(), |_, window, _| {
        assert!(window.try_find("tab-list-button").is_none());
    })
    .unwrap();

    for _ in 0..30 {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.dispatch_action(Box::new(ConnectHost(HostId(WEB_01))), cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    render(cx);
    let first = RemoteTerminalId(INITIAL_WEB_TERMINAL);
    let first_panel = cx.read(|cx| {
        PanelId::from(
            workspace
                .read(cx)
                .remote_terminal(first)
                .unwrap()
                .entity_id(),
        )
    });
    // The last tab opened is shown, the first scrolled out of view and
    // listed.
    cx.read(|cx| {
        let hidden = TabStrip::hidden(&[first_panel], cx);
        assert_eq!(hidden.len(), 1);
        assert_eq!(hidden[0].0, CenterTab::Terminal(first));
        assert_eq!(hidden[0].1.as_ref(), "web-01");
    });
    cx.update_window(handle.into(), |_, window, cx| {
        // Among the bar's own controls.
        let bar = window.find("center-tab-bar").bounds();
        let button = window.find("tab-list-button").bounds();
        assert!(button.left() > bar.left() && button.right() < bar.right());
        // Short of the bar, so its hover leaves the bar room.
        assert!(button.top() > bar.top() && button.bottom() < bar.bottom());
        window.click("tab-list-button", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("popup-menu").visible());
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();

    // What its item dispatches.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(ShowTab(CenterTab::Terminal(first))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    render(cx);
    cx.update_window(handle.into(), |_, window, _| {
        let bar = window.find("center-tab-bar").bounds();
        let tab = window.find(("terminal-tab", INITIAL_WEB_TERMINAL)).bounds();
        assert!(
            tab.left() >= bar.left() && tab.right() <= bar.right(),
            "the tab was not scrolled into view: {tab:?} in {bar:?}"
        );
        // Others still do not fit.
        assert!(window.find("tab-list-button").visible());
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            workspace.read(cx).active_tab(),
            Some(CenterTab::Terminal(first))
        );
        assert!(TabStrip::hidden(&[first_panel], cx).is_empty());
    });
}

#[gpui_kit::test]
async fn a_terminal_tab_can_be_renamed_and_follow_the_host_again(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    let tab = ("terminal-tab", INITIAL_WEB_TERMINAL);

    // Undetected hosts show the fallback mark in the tab too, in colour once
    // the terminal is up.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .find(("terminal-tab-os", INITIAL_WEB_TERMINAL))
            .label()
            == Some("未探测到系统")
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(tab).label(), Some("web-01"));
        window.dispatch_action(
            Box::new(RenameTerminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("tab-name").value(), Some("web-01"));
        window.click("tab-name", cx);
        window.press("secondary-a", cx);
        window.input("日志排查", cx);
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(tab).label(), Some("日志排查"));
        // The other tab of the bar keeps its host name.
        assert_eq!(
            window
                .find(("terminal-tab", INITIAL_STAGING_TERMINAL))
                .label(),
            Some("staging-api")
        );
    })
    .unwrap();
    cx.update(|cx| {
        // A tab title is not a host setting.
        let store = workspace.read(cx).store().read(cx);
        let host = store.host(HostId(WEB_01)).expect("host kept");
        assert_eq!(host.name.as_ref(), "web-01");
    });

    // Clearing the field returns the tab to the host name.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // A closed dialog leaves nothing focused, and an action only reaches
        // handlers on the focused element's path.
        window.click("host-search", cx);
        window.dispatch_action(
            Box::new(RenameTerminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("tab-name").value(), Some("日志排查"));
        window.click("tab-name", cx);
        window.press("secondary-a", cx);
        window.press("backspace", cx);
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(tab).label(), Some("web-01"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn batch_close_commands_take_the_tabs_around_the_clicked_one(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    let dispatch = |cx: &mut TestAppContext, action: Box<dyn gpui_kit::Action>| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.dispatch_action(action, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let close = |tab, scope| Box::new(CloseTabs { tab, scope });
    let terminal = |id| CenterTab::Terminal(RemoteTerminalId(id));
    let open_terminals = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let workspace = workspace.read(cx);
            (1..=FIRST_NEW_TERMINAL + 1)
                .filter(|id| workspace.remote_terminal(RemoteTerminalId(*id)).is_some())
                .collect::<Vec<_>>()
        })
    };

    // [web-01, staging-api, web-01 · SFTP, local]
    dispatch(cx, Box::new(OpenExplorer(HostId(WEB_01))));
    dispatch(cx, Box::new(NewLocalTerminal));
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.explorer(ExplorerId(SFTP_TAB)).is_some());
        assert!(workspace.local_terminal(LocalTerminalId(1)).is_some());
    });

    // Right of staging-api: the SFTP and local tabs, whatever their kind.
    dispatch(
        cx,
        close(terminal(INITIAL_STAGING_TERMINAL), CloseScope::Right),
    );
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.explorer(ExplorerId(SFTP_TAB)).is_none());
        assert!(workspace.local_terminal(LocalTerminalId(1)).is_none());
    });
    assert_eq!(
        open_terminals(cx),
        [INITIAL_WEB_TERMINAL, INITIAL_STAGING_TERMINAL]
    );

    // [web-01, staging-api, web-01 #2] → left of staging-api.
    dispatch(cx, Box::new(ConnectHost(HostId(WEB_01))));
    dispatch(
        cx,
        close(terminal(INITIAL_STAGING_TERMINAL), CloseScope::Left),
    );
    assert_eq!(
        open_terminals(cx),
        [INITIAL_STAGING_TERMINAL, FIRST_NEW_TERMINAL]
    );

    // [staging-api, web-01 #2, staging-api #2] → others than web-01 #2.
    dispatch(cx, Box::new(ConnectHost(HostId(STAGING_API))));
    assert_eq!(open_terminals(cx).len(), 3);
    dispatch(cx, close(terminal(FIRST_NEW_TERMINAL), CloseScope::Others));
    assert_eq!(open_terminals(cx), [FIRST_NEW_TERMINAL]);

    // All of them, down to the start page.
    dispatch(cx, close(terminal(FIRST_NEW_TERMINAL), CloseScope::All));
    assert!(open_terminals(cx).is_empty());
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("recent-hosts").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
async fn the_start_page_marks_recent_hosts_with_their_operating_system(cx: &mut TestAppContext) {
    let mut store = HostStore::empty();
    let id = store.insert_unnotified(HostDraft::new(
        "web-01",
        "10.0.1.12",
        22,
        "root",
        AuthKind::Password,
        None,
    ));
    // Connecting once puts it on the start page, which shows while the
    // centre is empty.
    store.record_connection_unnotified(id);
    store.set_host_os_unnotified(id, Some(HostOs::Ubuntu));
    let (handle, _) = open_workspace_with_store(cx, store);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("recent-hosts").visible());
        assert_eq!(
            window.find(("recent-host-os", id.0)).label(),
            Some("Ubuntu"),
            "开始页和主机树用同一个标记"
        );
    })
    .unwrap();
}

/// 命令片段 beside web-01's terminal, where its dialogs open from.
fn show_snippets(cx: &mut TestAppContext, handle: WindowHandle<Root>) {
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
}

/// A dialog holds what was typed into it: a click beside it does not close
/// it, Escape (like its buttons) does.
#[gpui_kit::test]
async fn a_click_beside_a_dialog_does_not_close_it(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_forwards(
        cx,
        HostStore::seed(),
        Arc::new(FakeForwardProvider::default()),
    );
    cx.run_until_parked();

    for (open, field) in [
        ("new-host-panel", "host-name"),
        ("temporary-connection", "host-address"),
        ("new-group", "group-name"),
        ("new-forward", "forward-name"),
        ("new-credential", "credential-name"),
        ("snippets-new", "snippet-name"),
        ("snippets-new-category", "snippet-category-name"),
    ] {
        if open == "new-forward" {
            show_forwards(cx, handle).await;
        }
        if open == "new-credential" {
            show_credentials(cx, handle).await;
        }
        if open == "snippets-new" {
            show_snippets(cx, handle);
        }
        in_frame(cx, handle, |window, cx| window.click(open, cx));
        in_frame(cx, handle, |window, cx| {
            window.click(field, cx);
            window.input("typed", cx);
        });
        // The status bar is outside the dialog, under its backdrop.
        in_frame(cx, handle, |window, cx| {
            window.click("status-connection", cx)
        });
        in_frame(cx, handle, |window, cx| {
            assert!(
                window.try_find("commit").is_some(),
                "{open}: a click beside the dialog closed it"
            );
            assert_eq!(window.find(field).value(), Some("typed"));
            window.press("escape", cx);
        });
        cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
            window.try_find("commit").is_none()
        })
        .await;
    }
}

/// Every add and edit dialog says why it refused in an error notification,
/// not in a line under its form, and takes the notification with it when it
/// closes.
#[gpui_kit::test]
async fn a_dialog_says_what_is_wrong_in_a_notification_that_goes_with_it(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_forwards(
        cx,
        HostStore::seed(),
        Arc::new(FakeForwardProvider::default()),
    );
    cx.run_until_parked();

    for (open, field, error) in [
        ("new-host-panel", "host-address", "请输入地址"),
        ("temporary-connection", "host-address", "请输入地址"),
        ("new-group", "group-name", "请输入分组名称"),
        ("new-forward", "forward-name", "请选择端口转发经由的主机"),
        ("new-credential", "credential-name", "请输入名称"),
        ("snippets-new", "snippet-name", "请输入名称"),
        (
            "snippets-new-category",
            "snippet-category-name",
            "请输入分类名称",
        ),
    ] {
        if open == "new-forward" {
            show_forwards(cx, handle).await;
        }
        if open == "new-credential" {
            show_credentials(cx, handle).await;
        }
        if open == "snippets-new" {
            show_snippets(cx, handle);
        }
        in_frame(cx, handle, |window, cx| window.click(open, cx));
        in_frame(cx, handle, |window, cx| {
            window.click(field, cx);
            window.click("commit", cx);
        });
        cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
            window.render_frame(cx);
            window.try_find("form-error").is_some()
        })
        .await;
        in_frame(cx, handle, |window, cx| {
            assert_eq!(window.find("form-error").label(), Some(error), "{open}");
            assert_eq!(window.notifications(cx).len(), 1, "{open}");
            assert!(window.try_find("commit").is_some(), "{open}: still open");
            window.click(field, cx);
            window.press("escape", cx);
        });
        cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
            window.render_frame(cx);
            window.try_find("commit").is_none() && window.notifications(cx).is_empty()
        })
        .await;
    }
}

/// What goes wrong while the window is being built (a database that will
/// not open, a service that will not start) is said in a notification, and
/// the window has no `Root` to show one yet. Pushing it there and then
/// crashed the app at launch.
#[gpui_kit::test]
fn a_problem_found_while_the_window_is_built_is_shown_once_it_is_open(cx: &mut TestAppContext) {
    init_app(cx);
    let handle = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
        let store = cx.new(|_| HostStore::empty());
        let remote = Arc::new(FixedRemoteTerminalTransportProvider::new(Arc::new(
            FakeTerminalFactory::default(),
        )));
        let view = cx.new(|cx| {
            Workspace::new_with_services(
                store,
                cx.new(|_| settings_store()),
                remote,
                fake_telnet_terminals(),
                fake_serial_terminals(),
                fake_local_terminals(),
                Arc::new(FakeSftpProvider::default()),
                Arc::new(FakeLocalDirectory::default()),
                Arc::new(FakeConnectionTester::default()),
                Arc::new(FakeForwardProvider::default()),
                window,
                cx,
            )
        });
        // As `main` does for a database it could not open.
        shellrs::workspace::notify_once_open(
            Notification::error("无法打开本地数据库，本次运行的改动不会被保存"),
            window,
            cx,
        );
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.notifications(cx).len(), 1);
        assert!(window.find("host-search").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_tool_switch_shows_a_tool_and_hides_it_again(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    let sidebar = ("tool-sidebar", INITIAL_WEB_TERMINAL);
    in_frame(cx, handle, |window, _| {
        // Hidden at first: the switch is there, none of it pressed.
        assert!(window.try_find(sidebar).is_none());
        assert_eq!(window.find("tool-snippets").checked(), Some(false));
    });

    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(sidebar).label(), Some("命令片段"));
        assert!(window.find("snippets").visible());
        assert_eq!(window.find("tool-snippets").checked(), Some(true));
        // Between the center and the switch.
        let bounds = window.find(sidebar).bounds();
        let switch = window.find("tool-switch").bounds();
        assert!(bounds.right() <= switch.left(), "{bounds:?} {switch:?}");
        // The switch is the sidebar's only control: no collapse button in
        // the center's tab bar.
        assert!(window.try_find("toggle-dock:Right").is_none());
    });

    // Another tool takes its place.
    in_frame(cx, handle, |window, cx| window.click("tool-docker", cx));
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(sidebar).label(), Some("Docker"));
        assert_eq!(window.find("tool-snippets").checked(), Some(false));
        assert_eq!(window.find("tool-docker").checked(), Some(true));
    });

    // The tool showing hides the sidebar.
    in_frame(cx, handle, |window, cx| window.click("tool-docker", cx));
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(sidebar).is_none());
        assert_eq!(window.find("tool-docker").checked(), Some(false));
    });

    // The shortcut brings back the tool shown last.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ToggleToolSidebar), cx)
    });
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(sidebar).label(), Some("Docker"));
    });
}

#[gpui_kit::test]
fn a_tool_follows_the_terminal_in_front_and_leaves_it_the_keyboard(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| {
        window.activate_window();
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx);
    });
    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    in_frame(cx, handle, |window, _| {
        assert!(
            window
                .try_find(("tool-sidebar", INITIAL_WEB_TERMINAL))
                .is_some()
        );
        // The switch does not take the keyboard from the terminal.
        assert_eq!(
            window.find(("terminal", INITIAL_WEB_TERMINAL)).focused(),
            Some(true)
        );
    });

    // staging-api's terminal: its own sidebar, opened there.
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_STAGING_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    let sidebar = ("tool-sidebar", INITIAL_STAGING_TERMINAL);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(sidebar).is_some());
        assert!(window.find("snippets").visible());
    });

    // A click in the sidebar takes the focus there; hiding the sidebar
    // hands it back to the terminal, so the shortcuts keep working.
    in_frame(cx, handle, |window, cx| {
        window.click("snippets-summary", cx)
    });
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(sidebar).focused(), Some(true));
    });
    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(sidebar).is_none());
        assert_eq!(
            window
                .find(("terminal", INITIAL_STAGING_TERMINAL))
                .focused(),
            Some(true)
        );
    });
}

#[gpui_kit::test]
async fn the_tool_sidebar_goes_with_terminals_only(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_sftp(cx, Arc::new(FakeSftpProvider::default()));
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    let shown = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            let switch = window.try_find("tool-switch").is_some();
            let sidebar = [INITIAL_WEB_TERMINAL, INITIAL_STAGING_TERMINAL]
                .into_iter()
                .any(|id| window.try_find(("tool-sidebar", id)).is_some());
            (switch, sidebar)
        })
    };
    assert_eq!(shown(cx), (true, true));

    // An SFTP tab in front: neither the sidebar nor its switch.
    open_test_explorer(cx, handle).await;
    assert_eq!(shown(cx), (false, false));

    // Nor the settings.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(OpenSettings), cx)
    });
    assert_eq!(shown(cx), (false, false));
    // A local terminal has the switch with 命令片段, 项目 and 文件, and no
    // other tool; closed until opened.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(NewLocalTerminal), cx)
    });
    assert_eq!(shown(cx), (true, false));
    in_frame(cx, handle, |window, _| {
        let projects = window.find("tool-projects").bounds();
        let snippets = window.find("tool-snippets").bounds();
        assert!(snippets.top() < projects.top());
        assert!(window.try_find("tool-files").is_some());
        assert!(window.try_find("tool-history").is_none());
        assert!(window.try_find(("tool-sidebar-local", 1_u64)).is_none());
    });
    // The shortcut opens the tool shown last, 命令片段 as beside web-01;
    // the switch, 项目.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ToggleToolSidebar), cx)
    });
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find(("tool-sidebar-local", 1_u64)).label(),
            Some("命令片段")
        );
        assert_eq!(window.find("tool-snippets").checked(), Some(true));
    });
    in_frame(cx, handle, |window, cx| window.click("tool-projects", cx));
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find(("tool-sidebar-local", 1_u64)).label(),
            Some("项目")
        );
        assert_eq!(window.find("tool-projects").checked(), Some(true));
    });

    // Its host's terminal brings it back as it was.
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, _| {
        let sidebar = window.find(("tool-sidebar", INITIAL_WEB_TERMINAL));
        assert_eq!(sidebar.label(), Some("命令片段"));
        assert_eq!(window.find("tool-snippets").checked(), Some(true));
    });
}

/// Each host keeps the sidebar as its terminals left it: web-01's tool comes
/// back with web-01's terminal, staging-api's is its own, and the hosts keep
/// them for the next launch.
#[gpui_kit::test]
fn each_host_keeps_its_own_tool_sidebar(cx: &mut TestAppContext) {
    use shellrs::app::ToolKind;

    let (handle, workspace) = open_workspace(cx);
    let front = |terminal: u64, cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, cx| {
            window.click(("terminal-tab", terminal), cx)
        })
    };
    let click = |button: &'static str, cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, cx| window.click(button, cx))
    };
    let showing = |terminal: u64, cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            window
                .try_find(("tool-sidebar", terminal))
                .and_then(|sidebar| sidebar.label().map(str::to_string))
        })
    };

    front(INITIAL_WEB_TERMINAL, cx);
    click("tool-docker", cx);
    assert_eq!(showing(INITIAL_WEB_TERMINAL, cx).as_deref(), Some("Docker"));
    // staging-api never had it open.
    front(INITIAL_STAGING_TERMINAL, cx);
    assert_eq!(showing(INITIAL_STAGING_TERMINAL, cx), None);
    click("tool-snippets", cx);

    for (terminal, tool) in [
        (INITIAL_WEB_TERMINAL, "Docker"),
        (INITIAL_STAGING_TERMINAL, "命令片段"),
    ] {
        front(terminal, cx);
        assert_eq!(showing(terminal, cx).as_deref(), Some(tool));
    }

    // Hidden on web-01, it is hidden there only.
    front(INITIAL_WEB_TERMINAL, cx);
    click("tool-docker", cx);
    front(INITIAL_STAGING_TERMINAL, cx);
    assert_eq!(
        showing(INITIAL_STAGING_TERMINAL, cx).as_deref(),
        Some("命令片段")
    );
    front(INITIAL_WEB_TERMINAL, cx);
    assert_eq!(showing(INITIAL_WEB_TERMINAL, cx), None);

    let kept = cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        [WEB_01, STAGING_API].map(|id| {
            store
                .host(HostId(id))
                .and_then(|host| host.sidebar_tool.clone())
        })
    });
    assert_eq!(kept, [None, Some(ToolKind::Snippets.key().into())]);
}

/// The tool a host kept from the last launch: its terminal opens with it,
/// no click needed, and other hosts' do not.
#[gpui_kit::test]
fn a_host_brings_back_the_tool_it_kept_from_the_last_launch(cx: &mut TestAppContext) {
    use shellrs::app::ToolKind;

    let mut store = HostStore::seed();
    store.set_host_sidebar_tool_unnotified(HostId(WEB_01), Some(ToolKind::Snippets.key().into()));
    let (handle, _) = open_workspace_with_store(cx, store);
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, _| {
        let sidebar = window.find(("tool-sidebar", INITIAL_WEB_TERMINAL));
        assert_eq!(sidebar.label(), Some("命令片段"));
        assert_eq!(window.find("tool-snippets").checked(), Some(true));
    });
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_STAGING_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, _| {
        assert!(
            window
                .try_find(("tool-sidebar", INITIAL_STAGING_TERMINAL))
                .is_none()
        );
    });
}

/// A host deleted while its terminal is open leaves the terminal, and the
/// switch still opens and hides the sidebar there.
#[gpui_kit::test]
fn the_tool_switch_works_on_a_deleted_hosts_terminal(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    cx.update(|cx| {
        let store = workspace.read(cx).store().clone();
        store.update(cx, |store, cx| store.remove(HostId(WEB_01), cx));
    });
    cx.run_until_parked();
    let sidebar = ("tool-sidebar", INITIAL_WEB_TERMINAL);

    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(sidebar).label(), Some("命令片段"));
    });
    // Kept while the terminal is open.
    for terminal in [INITIAL_STAGING_TERMINAL, INITIAL_WEB_TERMINAL] {
        in_frame(cx, handle, |window, cx| {
            window.click(("terminal-tab", terminal), cx)
        });
    }
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(sidebar).label(), Some("命令片段"));
    });
    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(sidebar).is_none());
    });
}

/// With the center split, two SSH terminals show at once: the sidebar works
/// on the one the focus went into last, and names its host, as does the
/// status bar.
#[gpui_kit::test]
fn with_the_center_split_the_tool_sidebar_follows_the_focus(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    in_frame(cx, handle, |window, _| window.activate_window());
    // Open on both hosts' terminals, web-01's in front.
    for terminal in [INITIAL_STAGING_TERMINAL, INITIAL_WEB_TERMINAL] {
        in_frame(cx, handle, |window, cx| {
            window.click(("terminal-tab", terminal), cx)
        });
        in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    }
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("tool-sidebar-host").label(), Some("web-01"));
    });

    // staging-api's terminal to a group of its own on the right.
    cx.update_window(handle.into(), |_, window, cx| {
        let panel = PanelId::from(
            workspace
                .read(cx)
                .remote_terminal(RemoteTerminalId(INITIAL_STAGING_TERMINAL))
                .expect("staging-api's terminal")
                .entity_id(),
        );
        let area = workspace.read(cx).dock_area().clone();
        area.update(cx, |area, cx| {
            let node = area
                .layout(DockPlacement::Center)
                .and_then(|tree| tree.find_panel_node(panel))
                .expect("in the center");
            // As a drag to the group's right edge does.
            area.move_panel(
                panel,
                InsertTarget::Split {
                    node,
                    placement: Placement::Right,
                    size: None,
                },
                window,
                cx,
            );
        });
    })
    .unwrap();
    cx.run_until_parked();

    let front = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            assert!(window.find(("terminal", INITIAL_WEB_TERMINAL)).visible());
            assert!(
                window
                    .find(("terminal", INITIAL_STAGING_TERMINAL))
                    .visible()
            );
            (
                window.find("tool-sidebar-host").label().map(str::to_string),
                window.find("status-connection").label().map(str::to_string),
            )
        })
    };
    // A click into either half, no tab switched to, brings it in front.
    for (terminal, host) in [
        (INITIAL_WEB_TERMINAL, "web-01"),
        (INITIAL_STAGING_TERMINAL, "staging-api"),
        (INITIAL_WEB_TERMINAL, "web-01"),
    ] {
        in_frame(cx, handle, |window, cx| {
            window.click(("terminal", terminal), cx)
        });
        let (sidebar, status) = front(cx);
        assert_eq!(sidebar.as_deref(), Some(host));
        // 「连接中 web-01」 until the fake connects: the host is what counts.
        assert!(status.is_some_and(|status| status.ends_with(&format!(" {host}"))));
    }
}

/// A tab dragged over the terminal's group, shown in front of it, takes the
/// sidebar away with the terminal: neither is on screen any more.
#[gpui_kit::test]
async fn a_tab_dropped_over_the_terminal_takes_the_sidebar_with_it(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace_with_sftp(cx, Arc::new(FakeSftpProvider::default()));
    cx.run_until_parked();
    // Open on both hosts' terminals: either may be the one beside the SFTP
    // tab.
    for terminal in [INITIAL_STAGING_TERMINAL, INITIAL_WEB_TERMINAL] {
        in_frame(cx, handle, |window, cx| {
            window.click(("terminal-tab", terminal), cx)
        });
        in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    }
    open_test_explorer(cx, handle).await;

    let explorer = cx.update(|cx| {
        PanelId::from(
            workspace
                .read(cx)
                .explorer(ExplorerId(SFTP_TAB))
                .expect("the SFTP tab")
                .entity_id(),
        )
    });
    let terminal = cx.update(|cx| {
        PanelId::from(
            workspace
                .read(cx)
                .remote_terminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))
                .expect("web-01's terminal")
                .entity_id(),
        )
    });
    let move_explorer = |into_group: bool, cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            let area = workspace.read(cx).dock_area().clone();
            area.update(cx, |area, cx| {
                let tree = area.layout(DockPlacement::Center).expect("the center");
                let node = tree.find_panel_node(explorer).expect("in the center");
                if into_group {
                    let target = tree.find_panel_node(terminal).expect("the terminals");
                    area.move_panel(
                        explorer,
                        InsertTarget::Tabs {
                            node: target,
                            ix: None,
                            activate: true,
                        },
                        window,
                        cx,
                    );
                } else {
                    area.move_panel(
                        explorer,
                        InsertTarget::Split {
                            node,
                            placement: Placement::Bottom,
                            size: None,
                        },
                        window,
                        cx,
                    );
                }
            });
        })
        .unwrap();
        cx.run_until_parked();
    };
    let shown = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            (
                window.try_find("tool-switch").is_some(),
                window.try_find("tool-sidebar-host").is_some(),
            )
        })
    };

    // Below the terminals: a terminal shows, and so do the tools.
    move_explorer(false, cx);
    assert_eq!(shown(cx), (true, true));
    // Back into their group, in front, as a drop leaves it: no terminal
    // shows.
    move_explorer(true, cx);
    assert_eq!(shown(cx), (false, false));
    let front = cx.update(|cx| workspace.read(cx).active_tab());
    assert_eq!(front, Some(CenterTab::Explorer(ExplorerId(SFTP_TAB))));
}

#[gpui_kit::test]
fn the_start_page_has_no_tool_switch(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_store(cx, HostStore::empty());
    in_frame(cx, handle, |window, _| {
        assert!(window.find("recent-hosts").visible());
        assert!(window.try_find("tool-switch").is_none());
    });
}

#[gpui_kit::test]
fn the_tool_sidebar_drags_wider_and_down_to_its_minimum(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace(cx);
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    let sidebar = ("tool-sidebar", INITIAL_WEB_TERMINAL);
    let bounds =
        |cx: &mut TestAppContext| in_frame(cx, handle, |window, _| window.find(sidebar).bounds());
    // Drag the sidebar's edge, the dock's resize handle, from `from` to `to`.
    let drag = |cx: &mut TestAppContext, from: gpui_kit::Point<gpui_kit::Pixels>, by: f32| {
        let to = point(from.x + px(by), from.y);
        in_frame(cx, handle, |window, cx| {
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(gpui_kit::MouseDownEvent {
                    button: MouseButton::Left,
                    position: from,
                    modifiers: Default::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            // Past the drag threshold, then where the drag goes.
            for position in [point(from.x + px(by.signum() * 6.), from.y), to] {
                window.dispatch_event(
                    gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                        position,
                        pressed_button: Some(MouseButton::Left),
                        modifiers: Default::default(),
                    }),
                    cx,
                );
            }
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent {
                    button: MouseButton::Left,
                    position: to,
                    modifiers: Default::default(),
                    click_count: 1,
                }),
                cx,
            );
        });
    };

    let opened = bounds(cx);
    let edge = point(opened.left() + px(2.), opened.center().y);
    drag(cx, edge, -100.);
    let wider = bounds(cx);
    // The dock goes by where the pointer is, which was pressed a little
    // inside the edge.
    assert!(
        (wider.size.width - opened.size.width - px(100.)).abs() < px(3.),
        "{opened:?} → {wider:?}"
    );

    // Dragged back past its minimum, 100 narrower than it opened: it stops
    // there.
    drag(cx, point(wider.left() + px(2.), wider.center().y), 250.);
    let narrowed = bounds(cx);
    assert!(
        (narrowed.size.width - (opened.size.width - px(100.))).abs() < px(1.),
        "{opened:?} → {narrowed:?}"
    );
}

/// Both sidebars open at the widths they were dragged to, once a drag has
/// settled into the settings or as the window goes before it has. 恢复默认
/// on 设置 › 应用 › 窗口 puts them back at once.
#[gpui_kit::test]
fn the_sidebars_keep_their_widths_until_reset(cx: &mut TestAppContext) {
    use gpui_kit::{Entity, WindowHandle};
    use shellrs::settings::SidebarWidths;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let open = |cx: &mut TestAppContext| {
        let (mut settings, problem) = SettingsStore::load(path.clone());
        assert!(problem.is_none());
        settings
            .update_unnotified(|settings| settings.language = InterfaceLanguage::SimplifiedChinese);
        open_workspace_with_settings_and_tester(
            cx,
            HostStore::seed(),
            settings,
            Arc::new(FakeConnectionTester::default()),
        )
    };
    let widths = |cx: &mut TestAppContext, workspace: &Entity<Workspace>| {
        cx.update(|cx| {
            let area = workspace.read(cx).dock_area().read(cx);
            (
                area.dock_size(DockPlacement::Left).unwrap(),
                area.dock_size(DockPlacement::Right).unwrap(),
            )
        })
    };
    let saved = || {
        let (settings, problem) = SettingsStore::load(path.clone());
        assert!(problem.is_none());
        settings.settings().sidebar_widths
    };
    // The right sidebar shows only with a terminal's tool, and its drag is
    // tested above: the dock reports a size set here as it does a drag.
    let set_right =
        |cx: &mut TestAppContext, handle: WindowHandle<Root>, workspace: &Entity<Workspace>| {
            let area = cx.update(|cx| workspace.read(cx).dock_area().clone());
            cx.update_window(handle.into(), |_, window, cx| {
                area.update(cx, |area, cx| {
                    area.set_dock_size(DockPlacement::Right, px(400.), window, cx)
                })
            })
            .unwrap();
            cx.run_until_parked();
        };
    let drag_left = |cx: &mut TestAppContext, handle: WindowHandle<Root>| {
        in_frame(cx, handle, |window, cx| {
            let panel = window.find("workspace-sidebar").bounds();
            let from = point(panel.right() - px(2.), panel.center().y);
            window.drag(from, point(from.x + px(60.), from.y), cx);
        });
    };

    let (handle, workspace) = open(cx);
    assert_eq!(widths(cx, &workspace), (px(280.), px(320.)));
    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-8", cx)
    });
    // Nothing to restore yet.
    in_frame(cx, handle, |window, _| {
        assert!(!enabled(&window.find("sidebar-widths-reset")));
    });
    drag_left(cx, handle);
    set_right(cx, handle, &workspace);
    let (left, right) = widths(cx, &workspace);
    assert!(left > px(320.), "{left:?}");
    assert_eq!(right, px(400.));
    // Written once the drag has settled, not at every step.
    assert!(saved().is_default());
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    let dragged = SidebarWidths {
        left: Some(f32::from(left).round()),
        right: Some(400.),
        assistant: None,
    };
    assert_eq!(saved(), dragged);

    // 恢复默认: both back at once, and nothing left to restore.
    in_frame(cx, handle, |window, cx| {
        assert!(enabled(&window.find("sidebar-widths-reset")));
        window.click("sidebar-widths-reset", cx);
    });
    assert_eq!(widths(cx, &workspace), (px(280.), px(320.)));
    assert!(saved().is_default());
    in_frame(cx, handle, |window, _| {
        assert!(!enabled(&window.find("sidebar-widths-reset")));
    });
    // Nor does a later drag write them back.
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert!(saved().is_default());

    // Dragged again, and the window goes before the drag settles: the
    // widths are written as it does, and the next launch opens at them.
    drag_left(cx, handle);
    set_right(cx, handle, &workspace);
    assert!(saved().is_default());
    drop(workspace);
    cx.update_window(handle.into(), |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(saved(), dragged);
    let (_, reopened) = open(cx);
    assert_eq!(
        widths(cx, &reopened),
        (px(f32::from(left).round()), px(400.))
    );
}
