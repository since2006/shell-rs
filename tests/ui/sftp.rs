//! The SFTP tab: the panes, navigating, the path label, bookmarks, file
//! commands, selection and the connection.

use crate::support::*;
use gpui_kit::AnyWindowHandle;
use shellrs::app::{
    CenterTab, CloseExplorer, ExplorerCommand, ExplorerShortcut, ShowConnectionLog,
};

#[gpui_kit::test]
async fn sftp_button_opens_explorer_and_navigates(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within("host-tree")
            .double_click(("host-row", DB_01), cx);
    })
    .unwrap();
    cx.run_until_parked();

    // 打开 SFTP, from the terminal tab's menu.
    dispatch_from_workspace(
        cx,
        handle,
        OpenSftpFromTerminal(RemoteTerminalId(FIRST_NEW_TERMINAL)),
    );

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find("remote-path")
            .is_some_and(|p| p.value() == Some("/home/tester"))
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("explorer", SFTP_TAB)).visible());
        assert_eq!(window.find("remote-path").value(), Some("/home/tester"));

        window
            .within(("remote-pane", SFTP_TAB))
            .double_click(ElementId::Name("name:..".into()), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/home")
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("remote-path").value(), Some("/home"));
    })
    .unwrap();

    cx.update(|cx| {
        let workspace = workspace.read(cx);
        let explorer = workspace
            .explorer(ExplorerId(SFTP_TAB))
            .expect("explorer open");
        assert_eq!(explorer.read(cx).remote().read(cx).path(), "/home");
    });
}

#[gpui_kit::test]
async fn sftp_sort_range_selection_and_dialog_focus_preserve_path_identity(
    cx: &mut TestAppContext,
) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("local-pane", SFTP_TAB))
            .click("name:文件 乙.txt", cx);
    })
    .unwrap();
    cx.run_until_parked();
    // Sorting twice (descending, then ascending by name) keeps the selection
    // by name, not by row position.
    for _ in 0..2 {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window
                .within(("local-pane", SFTP_TAB))
                .click(("col-header", 0usize), cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    cx.update(|cx| {
        assert_eq!(
            workspace
                .read(cx)
                .explorer(ExplorerId(SFTP_TAB))
                .unwrap()
                .read(cx)
                .local()
                .read(cx)
                .upload_sources(cx),
            vec![std::path::PathBuf::from("/local/tester/文件 乙.txt")]
        )
    });
    // ⌘-click adds a row; Shift-click selects the range from the anchor.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        modified_click(
            window,
            ("local-pane", SFTP_TAB),
            "name:目录",
            gpui_kit::Modifiers::secondary_key(cx),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let mut selected = pane_selection(&workspace, false, cx);
        selected.sort();
        assert_eq!(selected, ["文件 乙.txt", "目录"]);
    });
    // 目录 is the anchor and sorts first; Shift-click on the last row takes
    // every row whatever the name order is.
    let last = cx.update(|cx| {
        workspace
            .read(cx)
            .explorer(ExplorerId(SFTP_TAB))
            .unwrap()
            .read(cx)
            .local()
            .read(cx)
            .entries(cx)
            .last()
            .unwrap()
            .name
            .to_string()
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        modified_click(
            window,
            ("local-pane", SFTP_TAB),
            &format!("name:{last}"),
            gpui_kit::Modifiers::shift(),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(pane_selection(&workspace, false, cx).len(), 4));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window
                .within(("local-pane", SFTP_TAB))
                .find("name:文件 甲.txt")
                .selected(),
            Some(true)
        );
    })
    .unwrap();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("local-pane", SFTP_TAB))
            .click("name:文件 甲.txt", cx);
        window.press("f5", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("upload-confirm").visible());
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
    // F5 works again without clicking a pane after dismissing the dialog.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("f5", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("upload-confirm").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
async fn sftp_panes_list_winscp_columns_and_open_links_to_directories(cx: &mut TestAppContext) {
    use shellrs::explorer::FileKind;
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    cx.update(|cx| {
        let explorer = workspace
            .read(cx)
            .explorer(ExplorerId(SFTP_TAB))
            .unwrap()
            .read(cx);
        assert_eq!(
            explorer.local().read(cx).column_names(cx),
            ["名称", "大小", "类型", "修改时间"]
        );
        assert_eq!(
            explorer.remote().read(cx).column_names(cx),
            ["名称", "大小", "修改时间", "权限", "所有者"]
        );
        let rows = explorer.remote().read(cx).entries(cx);
        let names: Vec<_> = rows.iter().map(|row| row.name.to_string()).collect();
        assert_eq!(
            names,
            ["..", "目录", "链接目录", "文件 乙.txt", "文件 甲.txt"]
        );
        assert_eq!(rows[2].target, Some(FileKind::Dir));
        assert_eq!(rows[3].owner.as_deref(), Some("www-data"));
        assert_eq!(rows[4].owner.as_deref(), Some("root"));
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .double_click("name:链接目录", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/home/tester/链接目录")
    })
    .await;
}

/// The panes follow a change of interface language at once, the column
/// titles too, which the table keeps for itself.
#[gpui_kit::test]
async fn sftp_panes_follow_a_change_of_interface_language(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    cx.update(|cx| {
        settings.update(cx, |settings, cx| {
            settings.update(
                |settings| settings.language = InterfaceLanguage::English,
                cx,
            )
        })
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let explorer = workspace
            .read(cx)
            .explorer(ExplorerId(SFTP_TAB))
            .unwrap()
            .read(cx);
        assert_eq!(
            explorer.local().read(cx).column_names(cx),
            ["Name", "Size", "Type", "Modified"]
        );
        assert_eq!(
            explorer.remote().read(cx).column_names(cx),
            ["Name", "Size", "Modified", "Permissions", "Owner"]
        );
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert_eq!(remote.find("pane-status").label(), Some("4 items"));
        assert_eq!(
            remote.find("hidden-files").label(),
            Some("Show hidden files")
        );
        assert_eq!(window.find("remote-path").label(), Some("Remote path"));
    })
    .unwrap();
}

/// The 大小 column shows whole kilobytes, as WinSCP does, until its title's
/// menu picks another format, which then holds for both panes and is saved.
/// The menu itself is not driven; the test dispatches what its items do.
#[gpui_kit::test]
async fn sftp_size_column_shows_kilobytes_until_another_format_is_chosen(cx: &mut TestAppContext) {
    use shellrs::app::SetFileSizeFormat;
    use shellrs::explorer::FileSizeFormat;
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let size = |cx: &mut TestAppContext, name: &str| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window
                .within(("remote-pane", SFTP_TAB))
                .find(ElementId::Name(format!("size:{name}").into()))
                .label()
                .map(str::to_string)
        })
        .unwrap()
    };
    let saved = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .settings()
                .read(cx)
                .settings()
                .file_size_format
        })
    };
    // 12 bytes, rounded up.
    assert_eq!(size(cx, "文件 甲.txt").as_deref(), Some("1 KB"));
    assert_eq!(saved(cx), FileSizeFormat::Kilobytes);

    for (format, shown) in [
        (FileSizeFormat::Bytes, "12 B"),
        (FileSizeFormat::Short, "12 B"),
        (FileSizeFormat::Kilobytes, "1 KB"),
    ] {
        cx.update_window(handle.into(), |_, window, cx| {
            window.dispatch_action(Box::new(SetFileSizeFormat(format)), cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(size(cx, "文件 甲.txt").as_deref(), Some(shown));
        assert_eq!(saved(cx), format);
    }
}

/// 设置 › SFTP › 图标风格: color icons in the lists, links included, until
/// monochrome is chosen, then the app's own, and color ones again in the
/// Classic style; and color ones in the page's preview. Menus are not driven here: the dropdown's item writes the
/// settings store, so the test writes it the same way.
#[gpui_kit::test]
async fn sftp_lists_show_color_icons_until_monochrome_is_chosen(cx: &mut TestAppContext) {
    use shellrs::explorer::FileIconStyle;
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let colored = |cx: &mut TestAppContext, name: &str| {
        in_frame(cx, handle, |window, _| {
            window
                .within(("remote-pane", SFTP_TAB))
                .within(ElementId::Name(format!("name:{name}").into()))
                .try_find("color-icon")
                .is_some()
        })
    };
    let rows = ["..", "目录", "链接目录", "文件 甲.txt"];
    for row in rows {
        assert!(colored(cx, row), "{row}");
    }

    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    for (style, color) in [
        (FileIconStyle::Monochrome, false),
        (FileIconStyle::Classic, true),
        (FileIconStyle::Color, true),
    ] {
        cx.update(|cx| {
            settings.update(cx, |settings, cx| {
                settings.update(|settings| settings.file_icon_style = style, cx)
            })
        });
        cx.run_until_parked();
        for row in rows {
            assert_eq!(colored(cx, row), color, "{style:?} {row}");
        }
    }

    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    // SFTP comes right after 终端.
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-2", cx)
    });
    scroll_to_file_list(cx, handle);
    in_frame(cx, handle, |window, _| {
        // 传输 first, then 本地目录, 打开文件 and 文件侧栏, then 文件列表
        // with the pane order and the icons.
        let icon_style = dropdown_value(
            window
                .within("settings")
                .within("group-4")
                .within("item-1")
                .find("btn")
                .label(),
        );
        assert_eq!(icon_style.as_deref(), Some("彩色"));
        // The plain folder and file side by side first, then named ones.
        let origin = |window: &mut gpui_kit::Window, id: &str| {
            window
                .within("file-icon-preview")
                .find(ElementId::Name(format!("preview:{id}").into()))
                .bounds()
                .origin
        };
        let (folder, file) = (origin(window, "folder"), origin(window, "file"));
        assert_eq!(folder.y, file.y);
        assert!(folder.x < file.x);
        assert!(folder.y < origin(window, ".bashrc").y);
        for id in ["folder", "file", ".bashrc"] {
            assert!(
                window
                    .within("file-icon-preview")
                    .within(ElementId::Name(format!("preview:{id}").into()))
                    .try_find("color-icon")
                    .is_some(),
                "{id}"
            );
        }
    });
}

/// Issue #117: a name the server lists that is not UTF-8 shows, U+FFFD
/// where its bytes were, and is only to be seen: opening it says so and
/// stays put, and a command on it sends the server nothing.
#[gpui_kit::test]
async fn sftp_a_name_that_is_not_utf_8_is_listed_to_be_seen(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _workspace) = open_workspace_with_sftp(cx, provider.clone());
    open_test_explorer(cx, handle).await;
    let explorer_action = |command| {
        Box::new(ExplorerAction::new(ExplorerId(SFTP_TAB), command)) as Box<dyn gpui_kit::Action>
    };
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            explorer_action(ExplorerCommand::Navigate {
                remote: true,
                path: "/gbk".into(),
            }),
            cx,
        );
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .try_find("file:readme.txt")
            .is_some()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        for name in [GBK_FOLDER, GBK_FILE] {
            let row = ElementId::Name(format!("file:{name}").into());
            assert!(remote.try_find(row).is_some(), "{name}");
        }
        assert_eq!(remote.find("pane-status").label(), Some("3 个项目"));
    })
    .unwrap();

    // Opening the folder says why not, and the list stays where it is.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .click(ElementId::Name(format!("name:{GBK_FOLDER}").into()), cx);
        window.dispatch_action(explorer_action(ExplorerCommand::Open { remote: true }), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.notifications(cx).len(), 1);
        assert_eq!(window.find("remote-path").value(), Some("/gbk"));
    })
    .unwrap();
    // Deleting the file, asked and confirmed, fails without a request.
    press_on_row(cx, handle, "remote-pane", GBK_FILE, "f8");
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("ok", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.notifications(cx).len() == 2
    })
    .await;
    assert!(provider.operations.lock().unwrap().is_empty());
}

