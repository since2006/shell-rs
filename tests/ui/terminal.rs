//! Terminals: local terminals, keys and input, selection, find, clearing,
//! the font and the size, links, the mouse for programs and their copies.

use std::path::PathBuf;

use crate::support::*;
use gpui_kit::test::ClickOptions;
use shellrs::app::{
    CenterTab, CopyTerminal, DuplicateTerminal, PasteTerminal, RecordTerminal, RenameLocalTerminal,
    RestartLocalTerminal, SelectAllTerminal, Shortcut, ShowConnectionLog, StopRecordingTerminal,
};
use shellrs::terminal::{ClickAction, InstalledShell};

fn open_workspace_with_factory(
    cx: &mut TestAppContext,
    factory: Arc<FakeTerminalFactory>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    open_workspace_with_local_terminals(
        cx,
        Arc::new(FixedLocalTerminalTransportProvider::new(factory)),
        size(px(1280.), px(800.)),
    )
}

/// With `local` asked for each local terminal's start.
fn open_workspace_with_local_terminals(
    cx: &mut TestAppContext,
    local: Arc<FixedLocalTerminalTransportProvider>,
    window_size: gpui_kit::Size<gpui_kit::Pixels>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    init_app(cx);
    // Dialogs still, as in every fixture: see `open_workspace_with_tester`.
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut workspace = None;
    let handle = cx.open_window(window_size, |window, cx| {
        let store = cx.new(|_| HostStore::seed());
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
                local.clone(),
                Arc::new(FakeSftpProvider::default()),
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

#[gpui_kit::test]
async fn creates_independent_local_terminals_from_button_and_shortcut(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_workspace_with_factory(cx, factory.clone());

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find("status-connection")
            .map(|element| element.label() == Some("运行中 本地终端"))
            .unwrap_or(false)
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("local-terminal", 1_u64)).visible());
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        // Elsewhere Ctrl+T is the shell's in a terminal.
        #[cfg(target_os = "macos")]
        window.press("cmd-t", cx);
        #[cfg(not(target_os = "macos"))]
        window.click("new-local-terminal", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find("status-connection")
            .map(|element| element.label() == Some("运行中 本地终端"))
            .unwrap_or(false)
            && window.try_find(("local-terminal", 2_u64)).is_some()
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("local-terminal", 2_u64)).visible());
        assert_eq!(
            window.find("status-connection").label(),
            Some("运行中 本地终端")
        );
        window.click(("close-local-terminal", 2_u64), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("local-terminal", 2_u64)).is_none());
        assert!(window.find(("local-terminal", 1_u64)).visible());
    })
    .unwrap();

    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.local_terminal(LocalTerminalId(1)).is_some());
        assert!(workspace.local_terminal(LocalTerminalId(2)).is_none());
        assert_eq!(factory.starts.load(Ordering::SeqCst), 2);
    });
}

#[gpui_kit::test]
async fn tab_keys_are_sent_to_the_focused_terminal(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, _) = open_workspace_with_factory(cx, factory.clone());

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find("status-connection")
            .is_some_and(|element| element.label() == Some("运行中 本地终端"))
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        window.press("tab", cx);
        window.press("shift-tab", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "\t\x1b[Z"
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
async fn ctrl_with_a_letter_is_the_shells_in_a_terminal(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_workspace_with_factory(cx, factory.clone());
    // 新建本地终端 on Ctrl+T, its key on Windows and Linux before issue #163.
    cx.update(|cx| {
        let settings = workspace.read(cx).settings().clone();
        settings.update(cx, |store, cx| {
            store.update(
                |settings| {
                    settings.shortcuts.set(
                        Shortcut::find("new-local-terminal").unwrap(),
                        "ctrl-t".into(),
                    )
                },
                cx,
            )
        });
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find("status-connection")
            .is_some_and(|element| element.label() == Some("运行中 本地终端"))
    })
    .await;

    // In the terminal it goes to the shell, as tmux's Ctrl+B would.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        window.press("ctrl-t", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "\x14"
    })
    .await;
    cx.run_until_parked();
    assert!(cx.update(|cx| {
        workspace
            .read(cx)
            .local_terminal(LocalTerminalId(2))
            .is_none()
    }));

    // Outside a terminal the shortcut works.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("open-settings", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("ctrl-t", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(cx.update(|cx| {
        workspace
            .read(cx)
            .local_terminal(LocalTerminalId(2))
            .is_some()
    }));
}

/// 新建本地终端's own key opens another from a terminal (issue #163): ⌘T,
/// and Ctrl+Shift+T elsewhere, as Windows Terminal's new tab.
#[gpui_kit::test]
async fn a_local_terminal_opens_another_with_the_default_key(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    let keys = Shortcut::find("new-local-terminal").unwrap().default_keys();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        window.press(keys, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(cx.update(|cx| {
        workspace
            .read(cx)
            .local_terminal(LocalTerminalId(2))
            .is_some()
    }));
    assert_eq!(factory.written_text(), "", "nothing reached the shell");
}

/// 快速连接's key opens it from a terminal too: ⌘P, and Ctrl+Shift+P
/// elsewhere, as Windows Terminal's palette.
#[gpui_kit::test]
async fn quick_connect_opens_from_a_terminal_with_its_default_key(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, _) = open_running_local_terminal(cx, factory.clone()).await;
    let keys = Shortcut::find("quick-connect").unwrap().default_keys();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        assert!(window.try_find("quick-connect").is_none());
        window.press(keys, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("quick-connect").visible());
    })
    .unwrap();
    assert_eq!(factory.written_text(), "", "nothing reached the shell");
}

/// Midnight Commander's keys reach it (issue #145): Shift+F5 with its Shift,
/// and F3 (查看), which the find keys take only while the find bar is
/// open. Shift+Insert pastes, except on a Mac, whose keyboard has no
/// Insert.
#[gpui_kit::test]
async fn function_keys_reach_the_program_unless_find_or_paste_take_them(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    // 查找下一个 as on Windows and Linux.
    cx.update(|cx| {
        let settings = workspace.read(cx).settings().clone();
        settings.update(cx, |store, cx| {
            store.update(
                |settings| {
                    settings
                        .shortcuts
                        .set(Shortcut::find("terminal-find-next").unwrap(), "f3".into())
                },
                cx,
            )
        });
        cx.write_to_clipboard(ClipboardItem::new_string("pasted".into()));
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        window.press("shift-f5", cx);
        window.press("f3", cx);
        window.press("shift-insert", cx);
    })
    .unwrap();
    let insert = if cfg!(target_os = "macos") {
        "\x1b[2;2~"
    } else {
        "pasted"
    };
    let sent = format!("\x1b[15;2~\x1bOR{insert}");
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == sent
    })
    .await;

    // With the bar open F3 finds, and the program gets nothing.
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(FindInTerminal), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("terminal-find").focused(), Some(true));
        window.press("f3", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(factory.written_text(), sent);
}

/// A paste briefly shows how many characters went in the status bar, so a
/// password pasted into a prompt that doesn't echo (such as sudo) has
/// feedback. Only the count shows, never the pasted text, and it fades.
#[gpui_kit::test]
async fn a_paste_shows_its_character_count_briefly(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::printing("\x1b[?2004h$ "));
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        local_screen(&workspace, cx).contains('$')
    })
    .await;
    cx.update(|cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("secret123".into()));
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        window.dispatch_action(Box::new(PasteTerminal), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "\x1b[200~secret123\x1b[201~"
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // The status bar shows only the count, never the pasted text itself.
        assert_eq!(window.find("status-note").label(), Some("已粘贴 9 个字符"));
    })
    .unwrap();
    // The count fades after a few seconds.
    cx.wait_for(handle.into(), Duration::from_secs(6), |window, _| {
        window.try_find("status-note").is_none()
    })
    .await;
}

/// Files dropped on a local terminal paste their paths, as Terminal.app
/// does (issue #181): each one word to the shell, with a space after each,
/// as a paste, from which Claude Code reads an image. The terminal takes
/// the focus, so typing goes on there.
#[gpui_kit::test]
async fn files_dropped_on_a_local_terminal_paste_their_paths(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::printing("\x1b[?2004h$ "));
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        local_screen(&workspace, cx).contains('$')
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("host-search", cx);
        assert_ne!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        let position = window.find(("local-terminal", 1_u64)).bounds().center();
        let paths = gpui_kit::ExternalPaths(
            vec![
                PathBuf::from("/Users/me/截图 1.png"),
                PathBuf::from("/tmp/notes.txt"),
            ]
            .into(),
        );
        window.dispatch_event(
            gpui_kit::FileDropEvent::Entered { position, paths }.to_platform_input(),
            cx,
        );
        window.dispatch_event(
            gpui_kit::FileDropEvent::Submit { position }.to_platform_input(),
            cx,
        );
    })
    .unwrap();
    let typed = if cfg!(windows) {
        r#""/Users/me/截图 1.png" /tmp/notes.txt "#
    } else {
        r"/Users/me/截图\ 1.png /tmp/notes.txt "
    };
    let pasted = format!("\x1b[200~{typed}\x1b[201~");
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == pasted
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
    })
    .unwrap();
}

/// With only an image on the clipboard, 粘贴 presses Ctrl+V for the program
/// (issue #181): Claude Code and Codex read the image from the clipboard
/// themselves. Text still pastes as text.
#[gpui_kit::test]
async fn pasting_an_image_presses_ctrl_v_for_the_program(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, _) = open_running_local_terminal(cx, factory.clone()).await;
    let keys = Shortcut::find("terminal-paste").unwrap().default_keys();
    let paste = |cx: &mut TestAppContext, item: ClipboardItem| {
        cx.write_to_clipboard(item);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press(keys, cx);
        })
        .unwrap();
    };
    let image = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, b"\x89PNG".to_vec());
    paste(cx, ClipboardItem::new_image(&image));
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "\x16"
    })
    .await;
    paste(cx, ClipboardItem::new_string("ls".into()));
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "\x16ls"
    })
    .await;
}

/// Outside macOS Ctrl+Insert copies what is selected and keeps the
/// selection, as in Xshell and Windows Terminal: selection tools, as
/// Feishu's, press it to read the selection (issue #158). With nothing
/// selected, and on a Mac, it goes to the program.
#[gpui_kit::test]
async fn ctrl_insert_copies_the_selection_or_reaches_the_program(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        local_screen(&workspace, cx).contains("会议纪要")
    })
    .await;
    let clipboard = |cx: &mut TestAppContext| {
        cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
    };
    let press = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
            window.press("ctrl-insert", cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let ctrl_insert = "\x1b[2;5~";
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("原剪贴板".into())));

    press(cx);
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == ctrl_insert
    })
    .await;
    assert_eq!(clipboard(cx).as_deref(), Some("原剪贴板"));

    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(SelectAllTerminal), cx);
    })
    .unwrap();
    cx.run_until_parked();
    press(cx);
    if cfg!(target_os = "macos") {
        cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
            factory.written_text() == ctrl_insert.repeat(2)
        })
        .await;
        assert_eq!(clipboard(cx).as_deref(), Some("原剪贴板"));
        return;
    }
    assert_eq!(
        clipboard(cx).as_deref(),
        Some("run:1$ alpha.txt 会议纪要.md")
    );
    assert_eq!(factory.written_text(), ctrl_insert);
    // Still selected: 复制 copies it again.
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("原剪贴板".into())));
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(CopyTerminal), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        clipboard(cx).as_deref(),
        Some("run:1$ alpha.txt 会议纪要.md")
    );
}

#[gpui_kit::test]
async fn local_terminals_run_the_shell_the_settings_name(cx: &mut TestAppContext) {
    let local = fake_local_terminals();
    // Tall enough for the whole of 终端, whose groups the page's list
    // draws only near the view.
    let (handle, workspace) =
        open_workspace_with_local_terminals(cx, local.clone(), size(px(1280.), px(2400.)));
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());

    // Until one is named, the system's default shell.
    in_frame(cx, handle, |window, cx| {
        window.click("new-local-terminal", cx)
    });
    assert_eq!(local.shells(), [LocalShell::default()]);

    // 终端 › 本地终端, the page's last group: the field is empty, and what
    // is typed in it is the setting at once.
    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-1", cx)
    });
    in_frame(cx, handle, |window, cx| {
        // The field runs across the row under its title, 选择文件… at its
        // end, inside the page.
        let field = window.find("local-shell").bounds();
        let choose = window.find("browse-local-shell").bounds();
        let page = window.find("settings").bounds();
        assert!(
            field.size.width > page.size.width / 2.,
            "{field:?} in {page:?}"
        );
        assert!(field.right() <= choose.left() && choose.right() <= page.right());
        assert_eq!(window.find("local-shell").value(), Some(""));
        window.click("local-shell", cx);
        window.input("/bin/bash -l ", cx);
    });
    let shell =
        |cx: &mut TestAppContext| cx.update(|cx| settings.read(cx).settings().local_terminal.shell);
    assert_eq!(shell(cx).as_deref(), Some("/bin/bash -l"));
    in_frame(cx, handle, |window, _| {
        // The blank typed last stays in the field, ready for what follows.
        assert_eq!(window.find("local-shell").value(), Some("/bin/bash -l "));
    });

    // The open terminal takes it when it restarts, a new one at once.
    in_frame(cx, handle, |window, cx| {
        window.click(("local-terminal-tab", 1_u64), cx)
    });
    // 重新启动, from the tab's menu.
    dispatch_from_workspace(cx, handle, RestartLocalTerminal(LocalTerminalId(1)));
    in_frame(cx, handle, |window, cx| {
        window.click("new-local-terminal", cx)
    });
    let bash = LocalShell::new("/bin/bash -l");
    assert_eq!(
        local.shells(),
        [LocalShell::default(), bash.clone(), bash.clone()]
    );

    // Set back elsewhere (重置, the file read anew), the field follows.
    settings.update(cx, |store, cx| {
        store.update(|settings| settings.local_terminal.shell = None, cx)
    });
    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("local-shell").value(), Some(""));
    });
    in_frame(cx, handle, |window, cx| {
        window.click("new-local-terminal", cx)
    });
    assert_eq!(local.shells().last(), Some(&LocalShell::default()));
}

