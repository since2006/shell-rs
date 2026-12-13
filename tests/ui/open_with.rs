//! Files opened with a program on this computer from an SFTP tab (issues
//! #168, #187): 用默认程序打开, 用外部编辑器编辑, a double-click on a file
//! the editor cannot take, and a remote file's copy written back each time
//! the program saves it, the copy in 临时文件夹 (issue #218). From the
//! right sidebar's 文件, see `file_sidebar`.

use crate::support::*;
use gpui_kit::Focusable as _;
use shellrs::app::{CloseExplorer, ExplorerAction, ExplorerCommand};
use shellrs::explorer::LOOK_EVERY;

const LOCAL_FILE: &str = "/local/tester/文件 甲.txt";
const LOCAL_REPORT: &str = "/local/tester/报告.docx";
const REMOTE_CONFIG: &str = "/home/tester/nginx.conf";
const REMOTE_REPORT: &str = "/home/tester/报告.docx";
/// The start of a Word document: a zip, binary.
const DOCX: &[u8] = b"PK\x03\x04\x14\x00\x06\x00\x08\x00\x00\x00!\x00";

/// An SFTP tab on a server with these files, both sides listed, and the
/// local side to look at.
async fn open_server(
    cx: &mut TestAppContext,
    files: &[(&str, &[u8])],
) -> (
    WindowHandle<Root>,
    Entity<Workspace>,
    Arc<FakeSftpProvider>,
    FakeLocalDirectory,
) {
    let provider = Arc::new(FakeSftpProvider::with_files(files));
    let local = FakeLocalDirectory::default();
    let (handle, workspace) = open_workspace_with_services(cx, provider.clone(), local.clone());
    open_test_explorer(cx, handle).await;
    (handle, workspace, provider, local)
}

fn send(cx: &mut TestAppContext, handle: WindowHandle<Root>, command: ExplorerCommand) {
    dispatch(
        cx,
        handle,
        Box::new(ExplorerAction::new(ExplorerId(SFTP_TAB), command)),
    );
}

/// Through the workspace's focus, as the app's dialogs send: after one
/// closes nothing holds the focus.
fn dispatch(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    action: Box<dyn gpui_kit::Action>,
) {
    let workspace = cx
        .update_window(handle.into(), |root, _, cx| {
            root.downcast::<Root>()
                .unwrap()
                .read(cx)
                .view()
                .clone()
                .downcast::<Workspace>()
                .unwrap()
        })
        .unwrap();
    in_frame(cx, handle, move |window, cx| {
        let focus = workspace.read(cx).focus_handle(cx);
        focus.dispatch_action(action.as_ref(), window, cx)
    });
}

fn set_external_editor(
    cx: &mut TestAppContext,
    workspace: &Entity<Workspace>,
    command: Option<&str>,
) {
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    let command = command.map(String::from);
    cx.update(|cx| {
        settings.update(cx, |settings, cx| {
            settings.update(|settings| settings.external_editor.command = command, cx)
        })
    });
    cx.run_until_parked();
}

/// Turn the test's clock a quarter of a look at a time, the fake server's
/// thread catching up by the wall clock, until `done`.
async fn until(cx: &mut TestAppContext, mut done: impl FnMut(&mut TestAppContext) -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        cx.executor().advance_clock(LOOK_EVERY / 4);
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("it never came");
}

/// A few looks at the copies, for what must not happen.
fn look_a_while(cx: &mut TestAppContext) {
    for _ in 0..12 {
        cx.executor().advance_clock(LOOK_EVERY / 4);
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(2));
    }
    cx.run_until_parked();
}

fn notifications(cx: &mut TestAppContext, handle: WindowHandle<Root>) -> usize {
    in_frame(cx, handle, |window, cx| window.notifications(cx).len())
}

#[gpui_kit::test]
async fn a_local_file_opens_with_the_default_app_or_the_external_editor(cx: &mut TestAppContext) {
    let (handle, workspace, _, local) = open_server(cx, &[]).await;
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: false,
            path: Some(LOCAL_FILE.into()),
        },
    );
    until(cx, |_| !local.opened().is_empty()).await;
    assert_eq!(
        local.opened(),
        [(LOCAL_FILE.into(), OpenWith::Default)],
        "where it is, no copy"
    );

    // Without an external editor set, there is nothing to edit it with.
    let edit = ExplorerCommand::EditExternally {
        remote: false,
        path: Some(LOCAL_FILE.into()),
    };
    send(cx, handle, edit.clone());
    look_a_while(cx);
    assert_eq!(local.opened().len(), 1);

    set_external_editor(cx, &workspace, Some("code -n"));
    send(cx, handle, edit);
    until(cx, |_| local.opened().len() == 2).await;
    assert_eq!(
        local.opened()[1],
        (LOCAL_FILE.into(), OpenWith::Editor("code -n".into()))
    );

    // Nothing here opens it: the tab says so.
    *local.open_failure.lock().unwrap() = Some(OpenFailure::NoProgram);
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: false,
            path: Some(LOCAL_FILE.into()),
        },
    );
    until(cx, |cx| notifications(cx, handle) == 1).await;
}