/// 显示隐藏文件 is a switch for each side on its own, saved like the size
/// format and off at first: a side's toolbar button and the key turn it on
/// and off, its icon and tooltip follow, and a hidden file leaves the
/// selection.
#[gpui_kit::test]
async fn sftp_hidden_files_show_and_hide_from_the_toolbar_and_key(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    use shellrs::explorer::ShowHiddenFiles;
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Navigate {
                    remote: true,
                    path: "/dotfiles".into(),
                },
            )),
            cx,
        );
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .try_find("file:notes.txt")
            .is_some()
    })
    .await;
    let saved = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .settings()
                .read(cx)
                .settings()
                .show_hidden
        })
    };
    let shown = |local, remote| ShowHiddenFiles { local, remote };
    // The button's label is what a click does.
    let button = |window: &mut gpui_kit::Window, pane: &'static str| {
        window
            .within((pane, SFTP_TAB))
            .find("hidden-files")
            .label()
            .map(str::to_string)
    };
    assert_eq!(saved(cx), shown(false, false), "left out until turned on");
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert!(remote.try_find("file:.bashrc").is_none());
        assert!(remote.try_find("file:.ssh").is_none());
        assert_eq!(
            remote.find("pane-status").label(),
            Some("1 个项目 · 隐藏 2 项")
        );
        assert_eq!(
            button(window, "remote-pane").as_deref(),
            Some("显示隐藏文件")
        );
        assert_eq!(
            button(window, "local-pane").as_deref(),
            Some("显示隐藏文件")
        );
        window
            .within(("remote-pane", SFTP_TAB))
            .click("hidden-files", cx);
    })
    .unwrap();
    cx.run_until_parked();
    // The other side keeps its own.
    assert_eq!(saved(cx), shown(false, true));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert!(remote.try_find("file:.bashrc").is_some());
        assert!(remote.try_find("file:.ssh").is_some());
        assert_eq!(remote.find("pane-status").label(), Some("3 个项目"));
        assert_eq!(
            button(window, "remote-pane").as_deref(),
            Some("不显示隐藏文件")
        );
        assert_eq!(
            button(window, "local-pane").as_deref(),
            Some("显示隐藏文件")
        );
    })
    .unwrap();

    // The key, from a list, switches that list's side.
    #[cfg(target_os = "macos")]
    let key = "cmd->";
    #[cfg(not(target_os = "macos"))]
    let key = "ctrl-alt-h";
    press_on_row(cx, handle, "local-pane", "目录", key);
    assert_eq!(saved(cx), shown(true, true));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            button(window, "local-pane").as_deref(),
            Some("不显示隐藏文件")
        );
    })
    .unwrap();
    // Leaving them out again takes the selected one with them.
    press_on_row(cx, handle, "remote-pane", ".bashrc", key);
    assert_eq!(saved(cx), shown(true, false));
    cx.update(|cx| assert!(pane_selection(&workspace, true, cx).is_empty()));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert!(remote.try_find("file:.bashrc").is_none());
        assert_eq!(
            remote.find("pane-status").label(),
            Some("1 个项目 · 隐藏 2 项")
        );
    })
    .unwrap();
    // The pane still knows them: a new name is checked against them.
    cx.update(|cx| {
        let explorer = workspace.read(cx).explorer(ExplorerId(SFTP_TAB)).unwrap();
        let names: Vec<_> = explorer
            .read(cx)
            .remote()
            .read(cx)
            .listed_entries(cx)
            .iter()
            .map(|entry| entry.name.to_string())
            .collect();
        assert!(names.contains(&".bashrc".to_string()));
    });
}

/// Click a toolbar button of the remote pane and wait for the path it lands on.
async fn click_remote_tool(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    button: &'static str,
    expected: &str,
) {
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.within(("remote-pane", SFTP_TAB)).click(button, cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some(expected)
    })
    .await;
}

#[gpui_kit::test]
async fn sftp_toolbar_goes_up_root_home_back_and_forward(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    use shellrs::host::BookmarkSide;
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert!(!enabled(&remote.find("back")));
        assert!(!enabled(&remote.find("home")), "already home");
        assert!(enabled(&remote.find("up")));
    })
    .unwrap();
    click_remote_tool(cx, handle, "up", "/home").await;
    click_remote_tool(cx, handle, "root", "/").await;
    click_remote_tool(cx, handle, "back", "/home").await;
    click_remote_tool(cx, handle, "back", "/home/tester").await;
    click_remote_tool(cx, handle, "forward", "/home").await;
    click_remote_tool(cx, handle, "home", "/home/tester").await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert!(!enabled(&remote.find("forward")), "a visit drops forward");
        assert!(enabled(&remote.find("back")));
    })
    .unwrap();
    // A failed load leaves both the path and the history alone.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Navigate {
                    remote: true,
                    path: "/denied".into(),
                },
            )),
            cx,
        );
    })
    .unwrap();
    // In red at the window's bottom left, where the connection shows.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("权限不足")
    })
    .await;
    cx.update(|cx| {
        let explorer = workspace
            .read(cx)
            .explorer(ExplorerId(SFTP_TAB))
            .unwrap()
            .read(cx);
        let remote = explorer.remote().read(cx);
        assert_eq!(remote.path(), "/home/tester");
        assert_eq!(remote.back_target().as_deref(), Some("/home"));
    });

    // Bookmarks belong to the host and the pane.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::AddBookmark {
                    remote: true,
                    path: None,
                },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        assert_eq!(
            store.bookmarks(HostId(DB_01), BookmarkSide::Remote),
            ["/home/tester"]
        );
        assert!(
            store
                .bookmarks(HostId(DB_01), BookmarkSide::Local)
                .is_empty()
        );
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::RemoveBookmark {
                    remote: true,
                    path: "/home/tester".into(),
                },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(
            workspace
                .read(cx)
                .store()
                .read(cx)
                .bookmarks(HostId(DB_01), BookmarkSide::Remote)
                .is_empty()
        )
    });
}

fn remote_pane_state<T>(
    workspace: &Entity<Workspace>,
    cx: &mut TestAppContext,
    read: impl FnOnce(&shellrs::explorer::FilePane) -> T,
) -> T {
    cx.update(|cx| {
        read(
            workspace
                .read(cx)
                .explorer(ExplorerId(SFTP_TAB))
                .unwrap()
                .read(cx)
                .remote()
                .read(cx),
        )
    })
}

#[gpui_kit::test]
async fn sftp_path_label_opens_ancestors_and_the_open_directory_dialog(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    // Focus events, which track the current pane, only reach an active window.
    cx.update_window(handle.into(), |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();

    // Every directory on the way is a part of the label and opens itself.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let mut remote = window.within(("remote-pane", SFTP_TAB));
        for part in ["path:/", "path:/home", "path:/home/tester"] {
            assert!(remote.find(part).visible(), "{part}");
        }
        // The parts read as one path: `/home/tester/`, no gaps.
        assert_eq!(
            remote.find("path:/").bounds().right(),
            remote.find("path:/home").bounds().left()
        );
        remote.click("path:/home", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/home")
    })
    .await;
    assert_eq!(
        remote_pane_state(&workspace, cx, |pane| pane.back_target()),
        Some("/home/tester".into())
    );

    // Clicking the current directory opens 打开目录 on it, selected, so
    // typing replaces it; Enter opens.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .click("path:/home", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("open-directory-path").value(), Some("/home"));
        assert!(
            window.try_find("open-directory-browse").is_none(),
            "no browsing the server with a local picker"
        );
        window.input("/etc", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/etc")
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("open-directory-path").is_none());
    })
    .unwrap();

    // Double-clicking beside the path opens it too; Escape changes nothing.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .double_click("path-parts", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("open-directory-path").value(), Some("/etc"));
        window.input("/var", cx);
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("open-directory-path").is_none());
        assert_eq!(window.find("remote-path").value(), Some("/etc"));
    })
    .unwrap();

    // WinSCP's 打开目录 key works from the list.
    #[cfg(target_os = "macos")]
    let open_directory = "cmd-o";
    #[cfg(not(target_os = "macos"))]
    let open_directory = "ctrl-o";
    press_on_row(cx, handle, "remote-pane", "目录", open_directory);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("open-directory-path").visible());
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();

    // 复制路径 from the label's menu; the pane used last is the current one.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::CopyPath { remote: true },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("/etc".into())
    );
    assert!(remote_pane_state(&workspace, cx, |pane| pane.is_current()));
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::FocusPane { remote: false },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    assert!(!remote_pane_state(&workspace, cx, |pane| pane.is_current()));
    cx.update(|cx| {
        let explorer = workspace.read(cx).explorer(ExplorerId(SFTP_TAB)).unwrap();
        assert!(explorer.read(cx).local().read(cx).is_current());
    });

    // 复制路径 from a row's menu: the selected rows' full paths, a line each.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("local-pane", SFTP_TAB))
            .click("name:文件 甲.txt", cx);
        modified_click(
            window,
            ("local-pane", SFTP_TAB),
            "name:目录",
            gpui_kit::Modifiers::secondary_key(cx),
            cx,
        );
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::CopySelectedPaths { remote: false },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("/local/tester/目录\n/local/tester/文件 甲.txt".into())
    );
    // 复制名称: their names alone, a line each (issue #198).
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::CopySelectedNames { remote: false },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("目录\n文件 甲.txt".into())
    );
}

#[gpui_kit::test]
async fn sftp_bookmark_dialog_adds_orders_removes_and_opens(cx: &mut TestAppContext) {
    use shellrs::host::BookmarkSide;
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let bookmarks = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .store()
                .read(cx)
                .bookmarks(HostId(DB_01), BookmarkSide::Remote)
                .to_vec()
        })
    };

    // The toolbar's bookmark button opens the dialog on the pane's directory.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .click("bookmarks", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("open-directory-path").value(),
            Some("/home/tester")
        );
        assert!(!enabled(&window.find("bookmark-remove")));
        window.click("bookmark-add", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(bookmarks(cx), ["/home/tester"]);

    // The bookmark naming the directory is the selected one; a typed
    // directory is bookmarked as the pane would open it.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("bookmark:/home/tester").selected(), Some(true));
        assert!(!enabled(&window.find("bookmark-add")), "already bookmarked");
        window.click("open-directory-path", cx);
        window.press("secondary-a", cx);
        window.input("/etc/", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("bookmark-add", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(bookmarks(cx), ["/home/tester", "/etc"]);

    // 上移 moves the selected one; clicking another picks it.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(!enabled(&window.find("bookmark-down")));
        window.click("bookmark-up", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(bookmarks(cx), ["/etc", "/home/tester"]);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("bookmark:/home/tester", cx);
    })
    .unwrap();
    cx.run_until_parked();

    // Delete in the list removes it and selects the neighbour.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("open-directory-path").value(),
            Some("/home/tester")
        );
        window.press("delete", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(bookmarks(cx), ["/etc"]);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("open-directory-path").value(), Some("/etc"));
        assert_eq!(window.find("bookmark:/etc").selected(), Some(true));
        // Double-clicking a bookmark opens it.
        window.double_click("bookmark:/etc", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/etc")
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("open-directory-path").is_none());
    })
    .unwrap();

    // Local directories can be picked with the system dialog.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("local-pane", SFTP_TAB))
            .click("bookmarks", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("open-directory-browse", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec!["/picked".into()])
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("open-directory-path").value(), Some("/picked"));
        window.click("open-directory-confirm", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("local-path").value() == Some("/picked")
    })
    .await;
}

