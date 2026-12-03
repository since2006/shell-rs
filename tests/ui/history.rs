//! 历史命令: the right sidebar's tool that lists the commands in the history
//! file of the login's shell (bash, zsh or fish) on the SSH terminal's
//! host, read over the terminal's own connection, and puts them on the
//! terminal's line.

use crate::support::*;
use shellrs::app::{ChooseHistoryFile, CopyCommand, EnterCommand};

/// A history file bash wrote with times, 「ls -l」 run twice.
const HISTORY: &str = "\
@@found
bash /root/.bash_history
@@shell
bash
@@home
/root
@@file
/root/.bash_history
@@size
120
@@history
#1727846400
ls -l
#1727846460
cd /var/log
#1727846520
ls -l
#1727846580
tail -f syslog
";

fn open_history(cx: &mut TestAppContext, factory: Arc<FakeTerminalFactory>) -> WindowHandle<Root> {
    open_history_in(cx, factory).0
}

fn open_history_in(
    cx: &mut TestAppContext,
    factory: Arc<FakeTerminalFactory>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    let (handle, workspace) = open_workspace_with_remote_factory(cx, HostStore::seed(), factory);
    in_frame(cx, handle, |window, cx| {
        window.activate_window();
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, cx| window.click("tool-history", cx));
    (handle, workspace)
}

async fn wait_for_label(
    cx: &mut TestAppContext,
    handle: WindowHandle<Root>,
    id: &'static str,
    label: &str,
) {
    cx.wait_for(handle.into(), Duration::from_secs(5), |window, _| {
        window
            .try_find(id)
            .is_some_and(|element| element.label() == Some(label))
    })
    .await;
}

fn entry(command: &str) -> ElementId {
    ElementId::Name(format!("history-entry:{command}").into())
}

#[gpui_kit::test]
async fn the_history_lists_each_command_once_the_newest_first(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::answering(&[HISTORY]));
    let handle = open_history(cx, factory.clone());
    wait_for_label(cx, handle, "history-summary", "共 3 条 · ~/.bash_history").await;
    assert!(factory.exec_commands()[0].contains(".bash_history"));

    in_frame(cx, handle, |window, _| {
        let tops: Vec<_> = ["tail -f syslog", "ls -l", "cd /var/log"]
            .into_iter()
            .map(|command| window.find(entry(command)).bounds().top())
            .collect();
        assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "{tops:?}");
        let label = window.find(entry("ls -l")).label().unwrap().to_string();
        assert!(label.starts_with("ls -l · "), "{label}");
        assert!(label.ends_with(" · 执行 2 次"), "{label}");
        // Why the commands just run are not there yet.
        assert!(window.find("history-note").visible());
        // The host's only history file: nothing to pick.
        assert!(window.try_find("history-file").is_none());
    });

    // The search wants every word.
    in_frame(cx, handle, |window, cx| {
        window.click("history-search", cx);
        window.input("LS", cx);
    });
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(entry("ls -l")).is_some());
        assert!(window.try_find(entry("tail -f syslog")).is_none());
    });
    in_frame(cx, handle, |window, cx| window.input(" kubectl", cx));
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find("history-empty").label(),
            Some("没有符合条件的命令")
        );
    });
}

#[gpui_kit::test]
async fn the_history_is_read_when_shown_and_on_refresh_only(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::answering(&[HISTORY]));
    let handle = open_history(cx, factory.clone());
    wait_for_label(cx, handle, "history-summary", "共 3 条 · ~/.bash_history").await;
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_eq!(factory.exec_count(), 1);

    in_frame(cx, handle, |window, cx| window.click("history-refresh", cx));
    cx.wait_for(handle.into(), Duration::from_secs(5), |_, _| {
        factory.exec_count() == 2
    })
    .await;

    // Another tool: nothing runs.
    in_frame(cx, handle, |window, cx| window.click("tool-snippets", cx));
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    assert_eq!(factory.exec_count(), 2);
}

#[gpui_kit::test]
async fn a_click_puts_a_command_on_the_terminals_line_and_run_runs_it(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::answering(&[HISTORY]));
    let handle = open_history(cx, factory.clone());
    wait_for_label(cx, handle, "history-summary", "共 3 条 · ~/.bash_history").await;
    let typed_before = factory.written_text();

    // On the line in place of what is typed there, not run; the terminal
    // takes the keyboard to edit it.
    in_frame(cx, handle, |window, cx| {
        window.click(entry("cd /var/log"), cx)
    });
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find(("terminal", INITIAL_WEB_TERMINAL)).focused(),
            Some(true)
        );
    });
    let typed = factory.written_text();
    assert_eq!(&typed[typed_before.len()..], "\x05\x15cd /var/log");

    // 执行 runs it, and only that: the card's click does not come too.
    let typed_before = typed;
    in_frame(cx, handle, |window, cx| {
        window.click(ElementId::Name("history-run:tail -f syslog".into()), cx)
    });
    let typed = factory.written_text();
    assert_eq!(&typed[typed_before.len()..], "\x05\x15tail -f syslog\r");

    // The menu's 复制.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(CopyCommand("ls -l".into())), cx)
    });
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("ls -l".into())
    );
}

#[gpui_kit::test]
async fn a_command_does_not_go_to_a_terminal_not_connected(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::answering(&[HISTORY]));
    let handle = open_history(cx, factory.clone());
    wait_for_label(cx, handle, "history-summary", "共 3 条 · ~/.bash_history").await;
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(
            Box::new(DisconnectTerminal(RemoteTerminalId(INITIAL_WEB_TERMINAL))),
            cx,
        )
    });
    let typed_before = factory.written_text();
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(
            Box::new(EnterCommand {
                command: "ls -l".into(),
                run: true,
            }),
            cx,
        )
    });
    // Said in a notification, and nothing typed.
    in_frame(cx, handle, |window, cx| {
        assert_eq!(window.notifications(cx).len(), 1);
    });
    assert_eq!(factory.written_text(), typed_before);
}

