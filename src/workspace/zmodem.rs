//! File transfers in a terminal: the files or the folder the user chooses
//! when `rz` or `sz` starts on the other end, files dropped on a remote
//! terminal, and the XMODEM and YMODEM transfers the user starts from the
//! terminal's menu.

use std::path::PathBuf;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use super::Workspace;
use crate::analytics::Counter;
use crate::app::{CenterTab, ReceiveWithXmodem, ReceiveWithYmodem, SendWithXmodem, SendWithYmodem};
use crate::i18n::t;
use crate::terminal::{ModemTransfer, RemoteTerminalId, TransferDirection, ZmodemReply};

/// Which of the terminal menu's 传输文件 the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModemChoice {
    XmodemSend,
    YmodemSend,
    XmodemReceive,
    YmodemReceive,
}

impl ModemChoice {
    /// The transfer of what the user chose in the system's picker, if
    /// anything.
    fn transfer(self, mut chosen: Vec<PathBuf>) -> Option<ModemTransfer> {
        if chosen.is_empty() {
            return None;
        }
        Some(match self {
            Self::XmodemSend => ModemTransfer::XmodemSend(chosen.swap_remove(0)),
            Self::YmodemSend => ModemTransfer::YmodemSend(chosen),
            Self::XmodemReceive => ModemTransfer::XmodemReceive(chosen.swap_remove(0)),
            Self::YmodemReceive => ModemTransfer::YmodemReceive(chosen.swap_remove(0)),
        })
    }

    fn counter(self) -> Counter {
        match self {
            Self::XmodemSend => Counter::XmodemUpload,
            Self::YmodemSend => Counter::YmodemUpload,
            Self::XmodemReceive => Counter::XmodemDownload,
            Self::YmodemReceive => Counter::YmodemDownload,
        }
    }
}

impl Workspace {
    /// `rz` or `sz` started in the terminal of `tab`: the system's picker
    /// for the files to upload, or the folder to download into. Choosing
    /// nothing cancels the transfer.
    pub(super) fn ask_zmodem(
        &mut self,
        tab: CenterTab,
        direction: TransferDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = match direction {
            TransferDirection::Upload => PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: Some(t!("workspace.zmodem.choose_files")),
            },
            TransferDirection::Download => PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(t!("workspace.transfer.choose_folder")),
            },
        };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
                .unwrap_or_default();
            this.update(cx, |this, cx| {
                let reply = match (direction, chosen.first()) {
                    (_, None) => ZmodemReply::Declined,
                    (TransferDirection::Upload, Some(_)) => {
                        this.count(Counter::ZmodemUpload);
                        ZmodemReply::Files(chosen)
                    }
                    (TransferDirection::Download, Some(folder)) => {
                        this.count(Counter::ZmodemDownload);
                        ZmodemReply::Folder(folder.clone())
                    }
                };
                this.reply_zmodem(tab, reply, cx);
            })
            .ok();
        })
        .detach();
    }

    fn reply_zmodem(&self, tab: CenterTab, reply: ZmodemReply, cx: &App) {
        match tab {
            CenterTab::Terminal(id) => {
                if let Some(panel) = self.terminals.get(&id) {
                    panel.read(cx).zmodem_reply(reply, cx);
                }
            }
            CenterTab::LocalTerminal(id) => {
                if let Some(panel) = self.local_terminals.get(&id) {
                    panel.read(cx).zmodem_reply(reply, cx);
                }
            }
            _ => {}
        }
    }

    /// Files dropped on a remote terminal: uploaded by the `rz` typed for
    /// them. Folders are left out, which ZMODEM cannot send.
    pub(super) fn upload_dropped(
        &mut self,
        id: RemoteTerminalId,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.terminals.get(&id).cloned() else {
            return;
        };
        let files: Vec<PathBuf> = paths
            .iter()
            .filter(|path| path.is_file())
            .cloned()
            .collect();
        let uploaded = if files.is_empty() {
            Err(t!("workspace.zmodem.files_only"))
        } else {
            panel.update(cx, |panel, cx| panel.upload_dropped(files, cx))
        };
        match uploaded {
            Ok(()) => self.count(Counter::ZmodemUpload),
            Err(message) => window.push_notification(Notification::warning(message), cx),
        }
    }

    pub(super) fn on_send_with_xmodem(
        &mut self,
        _: &SendWithXmodem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_modem(ModemChoice::XmodemSend, window, cx);
    }

    pub(super) fn on_send_with_ymodem(
        &mut self,
        _: &SendWithYmodem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_modem(ModemChoice::YmodemSend, window, cx);
    }

    pub(super) fn on_receive_with_xmodem(
        &mut self,
        _: &ReceiveWithXmodem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_modem(ModemChoice::XmodemReceive, window, cx);
    }

    pub(super) fn on_receive_with_ymodem(
        &mut self,
        _: &ReceiveWithYmodem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_modem(ModemChoice::YmodemReceive, window, cx);
    }

    /// 传输文件 in the active terminal's menu: the system's picker for the
    /// files to send (XMODEM takes one), the folder YMODEM receives into,
    /// or the file XMODEM does (it sends no name), and the transfer then.
    /// Choosing nothing starts nothing.
    fn start_modem(&mut self, choice: ModemChoice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = self.active_terminal(cx) else {
            return;
        };
        let terminal = terminal.downgrade();
        let (paths, new_path) = match choice {
            ModemChoice::XmodemReceive => {
                let folder = self.local_directory_provider.downloads();
                (None, Some(cx.prompt_for_new_path(&folder, None)))
            }
            ModemChoice::YmodemReceive => (
                Some(cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(t!("workspace.transfer.choose_folder")),
                })),
                None,
            ),
            ModemChoice::XmodemSend | ModemChoice::YmodemSend => (
                Some(cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: choice == ModemChoice::YmodemSend,
                    prompt: Some(t!("workspace.transfer.send")),
                })),
                None,
            ),
        };
        cx.spawn_in(window, async move |this, cx| {
            let chosen = match (paths, new_path) {
                (Some(paths), _) => paths.await.ok().and_then(Result::ok).flatten(),
                (None, Some(path)) => path
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
                    .map(|path| vec![path]),
                (None, None) => None,
            };
            let Some(transfer) = choice.transfer(chosen.unwrap_or_default()) else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                let started =
                    terminal.update(cx, |terminal, cx| terminal.start_modem(transfer, cx));
                match started {
                    Ok(Ok(())) => this.count(choice.counter()),
                    Ok(Err(message)) => {
                        window.push_notification(Notification::warning(message), cx);
                    }
                    // Its tab closed meanwhile.
                    Err(_) => {}
                }
            })
            .ok();
        })
        .detach();
    }
}
