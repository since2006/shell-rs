//! The commands of several hosts selected in the host tree (issue #201):
//! connect, copy their addresses or ids, and delete, each once for all.

use std::rc::Rc;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use super::Workspace;
use crate::app::{ConnectHosts, CopyHostAddresses, CopyHostIds, DeleteHosts};
use crate::host::{Dependents, Host, HostId, confirm_connect_hosts, confirm_delete_hosts};
use crate::i18n::tn;

/// How many hosts connect without asking first.
const CONNECT_WITHOUT_ASKING: usize = 10;

impl Workspace {
    pub(super) fn on_connect_hosts(
        &mut self,
        action: &ConnectHosts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hosts = action.0.clone();
        if hosts.len() <= CONNECT_WITHOUT_ASKING {
            self.connect_hosts(&hosts, window, cx);
            return;
        }
        let this = cx.weak_entity();
        confirm_connect_hosts(
            hosts.len(),
            move |window, cx| {
                let _ = this.update(cx, |this, cx| this.connect_hosts(&hosts, window, cx));
            },
            window,
            cx,
        );
    }

    fn connect_hosts(&mut self, hosts: &[HostId], window: &mut Window, cx: &mut Context<Self>) {
        for host in hosts {
            self.connect_host(*host, window, cx);
        }
    }

    /// One a line, for a script or another tool to read. Serial hosts have
    /// none.
    pub(super) fn on_copy_host_addresses(
        &mut self,
        action: &CopyHostAddresses,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let addresses = self.lines_of(&action.0, cx, |host| {
            host.kind().has_address().then(|| host.address.to_string())
        });
        copy_lines(
            &addresses,
            tn!("workspace.copied_addresses", addresses.len()),
            window,
            cx,
        );
    }

    pub(super) fn on_copy_host_ids(
        &mut self,
        action: &CopyHostIds,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids = self.lines_of(&action.0, cx, |host| Some(host.public_id.to_string()));
        copy_lines(&ids, tn!("workspace.copied_ids", ids.len()), window, cx);
    }

    fn lines_of(
        &self,
        hosts: &[HostId],
        cx: &App,
        line: impl Fn(&Host) -> Option<String>,
    ) -> Vec<String> {
        let store = self.store.read(cx);
        hosts
            .iter()
            .filter_map(|id| line(store.host(*id)?))
            .collect()
    }

    pub(super) fn on_delete_hosts(
        &mut self,
        action: &DeleteHosts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let store = self.store.read(cx);
        // Saved hosts only, as with one.
        let hosts: Vec<HostId> = store
            .hosts()
            .iter()
            .map(|host| host.id)
            .filter(|id| action.0.contains(id))
            .collect();
        if hosts.is_empty() {
            return;
        }
        let dependents = Dependents {
            forwards: hosts.iter().map(|id| store.forwards_of(*id).count()).sum(),
            jump_users: store.jump_users(&hosts),
        };
        let this = cx.weak_entity();
        confirm_delete_hosts(
            hosts.len(),
            dependents,
            Rc::new(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.remove_hosts(&hosts, cx));
            }),
            window,
            cx,
        );
    }

    /// Their open tabs stay, as with one.
    fn remove_hosts(&mut self, hosts: &[HostId], cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.in_one_transaction(cx, |store, cx| {
                for host in hosts {
                    store.remove(*host, cx);
                }
            })
        });
    }
}

fn copy_lines(lines: &[String], copied: SharedString, window: &mut Window, cx: &mut App) {
    if lines.is_empty() {
        return;
    }
    cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
    window.push_notification(Notification::success(copied), cx);
}