/// The history of a login whose shell is zsh, as oh-my-zsh has it write
/// (with times), then, read again, of one whose shell is fish.
#[gpui_kit::test]
async fn zsh_and_fish_histories_show_with_their_files(cx: &mut TestAppContext) {
    const ZSH: &str = "\
@@found
zsh /home/me/.zsh_history
@@shell
zsh
@@home
/home/me
@@file
/home/me/.zsh_history
@@size
90
@@history
: 1727846400:0;ls -l
: 1727846460:2;for f in *.log\\
do gzip $f\\
done
: 1727846520:0;ls -l
";
    const FISH: &str = "\
@@found
fish /home/me/.local/share/fish/fish_history
@@shell
fish
@@home
/home/me
@@file
/home/me/.local/share/fish/fish_history
@@size
60
@@history
- cmd: git status
  when: 1727846400
";
    let factory = Arc::new(FakeTerminalFactory::answering(&[ZSH, FISH]));
    let handle = open_history(cx, factory.clone());
    wait_for_label(cx, handle, "history-summary", "共 2 条 · ~/.zsh_history").await;
    in_frame(cx, handle, |window, _| {
        let label = window
            .find(entry("for f in *.log\ndo gzip $f\ndone"))
            .label()
            .unwrap()
            .to_string();
        assert!(
            label.starts_with("for f in *.log ↵ do gzip $f ↵ done · "),
            "{label}"
        );
        assert!(
            window
                .find(entry("ls -l"))
                .label()
                .unwrap()
                .ends_with(" · 执行 2 次")
        );
        // zsh writes as it goes when told to, as oh-my-zsh tells it.
        let note = window.find("history-note").label().unwrap().to_string();
        assert!(note.contains("SHARE_HISTORY"), "{note}");
    });

    // fish writes each command as it runs: nothing to explain.
    in_frame(cx, handle, |window, cx| window.click("history-refresh", cx));
    wait_for_label(
        cx,
        handle,
        "history-summary",
        "共 1 条 · ~/.local/share/fish/fish_history",
    )
    .await;
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(entry("git status")).is_some());
        assert!(window.try_find("history-note").is_none());
    });
}

/// A host with history files of more than one shell lists them on the
/// file's name: the one picked is read, and the host keeps it.
#[gpui_kit::test]
async fn another_history_file_can_be_picked_and_the_host_keeps_it(cx: &mut TestAppContext) {
    const FOUND: &str = "@@found\nbash /root/.bash_history\nzsh /root/.zsh_history\n";
    let bash = format!(
        "{FOUND}@@shell\nbash\n@@home\n/root\n@@file\n/root/.bash_history\n\
         @@size\n3\n@@history\nls\n"
    );
    let zsh = format!(
        "{FOUND}@@shell\nzsh\n@@home\n/root\n@@file\n/root/.zsh_history\n\
         @@size\n40\n@@history\n: 1727846400:0;git status\n: 1727846460:0;make\n"
    );
    let factory = Arc::new(FakeTerminalFactory::answering(&[&bash, &zsh]));
    let (handle, workspace) = open_history_in(cx, factory.clone());
    wait_for_label(cx, handle, "history-summary", "共 1 条 · ~/.bash_history").await;
    in_frame(cx, handle, |window, _| {
        assert!(window.find("history-file").visible());
    });
    // Nothing picked yet: the one found by itself.
    assert!(factory.exec_commands()[0].contains("w=;"));

    // What the list's item dispatches.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ChooseHistoryFile("~/.zsh_history".into())), cx)
    });
    wait_for_label(cx, handle, "history-summary", "共 2 条 · ~/.zsh_history").await;
    assert!(factory.exec_commands()[1].contains("w=\"$HOME/.zsh_history\";"));
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(entry("git status")).is_some());
    });
    let kept = cx.update(|cx| {
        workspace
            .read(cx)
            .store()
            .read(cx)
            .host(HostId(WEB_01))
            .unwrap()
            .history_file
            .clone()
    });
    assert_eq!(kept.as_deref(), Some("~/.zsh_history"));

    // The same again: nothing to read again.
    in_frame(cx, handle, |window, cx| {
        window.dispatch_action(Box::new(ChooseHistoryFile("~/.zsh_history".into())), cx)
    });
    cx.run_until_parked();
    assert_eq!(factory.exec_count(), 2);
}

#[gpui_kit::test]
async fn a_host_without_a_history_file_says_so(cx: &mut TestAppContext) {
    let factory = Arc::new(FakeTerminalFactory::answering(&["@@missing\n"]));
    let handle = open_history(cx, factory);
    // Asked again once the shell runs.
    wait_for_label(
        cx,
        handle,
        "history-message",
        "这台主机上还没有历史命令：没有找到 bash、zsh 或 fish 的历史文件。bash 和 zsh 一般在退出时才写入。",
    )
    .await;
}

#[gpui_kit::test]
fn the_history_is_not_offered_on_windows(cx: &mut TestAppContext) {
    let mut store = HostStore::seed();
    store.set_host_os_unnotified(HostId(WEB_01), Some(HostOs::Windows));
    let (handle, _) = open_workspace_with_store(cx, store);
    in_frame(cx, handle, |window, cx| {
        window.click(("terminal-tab", INITIAL_WEB_TERMINAL), cx)
    });
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("tool-history").is_none());
        assert!(window.find("tool-snippets").visible());
    });
}