/// The menu beside 新建本地终端 (issues #82, #203, #232).
#[gpui_kit::test]
async fn a_local_terminal_opens_with_a_shell_installed_here(cx: &mut TestAppContext) {
    let local = fake_local_terminals();
    let ubuntu = InstalledShell::new("Ubuntu (WSL)", "wsl.exe ~ -d Ubuntu");
    local.install(vec![InstalledShell::new("zsh", "/bin/zsh")]);
    let (handle, workspace) =
        open_workspace_with_local_terminals(cx, local.clone(), size(px(1280.), px(800.)));
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    settings.update(cx, |store, cx| {
        store.update(
            |settings| settings.local_terminal.shell = Some("/bin/bash".into()),
            cx,
        )
    });
    let open_menu = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, cx| {
            window.click("choose-local-shell", cx)
        });
        cx.run_until_parked();
    };
    let labels = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            let popup = window.within("popup-menu");
            (0..)
                .map_while(|index: usize| popup.try_find(index))
                .map(|item| item.label().unwrap_or_default().to_string())
                .collect::<Vec<_>>()
        })
    };

    // A narrow arrow on the button, as high as it.
    in_frame(cx, handle, |window, _| {
        let new = window.find("new-local-terminal").bounds();
        let choose = window.find("choose-local-shell").bounds();
        assert_eq!(new.size, window.find("open-status").bounds().size);
        assert_eq!(choose.size, size(px(20.), new.size.height));
        assert_eq!(new.right(), choose.left());
    });
    open_menu(cx);
    assert_eq!(labels(cx), ["zsh"]);
    cx.simulate_keystrokes(handle.into(), "escape");
    assert_eq!(local.launches(), []);

    // One installed since is there the next time the menu opens.
    local.install(vec![InstalledShell::new("zsh", "/bin/zsh"), ubuntu.clone()]);
    open_menu(cx);
    assert_eq!(labels(cx), ["zsh", "Ubuntu (WSL)"]);
    in_frame(cx, handle, |window, cx| {
        window.within("popup-menu").click(1_usize, cx)
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            workspace.read(cx).active_tab(),
            Some(CenterTab::LocalTerminal(LocalTerminalId(1)))
        );
        // The keyboard goes to the new terminal.
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
    });

    // It restarts with the shell it opened with; the button itself still
    // opens the one the settings name.
    dispatch_from_workspace(cx, handle, RestartLocalTerminal(LocalTerminalId(1)));
    in_frame(cx, handle, |window, cx| {
        window.click("new-local-terminal", cx)
    });
    let ubuntu = LocalShell::new(&ubuntu.command);
    assert_eq!(
        local.shells(),
        [ubuntu.clone(), ubuntu, LocalShell::new("/bin/bash")]
    );
    let saved = cx.update(|cx| settings.read(cx).settings().local_terminal.shell);
    assert_eq!(saved.as_deref(), Some("/bin/bash"));
}

#[gpui_kit::test]
async fn exited_local_terminal_keeps_its_tab_and_restarts_fresh(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::exit_first());
    let (handle, workspace) = open_workspace_with_factory(cx, factory.clone());

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find(("local-terminal-exit", 1_u64)).is_some()
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(("local-terminal", 1_u64)).visible());
        assert!(window.find(("local-terminal-exit", 1_u64)).visible());
        window.click(("local-terminal", 1_u64), cx);
        window.press("enter", cx);
        assert_eq!(
            factory.starts(),
            1,
            "local shells do not opt into SSH reconnect"
        );
        assert!(!local_screen(&workspace, cx).contains("按 Enter 重新连接"));
        cx.write_to_clipboard(ClipboardItem::new_string("退出后不可粘贴".into()));
        #[cfg(target_os = "macos")]
        window.press("cmd-v", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("ctrl-shift-v", cx);
        assert!(factory.written_text().is_empty());

        let bounds = window.find(("local-terminal", 1_u64)).bounds();
        window.drag(
            point(bounds.left() + px(1.), bounds.top() + px(8.)),
            point(bounds.right() - px(1.), bounds.top() + px(8.)),
            cx,
        );
        #[cfg(target_os = "macos")]
        window.press("cmd-c", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("ctrl-shift-c", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("run:1$ alpha.txt 会议纪要.md".into())
        );
        window.click(("restart-local-terminal", 1_u64), cx);
    })
    .unwrap();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find(("local-terminal-exit", 1_u64)).is_none()
            && window
                .try_find("status-connection")
                .map(|element| element.label() == Some("运行中 本地终端"))
                .unwrap_or(false)
    })
    .await;

    cx.update(|cx| {
        let panel = workspace
            .read(cx)
            .local_terminal(LocalTerminalId(1))
            .unwrap()
            .clone();
        assert_eq!(
            panel.read(cx).status(cx).lifecycle(),
            &TerminalLifecycle::Running
        );
        assert_eq!(factory.starts.load(Ordering::SeqCst), 2);
    });
}

#[gpui_kit::test]
async fn a_plain_local_terminal_tab_can_be_renamed_and_go_back(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, _) = open_running_local_terminal(cx, factory).await;
    let tab = ("local-terminal-tab", 1_u64);
    let rename = |cx: &mut TestAppContext| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("local-terminal", 1_u64), cx);
            window.dispatch_action(Box::new(RenameLocalTerminal(LocalTerminalId(1))), cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let before = cx
        .update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.find(tab).label().map(str::to_owned)
        })
        .unwrap();

    rename(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("tab-name").value(), before.as_deref());
        // The title comes focused and selected: typing replaces it.
        window.input("构建", cx);
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(tab).label(), Some("构建"));
    })
    .unwrap();

    // Clearing the field gives the tab back to the shell's title.
    rename(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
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
        assert_eq!(window.find(tab).label().map(str::to_owned), before);
    })
    .unwrap();
}

/// Saved as it was, the title is still the shell's: the tab goes on
/// following it.
#[gpui_kit::test]
async fn a_local_terminal_tab_saved_unchanged_still_follows_the_shell(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, _) = open_running_local_terminal(cx, factory).await;
    let wait_for_title = async |cx: &mut TestAppContext, title: &str| {
        cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
            window.render_frame(cx);
            window.find(("local-terminal-tab", 1_u64)).label() == Some(title)
        })
        .await;
    };
    wait_for_title(cx, "测试终端 1").await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.click(("local-terminal", 1_u64), cx);
        window.dispatch_action(Box::new(RenameLocalTerminal(LocalTerminalId(1))), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("tab-name").value(), Some("测试终端 1"));
        window.click("commit", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;

    // Started again, the shell titles itself anew.
    cx.update_window(handle.into(), |_, window, cx| {
        window.click(("local-terminal", 1_u64), cx);
        window.dispatch_action(Box::new(RestartLocalTerminal(LocalTerminalId(1))), cx);
    })
    .unwrap();
    wait_for_title(cx, "测试终端 2").await;
}

#[gpui_kit::test]
async fn local_terminal_start_failure_is_kept_with_a_chinese_error(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::fail_first());
    let (handle, workspace) = open_workspace_with_factory(cx, factory);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();

    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find(("local-terminal-exit", 1_u64)).is_some()
    })
    .await;

    cx.update(|cx| {
        let panel = workspace
            .read(cx)
            .local_terminal(LocalTerminalId(1))
            .unwrap()
            .clone();
        assert!(matches!(
            panel.read(cx).status(cx).lifecycle(),
            TerminalLifecycle::Failed(error) if error.contains("测试启动失败")
        ));
        assert!(
            panel
                .read(cx)
                .terminal()
                .read(cx)
                .screen_text(cx)
                .contains("终端错误：测试启动失败")
        );
    });
}

/// 启用 X11 转发 without an X server to reach: the user hears once a
/// connection, the log has every time.
#[gpui_kit::test]
async fn x11_without_an_x_server_is_told_once_a_connection(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory {
        behavior: FakeBehavior::X11Unreachable,
        ..Default::default()
    });
    let (handle, workspace) =
        open_workspace_with_remote_factory(cx, HostStore::seed(), factory.clone());
    let id = RemoteTerminalId(INITIAL_WEB_TERMINAL);
    let log = |cx: &mut TestAppContext| -> String {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window
                .try_find("connection-log")
                .and_then(|log| log.label().map(str::to_owned))
                .unwrap_or_default()
        })
        .unwrap()
    };
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(
            remote_lifecycle(&workspace, id, cx),
            TerminalLifecycle::Running
        )
    })
    .await;
    dispatch_from_workspace(cx, handle, ShowConnectionLog(CenterTab::Terminal(id)));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .find("connection-log")
            .label()
            .is_some_and(|text| text.matches("Connection refused").count() == 2)
    })
    .await;
    let told = log(cx);
    assert!(told.contains("X11 转发已启用，显示到本机的 :0"), "{told}");
    assert_eq!(
        told.matches("连不上本机的 X 服务器 :0：Connection refused")
            .count(),
        2,
        "{told}"
    );
    // One for each terminal open on the host, however often it failed.
    let terminals = factory.starts.load(std::sync::atomic::Ordering::SeqCst);
    assert!(terminals >= 1);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == terminals
    })
    .await;

    // Connected again, it is told again, in the same place.
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            let panel = workspace.remote_terminal(id).unwrap().clone();
            panel.update(cx, |panel, cx| panel.disconnect(cx));
        })
    });
    dispatch_from_workspace(cx, handle, ReconnectTerminal(id));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .find("connection-log")
            .label()
            .is_some_and(|text| text.matches("Connection refused").count() == 4)
    })
    .await;
    cx.update_window(handle.into(), |_, window, cx| {
        assert_eq!(window.notifications(cx).len(), terminals);
    })
    .unwrap();
}

/// Issue #212: what the server says before the login shows in the
/// terminal, and 连接日志 tells each connection's steps, the next one's
/// below.
#[gpui_kit::test]
async fn a_remote_terminal_shows_the_banner_and_logs_its_connections(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory {
        behavior: FakeBehavior::Banner("# To authenticate, visit: https://login.tailscale.com/a/1"),
        ..Default::default()
    });
    let (handle, workspace) =
        open_workspace_with_remote_factory(cx, HostStore::seed(), factory.clone());
    let id = RemoteTerminalId(INITIAL_WEB_TERMINAL);
    let screen = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let panel = workspace.read(cx).remote_terminal(id).unwrap().clone();
            panel.read(cx).terminal().read(cx).screen_text(cx)
        })
    };
    // The tab hears of the shell on a timer, after the screen shows it.
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        matches!(
            remote_lifecycle(&workspace, id, cx),
            TerminalLifecycle::Running
        )
    })
    .await;
    let shown = screen(cx);
    assert!(
        shown.starts_with("# To authenticate, visit: https://login.tailscale.com/a/1\n"),
        "{shown}"
    );

    dispatch_from_workspace(cx, handle, ShowConnectionLog(CenterTab::Terminal(id)));
    let log = |cx: &mut TestAppContext| -> Vec<String> {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let text = window.find("connection-log").label().unwrap().to_owned();
            // Without the time each line starts with.
            text.lines()
                .map(|line| line.get(14..).unwrap_or("").to_owned())
                .collect()
        })
        .unwrap()
    };
    assert_eq!(
        log(cx),
        [
            "开始连接",
            "正在连接 10.0.1.11:22",
            "服务器的横幅消息：",
            "    # To authenticate, visit: https://login.tailscale.com/a/1",
            "登录成功",
            "终端已打开",
        ]
    );
    // It follows the tab: connected again, the dialog shows it below.
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| {
            let panel = workspace.remote_terminal(id).unwrap().clone();
            panel.update(cx, |panel, cx| panel.disconnect(cx));
        })
    });
    dispatch_from_workspace(cx, handle, ReconnectTerminal(id));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .find("connection-log")
            .label()
            .is_some_and(|text| text.matches("终端已打开").count() == 2)
    })
    .await;
    let lines = log(cx);
    assert_eq!(lines[6..9], ["已断开连接", "", "重新连接"], "{lines:?}");
}

