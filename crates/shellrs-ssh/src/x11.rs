//! X11 forwarding from a terminal's shell to this computer's X server (启用
//! X11 转发), as `ssh -Y` and PuTTY do it.
//!
//! The server is given a cookie made up for the connection, never the X
//! server's own: it hands that one to the programs it runs. Each X11 channel
//! it opens back starts with the program's connection setup, which must
//! carry that cookie; it is taken out, the X server's own cookie from
//! `~/.Xauthority` (or none, for an X server that asks for none, as VcXsrv
//! and Xming by default) is put in its place, and from there on the bytes go
//! as they are. A channel with another cookie is refused, as is one on a
//! connection that never asked for X11.
//!
//! Where the X server is comes from `DISPLAY`, as for any X program here;
//! on Windows, where it is seldom set, `localhost:0` is the X servers'
//! default. The display is looked up as the terminal connects, the X server
//! only reached when a program opens a window, and its cookie read then.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use russh::{Channel, ChannelMsg, client};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::watch;
use zeroize::Zeroizing;

use super::connection::SshPrompts;
use super::log::LogEvent;
use super::session::ChannelStream;

/// The only authentication forwarded: what X servers ask for nowadays.
const COOKIE_PROTOCOL: &str = "MIT-MAGIC-COOKIE-1";
/// How long the server has to answer the request, before it is taken as
/// refused and the shell starts without it.
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
/// How long this computer's X server has to take a connection.
const DISPLAY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a program on the server has to send its connection setup once
/// its channel is open.
const SETUP_TIMEOUT: Duration = Duration::from_secs(30);
/// The X protocol's TCP ports start here, display 0's.
const X_TCP_PORT: u16 = 6000;

/// Xauthority's address families, as libXau has them.
const FAMILY_INTERNET: u16 = 0;
const FAMILY_INTERNET6: u16 = 6;
const FAMILY_LOCAL: u16 = 256;
const FAMILY_WILD: u16 = 65535;

/// Where a connector finds the X server a terminal forwards X11 to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum X11Location {
    /// This computer's: the display `DISPLAY` names (on Windows
    /// `localhost:0` when it names none), with the cookies of
    /// `XAUTHORITY`, else `~/.Xauthority`.
    #[default]
    System,
    /// The display `display` names, with the cookies of `authority`.
    /// Tests use it rather than change the process's environment.
    At {
        display: String,
        authority: Option<PathBuf>,
    },
    /// None at all, as on a phone: a terminal asks for no X11.
    None,
}

impl X11Location {
    /// The display and the cookie file, `None` for the display when there
    /// is none to forward to.
    fn resolve(&self) -> Option<(Option<X11Display>, Option<PathBuf>)> {
        match self {
            X11Location::System => {
                let display = std::env::var("DISPLAY")
                    .ok()
                    .filter(|display| !display.is_empty())
                    .or_else(|| cfg!(windows).then(|| "localhost:0".to_string()));
                let authority = std::env::var_os("XAUTHORITY")
                    .filter(|path| !path.is_empty())
                    .map(PathBuf::from)
                    .or_else(|| dirs::home_dir().map(|home| home.join(".Xauthority")));
                Some((display.as_deref().and_then(X11Display::parse), authority))
            }
            X11Location::At { display, authority } => {
                Some((X11Display::parse(display), authority.clone()))
            }
            X11Location::None => None,
        }
    }
}

/// An X server's display, as `DISPLAY` names it: `:0`, `localhost:10.0`,
/// macOS XQuartz's `/private/tmp/com.apple.launchd.…/org.xquartz:0`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct X11Display {
    /// As named, for the log.
    pub name: String,
    target: Target,
    number: u32,
    screen: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    /// A Unix socket of this computer's.
    Socket(PathBuf),
    /// A TCP port, of this computer's or another's.
    Tcp { host: String, port: u16 },
}

