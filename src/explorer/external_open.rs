//! Files opened with a program on this computer (issues #168, #187): 用默认
//! 程序打开 and 用外部编辑器编辑, and `Open` on a file the editor cannot
//! take. A local file opens where it is. A remote one is copied to a folder
//! of its own here and opened; then the copy is looked at every second, and
//! each save the program makes is written back over the file on the server
//! in place, as the editor saves, once the copy has stopped changing
//! (WinSCP's way, which watches the same way). A save meets the same check
//! as the editor's: the file on the server must be as it was last copied or
//! written, or the user is asked before it is overwritten. The copies go
//! with the SFTP tab, or with the terminal whose 文件 opened them (issue
//! #218), in the folder 临时文件夹 names or else the system's temporary one.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use super::{
    CopyNotice, ExplorerPanel, ExplorerPanelEvent, FileLocation, LocalFolders, expand_path,
};
use crate::app::{ExplorerAction, ExplorerCommand, ExplorerDispatch as _};
use crate::host::ConnectionState;
use crate::i18n::t;
use crate::sftp::{
    FileStamp, LocalDirectoryProvider, OpenFailure, OpenWith, ReadFailure, RemotePath, SaveFailure,
    private_dir,
};
use crate::shared::{DeleteHandler, confirm_danger_with_cancel};

/// How often the copies are looked at for a save. A save is written back
/// when two looks in a row find the copy the same: the program has
/// finished writing it.
pub const LOOK_EVERY: Duration = Duration::from_secs(1);

/// The remote files of one SFTP tab or 文件 open with programs here, by
/// their path on the server.
#[derive(Default)]
pub(super) struct ExternalCopies {
    copies: HashMap<RemotePath, ExternalCopy>,
    /// Looks at the copies every `LOOK_EVERY`, from the first one on.
    watching: Option<Task<()>>,
}

impl ExternalCopies {
    /// The copies to look at now, with where they are: not one being copied
    /// or written back.
    fn to_look_at(&self) -> Vec<(RemotePath, PathBuf)> {
        self.copies
            .iter()
            .filter(|(_, copy)| copy.work == Work::Idle && !copy.asking)
            .map(|(remote, copy)| (remote.clone(), copy.local.clone()))
            .collect()
    }

    /// The connection is back: what failed for want of it is tried again.
    fn reconnected(&mut self) {
        for copy in self.copies.values_mut() {
            if copy.held.is_some_and(|(_, hold)| hold == Hold::Failed) {
                copy.held = None;
            }
        }
    }
}

/// A remote file opened with a program here.
struct ExternalCopy {
    /// The copy, alone in a folder of its own, by the file's own name.
    local: PathBuf,
    /// The file on the server as last copied here or written there: a
    /// write back expects it still to be so.
    on_server: FileStamp,
    /// The copy as last copied here or written back; a save changes it.
    synced: Option<FileStamp>,
    /// The copy as the last look found it, when it differed from `synced`.
    seen: Option<FileStamp>,
    work: Work,
    /// A write back of the copy as it is now failed, or the file on the
    /// server changed since: not tried again till the copy changes, or for
    /// a failure the connection comes back.
    held: Option<(FileStamp, Hold)>,
    /// Asked whether to overwrite the file on the server, not answered yet.
    asking: bool,
    /// Told that a save waits for the connection to come back.
    told_waiting: bool,
}

impl ExternalCopy {
    fn new(local: PathBuf, on_server: FileStamp, synced: Option<FileStamp>) -> Self {
        Self {
            local,
            on_server,
            synced,
            seen: None,
            work: Work::Idle,
            held: None,
            asking: false,
            told_waiting: false,
        }
    }

    /// Copied here again: as new.
    fn copied(&mut self, on_server: FileStamp, synced: Option<FileStamp>) {
        self.on_server = on_server;
        self.synced = synced;
        self.seen = None;
        self.work = Work::Idle;
        self.held = None;
        self.asking = false;
        self.told_waiting = false;
    }

    /// A save of the program's is not on the server yet.
    fn has_unsent(&self) -> bool {
        self.seen.is_some()
            || self.work == Work::WritingBack
            || self.held.is_some()
            || self.asking
            || self.told_waiting
    }
}

/// The copy goes with the tab (or the terminal of 文件), its folder with
/// it.
impl Drop for ExternalCopy {
    fn drop(&mut self) {
        if let Some(folder) = self.local.parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Idle,
    Copying,
    WritingBack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Failed,
    Conflict,
}

impl ExplorerPanel {
    /// Whether `Open` on a file the editor refused hands it to the default
    /// program instead: one that is not text, and a local one too large. A
    /// remote one too large keeps the refusal, with its 下载: it would be
    /// copied here whole first.
    pub(super) fn opens_outside_instead(
        &self,
        location: &FileLocation,
        failure: &ReadFailure,
    ) -> bool {
        match location {
            FileLocation::Local(_) => {
                matches!(failure, ReadFailure::NotText | ReadFailure::TooLarge(_))
            }
            FileLocation::Remote(_) => matches!(failure, ReadFailure::NotText),
        }
    }

