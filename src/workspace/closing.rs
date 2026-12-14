//! 关闭标签前确认 (issue #205): closing a terminal, local or remote, or an
//! SFTP tab asks first, so a stray click on × ends no session. A close that
//! asks something else anyway (a running transfer, changes not saved yet, a
//! deletion) asks only that.

use std::rc::Rc;

use gpui_kit::*;

use crate::app::{CenterTab, CloseEditor, CloseSettings, CloseStatus};
use crate::host::ConnectionState;
use crate::i18n::t;
use crate::shared::{RenamableTab as _, confirm_danger};
use crate::terminal::TerminalLifecycle;

use super::workspace_view::Workspace;

/// What closing a tab still has to ask about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// The user closes the tab: 关闭标签前确认, and what `Losses` asks.
    Everything,
    /// The close itself is agreed to, or not the user's own: running
    /// transfers, and changes not saved yet.
    Losses,
    /// The changes not saved yet were asked about too: running transfers.
    Transfers,
}

impl Workspace {
    /// Close one center tab through its own close path, so an explorer that
    /// is uploading still asks first.
    pub(super) fn close_center_tab(
        &mut self,
        tab: CenterTab,
        ask: Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match tab {
            CenterTab::Terminal(id) => self.close_terminal(id, ask, window, cx),
            CenterTab::Explorer(id) => self.close_explorer(id, ask, window, cx),
            CenterTab::LocalTerminal(id) => self.close_local_terminal(id, ask, window, cx),
            CenterTab::Settings => self.on_close_settings(&CloseSettings, window, cx),
            CenterTab::Status => self.on_close_status(&CloseStatus, window, cx),
            CenterTab::Editor(id) if ask == Ask::Transfers => self.remove_editor(id, window, cx),
            CenterTab::Editor(id) => self.on_close_editor(&CloseEditor(id), window, cx),
        }
    }

    /// Whether closing `tab` asks for being a terminal or an SFTP tab.
    pub(super) fn confirms_closing(&self, tab: CenterTab, cx: &App) -> bool {
        matches!(
            tab,
            CenterTab::Terminal(_) | CenterTab::LocalTerminal(_) | CenterTab::Explorer(_)
        ) && self
            .settings()
            .read(cx)
            .settings()
            .terminal_interaction
            .confirm_close
    }

    /// Ask before closing a terminal or an SFTP tab, if that is still to be
    /// asked. `false` when there is nothing to ask. Any such tab counts,
    /// ended or not, as with 退出前确认: the rule reads plainly.
    pub(super) fn confirm_closing(
        &mut self,
        tab: CenterTab,
        ask: Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if ask != Ask::Everything || !self.confirms_closing(tab, cx) {
            return false;
        }
        let Some(name) = self.session_tab_title(tab, cx) else {
            return false;
        };
        let note = self.has_session(tab, cx).then(|| match tab {
            CenterTab::Explorer(_) => t!("workspace.close_tab.sftp_note"),
            _ => t!("workspace.close_tab.terminal_note"),
        });
        let this = cx.weak_entity();
        confirm_danger(
            t!("workspace.close_tab.title", name = name),
            note,
            t!("common.close"),
            Rc::new(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.close_center_tab(tab, Ask::Losses, window, cx)
                });
            }),
            window,
            cx,
        );
        true
    }

    /// What a terminal or an SFTP tab is called on the tab bar.
    fn session_tab_title(&self, tab: CenterTab, cx: &App) -> Option<SharedString> {
        match tab {
            CenterTab::Terminal(id) => Some(self.terminals.get(&id)?.read(cx).tab_title(cx)),
            CenterTab::Explorer(id) => Some(self.explorers.get(&id)?.read(cx).tab_title(cx)),
            CenterTab::LocalTerminal(id) => {
                Some(self.local_terminals.get(&id)?.read(cx).display_title(cx))
            }
            CenterTab::Settings | CenterTab::Editor(_) | CenterTab::Status => None,
        }
    }

    /// Whether closing `tab` ends something: a connection, up or on its
    /// way, or a local shell.
    pub(super) fn has_session(&self, tab: CenterTab, cx: &App) -> bool {
        match tab {
            CenterTab::Terminal(id) => self.terminals.get(&id).is_some_and(|panel| {
                panel.read(cx).connection_state(cx) != ConnectionState::Disconnected
            }),
            CenterTab::Explorer(id) => self.explorers.get(&id).is_some_and(|panel| {
                panel.read(cx).connection_state() != ConnectionState::Disconnected
            }),
            CenterTab::LocalTerminal(id) => self.local_terminals.get(&id).is_some_and(|panel| {
                matches!(
                    panel.read(cx).status(cx).lifecycle(),
                    TerminalLifecycle::Starting | TerminalLifecycle::Running
                )
            }),
            CenterTab::Settings | CenterTab::Editor(_) | CenterTab::Status => false,
        }
    }
}