#[gpui_kit::test]
async fn terminal_selection_copies_only_on_command_and_finishes_outside_view(
    cx: &mut TestAppContext,
) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, _) = open_workspace_with_factory(cx, factory);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find("status-connection")
            .is_some_and(|element| element.label() == Some("运行中 本地终端"))
    })
    .await;

    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("原剪贴板".into())));
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.right_click(("local-terminal", 1_u64), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let mut popup = window.within("popup-menu");
        assert_eq!(popup.find(0_usize).label(), Some("复制"));
        popup.click(0_usize, cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("原剪贴板".into())
        );
        window.click("host-search", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let bounds = window.find(("local-terminal", 1_u64)).bounds();
        let from = point(bounds.left() + px(1.), bounds.top() + px(8.));
        let to = point(bounds.right() - px(1.), bounds.top() + px(8.));
        window.drag(from, to, cx);

        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("原剪贴板".into())
        );
        #[cfg(target_os = "macos")]
        window.press("cmd-c", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("ctrl-shift-c", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("run:1$ alpha.txt 会议纪要.md".into())
        );

        window.right_click(("local-terminal", 1_u64), cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let mut popup = window.within("popup-menu");
        assert_eq!(popup.find(0_usize).label(), Some("复制"));
        assert_eq!(popup.find(1_usize).label(), Some("粘贴"));
        popup.click(0_usize, cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let bounds = window.find(("local-terminal", 1_u64)).bounds();
        let from = point(bounds.left() + px(100.), bounds.top() + px(8.));
        let outside = point(px(20.), bounds.top() + px(8.));
        let to = point(bounds.right() - px(1.), bounds.top() + px(8.));
        window.drag(from, outside, cx);
        #[cfg(target_os = "macos")]
        window.press("cmd-c", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("ctrl-shift-c", cx);
        let selection_after_release = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("outside release leaves a valid selection");

        cx.write_to_clipboard(ClipboardItem::new_string("哨兵".into()));
        window.dispatch_event(
            MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                modifiers: Default::default(),
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        #[cfg(target_os = "macos")]
        window.press("cmd-c", cx);
        #[cfg(not(target_os = "macos"))]
        window.press("ctrl-shift-c", cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some(selection_after_release)
        );
        window.click(("close-local-terminal", 1_u64), cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn copy_on_select_puts_what_the_mouse_selects_on_the_clipboard(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory).await;
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        local_screen(&workspace, cx).contains("会议纪要")
    })
    .await;

    // 终端交互 is the second group of 终端: 选中复制, off, then 右键行为 and 中键行为.
    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-1", cx)
    });
    in_frame(cx, handle, |window, cx| {
        let mut settings = window.within("settings");
        let mut group = settings.within("group-1");
        assert_eq!(group.within("item-0").find("check").checked(), Some(false));
        assert_eq!(
            dropdown_value(group.within("item-1").find("btn").label()).as_deref(),
            Some("显示菜单")
        );
        assert_eq!(
            dropdown_value(group.within("item-2").find("btn").label()).as_deref(),
            Some("无动作")
        );
        group.within("item-0").click("check", cx);
    });
    cx.update(|cx| {
        assert!(
            settings
                .read(cx)
                .settings()
                .terminal_interaction
                .copy_on_select
        )
    });
    in_frame(cx, handle, |window, cx| {
        window.click(("local-terminal-tab", 1_u64), cx)
    });

    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("原剪贴板".into())));
    in_frame(cx, handle, |window, cx| {
        let bounds = window.find(("local-terminal", 1_u64)).bounds();
        let from = point(bounds.left() + px(1.), bounds.top() + px(8.));
        let to = point(bounds.right() - px(1.), bounds.top() + px(8.));
        // A click selects nothing, and the clipboard keeps what it had.
        click_at(window, from, gpui_kit::Modifiers::none(), cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("原剪贴板".into())
        );
        // Nothing copied, nothing told.
        assert!(window.try_find("status-note").is_none());
        window.drag(from, to, cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()),
            Some("run:1$ alpha.txt 会议纪要.md".into())
        );
    });
    // Selecting is copying, and the status bar tells so.
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("status-note").label(), Some("已复制 24 个字符"));
    });
}

/// Copying from a terminal briefly tells in the status bar how many
/// characters went to the clipboard, as a paste does; line breaks don't
/// count. Selecting alone copies nothing and tells nothing.
#[gpui_kit::test]
async fn a_copy_shows_its_character_count_briefly(cx: &mut TestAppContext) {
    let (handle, _, _) = terminal_printing(cx, "第 1 行\r\n", "第 1 行").await;
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(SelectAllTerminal), cx)
    });
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-note").is_none())
    });
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(CopyTerminal), cx)
    });
    assert_eq!(
        cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("run:1$ alpha.txt 会议纪要.md\n第 1 行".into())
    );
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("status-note").label(), Some("已复制 29 个字符"));
    });
    cx.wait_for(handle.into(), Duration::from_secs(6), |window, _| {
        window.try_find("status-note").is_none()
    })
    .await;
}

/// 全选 takes the scrollback too, without the blank lines below the text.
/// It only selects; with 选中复制 on, selecting is copying.
#[gpui_kit::test]
async fn select_all_takes_the_scrollback_too(cx: &mut TestAppContext) {
    let lines: Vec<String> = (1..=80).map(|line| format!("第 {line} 行")).collect();
    let printed: &'static str = Box::leak(format!("{}\r\n", lines.join("\r\n")).into_boxed_str());
    let (handle, workspace, _) = terminal_printing(cx, printed, "第 80 行").await;
    assert!(
        !cx.update(|cx| local_screen(&workspace, cx))
            .contains("第 1 行")
    );
    let everything = format!("run:1$ alpha.txt 会议纪要.md\n{}", lines.join("\n"));
    let clipboard = |cx: &mut TestAppContext| {
        cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
    };
    let dispatch = |cx: &mut TestAppContext, action: Box<dyn gpui_kit::Action>| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.dispatch_action(action, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };

    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("原剪贴板".into())));
    dispatch(cx, Box::new(SelectAllTerminal));
    assert_eq!(clipboard(cx).as_deref(), Some("原剪贴板"));
    dispatch(cx, Box::new(CopyTerminal));
    assert_eq!(clipboard(cx), Some(everything.clone()));

    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    cx.update(|cx| {
        settings.update(cx, |settings, cx| {
            settings.update(
                |settings| settings.terminal_interaction.copy_on_select = true,
                cx,
            )
        });
        cx.write_to_clipboard(ClipboardItem::new_string("原剪贴板".into()));
    });
    dispatch(cx, Box::new(SelectAllTerminal));
    assert_eq!(clipboard(cx), Some(everything));
}

/// Below 复制, a remote terminal's menu copies its host's address and ID.
#[gpui_kit::test]
async fn a_remote_terminals_menu_copies_the_host_address_and_id(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    let public_id = workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        store.host(HostId(WEB_01)).unwrap().public_id.to_string()
    });
    let pick = |cx: &mut TestAppContext, item: usize| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.right_click(("terminal", INITIAL_WEB_TERMINAL), cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let mut popup = window.within("popup-menu");
            let labels: Vec<_> = (0..5_usize)
                .map(|item| popup.find(item).label().map(str::to_owned))
                .collect();
            assert_eq!(
                labels,
                ["复制", "复制 IP", "复制 ID", "粘贴", "全选"].map(|label| Some(label.to_owned()))
            );
            popup.click(item, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
    };

    assert_eq!(pick(cx, 1).as_deref(), Some("10.0.1.12"));
    assert_eq!(pick(cx, 2), Some(public_id));
}

/// A remote terminal tab's menu copies the host's ID right after its
/// address, as the terminal's own menu does.
#[gpui_kit::test]
async fn a_remote_terminal_tabs_menu_copies_the_host_id_after_the_address(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    let public_id = workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        store.host(HostId(WEB_01)).unwrap().public_id.to_string()
    });
    in_frame(cx, handle, |window, cx| {
        window.right_click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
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
async fn right_click_pastes_or_does_nothing_when_set_to(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    let right_click = |cx: &mut TestAppContext, action: ClickAction, clipboard: &str| {
        cx.update(|cx| {
            settings.update(cx, |settings, cx| {
                settings.update(
                    |settings| settings.terminal_interaction.right_click = action,
                    cx,
                )
            });
            cx.write_to_clipboard(ClipboardItem::new_string(clipboard.into()));
        });
        in_frame(cx, handle, |window, cx| {
            window.right_click(("local-terminal", 1_u64), cx)
        });
        in_frame(cx, handle, |window, _| {
            assert!(window.try_find("popup-menu").is_none())
        });
    };

    right_click(cx, ClickAction::Paste, "粘贴一次");
    take_written(cx, handle, &factory, "粘贴一次").await;

    // Nothing is pasted: had it been, the next paste would follow it.
    right_click(cx, ClickAction::Nothing, "不该粘贴");
    right_click(cx, ClickAction::Paste, "再粘贴");
    take_written(cx, handle, &factory, "再粘贴").await;
}

#[gpui_kit::test]
async fn middle_click_pastes_or_does_nothing_when_set_to(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    let middle_click = |cx: &mut TestAppContext, action: ClickAction, clipboard: &str| {
        cx.update(|cx| {
            settings.update(cx, |settings, cx| {
                settings.update(
                    |settings| settings.terminal_interaction.middle_click = action,
                    cx,
                )
            });
            cx.write_to_clipboard(ClipboardItem::new_string(clipboard.into()));
        });
        in_frame(cx, handle, |window, cx| {
            window.click_with_options(
                ("local-terminal", 1_u64),
                ClickOptions::new().with_button(MouseButton::Middle),
                cx,
            )
        });
        in_frame(cx, handle, |window, _| {
            assert!(window.try_find("popup-menu").is_none())
        });
    };

    middle_click(cx, ClickAction::Paste, "粘贴一次");
    take_written(cx, handle, &factory, "粘贴一次").await;

    // Nothing is pasted: had it been, the next paste would follow it.
    middle_click(cx, ClickAction::Nothing, "不该粘贴");
    middle_click(cx, ClickAction::Paste, "再粘贴");
    take_written(cx, handle, &factory, "再粘贴").await;
}

#[gpui_kit::test]
async fn cjk_input_is_sent_once_and_resize_commands_are_deduplicated(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_workspace_with_factory(cx, factory.clone());

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find("status-connection")
            .is_some_and(|element| element.label() == Some("运行中 本地终端"))
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.input("输入一次", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "输入一次"
    })
    .await;

    cx.update(|cx| {
        let terminal = workspace
            .read(cx)
            .local_terminal(LocalTerminalId(1))
            .expect("local terminal exists")
            .read(cx)
            .terminal()
            .clone();
        let screen = terminal.read(cx).screen_text(cx);
        assert_eq!(screen.matches("输入一次").count(), 1);
    });

    let resizes = factory
        .resizes
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    assert!(!resizes.is_empty());
    assert!(resizes.windows(2).all(|sizes| sizes[0] != sizes[1]));
}

/// Open a local terminal on `factory` and wait for the fake shell's banner.
async fn open_running_local_terminal(
    cx: &mut TestAppContext,
    factory: Arc<FakeTerminalFactory>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    let (handle, workspace) = open_workspace_with_factory(cx, factory);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find("status-connection")
            .is_some_and(|element| element.label() == Some("运行中 本地终端"))
    })
    .await;
    (handle, workspace)
}

/// The row height the fake shell was last told about.
fn last_cell_height(factory: &FakeTerminalFactory) -> Option<u16> {
    factory
        .resizes
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .last()
        .map(TerminalSize::cell_height)
}

/// Menus are not driven here: the settings page's fields write the settings
/// store, so the test writes it the same way.
#[gpui_kit::test]
async fn the_terminal_font_setting_reaches_open_terminals_and_the_preview(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());

    // The defaults keep the 20 px rows terminals had before the setting.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        last_cell_height(&factory) == Some(20)
    })
    .await;

    cx.update(|cx| {
        settings.update(cx, |settings, cx| {
            settings.update(
                |settings| {
                    settings.terminal_font.size = 16.;
                    settings.terminal_font.line_height = 1.5;
                },
                cx,
            )
        })
    });
    // The open terminal takes the new rows at once.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        last_cell_height(&factory) == Some(24)
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("open-settings", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        // 终端 is the second category.
        window.within("settings").click("0-1", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let default_family = cx.update(|cx| cx.theme().mono_font_family.to_string());
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let field = |window: &mut gpui_kit::Window, item: usize| {
            dropdown_value(
                window
                    .within("settings")
                    .within("group-0")
                    .within(format!("item-{item}"))
                    .find("btn")
                    .label(),
            )
        };
        assert_eq!(field(window, 0), Some(format!("{default_family}（默认）")));
        assert_eq!(field(window, 1).as_deref(), Some("16"));
        assert_eq!(
            window.find("terminal-font-preview").label(),
            Some(format!("{default_family} 16 px，行高 1.5").as_str())
        );
    })
    .unwrap();

    // A family that is not installed, say from a file copied from another
    // machine, gives way to the default instead of a wrong font.
    cx.update(|cx| {
        settings.update(cx, |settings, cx| {
            settings.update(
                |settings| settings.terminal_font.family = Some("没有这个字体".into()),
                cx,
            )
        })
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(cx.global::<TerminalFont>().family, None);
        assert_eq!(
            settings.read(cx).settings().terminal_font.family.as_deref(),
            Some("没有这个字体")
        );
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("terminal-font-preview").label(),
            Some(format!("{default_family} 16 px，行高 1.5").as_str())
        );
    })
    .unwrap();
}

