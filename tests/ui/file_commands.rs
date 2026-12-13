//! The file lists' commands of issue #198: a folder in a terminal (a new one
//! from an SFTP tab, the one beside 文件), symbolic links, 移动到…, and the
//! owner and group in 属性.

use crate::support::*;
use shellrs::app::{ExplorerAction, ExplorerCommand};
use shellrs::sftp::{OwnerEdit, PermissionEdit, RemoteOperation};

struct Fixture {
    handle: WindowHandle<Root>,
    workspace: Entity<Workspace>,
    terminals: Arc<FakeTerminalFactory>,
    locals: Arc<FakeTerminalFactory>,
    local_launches: Arc<FixedLocalTerminalTransportProvider>,
    sftp: Arc<FakeSftpProvider>,
}

/// The seeded hosts, web-01 and staging-api with a terminal each, on fakes
/// the test can look into.
fn open(cx: &mut TestAppContext, sftp: FakeSftpProvider) -> Fixture {
    init_app(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let terminals = Arc::new(FakeTerminalFactory::default());
    let locals = Arc::new(FakeTerminalFactory::default());
    let local_launches = Arc::new(FixedLocalTerminalTransportProvider::new(locals.clone()));
    let sftp = Arc::new(sftp);
    let mut workspace = None;
    let handle = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
        let view = cx.new(|cx| {
            Workspace::new_with_services(
                cx.new(|_| HostStore::seed()),
                cx.new(|_| settings_store()),
                Arc::new(FixedRemoteTerminalTransportProvider::new(terminals.clone())),
                fake_telnet_terminals(),
                fake_serial_terminals(),
                local_launches.clone(),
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
    Fixture {
        handle,
        workspace: workspace.unwrap(),
        terminals,
        locals,
        local_launches,
        sftp,
    }
}

/// web-01's SFTP tab, the first explorer, listing its home.
async fn open_tab(cx: &mut TestAppContext, fixture: &Fixture) {
    in_frame(cx, fixture.handle, |window, cx| {
        window.dispatch_action(Box::new(OpenExplorer(HostId(WEB_01))), cx)
    });
    wait_for_path(cx, fixture, SFTP_TAB, "/home/tester").await;
}

async fn wait_for_path(cx: &mut TestAppContext, fixture: &Fixture, explorer: u64, path: &str) {
    cx.wait_for(
        fixture.handle.into(),
        Duration::from_secs(2),
        |window, cx| {
            window.render_frame(cx);
            window
                .within(("remote-pane", explorer))
                .try_find("remote-path")
                .is_some_and(|label| label.value() == Some(path))
        },
    )
    .await;
}

/// Through the workspace's focus, as the app's menus and dialogs send.
fn send(cx: &mut TestAppContext, fixture: &Fixture, explorer: u64, command: ExplorerCommand) {
    use gpui_kit::Focusable as _;
    let workspace = fixture.workspace.clone();
    in_frame(cx, fixture.handle, move |window, cx| {
        let focus = workspace.read(cx).focus_handle(cx);
        let action = ExplorerAction::new(ExplorerId(explorer), command);
        focus.dispatch_action(&action, window, cx)
    });
    cx.run_until_parked();
}

fn click_row(cx: &mut TestAppContext, fixture: &Fixture, pane: (&'static str, u64), row: &str) {
    let row = ElementId::Name(format!("name:{row}").into());
    in_frame(cx, fixture.handle, |window, cx| {
        window.within(pane).click(row, cx)
    });
}

/// The labels of the menu open now.
fn menu_has(cx: &mut TestAppContext, fixture: &Fixture, label: &str) -> bool {
    in_frame(cx, fixture.handle, |window, _| {
        !window
            .within("popup-menu")
            .find_all_by_label(label)
            .is_empty()
    })
}

fn close_menu(cx: &mut TestAppContext, fixture: &Fixture) {
    in_frame(cx, fixture.handle, |window, cx| window.press("escape", cx));
}

/// 在新终端中打开 on an SFTP tab: a new terminal of the tab's host, whose
/// shell goes to the folder once it is up, as 复制会话 restores one; the
/// local side opens this computer's terminal there.
#[gpui_kit::test]
async fn an_sftp_tab_opens_folders_in_new_terminals(cx: &mut TestAppContext) {
    let fixture = open(cx, FakeSftpProvider::default());
    open_tab(cx, &fixture).await;
    // Offered on a folder's row and on the list's blank space, by that
    // name; 插入路径 is 文件's.
    in_frame(cx, fixture.handle, |window, cx| {
        window
            .within(("remote-pane", SFTP_TAB))
            .right_click("name:目录", cx)
    });
    assert!(menu_has(cx, &fixture, "在新终端中打开"));
    assert!(!menu_has(cx, &fixture, "插入路径"));
    close_menu(cx, &fixture);

    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::OpenInTerminal {
            remote: true,
            path: "/srv/it's here".into(),
        },
    );
    let terminal = RemoteTerminalId(FIRST_NEW_TERMINAL);
    let command = "cd -- '/srv/it'\\''s here'\r";
    cx.wait_for(fixture.handle.into(), Duration::from_secs(5), |_, cx| {
        fixture
            .workspace
            .read(cx)
            .remote_terminal(terminal)
            .is_some()
            && remote_lifecycle(&fixture.workspace, terminal, cx) == TerminalLifecycle::Running
            && fixture
                .terminals
                .writes_by_run
                .lock()
                .unwrap()
                .iter()
                .any(|(run, bytes)| *run == 3 && bytes == command.as_bytes())
    })
    .await;
    cx.update(|cx| {
        let panel = fixture
            .workspace
            .read(cx)
            .remote_terminal(terminal)
            .unwrap();
        assert_eq!(panel.read(cx).host_id(), HostId(WEB_01));
    });

    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::OpenInTerminal {
            remote: false,
            path: "/local/tester/目录".into(),
        },
    );
    let launches = fixture.local_launches.launches();
    assert_eq!(
        launches.last().and_then(|launch| launch.directory.clone()),
        Some("/local/tester/目录".into())
    );
}

/// 文件 beside a remote terminal types into it: `cd` to a folder, run, and
/// paths where the cursor is, each one word to the shell; not while a
/// full-screen program has the keys.
#[gpui_kit::test]
async fn files_types_folders_and_paths_into_its_terminal(cx: &mut TestAppContext) {
    const FILES: u64 = 1;
    let fixture = open(cx, FakeSftpProvider::default());
    in_frame(cx, fixture.handle, |window, cx| {
        window.activate_window();
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx);
    });
    in_frame(cx, fixture.handle, |window, cx| {
        if window
            .try_find(("remote-pane", FILES))
            .is_none_or(|pane| !pane.visible())
        {
            window.click("tool-files", cx);
        }
    });
    wait_for_path(cx, &fixture, FILES, "/home/tester").await;
    in_frame(cx, fixture.handle, |window, cx| {
        window
            .within(("remote-pane", FILES))
            .right_click("name:目录", cx)
    });
    assert!(menu_has(cx, &fixture, "在终端中打开"));
    assert!(menu_has(cx, &fixture, "插入路径"));
    assert!(!menu_has(cx, &fixture, "在新终端中打开"));
    close_menu(cx, &fixture);

    send(
        cx,
        &fixture,
        FILES,
        ExplorerCommand::OpenInTerminal {
            remote: true,
            path: "/srv/a b".into(),
        },
    );
    send(
        cx,
        &fixture,
        FILES,
        ExplorerCommand::InsertPaths {
            remote: true,
            paths: vec!["/srv/a b".into(), "/srv/c".into()],
        },
    );
    cx.wait_for(fixture.handle.into(), Duration::from_secs(2), |_, _| {
        let written = fixture.terminals.written_text();
        written.contains("cd -- '/srv/a b'\r") && written.contains(r"/srv/a\ b /srv/c ")
    })
    .await;
    assert!(
        !fixture.terminals.written_text().contains(r"/srv/c \r"),
        "a path is not run"
    );

    // A full-screen program: nothing typed, and the reason said.
    cx.update(|cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("\x1b[?1049h".into()));
        let terminal = fixture
            .workspace
            .read(cx)
            .remote_terminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))
            .unwrap()
            .read(cx)
            .terminal()
            .clone();
        terminal.update(cx, |terminal, cx| terminal.paste_clipboard(cx));
    });
    cx.run_until_parked();
    send(
        cx,
        &fixture,
        FILES,
        ExplorerCommand::OpenInTerminal {
            remote: true,
            path: "/srv/later".into(),
        },
    );
    assert!(!fixture.terminals.written_text().contains("/srv/later"));
    in_frame(cx, fixture.handle, |window, cx| {
        assert_eq!(window.notifications(cx).len(), 1);
    });
}