#[gpui_kit::test]
async fn sftp_path_label_folds_the_middle_of_a_long_path(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let deep = "/home/tester/customer-projects/desktop-client/source-tree/user-interface/\
                file-browser/path-label/implementation";
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Navigate {
                    remote: true,
                    path: deep.into(),
                },
            )),
            cx,
        );
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some(deep)
    })
    .await;
    // The first frame measures the label; the next one folds to fit it.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.simulate_next_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let label = window.find("remote-path").bounds();
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert!(remote.find("path:/").visible(), "the root stays");
        assert!(
            remote
                .find(ElementId::Name(format!("path:{deep}").into()))
                .visible()
        );
        assert!(
            remote.try_find("path:/home").is_none(),
            "the middle folds into …"
        );
        let parts = remote.find("path-parts").bounds();
        assert!(parts.right() <= label.right());
        let last = remote
            .find(ElementId::Name(format!("path:{deep}").into()))
            .bounds();
        assert!(last.right() <= parts.right() + px(1.), "{last:?} {parts:?}");
    })
    .unwrap();
}

/// An SFTP tab has a terminal tab's buttons: 打开 SFTP opens another tab of
/// the host, and 重新连接 connects again, from a dropped connection or a
/// live one. Its connection, and why it dropped, show in red at the window's
/// bottom left, so the list is never pushed around.
/// A new SFTP tab splits its width half and half between the panes, with
/// every toolbar button of each showing and the two lists level.
#[gpui_kit::test]
async fn sftp_panes_open_half_and_half(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let local = window.find(("local-pane", SFTP_TAB)).bounds();
        let remote = window.find(("remote-pane", SFTP_TAB)).bounds();
        assert!(
            (local.size.width - remote.size.width).abs() <= px(1.),
            "{local:?} {remote:?}"
        );
        for (pane, transfer) in [("local-pane", "upload"), ("remote-pane", "download")] {
            let scope = window.within((pane, SFTP_TAB));
            for id in ["path-select", "forward", transfer, "new"] {
                assert!(scope.find(id).visible(), "{pane} {id}");
            }
        }
        let top = |pane: &'static str, window: &mut gpui_kit::Window| {
            window.within((pane, SFTP_TAB)).find("table").bounds().top()
        };
        assert_eq!(top("local-pane", window), top("remote-pane", window));
    })
    .unwrap();
}

/// Where the user drags the divider between the panes stays while another
/// tab is shown and this one comes back.
#[gpui_kit::test]
async fn sftp_panes_keep_their_split_across_tab_switches(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let local_width = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.find(("local-pane", SFTP_TAB)).bounds().size.width
        })
        .unwrap()
    };
    let opened = local_width(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let local = window.find(("local-pane", SFTP_TAB)).bounds();
        let divider = gpui_kit::point(local.right(), local.center().y);
        window.drag(divider, divider - gpui_kit::point(px(120.), px(0.)), cx);
    })
    .unwrap();
    cx.run_until_parked();
    let dragged = local_width(cx);
    assert!(dragged < opened - px(100.), "{opened:?} → {dragged:?}");

    // Another SFTP tab of the host comes to the front, then this one.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(OpenExplorer(HostId(DB_01))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("local-pane", SFTP_TAB)).is_none());
        window.click(("explorer-tab", SFTP_TAB), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(local_width(cx), dragged);
}

/// Disconnected, anything asked of the remote side says so in a dialog with
/// 重新连接, instead of doing nothing. 取消 leaves it as it is; local work
/// goes on without asking.
#[gpui_kit::test]
async fn sftp_remote_commands_while_disconnected_offer_to_reconnect(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _) = open_workspace_with_sftp(cx, provider.clone());
    open_test_explorer(cx, handle).await;
    let events = provider.events.lock().unwrap()[0].clone();
    events
        .send_blocking(SftpEvent::Disconnected("SFTP 连接中断，请重新连接".into()))
        .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("未连接 db-01：SFTP 连接中断，请重新连接")
    })
    .await;

    // A toolbar button still answers, with the dialog.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .click("refresh", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("ok").visible());
        window.click("cancel", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("ok").is_none());
        assert!(
            window
                .find("status-connection")
                .label()
                .is_some_and(|status| status.starts_with("未连接"))
        );
    })
    .unwrap();
    assert_eq!(*provider.reconnects.lock().unwrap(), 0);

    // Local work does not ask.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Refresh { remote: false },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("ok").is_none());
    })
    .unwrap();

    // A key or menu command asks too, and 重新连接 there reconnects.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Up { remote: true },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("ok", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 db-01")
    })
    .await;
    assert_eq!(*provider.reconnects.lock().unwrap(), 1);
}

/// Like a terminal tab, an SFTP tab shows its connection's round trip beside
/// its buttons, and only while it is connected.
#[gpui_kit::test]
async fn the_sftp_tab_bar_shows_the_connection_latency_while_connected(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _) = open_workspace_with_sftp(cx, provider.clone());
    open_test_explorer(cx, handle).await;
    let latency = ("sftp-latency", SFTP_TAB);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(latency).is_none(), "nothing measured yet");
    });

    let events = provider.events.lock().unwrap()[0].clone();
    for millis in [32, 180] {
        events
            .send_blocking(SftpEvent::Latency(Latency::Measured(
                Duration::from_millis(millis),
            )))
            .unwrap();
        let shown = format!("{millis} ms");
        cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
            window.render_frame(cx);
            window
                .try_find(latency)
                .is_some_and(|element| element.label() == Some(shown.as_str()))
        })
        .await;
    }

    events
        .send_blocking(SftpEvent::Disconnected("SFTP 连接中断，请重新连接".into()))
        .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find(latency).is_none()
    })
    .await;
}

/// An SFTP tab's menu copies the host's ID right after its address, as a
/// terminal tab's does.
#[gpui_kit::test]
async fn an_sftp_tabs_menu_copies_the_host_id_after_the_address(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let public_id = workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        store.host(HostId(DB_01)).unwrap().public_id.to_string()
    });
    in_frame(cx, handle, |window, cx| {
        window.right_click(("explorer-tab", SFTP_TAB), cx)
    });
    in_frame(cx, handle, |window, cx| {
        let mut popup = window.within("popup-menu");
        let labels: Vec<_> = (0..)
            .map_while(|item: usize| {
                popup
                    .try_find(item)
                    .map(|item| item.label().map(str::to_owned))
            })
            .collect();
        let ip = labels
            .iter()
            .position(|label| label.as_deref() == Some("复制 IP"))
            .expect("the menu copies the address");
        assert_eq!(labels[ip + 1].as_deref(), Some("复制 ID"));
        popup.click(ip + 1, cx);
    });
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some(public_id)
    );
}

#[gpui_kit::test]
async fn sftp_tab_reconnects_from_its_tab_menu_and_reports_at_the_bottom_left(
    cx: &mut TestAppContext,
) {
    use shellrs::app::{ExplorerAction, ExplorerCommand, OpenSftpFromExplorer};

    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider.clone());
    open_test_explorer(cx, handle).await;
    // What the tab menu's 重新连接 dispatches.
    let reconnect = || ExplorerAction::new(ExplorerId(SFTP_TAB), ExplorerCommand::Reconnect);
    let status_is = |expected: &'static str| {
        move |window: &mut gpui_kit::Window, cx: &mut App| {
            window.render_frame(cx);
            window.find("status-connection").label() == Some(expected) && {
                // Only a connection that is not up greys the mark.
                let state = mark_state(window, ("explorer-tab-os", SFTP_TAB));
                if expected.starts_with("已连接") {
                    state.is_none()
                } else {
                    state.as_deref() == Some("未连接")
                }
            }
        }
    };
    let table = cx
        .update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find("status-connection").label(),
                Some("已连接 db-01")
            );
            assert_eq!(mark_state(window, ("explorer-tab-os", SFTP_TAB)), None);
            window
                .within(("remote-pane", SFTP_TAB))
                .find("table")
                .bounds()
        })
        .unwrap();

    // Dropped: the reason goes to the window's status line.
    let events = provider.events.lock().unwrap()[0].clone();
    events
        .send_blocking(SftpEvent::Disconnected("连接已断开".into()))
        .unwrap();
    cx.wait_for(
        handle.into(),
        Duration::from_secs(2),
        status_is("未连接 db-01：连接已断开"),
    )
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let tab = window.within(("explorer-tab", SFTP_TAB));
        let mark = tab.find(("explorer-tab-os", SFTP_TAB)).bounds();
        let title = window.find(("explorer-tab", SFTP_TAB)).bounds();
        let close = window.find(("close-explorer", SFTP_TAB)).bounds();
        assert_eq!(mark.center().y, close.center().y);
        assert_eq!(mark.center().y, title.center().y);
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert_eq!(remote.find("table").bounds(), table);
        // Still there to click: it answers with the offer to reconnect.
        assert!(enabled(&remote.find("refresh")));
        assert_ne!(remote.find("pane-status").label(), Some("连接已断开"));
    })
    .unwrap();
    dispatch_from_workspace(cx, handle, reconnect());
    cx.wait_for(
        handle.into(),
        Duration::from_secs(2),
        status_is("已连接 db-01"),
    )
    .await;
    assert_eq!(*provider.reconnects.lock().unwrap(), 1);

    // Connected, it drops the connection and makes a new one.
    dispatch_from_workspace(cx, handle, reconnect());
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        *provider.reconnects.lock().unwrap() == 2
    })
    .await;
    cx.wait_for(
        handle.into(),
        Duration::from_secs(2),
        status_is("已连接 db-01"),
    )
    .await;

    // 打开 SFTP opens another tab of the same host.
    dispatch_from_workspace(cx, handle, OpenSftpFromExplorer(ExplorerId(SFTP_TAB)));
    cx.update(|cx| assert_eq!(workspace.read(cx).explorers_of(HostId(DB_01), cx).len(), 2));
}

