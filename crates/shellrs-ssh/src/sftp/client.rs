use super::{
    DirectoryEntry, DirectoryListing, EntryKind, FileMetadata, RemotePath, SftpChannelOpener,
    SftpError,
};
use crate::{Charset, Latency, SshConnectionConfig, SshConnector, SshHandle, SshPrompts};
use anyhow::{Result, anyhow, bail};
use futures::StreamExt as _;
use russh_sftp::{
    client::{RawSftpSession, error::Error},
    protocol::{FileAttributes, OpenFlags, SftpHandle, SftpString, StatusCode},
};
use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::watch,
};

/// Small protocol seam, also implemented by deterministic fault-injection tests.
pub(crate) trait RemoteFs {
    /// `lstat`: a link describes itself. `None` when the path does not exist.
    async fn metadata(&self, path: &RemotePath) -> Result<Option<FileMetadata>>;
    /// `stat`: follows links. `None` when the path or the link target is missing.
    async fn stat(&self, path: &RemotePath) -> Result<Option<FileMetadata>>;
    /// The entries of a directory without `.` and `..`, kinds as `lstat` reports them.
    async fn read_dir(&self, path: &RemotePath) -> Result<Vec<DirectoryEntry>>;
    async fn open(&self, path: &RemotePath, create: bool) -> Result<SftpHandle>;
    /// Open a file to write it over in place: truncated, or created when it
    /// is missing. Follows links, so the file a link points at is written.
    async fn open_replace(&self, path: &RemotePath) -> Result<SftpHandle>;
    /// Open an existing file for reading.
    async fn open_read(&self, path: &RemotePath) -> Result<SftpHandle>;
    /// Up to `len` bytes at `offset`; may return fewer. `None` at end of file.
    async fn read(&self, handle: &SftpHandle, offset: u64, len: u32) -> Result<Option<Vec<u8>>>;
    async fn write(&self, handle: &SftpHandle, offset: u64, bytes: Vec<u8>) -> Result<()>;
    async fn close(&self, handle: &SftpHandle) -> Result<()>;
    /// Set the modification time and permission bits of a closed file by its
    /// path (`setstat`), as WinSCP does: a bastion host has been seen to
    /// refuse `fsetstat` on a file still open.
    async fn attributes(
        &self,
        path: &RemotePath,
        modified: Option<u32>,
        permissions: Option<u32>,
    ) -> Result<()>;
    async fn mkdir(&self, path: &RemotePath) -> Result<()>;
    async fn symlink(&self, target: &str, path: &RemotePath) -> Result<()>;
    async fn readlink(&self, path: &RemotePath) -> Result<String>;
    /// A plain `rename`, which fails when `to` is there: replacing a file
    /// moves the old one aside first, as WinSCP never sends
    /// `posix-rename@openssh.com` either.
    async fn rename(&self, from: &RemotePath, to: &RemotePath) -> Result<()>;
    async fn remove(&self, path: &RemotePath) -> Result<()>;
    /// Remove an empty directory.
    async fn rmdir(&self, path: &RemotePath) -> Result<()>;
    /// Set the permission bits and the owner and group (`(uid, gid)`) of a
    /// path in one `setstat`, which follows links, as WinSCP sends it.
    async fn set_properties(
        &self,
        path: &RemotePath,
        permissions: Option<u32>,
        ids: Option<(u32, u32)>,
    ) -> Result<()>;
    /// The numeric owner and group of a path (`lstat`), as `(uid, gid)`;
    /// `None` when it is missing or the server leaves them out.
    async fn ids(&self, path: &RemotePath) -> Result<Option<(u32, u32)>>;
}

