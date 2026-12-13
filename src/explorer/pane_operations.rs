//! Running a confirmed file operation on one pane: remote ones through the
//! SFTP worker, local ones on the background executor. Either way the pane
//! stays busy until the result arrives, then re-reads its directory.

use super::{ExplorerPanel, LoadIntent, NewEntryKind};
use crate::app::{ExplorerAction, ExplorerCommand, ExplorerDispatch as _};
use crate::host::ConnectionState;
use crate::i18n::t;
use crate::sftp::{
    LocalDirectoryProvider, OwnerEdit, PermissionEdit, RemoteOperation, RemotePath, SftpCommand,
    describe_sftp_chain,
};
use anyhow::Result;
use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;
use std::path::{Path, PathBuf};

/// A file operation the user confirmed, with names relative to the pane's
/// current directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaneOperation {
    Delete(Vec<String>),
    Rename {
        from: String,
        to: String,
    },
    Create {
        kind: NewEntryKind,
        name: String,
    },
    /// 属性: permission bits, and on the remote side owner and group.
    Properties {
        names: Vec<String>,
        edit: PermissionEdit,
        owner: OwnerEdit,
        recursive: bool,
        add_x_to_dirs: bool,
    },
    /// The folder 同步浏览 found missing, by its whole path, with the ones
    /// above it.
    CreateFolders {
        path: String,
    },
    /// 新建 › 符号链接…: a link named `name` to `target`, as typed: relative
    /// to the link's folder or absolute (issue #198). Remote side only.
    Link {
        name: String,
        target: String,
    },
    /// 移动到…: the items into the folder `into`, by its whole path.
    Move {
        names: Vec<String>,
        into: String,
    },
}

/// What to do when an operation answers.
pub(super) struct PendingOperation {
    remote: bool,
    /// The title of the notification that says it failed.
    failure: fn() -> SharedString,
    select: Option<String>,
    /// A new file, to open in the editor once it exists (WinSCP does).
    edit: Option<String>,
    /// Paths 查找文件 deleted: its window hears how it went, and says it.
    found: Option<Vec<String>>,
    /// The folder 同步浏览 made, to go into rather than read the pane's
    /// own again.
    sync_folder: Option<String>,
}

impl PaneOperation {
    fn failure_title(&self) -> fn() -> SharedString {
        match self {
            PaneOperation::Delete(_) => || t!("explorer.operation.delete_failed"),
            PaneOperation::Rename { .. } => || t!("explorer.operation.rename_failed"),
            PaneOperation::Create { .. }
            | PaneOperation::CreateFolders { .. }
            | PaneOperation::Link { .. } => || t!("explorer.operation.create_failed"),
            PaneOperation::Move { .. } => || t!("explorer.operation.move_failed"),
            PaneOperation::Properties { owner, .. } if !owner.is_empty() => {
                || t!("explorer.operation.properties_failed")
            }
            PaneOperation::Properties { .. } => || t!("explorer.operation.permissions_failed"),
        }
    }

    /// The row to select after the directory is read again.
    fn result_name(&self) -> Option<String> {
        match self {
            PaneOperation::Rename { to, .. } => Some(to.clone()),
            PaneOperation::Create { name, .. } | PaneOperation::Link { name, .. } => {
                Some(name.clone())
            }
            _ => None,
        }
    }

    fn to_remote(&self, directory: &str) -> Result<RemoteOperation> {
        let directory = RemotePath::new(directory)?;
        let paths = |names: &[String]| -> Result<Vec<RemotePath>> {
            names.iter().map(|name| directory.join(name)).collect()
        };
        Ok(match self {
            PaneOperation::Delete(names) => RemoteOperation::Delete {
                paths: paths(names)?,
            },
            PaneOperation::Rename { from, to } => RemoteOperation::Rename {
                from: directory.join(from)?,
                to: directory.join(to)?,
            },
            PaneOperation::Create {
                kind: NewEntryKind::Folder,
                name,
            } => RemoteOperation::CreateDirectory {
                path: directory.join(name)?,
            },
            PaneOperation::Create {
                kind: NewEntryKind::File,
                name,
            } => RemoteOperation::CreateFile {
                path: directory.join(name)?,
            },
            PaneOperation::Properties {
                names,
                edit,
                owner,
                recursive,
                add_x_to_dirs,
            } => RemoteOperation::SetProperties {
                paths: paths(names)?,
                edit: *edit,
                owner: *owner,
                recursive: *recursive,
                add_x_to_dirs: *add_x_to_dirs,
            },
            PaneOperation::CreateFolders { path } => RemoteOperation::CreateDirectories {
                path: RemotePath::new(path.as_str())?,
            },
            PaneOperation::Link { name, target } => RemoteOperation::CreateSymlink {
                path: directory.join(name)?,
                target: target.clone(),
            },
            PaneOperation::Move { names, into } => RemoteOperation::Move {
                paths: paths(names)?,
                into: RemotePath::new(into.as_str())?,
            },
        })
    }