fn local_screen(workspace: &Entity<Workspace>, cx: &App) -> String {
    workspace
        .read(cx)
        .local_terminal(LocalTerminalId(1))
        .expect("local terminal exists")
        .read(cx)
        .terminal()
        .read(cx)
        .screen_text(cx)
}

async fn wait_for_find_count(cx: &mut TestAppContext, handle: WindowHandle<Root>, label: &str) {
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find("terminal-find-count")
            .is_some_and(|element| element.label() == Some(label))
    })
    .await;
}

#[gpui_kit::test]
async fn find_highlights_matches_and_steps_between_them(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    // The banner holds one 「alpha」; the fake shell echoes two more.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.input("alpha alpha", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        local_screen(&workspace, cx).matches("alpha").count() == 3
    })
    .await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(FindInTerminal), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("terminal-find").focused(), Some(true));
        // Nothing is counted before there is a query.
        assert!(window.try_find("terminal-find-count").is_none());
        // The bar floats over the terminal; clicking it must not hand the
        // keyboard back to the terminal underneath.
        window.click("terminal-find", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("terminal-find").focused(), Some(true));
        window.input("alpha", cx);
    })
    .unwrap();
    // The first match on screen is focused.
    wait_for_find_count(cx, handle, "1/3").await;
    // What is typed into the find bar never reaches the shell.
    assert_eq!(factory.written_text(), "alpha alpha");

    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(FindNextInTerminal), cx);
    })
    .unwrap();
    wait_for_find_count(cx, handle, "2/3").await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(FindPreviousInTerminal), cx);
        window.dispatch_action(Box::new(FindPreviousInTerminal), cx);
    })
    .unwrap();
    // Stepping up from the first match wraps to the last.
    wait_for_find_count(cx, handle, "3/3").await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    wait_for_find_count(cx, handle, "1/3").await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("backspace", cx);
        window.input("z", cx);
    })
    .unwrap();
    wait_for_find_count(cx, handle, "无结果").await;

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("terminal-find").is_none());
        assert_eq!(window.find(("local-terminal", 1_u64)).focused(), Some(true));
        window.input("!", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == "alpha alpha!"
    })
    .await;
}

/// The interface language changes under an open find bar: the placeholder
/// gpui-kit keeps is given again, and what is drawn is drawn in English.
#[gpui_kit::test]
async fn an_open_find_bar_follows_the_interface_language(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(FindInTerminal), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("terminal-find").label(), Some("查找"));
        window.input("zzz", cx);
    })
    .unwrap();
    wait_for_find_count(cx, handle, "无结果").await;

    workspace.update(cx, |workspace, cx| {
        workspace.settings().update(cx, |settings, cx| {
            settings.update(
                |settings| settings.language = InterfaceLanguage::English,
                cx,
            )
        });
    });
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("terminal-find").label(), Some("Find"));
        assert_eq!(
            window.find(("local-terminal", 1_u64)).label(),
            Some("Local terminal 1")
        );
    })
    .unwrap();
    wait_for_find_count(cx, handle, "No results").await;
}

#[gpui_kit::test]
async fn clearing_a_terminal_keeps_only_the_prompt_line(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.input("root@localhost:~# ", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        local_screen(&workspace, cx).contains("root@localhost:~#")
    })
    .await;
    assert!(
        cx.update(|cx| local_screen(&workspace, cx))
            .contains("alpha.txt")
    );

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(ClearTerminal), cx);
    })
    .unwrap();
    cx.run_until_parked();

    assert_eq!(
        cx.update(|cx| local_screen(&workspace, cx)).trim_end(),
        "root@localhost:~#"
    );
    // Clearing happens on this side; the shell is not sent anything.
    assert_eq!(factory.written_text(), "root@localhost:~# ");
}

#[gpui_kit::test]
async fn the_status_bar_shows_the_size_of_the_terminal_in_front(cx: &mut TestAppContext) {
    let (handle, workspace) = open_workspace(cx);
    let terminal = RemoteTerminalId(FIRST_NEW_TERMINAL);
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(ConnectHost(HostId(WEB_01))), cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(&workspace, terminal, cx) == TerminalLifecycle::Running
    })
    .await;
    let columns = |cx: &App| {
        workspace
            .read(cx)
            .remote_terminal(terminal)
            .expect("terminal exists")
            .read(cx)
            .status(cx)
            .columns()
    };
    // Whether the status bar shows the terminal's screen as it is now.
    let shows_its_size = |window: &mut gpui_kit::Window, cx: &mut App| {
        let status = workspace
            .read(cx)
            .remote_terminal(terminal)
            .expect("terminal exists")
            .read(cx)
            .status(cx);
        let size = format!("{}×{}", status.columns(), status.rows());
        window
            .try_find("status-terminal-size")
            .is_some_and(|element| element.label() == Some(size.as_str()))
    };
    // Laid out in the window, not the 80 columns it starts with.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        columns(cx) > 80 && shows_its_size(window, cx)
    })
    .await;
    let wide = cx.update(|cx| columns(cx));

    // A smaller window, a smaller terminal, and the status bar follows.
    cx.simulate_window_resize(handle.into(), size(px(900.), px(600.)));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        columns(cx) < wide && shows_its_size(window, cx)
    })
    .await;

    // An SFTP tab has no terminal, so no size either.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(OpenExplorer(HostId(WEB_01))), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window
            .try_find(("explorer", SFTP_TAB))
            .is_some_and(|explorer| explorer.visible())
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        assert!(window.find("status-connection").visible());
        assert!(window.try_find("status-terminal-size").is_none());
        window.click("new-local-terminal", cx);
    });

    // A local terminal shows its own.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        let Some(local) = workspace.read(cx).local_terminal(LocalTerminalId(1)) else {
            return false;
        };
        let status = local.read(cx).status(cx);
        let size = format!("{}×{}", status.columns(), status.rows());
        // Laid out, so no longer the 80×24 it starts with.
        size != "80×24"
            && window
                .try_find("status-terminal-size")
                .is_some_and(|element| element.label() == Some(size.as_str()))
    })
    .await;
}

/// A forwarded window opens outside ShellRS, so the bar says the forwarding
/// is up and how many programs it carries (PR #235). A local terminal
/// forwards nothing, and shows none.
#[gpui_kit::test]
async fn the_status_bar_shows_the_x11_forwarding_of_the_terminal_in_front(cx: &mut TestAppContext) {
    let (handle, _) = open_workspace_with_remote_factory(
        cx,
        HostStore::seed(),
        Arc::new(FakeTerminalFactory::reports_x11(":1", 2)),
    );
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window
            .try_find("status-x11")
            .is_some_and(|element| element.label() == Some("X11 · 2"))
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        window.click("new-local-terminal", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("status-x11").is_none()
    })
    .await;
}

/// Where the cell `(column, row)` of the first local terminal is, by the cell
/// size the fake shell was told of.
fn cell_center(
    window: &mut gpui_kit::Window,
    factory: &FakeTerminalFactory,
    column: usize,
    row: usize,
) -> gpui_kit::Point<gpui_kit::Pixels> {
    let size = *factory
        .resizes
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .last()
        .expect("the terminal has been laid out");
    let bounds = window.find(("local-terminal", 1_u64)).bounds();
    point(
        bounds.left() + px(size.cell_width() as f32 * (column as f32 + 0.5)),
        bounds.top() + px(size.cell_height() as f32 * (row as f32 + 0.5)),
    )
}

/// A local terminal whose shell has printed `text`, which ends in `marker`,
/// laid out.
async fn terminal_printing(
    cx: &mut TestAppContext,
    text: &'static str,
    marker: &'static str,
) -> (
    WindowHandle<Root>,
    Entity<Workspace>,
    Arc<FakeTerminalFactory>,
) {
    let factory = Arc::new(FakeTerminalFactory::printing(text));
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        local_screen(&workspace, cx).contains(marker) && last_cell_height(&factory).is_some()
    })
    .await;
    (handle, workspace, factory)
}

#[gpui_kit::test]
async fn links_open_with_the_command_key_and_show_where_they_lead(cx: &mut TestAppContext) {
    // The prompt line is row 0; the link starts row 1.
    let (handle, _, factory) =
        terminal_printing(cx, "https://example.com/docs. 文档\r\n", "文档").await;

    // A plain click selects, as it always has, and opens nothing.
    in_frame(cx, handle, |window, cx| {
        let link = cell_center(window, &factory, 2, 1);
        click_at(window, link, gpui_kit::Modifiers::none(), cx);
    });
    assert_eq!(cx.opened_url(), None);

    // Resting on it shows where it leads, without the full stop.
    cx.background_executor
        .advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    in_frame(cx, handle, |window, cx| {
        assert_eq!(
            window.find("terminal-link-tooltip").label(),
            Some("https://example.com/docs")
        );
        let link = cell_center(window, &factory, 2, 1);
        click_at(window, link, gpui_kit::Modifiers::secondary_key(cx), cx);
    });
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/docs"));
}

/// A program that asks for the background and then for the cursor, as
/// termenv does (ollama), hears the answers in that order: it takes a
/// cursor report coming first to mean no color is coming, and the color
/// that comes after would reach the shell as typed text.
#[gpui_kit::test]
async fn a_program_hears_its_queries_answered_in_the_order_asked(cx: &mut TestAppContext) {
    let (handle, _, factory) = terminal_printing(cx, "\x1b]11;?\x1b\\\x1b[6nasked", "asked").await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text().contains('R')
    })
    .await;
    let written = factory.written_text();
    assert!(written.starts_with("\x1b]11;rgb:"), "{written:?}");
    assert!(written.ends_with("\x1b\\\x1b[2;1R"), "{written:?}");
}

/// Wait until the fake shell has been sent `expected`, which it records on
/// its own thread, and forget it.
async fn take_written(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    factory: &FakeTerminalFactory,
    expected: &str,
) {
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text() == expected
    })
    .await;
    factory
        .writes
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clear();
}

/// A drag with modifiers held, from one point to another.
fn drag_with(
    window: &mut gpui_kit::Window,
    from: gpui_kit::Point<gpui_kit::Pixels>,
    to: gpui_kit::Point<gpui_kit::Pixels>,
    modifiers: gpui_kit::Modifiers,
    cx: &mut App,
) {
    use gpui_kit::{MouseDownEvent, MouseUpEvent};
    let at = |position, pressed_button| {
        MouseMoveEvent {
            position,
            pressed_button,
            modifiers,
        }
        .to_platform_input()
    };
    window.dispatch_event(at(from, None), cx);
    window.render_frame(cx);
    window.dispatch_event(
        MouseDownEvent {
            button: MouseButton::Left,
            position: from,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }
        .to_platform_input(),
        cx,
    );
    for step in 1..=4 {
        let fraction = step as f32 / 4.;
        let position = point(
            from.x + (to.x - from.x) * fraction,
            from.y + (to.y - from.y) * fraction,
        );
        window.dispatch_event(at(position, Some(MouseButton::Left)), cx);
    }
    window.dispatch_event(
        MouseUpEvent {
            button: MouseButton::Left,
            position: to,
            modifiers,
            click_count: 1,
        }
        .to_platform_input(),
        cx,
    );
    window.render_frame(cx);
}