/// A local terminal's 文件 inserts paths into its terminal and opens no
/// folder there: its shell may be cmd or PowerShell.
#[gpui_kit::test]
async fn local_files_inserts_paths_into_its_terminal(cx: &mut TestAppContext) {
    let fixture = open(cx, FakeSftpProvider::default());
    in_frame(cx, fixture.handle, |window, cx| {
        window.activate_window();
        window.dispatch_action(Box::new(NewLocalTerminal), cx);
    });
    cx.wait_for(fixture.handle.into(), Duration::from_secs(2), |_, cx| {
        fixture
            .workspace
            .read(cx)
            .local_terminal(LocalTerminalId(1))
            .is_some_and(|panel| {
                panel.read(cx).status(cx).lifecycle() == &TerminalLifecycle::Running
            })
    })
    .await;
    in_frame(cx, fixture.handle, |window, cx| {
        window.click("tool-files", cx)
    });
    let explorer = cx.update(|cx| {
        fixture
            .workspace
            .read(cx)
            .local_file_sidebar(LocalTerminalId(1))
            .map(|panel| panel.read(cx).id().0)
            .expect("文件 is shown")
    });
    send(
        cx,
        &fixture,
        explorer,
        ExplorerCommand::InsertPaths {
            remote: false,
            paths: vec!["/tmp/plain-name".into()],
        },
    );
    cx.wait_for(fixture.handle.into(), Duration::from_secs(2), |_, _| {
        fixture.locals.written_text().contains("/tmp/plain-name ")
    })
    .await;
    send(
        cx,
        &fixture,
        explorer,
        ExplorerCommand::OpenInTerminal {
            remote: false,
            path: "/tmp".into(),
        },
    );
    assert!(!fixture.locals.written_text().contains("cd "));
    assert_eq!(fixture.local_launches.launches().len(), 1);
}