#[gpui_kit::test]
async fn a_double_click_hands_a_file_the_editor_cannot_take_to_the_default_app(
    cx: &mut TestAppContext,
) {
    let (handle, workspace, provider, local) = open_server(
        cx,
        &[(REMOTE_REPORT, DOCX), (REMOTE_CONFIG, b"listen 80;\n")],
    )
    .await;
    local
        .files
        .lock()
        .unwrap()
        .insert(LOCAL_REPORT.into(), DOCX.to_vec());
    local
        .files
        .lock()
        .unwrap()
        .insert(LOCAL_FILE.into(), b"text\n".to_vec());

    // A local document: to the default app, where it is.
    send(
        cx,
        handle,
        ExplorerCommand::OpenFile {
            remote: false,
            path: Some(LOCAL_REPORT.into()),
        },
    );
    until(cx, |_| !local.opened().is_empty()).await;
    assert_eq!(local.opened(), [(LOCAL_REPORT.into(), OpenWith::Default)]);

    // Text is still the editor's.
    send(
        cx,
        handle,
        ExplorerCommand::OpenFile {
            remote: false,
            path: Some(LOCAL_FILE.into()),
        },
    );
    until(cx, |cx| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .editor(shellrs::editor::EditorId(1))
                .is_some()
        })
    })
    .await;
    assert_eq!(local.opened().len(), 1);

    // A remote one is copied here first, by its own name.
    send(
        cx,
        handle,
        ExplorerCommand::OpenFile {
            remote: true,
            path: Some(REMOTE_REPORT.into()),
        },
    );
    until(cx, |_| local.opened().len() == 2).await;
    let (copy, with) = local.opened()[1].clone();
    assert_eq!(with, OpenWith::Default);
    assert_eq!(copy.file_name().unwrap(), "报告.docx");
    assert!(copy.starts_with(local.external_copies(None)));
    assert_eq!(std::fs::read(&copy).unwrap(), DOCX);
    assert!(provider.writes.lock().unwrap().is_empty());
}

#[gpui_kit::test]
async fn a_remote_files_copy_is_written_back_each_time_the_program_saves_it(
    cx: &mut TestAppContext,
) {
    let (handle, workspace, provider, local) =
        open_server(cx, &[(REMOTE_CONFIG, b"listen 80;\n")]).await;
    set_external_editor(cx, &workspace, Some("code"));
    send(
        cx,
        handle,
        ExplorerCommand::EditExternally {
            remote: true,
            path: Some(REMOTE_CONFIG.into()),
        },
    );
    until(cx, |_| !local.opened().is_empty()).await;
    let (copy, with) = local.opened()[0].clone();
    assert_eq!(with, OpenWith::Editor("code".into()));
    assert_eq!(copy.file_name().unwrap(), "nginx.conf");
    assert_eq!(std::fs::read(&copy).unwrap(), b"listen 80;\n");
    // Nothing saved, nothing written.
    look_a_while(cx);
    assert!(provider.writes.lock().unwrap().is_empty());

    // The program saves: written back, checked against the file as copied.
    std::fs::write(&copy, b"listen 8080;\n").unwrap();
    until(cx, |_| provider.file(REMOTE_CONFIG) == b"listen 8080;\n").await;
    let writes = provider.writes.lock().unwrap().clone();
    assert_eq!(writes.len(), 1);
    assert!(writes[0].2.is_some());
    // Once.
    look_a_while(cx);
    assert_eq!(provider.writes.lock().unwrap().len(), 1);

    // Someone changes it on the server: the next save asks first.
    provider.change_file(REMOTE_CONFIG, b"theirs\n");
    std::fs::write(&copy, b"listen 9090; # again\n").unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(5), |window, cx| {
        window.render_frame(cx);
        window.try_find("ok").is_some()
    })
    .await;
    assert_eq!(provider.file(REMOTE_CONFIG), b"theirs\n");
    in_frame(cx, handle, |window, cx| window.click("ok", cx));
    until(cx, |_| {
        provider.file(REMOTE_CONFIG) == b"listen 9090; # again\n"
    })
    .await;
    assert_eq!(
        provider.writes.lock().unwrap().last().unwrap().2,
        None,
        "覆盖 writes without the check"
    );

    // Opened again with nothing unsent, it is copied afresh.
    until(cx, |cx| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .explorer(ExplorerId(SFTP_TAB))
                .is_some_and(|panel| panel.read(cx).unsent_copies().is_empty())
        })
    })
    .await;
    provider.change_file(REMOTE_CONFIG, b"newer\n");
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: true,
            path: Some(REMOTE_CONFIG.into()),
        },
    );
    until(cx, |_| local.opened().len() == 2).await;
    assert_eq!(local.opened()[1].0, copy, "the same copy");
    assert_eq!(std::fs::read(&copy).unwrap(), b"newer\n");

    // Closing the tab takes the copy away.
    let folder = copy.parent().unwrap().to_path_buf();
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(CloseExplorer(ExplorerId(SFTP_TAB))), cx)
    });
    cx.run_until_parked();
    assert!(cx.update(|cx| workspace.read(cx).explorer(ExplorerId(SFTP_TAB)).is_none()));
    assert!(!folder.exists());
}

