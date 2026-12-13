//! The file lists' terminal commands (issue #198): 在新终端中打开 on an SFTP
//! tab, a new terminal tab whose shell starts in the folder, as WinSCP's
//! 在 PuTTY 中打开; 在终端中打开 and 插入路径 in the right sidebar's 文件,
//! typed into the terminal beside it, as 命令片段 types.

use std::path::PathBuf;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use crate::explorer::ExplorerId;
use crate::i18n::t;
use crate::terminal::{ReportedDirectory, TerminalCopy, TerminalView, typed_paths};

use super::Workspace;

impl Workspace {
    /// 在新终端中打开 on an SFTP tab: the host's terminal for the remote
    /// side, logging in with what the tab's connection was typed, as 打开
    /// SFTP from a terminal does the other way; this computer's for the
    /// local side. 在终端中打开 in a remote terminal's 文件: `cd` there in
    /// that terminal.
    pub(super) fn open_in_terminal(
        &mut self,
        explorer: ExplorerId,
        remote: bool,
        folder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(terminal) = self.sidebar_terminal(explorer) {
            let Some(panel) = self.terminals.get(&terminal) else {
                return;
            };
            let view = panel.read(cx).terminal().clone();
            let directory = ReportedDirectory {
                host: None,
                path: folder.to_string(),
            };
            if let Some(command) = directory.cd_command() {
                type_into(&view, &command, true, window, cx);
            }
            return;
        }
        // A local terminal's 文件 offers none.
        if self.local_files_terminal(explorer).is_some() {
            return;
        }
        if !remote {
            self.open_local_terminal_in(PathBuf::from(folder), window, cx);
            return;
        }
        let Some(panel) = self.explorers.get(&explorer) else {
            return;
        };
        let panel = panel.read(cx);
        let (host_id, remembered) = (panel.host_id(), panel.remembered().copy());
        let copy = TerminalCopy::in_folder(self.store.read(cx), host_id, remembered, folder.into());
        if let Some(copy) = copy {
            self.open_remote_terminal(host_id, Some(copy), None, window, cx);
        }
    }

    /// 插入路径 in the right sidebar's 文件: the paths onto the input line
    /// of the terminal beside it, without Enter, each one word to its shell.
    pub(super) fn insert_paths(
        &mut self,
        explorer: ExplorerId,
        paths: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let (view, on_host) = if let Some(terminal) = self.sidebar_terminal(explorer) {
            let Some(panel) = self.terminals.get(&terminal) else {
                return;
            };
            (panel.read(cx).terminal().clone(), true)
        } else if let Some(terminal) = self.local_files_terminal(explorer) {
            let Some(panel) = self.local_terminals.get(&terminal) else {
                return;
            };
            (panel.read(cx).terminal().clone(), false)
        } else {
            return;
        };
        type_into(&view, &typed_paths(paths, on_host), false, window, cx);
    }
}

/// `text` onto the terminal's input line, with `run` run: the terminal
/// takes the keyboard, to carry on. Why not, when a full-screen program has
/// the keys or the shell has ended, is a notification.
fn type_into(
    view: &Entity<TerminalView>,
    text: &str,
    run: bool,
    window: &mut Window,
    cx: &mut App,
) {
    // A `cd` takes the place of what is typed; a path goes where the
    // cursor is.
    match view.update(cx, |view, cx| view.enter_command(text, run, run, cx)) {
        Ok(()) => {
            let focus = view.read(cx).focus_handle();
            window.focus(&focus, cx);
        }
        Err(why) => {
            let message = if run {
                t!("explorer.terminal.open_failed", error = why)
            } else {
                t!("explorer.terminal.insert_failed", error = why)
            };
            window.push_notification(Notification::error(message), cx);
        }
    }
}