/// 转到链接目标 goes into the folder a link points to, or to the folder of
/// the file it points to with the file selected; 新建 › 符号链接… names a
/// link and where it points, the selected item to start with.
#[gpui_kit::test]
async fn links_are_followed_and_made(cx: &mut TestAppContext) {
    let fixture = open(
        cx,
        FakeSftpProvider::with_files(&[
            ("/srv/真实/说明.txt", b"x"),
            ("/srv/真实/其他.txt", b"y"),
            ("/srv/真实目录/a.txt", b"a"),
        ]),
    );
    open_tab(cx, &fixture).await;
    let pane = ("remote-pane", SFTP_TAB);
    let to_links = |cx: &mut TestAppContext| {
        send(
            cx,
            &fixture,
            SFTP_TAB,
            ExplorerCommand::Navigate {
                remote: true,
                path: "/links".into(),
            },
        )
    };
    to_links(cx);
    wait_for_path(cx, &fixture, SFTP_TAB, "/links").await;
    // Only a link whose target is there offers it.
    in_frame(cx, fixture.handle, |window, cx| {
        window.within(pane).right_click("name:断开", cx)
    });
    assert!(!menu_has(cx, &fixture, "转到链接目标"));
    close_menu(cx, &fixture);
    in_frame(cx, fixture.handle, |window, cx| {
        window.within(pane).right_click("name:到文件", cx)
    });
    assert!(menu_has(cx, &fixture, "转到链接目标"));
    close_menu(cx, &fixture);

    click_row(cx, &fixture, pane, "到文件");
    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::GoToLinkTarget { remote: true },
    );
    wait_for_path(cx, &fixture, SFTP_TAB, "/srv/真实").await;
    cx.update(|cx| assert_eq!(pane_selection(&fixture.workspace, true, cx), ["说明.txt"]));

    to_links(cx);
    wait_for_path(cx, &fixture, SFTP_TAB, "/links").await;
    click_row(cx, &fixture, pane, "到目录");
    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::GoToLinkTarget { remote: true },
    );
    wait_for_path(cx, &fixture, SFTP_TAB, "/srv/真实目录").await;

    // A new link, to the selected file to start with.
    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::Navigate {
            remote: true,
            path: "/srv/真实".into(),
        },
    );
    wait_for_path(cx, &fixture, SFTP_TAB, "/srv/真实").await;
    click_row(cx, &fixture, pane, "其他.txt");
    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::NewLink { remote: true },
    );
    in_frame(cx, fixture.handle, |window, _| {
        assert_eq!(
            window.find("link-target").value(),
            Some("/srv/真实/其他.txt")
        );
        assert!(window.find("link-name").value().is_none_or(str::is_empty));
    });
    for (name, error) in [
        ("", "名称不能为空"),
        ("说明.txt", "已有名为「说明.txt」的项目"),
    ] {
        in_frame(cx, fixture.handle, |window, cx| {
            window.click("link-name", cx);
            window.press("secondary-a", cx);
            window.press("backspace", cx);
            if !name.is_empty() {
                window.input(name, cx);
            }
            window.click("commit", cx);
        });
        in_frame(cx, fixture.handle, |window, _| {
            assert_eq!(window.find("form-error").label(), Some(error));
        });
    }
    in_frame(cx, fixture.handle, |window, cx| {
        window.click("link-name", cx);
        window.press("secondary-a", cx);
        window.input("最新", cx);
        window.click("link-target", cx);
        window.press("secondary-a", cx);
        window.input("其他.txt", cx);
        window.click("commit", cx);
    });
    cx.wait_for(fixture.handle.into(), Duration::from_secs(2), |_, _| {
        !fixture.sftp.operations.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(
        fixture.sftp.operations.lock().unwrap().last(),
        Some(&RemoteOperation::CreateSymlink {
            path: RemotePath::new("/srv/真实/最新").unwrap(),
            target: "其他.txt".into(),
        })
    );
}

/// 移动到… moves the selection into the folder typed, the current one to
/// start with; not into its own folder, nor into a folder it moves.
#[gpui_kit::test]
async fn move_to_moves_the_selection_into_another_folder(cx: &mut TestAppContext) {
    let fixture = open(cx, FakeSftpProvider::default());
    open_tab(cx, &fixture).await;
    let pane = ("remote-pane", SFTP_TAB);
    click_row(cx, &fixture, pane, "文件 甲.txt");
    in_frame(cx, fixture.handle, |window, cx| {
        modified_click(
            window,
            pane,
            "name:目录",
            gpui_kit::Modifiers::secondary_key(cx),
            cx,
        )
    });
    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::MoveTo { remote: true },
    );
    in_frame(cx, fixture.handle, |window, _| {
        assert_eq!(window.find("move-target").value(), Some("/home/tester"));
    });
    for (typed, error) in [
        (None, "已经在这个文件夹里"),
        (Some("~/目录/子"), "不能把「目录」移动到它自己里面"),
        (Some(""), "目标文件夹不能为空"),
    ] {
        in_frame(cx, fixture.handle, |window, cx| {
            if let Some(typed) = typed {
                window.click("move-target", cx);
                window.press("secondary-a", cx);
                window.press("backspace", cx);
                window.input(typed, cx);
            }
            window.click("commit", cx);
        });
        in_frame(cx, fixture.handle, |window, _| {
            assert_eq!(window.find("form-error").label(), Some(error));
        });
    }
    assert!(fixture.sftp.operations.lock().unwrap().is_empty());
    in_frame(cx, fixture.handle, |window, cx| {
        window.click("move-target", cx);
        window.input("../shared/", cx);
        window.click("commit", cx);
    });
    cx.wait_for(fixture.handle.into(), Duration::from_secs(2), |_, _| {
        !fixture.sftp.operations.lock().unwrap().is_empty()
    })
    .await;
    let path = |path: &str| RemotePath::new(path).unwrap();
    assert_eq!(
        fixture.sftp.operations.lock().unwrap().last(),
        Some(&RemoteOperation::Move {
            paths: vec![path("/home/tester/目录"), path("/home/tester/文件 甲.txt")],
            into: path("/home/tester/../shared"),
        })
    );
}