#[gpui_kit::test]
async fn closing_the_tab_asks_while_a_save_is_not_on_the_server_yet(cx: &mut TestAppContext) {
    let (handle, workspace, provider, local) =
        open_server(cx, &[(REMOTE_CONFIG, b"listen 80;\n")]).await;
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: true,
            path: Some(REMOTE_CONFIG.into()),
        },
    );
    until(cx, |_| !local.opened().is_empty()).await;
    let copy = local.opened()[0].0.clone();
    // Saved, the server's file changed meanwhile: it waits on the question.
    provider.change_file(REMOTE_CONFIG, b"theirs\n");
    std::fs::write(&copy, b"listen 8080;\n").unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(5), |window, cx| {
        window.render_frame(cx);
        window.try_find("cancel").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("cancel", cx));
    let unsent = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace
                .read(cx)
                .explorer(ExplorerId(SFTP_TAB))
                .map(|panel| panel.read(cx).unsent_copies())
        })
    };
    assert_eq!(unsent(cx), Some(vec!["nginx.conf".to_string()]));

    // Closing would lose it: asked, and 取消 keeps the tab.
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("cancel").is_none()
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(CloseExplorer(ExplorerId(SFTP_TAB))), cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.render_frame(cx);
        window.try_find("ok").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("cancel", cx));
    assert!(unsent(cx).is_some());
    assert!(copy.exists());
}

/// Until the dialog's `button` is there, or is gone.
async fn question(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    button: &'static str,
    shown: bool,
) {
    cx.wait_for(handle.into(), Duration::from_secs(5), move |window, cx| {
        window.render_frame(cx);
        window.try_find(button).is_some() == shown
    })
    .await;
}

#[gpui_kit::test]
async fn while_the_window_is_away_the_system_tells_what_a_copy_needs(cx: &mut TestAppContext) {
    use shellrs::app::CenterTab;

    let (handle, workspace, provider, local) =
        open_server(cx, &[(REMOTE_CONFIG, b"listen 80;\n")]).await;
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: true,
            path: Some(REMOTE_CONFIG.into()),
        },
    );
    until(cx, |_| !local.opened().is_empty()).await;
    let copy = local.opened()[0].0.clone();
    // With the window in front, the window says it: nothing goes to the
    // system.
    in_frame(cx, handle, |window, _| window.activate_window());
    provider.change_file(REMOTE_CONFIG, b"theirs\n");
    std::fs::write(&copy, b"listen 8080;\n").unwrap();
    question(cx, handle, "cancel", true).await;
    assert!(cx.shown_system_notifications().is_empty());
    in_frame(cx, handle, |window, cx| window.click("cancel", cx));
    question(cx, handle, "cancel", false).await;

    // Away in the program, another tab in front: the system says it, and a
    // click comes back to the SFTP tab, where the question waits.
    dispatch(cx, handle, Box::new(NewLocalTerminal));
    assert!(matches!(
        cx.update(|cx| workspace.read(cx).active_tab()),
        Some(CenterTab::LocalTerminal(_))
    ));
    gpui_kit::VisualTestContext::from_window(handle.into(), cx).deactivate_window();
    std::fs::write(&copy, b"listen 9090; # away\n").unwrap();
    until(cx, |cx| !cx.shown_system_notifications().is_empty()).await;
    let shown = cx.shown_system_notifications();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].tag.as_ref(), "sftp:1:/home/tester/nginx.conf");
    assert_eq!(
        shown[0].title.as_ref(),
        "db-01 · SFTP：“nginx.conf”在服务器上已被修改"
    );
    assert_eq!(
        shown[0].body.as_ref(),
        "服务器上的文件被别人改过，这次保存没有上传。回到 ShellRS 选择是否覆盖。"
    );
    cx.simulate_system_notification_response(gpui_kit::SystemNotificationResponse {
        tag: shown[0].tag.clone(),
        action_id: None,
    });
    cx.run_until_parked();
    assert_eq!(
        cx.update(|cx| workspace.read(cx).active_tab()),
        Some(CenterTab::Explorer(ExplorerId(SFTP_TAB)))
    );
    question(cx, handle, "ok", true).await;
}