    /// Open a file with a program here: a local one where it is, a remote
    /// one as a copy here that is written back as the program saves it.
    pub(super) fn open_outside(
        &mut self,
        location: FileLocation,
        with: OpenWith,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match location {
            FileLocation::Local(path) => {
                let name = FileLocation::Local(path.clone()).name();
                self.hand_to_program(path, name, with, window, cx);
            }
            FileLocation::Remote(path) => self.open_copy(path, with, window, cx),
        }
    }

    /// The names of the remote files open with programs here whose saves
    /// are not on the server yet: closing the tab (or the terminal of
    /// 文件) leaves them unsent.
    pub fn unsent_copies(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .external
            .copies
            .iter()
            .filter(|(_, copy)| copy.has_unsent())
            .map(|(remote, _)| remote.file_name().to_string())
            .collect();
        names.sort();
        names
    }

    /// The connection is back: saves that waited for it go now.
    pub(super) fn copies_reconnected(&mut self) {
        self.external.reconnected();
    }

    /// Hand `path` to a program here; say why when it cannot be.
    fn hand_to_program(
        &self,
        path: PathBuf,
        name: String,
        with: OpenWith,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let provider = self.local_provider.clone();
        cx.spawn_in(window, async move |_, cx| {
            let opened = cx
                .background_spawn(async move { provider.open_with(&path, &with) })
                .await;
            if let Err(failure) = opened {
                let _ = cx.update(|window, cx| {
                    window.push_notification(
                        Notification::error(describe_open_failure(&failure))
                            .title(t!("explorer.open_with.failed", name = name)),
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    /// Copy a remote file here and open the copy. One whose last save is not
    /// on the server yet opens as it is: copying the file again would lose
    /// that save.
    fn open_copy(
        &mut self,
        path: RemotePath,
        with: OpenWith,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = path.file_name().to_string();
        let existing = self.external.copies.get(&path);
        if let Some(copy) = existing
            && copy.has_unsent()
        {
            self.hand_to_program(copy.local.clone(), name, with, window, cx);
            return;
        }
        let existing = existing.map(|copy| copy.local.clone());
        let location = FileLocation::Remote(path.clone());
        if !self.opening.insert(location.clone()) {
            return;
        }
        if self.connection_state() != ConnectionState::Connected {
            self.opening.remove(&location);
            // Says why, and offers to reconnect.
            let _ = self.reachable(window, cx);
            return;
        }
        // Not looked at while it is written over.
        if let Some(copy) = self.external.copies.get_mut(&path) {
            copy.work = Work::Copying;
        }
        self.remote
            .update(cx, |pane, cx| pane.begin_opening(name.clone(), cx));
        let provider = self.local_provider.clone();
        let temporary = LocalFolders::current(cx).temporary;
        let new = existing.is_none();
        cx.spawn_in(window, async move |this, cx| {
            let local = match existing {
                Some(local) => Ok(local),
                None => {
                    let name = name.clone();
                    cx.background_spawn(async move { new_copy(&*provider, temporary, &name) })
                        .await
                }
            };
            // A new copy's folder, to take away again if it comes to nothing.
            let created = local
                .as_ref()
                .ok()
                .filter(|_| new)
                .and_then(|local| local.parent().map(PathBuf::from));
            let copied = match local {
                Ok(local) => {
                    let fetch = this.update_in(cx, |this, window, cx| {
                        this.fetch_remote_file(path.clone(), local.clone(), window, cx)
                    });
                    match fetch {
                        Ok(Some(fetch)) => fetch.await.map(|stamp| (local, stamp)),
                        Ok(None) => Err(ReadFailure::Failed(
                            t!("explorer.file.connection_lost").into(),
                        )),
                        Err(_) => return,
                    }
                }
                Err(failure) => Err(failure),
            };
            if copied.is_err()
                && let Some(folder) = created
            {
                cx.background_spawn(async move {
                    let _ = std::fs::remove_dir_all(folder);
                })
                .detach();
            }
            let copied = match copied {
                Ok((local, on_server)) => {
                    let looked = local.clone();
                    let synced = cx
                        .background_spawn(async move { local_stamp(&looked) })
                        .await;
                    Ok((local, on_server, synced))
                }
                Err(failure) => Err(failure),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.opening.remove(&location);
                this.remote.update(cx, |pane, cx| pane.finish_opening(cx));
                match copied {
                    Ok((local, on_server, synced)) => {
                        // Copied again over the one there: changed in place,
                        // since a copy dropped takes its folder with it.
                        match this.external.copies.get_mut(&path) {
                            Some(copy) => copy.copied(on_server, synced),
                            None => {
                                let copy = ExternalCopy::new(local.clone(), on_server, synced);
                                this.external.copies.insert(path, copy);
                            }
                        }
                        this.hand_to_program(local, name, with, window, cx);
                        this.watch_copies(window, cx);
                    }
                    Err(failure) => {
                        // Copied again in part: what is there is no longer
                        // the file, and goes with its folder.
                        this.external.copies.remove(&path);
                        let message = match failure {
                            ReadFailure::NotFile => t!("explorer.file.not_file").to_string(),
                            ReadFailure::TooLarge(_) | ReadFailure::NotText => return,
                            ReadFailure::Failed(message) => message,
                        };
                        window.push_notification(
                            Notification::error(message)
                                .title(t!("explorer.open_with.failed", name = name)),
                            cx,
                        );
                    }
                }
            });
        })
        .detach();
    }

    /// Look at the copies every `LOOK_EVERY`, from now till the tab (or
    /// 文件) goes.
    fn watch_copies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.external.watching.is_some() {
            return;
        }
        self.external.watching = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                let Ok(targets) = this.update(cx, |this, _| this.external.to_look_at()) else {
                    return;
                };
                let looked = cx
                    .background_spawn(async move {
                        targets
                            .into_iter()
                            .map(|(remote, local)| (remote, local_stamp(&local)))
                            .collect::<Vec<_>>()
                    })
                    .await;
                if this
                    .update_in(cx, |this, window, cx| {
                        this.copies_looked_at(looked, window, cx)
                    })
                    .is_err()
                {
                    return;
                }
            }
        }));
    }

    /// What a look found: a copy saved and settled since is written back.
    fn copies_looked_at(
        &mut self,
        looked: Vec<(RemotePath, Option<FileStamp>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut saved = Vec::new();
        for (remote, now) in looked {
            let Some(copy) = self.external.copies.get_mut(&remote) else {
                continue;
            };
            // Gone (the program saves by writing another file first): the
            // next look finds it again.
            let Some(now) = now else {
                continue;
            };
            if copy.work != Work::Idle || copy.asking {
                continue;
            }
            // As last written back: nothing to do. As it was when a write
            // back failed or met a change on the server: held till it
            // changes. Changed since the last look: still being written,
            // maybe. The same as then: saved.
            let held = copy.held.is_some_and(|(held, _)| held == now);
            if Some(now) == copy.synced {
                copy.seen = None;
            } else if !held && copy.seen != Some(now) {
                copy.seen = Some(now);
            } else if !held {
                saved.push((remote, now));
            }
        }
        for (remote, now) in saved {
            self.write_back(remote, now, true, window, cx);
        }
    }

    /// Write the copy of `remote`, found as `now`, over the file on the
    /// server: with `check`, only if that file is still as it was last
    /// copied or written. Without a connection it waits for one.
    fn write_back(
        &mut self,
        remote: RemotePath,
        now: FileStamp,
        check: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let connected = self.connection_state() == ConnectionState::Connected;
        let Some(copy) = self.external.copies.get_mut(&remote) else {
            return;
        };
        let name = remote.file_name().to_string();
        if !connected {
            if !copy.told_waiting {
                copy.told_waiting = true;
                window.push_notification(
                    Notification::warning(t!("explorer.open_with.waiting", name = name))
                        .id1::<CopyNotification>(SharedString::from(remote.to_string())),
                    cx,
                );
                self.tell_away(
                    &remote,
                    t!("explorer.open_with.not_uploaded", name = name),
                    t!("explorer.open_with.waiting_away"),
                    cx,
                );
            }
            return;
        }
        copy.work = Work::WritingBack;
        let expected = check.then_some(copy.on_server);
        let local = copy.local.clone();
        let written = self.write_remote_from(remote.clone(), local, expected, cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = written.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.written_back(remote, now, result, window, cx)
            });
        })
        .detach();
    }