impl X11Display {
    /// `[protocol/][host]:number[.screen]` read as Xlib reads it; `None`
    /// for anything else. No host, or `unix`, is the display's socket in
    /// `/tmp/.X11-unix` (on Windows, with no such sockets, TCP on
    /// `localhost`); a host that is a path, as XQuartz's, is a socket at
    /// that path and `:number`.
    pub fn parse(name: &str) -> Option<Self> {
        let (host, display) = name.rsplit_once(':')?;
        let (number, screen) = match display.split_once('.') {
            Some((number, screen)) => (number, screen.parse().ok()?),
            None => (display, 0),
        };
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let number: u32 = number.parse().ok()?;
        let port = u16::try_from(number)
            .ok()
            .and_then(|number| X_TCP_PORT.checked_add(number));
        let (protocol, host) = match host.split_once('/') {
            Some((protocol, host)) if !host.starts_with('/') && !protocol.is_empty() => {
                (Some(protocol), host)
            }
            _ => (None, host),
        };
        let target = if host.starts_with('/') {
            Target::Socket(PathBuf::from(format!("{host}:{number}")))
        } else {
            let tcp = match protocol {
                Some("tcp" | "inet" | "inet6") => true,
                Some("unix" | "local") => false,
                Some(_) => return None,
                None => !(host.is_empty() || host == "unix"),
            };
            if tcp || cfg!(windows) {
                let host = match host.trim_start_matches('[').trim_end_matches(']') {
                    "" | "unix" => "localhost",
                    host => host,
                };
                Target::Tcp {
                    host: host.to_string(),
                    port: port?,
                }
            } else {
                Target::Socket(PathBuf::from(format!("/tmp/.X11-unix/X{number}")))
            }
        };
        Some(Self {
            name: name.to_string(),
            target,
            number,
            screen,
        })
    }

    /// A connection to the X server, and what its cookies are filed under.
    async fn connect(&self) -> std::io::Result<(Box<dyn ChannelStream>, AuthAddress)> {
        match &self.target {
            #[cfg(unix)]
            Target::Socket(path) => {
                let stream = tokio::net::UnixStream::connect(path).await?;
                Ok((Box::new(stream), AuthAddress::Local))
            }
            #[cfg(not(unix))]
            Target::Socket(_) => Err(std::io::ErrorKind::Unsupported.into()),
            Target::Tcp { host, port } => {
                let stream = tokio::net::TcpStream::connect((host.as_str(), *port)).await?;
                let _ = stream.set_nodelay(true);
                let peer = stream.peer_addr()?.ip();
                // Xlib files a loopback display's cookies as the local one's.
                let address = if peer.is_loopback() {
                    AuthAddress::Local
                } else {
                    AuthAddress::Ip(peer)
                };
                Ok((Box::new(stream), address))
            }
        }
    }
}

/// What an Xauthority entry has to name to be for the display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuthAddress {
    /// This computer, by its host name.
    Local,
    Ip(std::net::IpAddr),
}

/// One entry of an Xauthority file.
#[derive(Debug, PartialEq, Eq)]
struct AuthEntry {
    family: u16,
    address: Vec<u8>,
    number: Vec<u8>,
    name: Vec<u8>,
    data: Zeroizing<Vec<u8>>,
}

/// The entries of an Xauthority file; a damaged end is left out.
fn read_authority(bytes: &[u8]) -> Vec<AuthEntry> {
    fn field<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
        let (length, rest) = bytes.split_first_chunk::<2>()?;
        let length = usize::from(u16::from_be_bytes(*length));
        let field = rest.get(..length)?;
        *bytes = &rest[length..];
        Some(field)
    }
    let mut bytes = bytes;
    let mut entries = Vec::new();
    while let Some((family, rest)) = bytes.split_first_chunk::<2>() {
        let mut rest = rest;
        let entry = (|| {
            Some(AuthEntry {
                family: u16::from_be_bytes(*family),
                address: field(&mut rest)?.to_vec(),
                number: field(&mut rest)?.to_vec(),
                name: field(&mut rest)?.to_vec(),
                data: Zeroizing::new(field(&mut rest)?.to_vec()),
            })
        })();
        let Some(entry) = entry else {
            break;
        };
        entries.push(entry);
        bytes = rest;
    }
    entries
}

/// The cookie `entries` keep for display `number` at `address`, as libXau
/// picks it: the first entry for that address, or for any, and that
/// display, or any. `None` when there is none, or it is of another kind
/// than [`COOKIE_PROTOCOL`].
fn cookie_for(
    entries: &[AuthEntry],
    address: AuthAddress,
    hostname: &str,
    number: u32,
) -> Option<Zeroizing<Vec<u8>>> {
    let number = number.to_string();
    let entry = entries.iter().find(|entry| {
        let at = match (entry.family, address) {
            (FAMILY_WILD, _) => true,
            (FAMILY_LOCAL, AuthAddress::Local) => entry.address == hostname.as_bytes(),
            (FAMILY_INTERNET, AuthAddress::Ip(std::net::IpAddr::V4(ip))) => {
                entry.address == ip.octets()
            }
            (FAMILY_INTERNET6, AuthAddress::Ip(std::net::IpAddr::V6(ip))) => {
                entry.address == ip.octets()
            }
            _ => false,
        };
        at && (entry.number.is_empty() || entry.number == number.as_bytes())
    })?;
    (entry.name == COOKIE_PROTOCOL.as_bytes()).then(|| entry.data.clone())
}