/// What `CopyTerminal` puts on the clipboard.
fn copied(cx: &mut TestAppContext, handle: WindowHandle<Root>) -> Option<String> {
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(String::new())));
    cx.update_window(handle.into(), |_, window, cx| {
        window.dispatch_action(Box::new(CopyTerminal), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
}

/// A table printed below the prompt line, rows 1 to 3; its NAME column
/// starts at column 5.
const TABLE: &str = "ID   NAME\r\n7f2  web\r\n3a9  db\r\ndone";

/// From the left half of the first cell to the right half of the last:
/// columns 5 to 7 of rows 1 to 3.
fn name_column(
    window: &mut gpui_kit::Window,
    factory: &FakeTerminalFactory,
) -> (
    gpui_kit::Point<gpui_kit::Pixels>,
    gpui_kit::Point<gpui_kit::Pixels>,
) {
    let from = cell_center(window, factory, 5, 1);
    let to = cell_center(window, factory, 7, 3);
    (point(from.x - px(2.), from.y), point(to.x + px(2.), to.y))
}

/// Alt and a drag select a rectangle, as in PuTTY and Windows Terminal
/// (Option on a Mac): a column of a table, without what is left and right
/// of it (issue #186).
#[gpui_kit::test]
async fn alt_and_a_drag_select_a_rectangle(cx: &mut TestAppContext) {
    let (handle, _, factory) = terminal_printing(cx, TABLE, "done").await;
    in_frame(cx, handle, |window, cx| {
        let (from, to) = name_column(window, &factory);
        drag_with(window, from, to, gpui_kit::Modifiers::alt(), cx);
    });
    assert_eq!(copied(cx, handle).as_deref(), Some("NAM\nweb\ndb"));
    // Without Alt the same drag takes the lines in between whole.
    in_frame(cx, handle, |window, cx| {
        let (from, to) = name_column(window, &factory);
        drag_with(window, from, to, gpui_kit::Modifiers::none(), cx);
    });
    assert_eq!(
        copied(cx, handle).as_deref(),
        Some("NAME\n7f2  web\n3a9  db")
    );
}

/// A program using the mouse still hears an Alt drag; Shift takes the
/// mouse back for selecting, and Alt with it still selects a rectangle.
#[gpui_kit::test]
async fn shift_and_alt_select_a_rectangle_under_a_program_using_the_mouse(cx: &mut TestAppContext) {
    let (handle, _, factory) = terminal_printing(
        cx,
        "\x1b[?1000h\x1b[?1006hID   NAME\r\n7f2  web\r\n3a9  db\r\ndone",
        "done",
    )
    .await;
    in_frame(cx, handle, |window, cx| {
        let (from, to) = name_column(window, &factory);
        drag_with(window, from, to, gpui_kit::Modifiers::alt(), cx);
    });
    // The left button with Alt (8), pressed at column 6, row 2 and
    // released at column 8, row 4, counted from 1.
    take_written(cx, handle, &factory, "\x1b[<8;6;2M\x1b[<8;8;4m").await;

    in_frame(cx, handle, |window, cx| {
        let (from, to) = name_column(window, &factory);
        let shift_alt = gpui_kit::Modifiers {
            shift: true,
            alt: true,
            ..Default::default()
        };
        drag_with(window, from, to, shift_alt, cx);
    });
    assert_eq!(copied(cx, handle).as_deref(), Some("NAM\nweb\ndb"));
    assert_eq!(factory.written_text(), "");
}

/// Shift and a click take what is selected on to the pointer, however far the
/// view has scrolled since: the way to a long stretch of a log in Xshell
/// (issue #233).
#[gpui_kit::test]
async fn shift_and_a_click_take_the_selection_on(cx: &mut TestAppContext) {
    use gpui_kit::Modifiers;

    let text: String = (1..=200).map(|line| format!("line {line}\r\n")).collect();
    let (handle, workspace, factory) =
        terminal_printing(cx, String::leak(text.clone() + "end"), "end").await;
    let wheel = |cx: &mut TestAppContext, lines: f32| {
        in_frame(cx, handle, |window, cx| {
            let position = cell_center(window, &factory, 4, 1);
            window.dispatch_event(
                gpui_kit::ScrollEvent {
                    position,
                    delta: gpui_kit::ScrollDelta::Lines(point(0., lines)),
                    modifiers: Modifiers::none(),
                    touch_phase: gpui_kit::TouchPhase::Moved,
                    source: gpui_kit::ScrollSource::Pointer,
                }
                .to_platform_input(),
                cx,
            );
        });
    };
    // The row of the view that says `text`.
    let row_of = |cx: &mut TestAppContext, text: &str| {
        cx.read(|cx| local_screen(&workspace, cx))
            .lines()
            .position(|line| line.trim_end() == text)
            .unwrap_or_else(|| panic!("no {text:?} in view"))
    };
    let shift_click = |cx: &mut TestAppContext, column: usize, row: usize| {
        in_frame(cx, handle, |window, cx| {
            let cell = cell_center(window, &factory, column, row);
            let right_half = point(cell.x + px(2.), cell.y);
            click_at(window, right_half, Modifiers::shift(), cx);
        });
    };

    // The first few letters of the oldest line, then down to the last.
    wheel(cx, 1000.);
    let first = row_of(cx, "line 1");
    in_frame(cx, handle, |window, cx| {
        let from = cell_center(window, &factory, 0, first);
        let to = cell_center(window, &factory, 2, first);
        let (from, to) = (point(from.x - px(2.), from.y), point(to.x + px(2.), to.y));
        drag_with(window, from, to, Modifiers::none(), cx);
    });
    assert_eq!(copied(cx, handle).as_deref(), Some("lin"));
    wheel(cx, -1000.);
    let end = row_of(cx, "end");
    shift_click(cx, 2, end);
    let all = text.replace("\r\n", "\n") + "end";
    assert_eq!(copied(cx, handle).as_deref(), Some(all.as_str()));

    // Again nearer by: the same start, another end.
    shift_click(cx, 7, end - 1);
    assert_eq!(
        copied(cx, handle).as_deref(),
        Some(all.strip_suffix("\nend").unwrap())
    );

    // From a click alone, backwards as well, and on with a drag.
    in_frame(cx, handle, |window, cx| {
        let cell = cell_center(window, &factory, 2, end);
        click_at(
            window,
            point(cell.x + px(2.), cell.y),
            Modifiers::none(),
            cx,
        );
        let from = cell_center(window, &factory, 2, end - 1);
        let to = cell_center(window, &factory, 5, end - 2);
        let (from, to) = (point(from.x - px(2.), from.y), point(to.x - px(2.), to.y));
        drag_with(window, from, to, Modifiers::shift(), cx);
    });
    assert_eq!(copied(cx, handle).as_deref(), Some("199\nline 200\nend"));

    // Typing lets go of the selection: Shift and a click start over.
    cx.update_window(handle.into(), |_, window, cx| window.input("x", cx))
        .unwrap();
    cx.run_until_parked();
    shift_click(cx, 2, end);
    assert_eq!(copied(cx, handle), None);
}

/// After a double click, Shift and a click take whole words on.
#[gpui_kit::test]
async fn shift_and_a_click_after_a_double_click_take_whole_words(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseDownEvent, MouseUpEvent};

    let (handle, _, factory) = terminal_printing(cx, TABLE, "done").await;
    in_frame(cx, handle, |window, cx| {
        let position = cell_center(window, &factory, 6, 1);
        click_at(window, position, Modifiers::none(), cx);
        for event in [
            MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::none(),
                click_count: 2,
                first_mouse: false,
            }
            .to_platform_input(),
            MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::none(),
                click_count: 2,
            }
            .to_platform_input(),
        ] {
            window.dispatch_event(event, cx);
        }
        window.render_frame(cx);
    });
    assert_eq!(copied(cx, handle).as_deref(), Some("NAME"));
    in_frame(cx, handle, |window, cx| {
        let position = cell_center(window, &factory, 1, 3);
        click_at(window, position, Modifiers::shift(), cx);
    });
    assert_eq!(copied(cx, handle).as_deref(), Some("NAME\n7f2  web\n3a9"));
}

/// Under a program using the mouse, Shift and a drag are the only way to
/// select: a drag selects anew, and only a click takes the selection on,
/// even one whose pointer is not quite still.
#[gpui_kit::test]
async fn under_a_program_using_the_mouse_only_a_shift_click_takes_the_selection_on(
    cx: &mut TestAppContext,
) {
    use gpui_kit::Modifiers;

    let (handle, _, factory) = terminal_printing(
        cx,
        "\x1b[?1000h\x1b[?1006hID   NAME\r\n7f2  web\r\n3a9  db\r\ndone",
        "done",
    )
    .await;
    // From the left half of one cell to the right half of another.
    let shift_drag = |cx: &mut TestAppContext, from: (usize, usize), to: (usize, usize)| {
        in_frame(cx, handle, |window, cx| {
            let from = cell_center(window, &factory, from.0, from.1);
            let to = cell_center(window, &factory, to.0, to.1);
            let (from, to) = (point(from.x - px(2.), from.y), point(to.x + px(2.), to.y));
            drag_with(window, from, to, Modifiers::shift(), cx);
        });
    };
    shift_drag(cx, (5, 1), (6, 1));
    assert_eq!(copied(cx, handle).as_deref(), Some("NA"));
    shift_drag(cx, (0, 2), (2, 2));
    assert_eq!(copied(cx, handle).as_deref(), Some("7f2"));

    in_frame(cx, handle, |window, cx| {
        let cell = cell_center(window, &factory, 6, 3);
        let right_half = point(cell.x + px(2.), cell.y);
        click_at(window, right_half, Modifiers::shift(), cx);
    });
    assert_eq!(copied(cx, handle).as_deref(), Some("7f2  web\n3a9  db"));
    in_frame(cx, handle, |window, cx| {
        let cell = cell_center(window, &factory, 2, 3);
        let from = point(cell.x + px(1.), cell.y);
        drag_with(
            window,
            from,
            point(from.x + px(1.), from.y + px(1.)),
            Modifiers::shift(),
            cx,
        );
    });
    assert_eq!(copied(cx, handle).as_deref(), Some("7f2  web\n3a9"));
    assert_eq!(factory.written_text(), "");
}

#[gpui_kit::test]
async fn programs_that_ask_for_the_mouse_hear_clicks_and_the_wheel(cx: &mut TestAppContext) {
    // 1000: clicks, 1006: SGR encoding.
    let (handle, _, factory) =
        terminal_printing(cx, "\x1b[?1000h\x1b[?1006hmouse on", "mouse on").await;
    in_frame(cx, handle, |window, cx| {
        let cell = cell_center(window, &factory, 2, 0);
        click_at(window, cell, gpui_kit::Modifiers::none(), cx);
    });
    take_written(cx, handle, &factory, "\x1b[<0;3;1M\x1b[<0;3;1m").await;

    // Shift keeps the mouse for selecting text: the program hears only the
    // wheel after it.
    in_frame(cx, handle, |window, cx| {
        let cell = cell_center(window, &factory, 2, 0);
        click_at(window, cell, gpui_kit::Modifiers::shift(), cx);
        let position = cell_center(window, &factory, 4, 1);
        window.dispatch_event(
            gpui_kit::ScrollEvent {
                position,
                delta: gpui_kit::ScrollDelta::Lines(point(0., 1.)),
                modifiers: gpui_kit::Modifiers::default(),
                touch_phase: gpui_kit::TouchPhase::Moved,
                source: gpui_kit::ScrollSource::Pointer,
            }
            .to_platform_input(),
            cx,
        );
    });
    take_written(cx, handle, &factory, "\x1b[<64;5;2M").await;
}

/// 中键行为 and 右键行为 make way for a program that asked for the mouse:
/// it hears the middle and the right button, and nothing is pasted and no
/// menu opens, unless Shift is held, as in xterm (issue #89: herdr's own
/// menu on its tabs).
#[gpui_kit::test]
async fn a_program_that_asked_for_the_mouse_hears_the_middle_and_right_buttons(
    cx: &mut TestAppContext,
) {
    let (handle, workspace, factory) =
        terminal_printing(cx, "\x1b[?1000h\x1b[?1006hmouse on", "mouse on").await;
    cx.update(|cx| {
        let settings = workspace.read(cx).settings().clone();
        settings.update(cx, |settings, cx| {
            settings.update(
                |settings| settings.terminal_interaction.middle_click = ClickAction::Paste,
                cx,
            )
        });
        cx.write_to_clipboard(ClipboardItem::new_string("剪贴板".into()));
    });
    let click = |cx: &mut TestAppContext, button: MouseButton, modifiers: gpui_kit::Modifiers| {
        in_frame(cx, handle, |window, cx| {
            let cell = cell_center(window, &factory, 2, 0);
            button_click_at(window, cell, button, modifiers, cx);
        });
    };

    click(cx, MouseButton::Middle, gpui_kit::Modifiers::none());
    take_written(cx, handle, &factory, "\x1b[<1;3;1M\x1b[<1;3;1m").await;

    click(cx, MouseButton::Middle, gpui_kit::Modifiers::shift());
    take_written(cx, handle, &factory, "剪贴板").await;

    click(cx, MouseButton::Right, gpui_kit::Modifiers::none());
    take_written(cx, handle, &factory, "\x1b[<2;3;1M\x1b[<2;3;1m").await;
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("popup-menu").is_none())
    });

    click(cx, MouseButton::Right, gpui_kit::Modifiers::shift());
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("popup-menu").is_some())
    });
    assert_eq!(factory.written_text(), "");
}

