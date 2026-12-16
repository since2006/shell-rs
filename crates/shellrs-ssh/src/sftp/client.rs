use super::{
    DirectoryEntry, DirectoryListing, EntryKind, FileMetadata, RemotePath, SftpChannelOpener,
    SftpError,
};
use crate::{Latency, SshConnectionConfig, SshConnector, SshHandle, SshPrompts};
use anyhow::{Result, anyhow, bail};
use futures::StreamExt as _;
use russh_sftp::{
    client::{RawSftpSession, error::Error},
    protocol::{FileAttributes, OpenFlags, StatusCode},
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
    async fn open(&self, path: &RemotePath, create: bool) -> Result<String>;
    /// Open a file to write it over in place: truncated, or created when it
    /// is missing. Follows links, so the file a link points at is written.
    async fn open_replace(&self, path: &RemotePath) -> Result<String>;
    /// Open an existing file for reading.
    async fn open_read(&self, path: &RemotePath) -> Result<String>;
    /// Up to `len` bytes at `offset`; may return fewer. `None` at end of file.
    async fn read(&self, handle: &str, offset: u64, len: u32) -> Result<Option<Vec<u8>>>;
    async fn write(&self, handle: &str, offset: u64, bytes: Vec<u8>) -> Result<()>;
    async fn close(&self, handle: &str) -> Result<()>;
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
    /// The directory a JumpServer bastion's SFTP server is rooted at on the
    /// asset, when the route goes through one: koko maps its `/` to the
    /// platform's `sftp_home` (typically `/tmp`).
    sftp_root: Option<String>,
}
impl SftpClient {
    pub async fn connect(
        connector: &SshConnector,
        config: &SshConnectionConfig,
        prompts: Arc<SshPrompts>,
    ) -> Result<Self> {
        let (ssh, fingerprint, sftp_root) = connector.connect_for_sftp(config, prompts).await?;
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            let channel = ssh.channel_open_session().await?;
            channel.request_subsystem(true, "sftp").await?;
            Self::initialize(channel.into_stream(), Some(ssh), fingerprint, sftp_root).await
        })
        .await
        .map_err(|_| anyhow!(SftpError::StartTimeout))?
    }
    /// Start SFTP on a channel `opener` opens on a connection someone else
    /// holds, such as beside a remote terminal's shell: no login of its own,
    /// and no round trips to measure, since the connection is not its own.
    pub async fn on_channel(opener: &dyn SftpChannelOpener) -> Result<Self> {
        let channel = opener.open().await?;
        tokio::time::timeout(
            std::time::Duration::from_secs(15),
            Self::initialize(channel.stream, None, channel.fingerprint, None),
        )
        .await
        .map_err(|_| anyhow!(SftpError::StartTimeout))?
    }
    async fn initialize<S>(
        stream: S,
        ssh: Option<SshHandle>,
        fingerprint: String,
        sftp_root: Option<String>,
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
            sftp_root,
        })
    }
    /// The asset-side root of a JumpServer SFTP session, when there is one.
    pub fn sftp_root(&self) -> Option<&str> {
        self.sftp_root.as_deref()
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
        let mut child = tokio::process::Command::new(executable)
            .current_dir(directory)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let stream = tokio::io::join(child.stdout.take().unwrap(), child.stdin.take().unwrap());
        let client = Self::initialize(stream, None, "local-test-key".into(), None).await?;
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
    pub async fn canonicalize(&self, path: &RemotePath) -> Result<RemotePath> {
        let response = self.raw.realpath(path.as_str()).await?;
        RemotePath::new(checked_text(
            &response
                .files
                .first()
                .ok_or_else(|| anyhow!(SftpError::NoPath))?
                .filename,
        )?)
    }
    /// A directory for the browser: canonical path, owners, and what each
    /// link points to (resolved concurrently, one `stat` per link). A name
    /// that is not UTF-8 is listed as it decodes, with U+FFFD in it, to be
    /// seen: every path made from it is refused (issue #117, an old
    /// bastion host's GBK names). Everything else that reads a directory
    /// stops on one instead, as it would act on what it finds.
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
    /// `keep_lossy`, one whose name is not UTF-8 is kept, U+FFFD in it,
    /// rather than stopping the whole.
    async fn read_entries(
        &self,
        path: &RemotePath,
        keep_lossy: bool,
    ) -> Result<Vec<DirectoryEntry>> {
        let handle = self.raw.opendir(path.as_str()).await?.handle;
        let result: Result<Vec<DirectoryEntry>> = async {
            let mut entries = Vec::new();
            loop {
                match self.raw.readdir(&handle).await {
                    Ok(page) => {
                        for entry in page.files {
                            if matches!(entry.filename.as_str(), "." | "..") {
                                continue;
                            }
                            if keep_lossy && is_lossy(&entry.filename) {
                                // Only to be seen; still a name of one item.
                                if entry.filename.contains(['/', '\0']) {
                                    bail!(SftpError::FileNameInvalid {
                                        name: entry.filename
                                    });
                                }
                            } else {
                                checked_text(&entry.filename)?;
                                path.join(&entry.filename)?;
                            }
                            let (owner, group) = parse_longname(&entry.longname)
                                .map(|(owner, group)| (Some(owner), Some(group)))
                                .unwrap_or_else(|| {
                                    (
                                        entry.attrs.uid.map(|id| id.to_string()),
                                        entry.attrs.gid.map(|id| id.to_string()),
                                    )
                                });
                            entries.push(
                                DirectoryEntry::new(entry.filename, metadata(&entry.attrs))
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
        match self.raw.lstat(path.as_str()).await {
            Ok(attrs) => Ok(Some(metadata(&attrs.attrs))),
            Err(Error::Status(status)) if status.status_code == StatusCode::NoSuchFile => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
    async fn stat(&self, path: &RemotePath) -> Result<Option<FileMetadata>> {
        match self.raw.stat(path.as_str()).await {
            Ok(attrs) => Ok(Some(metadata(&attrs.attrs))),
            Err(Error::Status(status)) if status.status_code == StatusCode::NoSuchFile => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
    async fn read_dir(&self, path: &RemotePath) -> Result<Vec<DirectoryEntry>> {
        self.read_entries(path, false).await
    }
    async fn open(&self, path: &RemotePath, create: bool) -> Result<String> {
        let flags = if create {
            OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE
        } else {
            OpenFlags::WRITE
        };
        Ok(self
            .raw
            .open(path.as_str(), flags, FileAttributes::empty())
            .await?
            .handle)
    }
    async fn open_replace(&self, path: &RemotePath) -> Result<String> {
        Ok(self
            .raw
            .open(
                path.as_str(),
                OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
                FileAttributes::empty(),
            )
            .await?
            .handle)
    }
    async fn open_read(&self, path: &RemotePath) -> Result<String> {
        Ok(self
            .raw
            .open(path.as_str(), OpenFlags::READ, FileAttributes::empty())
            .await?
            .handle)
    }
    async fn read(&self, handle: &str, offset: u64, len: u32) -> Result<Option<Vec<u8>>> {
        match self.raw.read(handle, offset, len).await {
            Ok(data) => Ok(Some(data.data)),
            Err(Error::Status(status)) if status.status_code == StatusCode::Eof => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
    async fn write(&self, handle: &str, offset: u64, bytes: Vec<u8>) -> Result<()> {
        self.raw.write(handle, offset, bytes).await?;
        Ok(())
    }
    async fn close(&self, handle: &str) -> Result<()> {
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
                path.as_str(),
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
            .mkdir(path.as_str(), FileAttributes::empty())
            .await?;
        Ok(())
    }
    async fn symlink(&self, target: &str, path: &RemotePath) -> Result<()> {
        self.raw.symlink(target, path.as_str()).await?;
        Ok(())
    }
    async fn readlink(&self, path: &RemotePath) -> Result<String> {
        checked_text(
            &self
                .raw
                .readlink(path.as_str())
                .await?
                .files
                .first()
                .ok_or_else(|| anyhow!(SftpError::NoLinkTarget))?
                .filename,
        )
    }
    async fn rename(&self, from: &RemotePath, to: &RemotePath) -> Result<()> {
        self.raw.rename(from.as_str(), to.as_str()).await?;
        Ok(())
    }
    async fn remove(&self, path: &RemotePath) -> Result<()> {
        match self.raw.remove(path.as_str()).await {
            Ok(_) => Ok(()),
            Err(Error::Status(s)) if s.status_code == StatusCode::NoSuchFile => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
    async fn rmdir(&self, path: &RemotePath) -> Result<()> {
        self.raw.rmdir(path.as_str()).await?;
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
                path.as_str(),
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
        match self.raw.lstat(path.as_str()).await {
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

// russh-sftp v3 decodes wire strings lossily. Refuse ambiguous names before
// they can become a path for navigation or mutation.
fn checked_text(value: &str) -> Result<String> {
    if is_lossy(value) {
        bail!(SftpError::AmbiguousName);
    }
    Ok(value.to_string())
}

/// Whether `value` came from bytes that were not UTF-8: russh-sftp put
/// U+FFFD where they were, and what they were is gone.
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

/// Issue #117: an old bastion host lists names in GBK, which russh-sftp
/// can only turn into U+FFFD.
#[cfg(test)]
mod lossy_name_tests {
    use super::*;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};

    /// 中文.txt in GBK.
    const GBK_NAME: &[u8] = b"\xd6\xd0\xce\xc4.txt";

    fn put(packet: &mut Vec<u8>, bytes: &[u8]) {
        packet.extend((bytes.len() as u32).to_be_bytes());
        packet.extend(bytes);
    }

    fn status(id: &[u8], code: u32) -> Vec<u8> {
        let mut reply = vec![101];
        reply.extend(id);
        reply.extend(code.to_be_bytes());
        put(&mut reply, b"");
        put(&mut reply, b"");
        reply
    }

    /// Just what reading `/srv` asks, its entries named `names` as they
    /// are, each a file.
    async fn serve(mut stream: DuplexStream, names: Vec<&'static [u8]>) {
        let mut listed = false;
        loop {
            let mut length = [0; 4];
            if stream.read_exact(&mut length).await.is_err() {
                return;
            }
            let mut packet = vec![0; u32::from_be_bytes(length) as usize];
            stream.read_exact(&mut packet).await.unwrap();
            let id = &packet[1..5];
            let reply = match packet[0] {
                // INIT: version 3.
                1 => [&[2][..], &3u32.to_be_bytes()].concat(),
                // REALPATH: /srv.
                16 => {
                    let mut reply = vec![104];
                    reply.extend(id);
                    reply.extend(1u32.to_be_bytes());
                    put(&mut reply, b"/srv");
                    put(&mut reply, b"/srv");
                    reply.extend(0u32.to_be_bytes());
                    reply
                }
                // OPENDIR: a handle.
                11 => {
                    let mut reply = vec![102];
                    reply.extend(id);
                    put(&mut reply, b"h");
                    reply
                }
                // READDIR: the names, then the end.
                12 if !std::mem::replace(&mut listed, true) => {
                    let mut reply = vec![104];
                    reply.extend(id);
                    reply.extend((names.len() as u32).to_be_bytes());
                    for name in &names {
                        put(&mut reply, name);
                        put(&mut reply, b"");
                        // Permissions only: a file, rw-r--r--.
                        reply.extend(4u32.to_be_bytes());
                        reply.extend(0o100_644u32.to_be_bytes());
                    }
                    reply
                }
                12 => status(id, 1),
                // CLOSE.
                4 => status(id, 0),
                _ => status(id, 8),
            };
            stream
                .write_all(&(reply.len() as u32).to_be_bytes())
                .await
                .unwrap();
            stream.write_all(&reply).await.unwrap();
        }
    }

    async fn client(names: Vec<&'static [u8]>) -> SftpClient {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve(theirs, names));
        SftpClient::initialize(ours, None, "test".into(), None)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn browsing_lists_a_name_that_is_not_utf_8_to_be_seen() {
        let client = client(vec![b"readme.txt", GBK_NAME]).await;
        let srv = RemotePath::new("/srv").unwrap();
        let listing = client.list(&srv).await.unwrap();
        let names: Vec<&str> = listing.entries().iter().map(|e| e.name()).collect();
        assert_eq!(names.len(), 2);
        assert_eq!(names[0], "readme.txt");
        assert!(names[1].contains(char::REPLACEMENT_CHARACTER), "{names:?}");
        assert!(names[1].ends_with(".txt"), "{names:?}");
        // Nothing can be asked of it.
        let refused = srv.join(names[1]).unwrap_err();
        assert_eq!(
            refused.downcast_ref::<SftpError>(),
            Some(&SftpError::AmbiguousName)
        );
    }

    #[tokio::test]
    async fn what_acts_on_a_directory_stops_on_a_name_that_is_not_utf_8() {
        let client = client(vec![b"readme.txt", GBK_NAME]).await;
        let srv = RemotePath::new("/srv").unwrap();
        let refused = client.read_dir(&srv).await.unwrap_err();
        assert_eq!(
            refused.downcast_ref::<SftpError>(),
            Some(&SftpError::AmbiguousName)
        );
    }
}