/// This computer's name, as Xauthority's local entries have it.
fn hostname() -> String {
    #[cfg(unix)]
    {
        let mut name = [0u8; 256];
        // SAFETY: the buffer is as long as it is said to be.
        let done = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) };
        if done != 0 {
            return String::new();
        }
        let end = name
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(name.len());
        String::from_utf8_lossy(&name[..end]).into_owned()
    }
    #[cfg(not(unix))]
    {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    }
}

/// The start of an X connection, as a program sends it: which way round its
/// numbers are, the protocol version, and how it authenticates.
#[derive(Debug, PartialEq, Eq)]
struct Setup {
    big_endian: bool,
    version: [u8; 4],
    name: Vec<u8>,
    data: Zeroizing<Vec<u8>>,
}

impl Setup {
    /// Read the setup off `stream`.
    async fn read(stream: &mut (impl tokio::io::AsyncRead + Unpin)) -> std::io::Result<Self> {
        let mut head = [0u8; 12];
        stream.read_exact(&mut head).await?;
        let big_endian = match head[0] {
            b'B' => true,
            b'l' => false,
            _ => return Err(std::io::ErrorKind::InvalidData.into()),
        };
        let number = |bytes: [u8; 2]| {
            usize::from(if big_endian {
                u16::from_be_bytes(bytes)
            } else {
                u16::from_le_bytes(bytes)
            })
        };
        let name_length = number([head[6], head[7]]);
        let data_length = number([head[8], head[9]]);
        let mut name = vec![0; padded(name_length)];
        stream.read_exact(&mut name).await?;
        name.truncate(name_length);
        let mut data = Zeroizing::new(vec![0; padded(data_length)]);
        stream.read_exact(&mut data).await?;
        data.truncate(data_length);
        Ok(Self {
            big_endian,
            version: [head[2], head[3], head[4], head[5]],
            name,
            data,
        })
    }

    /// The setup as sent, authenticating with `cookie`, or with nothing.
    fn with_cookie(&self, cookie: Option<&[u8]>) -> Zeroizing<Vec<u8>> {
        let (name, data) = match cookie {
            Some(cookie) => (COOKIE_PROTOCOL.as_bytes(), cookie),
            None => (&[][..], &[][..]),
        };
        let number = |value: usize| {
            let value = value as u16;
            if self.big_endian {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            }
        };
        let mut bytes = Zeroizing::new(Vec::with_capacity(
            12 + padded(name.len()) + padded(data.len()),
        ));
        bytes.push(if self.big_endian { b'B' } else { b'l' });
        bytes.push(0);
        bytes.extend_from_slice(&self.version);
        bytes.extend_from_slice(&number(name.len()));
        bytes.extend_from_slice(&number(data.len()));
        bytes.extend_from_slice(&[0, 0]);
        for field in [name, data] {
            bytes.extend_from_slice(field);
            let end = bytes.len() + padded(field.len()) - field.len();
            bytes.resize(end, 0);
        }
        bytes
    }

    /// The X server's answer that refuses the connection, saying `reason`.
    fn refusal(&self, reason: &str) -> Vec<u8> {
        let reason = reason.as_bytes();
        let number = |value: u16| {
            if self.big_endian {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            }
        };
        let mut bytes = vec![0, reason.len() as u8];
        bytes.extend_from_slice(&self.version);
        bytes.extend_from_slice(&number((padded(reason.len()) / 4) as u16));
        bytes.extend_from_slice(reason);
        bytes.resize(8 + padded(reason.len()), 0);
        bytes
    }
}

/// `length` rounded up to a multiple of four, as X pads its strings.
fn padded(length: usize) -> usize {
    length.div_ceil(4) * 4
}

/// A program [`X11Forwarding::carrying`] counts, for as long as it is
/// carried: however its bytes stop, or its task is dropped with the
/// connection.
struct Carried<'a>(&'a watch::Sender<Option<usize>>);

impl<'a> Carried<'a> {
    fn new(carrying: &'a watch::Sender<Option<usize>>) -> Self {
        carrying.send_modify(|programs| {
            if let Some(programs) = programs {
                *programs += 1;
            }
        });
        Self(carrying)
    }
}

impl Drop for Carried<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|programs| {
            if let Some(programs) = programs {
                *programs = programs.saturating_sub(1);
            }
        });
    }
}

/// Whether `a` and `b` are the same, taking as long whatever differs.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (a, b)| diff | (a ^ b)) == 0
}