/// A program that turned on every motion (1003) and turns it off as 1000
/// and 1002, as tmux 2.4 to 3.1 do on detaching, gives the mouse back, as
/// in xterm (issue #150): moving it tells the shell nothing, and a drag
/// selects.
#[gpui_kit::test]
async fn turning_off_any_mouse_tracking_gives_the_mouse_back(cx: &mut TestAppContext) {
    let (handle, workspace, factory) = terminal_printing(
        cx,
        "\x1b[?1006h\x1b[?1003h\x1b[?1000l\x1b[?1002l\x1b[?1006l\x1b[?1005ldetached",
        "detached",
    )
    .await;
    in_frame(cx, handle, |window, cx| {
        let bounds = window.find(("local-terminal", 1_u64)).bounds();
        let row = cell_center(window, &factory, 0, 1).y;
        let to = cell_center(window, &factory, 8, 1);
        window.dispatch_event(
            MouseMoveEvent {
                position: to,
                pressed_button: None,
                modifiers: gpui_kit::Modifiers::none(),
            }
            .to_platform_input(),
            cx,
        );
        window.drag(point(bounds.left() + px(1.), row), to, cx);
    });
    cx.run_until_parked();
    assert_eq!(factory.written_text(), "", "the shell hears of no mouse");
    let terminal = cx.update(|cx| {
        workspace
            .read(cx)
            .local_terminal(LocalTerminalId(1))
            .expect("local terminal exists")
            .read(cx)
            .terminal()
            .clone()
    });
    terminal.update(cx, |terminal, cx| terminal.copy_selection(cx));
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref().map(str::trim_end), Some("detached"));
}

/// The terminal's recording badge, while there is one.
fn recording_badge(cx: &mut TestAppContext, handle: WindowHandle<Root>) -> bool {
    in_frame(cx, handle, |window, _| {
        window.try_find("terminal-recording").is_some()
    })
}

/// A recording's file, its lines ending as on any system.
fn recorded(path: &std::path::Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n")
}

/// 录制当前终端 (issue #121): the file is chosen in the save panel, in
/// Downloads at first, then where the last one went. While it records, the
/// badge says so; the file gets what the terminal shows from then on, as
/// text, typing as echoed, the line the cursor is on last; nothing after.
#[gpui_kit::test]
async fn a_recording_keeps_what_the_terminal_shows_until_it_stops(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory.clone()).await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        local_screen(&workspace, cx).contains("会议纪要")
    })
    .await;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("ShellRS-20261123-174322.log");

    in_frame(cx, handle, |window, cx| {
        window.click(("local-terminal", 1_u64), cx);
        window.dispatch_action(Box::new(RecordTerminal), cx);
    });
    cx.run_until_parked();
    cx.simulate_new_path_selection(|offered| {
        assert_eq!(offered, std::path::Path::new("/local/tester/Downloads"));
        Some(path.clone())
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("terminal-recording").is_some()
    })
    .await;
    assert!(path.exists());

    // The fake shell echoes what is typed: Enter and Ctrl+J end a line.
    in_frame(cx, handle, |window, cx| {
        window.input("echo 你好", cx);
        window.press("enter", cx);
        window.press("ctrl-j", cx);
        window.input("exit", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        local_screen(&workspace, cx).contains("exit")
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(StopRecordingTerminal), cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    assert!(!recording_badge(cx, handle));
    assert_eq!(recorded(&path), "echo 你好\nexit\n");

    // Typed after it stopped: not in it.
    in_frame(cx, handle, |window, cx| {
        window.press("enter", cx);
        window.press("ctrl-j", cx);
        window.input("later", cx);
        window.press("enter", cx);
        window.press("ctrl-j", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        local_screen(&workspace, cx).contains("later")
    })
    .await;
    cx.run_until_parked();
    assert_eq!(recorded(&path), "echo 你好\nexit\n");

    // The next is offered where this one went; cancelled, none starts.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(RecordTerminal), cx)
    });
    cx.run_until_parked();
    cx.simulate_new_path_selection(|offered| {
        assert_eq!(offered, folder.path());
        None
    });
    cx.run_until_parked();
    assert!(!recording_badge(cx, handle));
}

/// Closing the tab of a terminal being recorded keeps the recording, the
/// line the cursor was on last.
#[gpui_kit::test]
async fn closing_a_recorded_terminal_keeps_its_recording(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory).await;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("closed.log");
    in_frame(cx, handle, |window, cx| {
        window.click(("local-terminal", 1_u64), cx);
        window.dispatch_action(Box::new(RecordTerminal), cx);
    });
    cx.run_until_parked();
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("terminal-recording").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.input("uptime", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        local_screen(&workspace, cx).contains("uptime")
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        window.click(("close-local-terminal", 1_u64), cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    assert_eq!(recorded(&path), "uptime\n");
}

/// A file that cannot be written says why, and nothing records.
#[gpui_kit::test]
async fn a_recording_that_cannot_start_says_why(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, _) = open_running_local_terminal(cx, factory).await;
    let folder = tempfile::tempdir().unwrap();
    in_frame(cx, handle, |window, cx| {
        window.click(("local-terminal", 1_u64), cx);
        window.dispatch_action(Box::new(RecordTerminal), cx);
    });
    cx.run_until_parked();
    cx.simulate_new_path_selection(|_| Some(folder.path().join("gone").join("x.log")));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.notifications(cx).len() == 1
    })
    .await;
    assert!(!recording_badge(cx, handle));
}

#[gpui_kit::test]
async fn the_scrollbar_scrolls_back_through_the_history(cx: &mut TestAppContext) {
    let text: String = (1..=200).map(|line| format!("line {line}\r\n")).collect();
    let (handle, workspace, _) = terminal_printing(cx, String::leak(text + "end"), "end").await;
    let screen = |cx: &mut TestAppContext| cx.read(|cx| local_screen(&workspace, cx));
    assert!(!screen(cx).lines().any(|line| line == "line 1"));

    // A click at the top of the scrollbar's track, in the margin beside the
    // text, goes to the oldest line.
    in_frame(cx, handle, |window, cx| {
        let terminal = window.find(("local-terminal", 1_u64)).bounds();
        let top = point(terminal.right() + px(2.), terminal.top() + px(2.));
        click_at(window, top, gpui_kit::Modifiers::none(), cx);
    });
    let lines = screen(cx);
    assert!(lines.lines().any(|line| line == "line 1"), "{lines}");
    assert!(!lines.contains("end"), "{lines}");
}

/// Shift+PageUp and Shift+PageDown page through the history, everywhere
/// (issue #148); the program hears neither.
#[gpui_kit::test]
async fn shift_page_keys_page_through_the_history(cx: &mut TestAppContext) {
    let text: String = (1..=200).map(|line| format!("line {line}\r\n")).collect();
    let (handle, workspace, factory) =
        terminal_printing(cx, String::leak(text + "end"), "end").await;
    let screen = |cx: &mut TestAppContext| cx.read(|cx| local_screen(&workspace, cx));
    let number = |line: &str| {
        line.strip_prefix("line ")
            .and_then(|number| number.parse::<usize>().ok())
    };
    let top = screen(cx).lines().find_map(number).unwrap();

    // A page: the line above the top one is now at the bottom.
    in_frame(cx, handle, |window, cx| window.press("shift-pageup", cx));
    let lines = screen(cx);
    assert_eq!(
        lines.lines().rev().find_map(number),
        Some(top - 1),
        "{lines}"
    );
    in_frame(cx, handle, |window, cx| window.press("shift-pagedown", cx));
    let lines = screen(cx);
    assert!(lines.contains("end"), "{lines}");
    assert_eq!(factory.written_text(), "");
}

/// A full-screen program has no history, so it gets the keys, as less's
/// Shift+PageUp.
#[gpui_kit::test]
async fn a_full_screen_program_gets_the_shift_page_keys(cx: &mut TestAppContext) {
    let (handle, _, factory) = terminal_printing(cx, "\x1b[?1049hfull screen", "full screen").await;
    in_frame(cx, handle, |window, cx| {
        window.press("shift-pageup", cx);
        window.press("shift-pagedown", cx);
    });
    take_written(cx, handle, &factory, "\x1b[5;2~\x1b[6;2~").await;
}

/// A selection dragged past the bottom takes the view down with it, step
/// by step while the pointer stays out there, as in every editor; the wheel
/// turned while dragging does the same. It stops once let go.
#[gpui_kit::test]
async fn a_selection_dragged_past_the_edge_scrolls_on(cx: &mut TestAppContext) {
    use gpui_kit::{
        MouseDownEvent, MouseUpEvent, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase,
    };

    let text: String = (1..=200).map(|line| format!("line {line}\r\n")).collect();
    let (handle, workspace, _) = terminal_printing(cx, String::leak(text + "end"), "end").await;
    let screen = |cx: &mut TestAppContext| cx.read(|cx| local_screen(&workspace, cx));
    // The topmost numbered line on screen; the oldest line is the prompt.
    let first_line = |cx: &mut TestAppContext| {
        screen(cx).lines().find_map(|line| {
            line.strip_prefix("line ")
                .and_then(|number| number.trim().parse::<usize>().ok())
        })
    };

    // To the oldest line, then press at the start of it.
    let terminal = cx
        .update_window(handle.into(), |_, window, _| {
            window.find(("local-terminal", 1_u64)).bounds()
        })
        .unwrap();
    in_frame(cx, handle, |window, cx| {
        let top = point(terminal.right() + px(2.), terminal.top() + px(2.));
        click_at(window, top, gpui_kit::Modifiers::none(), cx);
    });
    assert_eq!(first_line(cx), Some(1));
    let start = point(terminal.left() + px(1.), terminal.top() + px(4.));
    let below = point(terminal.left() + px(40.), terminal.bottom() + px(30.));
    in_frame(cx, handle, |window, cx| {
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position: start,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseMoveEvent {
                position: below,
                pressed_button: Some(MouseButton::Left),
                modifiers: Default::default(),
            }
            .to_platform_input(),
            cx,
        );
    });

    // Held out there, it goes on scrolling down.
    for _ in 0..5 {
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
    }
    let scrolled = first_line(cx).expect("still in the history");
    assert!(scrolled > 5, "scrolled to line {scrolled}");

    // The wheel, still dragging, takes it further.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_event(
            ScrollEvent {
                position: point(terminal.left() + px(40.), terminal.bottom() - px(4.)),
                delta: ScrollDelta::Lines(point(0., -5.)),
                modifiers: Default::default(),
                touch_phase: TouchPhase::Moved,
                source: ScrollSource::Pointer,
            }
            .to_platform_input(),
            cx,
        );
    });
    let wheeled = first_line(cx).expect("still in the history");
    assert!(wheeled > scrolled, "{wheeled} after {scrolled}");

    // Let go: what was selected runs from line 1 to the bottom of the view,
    // and nothing scrolls any more.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position: below,
                modifiers: Default::default(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_action(Box::new(CopyTerminal), cx);
    });
    let copied = cx
        .update(|cx| cx.read_from_clipboard().and_then(|item| item.text()))
        .expect("a selection");
    assert!(copied.starts_with("run:1$"), "from the first row: {copied}");
    assert!(copied.contains("\nline 1\nline 2\n"), "{copied}");
    // Down to the bottom row, as far across as the pointer.
    let last = screen(cx).lines().last().unwrap_or_default().to_string();
    let end = copied.lines().last().unwrap_or_default();
    assert!(
        !end.is_empty() && last.starts_with(end),
        "{end:?} of {last:?}"
    );
    let settled = first_line(cx);
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert_eq!(first_line(cx), settled);
}

#[gpui_kit::test]
async fn a_program_copies_to_the_local_clipboard(cx: &mut TestAppContext) {
    // 「你好」 in base64.
    let (handle, _, _) = terminal_printing(cx, "\x1b]52;c;5L2g5aW9\x07copied", "copied").await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        cx.read_from_clipboard().and_then(|item| item.text()) == Some("你好".into())
    })
    .await;
}

/// Have local terminal `id` print `text`: the fake shell prints back what it
/// is sent, and a paste outside bracketed paste mode sends it as it is.
fn print_into(cx: &mut TestAppContext, workspace: &Entity<Workspace>, id: u64, text: &str) {
    cx.update(|cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        let terminal = workspace
            .read(cx)
            .local_terminal(LocalTerminalId(id))
            .expect("the terminal is open")
            .read(cx)
            .terminal()
            .clone();
        terminal.update(cx, |terminal, cx| terminal.paste_clipboard(cx));
    });
}

/// The system notifications shown once there are `count` of them.
async fn system_notifications(
    cx: &mut TestAppContext,
    count: usize,
) -> Vec<gpui_kit::SystemNotification> {
    for _ in 0..200 {
        let shown = cx.shown_system_notifications();
        if shown.len() >= count {
            return shown;
        }
        cx.executor().timer(Duration::from_millis(10)).await;
    }
    panic!(
        "expected {count} system notifications, got {:?}",
        cx.shown_system_notifications()
    );
}

fn in_window(cx: &mut TestAppContext, handle: WindowHandle<Root>) -> usize {
    cx.update_window(handle.into(), |_, window, cx| {
        window.notifications(cx).len()
    })
    .unwrap()
}