pub(crate) struct SftpClient {
    raw: RawSftpSession,
    ssh: Option<SshHandle>,
    /// Turns true once the server side of the SFTP stream has ended.
    closed: watch::Receiver<bool>,
    fingerprint: String,
    /// What the server's names are in: SFTP carries them as bytes and does
    /// not say.
    charset: Charset,
}
impl SftpClient {
    pub async fn connect(
        connector: &SshConnector,
        config: &SshConnectionConfig,
        prompts: Arc<SshPrompts>,
        charset: Charset,
    ) -> Result<Self> {
        let (ssh, fingerprint) = connector.connect(config, prompts).await?;
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            let channel = ssh.channel_open_session().await?;
            channel.request_subsystem(true, "sftp").await?;
            Self::initialize(channel.into_stream(), Some(ssh), fingerprint, charset).await
        })
        .await
        .map_err(|_| anyhow!(SftpError::StartTimeout))?
    }
    /// Start SFTP on a channel `opener` opens on a connection someone else
    /// holds, such as beside a remote terminal's shell: no login of its own,
    /// and no round trips to measure, since the connection is not its own.
    pub async fn on_channel(opener: &dyn SftpChannelOpener, charset: Charset) -> Result<Self> {
        let channel = opener.open().await?;
        tokio::time::timeout(
            std::time::Duration::from_secs(15),
            Self::initialize(channel.stream, None, channel.fingerprint, charset),
        )
        .await
        .map_err(|_| anyhow!(SftpError::StartTimeout))?
    }
    async fn initialize<S>(
        stream: S,
        ssh: Option<SshHandle>,
        fingerprint: String,
        charset: Charset,
    ) -> Result<Self>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let (closed_tx, closed) = watch::channel(false);
        let raw = RawSftpSession::new(WatchedStream {
            inner: stream,
            closed: closed_tx,
        });
        let version = raw.init().await?;
        if version.version != 3 {
            bail!(SftpError::NoV3);
        }
        // No extension is used, even when offered: a bastion host that offers
        // `fsync@openssh.com` has been seen to end the whole session on it.
        // WinSCP sends none of them for a transfer.
        Ok(Self {
            raw,
            ssh,
            closed,
            fingerprint,
            charset,
        })
    }
    /// Only the Unix tests have a local `sftp-server` to talk to.
    #[cfg(all(test, unix))]
    pub(super) async fn local_test_server(
        directory: &std::path::Path,
    ) -> Result<(Self, tokio::process::Child)> {
        let executable = ["/usr/libexec/sftp-server", "/usr/lib/openssh/sftp-server"]
            .into_iter()
            .find(|p| std::path::Path::new(p).exists())
            .ok_or_else(|| anyhow!("no OpenSSH sftp-server on this machine"))?;
        let mut command = tokio::process::Command::new(executable);
        command.current_dir(directory);
        Self::test_server(&mut command, Charset::Utf8).await
    }
    /// The SFTP server `command` runs, its names in `charset`.
    #[cfg(all(test, unix))]
    pub(super) async fn test_server(
        command: &mut tokio::process::Command,
        charset: Charset,
    ) -> Result<(Self, tokio::process::Child)> {
        let mut child = command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let stream = tokio::io::join(child.stdout.take().unwrap(), child.stdin.take().unwrap());
        let client = Self::initialize(stream, None, "local-test-key".into(), charset).await?;
        Ok((client, child))
    }
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
    /// The SSH connection's round trip, measured as a terminal's is. `None`
    /// for the tests' local sftp-server, which has no SSH connection.
    pub async fn round_trip(&self) -> Option<Latency> {
        Some(crate::round_trip(self.ssh.as_ref()?).await)
    }
    /// Resolves once the server side of the SFTP session has gone, which
    /// russh-sftp otherwise only tells the next request. It does not hold on
    /// to the client, so dropping the client still closes the connection.
    pub fn closed(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut closed = self.closed.clone();
        async move {
            // An error means the stream itself is gone: closed too.
            let _ = closed.wait_for(|closed| *closed).await;
        }
    }
    /// `text`, a path or a link's target, as the bytes the server knows it
    /// by. Refused when a name in it has a character the host's encoding
    /// does not, rather than sent as some other name.
    fn encoded(&self, text: &str) -> Result<SftpString> {
        match self.charset.encode(text) {
            Some(bytes) => Ok(bytes.into()),
            None => bail!(SftpError::NameNotInCharset {
                name: text
                    .split('/')
                    .find(|name| self.charset.encode(name).is_none())
                    .unwrap_or(text)
                    .into(),
            }),
        }
    }
    fn wire(&self, path: &RemotePath) -> Result<SftpString> {
        self.encoded(path.as_str())
    }
    /// What the server calls `name`, when sending it back would name the
    /// same thing.
    fn decoded(&self, name: &SftpString) -> Option<String> {
        self.charset
            .decode(name.as_bytes())
            .filter(|name| !name.contains(char::REPLACEMENT_CHARACTER))
    }
    /// The same, refused when it would not: before it can become a path for
    /// navigation or mutation.
    fn checked(&self, name: &SftpString) -> Result<String> {
        self.decoded(name)
            .ok_or_else(|| anyhow!(SftpError::AmbiguousName))
    }
    pub async fn canonicalize(&self, path: &RemotePath) -> Result<RemotePath> {
        let response = self.raw.realpath(self.wire(path)?).await?;
        RemotePath::new(
            self.checked(
                &response
                    .files
                    .first()
                    .ok_or_else(|| anyhow!(SftpError::NoPath))?
                    .filename,
            )?,
        )
    }
    /// A directory for the browser: canonical path, owners, and what each
    /// link points to (resolved concurrently, one `stat` per link). A name
    /// that is not in the host's encoding is listed as it decodes, with
    /// U+FFFD in it, to be seen: every path made from it is refused (issue
    /// #117, GBK names on a host left at UTF-8). Everything else that reads
    /// a directory stops on one instead, as it would act on what it finds.
    pub async fn list(&self, path: &RemotePath) -> Result<DirectoryListing> {
        let path = self.canonicalize(path).await?;
        let entries = self.read_entries(&path, true).await?;
        let entries = futures::stream::iter(entries)
            .map(|entry| {
                let path = &path;
                async move {
                    if entry.metadata().kind() != EntryKind::Symlink || is_lossy(entry.name()) {
                        return Ok(entry);
                    }
                    let target = self
                        .stat(&path.join(entry.name())?)
                        .await
                        .or_else(|error| {
                            if is_network_error(&error) {
                                Err(error)
                            } else {
                                Ok(None)
                            }
                        })?;
                    Ok::<_, anyhow::Error>(entry.with_target_kind(target.map(|m| m.kind())))
                }
            })
            .buffered(16)
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .collect::<Result<Vec<_>>>()?;
        Ok(DirectoryListing::new(path.as_str(), entries))
    }
    /// The entries of a directory, as [`RemoteFs::read_dir`] has them; with
    /// `keep_lossy`, one whose name is not in the host's encoding is kept,
    /// U+FFFD in it, rather than stopping the whole.
    async fn read_entries(
        &self,
        path: &RemotePath,
        keep_lossy: bool,
    ) -> Result<Vec<DirectoryEntry>> {
        let handle = self.raw.opendir(self.wire(path)?).await?.handle;
        let result: Result<Vec<DirectoryEntry>> = async {
            let mut entries = Vec::new();
            loop {
                match self.raw.readdir(&handle).await {
                    Ok(page) => {
                        for entry in page.files {
                            if matches!(entry.filename.as_bytes(), b"." | b"..") {
                                continue;
                            }
                            let name = match self.decoded(&entry.filename) {
                                Some(name) => {
                                    path.join(&name)?;
                                    name
                                }
                                None if keep_lossy => {
                                    // Only to be seen; still a name of one item.
                                    let name = self.charset.decode_lossy(&entry.filename);
                                    if name.contains(['/', '\0']) {
                                        bail!(SftpError::FileNameInvalid { name });
                                    }
                                    name
                                }
                                None => bail!(SftpError::AmbiguousName),
                            };
                            let (owner, group) = parse_longname(&entry.longname)
                                .map(|(owner, group)| (Some(owner), Some(group)))
                                .unwrap_or_else(|| {
                                    (
                                        entry.attrs.uid.map(|id| id.to_string()),
                                        entry.attrs.gid.map(|id| id.to_string()),
                                    )
                                });
                            entries.push(
                                DirectoryEntry::new(name, metadata(&entry.attrs))
                                    .with_owner(owner, group)
                                    .with_ids(entry.attrs.uid.zip(entry.attrs.gid)),
                            );
                        }
                    }
                    Err(Error::Status(status)) if status.status_code == StatusCode::Eof => break,
                    Err(error) => return Err(error.into()),
                }
            }
            Ok(entries)
        }
        .await;
        let closed = self.raw.close(handle).await;
        let entries = result?;
        closed?;
        Ok(entries)
    }
}
impl RemoteFs for SftpClient {
    async fn metadata(&self, path: &RemotePath) -> Result<Option<FileMetadata>> {
        match self.raw.lstat(self.wire(path)?).await {
            Ok(attrs) => Ok(Some(metadata(&attrs.attrs))),
            Err(Error::Status(status)) if status.status_code == StatusCode::NoSuchFile => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
    async fn stat(&self, path: &RemotePath) -> Result<Option<FileMetadata>> {
        match self.raw.stat(self.wire(path)?).await {
            Ok(attrs) => Ok(Some(metadata(&attrs.attrs))),
            Err(Error::Status(status)) if status.status_code == StatusCode::NoSuchFile => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
    async fn read_dir(&self, path: &RemotePath) -> Result<Vec<DirectoryEntry>> {
        self.read_entries(path, false).await
    }
    async fn open(&self, path: &RemotePath, create: bool) -> Result<SftpHandle> {
        let flags = if create {
            OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE
        } else {
            OpenFlags::WRITE
        };
        Ok(self
            .raw
            .open(self.wire(path)?, flags, FileAttributes::empty())
            .await?
            .handle)
    }
    async fn open_replace(&self, path: &RemotePath) -> Result<SftpHandle> {
        Ok(self
            .raw
            .open(
                self.wire(path)?,
                OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
                FileAttributes::empty(),
            )
            .await?
            .handle)
    }
    async fn open_read(&self, path: &RemotePath) -> Result<SftpHandle> {
        Ok(self
            .raw
            .open(self.wire(path)?, OpenFlags::READ, FileAttributes::empty())
            .await?
            .handle)
    }
    async fn read(&self, handle: &SftpHandle, offset: u64, len: u32) -> Result<Option<Vec<u8>>> {
        match self.raw.read(handle, offset, len).await {
            Ok(data) => Ok(Some(data.data)),
            Err(Error::Status(status)) if status.status_code == StatusCode::Eof => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
    async fn write(&self, handle: &SftpHandle, offset: u64, bytes: Vec<u8>) -> Result<()> {
        self.raw.write(handle, offset, bytes).await?;
        Ok(())
    }
    async fn close(&self, handle: &SftpHandle) -> Result<()> {
        self.raw.close(handle).await?;
        Ok(())
    }

    async fn attributes(
        &self,
        path: &RemotePath,
        modified: Option<u32>,
        permissions: Option<u32>,
    ) -> Result<()> {
        self.raw
            .setstat(
                self.wire(path)?,
                FileAttributes {
                    mtime: modified,
                    atime: modified,
                    permissions: permissions.map(|p| p & 0o777),
                    ..FileAttributes::empty()
                },
            )
            .await?;
        Ok(())
    }
    async fn mkdir(&self, path: &RemotePath) -> Result<()> {
        self.raw
            .mkdir(self.wire(path)?, FileAttributes::empty())
            .await?;
        Ok(())
    }
    async fn symlink(&self, target: &str, path: &RemotePath) -> Result<()> {
        self.raw
            .symlink(self.encoded(target)?, self.wire(path)?)
            .await?;
        Ok(())
    }
    async fn readlink(&self, path: &RemotePath) -> Result<String> {
        self.checked(
            &self
                .raw
                .readlink(self.wire(path)?)
                .await?
                .files
                .first()
                .ok_or_else(|| anyhow!(SftpError::NoLinkTarget))?
                .filename,
        )
    }
    async fn rename(&self, from: &RemotePath, to: &RemotePath) -> Result<()> {
        self.raw.rename(self.wire(from)?, self.wire(to)?).await?;
        Ok(())
    }
    async fn remove(&self, path: &RemotePath) -> Result<()> {
        match self.raw.remove(self.wire(path)?).await {
            Ok(_) => Ok(()),
            Err(Error::Status(s)) if s.status_code == StatusCode::NoSuchFile => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
    async fn rmdir(&self, path: &RemotePath) -> Result<()> {
        self.raw.rmdir(self.wire(path)?).await?;
        Ok(())
    }
    async fn set_properties(
        &self,
        path: &RemotePath,
        permissions: Option<u32>,
        ids: Option<(u32, u32)>,
    ) -> Result<()> {
        self.raw
            .setstat(
                self.wire(path)?,
                FileAttributes {
                    permissions: permissions.map(|mode| mode & 0o7777),
                    uid: ids.map(|(uid, _)| uid),
                    gid: ids.map(|(_, gid)| gid),
                    ..FileAttributes::empty()
                },
            )
            .await?;
        Ok(())
    }
    async fn ids(&self, path: &RemotePath) -> Result<Option<(u32, u32)>> {
        match self.raw.lstat(self.wire(path)?).await {
            Ok(attrs) => Ok(attrs.attrs.uid.zip(attrs.attrs.gid)),
            Err(Error::Status(status)) if status.status_code == StatusCode::NoSuchFile => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}
fn metadata(attrs: &FileAttributes) -> FileMetadata {
    // Compare the whole type field: russh-sftp's `is_dir()` tests one bit,
    // which sockets and block devices also carry.
    let kind = match attrs.permissions.map(|mode| mode & 0o170_000) {
        Some(0o040_000) => EntryKind::Directory,
        Some(0o120_000) => EntryKind::Symlink,
        Some(0o100_000) => EntryKind::File,
        _ => EntryKind::Other,
    };
    FileMetadata::new(
        kind,
        attrs.size.unwrap_or(0),
        attrs.mtime,
        attrs.permissions,
    )
}
/// The SFTP stream, telling when the server side has ended. russh ends it
/// when the channel or the whole SSH connection closes, including when
/// keepalives go unanswered after the network drops; russh-sftp keeps that
/// to itself until the next request fails. Watching it lets an idle SFTP tab
/// notice at the same moment a terminal on the same host does.
struct WatchedStream<S> {
    inner: S,
    closed: watch::Sender<bool>,
}

impl<S: AsyncRead + Unpin> AsyncRead for WatchedStream<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        let wanted = buf.remaining() > 0;
        let before = buf.filled().len();
        let poll = Pin::new(&mut this.inner).poll_read(cx, buf);
        // Nothing read into room for something is the end of the stream.
        if let Poll::Ready(result) = &poll
            && (result.is_err() || (wanted && buf.filled().len() == before))
        {
            this.closed.send_replace(true);
        }
        poll
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for WatchedStream<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.get_mut().inner).poll_write(cx, buf)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

/// The terminal a channel rides on has no connection to open it on: not
/// up yet, gone, or between reconnects. Retried like a dropped network,
/// since the terminal may well be back by the next attempt.
#[derive(Debug)]
pub struct TerminalNotConnected;

impl std::fmt::Display for TerminalNotConnected {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the terminal isn't connected")
    }
}

impl std::error::Error for TerminalNotConnected {}

/// Whether `error` is the connection failing under the SFTP session, which
/// a transfer reconnects for, as opposed to the server refusing a request.
pub fn is_network_error(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        if cause.is::<TerminalNotConnected>() {
            return true;
        }
        if cause.downcast_ref::<russh::Error>().is_some_and(|e| {
            matches!(
                e,
                russh::Error::Disconnect
                    | russh::Error::HUP
                    | russh::Error::ConnectionTimeout
                    | russh::Error::KeepaliveTimeout
                    | russh::Error::InactivityTimeout
            )
        }) {
            return true;
        }
        cause.downcast_ref::<std::io::Error>().is_some_and(|e| {
            matches!(
                e.kind(),
                std::io::ErrorKind::NotConnected
                    | std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::TimedOut
                    | std::io::ErrorKind::UnexpectedEof
                    | std::io::ErrorKind::BrokenPipe
            )
        }) || cause
            .downcast_ref::<Error>()
            .is_some_and(|error| match error {
                Error::IO(_) | Error::Timeout => true,
                // `session closed`: the SSH channel under the SFTP session is
                // gone, as when the network drops; russh-sftp says so before
                // sending anything more.
                Error::UnexpectedBehavior(message) => {
                    message == "sender dropped"
                        || message == "session closed"
                        || message.contains("SendError")
                        || message.contains("RecvError")
                }
                Error::Status(status) => matches!(
                    status.status_code,
                    StatusCode::ConnectionLost | StatusCode::NoConnection
                ),
                _ => false,
            })
    })
}

/// Owner and group from an SFTP v3 `longname`, the server's `ls -l` line:
/// `drwxr-xr-x    2 root     root         4096 Jan  1 12:00 name`. `None` when
/// the line does not have that shape; callers fall back to numeric ids.
pub(crate) fn parse_longname(line: &str) -> Option<(String, String)> {
    let mut fields = line.split_whitespace();
    let mode = fields.next()?;
    let mut chars = mode.chars();
    if !chars.next().is_some_and(|c| "-dlcbpsD".contains(c))
        || chars.by_ref().take(9).count() != 9
        || !mode
            .chars()
            .skip(1)
            .take(9)
            .all(|c| "rwxsStTl-".contains(c))
    {
        return None;
    }
    fields.next()?.parse::<u64>().ok()?;
    let owner = fields.next()?;
    let group = fields.next()?;
    fields.next()?.parse::<u64>().ok()?;
    Some((owner.to_string(), group.to_string()))
}

/// Whether `value` stands for a name that was not in the host's encoding:
/// U+FFFD is where its bytes were, and it is only to be seen.
fn is_lossy(value: &str) -> bool {
    value.contains(char::REPLACEMENT_CHARACTER)
}

#[cfg(test)]
mod longname_tests {
    use super::parse_longname;

    #[test]
    fn parses_openssh_and_rejects_other_shapes() {
        assert_eq!(
            parse_longname("drwxr-xr-x    2 root     wheel        4096 Jan  1 12:00 bin"),
            Some(("root".into(), "wheel".into()))
        );
        assert_eq!(
            parse_longname("-rw-r--r--+   1 用户 staff 12 Sep 24 10:36 文件 甲.txt"),
            Some(("用户".into(), "staff".into()))
        );
        assert_eq!(
            parse_longname("lrwxrwxrwx 1 0 0 7 Apr 22  2024 bin -> usr/bin"),
            Some(("0".into(), "0".into()))
        );
        assert_eq!(parse_longname(""), None);
        assert_eq!(parse_longname("bin"), None);
        assert_eq!(parse_longname("drwxr-xr-x root root 4096 Jan 1 bin"), None);
        assert_eq!(
            parse_longname("xrwxr-xr-x 1 root root 1 Jan 1 12:00 x"),
            None
        );
    }
}

#[cfg(test)]
mod network_error_tests {
    use super::{Error, TerminalNotConnected, is_network_error};

    #[test]
    fn a_closed_session_is_a_lost_connection() {
        let closed = anyhow::Error::new(Error::UnexpectedBehavior("session closed".into()))
            .context("无法读取目录");
        assert!(is_network_error(&closed));
        let other = anyhow::Error::new(Error::UnexpectedBehavior("bad packet".into()));
        assert!(!is_network_error(&other));
    }

    /// 文件 waits for its terminal to come back, but a server without SFTP
    /// is not asked again and again.
    #[test]
    fn a_terminal_without_a_connection_is_retried_and_a_refusal_is_not() {
        let gone = anyhow::Error::new(TerminalNotConnected).context("无法读取目录");
        assert!(is_network_error(&gone));
        assert!(!is_network_error(&anyhow::anyhow!("服务器没有开启 SFTP")));
    }
}

/// Issue #117: names in GBK, on a host set to it and on one left at UTF-8.
#[cfg(test)]
mod charset_tests {
    use super::*;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};

    /// 中文.txt in GBK.
    const GBK_NAME: &[u8] = b"\xd6\xd0\xce\xc4.txt";
    /// A handle need not be text.
    const HANDLE: &[u8] = b"\x00\xff\xd6";

    /// The requests a server got after INIT: the type and the rest of the
    /// packet, less the request's id.
    type Requests = Arc<Mutex<Vec<(u8, Vec<u8>)>>>;

    fn put(packet: &mut Vec<u8>, bytes: &[u8]) {
        packet.extend((bytes.len() as u32).to_be_bytes());
        packet.extend(bytes);
    }

    fn string(bytes: &[u8]) -> Vec<u8> {
        let mut packet = Vec::new();
        put(&mut packet, bytes);
        packet
    }

    fn status(id: &[u8], code: u32) -> Vec<u8> {
        let mut reply = vec![101];
        reply.extend(id);
        reply.extend(code.to_be_bytes());
        put(&mut reply, b"");
        put(&mut reply, b"");
        reply
    }

    /// NAME: `names` as they are, each a file, rw-r--r--.
    fn name(id: &[u8], names: &[&[u8]]) -> Vec<u8> {
        let mut reply = vec![104];
        reply.extend(id);
        reply.extend((names.len() as u32).to_be_bytes());
        for name in names {
            put(&mut reply, name);
            put(&mut reply, b"");
            reply.extend(4u32.to_be_bytes());
            reply.extend(0o100_644u32.to_be_bytes());
        }
        reply
    }

    /// A server whose one folder holds `names`, whose links all point to
    /// [`GBK_NAME`], and which agrees to every change.
    async fn serve(mut stream: DuplexStream, names: Vec<&'static [u8]>, requests: Requests) {
        let mut listed = false;
        loop {
            let mut length = [0; 4];
            if stream.read_exact(&mut length).await.is_err() {
                return;
            }
            let mut packet = vec![0; u32::from_be_bytes(length) as usize];
            stream.read_exact(&mut packet).await.unwrap();
            let id = &packet[1..5];
            if packet[0] != 1 {
                requests
                    .lock()
                    .unwrap()
                    .push((packet[0], packet[5..].to_vec()));
            }
            let reply = match packet[0] {
                // INIT: version 3.
                1 => [&[2][..], &3u32.to_be_bytes()].concat(),
                // REALPATH: what was asked.
                16 => name(id, &[&packet[9..]]),
                // OPEN, OPENDIR: a handle.
                3 | 11 => {
                    let mut reply = vec![102];
                    reply.extend(id);
                    put(&mut reply, HANDLE);
                    reply
                }
                // READDIR: the names, then the end.
                12 if !std::mem::replace(&mut listed, true) => name(id, &names),
                12 => status(id, 1),
                // READLINK.
                19 => name(id, &[GBK_NAME]),
                // CLOSE, SETSTAT, REMOVE, MKDIR, RMDIR, RENAME, SYMLINK.
                4 | 9 | 13 | 14 | 15 | 18 | 20 => status(id, 0),
                _ => status(id, 8),
            };
            stream
                .write_all(&(reply.len() as u32).to_be_bytes())
                .await
                .unwrap();
            stream.write_all(&reply).await.unwrap();
        }
    }

    async fn client(charset: Charset, names: Vec<&'static [u8]>) -> (SftpClient, Requests) {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        let requests = Requests::default();
        tokio::spawn(serve(theirs, names, requests.clone()));
        let client = SftpClient::initialize(ours, None, "test".into(), charset)
            .await
            .unwrap();
        (client, requests)
    }

    fn sftp_error(error: &anyhow::Error) -> &SftpError {
        error.downcast_ref().unwrap()
    }

    #[tokio::test]
    async fn names_are_read_and_sent_in_the_hosts_encoding() {
        let (client, requests) = client(Charset::Gbk, vec![b"readme.txt", GBK_NAME]).await;
        let srv = RemotePath::new("/数据").unwrap();
        let listing = client.list(&srv).await.unwrap();
        assert_eq!(listing.path(), "/数据");
        let names: Vec<&str> = listing.entries().iter().map(|e| e.name()).collect();
        assert_eq!(names, ["readme.txt", "中文.txt"]);

        let folder: &[u8] = b"/\xca\xfd\xbe\xdd";
        let file = [folder, b"/", GBK_NAME].concat();
        let path = srv.join("中文.txt").unwrap();
        requests.lock().unwrap().clear();
        let handle = client.open_read(&path).await.unwrap();
        client.close(&handle).await.unwrap();
        client.rename(&path, &srv).await.unwrap();
        client.remove(&path).await.unwrap();
        client.mkdir(&path).await.unwrap();
        client.symlink("中文.txt", &srv).await.unwrap();
        assert_eq!(client.readlink(&path).await.unwrap(), "中文.txt");
        let sent = requests.lock().unwrap().clone();
        let open = [string(&file), vec![0, 0, 0, 1, 0, 0, 0, 0]].concat();
        assert_eq!(
            sent,
            [
                (3, open),
                (4, string(HANDLE)),
                (18, [string(&file), string(folder)].concat()),
                (13, string(&file)),
                (14, [string(&file), vec![0; 4]].concat()),
                (20, [string(GBK_NAME), string(folder)].concat()),
                (19, string(&file)),
            ]
        );
    }

    #[tokio::test]
    async fn a_name_the_encoding_lacks_is_refused_and_not_sent() {
        let (client, requests) = client(Charset::Gbk, vec![]).await;
        let path = RemotePath::new("/srv/😀.txt").unwrap();
        let refused = client.mkdir(&path).await.unwrap_err();
        assert_eq!(
            sftp_error(&refused),
            &SftpError::NameNotInCharset {
                name: "😀.txt".into()
            }
        );
        assert!(requests.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn browsing_lists_a_name_in_another_encoding_to_be_seen() {
        let (client, _) = client(Charset::Utf8, vec![b"readme.txt", GBK_NAME]).await;
        let srv = RemotePath::new("/srv").unwrap();
        let listing = client.list(&srv).await.unwrap();
        let names: Vec<&str> = listing.entries().iter().map(|e| e.name()).collect();
        assert_eq!(names.len(), 2);
        assert_eq!(names[0], "readme.txt");
        assert!(names[1].contains(char::REPLACEMENT_CHARACTER), "{names:?}");
        assert!(names[1].ends_with(".txt"), "{names:?}");
        // Nothing can be asked of it.
        let refused = srv.join(names[1]).unwrap_err();
        assert_eq!(sftp_error(&refused), &SftpError::AmbiguousName);
    }

    #[tokio::test]
    async fn what_acts_on_a_directory_stops_on_a_name_in_another_encoding() {
        let (client, _) = client(Charset::Utf8, vec![b"readme.txt", GBK_NAME]).await;
        let srv = RemotePath::new("/srv").unwrap();
        let refused = client.read_dir(&srv).await.unwrap_err();
        assert_eq!(sftp_error(&refused), &SftpError::AmbiguousName);
    }
}