/// The 目录列表 select's places, Windows drives among them, are read again
/// with each local listing: a drive plugged in shows up on the next refresh.
#[gpui_kit::test]
async fn local_places_are_read_again_with_each_listing(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    use shellrs::sftp::{DriveKind, Place};
    let local = FakeLocalDirectory::default();
    let system = (Place::Drive('C', DriveKind::Local), "/c".to_string());
    local
        .places
        .lock()
        .unwrap()
        .push((system.0, system.1.clone().into()));
    let (handle, workspace) =
        open_workspace_with_services(cx, Arc::new(FakeSftpProvider::default()), local.clone());
    open_test_explorer(cx, handle).await;
    let places = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let explorer = workspace.read(cx).explorer(ExplorerId(SFTP_TAB)).unwrap();
            explorer.read(cx).local().read(cx).places().to_vec()
        })
    };
    assert_eq!(places(cx), std::slice::from_ref(&system));

    let stick = (Place::Drive('E', DriveKind::Removable), "/e".to_string());
    local
        .places
        .lock()
        .unwrap()
        .push((stick.0, stick.1.clone().into()));
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Refresh { remote: false },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(places(cx), [system, stick]);
}

#[gpui_kit::test]
async fn sftp_file_commands_confirm_validate_and_send_one_operation(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    use shellrs::explorer::NewEntryKind;
    use shellrs::sftp::{OwnerEdit, PermissionEdit, RemoteOperation};
    let provider = Arc::new(FakeSftpProvider::default());
    let local = FakeLocalDirectory::default();
    let (handle, workspace) = open_workspace_with_services(cx, provider.clone(), local.clone());
    open_test_explorer(cx, handle).await;
    let path = |name: &str| RemotePath::new(format!("/home/tester/{name}")).unwrap();
    let last_operation = || provider.operations.lock().unwrap().last().cloned();
    // A pane takes no new file command until the last one answers.
    let idle = |cx: &App| {
        let explorer = workspace
            .read(cx)
            .explorer(ExplorerId(SFTP_TAB))
            .unwrap()
            .read(cx);
        !explorer.remote().read(cx).is_busy() && !explorer.local().read(cx).is_busy()
    };

    // 删除 asks first, naming the item; remote deletes are permanent.
    press_on_row(cx, handle, "remote-pane", "文件 甲.txt", "f8");
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("ok", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        last_operation().is_some() && idle(cx)
    })
    .await;
    assert_eq!(
        last_operation(),
        Some(RemoteOperation::Delete {
            paths: vec![path("文件 甲.txt")]
        })
    );

    // Local deletes go to the Trash through the injected provider.
    press_on_row(cx, handle, "local-pane", "文件 乙.txt", "delete");
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("ok", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        !local.calls.lock().unwrap().is_empty() && idle(cx)
    })
    .await;
    assert_eq!(
        local.calls.lock().unwrap()[0],
        r#"trash ["/local/tester/文件 乙.txt"]"#
    );

    // 重命名 checks the name against the listing before sending anything.
    press_on_row(cx, handle, "remote-pane", "文件 乙.txt", "f2");
    for (typed, error) in [
        (None, "名称未改变"),
        (Some("目录"), "已有名为「目录」的项目"),
        (Some(""), "名称不能为空"),
    ] {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            if let Some(typed) = typed {
                window.click("entry-name", cx);
                window.press("secondary-a", cx);
                window.press("backspace", cx);
                window.input(typed, cx);
            }
            window.click("commit", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            // Said in a notification, one at a time.
            assert_eq!(window.find("form-error").label(), Some(error));
            assert_eq!(window.notifications(cx).len(), 1);
        })
        .unwrap();
    }
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("entry-name", cx);
        window.press("secondary-a", cx);
        window.input("新名字.txt", cx);
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(last_operation(), Some(RemoteOperation::Rename { .. })) && idle(cx)
    })
    .await;
    assert_eq!(
        last_operation(),
        Some(RemoteOperation::Rename {
            from: path("文件 乙.txt"),
            to: path("新名字.txt")
        })
    );

    // 新建 › 文件夹… offers a default name. A closed dialog leaves no focus
    // for `dispatch_action`, so click into the list first.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .click("name:目录", cx);
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::New {
                    remote: true,
                    kind: NewEntryKind::Folder,
                },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("entry-name").value(), Some("新建文件夹"));
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(
            last_operation(),
            Some(RemoteOperation::CreateDirectory { .. })
        ) && idle(cx)
    })
    .await;
    assert_eq!(
        last_operation(),
        Some(RemoteOperation::CreateDirectory {
            path: path("新建文件夹")
        })
    );

    // 属性: the grid and the octal field agree, and only the changed bit goes out.
    press_on_row(cx, handle, "remote-pane", "文件 甲.txt", "f9");
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("perm-octal").value(), Some("644"));
        assert_eq!(window.find(("perm", 2usize)).checked(), Some(false));
        window.click(("perm", 2usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("perm-octal").value(), Some("744"));
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(
            last_operation(),
            Some(RemoteOperation::SetProperties { .. })
        ) && idle(cx)
    })
    .await;
    assert_eq!(
        last_operation(),
        Some(RemoteOperation::SetProperties {
            paths: vec![path("文件 甲.txt")],
            edit: PermissionEdit::new(0o100, 0),
            owner: OwnerEdit::default(),
            recursive: false,
            add_x_to_dirs: false,
        })
    );
}

/// Dragging from anywhere but a name draws a selection rectangle, as in
/// WinSCP without full row select: the rows it crosses are selected, and
/// nothing is dragged to the other pane.
#[gpui_kit::test]
async fn sftp_dragging_outside_the_names_selects_the_rows_crossed(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    // Remote rows: .., 目录, 链接目录, 文件 乙.txt, 文件 甲.txt.
    let sweep = |cx: &mut TestAppContext, from: &str, to: &str| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let pane = window.within(("remote-pane", SFTP_TAB));
            let from = pane
                .find(ElementId::Name(format!("size:{from}").into()))
                .bounds()
                .center();
            let to = pane
                .find(ElementId::Name(format!("size:{to}").into()))
                .bounds()
                .center();
            window.drag(from, to, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    sweep(cx, "文件 甲.txt", "链接目录");
    cx.update(|cx| {
        assert_eq!(
            pane_selection(&workspace, true, cx),
            ["链接目录", "文件 乙.txt", "文件 甲.txt"]
        );
        // GPUI tells every pane about the drag; the other one ignores it.
        assert!(pane_selection(&workspace, false, cx).is_empty());
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // No transfer was started, and the rectangle is gone with the button.
        assert!(window.try_find("download-confirm").is_none());
        assert!(
            window
                .within(("remote-pane", SFTP_TAB))
                .try_find("selection-rectangle")
                .is_none()
        );
    })
    .unwrap();

    // A new rectangle replaces the selection. The name cell right of the
    // name is empty space too.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let pane = window.within(("remote-pane", SFTP_TAB));
        let blank = |name: &str| {
            let cell = pane
                .find(ElementId::Name(format!("name-cell:{name}").into()))
                .bounds();
            gpui_kit::point(cell.right() - gpui_kit::px(8.), cell.center().y)
        };
        let (from, to) = (blank("目录"), blank("链接目录"));
        window.drag(from, to, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(pane_selection(&workspace, true, cx), ["目录", "链接目录"]));
}

/// A click on a column title sorts by the column, as one on its arrow does:
/// descending, ascending, then back to by name. The order outlives a
/// refresh, after which the next click carries on from it.
#[gpui_kit::test]
async fn sftp_clicking_a_column_title_sorts_by_it(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let pane = ("local-pane", SFTP_TAB);
    let names = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.update(|cx| {
            let explorer = workspace.read(cx).explorer(ExplorerId(SFTP_TAB)).unwrap();
            let entries = explorer.read(cx).local().read(cx).entries(cx);
            entries
                .into_iter()
                .map(|entry| entry.name.to_string())
                .collect::<Vec<_>>()
        })
    };
    let click_size = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.within(pane).click("column:size", cx);
        })
        .unwrap();
    };
    let by_name = ["..", "目录", "链接目录", "文件 乙.txt", "文件 甲.txt"];
    assert_eq!(names(cx), by_name);

    // Folders stay ahead of files whichever way.
    click_size(cx);
    let descending = ["..", "链接目录", "目录", "文件 乙.txt", "文件 甲.txt"];
    assert_eq!(names(cx), descending);
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Refresh { remote: false },
            )),
            cx,
        );
    })
    .unwrap();
    assert_eq!(names(cx), descending);

    click_size(cx);
    assert_eq!(
        names(cx),
        ["..", "目录", "链接目录", "文件 甲.txt", "文件 乙.txt"]
    );
    click_size(cx);
    assert_eq!(names(cx), by_name);
}

/// A column's title dragged past another moves the whole column there: its
/// title, its cells and the sort it carries. The order outlives a refresh,
/// which gives the table its columns again.
#[gpui_kit::test]
async fn sftp_dragging_a_column_title_moves_the_column(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let pane = ("local-pane", SFTP_TAB);
    let local = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.update(|cx| {
            let explorer = workspace.read(cx).explorer(ExplorerId(SFTP_TAB)).unwrap();
            explorer.read(cx).local().clone()
        })
    };
    let titles = |cx: &mut TestAppContext| {
        let local = local(cx);
        cx.update(|cx| local.read(cx).column_names(cx))
    };
    let names = |cx: &mut TestAppContext| {
        let local = local(cx);
        cx.update(|cx| {
            let entries = local.read(cx).entries(cx);
            entries
                .into_iter()
                .map(|entry| entry.name.to_string())
                .collect::<Vec<_>>()
        })
    };
    let click_size = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.within(pane).click("column:size", cx);
        })
        .unwrap();
    };
    assert_eq!(titles(cx), ["名称", "大小", "类型", "修改时间"]);
    // Sorted by 大小, largest first, before it moves.
    click_size(cx);
    let descending = ["..", "链接目录", "目录", "文件 乙.txt", "文件 甲.txt"];
    assert_eq!(names(cx), descending);

    // 大小's title, let go past the middle of 类型.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let size = window.within(pane).find(("col-header", 1usize)).bounds();
        let kind = window.within(pane).find(("col-header", 2usize)).bounds();
        let to = point(kind.right() - px(20.), kind.center().y);
        window.drag(size.center(), to, cx);
    })
    .unwrap();
    let moved = ["名称", "类型", "大小", "修改时间"];
    assert_eq!(titles(cx), moved);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let pane = window.within(pane);
        // The title and the cells are where the column now is.
        let column = pane.find(("col-header", 2usize)).bounds();
        let title = pane.find("column:size").bounds();
        let cell = pane.find("size:文件 甲.txt").bounds();
        assert!(column.contains(&title.center()), "{title:?} in {column:?}");
        assert!(
            column.left() <= cell.left() && cell.right() <= column.right(),
            "{cell:?} in {column:?}"
        );
        assert!(pane.find("column:type").bounds().right() <= column.left());
    })
    .unwrap();
    // The rows stay sorted by it.
    assert_eq!(names(cx), descending);

    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Refresh { remote: false },
            )),
            cx,
        );
    })
    .unwrap();
    assert_eq!(titles(cx), moved);
    assert_eq!(names(cx), descending);

    // The sort went with the column: the next click on 大小 carries on to
    // smallest first, rather than starting over.
    click_size(cx);
    assert_eq!(
        names(cx),
        ["..", "目录", "链接目录", "文件 甲.txt", "文件 乙.txt"]
    );

    // And leftwards: 修改时间's title, let go before the middle of 类型.
    // The pane is narrower than its columns, so the title is taken by its
    // left end, the part in view.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let modified = window.within(pane).find(("col-header", 3usize)).bounds();
        let kind = window.within(pane).find(("col-header", 1usize)).bounds();
        let from = point(modified.left() + px(20.), modified.center().y);
        let to = point(kind.left() + px(20.), kind.center().y);
        window.drag(from, to, cx);
    })
    .unwrap();
    assert_eq!(titles(cx), ["名称", "修改时间", "类型", "大小"]);
}

