//! The workspace's share of 导入: opening the import dialog for a source,
//! and what follows an import.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use crate::analytics::Counter;
use crate::app::{
    ImportElecterm, ImportJumpServer, ImportKnownHosts, ImportMobaXterm, ImportSecureCrt,
    ImportSshConfig, ImportTabby, ImportXshell, SyncJumpServer,
};
use crate::host::{ImportOutcome, ImportSource, open_import_dialog};
use crate::i18n::{t, tn};
use crate::jumpserver::{
    ApiFetch, ImportOutcome as JumpServerOutcome, SyncOutcome as JumpServerSyncOutcome,
    open_jumpserver_import_dialog, open_jumpserver_sync_dialog,
};

use super::workspace_view::Workspace;

impl Workspace {
    pub(super) fn on_import_ssh_config(
        &mut self,
        _: &ImportSshConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_import(ImportSource::SshConfig, window, cx);
    }

    pub(super) fn on_import_known_hosts(
        &mut self,
        _: &ImportKnownHosts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_import(ImportSource::KnownHosts, window, cx);
    }

    pub(super) fn on_import_tabby(
        &mut self,
        _: &ImportTabby,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_import(ImportSource::Tabby, window, cx);
    }

    pub(super) fn on_import_xshell(
        &mut self,
        _: &ImportXshell,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_import(ImportSource::Xshell, window, cx);
    }

    pub(super) fn on_import_mobaxterm(
        &mut self,
        _: &ImportMobaXterm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_import(ImportSource::MobaXterm, window, cx);
    }

    pub(super) fn on_import_securecrt(
        &mut self,
        _: &ImportSecureCrt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_import(ImportSource::SecureCrt, window, cx);
    }

    /// 从 JumpServer 导入…: the wizard reads the bastion through the real
    /// API; tests open it with a fetcher of their own.
    pub(super) fn on_import_jumpserver(
        &mut self,
        _: &ImportJumpServer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_jumpserver_import(std::sync::Arc::new(ApiFetch), window, cx);
    }

    /// Open the wizard with `fetcher` reading the bastion.
    pub fn open_jumpserver_import(
        &mut self,
        fetcher: std::sync::Arc<dyn crate::jumpserver::JumpServerFetch>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = cx.entity().downgrade();
        let on_imported = Rc::new(
            move |outcome: JumpServerOutcome, window: &mut Window, cx: &mut App| {
                workspace
                    .update(cx, |workspace, cx| {
                        workspace.jumpserver_imported(outcome, window, cx)
                    })
                    .ok();
            },
        );
        let return_focus = self.host_panel.read(cx).focus_handle(cx);
        open_jumpserver_import_dialog(
            self.store.clone(),
            fetcher,
            on_imported,
            return_focus,
            window,
            cx,
        );
    }

    /// Count a JumpServer import and say what it added. A write that failed
    /// has said so already; success is not claimed on top of it.
    fn jumpserver_imported(
        &mut self,
        outcome: JumpServerOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if outcome.hosts == 0 {
            return;
        }
        self.count(Counter::ImportJumpServer);
        if outcome.failed {
            return;
        }
        window.push_notification(
            Notification::success(tn!("jumpserver.import.done", outcome.hosts))
                .title(t!("jumpserver.title")),
            cx,
        );
    }

    /// 从 JumpServer 同步…: reads a saved source again and brings its hosts
    /// in line with the bastion; tests open it with a fetcher of their own.
    pub(super) fn on_sync_jumpserver(
        &mut self,
        _: &SyncJumpServer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_jumpserver_sync(std::sync::Arc::new(ApiFetch), window, cx);
    }

    /// Open the sync dialog with `fetcher` reading the bastion.
    pub fn open_jumpserver_sync(
        &mut self,
        fetcher: std::sync::Arc<dyn crate::jumpserver::JumpServerFetch>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = cx.entity().downgrade();
        let on_synced = Rc::new(
            move |outcome: JumpServerSyncOutcome, window: &mut Window, cx: &mut App| {
                workspace
                    .update(cx, |workspace, cx| {
                        workspace.jumpserver_synced(outcome, window, cx)
                    })
                    .ok();
            },
        );
        let return_focus = self.host_panel.read(cx).focus_handle(cx);
        open_jumpserver_sync_dialog(
            self.store.clone(),
            fetcher,
            on_synced,
            return_focus,
            window,
            cx,
        );
    }

    /// Count a JumpServer sync and say what it changed. A write that failed
    /// has said so already; success is not claimed on top of it.
    fn jumpserver_synced(
        &mut self,
        outcome: JumpServerSyncOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if outcome.added + outcome.updated + outcome.removed == 0 {
            return;
        }
        self.count(Counter::SyncJumpServer);
        if outcome.failed {
            return;
        }
        window.push_notification(
            Notification::success(t!(
                "jumpserver.sync.done",
                added = outcome.added.to_string(),
                updated = outcome.updated.to_string(),
                removed = outcome.removed.to_string()
            ))
            .title(t!("jumpserver.sync.title")),
            cx,
        );
    }

    pub(super) fn on_import_electerm(
        &mut self,
        _: &ImportElecterm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_import(ImportSource::Electerm, window, cx);
    }

    /// Where 导入 reads from: tests point it at a temporary directory.
    pub fn set_ssh_dir(&mut self, ssh_dir: Option<PathBuf>) {
        self.ssh_dir = ssh_dir;
    }

    fn open_import(&mut self, source: ImportSource, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = cx.entity().downgrade();
        let on_imported = Rc::new(
            move |outcome: ImportOutcome, window: &mut Window, cx: &mut App| {
                workspace
                    .update(cx, |workspace, cx| workspace.imported(outcome, window, cx))
                    .ok();
            },
        );
        let return_focus = self.host_panel.read(cx).focus_handle(cx);
        open_import_dialog(
            source,
            self.ssh_dir.clone(),
            self.store.clone(),
            on_imported,
            return_focus,
            window,
            cx,
        );
    }

    /// Count an import and say what it added. A write that failed has
    /// said so already; success is not claimed on top of it.
    fn imported(&mut self, outcome: ImportOutcome, window: &mut Window, cx: &mut Context<Self>) {
        if outcome.hosts == 0 {
            return;
        }
        self.count(match outcome.source {
            ImportSource::SshConfig => Counter::ImportSshConfig,
            ImportSource::KnownHosts => Counter::ImportKnownHosts,
            ImportSource::Tabby => Counter::ImportTabby,
            ImportSource::Xshell => Counter::ImportXshell,
            ImportSource::MobaXterm => Counter::ImportMobaXterm,
            ImportSource::SecureCrt => Counter::ImportSecureCrt,
            ImportSource::Electerm => Counter::ImportElecterm,
        });
        if outcome.failed {
            return;
        }
        let title = tn!("host.import.done", outcome.hosts);
        let notification = match outcome.credentials {
            0 => Notification::success(title),
            credentials => {
                Notification::success(tn!("host.import.new_credentials", credentials)).title(title)
            }
        };
        window.push_notification(notification, cx);
    }
}