/// One terminal connection's X11 forwarding: the cookie made up for it, and
/// where its X11 channels go. The connection's handler holds it and the
/// shell asks with it ([`crate::open_shell`]); it takes channels only once
/// the shell has asked.
pub struct X11Forwarding {
    /// This computer's X server; `None` when there is none to forward to.
    display: Option<X11Display>,
    authority: Option<PathBuf>,
    /// The cookie the server is given, never the X server's.
    cookie: Zeroizing<[u8; 16]>,
    /// The shell asked, and the server did not say no.
    asked: AtomicBool,
    /// What it does now ([`Self::carrying`]).
    carrying: watch::Sender<Option<usize>>,
    broker: Arc<SshPrompts>,
}

impl X11Forwarding {
    /// Forwarding to the X server `location` names, telling the log of
    /// `broker`; `None` for a location of none.
    pub(crate) fn new(location: &X11Location, broker: Arc<SshPrompts>) -> Option<Arc<Self>> {
        let (display, authority) = location.resolve()?;
        let mut cookie = Zeroizing::new([0u8; 16]);
        getrandom::fill(&mut cookie[..]).ok()?;
        Some(Arc::new(Self {
            display,
            authority,
            cookie,
            asked: AtomicBool::new(false),
            carrying: watch::Sender::new(None),
            broker,
        }))
    }

    /// The X server windows go to, as `DISPLAY` names it; `None` when
    /// there is none.
    pub fn display(&self) -> Option<&str> {
        self.display.as_ref().map(|display| display.name.as_str())
    }

    /// What the forwarding does now, for a status bar: `None` until the
    /// server takes the shell's request, and for good if it does not; then
    /// how many programs it carries to the X server, changing as they come
    /// and go. A program counts once its cookie was right.
    pub fn carrying(&self) -> watch::Receiver<Option<usize>> {
        self.carrying.subscribe()
    }

    /// Ask the server, on the shell's `channel` before the shell starts, to
    /// forward X11. The pseudo-terminal was asked for just before, with a
    /// reply wanted: its reply comes first. Never fails the shell: a server
    /// that says no, or nothing, opens it without, and the log says so.
    pub(crate) async fn ask(&self, channel: &mut Channel<client::Msg>) {
        let Some(display) = &self.display else {
            self.broker.log(None, LogEvent::X11NoDisplay);
            return;
        };
        let cookie: String = self
            .cookie
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        // Before the server can answer: one quick to open a channel then is
        // not refused.
        self.asked.store(true, Ordering::Release);
        if channel
            .request_x11(true, false, COOKIE_PROTOCOL, cookie, display.screen)
            .await
            .is_err()
        {
            // The connection is gone: the shell fails next, and says why.
            self.asked.store(false, Ordering::Release);
            return;
        }
        let replies = async {
            let mut replies = 0;
            while let Some(message) = channel.wait().await {
                let ok = match message {
                    ChannelMsg::Success => true,
                    ChannelMsg::Failure => false,
                    _ => continue,
                };
                replies += 1;
                if replies == 2 {
                    return Some(ok);
                }
            }
            None
        };
        match tokio::time::timeout(REPLY_TIMEOUT, replies).await {
            Ok(Some(true)) => {
                self.carrying.send_replace(Some(0));
                self.broker.log(
                    None,
                    LogEvent::X11Forwarding {
                        display: display.name.clone(),
                    },
                );
            }
            Ok(None) => self.asked.store(false, Ordering::Release),
            Ok(Some(false)) | Err(_) => {
                self.asked.store(false, Ordering::Release);
                self.broker.log(None, LogEvent::X11Refused);
            }
        }
    }

    /// Whether the shell has asked for X11, so the server may open its
    /// channels.
    pub(crate) fn asked(&self) -> bool {
        self.asked.load(Ordering::Acquire)
    }