/// A column dragged wider stays so with the next listing, which gives the
/// table its columns again.
#[gpui_kit::test]
async fn sftp_column_widths_outlive_a_refresh(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseDownEvent, MouseUpEvent};
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let pane = ("local-pane", SFTP_TAB);
    let width = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window
                .within(pane)
                .find(("col-header", 1usize))
                .bounds()
                .size
                .width
        })
        .unwrap()
    };
    let before = width(cx);
    // Drag the boundary right of 大小 by 60 pixels.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let bounds = window.within(pane).find(("col-header", 1usize)).bounds();
        let start = point(bounds.right() - px(1.), bounds.center().y);
        let event = |x: f32| MouseMoveEvent {
            position: point(start.x + px(x), start.y),
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        };
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position: start,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        for x in [10., 30., 60.] {
            window.dispatch_event(event(x).to_platform_input(), cx);
            window.render_frame(cx);
        }
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position: point(start.x + px(60.), start.y),
                modifiers: Modifiers::default(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
    let dragged = width(cx);
    assert!(dragged > before + px(40.), "{before:?} -> {dragged:?}");

    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Refresh { remote: false },
            )),
            cx,
        );
    })
    .unwrap();
    assert_eq!(width(cx), dragged);
}

/// As in WinSCP without full row select, only the name cell is the item: a
/// click on the rest of a row, or below the rows, is a click on empty space
/// and clears the selection. A ⌘ click there, or a click on a column title,
/// leaves it alone.
#[gpui_kit::test]
async fn sftp_clicking_outside_the_names_clears_the_selection(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let pane = ("remote-pane", SFTP_TAB);
    let select_two = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.within(pane).click("name:文件 甲.txt", cx);
            modified_click(
                window,
                pane,
                "name:文件 乙.txt",
                gpui_kit::Modifiers::secondary_key(cx),
                cx,
            );
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(
                pane_selection(&workspace, true, cx),
                ["文件 乙.txt", "文件 甲.txt"]
            )
        });
    };
    let selection = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.update(|cx| pane_selection(&workspace, true, cx))
    };

    // The size of a selected row.
    select_two(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // The selection shows across the whole name cell: the column's
        // 240 px, and the row's height but for the row's 1 px bottom border.
        let name = window.within(pane).find("name-cell:文件 甲.txt").bounds();
        let row = window.within(pane).find("file:文件 甲.txt").bounds();
        assert_eq!(name.top(), row.top());
        assert_eq!(name.size.height, row.size.height - gpui_kit::px(1.));
        assert_eq!(name.size.width, gpui_kit::px(240.));
        window.within(pane).click("size:文件 甲.txt", cx);
    })
    .unwrap();
    assert!(selection(cx).is_empty());

    // The name cell is the item, right of the name too: a plain click
    // selects that row alone.
    select_two(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let cell = window.within(pane).find("name-cell:文件 甲.txt").bounds();
        let blank = gpui_kit::point(cell.right() - gpui_kit::px(8.), cell.center().y);
        click_at(window, blank, gpui_kit::Modifiers::default(), cx);
    })
    .unwrap();
    assert_eq!(selection(cx), ["文件 甲.txt"]);

    // A file drag let go over the name it began on is not a click: the
    // selection it carried stays.
    select_two(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let name = window.within(pane).find("name:文件 乙.txt").bounds();
        let to = gpui_kit::point(name.right() + gpui_kit::px(20.), name.center().y);
        window.drag(name.center(), to, cx);
    })
    .unwrap();
    assert_eq!(selection(cx), ["文件 乙.txt", "文件 甲.txt"]);

    // Below the last row.
    select_two(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // Halfway between the last row and the status bar under the list,
        // clear of the table's scrollbars.
        let last = window.within(pane).find("file:文件 甲.txt").bounds();
        let status = window.within(pane).find("pane-status").bounds();
        let below = gpui_kit::point(
            last.center().x,
            last.bottom() + (status.top() - last.bottom()) / 2.,
        );
        click_at(window, below, gpui_kit::Modifiers::default(), cx);
    })
    .unwrap();
    assert!(selection(cx).is_empty());

    // ⌘ held, or a column title: the selection stays.
    select_two(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        modified_click(
            window,
            pane,
            "size:链接目录",
            gpui_kit::Modifiers::secondary_key(cx),
            cx,
        );
        window.render_frame(cx);
        window.within(pane).click("column:size", cx);
    })
    .unwrap();
    assert_eq!(selection(cx), ["文件 乙.txt", "文件 甲.txt"]);
}

#[gpui_kit::test]
async fn the_sftp_tab_shows_the_host_mark_like_its_terminal_tabs(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let mark = ("explorer-tab-os", SFTP_TAB);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(mark).label(), Some("未探测到系统"));
    })
    .unwrap();
    // A terminal of the same host finds the system: the host list shows
    // it, the open SFTP tab keeps what it took.
    cx.update(|cx| {
        let store = workspace.read(cx).store().clone();
        store.update(cx, |store, cx| {
            store.set_host_os(HostId(DB_01), Some(HostOs::Ubuntu), cx)
        });
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(mark).label(), Some("未探测到系统"));
        assert_eq!(window.find(("host-os", DB_01)).label(), Some("Ubuntu"));
    })
    .unwrap();
}

#[gpui_kit::test]
async fn the_sftp_tab_can_be_renamed_and_follow_the_host_again(cx: &mut TestAppContext) {
    use shellrs::app::RenameExplorer;
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let tab = ("explorer-tab", SFTP_TAB);
    let default = cx.update(|cx| {
        let store = workspace.read(cx).store().read(cx);
        format!("{} · SFTP", store.host(HostId(DB_01)).unwrap().name)
    });

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(tab).label(), Some(default.as_str()));
        window.dispatch_action(Box::new(RenameExplorer(ExplorerId(SFTP_TAB))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("tab-name").value(), Some(default.as_str()));
        window.click("tab-name", cx);
        window.press("secondary-a", cx);
        window.input("生产库文件", cx);
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(tab).label(), Some("生产库文件"));
    })
    .unwrap();

    // Clearing the field returns the tab to its default title.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // A closed dialog leaves nothing focused.
        window.click("host-search", cx);
        window.dispatch_action(Box::new(RenameExplorer(ExplorerId(SFTP_TAB))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("tab-name").value(), Some("生产库文件"));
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
        assert_eq!(window.find(tab).label(), Some(default.as_str()));
    })
    .unwrap();
}

#[gpui_kit::test]
async fn sftp_clicking_empty_list_space_makes_that_pane_current_at_once(cx: &mut TestAppContext) {
    use gpui_kit::{MouseDownEvent, MouseUpEvent};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    // Focus events only reach an active window.
    cx.update_window(handle.into(), |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("remote-path").selected(), Some(true));
        assert_eq!(window.find("local-path").selected(), Some(false));
        // Below the last row of the local list: only the table takes focus.
        let table = window
            .within(("local-pane", SFTP_TAB))
            .find("table")
            .bounds();
        let position = point(table.center().x, table.bottom() - px(8.));
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers: Default::default(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    // No render of our own: only the frames the click asked for.
    cx.update_window(handle.into(), |_, window, _| {
        assert_eq!(window.find("local-path").selected(), Some(true));
        assert_eq!(window.find("remote-path").selected(), Some(false));
    })
    .unwrap();
}

#[gpui_kit::test]
async fn opening_sftp_again_opens_another_tab_of_its_own(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let second = ExplorerId(SFTP_TAB + 1);
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(OpenExplorer(HostId(DB_01))), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find(("remote-pane", second.0))
            .is_some_and(|pane| pane.visible())
            && window.find("remote-path").value() == Some("/home/tester")
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("explorer-tab", SFTP_TAB)).visible());
        assert!(window.find(("explorer-tab", second.0)).visible());
        // Each tab browses on its own.
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                second,
                ExplorerCommand::Navigate {
                    remote: true,
                    path: "/etc".into(),
                },
            )),
            cx,
        );
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/etc")
    })
    .await;
    let paths = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .explorers_of(HostId(DB_01), cx)
                .iter()
                .map(|panel| panel.read(cx).remote().read(cx).path())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(paths(cx), ["/home/tester", "/etc"]);

    // Closing one keeps the other, and the host stays connected.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("close-explorer", second.0), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(paths(cx), ["/home/tester"]);
    cx.update(|cx| assert!(workspace.read(cx).has_connection(HostId(DB_01), cx)));
}

#[gpui_kit::test]
async fn sftp_connecting_shows_under_the_list_without_moving_it(cx: &mut TestAppContext) {
    let (release, hold) = mpsc::channel();
    let provider = Arc::new(FakeSftpProvider {
        hold_connection: Arc::new(Mutex::new(Some(hold))),
        ..Default::default()
    });
    let (handle, _) = open_workspace_with_sftp(cx, provider);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(OpenExplorer(HostId(DB_01))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    let table = cx
        .update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let remote = window.within(("remote-pane", SFTP_TAB));
            assert_eq!(remote.find("pane-status").label(), Some("正在连接 SFTP…"));
            remote.find("table").bounds()
        })
        .unwrap();
    release.send(()).unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/home/tester")
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert_eq!(remote.find("table").bounds(), table);
        assert_ne!(remote.find("pane-status").label(), Some("正在连接 SFTP…"));
    })
    .unwrap();
}

/// Issue #212: what the server says before the login, Tailscale's sign-in
/// link, shows under 正在连接 SFTP… until the connection is up.
#[gpui_kit::test]
async fn the_servers_banner_shows_while_sftp_connects(cx: &mut TestAppContext) {
    let (release, hold) = mpsc::channel();
    let provider = Arc::new(FakeSftpProvider {
        hold_connection: Arc::new(Mutex::new(Some(hold))),
        ..Default::default()
    });
    let (handle, _) = open_workspace_with_sftp(cx, provider.clone());
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(OpenExplorer(HostId(DB_01))), cx)
    });
    let banner = |jump_host: Option<&str>, text: &str| {
        SftpEvent::Log(shellrs::connection::LogEntry {
            at: std::time::SystemTime::now(),
            jump_host: jump_host.map(str::to_string),
            event: shellrs::connection::LogEvent::Banner(text.into()),
        })
    };
    let events = provider.events.lock().unwrap()[0].clone();
    events
        .send_blocking(banner(Some("bastion"), "Authorized users only."))
        .unwrap();
    events
        .send_blocking(banner(
            None,
            "# To authenticate, visit: https://login.tailscale.com/a/1",
        ))
        .unwrap();
    // The tab reads its events on a timer.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .try_find("connection-banner")
            .is_some()
    })
    .await;
    in_frame(cx, handle, |window, _| {
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert_eq!(
            remote.find("list-placeholder").label(),
            Some("正在连接 SFTP…")
        );
        assert_eq!(
            remote.find("connection-banner").label(),
            Some(
                "Authorized users only.\n\n# To authenticate, visit: https://login.tailscale.com/a/1"
            )
        );
    });
    release.send(()).unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/home/tester")
    })
    .await;
    in_frame(cx, handle, |window, _| {
        let remote = window.within(("remote-pane", SFTP_TAB));
        assert!(remote.try_find("connection-banner").is_none());
    });
    // 连接日志 keeps what was said, at which host.
    dispatch_from_workspace(
        cx,
        handle,
        ShowConnectionLog(CenterTab::Explorer(ExplorerId(SFTP_TAB))),
    );
    let log: Vec<String> = cx
        .update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let text = window.find("connection-log").label().unwrap().to_owned();
            text.lines()
                .map(|line| line.get(14..).unwrap_or("").to_owned())
                .collect()
        })
        .unwrap();
    assert_eq!(
        log,
        [
            "[跳板 bastion] 服务器的横幅消息：",
            "    Authorized users only.",
            "服务器的横幅消息：",
            "    # To authenticate, visit: https://login.tailscale.com/a/1",
            "SFTP 已连接",
        ]
    );
}