    /// Blocking; runs on the background executor.
    fn run_local(&self, provider: &dyn LocalDirectoryProvider, directory: &Path) -> Result<()> {
        let paths = |names: &[String]| -> Vec<PathBuf> {
            names.iter().map(|name| directory.join(name)).collect()
        };
        match self {
            PaneOperation::Delete(names) => provider.trash(&paths(names)),
            PaneOperation::Rename { from, to } => {
                provider.rename(&directory.join(from), &directory.join(to))
            }
            PaneOperation::Create {
                kind: NewEntryKind::Folder,
                name,
            } => provider.create_dir(&directory.join(name)),
            PaneOperation::Create {
                kind: NewEntryKind::File,
                name,
            } => provider.create_file(&directory.join(name)),
            // This computer's side offers no change of owner.
            PaneOperation::Properties {
                names,
                edit,
                recursive,
                add_x_to_dirs,
                ..
            } => provider.set_permissions(&paths(names), *edit, *recursive, *add_x_to_dirs),
            PaneOperation::CreateFolders { path } => provider.create_dir_all(Path::new(path)),
            PaneOperation::Move { names, into } => names.iter().try_for_each(|name| {
                provider.rename(&directory.join(name), &Path::new(into).join(name))
            }),
            // Only the remote side offers it.
            PaneOperation::Link { .. } => {
                Err(std::io::Error::from(std::io::ErrorKind::Unsupported).into())
            }
        }
    }
}

impl ExplorerPanel {
    /// Whether a pane accepts file commands now: its side is reachable and
    /// no other operation of its is running.
    pub(super) fn can_modify(&self, remote: bool, cx: &App) -> bool {
        (!remote || self.connection_state() == ConnectionState::Connected)
            && !self.pane(remote).read(cx).is_busy()
    }