    /// Serve an X11 channel the server opened for a program at `from`: open
    /// it once the X server takes a connection, then check the program's
    /// cookie, give the X server its own, and pass the bytes on both ways
    /// until either end closes.
    pub(crate) async fn serve(
        self: Arc<Self>,
        channel: Channel<client::Msg>,
        reply: client::ChannelOpenHandle,
        from: String,
    ) {
        let Some(display) = &self.display else {
            reply.reject(russh::ChannelOpenFailure::ConnectFailed).await;
            return;
        };
        self.broker.log(None, LogEvent::X11Channel { from });
        let reached = tokio::time::timeout(DISPLAY_TIMEOUT, display.connect())
            .await
            .unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into()));
        let (mut local, address) = match reached {
            Ok(reached) => reached,
            Err(error) => {
                self.broker.log(
                    None,
                    LogEvent::X11DisplayUnreachable {
                        display: display.name.clone(),
                        error: error.to_string(),
                    },
                );
                reply.reject(russh::ChannelOpenFailure::ConnectFailed).await;
                return;
            }
        };
        reply.accept().await;
        let mut remote = channel.into_stream();
        let Ok(Ok(setup)) = tokio::time::timeout(SETUP_TIMEOUT, Setup::read(&mut remote)).await
        else {
            return;
        };
        if setup.name != COOKIE_PROTOCOL.as_bytes() || !same(&setup.data, &self.cookie[..]) {
            self.broker.log(None, LogEvent::X11WrongCookie);
            let _ = remote
                .write_all(&setup.refusal("ShellRS: wrong X11 authentication"))
                .await;
            let _ = remote.shutdown().await;
            return;
        }
        let _carried = Carried::new(&self.carrying);
        let cookie = self.cookie_for(display, address).await;
        if local
            .write_all(&setup.with_cookie(cookie.as_deref().map(Vec::as_slice)))
            .await
            .is_err()
        {
            return;
        }
        let _ = tokio::io::copy_bidirectional(&mut remote, &mut local).await;
    }

    /// The X server's own cookie for `display`, reached at `address`; `None`
    /// for an X server that keeps none.
    async fn cookie_for(
        &self,
        display: &X11Display,
        address: AuthAddress,
    ) -> Option<Zeroizing<Vec<u8>>> {
        let bytes = Zeroizing::new(tokio::fs::read(self.authority.as_deref()?).await.ok()?);
        cookie_for(
            &read_authority(&bytes),
            address,
            &hostname(),
            display.number,
        )
    }
}