/// Until a directory has been read the list does not claim to be empty: it
/// says it is connecting, then reading, as a slow network makes it wait.
/// A directory read with nothing in it lists only `..`.
#[gpui_kit::test]
async fn sftp_list_says_what_it_waits_for_before_saying_empty(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let (release, hold) = mpsc::channel();
    let provider = Arc::new(FakeSftpProvider {
        hold_connection: Arc::new(Mutex::new(Some(hold))),
        slow_home: true,
        ..Default::default()
    });
    let (handle, _) = open_workspace_with_sftp(cx, provider);
    let placeholder_is = |expected: &'static str| {
        move |window: &mut gpui_kit::Window, cx: &mut App| {
            window.render_frame(cx);
            window
                .within(("remote-pane", SFTP_TAB))
                .try_find("list-placeholder")
                .is_some_and(|placeholder| placeholder.label() == Some(expected))
        }
    };
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(OpenExplorer(HostId(DB_01))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        assert!(placeholder_is("正在连接 SFTP…")(window, cx));
    })
    .unwrap();

    // Connected; the home directory takes its time.
    release.send(()).unwrap();
    cx.wait_for(
        handle.into(),
        Duration::from_secs(2),
        placeholder_is("正在读取目录…"),
    )
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Navigate {
                    remote: true,
                    path: "/empty".into(),
                },
            )),
            cx,
        );
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        let remote = window.within(("remote-pane", SFTP_TAB));
        remote.try_find("file:..").is_some() && remote.try_find("list-placeholder").is_none()
    })
    .await;
}

#[gpui_kit::test]
async fn sftp_reading_a_directory_never_moves_the_list(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let list = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window
                .within(("remote-pane", SFTP_TAB))
                .find("file:目录")
                .bounds()
        })
        .unwrap()
    };
    let before = list(cx);
    // `/slow` never answers, so the load stays in flight.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Navigate {
                    remote: true,
                    path: "/slow".into(),
                },
            )),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(list(cx), before);
    assert!(!remote_pane_state(&workspace, cx, |pane| pane.is_loading_slowly()));
    // A slow load says so in the status line under the list.
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(remote_pane_state(&workspace, cx, |pane| pane.is_loading_slowly()));
    assert_eq!(list(cx), before);
}

#[gpui_kit::test]
async fn sftp_discards_stale_directory_replies(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider.clone());
    open_test_explorer(cx, handle).await;
    for path in ["/slow", "/fresh"] {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.dispatch_action(
                Box::new(ExplorerAction::new(
                    ExplorerId(SFTP_TAB),
                    ExplorerCommand::Navigate {
                        remote: true,
                        path: path.into(),
                    },
                )),
                cx,
            );
        })
        .unwrap();
        cx.run_until_parked();
    }
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        workspace
            .read(cx)
            .explorer(ExplorerId(SFTP_TAB))
            .unwrap()
            .read(cx)
            .remote()
            .read(cx)
            .path()
            == "/fresh"
    })
    .await;
    provider.events.lock().unwrap()[0]
        .send_blocking(SftpEvent::Listed {
            request_id: 2,
            result: Ok(fake_listing("/slow")),
        })
        .unwrap();
    // Follow with an ordinary command and wait for its reply to ensure both events were consumed.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(ExplorerAction::new(
                ExplorerId(SFTP_TAB),
                ExplorerCommand::Refresh { remote: true },
            )),
            cx,
        );
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/fresh")
    })
    .await;
    cx.update(|cx| {
        assert_eq!(
            workspace
                .read(cx)
                .explorer(ExplorerId(SFTP_TAB))
                .unwrap()
                .read(cx)
                .remote()
                .read(cx)
                .path(),
            "/fresh"
        )
    });
}

#[gpui_kit::test]
async fn sftp_controls_fit_small_window_in_light_dark_and_zoom(cx: &mut TestAppContext) {
    use gpui_kit::component::{Theme, ThemeMode};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, _) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        for zoom in [12., 20.] {
            cx.update_window(handle.into(), |_, window, cx| {
                Theme::change(mode, Some(window), cx);
                Theme::global_mut(cx).font_size = px(zoom);
                window.resize(size(px(960.), px(600.)));
                window.render_frame(cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(handle.into(), |_, window, cx| {
                window.render_frame(cx);
                // Toolbars stay one line high: the lists start level.
                let mut top = |pane: &'static str| {
                    window.within((pane, SFTP_TAB)).find("table").bounds().top()
                };
                let (local, remote) = (top("local-pane"), top("remote-pane"));
                assert_eq!(local, remote, "zoom {zoom}");
                for (pane, transfer) in [("local-pane", "upload"), ("remote-pane", "download")] {
                    let bounds = window.find((pane, SFTP_TAB)).bounds();
                    let scope = window.within((pane, SFTP_TAB));
                    assert!(scope.find("path-select").visible(), "{pane} at zoom {zoom}");
                    for id in [
                        "path-select",
                        "bookmarks",
                        "up",
                        "root",
                        "home",
                        "refresh",
                        "back",
                        "forward",
                        transfer,
                        "delete",
                        "rename",
                        "properties",
                        "new",
                    ] {
                        // Shown whole, or not at all when the pane is too
                        // narrow for it.
                        let button = scope.find(id);
                        if !button.visible() {
                            continue;
                        }
                        let button = button.bounds();
                        assert!(
                            button.left() >= bounds.left()
                                && button.right() <= bounds.right()
                                && button.top() >= bounds.top(),
                            "{pane} {id} at zoom {zoom}"
                        );
                    }
                }
                assert!(window.find("remote-path").visible());
            })
            .unwrap();
        }
    }
}

/// The SFTP tab's 查找文件 window, once open.
fn find_window(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Option<AnyWindowHandle> {
    cx.update(|cx| {
        workspace
            .read(cx)
            .explorer(ExplorerId(SFTP_TAB))
            .and_then(|explorer| explorer.read(cx).find_window())
    })
}

/// Open 查找文件 from the remote toolbar, and search `folder` for `mask`.
fn find(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    workspace: &Entity<Workspace>,
    mask: &str,
    folder: &str,
) -> AnyWindowHandle {
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .click("find-files", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let find = find_window(workspace, cx).expect("查找文件 opened");
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.input(mask, cx);
        window.click("find-folder", cx);
        window.press("secondary-a", cx);
        window.input(folder, cx);
        window.press("enter", cx);
    })
    .unwrap();
    find
}

#[gpui_kit::test]
async fn find_files_searches_below_a_remote_folder_in_a_window_of_its_own(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::with_files(&[
        ("/srv/new-api/docker-compose.yml", b"services: {}"),
        ("/srv/web/docker-compose.yml", b"services: {}\n"),
        ("/srv/web/README.md", b"# web"),
        ("/srv/locked/docker-compose.yml", b""),
    ]));
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    cx.update_window(handle.into(), |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();

    // The remote toolbar's 查找文件 opens a window on the remote folder; a
    // search needs a name.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window
            .within(("remote-pane", SFTP_TAB))
            .click("find-files", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let find = find_window(&workspace, cx).expect("查找文件 opened");
    assert_ne!(find, AnyWindowHandle::from(handle));
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("find-folder").value(), Some("/home/tester"));
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("form-error").label(),
            Some("请输入要查找的文件名")
        );
        // The whole name finds it, under the folder typed.
        window.input("docker-compose.yml", cx);
        window.click("find-folder", cx);
        window.press("secondary-a", cx);
        window.input("/srv", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.wait_for(find, Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find("find-status")
            .is_some_and(|status| status.label() == Some("找到 2 个"))
    })
    .await;
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("found:/srv/new-api/docker-compose.yml")
                .is_some()
        );
        assert!(window.try_find("found:/srv/web/README.md").is_none());
        // The folder that could not be read is skipped, and counted.
        assert_eq!(
            window.find("find-unreadable").label(),
            Some("1 个文件夹无法读取")
        );
        window.click("found:/srv/web/docker-compose.yml", cx);
        window.click("find-reveal", cx);
    })
    .unwrap();

    // 定位: the remote pane shows the result's folder, the result selected,
    // and the window stays open behind.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/srv/web")
    })
    .await;
    cx.update(|cx| assert_eq!(pane_selection(&workspace, true, cx), ["docker-compose.yml"]));
    assert_eq!(find_window(&workspace, cx), Some(find));
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click("find-copy", cx);
        // A double-click goes to a result too.
        window.double_click("found:/srv/new-api/docker-compose.yml", cx);
    })
    .unwrap();
    cx.update(|cx| {
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("/srv/new-api/docker-compose.yml\n/srv/web/docker-compose.yml".into())
        )
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/srv/new-api")
    })
    .await;

    // ⌘F in the remote list brings it forward on the folder shown now, the
    // results as they were; Escape closes it.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("secondary-f", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(find_window(&workspace, cx), Some(find));
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("find-folder").value(), Some("/srv/new-api"));
        assert_eq!(window.find("find-status").label(), Some("找到 2 个"));
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(find_window(&workspace, cx), None);
}

#[gpui_kit::test]
async fn a_result_of_find_files_downloads_and_the_window_closes_with_its_tab(
    cx: &mut TestAppContext,
) {
    let provider = Arc::new(FakeSftpProvider::with_files(&[(
        "/srv/app/app.log",
        b"started",
    )]));
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let find = find(cx, handle, &workspace, "*.log", "/srv");
    cx.wait_for(find, Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("found:/srv/app/app.log").is_some()
    })
    .await;
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click("found:/srv/app/app.log", cx);
        window.click("find-download", cx);
    })
    .unwrap();
    cx.run_until_parked();
    // The usual question, in the main window.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("download-confirm").is_some());
        window.close_dialog(cx);
        window.dispatch_action(Box::new(CloseExplorer(ExplorerId(SFTP_TAB))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        cx.update_window(find, |_, _, _| ()).is_err(),
        "the window closed with its tab"
    );
}