#[gpui_kit::test]
async fn terminals_notify_where_the_user_will_see_it(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory).await;
    // Test windows start out not active.
    in_frame(cx, handle, |window, _| window.activate_window());
    assert!(cx.shown_system_notifications().is_empty());

    // In sight, a program's notice shows in the window; the bell says nothing.
    print_into(cx, &workspace, 1, "\x1b]777;notify;构建;完成\x07\x07");
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.notifications(cx).len() == 1
    })
    .await;
    cx.background_executor
        .advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(in_window(cx, handle), 1);
    assert!(cx.shown_system_notifications().is_empty());

    // Its notice gone, the first terminal rings behind a second one.
    cx.background_executor
        .advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(in_window(cx, handle), 0);
    in_frame(cx, handle, |window, cx| {
        window.click("new-local-terminal", cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        workspace
            .read(cx)
            .local_terminal(LocalTerminalId(2))
            .is_some_and(|terminal| {
                terminal.read(cx).status(cx).lifecycle() == &TerminalLifecycle::Running
            })
    })
    .await;
    print_into(cx, &workspace, 1, "y/N\x07");
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.notifications(cx).len() == 1
    })
    .await;

    // With the window away, a notice goes to the system, under the tab's
    // name, and clicking it shows that terminal.
    cx.update(|cx| {
        assert_eq!(
            workspace.read(cx).active_tab(),
            Some(shellrs::app::CenterTab::LocalTerminal(LocalTerminalId(2)))
        );
    });
    gpui_kit::VisualTestContext::from_window(handle.into(), cx).deactivate_window();
    print_into(cx, &workspace, 1, "\x1b]9;部署完成\x07");
    let shown = system_notifications(cx, 1).await;
    assert_eq!(shown[0].tag.as_ref(), "terminal:local:1");
    assert_eq!(shown[0].title.as_ref(), "本地终端 1");
    assert_eq!(shown[0].body.as_ref(), "部署完成");
    cx.simulate_system_notification_response(gpui_kit::SystemNotificationResponse {
        tag: shown[0].tag.clone(),
        action_id: None,
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            workspace.read(cx).active_tab(),
            Some(shellrs::app::CenterTab::LocalTerminal(LocalTerminalId(1)))
        );
    });
}

#[gpui_kit::test]
async fn a_terminal_in_a_split_beside_rings_without_a_reminder(cx: &mut TestAppContext) {
    use gpui_kit::component::Placement;
    use gpui_kit::component::dock::{DockPlacement, InsertTarget, PanelId};

    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory).await;
    in_frame(cx, handle, |window, _| window.activate_window());
    in_frame(cx, handle, |window, cx| {
        window.click("new-local-terminal", cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        workspace
            .read(cx)
            .local_terminal(LocalTerminalId(2))
            .is_some_and(|terminal| {
                terminal.read(cx).status(cx).lifecycle() == &TerminalLifecycle::Running
            })
    })
    .await;
    // The second beside the first.
    cx.update_window(handle.into(), |_, window, cx| {
        let panel = PanelId::from(
            workspace
                .read(cx)
                .local_terminal(LocalTerminalId(2))
                .expect("the second terminal")
                .entity_id(),
        );
        let area = workspace.read(cx).dock_area().clone();
        area.update(cx, |area, cx| {
            let node = area
                .layout(DockPlacement::Center)
                .and_then(|tree| tree.find_panel_node(panel))
                .expect("in the center");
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
    in_frame(cx, handle, |window, _| {
        assert!(window.find(("local-terminal", 1_u64)).visible());
        assert!(window.find(("local-terminal", 2_u64)).visible());
    });
    cx.update(|cx| {
        assert_eq!(
            workspace.read(cx).active_tab(),
            Some(shellrs::app::CenterTab::LocalTerminal(LocalTerminalId(1)))
        );
    });
    // In sight, though not the tab in front: the bell says nothing.
    print_into(cx, &workspace, 2, "y/N\x07");
    cx.background_executor
        .advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(in_window(cx, handle), 0);
}

/// Have the settings hold `rules`, as the 关键字高亮 page writes them, with
/// highlighting on.
fn set_highlight_rules(
    cx: &mut TestAppContext,
    workspace: &Entity<Workspace>,
    rules: Vec<shellrs::terminal::HighlightRule>,
) {
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    settings.update(cx, |settings, cx| {
        settings.update(
            |settings| {
                settings.terminal_highlight.enabled = true;
                settings.terminal_highlight.rules = rules;
            },
            cx,
        )
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn a_matching_line_notifies_from_a_terminal_out_of_sight(cx: &mut TestAppContext) {
    use shellrs::terminal::HighlightRule;

    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_running_local_terminal(cx, factory).await;
    // WARN only colors; ERROR tells.
    set_highlight_rules(
        cx,
        &workspace,
        vec![
            HighlightRule {
                pattern: "WARN".into(),
                ..HighlightRule::default()
            },
            HighlightRule {
                pattern: "ERROR".into(),
                notify: true,
                ..HighlightRule::default()
            },
        ],
    );
    in_frame(cx, handle, |window, _| window.activate_window());

    // Behind a second terminal, a finished line that matches shows in the
    // window; neither the WARN line nor the line still being written does.
    in_frame(cx, handle, |window, cx| {
        window.click("new-local-terminal", cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        workspace
            .read(cx)
            .local_terminal(LocalTerminalId(2))
            .is_some_and(|terminal| {
                terminal.read(cx).status(cx).lifecycle() == &TerminalLifecycle::Running
            })
    })
    .await;
    print_into(cx, &workspace, 1, "12:01 WARN low disk\n12:02 ERR");
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        local_screen(&workspace, cx).contains("12:02 ERR")
    })
    .await;
    print_into(cx, &workspace, 1, "OR boom\n");
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.notifications(cx).len() == 1
    })
    .await;

    // With the window away, the system's notification names the tab and
    // the rule, and has the line.
    cx.background_executor
        .advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    gpui_kit::VisualTestContext::from_window(handle.into(), cx).deactivate_window();
    print_into(cx, &workspace, 1, "12:03 ERROR again\n");
    let shown = system_notifications(cx, 1).await;
    assert_eq!(shown[0].tag.as_ref(), "terminal:local:1");
    assert_eq!(shown[0].title.as_ref(), "本地终端 1：ERROR");
    assert_eq!(shown[0].body.as_ref(), "12:03 ERROR again");

    // In sight, a matching line says nothing: had it, the next one would
    // be held back as too soon after it.
    cx.background_executor
        .advance_clock(Duration::from_secs(10));
    cx.simulate_system_notification_response(gpui_kit::SystemNotificationResponse {
        tag: shown[0].tag.clone(),
        action_id: None,
    });
    cx.run_until_parked();
    in_frame(cx, handle, |window, _| window.activate_window());
    cx.update(|cx| {
        assert_eq!(
            workspace.read(cx).active_tab(),
            Some(shellrs::app::CenterTab::LocalTerminal(LocalTerminalId(1)))
        );
    });
    // The program's notice after it comes once the line has been weighed.
    print_into(cx, &workspace, 1, "12:04 ERROR seen\n\x1b]9;done\x07");
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.notifications(cx).len() == 1
    })
    .await;
    gpui_kit::VisualTestContext::from_window(handle.into(), cx).deactivate_window();
    print_into(cx, &workspace, 1, "12:05 ERROR later\n");
    let shown = system_notifications(cx, 2).await;
    assert_eq!(shown[1].body.as_ref(), "12:05 ERROR later");
}

/// A local terminal where one ssh'd on to a machine that runs `rz`: the
/// picker is asked for there too, and choosing nothing cancels it.
#[gpui_kit::test]
async fn rz_in_a_local_terminal_asks_for_files_too(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::printing(
        "rz waiting to receive.**\x18B0100000023be50\r\n\x11",
    ));
    let (handle, _) = open_workspace_with_factory(cx, factory.clone());
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("new-local-terminal", cx);
    })
    .unwrap();
    cx.run_until_parked();
    for _ in 0..200 {
        if cx.did_prompt_for_paths() {
            break;
        }
        cx.executor().timer(Duration::from_millis(10)).await;
        cx.run_until_parked();
    }
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && options.multiple);
        None
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.data().starts_with(&[0x18; 10])
    })
    .await;
}

/// The copied tab keeps its own connection and title, then restores the
/// source's reported folder once. The source receives no new command.
#[gpui_kit::test]
async fn duplicating_a_terminal_keeps_its_title_connection_and_directory(cx: &mut TestAppContext) {
    let remote = Arc::new(RecordingRemoteProvider::default());
    let factory = remote.factory.clone();
    let (handle, workspace) = open_workspace_with_credentials(
        cx,
        HostStore::seed(),
        remote.clone(),
        Arc::new(FakeConnectionTester::default()),
    );
    let source = RemoteTerminalId(INITIAL_WEB_TERMINAL);
    let copied = RemoteTerminalId(FIRST_NEW_TERMINAL);
    let directory = "/srv/it's project/中文;$(printf oops)";
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(&workspace, source, cx) == TerminalLifecycle::Running
    })
    .await;
    let original_login = remote.logins()[0].clone();
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(RenameTerminal(source)), cx);
    });
    in_frame(cx, handle, |window, cx| {
        window.click("tab-name", cx);
        window.press("secondary-a", cx);
        window.input("排查日志", cx);
        window.click("commit", cx);
    });
    wait_for_dialog_to_close(cx, handle).await;
    // OSC 1337 reports a path without a hostname, as some shells do.
    cx.update(|cx| {
        let panel = workspace.read(cx).remote_terminal(source).unwrap().clone();
        let terminal = panel.read(cx).terminal().clone();
        cx.write_to_clipboard(ClipboardItem::new_string(format!(
            "\x1b]1337;CurrentDir={directory}\x07"
        )));
        terminal.update(cx, |terminal, cx| terminal.paste_clipboard(cx));
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        workspace
            .read(cx)
            .remote_terminal(source)
            .unwrap()
            .read(cx)
            .terminal()
            .read(cx)
            .directory(cx)
            .is_some_and(|reported| reported.path == directory)
    })
    .await;
    // A normal new connection would take these changed settings. A copy
    // keeps the connection that the source actually opened.
    cx.update(|cx| {
        let store = workspace.read(cx).store().clone();
        let mut draft = store.read(cx).host(HostId(WEB_01)).unwrap().draft();
        draft.name = "renamed-host".into();
        draft.address = "new.example.test".into();
        draft.user = "another-user".into();
        store.update(cx, |store, cx| {
            store.update(HostId(WEB_01), draft, cx);
        });
    });
    in_frame(cx, handle, |window, cx| {
        window.click("host-search", cx);
        window.dispatch_action(Box::new(DuplicateTerminal(source)), cx);
    });
    let command = "cd -- '/srv/it'\\''s project/中文;$(printf oops)'\r";
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        remote_lifecycle(&workspace, copied, cx) == TerminalLifecycle::Running
            && window
                .try_find(("terminal-tab", copied.0))
                .is_some_and(|tab| tab.label() == Some("排查日志"))
            && factory
                .writes_by_run
                .lock()
                .unwrap()
                .iter()
                .any(|(run, bytes)| *run == 3 && bytes == command.as_bytes())
    })
    .await;
    assert_eq!(remote.logins().last(), Some(&original_login));
    let writes = factory.writes_by_run.lock().unwrap().clone();
    assert_eq!(
        writes
            .iter()
            .filter(|(_, bytes)| bytes == command.as_bytes())
            .count(),
        1
    );
    assert!(
        writes
            .iter()
            .filter(|(run, _)| *run != 3)
            .all(|(_, bytes)| !bytes.starts_with(b"cd --"))
    );
    // The restoration belongs to the copy's first connection, not every
    // later reconnect of that tab.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ReconnectTerminal(copied)), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        factory.starts() == 4
            && remote_lifecycle(&workspace, copied, cx) == TerminalLifecycle::Running
    })
    .await;
    assert_eq!(
        factory
            .writes_by_run
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, bytes)| bytes.starts_with(b"cd --"))
            .count(),
        1
    );
}

#[gpui_kit::test]
async fn duplicating_a_terminal_without_a_reported_directory_only_copies_its_name(
    cx: &mut TestAppContext,
) {
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) =
        open_workspace_with_remote_factory(cx, HostStore::seed(), factory.clone());
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(
            Box::new(DuplicateTerminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))),
            cx,
        );
    });
    let copied = RemoteTerminalId(FIRST_NEW_TERMINAL);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        remote_lifecycle(&workspace, copied, cx) == TerminalLifecycle::Running
            && window
                .try_find(("terminal-tab", copied.0))
                .is_some_and(|tab| tab.label() == Some("web-01"))
    })
    .await;
    assert!(!factory.written_text().contains("cd --"));
}

