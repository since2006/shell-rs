//! The workspace's share of the links ShellRS is opened with (外部连接):
//! a bastion host runs `ShellRS ssh://user@host:port`, or with an Xshell
//! session file, the way it runs Xshell, or `ShellRS sftp://…`, the way it
//! runs WinSCP, and ShellRS connects without saving the host. The host
//! goes with its last tab.
//! And the folders it is opened with on macOS, from Finder.

use gpui_kit::component::{WindowExt as _, dock::DockPlacement, notification::Notification};
use gpui_kit::*;

use crate::analytics::Counter;
use crate::cli::OpenLink;
use crate::connection::RememberedSecrets;
use crate::host::{HostId, LinkKind, SshLink};
use crate::i18n::t;

use super::workspace_view::Workspace;

impl Workspace {
    /// Connect to what `link` names in a tab of its own across the window,
    /// a terminal or an SFTP tab by the link's scheme, a terminal for a
    /// session file, or say what is wrong with it.
    pub fn open_link(&mut self, link: OpenLink, window: &mut Window, cx: &mut Context<Self>) {
        if crate::app_lock::is_locked(cx) {
            self.locked_links.push(link);
            return;
        }
        let tab = link.tab.as_deref();
        let read = match &link.session {
            Some(session) => SshLink::from_session_file(session, tab),
            None => SshLink::parse(&link.url, tab),
        };
        match read {
            Ok(link) => {
                let kind = link.kind;
                let host = self
                    .store
                    .update(cx, |store, cx| store.insert_external(link, cx));
                match kind {
                    LinkKind::Ssh => self.connect_host(host, window, cx),
                    LinkKind::Sftp => {
                        self.open_explorer(host, RememberedSecrets::default(), window, cx)
                    }
                }
                // The tab is what the bastion host opened ShellRS for: the
                // hosts make way, as with ⌘B, which brings them back.
                if self.dock_area.read(cx).is_dock_open(DockPlacement::Left) {
                    self.toggle_sidebar(window, cx);
                }
            }
            Err(problem) => {
                let title = if link.session.is_some() {
                    t!("workspace.link.open_session_failed")
                } else {
                    t!("workspace.link.open_failed")
                };
                window.push_notification(Notification::error(problem).title(title), cx);
            }
        }
    }

    /// A local terminal in each folder the system has asked ShellRS to open
    /// since (issue #146), in front. While the app is locked they wait.
    pub fn open_requested_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if crate::app_lock::is_locked(cx) {
            return;
        }
        let folders = crate::app::take_opened_folders();
        if folders.is_empty() {
            return;
        }
        crate::app::bring_forward(window, cx);
        for folder in folders {
            self.open_local_terminal_in(folder, window, cx);
            self.count(Counter::LocalTerminal);
        }
    }

    /// Forget a temporary host once its last tab has closed, with whatever
    /// it was still asking.
    pub(super) fn forget_unused_temporary_host(
        &mut self,
        host: HostId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.store.read(cx).is_temporary(host) || self.has_tabs(host, cx) {
            return;
        }
        self.cancel_prompts_for_host(host, window, cx);
        self.store
            .update(cx, |store, cx| store.remove_temporary(host, cx));
    }
}

/// Open the link ShellRS was started with, once the window is there: an
/// error notification needs the window's `Root`, which is only in place
/// after the closure building the window returns (see
/// [`super::notify_once_open`]).
pub fn open_link_once_open(
    workspace: &Entity<Workspace>,
    link: OpenLink,
    window: &mut Window,
    cx: &mut App,
) {
    let workspace = workspace.downgrade();
    window.defer(cx, move |window, cx| {
        workspace
            .update(cx, |workspace, cx| workspace.open_link(link, window, cx))
            .ok();
    });
}