#[gpui_kit::test]
async fn find_files_results_sort_select_several_and_delete(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::with_files(&[
        ("/srv/a/app.log", b"12345"),
        ("/srv/b/app.log", b"1"),
        ("/srv/c/big.log", b"1234567890"),
    ]));
    let (handle, workspace) = open_workspace_with_sftp(cx, provider.clone());
    open_test_explorer(cx, handle).await;
    let find = find(cx, handle, &workspace, "*.log", "/srv");
    cx.wait_for(find, Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find("find-status")
            .is_some_and(|status| status.label() == Some("找到 3 个"))
    })
    .await;
    let (a, b, c) = ("/srv/a/app.log", "/srv/b/app.log", "/srv/c/big.log");
    let row = |path: &str| ElementId::Name(format!("found:{path}").into());
    // The results from the top down.
    let order = |cx: &mut TestAppContext| {
        cx.update_window(find, |_, window, cx| {
            window.render_frame(cx);
            let mut paths: Vec<&str> = [a, b, c]
                .into_iter()
                .filter(|path| window.try_find(row(path)).is_some())
                .collect();
            paths.sort_by(|x, y| {
                let top = |path: &str| window.find(row(path)).bounds().origin.y;
                top(x).partial_cmp(&top(y)).unwrap()
            });
            paths
        })
        .unwrap()
    };
    let selected = |cx: &mut TestAppContext| {
        cx.update_window(find, |_, window, cx| {
            window.render_frame(cx);
            [a, b, c]
                .into_iter()
                .filter(|path| window.find(row(path)).selected() == Some(true))
                .collect::<Vec<_>>()
        })
        .unwrap()
    };
    let click_size = |cx: &mut TestAppContext| {
        cx.update_window(find, |_, window, cx| {
            window.render_frame(cx);
            window.click("column:size", cx);
        })
        .unwrap();
        cx.run_until_parked();
    };

    // By folder, until a title is clicked: descending, ascending, back.
    assert_eq!(order(cx), [a, b, c]);
    click_size(cx);
    assert_eq!(order(cx), [c, a, b]);
    click_size(cx);
    assert_eq!(order(cx), [b, a, c]);
    click_size(cx);
    assert_eq!(order(cx), [a, b, c]);

    // A click selects one, ⌘ adds, Shift extends; ↓ and ⌘A as in the lists.
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click(row(a), cx);
        let position = window.find(row(c)).bounds().center();
        click_at(window, position, gpui_kit::Modifiers::secondary_key(cx), cx);
    })
    .unwrap();
    assert_eq!(selected(cx), [a, c]);
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        let position = window.find(row(b)).bounds().center();
        click_at(window, position, gpui_kit::Modifiers::shift(), cx);
    })
    .unwrap();
    assert_eq!(selected(cx), [b, c]);
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click(row(a), cx);
        window.press("down", cx);
    })
    .unwrap();
    assert_eq!(selected(cx), [b]);
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.press("secondary-a", cx);
    })
    .unwrap();
    assert_eq!(selected(cx), [a, b, c]);

    // 下载… takes them all.
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click("find-download", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("download-confirm").is_some());
        window.close_dialog(cx);
    })
    .unwrap();

    // 删除 asks in this window, then the deleted results leave the list.
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click(row(a), cx);
        let position = window.find(row(b)).bounds().center();
        click_at(window, position, gpui_kit::Modifiers::secondary_key(cx), cx);
        window.press("delete", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("ok").visible());
        window.click("ok", cx);
    })
    .unwrap();
    cx.wait_for(find, Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find(row(a)).is_none()
    })
    .await;
    assert_eq!(order(cx), [c]);
    assert_eq!(
        provider.operations.lock().unwrap().last(),
        Some(&shellrs::sftp::RemoteOperation::Delete {
            paths: vec![RemotePath::new(a).unwrap(), RemotePath::new(b).unwrap()],
        })
    );
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("find-status").label(), Some("找到 1 个"));
    })
    .unwrap();
}

/// The results take the pointer as the main window's lists do: the name
/// cell is the result, a click elsewhere clears the selection, and a drag
/// from there selects the rows it crosses.
#[gpui_kit::test]
async fn find_files_results_select_by_name_and_by_rectangle(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::with_files(&[
        ("/srv/a/app.log", b"12345"),
        ("/srv/b/app.log", b"1"),
        ("/srv/c/big.log", b"1234567890"),
    ]));
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let find = find(cx, handle, &workspace, "*.log", "/srv");
    cx.wait_for(find, Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find("find-status")
            .is_some_and(|status| status.label() == Some("找到 3 个"))
    })
    .await;
    let (a, b, c) = ("/srv/a/app.log", "/srv/b/app.log", "/srv/c/big.log");
    let id = |kind: &str, path: &str| ElementId::Name(format!("{kind}:{path}").into());
    let selected = |cx: &mut TestAppContext| {
        cx.update_window(find, |_, window, cx| {
            window.render_frame(cx);
            [a, b, c]
                .into_iter()
                .filter(|path| window.find(id("found", path)).selected() == Some(true))
                .collect::<Vec<_>>()
        })
        .unwrap()
    };

    // The name selects; the size beside it is empty space, which clears.
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click(id("found", a), cx);
    })
    .unwrap();
    assert_eq!(selected(cx), [a]);
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click(id("found-size", b), cx);
    })
    .unwrap();
    assert!(selected(cx).is_empty());

    // A drag from empty space selects the rows it crosses, and the
    // rectangle goes with the button.
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        let from = window.find(id("found-size", c)).bounds().center();
        let to = window.find(id("found-size", b)).bounds().center();
        window.drag(from, to, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(selected(cx), [b, c]);
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("selection-rectangle").is_none());
    })
    .unwrap();

    // The context menu's commands are this window's: 复制结果, and 定位
    // once a single result is selected.
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(shellrs::app::CopyFindResults), cx);
    })
    .unwrap();
    cx.update(|cx| {
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some(format!("{a}\n{b}\n{c}"))
        )
    });
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.click(id("found", c), cx);
        window.dispatch_action(
            Box::new(ExplorerShortcut(ExplorerCommand::Open { remote: true })),
            cx,
        );
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/srv/c")
    })
    .await;
}

/// The words of the open menu's items, top to bottom; none while no menu
/// is open.
fn menu_items(window: &mut gpui_kit::Window) -> Vec<String> {
    if window.try_find("popup-menu").is_none() {
        return Vec::new();
    }
    let popup = window.within("popup-menu");
    (0..40_usize)
        .filter_map(|ix| popup.try_find(ix)?.label().map(str::to_string))
        .collect()
}

fn right_click_at(
    window: &mut gpui_kit::Window,
    at: gpui_kit::Point<gpui_kit::Pixels>,
    cx: &mut App,
) {
    button_click_at(
        window,
        at,
        MouseButton::Right,
        gpui_kit::Modifiers::default(),
        cx,
    );
}

/// A right-click anywhere in a list opens its menu (issue #154): the
/// table's own, empty menu used to take the right-click, and focus with
/// it, so that 设置 and the tabs' buttons stopped answering. A menu with
/// nothing in it hands focus back.
#[gpui_kit::test]
async fn sftp_right_clicks_open_the_lists_menu(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let pane = ("remote-pane", SFTP_TAB);
    let dismiss = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, cx| window.press("escape", cx));
        in_frame(cx, handle, |window, _| {
            assert!(menu_items(window).is_empty())
        });
    };

    // A file: its menu, for it alone.
    in_frame(cx, handle, |window, cx| {
        window.within(pane).right_click("name:文件 乙.txt", cx)
    });
    in_frame(cx, handle, |window, _| {
        assert!(menu_items(window).contains(&"编辑".to_string()));
    });
    cx.update(|cx| assert_eq!(pane_selection(&workspace, true, cx), ["文件 乙.txt"]));
    dismiss(cx);

    // Empty space below the rows: the folder's menu, and no selection.
    in_frame(cx, handle, |window, cx| {
        let last = window.within(pane).find("file:文件 甲.txt").bounds();
        let status = window.within(pane).find("pane-status").bounds();
        let below = point(
            last.center().x,
            last.bottom() + (status.top() - last.bottom()) / 2.,
        );
        right_click_at(window, below, cx);
    });
    in_frame(cx, handle, |window, _| {
        assert!(menu_items(window).contains(&"刷新".to_string()));
    });
    cx.update(|cx| assert!(pane_selection(&workspace, true, cx).is_empty()));
    dismiss(cx);

    // 大小's title: the size formats.
    in_frame(cx, handle, |window, cx| {
        window.within(pane).right_click("column:size", cx)
    });
    in_frame(cx, handle, |window, _| {
        assert!(!menu_items(window).is_empty())
    });
    dismiss(cx);

    // 名称's has nothing to offer: no menu, and the buttons still answer.
    in_frame(cx, handle, |window, cx| {
        window.within(pane).right_click("column:name", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert!(menu_items(window).is_empty());
        window.click("open-settings", cx);
    });
    in_frame(cx, handle, |window, _| {
        assert!(window.find("settings").visible())
    });
}

/// 查找文件's results have the same menu over their table.
#[gpui_kit::test]
async fn find_files_results_open_their_menu_on_a_right_click(cx: &mut TestAppContext) {
    let provider = Arc::new(FakeSftpProvider::with_files(&[(
        "/srv/app/app.log",
        b"started",
    )]));
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let find = find(cx, handle, &workspace, "*.log", "/srv");
    cx.wait_for(find, Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("found:/srv/app/app.log").is_some()
    })
    .await;
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        window.right_click("found:/srv/app/app.log", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(find, |_, window, cx| {
        window.render_frame(cx);
        assert!(menu_items(window).contains(&"定位".to_string()));
    })
    .unwrap();
}

/// Scroll 设置 › SFTP down to 文件列表, its last group, below the window's
/// fold.
fn scroll_to_file_list(cx: &mut TestAppContext, handle: WindowHandle<Root>) {
    in_frame(cx, handle, |window, cx| {
        let position = window.find("local-folder").bounds().center();
        window.dispatch_event(
            gpui_kit::ScrollEvent {
                position,
                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-600.))),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                source: gpui_kit::ScrollSource::Pointer,
            }
            .to_platform_input(),
            cx,
        );
    });
}