    pub(super) fn start_operation(
        &mut self,
        remote: bool,
        operation: PaneOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_modify(remote, cx) {
            return;
        }
        let pane = self.pane(remote).clone();
        let directory = pane.read(cx).path();
        self.next_operation += 1;
        let id = self.next_operation;
        let edit = match &operation {
            PaneOperation::Create {
                kind: NewEntryKind::File,
                name,
            } => Some(pane.read(cx).child_path_of(name)),
            _ => None,
        };
        let sync_folder = match &operation {
            PaneOperation::CreateFolders { path } => Some(path.clone()),
            _ => None,
        };
        self.operations.insert(
            id,
            PendingOperation {
                remote,
                failure: operation.failure_title(),
                select: operation.result_name(),
                edit,
                found: None,
                sync_folder,
            },
        );
        pane.update(cx, |pane, cx| pane.set_busy(true, cx));
        if remote {
            match operation.to_remote(&directory) {
                Ok(operation) => self.send(SftpCommand::Operate {
                    request_id: id,
                    operation,
                }),
                Err(error) => {
                    self.finish_operation(id, Err(describe_sftp_chain(&error)), window, cx)
                }
            }
        } else {
            let provider = self.local_provider.clone();
            cx.spawn_in(window, async move |this, cx| {
                let result = cx
                    .background_spawn(async move {
                        operation
                            .run_local(provider.as_ref(), Path::new(&directory))
                            .map_err(|error| format!("{error:#}"))
                    })
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.finish_operation(id, result, window, cx)
                });
            })
            .detach();
        }
    }

    pub(super) fn finish_operation(
        &mut self,
        id: u64,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.operations.remove(&id) else {
            return;
        };
        let pane = self.pane(pending.remote).clone();
        pane.update(cx, |pane, cx| {
            pane.set_busy(false, cx);
            if let (Ok(()), Some(name)) = (&result, pending.select) {
                pane.select_after_load(name);
            }
        });
        if let Some(path) = pending.sync_folder {
            self.sync_folder_created(pending.remote, path, result, window, cx);
            return;
        }
        match result {
            result if pending.found.is_some() => {
                self.find_deleted(pending.found.unwrap_or_default(), result, cx)
            }
            Err(message) => window
                .push_notification(Notification::error(message).title((pending.failure)()), cx),
            Ok(()) => {
                if let Some(path) = pending.edit {
                    self.dispatch.dispatch_explorer_action(
                        &ExplorerAction::new(
                            self.id(),
                            ExplorerCommand::Edit {
                                remote: pending.remote,
                                path: Some(path),
                            },
                        ),
                        window,
                        cx,
                    );
                }
            }
        }
        // Re-read even after a failure: a delete may have removed part of a tree.
        self.reload(pending.remote, window, cx);
    }

    /// 删除 in 查找文件: remote paths in any folders, as the remote pane's
    /// own delete runs, the pane busy until it is done and read again after.
    pub(super) fn delete_paths(
        &mut self,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() || !self.can_modify(true, cx) {
            return;
        }
        self.next_operation += 1;
        let id = self.next_operation;
        self.operations.insert(
            id,
            PendingOperation {
                remote: true,
                failure: || t!("explorer.operation.delete_failed"),
                select: None,
                edit: None,
                found: Some(paths.clone()),
                sync_folder: None,
            },
        );
        self.remote.update(cx, |pane, cx| pane.set_busy(true, cx));
        match paths
            .into_iter()
            .map(RemotePath::new)
            .collect::<Result<Vec<_>>>()
        {
            Ok(paths) => self.send(SftpCommand::Operate {
                request_id: id,
                operation: RemoteOperation::Delete { paths },
            }),
            Err(error) => self.finish_operation(id, Err(describe_sftp_chain(&error)), window, cx),
        }
    }

    /// The connection dropped: remote operations will not answer, nor will
    /// the editor's reads and writes (all of them are remote).
    pub(super) fn abandon_remote_operations(&mut self, cx: &mut Context<Self>) {
        self.operations.retain(|_, pending| !pending.remote);
        self.resolving.clear();
        self.files.clear();
        self.remote.update(cx, |pane, cx| pane.set_busy(false, cx));
    }

    /// 转到链接目标 on the selected remote link: the server resolves it, as
    /// far as links go, and the pane goes there (issue #198).
    pub(super) fn go_to_link_target(&mut self, cx: &mut Context<Self>) {
        if self.connection_state() != ConnectionState::Connected {
            return;
        }
        let pane = self.remote.read(cx);
        let (path, folder) = match pane.selected_entries(cx).as_slice() {
            [entry] if entry.is_link() && entry.target.is_some() => {
                (pane.child_path_of(&entry.name), entry.is_dir())
            }
            _ => return,
        };
        let Ok(path) = RemotePath::new(path) else {
            return;
        };
        self.next_operation += 1;
        let request_id = self.next_operation;
        self.resolving.insert(request_id, folder);
        self.send(SftpCommand::Resolve { request_id, path });
    }

    /// The link resolved: into the folder it points to, or to the folder of
    /// the file it points to with that file selected, as 定位 in 查找文件.
    /// A jump, which 同步浏览 does not follow.
    pub(super) fn link_resolved(
        &mut self,
        request_id: u64,
        result: Result<RemotePath, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.resolving.remove(&request_id) else {
            return;
        };
        let path = match result {
            Ok(path) => path,
            Err(message) => {
                window.push_notification(
                    Notification::error(message).title(t!("explorer.link.resolve_failed")),
                    cx,
                );
                return;
            }
        };
        let directory = if folder {
            path
        } else {
            let name = path.file_name().to_string();
            self.remote
                .update(cx, |pane, _| pane.select_after_load(name));
            path.parent()
        };
        self.navigate(true, directory.to_string(), LoadIntent::Visit, window, cx);
    }
}
