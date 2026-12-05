//! 导出为 SSH 配置: the saved SSH hosts, or a group's, written as an
//! OpenSSH config file where the user picks in the system's save panel
//! (Downloads at first), and what came of it.

use std::path::Path;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use super::Workspace;
use crate::analytics::Counter;
use crate::app::{ExportGroupSshConfig, ExportSshConfig};
use crate::host::export::{ExportWords, hosts_to_export, ssh_config};
use crate::host::{GroupId, ProxyKind, join_sentences};
use crate::i18n::{t, tn};

impl Workspace {
    pub(super) fn on_export_ssh_config(
        &mut self,
        _: &ExportSshConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.export_ssh_config(None, window, cx);
    }

    pub(super) fn on_export_group_ssh_config(
        &mut self,
        action: &ExportGroupSshConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.export_ssh_config(Some(action.0), window, cx);
    }

    /// Write the file now, from the store as it is, and ask where it goes.
    fn export_ssh_config(
        &mut self,
        group: Option<GroupId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let store = self.store.read(cx);
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        let header = [
            t!("host.export.header.title", date = date).to_string(),
            t!("host.export.header.contents").to_string(),
        ];
        let proxy = |kind: ProxyKind, host: &str, port: u16| {
            let address = format!("{host}:{port}");
            match kind {
                ProxyKind::Http => t!("host.export.proxy.http", address = address),
                ProxyKind::Socks5 => t!("host.export.proxy.socks5", address = address),
            }
            .to_string()
        };
        let exported = ssh_config(
            store,
            &hosts_to_export(store, group),
            &ExportWords {
                header: &header,
                proxy: &proxy,
            },
        );
        if exported.hosts == 0 {
            window.push_notification(Notification::warning(t!("host.export.nothing")), cx);
            return;
        }
        let name = match group.and_then(|group| store.group(group)) {
            Some(group) => format!("shellrs-{}.conf", file_stem(&group.name)),
            None => "shellrs-hosts.conf".to_string(),
        };
        let folder = self.local_directory_provider.downloads();
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = chosen.await.ok().and_then(Result::ok).flatten() else {
                return;
            };
            // A network folder may take its time: not on the window's
            // thread.
            let written = cx
                .background_spawn({
                    let path = path.clone();
                    let text = exported.text.clone();
                    async move { std::fs::write(path, text) }
                })
                .await;
            this.update_in(cx, |this, window, cx| match written {
                Ok(()) => {
                    this.count(Counter::ExportSshConfig);
                    let mut said = vec![t!("host.export.saved_to", path = shown(&path))];
                    if exported.left_out > 0 {
                        said.push(tn!("host.export.left_out", exported.left_out));
                    }
                    if exported.proxied > 0 {
                        said.push(tn!("host.export.proxied", exported.proxied));
                    }
                    let message = join_sentences(said).unwrap_or_default();
                    window.push_notification(
                        Notification::success(message)
                            .title(tn!("host.export.done", exported.hosts)),
                        cx,
                    );
                }
                Err(error) => window.push_notification(
                    Notification::error(t!(
                        "host.export.failed",
                        path = shown(&path),
                        error = error.to_string()
                    )),
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }
}

/// A group's name as part of a file name: what a file name cannot hold
/// becomes `-`.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .trim()
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            character if character.is_whitespace() || character.is_control() => '-',
            character => character,
        })
        .collect();
    match stem.trim_matches('-') {
        "" => "hosts".to_string(),
        stem => stem.to_string(),
    }
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