    fn written_back(
        &mut self,
        remote: RemotePath,
        now: FileStamp,
        result: Result<FileStamp, SaveFailure>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(copy) = self.external.copies.get_mut(&remote) else {
            return;
        };
        copy.work = Work::Idle;
        let name = remote.file_name().to_string();
        let key = SharedString::from(remote.to_string());
        match result {
            Ok(stamp) => {
                copy.on_server = stamp;
                copy.synced = Some(now);
                copy.seen = None;
                copy.held = None;
                copy.told_waiting = false;
                window.push_notification(
                    Notification::success(t!("explorer.open_with.written", name = name))
                        .id1::<CopyNotification>(key),
                    cx,
                );
                self.reload_if_showing(&FileLocation::Remote(remote), window, cx);
            }
            Err(SaveFailure::Changed) => {
                copy.held = Some((now, Hold::Conflict));
                copy.asking = true;
                let path = remote.to_string();
                let title = t!("explorer.open_with.changed_title", name = name);
                confirm_danger_with_cancel(
                    title.clone(),
                    Some(t!("explorer.open_with.changed")),
                    t!("editor.changed.overwrite"),
                    self.copy_answer(path.clone(), true),
                    self.copy_answer(path, false),
                    window,
                    cx,
                );
                self.tell_away(&remote, title, t!("explorer.open_with.changed_away"), cx);
            }
            Err(SaveFailure::Interrupted(message)) => {
                copy.held = Some((now, Hold::Failed));
                let title = t!("explorer.open_with.write_failed", name = name);
                let body = t!("explorer.open_with.interrupted", message = message);
                window.push_notification(
                    Notification::error(body.clone())
                        .title(title.clone())
                        .id1::<CopyNotification>(key),
                    cx,
                );
                self.tell_away(&remote, title, body, cx);
            }
            Err(SaveFailure::Failed(message)) => {
                copy.held = Some((now, Hold::Failed));
                let title = t!("explorer.open_with.write_failed", name = name);
                window.push_notification(
                    Notification::error(message.clone())
                        .title(title.clone())
                        .id1::<CopyNotification>(key),
                    cx,
                );
                self.tell_away(&remote, title, message.into(), cx);
            }
        }
    }

