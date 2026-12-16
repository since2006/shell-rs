use super::{Reason, SftpError};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// A server path. Never interpreted using the client operating system's rules.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RemotePath(String);
impl RemotePath {
    /// A path to send the server. Not one with U+FFFD in it: that stands for
    /// a name that was not UTF-8 and is listed only to be seen, and sending
    /// it back would mean some other file, or none.
    pub fn new(path: impl Into<String>) -> Result<Self> {
        let path = path.into();
        if path.is_empty() || path.contains('\0') {
            bail!(SftpError::RemotePathInvalid);
        }
        if path.contains(char::REPLACEMENT_CHARACTER) {
            bail!(SftpError::AmbiguousName);
        }
        Ok(Self(path))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn join(&self, name: &str) -> Result<Self> {
        if name.is_empty() || matches!(name, "." | "..") || name.contains(['/', '\0']) {
            bail!(SftpError::FileNameInvalid { name: name.into() });
        }
        Self::new(format!("{}/{name}", self.0.trim_end_matches('/')))
    }
    pub fn parent(&self) -> Self {
        let path = self.0.trim_end_matches('/');
        Self(
            path.rsplit_once('/')
                .map(|(parent, _)| if parent.is_empty() { "/" } else { parent })
                .unwrap_or("/")
                .to_owned(),
        )
    }
    /// The last component; empty for the root.
    pub fn file_name(&self) -> &str {
        let path = self.0.trim_end_matches('/');
        path.rsplit('/').next().unwrap_or(path)
    }
    pub fn is_root(&self) -> bool {
        self.0 == "/"
    }
}
impl std::fmt::Display for RemotePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A remote path typed to the external CLI, on a JumpServer SFTP session
/// rooted at `root` (koko's `sftp_home`): an absolute path under that root
/// is translated to the server's own `/` (which koko maps back under
/// `root`), and one outside is refused since the bastion cannot reach it.
/// Relative paths stay relative to the SFTP root, as koko resolves them.
pub(crate) fn cli_remote_path(path: &RemotePath, root: Option<&str>) -> Result<RemotePath> {
    let Some(root) = root else {
        return Ok(path.clone());
    };
    if root == "/" || !path.as_str().starts_with('/') {
        return Ok(path.clone());
    }
    let text = path.as_str();
    if text == root {
        return RemotePath::new("/");
    }
    if let Some(rest) = text
        .strip_prefix(root)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        return RemotePath::new(format!("/{rest}"));
    }
    bail!(SftpError::JumpServerSftpOutsideRoot {
        root: root.to_string(),
        path: text.to_string(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryKind {
    File,
    Directory,
    Symlink,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMetadata {
    kind: EntryKind,
    size: u64,
    modified: Option<u32>,
    permissions: Option<u32>,
}
impl FileMetadata {
    pub fn new(
        kind: EntryKind,
        size: u64,
        modified: Option<u32>,
        permissions: Option<u32>,
    ) -> Self {
        Self {
            kind,
            size,
            modified,
            permissions,
        }
    }
    pub fn kind(&self) -> EntryKind {
        self.kind
    }
    pub fn size(&self) -> u64 {
        self.size
    }
    pub fn modified(&self) -> Option<u32> {
        self.modified
    }
    pub fn permissions(&self) -> Option<u32> {
        self.permissions
    }
}
/// One directory row. Owner names and link targets are display data only, so
/// they stay out of `FileMetadata`, which resume records persist and compare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryEntry {
    name: String,
    metadata: FileMetadata,
    owner: Option<String>,
    group: Option<String>,
    /// The numeric owner and group, which a change of owner sends: SFTP
    /// knows no names. `None` when the server leaves them out.
    ids: Option<(u32, u32)>,
    target_kind: Option<EntryKind>,
    target_path: Option<String>,
}
impl DirectoryEntry {
    pub fn new(name: impl Into<String>, metadata: FileMetadata) -> Self {
        Self {
            name: name.into(),
            metadata,
            owner: None,
            group: None,
            ids: None,
            target_kind: None,
            target_path: None,
        }
    }
    pub fn with_owner(mut self, owner: Option<String>, group: Option<String>) -> Self {
        self.owner = owner;
        self.group = group;
        self
    }
    /// The numeric owner and group, as `(uid, gid)`.
    pub fn with_ids(mut self, ids: Option<(u32, u32)>) -> Self {
        self.ids = ids;
        self
    }
    /// For a symbolic link: the kind of what it points to, `None` when broken.
    pub fn with_target_kind(mut self, kind: Option<EntryKind>) -> Self {
        self.target_kind = kind;
        self
    }
    /// For a Windows shortcut (`.lnk`), listed as a link: where it points,
    /// which opening it goes to, as a symbolic link is opened through.
    pub fn with_target_path(mut self, path: Option<String>) -> Self {
        self.target_path = path;
        self
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn metadata(&self) -> &FileMetadata {
        &self.metadata
    }
    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }
    pub fn group(&self) -> Option<&str> {
        self.group.as_deref()
    }
    /// `(uid, gid)`.
    pub fn ids(&self) -> Option<(u32, u32)> {
        self.ids
    }
    pub fn target_kind(&self) -> Option<EntryKind> {
        self.target_kind
    }
    pub fn target_path(&self) -> Option<&str> {
        self.target_path.as_deref()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryListing {
    path: String,
    entries: Vec<DirectoryEntry>,
}
impl DirectoryListing {
    pub fn new(path: impl Into<String>, entries: Vec<DirectoryEntry>) -> Self {
        Self {
            path: path.into(),
            entries,
        }
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn entries(&self) -> &[DirectoryEntry] {
        &self.entries
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadRequest {
    sources: Vec<PathBuf>,
    destination: RemotePath,
    mode: UploadMode,
    target_name: Option<String>,
}

/// How an upload treats what it is given, and what is already there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UploadMode {
    /// The SFTP tab's: the sources go into the destination folder.
    Into,
    Scp,
    Sync {
        delete: bool,
    },
}

impl UploadRequest {
    pub fn new(sources: Vec<PathBuf>, destination: RemotePath) -> Result<Self> {
        if sources.is_empty() {
            bail!(SftpError::NothingToUpload);
        }
        Ok(Self {
            sources,
            destination,
            mode: UploadMode::Into,
            target_name: None,
        })
    }
    /// One source copied the way scp copies it, for the external CLI:
    /// `destination` is the copy's own path unless it is an existing
    /// directory, and a new file keeps the source's permission bits.
    pub fn scp(source: PathBuf, destination: RemotePath) -> Self {
        Self {
            sources: vec![source],
            destination,
            mode: UploadMode::Scp,
            target_name: None,
        }
    }
    /// What the local folder `source` holds, copied into the folder
    /// `destination` (made when it is not there) for the external CLI's
    /// `sync`: files of the same size and modification time, and links to
    /// the same place, are left alone, and new files keep their permission
    /// bits as with scp. With `delete`, what is there and not in `source`
    /// goes first.
    pub fn sync(source: PathBuf, destination: RemotePath, delete: bool) -> Self {
        Self {
            sources: vec![source],
            destination,
            mode: UploadMode::Sync { delete },
            target_name: None,
        }
    }
    pub fn sources(&self) -> &[PathBuf] {
        &self.sources
    }
    pub fn destination(&self) -> &RemotePath {
        &self.destination
    }
    pub fn is_scp(&self) -> bool {
        self.mode == UploadMode::Scp
    }
    /// `Some` for a sync, saying whether it deletes.
    pub fn sync_deletes(&self) -> Option<bool> {
        match self.mode {
            UploadMode::Sync { delete } => Some(delete),
            _ => None,
        }
    }
    /// The source copied from, once a sync has resolved it.
    pub(crate) fn with_source(mut self, source: PathBuf) -> Self {
        self.sources = vec![source];
        self
    }
    /// The name the source is copied under, once an scp destination is
    /// resolved; `None` keeps the source's own.
    pub fn target_name(&self) -> Option<&str> {
        self.target_name.as_deref()
    }
    /// The same request to another destination, as a JumpServer path is
    /// translated before the batch is prepared.
    pub(crate) fn with_destination(mut self, destination: RemotePath) -> Self {
        self.destination = destination;
        self
    }
    /// Copy into `directory`, under `name` or the source's own name.
    pub(crate) fn resolved(mut self, directory: RemotePath, name: Option<String>) -> Self {
        self.destination = directory;
        self.target_name = name;
        self
    }
}

/// Where scp puts a copy: into `destination` when it is an existing
/// directory, otherwise at `destination` itself. Returns the directory the
/// copy goes into and the name it takes there, `None` for the source's own.
pub(crate) fn scp_remote_target(
    destination: &RemotePath,
    is_directory: bool,
) -> (RemotePath, Option<String>) {
    match destination.file_name() {
        name if !is_directory && !name.is_empty() => (destination.parent(), Some(name.to_string())),
        _ => (destination.clone(), None),
    }
}

/// [`scp_remote_target`] for a local destination.
pub(crate) fn scp_local_target(
    destination: &Path,
    is_directory: bool,
) -> (PathBuf, Option<String>) {
    match (destination.parent(), destination.file_name()) {
        (Some(parent), Some(name)) if !is_directory => (
            parent.to_path_buf(),
            Some(name.to_string_lossy().into_owned()),
        ),
        _ => (destination.to_path_buf(), None),
    }
}
/// Which way one transfer batch moves files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransferDirection {
    #[default]
    Upload,
    Download,
}
/// Remote files and directories to copy into one local directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadRequest {
    sources: Vec<RemotePath>,
    destination: PathBuf,
    scp: bool,
    target_name: Option<String>,
}
impl DownloadRequest {
    pub fn new(sources: Vec<RemotePath>, destination: PathBuf) -> Result<Self> {
        if sources.is_empty() {
            bail!(SftpError::NothingToDownload);
        }
        if !destination.is_absolute() {
            bail!(SftpError::DownloadTargetRelative);
        }
        Ok(Self {
            sources,
            destination,
            scp: false,
            target_name: None,
        })
    }
    /// One source copied the way scp copies it; see [`UploadRequest::scp`].
    pub fn scp(source: RemotePath, destination: PathBuf) -> Result<Self> {
        if !destination.is_absolute() {
            bail!(SftpError::DownloadTargetRelative);
        }
        Ok(Self {
            sources: vec![source],
            destination,
            scp: true,
            target_name: None,
        })
    }
    pub fn sources(&self) -> &[RemotePath] {
        &self.sources
    }
    pub fn destination(&self) -> &Path {
        &self.destination
    }
    pub fn is_scp(&self) -> bool {
        self.scp
    }
    /// See [`UploadRequest::target_name`].
    pub fn target_name(&self) -> Option<&str> {
        self.target_name.as_deref()
    }
    /// The same request for other sources, as JumpServer paths are
    /// translated before the batch is prepared.
    pub(crate) fn with_sources(mut self, sources: Vec<RemotePath>) -> Self {
        self.sources = sources;
        self
    }
    pub(crate) fn resolved(mut self, directory: PathBuf, name: Option<String>) -> Self {
        self.destination = directory;
        self.target_name = name;
        self
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransferPhase {
    #[default]
    Scanning,
    Transferring,
    Waiting,
    Reconnecting,
    Stopped,
    Completed,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransferProgress {
    pub(crate) direction: TransferDirection,
    pub(crate) phase: TransferPhase,
    pub(crate) current: String,
    pub(crate) completed_bytes: u64,
    pub(crate) total_bytes: u64,
    pub(crate) total: usize,
    pub(crate) succeeded: usize,
    pub(crate) skipped: usize,
    pub(crate) failed: usize,
    /// What a sync removed from the host before copying.
    pub(crate) deleted: usize,
    pub(crate) bytes_per_second: u64,
    pub(crate) details: Vec<TransferDetail>,
    /// The file in flight: where it comes from, and how far it has got.
    /// Several move at once; this is the one that has been going longest.
    pub(crate) current_source: String,
    pub(crate) current_bytes: u64,
    pub(crate) current_total: u64,
    /// Every file in flight, the one going longest first: as many as
    /// 最大同时传输数量 lets move at once. Between files the last ones stay
    /// up, as `current_source` does.
    pub(crate) files: Vec<FileProgress>,
    /// Time spent transferring, not waiting on questions or reconnects.
    pub(crate) elapsed: Duration,
    /// The size of the files skipped or failed: never sent, but done with.
    pub(crate) settled_bytes: u64,
    /// What a reconnecting batch is waiting for, worded as its first link.
    pub(crate) note: Option<Reason>,
}

/// A file moving now: where from and where to, and how far it has got.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileProgress {
    source: String,
    target: String,
    bytes: u64,
    total: u64,
}

impl FileProgress {
    pub fn new(
        source: impl Into<String>,
        target: impl Into<String>,
        bytes: u64,
        total: u64,
    ) -> Self {
        Self {
            source: source.into(),
            target: target.into(),
            bytes,
            total,
        }
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn target(&self) -> &str {
        &self.target
    }
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn total(&self) -> u64 {
        self.total
    }
    /// How far it has got, from 0 to 1.
    pub fn fraction(&self) -> f32 {
        fraction(self.bytes, self.total)
    }
}

/// How one item of a transfer ended, for 详情.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferDetail {
    outcome: TransferOutcome,
    /// Where the item went; empty when the batch failed before any item.
    path: String,
    /// Why it failed, worded down to its cause.
    reason: Option<Reason>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferOutcome {
    Done,
    Skipped,
    Failed,
}

impl TransferDetail {
    pub fn done(path: impl Into<String>) -> Self {
        Self {
            outcome: TransferOutcome::Done,
            path: path.into(),
            reason: None,
        }
    }
    pub fn skipped(path: impl Into<String>) -> Self {
        Self {
            outcome: TransferOutcome::Skipped,
            path: path.into(),
            reason: None,
        }
    }
    pub fn failed(path: impl Into<String>, reason: impl Into<Reason>) -> Self {
        Self {
            outcome: TransferOutcome::Failed,
            path: path.into(),
            reason: Some(reason.into()),
        }
    }
    pub fn outcome(&self) -> TransferOutcome {
        self.outcome
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn reason(&self) -> Option<&Reason> {
        self.reason.as_ref()
    }
}
impl TransferProgress {
    pub fn new(phase: TransferPhase) -> Self {
        Self {
            phase,
            ..Self::default()
        }
    }
    pub fn with_direction(mut self, direction: TransferDirection) -> Self {
        self.direction = direction;
        self
    }
    /// The batch's bytes so far and in all, for fakes and tests.
    pub fn with_bytes(mut self, completed: u64, total: u64) -> Self {
        self.completed_bytes = completed;
        self.total_bytes = total;
        self
    }
    /// The file in flight, for fakes and tests.
    pub fn with_current(
        mut self,
        source: impl Into<String>,
        target: impl Into<String>,
        bytes: u64,
        total: u64,
    ) -> Self {
        self.current_source = source.into();
        self.current = target.into();
        self.current_bytes = bytes;
        self.current_total = total;
        self.files = vec![FileProgress::new(
            self.current_source.clone(),
            self.current.clone(),
            bytes,
            total,
        )];
        self
    }
    /// How many items the batch has, for fakes and tests.
    pub fn with_items(mut self, total: usize) -> Self {
        self.total = total;
        self
    }
    /// What a reconnecting batch waits for, for fakes and tests.
    pub fn with_note(mut self, note: Reason) -> Self {
        self.note = Some(note);
        self
    }
    /// The files in flight, the first going longest, for fakes and tests;
    /// the batch has at least as many items.
    pub fn with_files(mut self, files: Vec<FileProgress>) -> Self {
        self.total = self.total.max(files.len());
        if let Some(first) = files.first() {
            self.current_source = first.source.clone();
            self.current = first.target.clone();
            self.current_bytes = first.bytes;
            self.current_total = first.total;
        }
        self.files = files;
        self
    }
    /// How the batch's items ended so far.
    pub fn with_details(mut self, details: Vec<TransferDetail>) -> Self {
        self.succeeded = details
            .iter()
            .filter(|detail| detail.outcome() == TransferOutcome::Done)
            .count();
        self.skipped = details
            .iter()
            .filter(|detail| detail.outcome() == TransferOutcome::Skipped)
            .count();
        self.failed = details
            .iter()
            .filter(|detail| detail.outcome() == TransferOutcome::Failed)
            .count();
        self.details = details;
        self
    }
    pub fn direction(&self) -> TransferDirection {
        self.direction
    }
    pub fn phase(&self) -> TransferPhase {
        self.phase
    }
    pub fn current(&self) -> &str {
        &self.current
    }
    pub fn completed_bytes(&self) -> u64 {
        self.completed_bytes
    }
    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }
    pub fn total(&self) -> usize {
        self.total
    }
    pub fn succeeded(&self) -> usize {
        self.succeeded
    }
    pub fn skipped(&self) -> usize {
        self.skipped
    }
    pub fn deleted(&self) -> usize {
        self.deleted
    }
    pub fn failed(&self) -> usize {
        self.failed
    }
    pub fn bytes_per_second(&self) -> u64 {
        self.bytes_per_second
    }
    /// The items that have ended, oldest first.
    pub fn details(&self) -> &[TransferDetail] {
        &self.details
    }
    /// Where the file in flight comes from; empty between files.
    pub fn current_source(&self) -> &str {
        &self.current_source
    }
    pub fn current_bytes(&self) -> u64 {
        self.current_bytes
    }
    pub fn current_total(&self) -> u64 {
        self.current_total
    }
    /// How far the file in flight has got, from 0 to 1.
    pub fn current_fraction(&self) -> f32 {
        fraction(self.current_bytes, self.current_total)
    }
    /// Every file in flight, the one going longest first; the last ones
    /// between files, none once the batch is done or broken off.
    pub fn files(&self) -> &[FileProgress] {
        &self.files
    }
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }
    pub fn note(&self) -> Option<&Reason> {
        self.note.as_ref()
    }
    /// How far the batch has got, from 0 to 1. Files skipped or failed
    /// count as dealt with, so a batch that ends reaches the end.
    pub fn fraction(&self) -> f32 {
        if self.phase == TransferPhase::Completed {
            return 1.0;
        }
        fraction(
            self.completed_bytes.saturating_add(self.settled_bytes),
            self.total_bytes,
        )
    }
    /// How long the rest should take at the current speed; unknown while
    /// there is no speed.
    pub fn remaining(&self) -> Option<Duration> {
        if self.bytes_per_second == 0 || self.phase != TransferPhase::Transferring {
            return None;
        }
        let left = self
            .total_bytes
            .saturating_sub(self.completed_bytes)
            .saturating_sub(self.settled_bytes);
        Some(Duration::from_secs_f64(
            left as f64 / self.bytes_per_second as f64,
        ))
    }
}
/// The bytes an item puts through: a file's size, nothing for folders and
/// links.
/// From this size on a file goes through `<name>.filepart` and can resume, as
/// WinSCP's default “files above 100 KB”. A smaller one goes straight to its
/// name: sent again whole costs less than the bookkeeping that resumes it.
pub(crate) const RESUME_THRESHOLD: u64 = 100 * 1024;

pub(crate) fn file_size(metadata: &FileMetadata) -> u64 {
    if metadata.kind() == EntryKind::File {
        metadata.size()
    } else {
        0
    }
}

fn fraction(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        return 0.0;
    }
    (part as f64 / whole as f64).clamp(0.0, 1.0) as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferQuestionKind {
    Conflict,
    Resume,
    InvalidResume,
    Error,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferQuestion {
    id: u64,
    kind: TransferQuestionKind,
    path: String,
    /// What is asked, worded as its first link: a failure's says what lies
    /// under it.
    message: Reason,
}
impl TransferQuestion {
    pub fn new(
        id: u64,
        kind: TransferQuestionKind,
        path: impl Into<String>,
        message: impl Into<Reason>,
    ) -> Self {
        Self {
            id,
            kind,
            path: path.into(),
            message: message.into(),
        }
    }
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn kind(&self) -> TransferQuestionKind {
        self.kind
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn message(&self) -> &Reason {
        &self.message
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferChoice {
    Overwrite,
    Skip,
    Cancel,
    Retry,
    Resume,
    Restart,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransferAnswer {
    choice: TransferChoice,
    apply_to_all: bool,
}
impl TransferAnswer {
    pub fn new(choice: TransferChoice, apply_to_all: bool) -> Self {
        Self {
            choice,
            apply_to_all,
        }
    }
    pub fn choice(&self) -> TransferChoice {
        self.choice
    }
    pub fn apply_to_all(&self) -> bool {
        self.apply_to_all
    }
}

/// One permission change applied to many items, as WinSCP's properties
/// dialog does for a multi-selection: bits in `set` turn on, bits in `clear`
/// turn off, and every other bit (file type, setuid, setgid, sticky, and the
/// rwx bits the user left alone) keeps its value per item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PermissionEdit {
    set: u32,
    clear: u32,
}
impl PermissionEdit {
    pub fn new(set: u32, clear: u32) -> Self {
        let set = set & 0o777;
        Self {
            set,
            clear: clear & 0o777 & !set,
        }
    }
    /// Replace all nine rwx bits with `mode`.
    pub fn exact(mode: u32) -> Self {
        Self::new(mode, !mode)
    }
    pub fn set(&self) -> u32 {
        self.set
    }
    pub fn clear(&self) -> u32 {
        self.clear
    }
    pub fn is_empty(&self) -> bool {
        self.set == 0 && self.clear == 0
    }
    /// The new mode for an item whose current mode is `mode`. With
    /// `add_x_to_dirs`, a directory also becomes searchable by whoever can
    /// read it, so a recursive `644` does not lock the tree.
    pub fn apply(&self, mode: u32, is_dir: bool, add_x_to_dirs: bool) -> u32 {
        let mode = (mode & !self.clear) | self.set;
        if is_dir && add_x_to_dirs {
            mode | ((mode & 0o444) >> 2)
        } else {
            mode
        }
    }
}

/// One change of owner or group applied to many items, as WinSCP's
/// properties dialog does: `None` leaves that id as it is on each item.
/// SFTP sets both ids in one request, so a change of one needs the other's
/// current value per item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnerEdit {
    uid: Option<u32>,
    gid: Option<u32>,
}
impl OwnerEdit {
    pub fn new(uid: Option<u32>, gid: Option<u32>) -> Self {
        Self { uid, gid }
    }
    pub fn uid(&self) -> Option<u32> {
        self.uid
    }
    pub fn gid(&self) -> Option<u32> {
        self.gid
    }
    pub fn is_empty(&self) -> bool {
        self.uid.is_none() && self.gid.is_none()
    }
    /// The `(uid, gid)` to set on an item whose ids are `current`: `None`
    /// when they would not change, or when one is kept and the server did
    /// not say what it is.
    pub fn apply(&self, current: Option<(u32, u32)>) -> Option<(u32, u32)> {
        let next = match (self.uid, self.gid, current) {
            (None, None, _) => return None,
            (Some(uid), Some(gid), _) => (uid, gid),
            (uid, gid, Some((current_uid, current_gid))) => {
                (uid.unwrap_or(current_uid), gid.unwrap_or(current_gid))
            }
            (_, _, None) => return None,
        };
        (Some(next) != current).then_some(next)
    }
}

/// A local item's metadata as SFTP gives a remote one's.
pub fn local_metadata(metadata: &std::fs::Metadata) -> FileMetadata {
    let kind = if metadata.is_symlink() {
        EntryKind::Symlink
    } else if metadata.is_dir() {
        EntryKind::Directory
    } else if metadata.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    };
    let modified = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| u32::try_from(d.as_secs()).ok());
    #[cfg(unix)]
    let permissions = {
        use std::os::unix::fs::PermissionsExt;
        Some(metadata.permissions().mode())
    };
    #[cfg(not(unix))]
    let permissions = None;
    FileMetadata::new(kind, metadata.len(), modified, permissions)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{RemotePath, SftpError, TransferPhase, TransferProgress, cli_remote_path};

    fn translated(path: &str, root: Option<&str>) -> String {
        let path = RemotePath::new(path).unwrap();
        cli_remote_path(&path, root).unwrap().to_string()
    }

    #[test]
    fn a_jumpserver_cli_path_is_translated_under_the_sftp_root() {
        // The bastion's SFTP server maps its `/` to the asset platform's
        // sftp_home, so an asset path under it loses the prefix.
        assert_eq!(translated("/tmp", Some("/tmp")), "/");
        assert_eq!(translated("/tmp/", Some("/tmp")), "/");
        assert_eq!(translated("/tmp/app.tar.gz", Some("/tmp")), "/app.tar.gz");
        assert_eq!(translated("/tmp/dir/file", Some("/tmp")), "/dir/file");
        assert_eq!(translated("/srv/uploads/a", Some("/srv/uploads")), "/a");
        // Relative paths are already relative to the SFTP root.
        assert_eq!(translated("./app.tar.gz", Some("/tmp")), "./app.tar.gz");
        assert_eq!(translated(".", Some("/tmp")), ".");
        // A root of `/` needs no translation, and an unknown root is left
        // alone rather than guessed.
        assert_eq!(translated("/tmp/app.tar.gz", Some("/")), "/tmp/app.tar.gz");
        assert_eq!(translated("/tmp/app.tar.gz", None), "/tmp/app.tar.gz");
        // A path outside the root cannot be reached through the bastion.
        let path = RemotePath::new("/opt/app").unwrap();
        let error = cli_remote_path(&path, Some("/tmp")).unwrap_err();
        assert_eq!(
            error.downcast_ref::<SftpError>(),
            Some(&SftpError::JumpServerSftpOutsideRoot {
                root: "/tmp".into(),
                path: "/opt/app".into(),
            })
        );
        let similar = RemotePath::new("/tmp-old/a").unwrap();
        assert!(cli_remote_path(&similar, Some("/tmp")).is_err());
    }

    #[test]
    fn skipped_and_failed_files_count_as_dealt_with() {
        let progress = TransferProgress {
            phase: TransferPhase::Transferring,
            completed_bytes: 300,
            settled_bytes: 200,
            total_bytes: 1000,
            bytes_per_second: 100,
            ..TransferProgress::default()
        };
        assert_eq!(progress.fraction(), 0.5);
        assert_eq!(progress.remaining(), Some(Duration::from_secs(5)));

        // No speed yet, or not moving: no estimate.
        let still = TransferProgress {
            bytes_per_second: 0,
            ..progress.clone()
        };
        assert_eq!(still.remaining(), None);
        let waiting = TransferProgress {
            phase: TransferPhase::Waiting,
            ..progress
        };
        assert_eq!(waiting.remaining(), None);

        // Nothing to move at all.
        assert_eq!(TransferProgress::default().fraction(), 0.0);
        assert_eq!(
            TransferProgress::new(TransferPhase::Completed).fraction(),
            1.0
        );
    }
}