/// Type `text` in place of what the field holds.
fn retype(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App, field: &'static str, text: &str) {
    window.click(field, cx);
    window.press("secondary-a", cx);
    window.press("backspace", cx);
    window.input(text, cx);
}

/// 属性 on the remote side changes the owner and group by name or number, a
/// name only as this folder shows it with its number; a change through the
/// subfolders is confirmed first.
#[gpui_kit::test]
async fn properties_change_owners_by_name_or_number(cx: &mut TestAppContext) {
    let fixture = open(cx, FakeSftpProvider::default());
    open_tab(cx, &fixture).await;
    click_row(cx, &fixture, ("remote-pane", SFTP_TAB), "目录");
    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::Properties { remote: true },
    );
    in_frame(cx, fixture.handle, |window, cx| {
        assert_eq!(window.find("owner-input").value(), Some("root"));
        assert_eq!(window.find("group-input").value(), Some("wheel"));
        retype(window, cx, "owner-input", "nginx");
        window.click("commit", cx);
    });
    in_frame(cx, fixture.handle, |window, _| {
        assert_eq!(
            window.find("form-error").label(),
            Some("「nginx」没有出现在这个文件夹里，查不到它的 ID。请填写数字 ID。")
        );
    });
    // The menu offers the names listed here.
    in_frame(cx, fixture.handle, |window, cx| {
        window.click("owner-menu", cx)
    });
    assert!(menu_has(cx, &fixture, "www-data") && menu_has(cx, &fixture, "root"));
    // Escape closes the menu and leaves the dialog.
    close_menu(cx, &fixture);
    in_frame(cx, fixture.handle, |window, _| {
        assert!(window.try_find("popup-menu").is_none());
        assert!(window.try_find("commit").is_some());
    });
    in_frame(cx, fixture.handle, |window, cx| {
        retype(window, cx, "owner-input", "www-data");
        retype(window, cx, "group-input", "1000");
        window.click("perm-recursive", cx);
    });
    in_frame(cx, fixture.handle, |window, cx| window.click("commit", cx));
    cx.wait_for(
        fixture.handle.into(),
        Duration::from_secs(2),
        |window, cx| {
            window.render_frame(cx);
            window.try_find("commit").is_none() && window.try_find("ok").is_some()
        },
    )
    .await;
    assert!(
        fixture.sftp.operations.lock().unwrap().is_empty(),
        "nothing goes before the confirmation"
    );
    in_frame(cx, fixture.handle, |window, cx| window.click("ok", cx));
    cx.wait_for(fixture.handle.into(), Duration::from_secs(2), |_, _| {
        !fixture.sftp.operations.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(
        fixture.sftp.operations.lock().unwrap().last(),
        Some(&RemoteOperation::SetProperties {
            paths: vec![RemotePath::new("/home/tester/目录").unwrap()],
            edit: PermissionEdit::new(0, 0),
            owner: OwnerEdit::new(Some(33), Some(1000)),
            recursive: true,
            add_x_to_dirs: true,
        })
    );

    // A file's group alone goes without asking; the owner stays per item.
    let workspace = fixture.workspace.clone();
    cx.wait_for(
        fixture.handle.into(),
        Duration::from_secs(2),
        |window, cx| {
            window.render_frame(cx);
            let explorer = workspace
                .read(cx)
                .explorer(ExplorerId(SFTP_TAB))
                .unwrap()
                .read(cx);
            window.try_find("ok").is_none() && !explorer.remote().read(cx).is_busy()
        },
    )
    .await;
    click_row(cx, &fixture, ("remote-pane", SFTP_TAB), "文件 乙.txt");
    send(
        cx,
        &fixture,
        SFTP_TAB,
        ExplorerCommand::Properties { remote: true },
    );
    cx.wait_for(
        fixture.handle.into(),
        Duration::from_secs(2),
        |window, cx| {
            window.render_frame(cx);
            window
                .try_find("group-input")
                .is_some_and(|input| input.value() == Some("www-data"))
        },
    )
    .await;
    in_frame(cx, fixture.handle, |window, cx| {
        retype(window, cx, "group-input", "wheel");
        window.click("commit", cx);
    });
    cx.wait_for(fixture.handle.into(), Duration::from_secs(2), |_, _| {
        fixture.sftp.operations.lock().unwrap().len() == 2
    })
    .await;
    assert_eq!(
        fixture.sftp.operations.lock().unwrap().last(),
        Some(&RemoteOperation::SetProperties {
            paths: vec![RemotePath::new("/home/tester/文件 乙.txt").unwrap()],
            edit: PermissionEdit::new(0, 0),
            owner: OwnerEdit::new(None, Some(0)),
            recursive: false,
            add_x_to_dirs: false,
        })
    );
}