    /// Tell the workspace too, which tells the system's notifications while
    /// the window is away: the user is in the program the file opened with.
    fn tell_away(
        &self,
        remote: &RemotePath,
        title: SharedString,
        body: SharedString,
        cx: &mut Context<Self>,
    ) {
        cx.emit(ExplorerPanelEvent::CopyNotice(
            self.id(),
            CopyNotice {
                path: remote.to_string(),
                title: title.to_string(),
                body: body.to_string(),
            },
        ));
    }

    /// Sends an answer to the overwrite question about the copy of `path`
    /// back to this tab, through the workspace as its other commands go.
    fn copy_answer(&self, path: String, overwrite: bool) -> DeleteHandler {
        let (dispatch, id) = (self.dispatch.clone(), self.id());
        Rc::new(move |window, cx| {
            let command = ExplorerCommand::ResolveCopyConflict {
                path: path.clone(),
                overwrite,
            };
            dispatch.dispatch_explorer_action(&ExplorerAction::new(id, command), window, cx)
        })
    }

    /// The overwrite question answered: write the copy as it was then over
    /// the file on the server, or leave it till the next save.
    pub(super) fn resolve_copy_conflict(
        &mut self,
        path: &str,
        overwrite: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(remote) = RemotePath::new(path) else {
            return;
        };
        let Some(copy) = self.external.copies.get_mut(&remote) else {
            return;
        };
        copy.asking = false;
        if !overwrite {
            return;
        }
        let Some((now, Hold::Conflict)) = copy.held else {
            return;
        };
        copy.held = None;
        self.write_back(remote, now, false, window, cx);
    }
}

/// The notifications of one copy: each replaces the last, so saving often
/// leaves one.
struct CopyNotification;

/// Where a new copy of the file `name` goes: a folder of its own among the
/// copies, which are in 临时文件夹 when the user named one (`~` is their
/// home, and a relative path is under it), else in the system's temporary
/// folder. Blocking.
fn new_copy(
    provider: &dyn LocalDirectoryProvider,
    temporary: Option<String>,
    name: &str,
) -> Result<PathBuf, ReadFailure> {
    let home = provider.home().to_string_lossy().into_owned();
    let temporary =
        temporary.map(|folder| PathBuf::from(expand_path(&folder, &home, &home, false)));
    let copies = provider.external_copies(temporary.as_deref());
    let folder = copies.join(uuid::Uuid::new_v4().simple().to_string());
    private_dir(&folder)
        .map(|()| folder.join(name))
        .map_err(|error| {
            let folder = copies.display();
            ReadFailure::Failed(
                t!(
                    "explorer.open_with.copy_folder_failed",
                    folder = folder,
                    error = error
                )
                .into(),
            )
        })
}

/// A copy's size and modification time, or nothing while it is not there.
fn local_stamp(path: &std::path::Path) -> Option<FileStamp> {
    std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|metadata| FileStamp::local(&metadata))
}

/// Why a file did not open with a program here, in words.
fn describe_open_failure(failure: &OpenFailure) -> SharedString {
    match failure {
        OpenFailure::NoProgram => t!("explorer.open_with.no_program"),
        OpenFailure::BadCommand => t!("explorer.open_with.bad_command"),
        OpenFailure::Failed(message) if message.is_empty() => {
            t!("explorer.open_with.program_failed")
        }
        OpenFailure::Failed(message) => message.clone().into(),
    }
}