fn set_temporary_folder(
    cx: &mut TestAppContext,
    workspace: &Entity<Workspace>,
    folder: Option<&std::path::Path>,
) {
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    let folder = folder.map(|folder| folder.to_string_lossy().into_owned());
    cx.update(|cx| {
        settings.update(cx, |settings, cx| {
            settings.update(|settings| settings.local_folders.temporary = folder, cx)
        })
    });
    cx.run_until_parked();
}

/// 临时文件夹 (issue #218): new copies go in ShellRS's folder inside the
/// one the user named; one there already stays where it is.
#[gpui_kit::test]
async fn copies_go_in_the_temporary_folder_the_settings_name(cx: &mut TestAppContext) {
    let (handle, workspace, _, local) = open_server(
        cx,
        &[(REMOTE_CONFIG, b"listen 80;\n"), (REMOTE_REPORT, DOCX)],
    )
    .await;
    let chosen = tempfile::tempdir().unwrap();
    set_temporary_folder(cx, &workspace, Some(chosen.path()));
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: true,
            path: Some(REMOTE_CONFIG.into()),
        },
    );
    until(cx, |_| !local.opened().is_empty()).await;
    let copy = local.opened()[0].0.clone();
    assert!(copy.starts_with(local.external_copies(Some(chosen.path()))));
    assert_eq!(std::fs::read(&copy).unwrap(), b"listen 80;\n");

    // Back to the system's: the next new copy goes there, and the one
    // open keeps its place.
    set_temporary_folder(cx, &workspace, None);
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: true,
            path: Some(REMOTE_REPORT.into()),
        },
    );
    until(cx, |_| local.opened().len() == 2).await;
    assert!(local.opened()[1].0.starts_with(local.external_copies(None)));
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: true,
            path: Some(REMOTE_CONFIG.into()),
        },
    );
    until(cx, |_| local.opened().len() == 3).await;
    assert_eq!(local.opened()[2].0, copy);
}

/// A 临时文件夹 where no folder can be made says so, and opens nothing.
#[gpui_kit::test]
async fn a_temporary_folder_that_cannot_be_used_is_said(cx: &mut TestAppContext) {
    let (handle, workspace, _, local) = open_server(cx, &[(REMOTE_CONFIG, b"listen 80;\n")]).await;
    let chosen = tempfile::tempdir().unwrap();
    // A file, not a folder: nothing goes under it.
    let file = chosen.path().join("a file");
    std::fs::write(&file, "").unwrap();
    set_temporary_folder(cx, &workspace, Some(&file));
    send(
        cx,
        handle,
        ExplorerCommand::OpenWithDefault {
            remote: true,
            path: Some(REMOTE_CONFIG.into()),
        },
    );
    until(cx, |cx| notifications(cx, handle) == 1).await;
    look_a_while(cx);
    assert!(local.opened().is_empty());
}

#[gpui_kit::test]
async fn the_external_editor_is_set_in_the_sftp_settings(cx: &mut TestAppContext) {
    let (handle, workspace, _, _) = open_server(cx, &[]).await;
    let settings = cx.update(|cx| workspace.read(cx).settings().clone());
    in_frame(cx, handle, |window, cx| window.click("open-settings", cx));
    in_frame(cx, handle, |window, cx| {
        window.within("settings").click("0-2", cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("external-editor").value(), Some(""));
        assert!(window.try_find("browse-external-editor").is_some());
        window.click("external-editor", cx);
        window.input(r#""/opt/My Editor/edit" -n "#, cx);
    });
    let command = |cx: &mut TestAppContext| {
        cx.update(|cx| settings.read(cx).settings().external_editor.command)
    };
    // Blanks around it go.
    assert_eq!(command(cx).as_deref(), Some(r#""/opt/My Editor/edit" -n"#));
    assert_eq!(
        cx.update(|cx| shellrs::explorer::ExternalEditor::current(cx).open_with()),
        Some(OpenWith::Editor(r#""/opt/My Editor/edit" -n"#.into()))
    );

    // 临时文件夹 is below it, empty for the system's.
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.find("temporary-folder").value(), Some(""));
        assert!(window.try_find("browse-temporary-folder").is_some());
        window.click("temporary-folder", cx);
        window.input(" /Volumes/Data/tmp ", cx);
    });
    let folders = cx.update(|cx| settings.read(cx).settings().local_folders);
    assert_eq!(folders.temporary.as_deref(), Some("/Volumes/Data/tmp"));
    assert_eq!(folders.start, None);
    assert_eq!(
        cx.update(|cx| shellrs::explorer::LocalFolders::current(cx).temporary),
        Some("/Volumes/Data/tmp".into())
    );
}
