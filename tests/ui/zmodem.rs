//! File transfers in a terminal: `rz` on the other end asks for the files
//! to upload, files dropped on a remote terminal go to the `rz` typed for
//! them, and XMODEM and YMODEM start from the terminal's menu.

use crate::support::*;
use std::path::PathBuf;

use shellrs::app::{ReceiveWithXmodem, ReceiveWithYmodem, SendWithXmodem, SendWithYmodem};

use shellrs::analytics::{Analytics, Counter, Signal};

const TERMINAL: RemoteTerminalId = RemoteTerminalId(INITIAL_WEB_TERMINAL);

/// The seeded workspace, its web-01 terminal running `rz` when it is typed.
fn open(
    cx: &mut TestAppContext,
) -> (
    WindowHandle<Root>,
    Entity<Workspace>,
    Arc<FakeTerminalFactory>,
    mpsc::Receiver<Signal>,
) {
    let factory = Arc::new(FakeTerminalFactory::rz());
    let (handle, workspace) =
        open_workspace_with_remote_factory(cx, HostStore::seed(), factory.clone());
    let (sender, signals) = mpsc::channel();
    cx.update_window(handle.into(), |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.set_analytics(Analytics::new(sender, true), window, cx)
        });
    })
    .unwrap();
    (handle, workspace, factory, signals)
}

fn screen(workspace: &Entity<Workspace>, cx: &App) -> String {
    workspace
        .read(cx)
        .remote_terminal(TERMINAL)
        .expect("web-01's terminal")
        .read(cx)
        .terminal()
        .read(cx)
        .screen_text(cx)
}

/// File transfers counted, the seeded terminals' connections aside.
fn counted(signals: &mpsc::Receiver<Signal>) -> Vec<Counter> {
    signals
        .try_iter()
        .filter_map(|signal| match signal {
            Signal::Count(
                counter @ (Counter::ZmodemUpload
                | Counter::ZmodemDownload
                | Counter::XmodemUpload
                | Counter::XmodemDownload
                | Counter::YmodemUpload
                | Counter::YmodemDownload),
            ) => Some(counter),
            _ => None,
        })
        .collect()
}

async fn running(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    workspace: &Entity<Workspace>,
) {
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        remote_lifecycle(workspace, TERMINAL, cx) == TerminalLifecycle::Running
    })
    .await;
}

/// Type `rz` and Enter in web-01's terminal, and wait for `rz` to start.
async fn start_rz(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    workspace: &Entity<Workspace>,
) {
    running(cx, handle, workspace).await;
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click(("terminal", TERMINAL.0), cx);
        for key in ["r", "z", "enter"] {
            window.press(key, cx);
        }
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        screen(workspace, cx).contains("rz waiting to receive")
    })
    .await;
    // The screen is the emulator's own; the question comes through the
    // terminal's events, a moment later.
    for _ in 0..200 {
        if cx.did_prompt_for_paths() {
            return;
        }
        cx.executor().timer(Duration::from_millis(10)).await;
        cx.run_until_parked();
    }
    panic!("rz asked for no files");
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[gpui_kit::test]
async fn rz_asks_for_the_files_to_upload_and_takes_only_ctrl_c(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("notes.txt");
    std::fs::write(&file, b"hello").unwrap();
    let (handle, workspace, factory, signals) = open(cx);
    start_rz(cx, handle, &workspace).await;
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && options.multiple && !options.directories);
        Some(vec![file.clone()])
    });
    // The file offered (ZFILE), and the line saying so.
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        contains(&factory.data(), b"notes.txt")
            && screen(&workspace, cx).contains("正在用 ZMODEM 上传，按 Ctrl+C 取消")
    })
    .await;
    assert_eq!(counted(&signals), [Counter::ZmodemUpload]);

    // Keys would land in the transfer: only Ctrl+C means anything.
    let typed = factory.written_text();
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.press("l", cx);
        window.press("ctrl-c", cx);
    })
    .unwrap();
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        screen(&workspace, cx).contains("已取消")
    })
    .await;
    assert_eq!(factory.written_text(), typed);
    assert!(contains(&factory.data(), &[0x18; 10]), "the cancel");
}

#[gpui_kit::test]
async fn choosing_nothing_cancels_rz(cx: &mut TestAppContext) {
    let (handle, workspace, factory, signals) = open(cx);
    start_rz(cx, handle, &workspace).await;
    cx.simulate_path_prompt_response(|_| None);
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        screen(&workspace, cx).contains("已取消")
    })
    .await;
    assert!(factory.data().starts_with(&[0x18; 10]));
    assert!(counted(&signals).is_empty());
}