/// 设置 › SFTP › 左右分栏顺序 (issue #61): local on the left by default; the
/// other choice swaps the panes of an open tab at once, each keeping the
/// width the divider gave it.
#[gpui_kit::test]
async fn sftp_panes_swap_sides_when_remote_left_is_chosen(cx: &mut TestAppContext) {
    use shellrs::explorer::SftpPaneLayout;
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;

    let panes = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            let local = window.find(("local-pane", SFTP_TAB)).bounds();
            let remote = window.find(("remote-pane", SFTP_TAB)).bounds();
            (local, remote)
        })
    };
    let (local, remote) = panes(cx);
    assert!(local.left() < remote.left(), "{local:?} {remote:?}");

    // The local pane made narrower than half.
    in_frame(cx, handle, |window, cx| {
        let divider = gpui_kit::point(local.right(), local.center().y);
        window.drag(divider, divider - gpui_kit::point(px(120.), px(0.)), cx);
    });
    cx.run_until_parked();
    let narrow = panes(cx).0.size.width;
    assert!(narrow < local.size.width - px(100.), "{narrow:?}");
    let keeps_its_width = |width: gpui_kit::Pixels| (width - narrow).abs() <= px(2.);

    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    let choose = |cx: &mut TestAppContext, layout: SftpPaneLayout| {
        cx.update(|cx| {
            settings.update(cx, |settings, cx| {
                settings.update(|settings| settings.sftp_pane_layout = layout, cx)
            })
        });
        cx.run_until_parked();
    };

    choose(cx, SftpPaneLayout::RemoteLeft);
    let (local, remote) = panes(cx);
    assert!(remote.left() < local.left(), "{local:?} {remote:?}");
    assert!(keeps_its_width(local.size.width), "{local:?}");

    choose(cx, SftpPaneLayout::LocalLeft);
    let (local, remote) = panes(cx);
    assert!(local.left() < remote.left(), "{local:?} {remote:?}");
    assert!(keeps_its_width(local.size.width), "{local:?}");

    // First in 文件列表, ahead of the icons and their preview.
    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-2", cx)
    });
    scroll_to_file_list(cx, handle);
    in_frame(cx, handle, |window, _| {
        let pane_layout = dropdown_value(
            window
                .within("settings")
                .within("group-4")
                .within("item-0")
                .find("btn")
                .label(),
        );
        assert_eq!(pane_layout.as_deref(), Some("本地在左，远程在右"));
    });
}

async fn wait_for_paths(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    local: &'static str,
    remote: &'static str,
) {
    cx.wait_for(handle.into(), Duration::from_secs(2), move |window, cx| {
        window.render_frame(cx);
        window.find("local-path").value() == Some(local)
            && window.find("remote-path").value() == Some(remote)
    })
    .await;
}

/// A dialog asks, its 确定 showing.
async fn wait_for_question(cx: &mut TestAppContext, handle: WindowHandle<Root>) {
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("ok").is_some_and(|ok| ok.visible())
    })
    .await;
}

/// 同步浏览 (issue #61), after WinSCP's synchronized browsing: the other
/// pane makes the same move into, up or back; a jump elsewhere is the
/// pane's alone, and 主目录 sends both home. The switch is the host's.
#[gpui_kit::test]
async fn sftp_sync_browsing_makes_the_same_move_on_the_other_side(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    let provider = Arc::new(FakeSftpProvider::default());
    let (handle, workspace) = open_workspace_with_sftp(cx, provider);
    open_test_explorer(cx, handle).await;
    let command = |cx: &mut TestAppContext, command: ExplorerCommand| {
        in_frame(cx, handle, |window, cx| {
            window.dispatch_action(
                Box::new(ExplorerAction::new(ExplorerId(SFTP_TAB), command)),
                cx,
            )
        });
        cx.run_until_parked();
    };
    let paths = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            (
                window.find("local-path").value().map(str::to_string),
                window.find("remote-path").value().map(str::to_string),
            )
        })
    };
    let at = |local: &str, remote: &str| (Some(local.to_string()), Some(remote.to_string()));
    let host_on = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .store()
                .read(cx)
                .host(HostId(DB_01))
                .unwrap()
                .sync_browsing
        })
    };
    assert!(!host_on(cx));

    // Off: one pane moves alone.
    in_frame(cx, handle, |window, cx| {
        window
            .within(("remote-pane", SFTP_TAB))
            .double_click("name:目录", cx)
    });
    wait_for_paths(cx, handle, "/local/tester", "/home/tester/目录").await;
    command(cx, ExplorerCommand::Up { remote: true });
    wait_for_paths(cx, handle, "/local/tester", "/home/tester").await;

    // The switch on the local side's toolbar turns it on for both.
    in_frame(cx, handle, |window, cx| {
        window
            .within(("local-pane", SFTP_TAB))
            .click("sync-browsing", cx)
    });
    cx.run_until_parked();
    assert!(host_on(cx));

    // Into a folder on one side, into the same one on the other.
    in_frame(cx, handle, |window, cx| {
        window
            .within(("remote-pane", SFTP_TAB))
            .double_click("name:目录", cx)
    });
    wait_for_paths(cx, handle, "/local/tester/目录", "/home/tester/目录").await;
    // Up from the other side.
    command(cx, ExplorerCommand::Up { remote: false });
    wait_for_paths(cx, handle, "/local/tester", "/home/tester").await;
    // Back is a move too.
    command(cx, ExplorerCommand::Back { remote: true });
    wait_for_paths(cx, handle, "/local/tester/目录", "/home/tester/目录").await;

    // A jump to a folder elsewhere, as to a bookmark, is the pane's alone,
    // even one beside this.
    command(
        cx,
        ExplorerCommand::Navigate {
            remote: true,
            path: "/home/other".into(),
        },
    );
    wait_for_paths(cx, handle, "/local/tester/目录", "/home/other").await;
    // 主目录 sends both home.
    command(cx, ExplorerCommand::Home { remote: false });
    wait_for_paths(cx, handle, "/local/tester", "/home/tester").await;

    // The host's next SFTP tab starts with it on.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(OpenExplorer(HostId(DB_01))), cx)
    });
    cx.run_until_parked();
    let second = cx.update(|cx| {
        workspace
            .read(cx)
            .explorer(ExplorerId(SFTP_TAB + 1))
            .map(|explorer| explorer.read(cx).sync_browsing())
    });
    assert_eq!(second, Some(true));
    in_frame(cx, handle, |window, cx| {
        window.click(("explorer-tab", SFTP_TAB), cx)
    });
    cx.run_until_parked();

    // Off again from the tab's menu: the other pane stays.
    command(cx, ExplorerCommand::SyncBrowsing { on: false });
    assert!(!host_on(cx));
    in_frame(cx, handle, |window, cx| {
        window
            .within(("remote-pane", SFTP_TAB))
            .double_click("name:目录", cx)
    });
    wait_for_paths(cx, handle, "/local/tester", "/home/tester/目录").await;
    assert_eq!(paths(cx), at("/local/tester", "/home/tester/目录"));
}

/// The other side has no folder to follow into: 同步浏览 asks to make it,
/// as WinSCP does, or stops; where it cannot go up as far, it stops and
/// says so.
#[gpui_kit::test]
async fn sftp_sync_browsing_offers_to_make_the_missing_folder(cx: &mut TestAppContext) {
    use shellrs::app::{ExplorerAction, ExplorerCommand};
    use shellrs::sftp::RemoteOperation;
    let provider = Arc::new(FakeSftpProvider::default());
    let local = FakeLocalDirectory::default();
    let (handle, workspace) = open_workspace_with_services(cx, provider.clone(), local.clone());
    open_test_explorer(cx, handle).await;
    let command = |cx: &mut TestAppContext, command: ExplorerCommand| {
        in_frame(cx, handle, |window, cx| {
            window.dispatch_action(
                Box::new(ExplorerAction::new(ExplorerId(SFTP_TAB), command)),
                cx,
            )
        });
        cx.run_until_parked();
    };
    let on = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .explorer(ExplorerId(SFTP_TAB))
                .unwrap()
                .read(cx)
                .sync_browsing()
        })
    };
    command(cx, ExplorerCommand::SyncBrowsing { on: true });

    // Not on the server: 创建 makes it, with any missing above it, and
    // the remote pane goes in.
    provider
        .missing
        .lock()
        .unwrap()
        .insert("/home/tester/目录".into());
    in_frame(cx, handle, |window, cx| {
        window
            .within(("local-pane", SFTP_TAB))
            .double_click("name:目录", cx)
    });
    wait_for_question(cx, handle).await;
    in_frame(cx, handle, |window, cx| window.click("ok", cx));
    wait_for_paths(cx, handle, "/local/tester/目录", "/home/tester/目录").await;
    assert!(provider.operations.lock().unwrap().iter().any(|operation| {
        matches!(operation, RemoteOperation::CreateDirectories { path }
            if path.as_str() == "/home/tester/目录")
    }));
    assert!(on(cx));

    // Not on this computer either, the next folder down: 关闭同步浏览
    // leaves the local pane where it is.
    local
        .missing
        .lock()
        .unwrap()
        .insert("/local/tester/目录/目录".into());
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("ok").is_none()
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        window
            .within(("remote-pane", SFTP_TAB))
            .double_click("name:目录", cx)
    });
    wait_for_question(cx, handle).await;
    in_frame(cx, handle, |window, cx| window.click("cancel", cx));
    cx.run_until_parked();
    assert!(!on(cx));
    assert!(
        !local
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| call.starts_with("mkdir -p"))
    );

    // Up further than the other side's root: it stops by itself.
    command(cx, ExplorerCommand::SyncBrowsing { on: true });
    command(
        cx,
        ExplorerCommand::Navigate {
            remote: true,
            path: "/srv/a/b/c".into(),
        },
    );
    command(cx, ExplorerCommand::Root { remote: true });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("remote-path").value() == Some("/")
    })
    .await;
    cx.run_until_parked();
    assert!(!on(cx));
}

/// An SFTP server of old algorithms only (issue #4): a login that does not
/// offer them fails as the SSH engine fails, saying so first.
#[derive(Default)]
struct OldSftpServer {
    offered: Mutex<Vec<bool>>,
}

impl SftpTransportProvider for OldSftpServer {
    fn create(&self, login: &HostLogin, _: SftpRoute) -> Box<dyn SftpTransport> {
        self.offered.lock().unwrap().push(login.legacy_algorithms);
        Box::new(OldSftpLogin(login.legacy_algorithms))
    }
}

struct OldSftpLogin(bool);

impl SftpTransport for OldSftpLogin {
    fn run(
        self: Box<Self>,
        commands: async_channel::Receiver<SftpCommand>,
        events: async_channel::Sender<SftpEvent>,
    ) -> anyhow::Result<()> {
        if self.0 {
            events.send_blocking(SftpEvent::Connected {
                home: RemotePath::new("/root")?,
            })?;
        } else {
            events.send_blocking(SftpEvent::NeedsLegacyAlgorithms)?;
            events.send_blocking(SftpEvent::Disconnected(
                "服务器只支持旧的加密算法 aes128-cbc".into(),
            ))?;
        }
        while commands.recv_blocking().is_ok() {}
        Ok(())
    }
}

#[gpui_kit::test]
async fn an_sftp_tab_of_old_algorithms_opens_again_once_they_are_allowed(cx: &mut TestAppContext) {
    let server = Arc::new(OldSftpServer::default());
    let (handle, workspace) =
        open_workspace_with_services(cx, server.clone(), FakeLocalDirectory::default());
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(OpenExplorer(HostId(DB_01))), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(
            Box::new(AllowLegacyAlgorithmsInExplorer(ExplorerId(SFTP_TAB))),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.find("status-connection").label() == Some("已连接 db-01")
            && window.notifications(cx).is_empty()
    })
    .await;
    // A new tab in its place, the host allowing them from now on.
    assert_eq!(*server.offered.lock().unwrap(), [false, true]);
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.explorer(ExplorerId(SFTP_TAB)).is_none());
        assert!(workspace.explorer(ExplorerId(SFTP_TAB + 1)).is_some());
        let store = workspace.store().read(cx);
        assert!(store.host(HostId(DB_01)).unwrap().legacy_algorithms);
    });
}