#[cfg(all(test, unix))]
#[path = "x11_docker_tests.rs"]
mod docker_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn tcp(host: &str, port: u16) -> Target {
        Target::Tcp {
            host: host.into(),
            port,
        }
    }

    #[test]
    fn displays_are_read_as_xlib_reads_them() {
        let cases: &[(&str, Target, u32, u32)] = &[
            ("localhost:10.0", tcp("localhost", 6010), 10, 0),
            ("192.168.1.5:1.2", tcp("192.168.1.5", 6001), 1, 2),
            ("tcp/localhost:0", tcp("localhost", 6000), 0, 0),
            ("[::1]:3", tcp("::1", 6003), 3, 0),
            (
                "/private/tmp/com.apple.launchd.AbC/org.xquartz:0",
                Target::Socket("/private/tmp/com.apple.launchd.AbC/org.xquartz:0".into()),
                0,
                0,
            ),
        ];
        for (name, target, number, screen) in cases {
            let display = X11Display::parse(name).unwrap();
            assert_eq!(
                (&display.target, display.number, display.screen),
                (target, *number, *screen),
                "{name}"
            );
            assert_eq!(display.name, *name);
        }
        for local in [":0", "unix:0", ":0.0", "unix/:0"] {
            let display = X11Display::parse(local).unwrap();
            let expected = if cfg!(windows) {
                tcp("localhost", 6000)
            } else {
                Target::Socket("/tmp/.X11-unix/X0".into())
            };
            assert_eq!(display.target, expected, "{local}");
        }
        for wrong in [
            "",
            "localhost",
            ":",
            ":x",
            ":0.x",
            "host:70000",
            "ftp/host:0",
            ":-1",
        ] {
            assert_eq!(X11Display::parse(wrong), None, "{wrong}");
        }
    }

    /// An Xauthority entry, as `xauth` writes one.
    fn entry(family: u16, address: &[u8], number: &str, name: &str, data: &[u8]) -> Vec<u8> {
        let mut bytes = family.to_be_bytes().to_vec();
        for field in [address, number.as_bytes(), name.as_bytes(), data] {
            bytes.extend_from_slice(&(field.len() as u16).to_be_bytes());
            bytes.extend_from_slice(field);
        }
        bytes
    }

    #[test]
    fn the_cookie_is_the_display_s_on_this_computer() {
        let mut file = Vec::new();
        file.extend(entry(
            FAMILY_LOCAL,
            b"other",
            "0",
            COOKIE_PROTOCOL,
            b"other-0",
        ));
        file.extend(entry(FAMILY_LOCAL, b"mac", "1", COOKIE_PROTOCOL, b"mac-1"));
        file.extend(entry(FAMILY_LOCAL, b"mac", "0", COOKIE_PROTOCOL, b"mac-0"));
        file.extend(entry(
            FAMILY_INTERNET,
            &[10, 0, 0, 7],
            "0",
            COOKIE_PROTOCOL,
            b"ip-0",
        ));
        file.extend(entry(
            FAMILY_LOCAL,
            b"mac",
            "2",
            "XDM-AUTHORIZATION-1",
            b"xdm",
        ));
        // A damaged end is left out.
        file.extend([0x01, 0x00, 0x00, 0x09, b'm']);
        let entries = read_authority(&file);
        assert_eq!(entries.len(), 5);
        let found = |address, number| {
            cookie_for(&entries, address, "mac", number).map(|cookie| cookie.to_vec())
        };
        assert_eq!(found(AuthAddress::Local, 0), Some(b"mac-0".to_vec()));
        assert_eq!(found(AuthAddress::Local, 1), Some(b"mac-1".to_vec()));
        let remote = AuthAddress::Ip("10.0.0.7".parse().unwrap());
        assert_eq!(found(remote, 0), Some(b"ip-0".to_vec()));
        assert_eq!(found(remote, 1), None);
        // Only the kind forwarded.
        assert_eq!(found(AuthAddress::Local, 2), None);
        assert_eq!(found(AuthAddress::Local, 3), None);
        // A wild entry is anybody's; one without a number any display's.
        let wild = read_authority(&entry(FAMILY_WILD, b"", "", COOKIE_PROTOCOL, b"any"));
        let any = cookie_for(&wild, AuthAddress::Local, "mac", 7).unwrap();
        assert_eq!(any.as_slice(), b"any");
    }

    /// A program's setup, `l`ittle- or `B`ig-endian, with `name` and
    /// `data` as its authentication.
    fn setup(order: u8, name: &[u8], data: &[u8]) -> Vec<u8> {
        let big = order == b'B';
        let number = |value: u16| {
            if big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            }
        };
        let mut bytes = vec![order, 0];
        bytes.extend(number(11));
        bytes.extend(number(0));
        bytes.extend(number(name.len() as u16));
        bytes.extend(number(data.len() as u16));
        bytes.extend([0, 0]);
        for field in [name, data] {
            bytes.extend(field);
            bytes.resize(bytes.len() + padded(field.len()) - field.len(), 0);
        }
        bytes
    }

    #[tokio::test]
    async fn a_setup_is_read_and_its_cookie_swapped_either_way_round() {
        for order in *b"lB" {
            let sent = setup(order, COOKIE_PROTOCOL.as_bytes(), &[7; 16]);
            let read = Setup::read(&mut sent.as_slice()).await.unwrap();
            assert_eq!(read.big_endian, order == b'B');
            assert_eq!(read.name, COOKIE_PROTOCOL.as_bytes());
            assert_eq!(read.data.as_slice(), [7; 16]);
            assert_eq!(read.with_cookie(Some(&[7; 16])).as_slice(), sent);
            assert_eq!(
                read.with_cookie(Some(b"real")).as_slice(),
                setup(order, COOKIE_PROTOCOL.as_bytes(), b"real")
            );
            assert_eq!(read.with_cookie(None).as_slice(), setup(order, b"", b""));
        }
        let mut truncated = &setup(b'l', b"MIT", b"x")[..13];
        assert!(Setup::read(&mut truncated).await.is_err());
        let mut wrong = &b"Xx\0\0\0\0\0\0\0\0\0\0"[..];
        assert!(Setup::read(&mut wrong).await.is_err());
    }

    #[tokio::test]
    async fn a_refusal_is_an_x_server_s() {
        let read = Setup::read(&mut setup(b'B', b"", b"").as_slice())
            .await
            .unwrap();
        let refusal = read.refusal("no");
        assert_eq!(refusal, [0, 2, 0, 11, 0, 0, 0, 1, b'n', b'o', 0, 0]);
    }

    #[test]
    fn a_phone_has_no_x_server_and_tests_name_theirs() {
        assert_eq!(X11Location::None.resolve(), None);
        let at = X11Location::At {
            display: ":5".into(),
            authority: Some("/tmp/auth".into()),
        };
        let (display, authority) = at.resolve().unwrap();
        assert_eq!(display.unwrap().number, 5);
        assert_eq!(authority, Some(PathBuf::from("/tmp/auth")));
        let nowhere = X11Location::At {
            display: String::new(),
            authority: None,
        };
        assert_eq!(nowhere.resolve(), Some((None, None)));
    }

    #[test]
    fn cookies_compare_whole() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"ab"));
    }

    /// A shell on the test server, forwarding X11 as `x11` says.
    mod forwarded {
        use std::sync::{Mutex, Weak};

        use tokio::sync::watch;
        use zeroize::Zeroizing;

        use super::*;
        use crate::testing::{TEST_PASSWORD, TEST_USER, TestServer};
        use crate::{
            ConnectionPromptReply, HostLogin, LogEntry, LoginMethod, PtySize, SecretRef,
            SecretSource, SshConnectionConfig, SshConnector, SshHandle, open_shell,
        };

        struct Saved;

        impl SecretSource for Saved {
            fn secret(&self, _: &SecretRef) -> anyhow::Result<Option<Zeroizing<String>>> {
                Ok(Some(Zeroizing::new(TEST_PASSWORD.into())))
            }
        }

        type Log = Arc<Mutex<Vec<LogEvent>>>;

        /// Log in to `server` and start the shell, forwarding X11 to `x11`.
        async fn shell(
            server: &TestServer,
            data: &std::path::Path,
            x11: X11Location,
        ) -> (SshHandle, Channel<client::Msg>, Log, Arc<X11Forwarding>) {
            let connector =
                SshConnector::new(data.join("known_hosts"), Arc::new(Saved)).with_x11(x11);
            let mut login =
                HostLogin::new("127.0.0.1", server.port, TEST_USER, LoginMethod::Password);
            login.x11_forwarding = true;
            let (_shutdown, shutdown) = watch::channel(false);
            let log = Log::default();
            let told = log.clone();
            let broker = Arc::new_cyclic(|broker: &Weak<SshPrompts>| {
                let broker = broker.clone();
                SshPrompts::new(
                    Arc::new(move |prompt| {
                        if let Some(broker) = broker.upgrade() {
                            broker
                                .respond(prompt.request_id(), ConnectionPromptReply::TrustAndSave);
                        }
                        true
                    }),
                    shutdown,
                )
                .logging(Arc::new(move |entry: LogEntry| {
                    told.lock().unwrap().push(entry.event);
                }))
            });
            let (handle, _, x11) = tokio::time::timeout(
                Duration::from_secs(20),
                connector.connect_terminal(&SshConnectionConfig::from(&login), broker),
            )
            .await
            .expect("in time")
            .unwrap();
            let size = PtySize {
                columns: 80,
                rows: 24,
                width: 0,
                height: 0,
            };
            let channel = open_shell(&handle, "xterm", size, x11.as_deref())
                .await
                .unwrap();
            (handle, channel, log, x11.expect("forwarding"))
        }

        /// Wait until `x11` carries `programs`.
        #[cfg(unix)]
        async fn carrying(x11: &X11Forwarding, programs: Option<usize>) {
            let mut carrying = x11.carrying();
            tokio::time::timeout(
                Duration::from_secs(5),
                carrying.wait_for(|now| *now == programs),
            )
            .await
            .expect("in time")
            .unwrap();
        }

        /// The X11 events told so far.
        fn x11_events(log: &Log) -> Vec<LogEvent> {
            log.lock()
                .unwrap()
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        LogEvent::X11Forwarding { .. }
                            | LogEvent::X11Refused
                            | LogEvent::X11NoDisplay
                            | LogEvent::X11Channel { .. }
                            | LogEvent::X11DisplayUnreachable { .. }
                            | LogEvent::X11WrongCookie
                    )
                })
                .cloned()
                .collect()
        }

        /// Wait until the log has told `count` X11 events.
        async fn told(log: &Log, count: usize) -> Vec<LogEvent> {
            let waiting = async {
                loop {
                    let events = x11_events(log);
                    if events.len() >= count {
                        return events;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(Duration::from_secs(5), waiting)
                .await
                .expect("told in time")
        }

        /// The cookie the server was given, as bytes.
        #[cfg(unix)]
        fn given_cookie(server: &TestServer) -> Vec<u8> {
            let (protocol, cookie, screen) = server.seen().x11.expect("asked");
            assert_eq!((protocol.as_str(), screen), (COOKIE_PROTOCOL, 0));
            assert_eq!(cookie.len(), 32);
            (0..16)
                .map(|ix| u8::from_str_radix(&cookie[ix * 2..ix * 2 + 2], 16).unwrap())
                .collect()
        }

        #[cfg(unix)]
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_program_reaches_the_x_server_with_its_own_cookie() {
            let data = tempfile::tempdir().unwrap();
            let server = TestServer::start(data.path().into()).await.unwrap();
            // XQuartz's way: the display is a socket at a path.
            let socket = data.path().join("x:0");
            let x_server = tokio::net::UnixListener::bind(&socket).unwrap();
            let authority = data.path().join("Xauthority");
            let mut file = super::entry(FAMILY_LOCAL, b"elsewhere", "0", COOKIE_PROTOCOL, b"no");
            file.extend(super::entry(
                FAMILY_LOCAL,
                hostname().as_bytes(),
                "0",
                COOKIE_PROTOCOL,
                b"the X server's cookie",
            ));
            std::fs::write(&authority, file).unwrap();
            let display = format!("{}", data.path().join("x:0").display());
            let x11 = X11Location::At {
                display: display.clone(),
                authority: Some(authority),
            };
            let (handle, _shell, log, x11) = shell(&server, data.path(), x11).await;
            assert_eq!(
                told(&log, 1).await,
                [LogEvent::X11Forwarding {
                    display: display.clone()
                }]
            );
            let cookie = given_cookie(&server);

            let mut program = server.open_x11(4242).await.expect("accepted");
            let mut hello = super::setup(b'l', COOKIE_PROTOCOL.as_bytes(), &cookie);
            hello.extend(b"hello");
            program.write_all(&hello).await.unwrap();
            let (mut x, _) = x_server.accept().await.unwrap();
            let expected = super::setup(b'l', COOKIE_PROTOCOL.as_bytes(), b"the X server's cookie");
            let mut got = vec![0; expected.len() + 5];
            x.read_exact(&mut got).await.unwrap();
            assert_eq!(&got[..expected.len()], expected);
            assert_eq!(&got[expected.len()..], b"hello");
            x.write_all(b"world").await.unwrap();
            let mut world = [0; 5];
            program.read_exact(&mut world).await.unwrap();
            assert_eq!(&world, b"world");
            carrying(&x11, Some(1)).await;

            // Another cookie is refused, as an X server would, and not
            // counted.
            let mut stranger = server.open_x11(4243).await.expect("accepted");
            stranger
                .write_all(&super::setup(b'l', COOKIE_PROTOCOL.as_bytes(), &[0; 16]))
                .await
                .unwrap();
            let mut answer = Vec::new();
            stranger.read_to_end(&mut answer).await.unwrap();
            assert_eq!(answer.first(), Some(&0));
            assert_eq!(
                told(&log, 4).await[1..],
                [
                    LogEvent::X11Channel {
                        from: "127.0.0.1:4242".into()
                    },
                    LogEvent::X11Channel {
                        from: "127.0.0.1:4243".into()
                    },
                    LogEvent::X11WrongCookie,
                ]
            );
            assert_eq!(*x11.carrying().borrow(), Some(1));
            // The program's end is the count's.
            drop((program, x));
            carrying(&x11, Some(0)).await;
            crate::hang_up(handle, "test finished").await;
        }

        #[cfg(unix)]
        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_program_s_window_is_refused_when_the_x_server_is_not_there() {
            let data = tempfile::tempdir().unwrap();
            let server = TestServer::start(data.path().into()).await.unwrap();
            let display = format!("{}", data.path().join("gone:0").display());
            let x11 = X11Location::At {
                display: display.clone(),
                authority: None,
            };
            let (handle, _shell, log, _) = shell(&server, data.path(), x11).await;
            assert!(server.open_x11(4242).await.is_none());
            let events = told(&log, 3).await;
            assert!(
                matches!(
                    &events[2],
                    LogEvent::X11DisplayUnreachable { display: at, .. } if *at == display
                ),
                "{events:?}"
            );
            crate::hang_up(handle, "test finished").await;
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn a_server_that_will_not_forward_still_starts_the_shell() {
            let data = tempfile::tempdir().unwrap();
            let server = TestServer::start(data.path().into()).await.unwrap();
            server.refuse_x11();
            let x11 = X11Location::At {
                display: "localhost:0".into(),
                authority: None,
            };
            let (handle, mut shell, log, x11) = shell(&server, data.path(), x11).await;
            assert_eq!(told(&log, 1).await, [LogEvent::X11Refused]);
            assert_eq!(*x11.carrying().borrow(), None);
            // Nor are its channels taken.
            assert!(server.open_x11(4242).await.is_none());
            shell.data(&b"exit\n"[..]).await.unwrap();
            let mut status = None;
            while let Some(message) = shell.wait().await {
                if let ChannelMsg::ExitStatus { exit_status } = message {
                    status = Some(exit_status);
                }
            }
            assert_eq!(status, Some(3));
            crate::hang_up(handle, "test finished").await;
        }

        #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
        async fn without_a_display_nothing_is_asked() {
            let data = tempfile::tempdir().unwrap();
            let server = TestServer::start(data.path().into()).await.unwrap();
            let x11 = X11Location::At {
                display: String::new(),
                authority: None,
            };
            let (handle, _shell, log, x11) = shell(&server, data.path(), x11).await;
            assert_eq!(told(&log, 1).await, [LogEvent::X11NoDisplay]);
            assert_eq!((x11.display(), *x11.carrying().borrow()), (None, None));
            assert_eq!(server.seen().x11, None);
            crate::hang_up(handle, "test finished").await;
        }
    }
}
