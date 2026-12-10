//! 允许旧算法 a click away (issue #4): a remote terminal or an SFTP tab
//! whose server has nothing newer than the old algorithms the login did not
//! offer says so with a button, which allows them for the tab's host and
//! connects again. A saved host keeps it, in its 高级设置; a temporary one
//! (临时连接, 外部连接) has it for its `address:port` on this computer.

use gpui_kit::component::{
    Sizable as _, WindowExt as _, button::Button, notification::Notification,
};
use gpui_kit::*;

use crate::app::{AllowLegacyAlgorithms, AllowLegacyAlgorithmsInExplorer};
use crate::explorer::ExplorerId;
use crate::host::HostId;
use crate::i18n::t;
use crate::terminal::RemoteTerminalId;

use super::Workspace;
use super::closing::Ask;

/// The tab whose server has only old algorithms.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LegacyTab {
    Terminal(RemoteTerminalId),
    Explorer(ExplorerId),
}

/// Marks a tab's notification that its server has only old algorithms, so
/// failing again replaces it, and allowing them takes it away.
struct LegacyAlgorithmsNotification;

impl LegacyTab {
    /// Its notification's key.
    fn key(self) -> SharedString {
        match self {
            LegacyTab::Terminal(id) => format!("terminal-{}", id.0),
            LegacyTab::Explorer(id) => format!("sftp-{}", id.0),
        }
        .into()
    }
}

impl Workspace {
    /// Say that `tab`'s server has only old algorithms, with the button
    /// that allows them.
    pub(super) fn offer_legacy_algorithms(
        &mut self,
        tab: LegacyTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = match tab {
            LegacyTab::Terminal(id) => match self.terminals.get(&id) {
                Some(panel) => panel.read(cx).host().name.clone(),
                None => return,
            },
            LegacyTab::Explorer(id) => match self.explorers.get(&id) {
                Some(panel) => panel.read(cx).host().name.clone(),
                None => return,
            },
        };
        let dispatch = self.focus_handle.clone();
        window.push_notification(
            Notification::warning(t!("workspace.legacy_algorithms.message", name = name))
                .id1::<LegacyAlgorithmsNotification>(tab.key())
                .title(t!("workspace.legacy_algorithms.title"))
                .action(move |_, _, _| {
                    let dispatch = dispatch.clone();
                    Button::new("allow-legacy-algorithms")
                        .outline()
                        .small()
                        .label(t!("workspace.legacy_algorithms.allow"))
                        .on_click(move |_, window, cx| match tab {
                            LegacyTab::Terminal(id) => {
                                dispatch.dispatch_action(&AllowLegacyAlgorithms(id), window, cx)
                            }
                            LegacyTab::Explorer(id) => dispatch.dispatch_action(
                                &AllowLegacyAlgorithmsInExplorer(id),
                                window,
                                cx,
                            ),
                        })
                }),
            cx,
        );
    }

    /// Allow them for `tab`'s `host`, which may be gone by now, and take
    /// the tab's notification away.
    fn allow_legacy_algorithms(
        &mut self,
        tab: LegacyTab,
        host: HostId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.remove_notification1::<LegacyAlgorithmsNotification>(tab.key(), cx);
        self.store
            .update(cx, |store, cx| store.allow_legacy_algorithms(host, cx));
    }

    pub(super) fn on_allow_legacy_algorithms(
        &mut self,
        action: &AllowLegacyAlgorithms,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let terminal = action.0;
        let Some(panel) = self.terminals.get(&terminal).cloned() else {
            return;
        };
        let host = panel.read(cx).host().id;
        self.allow_legacy_algorithms(LegacyTab::Terminal(terminal), host, window, cx);
        self.cancel_prompts_for_terminal(terminal, window, cx);
        // The tab connects as it was opened, the old algorithms offered.
        panel.update(cx, |panel, cx| {
            panel.reconnect_allowing_legacy_algorithms(window, cx)
        });
    }

    /// An SFTP tab's login is its engine's for good: a new tab takes its
    /// place, with the host as the store has it now.
    pub(super) fn on_allow_legacy_algorithms_in_explorer(
        &mut self,
        action: &AllowLegacyAlgorithmsInExplorer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = action.0;
        let Some((host, remembered)) = self.explorers.get(&old).map(|panel| {
            let panel = panel.read(cx);
            (panel.host_id(), panel.remembered().copy())
        }) else {
            return;
        };
        self.allow_legacy_algorithms(LegacyTab::Explorer(old), host, window, cx);
        // Opened first: a temporary host goes with its last tab.
        self.open_explorer(host, remembered, window, cx);
        self.close_explorer(old, Ask::Losses, window, cx);
    }
}