/// Drop `paths` on web-01's terminal.
fn drop_on_terminal(cx: &mut TestAppContext, handle: WindowHandle<Root>, paths: Vec<PathBuf>) {
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let position = window.find(("terminal", TERMINAL.0)).bounds().center();
        let paths = gpui_kit::ExternalPaths(paths.into());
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
}

#[gpui_kit::test]
async fn files_dropped_on_a_remote_terminal_go_up_without_asking(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("dropped.txt");
    std::fs::write(&file, b"dropped").unwrap();
    let (handle, workspace, factory, signals) = open(cx);
    running(cx, handle, &workspace).await;

    // A folder alone is refused: ZMODEM sends files.
    drop_on_terminal(cx, handle, vec![folder.path().to_path_buf()]);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.notifications(cx).len() == 1
    })
    .await;
    assert_eq!(factory.written_text(), "");

    drop_on_terminal(cx, handle, vec![file, folder.path().to_path_buf()]);
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        contains(&factory.data(), b"dropped.txt")
    })
    .await;
    assert_eq!(factory.written_text(), "rz\r");
    assert!(!cx.did_prompt_for_paths());
    assert_eq!(counted(&signals), [Counter::ZmodemUpload]);
}

/// Choose `action` from web-01's terminal menu.
fn from_the_menu(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    action: impl gpui_kit::Action,
) {
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal", TERMINAL.0), cx);
        window.dispatch_action(Box::new(action), cx);
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn an_xmodem_upload_waits_for_the_receiver_and_ctrl_c_stops_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("firmware.bin");
    std::fs::write(&file, [0x5a; 300]).unwrap();
    let (handle, workspace, factory, signals) = open(cx);
    running(cx, handle, &workspace).await;

    from_the_menu(cx, handle, SendWithXmodem);
    cx.simulate_path_prompt_response(|options| {
        // XMODEM sends one file.
        assert!(options.files && !options.multiple && !options.directories);
        Some(vec![file.clone()])
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        screen(&workspace, cx).contains("正在用 XMODEM 上传，按 Ctrl+C 取消")
    })
    .await;
    assert_eq!(counted(&signals), [Counter::XmodemUpload]);
    // Nothing goes before the receiver asks.
    assert!(factory.data().is_empty());

    // Keys would land in the transfer: only Ctrl+C means anything.
    let typed = factory.written_text();
    in_frame(cx, handle, |window, cx| {
        window.press("l", cx);
        window.press("ctrl-c", cx);
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        screen(&workspace, cx).contains("已取消")
    })
    .await;
    assert_eq!(factory.written_text(), typed);
    assert!(factory.data().starts_with(&[0x18; 10]), "the cancel");

    // The terminal is the shell's again.
    in_frame(cx, handle, |window, cx| window.press("l", cx));
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, _| {
        factory.written_text().ends_with('l')
    })
    .await;
}

#[gpui_kit::test]
async fn a_ymodem_download_goes_to_a_folder_and_asks_the_sender_to_start(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (handle, workspace, factory, signals) = open(cx);
    running(cx, handle, &workspace).await;

    from_the_menu(cx, handle, ReceiveWithYmodem);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![folder.path().to_path_buf()])
    });
    let started = format!("正在用 YMODEM 下载到 {}", folder.path().display());
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        screen(&workspace, cx).contains(&started) && factory.data().starts_with(b"C")
    })
    .await;
    assert_eq!(counted(&signals), [Counter::YmodemDownload]);

    // One transfer at a time.
    from_the_menu(cx, handle, SendWithYmodem);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && options.multiple);
        Some(vec![folder.path().join("a.txt")])
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        window.notifications(cx).len() == 1
    })
    .await;
    assert!(counted(&signals).is_empty());
}

#[gpui_kit::test]
async fn an_xmodem_download_asks_for_the_file_and_choosing_nothing_starts_nothing(
    cx: &mut TestAppContext,
) {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("dump.bin");
    let (handle, workspace, factory, signals) = open(cx);
    running(cx, handle, &workspace).await;

    from_the_menu(cx, handle, SendWithYmodem);
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert!(!cx.read(|cx| screen(&workspace, cx)).contains("YMODEM"));
    assert!(counted(&signals).is_empty());

    // XMODEM sends no name: the user names the file, in Downloads first.
    from_the_menu(cx, handle, ReceiveWithXmodem);
    cx.simulate_new_path_selection(|offered| {
        assert!(offered.ends_with("Downloads"), "{offered:?}");
        Some(target.clone())
    });
    let started = format!("正在用 XMODEM 下载到 {}", target.display());
    cx.wait_for(handle.into(), Duration::from_secs(2), |_, cx| {
        screen(&workspace, cx).contains(&started) && factory.data().starts_with(b"C")
    })
    .await;
    assert_eq!(counted(&signals), [Counter::XmodemDownload]);
    // Made once the first block comes.
    assert!(!target.exists());
}