/// Duplicating a terminal in another split pane opens the new tab in that
/// pane rather than the first tab group, leaving the first pane's displayed
/// tab untouched (issue #105).
#[gpui_kit::test]
async fn duplicating_a_terminal_in_a_split_opens_the_copy_in_the_same_pane(
    cx: &mut TestAppContext,
) {
    use gpui_kit::component::Placement;
    use gpui_kit::component::dock::{DockPlacement, InsertTarget, PanelId};

    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_workspace_with_remote_factory(cx, HostStore::seed(), factory);
    // Split staging-api out into a second pane on the right, then add db-01
    // to the first pane and switch back to web-01 so the first pane is not on
    // its last tab.
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let staging_panel = PanelId::from(
            workspace
                .read(cx)
                .remote_terminal(RemoteTerminalId(INITIAL_STAGING_TERMINAL))
                .expect("seeded staging terminal")
                .entity_id(),
        );
        let area = workspace.read(cx).dock_area().clone();
        area.update(cx, |area, cx| {
            let node = area
                .layout(DockPlacement::Center)
                .and_then(|tree| tree.find_panel_node(staging_panel))
                .expect("in the center");
            area.move_panel(
                staging_panel,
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

    in_frame(cx, handle, |window, cx| {
        window
            .within("host-tree")
            .double_click(("host-row", DB_01), cx);
    });
    cx.update_window(handle.into(), |_, window, cx| {
        let web_panel = PanelId::from(
            workspace
                .read(cx)
                .remote_terminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))
                .expect("seeded web terminal")
                .entity_id(),
        );
        let area = workspace.read(cx).dock_area().clone();
        area.update(cx, |area, cx| area.select_panel(web_panel, window, cx));
    })
    .unwrap();
    cx.run_until_parked();

    in_frame(cx, handle, |window, cx| {
        assert!(window.find(("terminal", INITIAL_WEB_TERMINAL)).visible());
        assert!(
            window
                .find(("terminal", INITIAL_STAGING_TERMINAL))
                .visible()
        );
        window.dispatch_action(
            Box::new(DuplicateTerminal(RemoteTerminalId(
                INITIAL_STAGING_TERMINAL,
            ))),
            cx,
        );
    });

    let copied = RemoteTerminalId(FIRST_NEW_TERMINAL + 1);
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(&workspace, copied, cx) == TerminalLifecycle::Running
    })
    .await;

    in_frame(cx, handle, |window, _| {
        // The first pane still displays web-01, while the right pane displays
        // the duplicated staging-api tab.
        assert!(window.find(("terminal", INITIAL_WEB_TERMINAL)).visible());
        assert!(window.find(("terminal", copied.0)).visible());
        assert!(
            window
                .try_find(("terminal", INITIAL_STAGING_TERMINAL))
                .is_none()
        );
    });

    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert_eq!(
            ws.active_tab(),
            Some(shellrs::app::CenterTab::Terminal(copied))
        );
        let staging_panel = PanelId::from(
            ws.remote_terminal(RemoteTerminalId(INITIAL_STAGING_TERMINAL))
                .unwrap()
                .entity_id(),
        );
        let copied_panel = PanelId::from(ws.remote_terminal(copied).unwrap().entity_id());
        let web_panel = PanelId::from(
            ws.remote_terminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))
                .unwrap()
                .entity_id(),
        );
        let area = ws.dock_area().read(cx);
        let tree = area.layout(DockPlacement::Center).expect("center layout");
        let staging_group = tree.find_panel_node(staging_panel).expect("staging group");
        let copied_group = tree.find_panel_node(copied_panel).expect("copied group");
        let web_group = tree.find_panel_node(web_panel).expect("web group");
        assert_eq!(copied_group, staging_group);
        assert_ne!(copied_group, web_group);
    });
}

/// What a host types once logged in: a line at a time after the shell's
/// output, on every connection of its tab, and nothing in the other tabs.
#[gpui_kit::test]
async fn a_host_types_its_login_commands_on_every_connection(cx: &mut TestAppContext) {
    let mut store = HostStore::seed();
    let web = HostId(WEB_01);
    let typing = store
        .host(web)
        .unwrap()
        .draft()
        .with_login_commands("sudo -i\ncd /srv/app");
    store.update_unnotified(web, typing);
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    let terminal = RemoteTerminalId(INITIAL_WEB_TERMINAL);
    // Each run's writes, as text: the web host's tab and the staging host's
    // share the factory.
    let runs = || {
        let mut runs = std::collections::BTreeMap::<usize, Vec<String>>::new();
        for (run, bytes) in factory.writes_by_run.lock().unwrap().iter() {
            runs.entry(*run)
                .or_default()
                .push(String::from_utf8_lossy(bytes).into_owned());
        }
        runs
    };
    let typed = ["sudo -i\r".to_string(), "cd /srv/app\r".to_string()];
    let typing_runs = |runs: &std::collections::BTreeMap<usize, Vec<String>>| {
        runs.values().filter(|writes| **writes == typed).count()
    };
    cx.wait_for(handle.into(), Duration::from_secs(5), |_, _| {
        typing_runs(&runs()) == 1
    })
    .await;
    assert_eq!(factory.starts(), 2);
    // The staging host's tab typed nothing.
    assert_eq!(runs().len(), 1);

    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ReconnectTerminal(terminal)), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(5), |_, cx| {
        remote_lifecycle(&workspace, terminal, cx) == TerminalLifecycle::Running
            && typing_runs(&runs()) == 2
    })
    .await;
    assert_eq!(factory.starts(), 3);
}

/// A copy of a tab whose host types something once logged in restores the
/// source's folder after those lines, which may change it (`sudo -i`).
#[gpui_kit::test]
async fn a_copy_restores_its_folder_after_the_login_commands(cx: &mut TestAppContext) {
    let mut store = HostStore::seed();
    let web = HostId(WEB_01);
    let typing = store
        .host(web)
        .unwrap()
        .draft()
        .with_login_commands("sudo -i");
    store.update_unnotified(web, typing);
    let factory = Arc::new(FakeTerminalFactory::default());
    let (handle, workspace) = open_workspace_with_remote_factory(cx, store, factory.clone());
    let source = RemoteTerminalId(INITIAL_WEB_TERMINAL);
    let copied = RemoteTerminalId(FIRST_NEW_TERMINAL);
    let writes_of = |run: usize| -> Vec<String> {
        factory
            .writes_by_run
            .lock()
            .unwrap()
            .iter()
            .filter(|(each, _)| *each == run)
            .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
            .collect()
    };
    cx.wait_for(handle.into(), Duration::from_secs(5), |_, _| {
        writes_of(1) == ["sudo -i\r"]
    })
    .await;
    cx.update(|cx| {
        let panel = workspace.read(cx).remote_terminal(source).unwrap().clone();
        let terminal = panel.read(cx).terminal().clone();
        cx.write_to_clipboard(ClipboardItem::new_string(
            "\x1b]1337;CurrentDir=/srv/app\x07".into(),
        ));
        terminal.update(cx, |terminal, cx| terminal.paste_clipboard(cx));
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        workspace
            .read(cx)
            .remote_terminal(source)
            .unwrap()
            .read(cx)
            .terminal()
            .read(cx)
            .directory(cx)
            .is_some_and(|reported| reported.path == "/srv/app")
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        window.click("host-search", cx);
        window.dispatch_action(Box::new(DuplicateTerminal(source)), cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(5), |_, cx| {
        remote_lifecycle(&workspace, copied, cx) == TerminalLifecycle::Running
            && writes_of(3).len() == 2
    })
    .await;
    assert_eq!(writes_of(3), ["sudo -i\r", "cd -- '/srv/app'\r"]);
}

/// A folder opened with ShellRS, from Finder or the Dock icon, gets a local
/// terminal there, in front; a file gets nothing (issue #146).
#[gpui_kit::test]
async fn a_folder_opened_with_shellrs_gets_a_local_terminal_there(cx: &mut TestAppContext) {
    let local = Arc::new(FixedLocalTerminalTransportProvider::new(Arc::new(
        FakeTerminalFactory::default(),
    )));
    let (handle, workspace) =
        open_workspace_with_local_terminals(cx, local.clone(), size(px(1280.), px(800.)));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    std::fs::write(&file, "").unwrap();
    shellrs::app::note_opened_urls(vec![
        url::Url::from_file_path(&file).unwrap().to_string(),
        url::Url::from_directory_path(dir.path())
            .unwrap()
            .to_string(),
    ]);
    cx.update_window(handle.into(), |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.open_requested_folders(window, cx)
        });
    })
    .unwrap();
    cx.run_until_parked();

    cx.update(|cx| {
        assert_eq!(
            workspace.read(cx).active_tab(),
            Some(shellrs::app::CenterTab::LocalTerminal(LocalTerminalId(1)))
        );
    });
    let launches = local.launches();
    assert_eq!(launches.len(), 1);
    assert_eq!(launches[0].directory.as_deref(), Some(dir.path()));
    assert!(shellrs::app::take_opened_folders().is_empty());
}

#[gpui_kit::test]
async fn remote_terminal_tab_follows_nested_ssh_hostnames(cx: &mut TestAppContext) {
    use std::sync::mpsc;

    use shellrs::app::RenameTerminal;
    use shellrs::terminal::{
        TerminalTransport, TerminalTransportCommand, TerminalTransportEvent,
        TerminalTransportFactory,
    };

    struct PushableTransport {
        output: mpsc::Receiver<Vec<u8>>,
    }

    impl TerminalTransport for PushableTransport {
        fn run(
            self: Box<Self>,
            _: TerminalSize,
            commands: mpsc::Receiver<TerminalTransportCommand>,
            events: async_channel::Sender<TerminalTransportEvent>,
        ) -> anyhow::Result<()> {
            events.send_blocking(TerminalTransportEvent::Started)?;
            while let Ok(bytes) = self.output.recv() {
                events.send_blocking(TerminalTransportEvent::Output(bytes))?;
                while let Ok(command) = commands.try_recv() {
                    if matches!(command, TerminalTransportCommand::Shutdown) {
                        return Ok(());
                    }
                }
            }
            Ok(())
        }
    }

    struct PushableFactory {
        receiver: Mutex<Option<mpsc::Receiver<Vec<u8>>>>,
    }

    impl TerminalTransportFactory for PushableFactory {
        fn create(&self) -> Box<dyn TerminalTransport> {
            let output = self
                .receiver
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take()
                .unwrap_or_else(|| mpsc::channel().1);
            Box::new(PushableTransport { output })
        }
    }

    let (sender, receiver) = mpsc::channel::<Vec<u8>>();
    let remote = Arc::new(FixedRemoteTerminalTransportProvider::new(Arc::new(
        PushableFactory {
            receiver: Mutex::new(Some(receiver)),
        },
    )));
    init_app(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let handle = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
        let store = cx.new(|_| HostStore::seed());
        let view = cx.new(|cx| {
            Workspace::new_with_services(
                store,
                cx.new(|_| settings_store()),
                remote,
                fake_telnet_terminals(),
                fake_serial_terminals(),
                Arc::new(FixedLocalTerminalTransportProvider::new(Arc::new(
                    FakeTerminalFactory::default(),
                ))),
                Arc::new(FakeSftpProvider::default()),
                Arc::new(FakeLocalDirectory::default()),
                Arc::new(FakeConnectionTester::default()),
                Arc::new(FakeForwardProvider::default()),
                window,
                cx,
            )
        });
        Root::new(view, window, cx)
    });

    let tab = ("terminal-tab", INITIAL_WEB_TERMINAL);
    let wait_label = async |cx: &mut TestAppContext, expected: &str| {
        cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
            window.render_frame(cx);
            window.find(tab).label() == Some(expected)
        })
        .await;
    };

    // Initially shows the saved host name.
    wait_label(cx, "web-01").await;

    // SSH to host2 (prompt only).
    sender.send(b"[root@host2 ~]# ".to_vec()).unwrap();
    wait_label(cx, "host2").await;

    // SSH to host3 (OSC 0 title).
    sender
        .send(b"\r\n\x1b]0;deploy@host3:/app\x07".to_vec())
        .unwrap();
    wait_label(cx, "host3").await;

    // Exit back to host2 (prompt).
    sender.send(b"\r\n[root@host2 ~]# ".to_vec()).unwrap();
    wait_label(cx, "host2").await;

    // Manual rename overrides further hostname changes.
    in_frame(cx, handle, |window, cx| {
        window.click(tab, cx);
        window.dispatch_action(
            Box::new(RenameTerminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))),
            cx,
        );
    });
    in_frame(cx, handle, |window, cx| {
        window.input("固定标题", cx);
        window.click("commit", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    wait_label(cx, "固定标题").await;

    sender.send(b"\r\n[root@host4 ~]# ".to_vec()).unwrap();
    cx.executor().advance_clock(Duration::from_millis(80));
    cx.run_until_parked();
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find(tab).label(), Some("固定标题"));
    });

    // Clearing custom title restores automatic hostname following.
    in_frame(cx, handle, |window, cx| {
        window.click("host-search", cx);
        window.dispatch_action(
            Box::new(RenameTerminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))),
            cx,
        );
    });
    in_frame(cx, handle, |window, cx| {
        window.click("tab-name", cx);
        window.press("secondary-a", cx);
        window.press("backspace", cx);
        window.click("commit", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("commit").is_none()
    })
    .await;
    wait_label(cx, "host4").await;

    drop(sender);
}
