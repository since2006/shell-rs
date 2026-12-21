//! X11 forwarding: channels the server opens for the remote graphical
//! programs of an `x11-req` shell are bridged to the local X server. The
//! program's setup packet names the cookie it was started with; the bridge
//! changes it to this machine's own, read from `.Xauthority`, so only the
//! user's X server answers.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::describe::describe_x11_problem;
use crate::terminal::{TerminalTransportEvent, X11Forwarding};
use async_channel::Sender;
use russh::{Channel, client};
use shellrs_ssh::X11Tunnel;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};
use tokio::sync::Semaphore;

/// A setup packet's header: byte order, then the version minor, then the
/// two auth lengths, then whatever pad makes a dozen.
const SETUP_HEADER: usize = 12;

/// How many programs the bridge carries at once. Each holds two streams
/// open for as long as its program runs, so a shell that starts programs
/// in a loop — or one that starts many at once, as a desktop session does
/// — would otherwise collect sockets without end. Past this the bridge
/// stops reading channels, and the server holds the next program until one
/// of these ends.
const MAX_CHANNELS: usize = 16;

/// The authority scheme an X server's own cookie is kept under.
const MIT_MAGIC_COOKIE: &[u8] = b"MIT-MAGIC-COOKIE-1";

/// Why a remote graphical program had nowhere to be shown. The program
/// itself says nothing — it waits on a connection nobody answers, or fails
/// in a line of its own the user cannot tell from the server's — so this is
/// what the terminal is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum X11Problem {
    /// `DISPLAY` is unset, or names nothing this machine understands.
    NoDisplay,
    /// The X server `display` names would not take the connection: it is
    /// not running, or not listening where the variable says.
    Unreachable { display: String },
}

/// Run the bridge until the connection ends. Every channel the tunnel
/// yields is carried to the local X server in a task of its own, its setup
/// packet rewritten with this machine's own cookie first. A graphical
/// program holds its connection for as long as it runs, so carrying the
/// channels one at a time would leave every later program waiting on a
/// channel nobody reads. Nothing here fails the terminal, for X11 is an
/// aid, not the connection; but a machine with no X server to go to is
/// said once in the terminal ([`X11Problem`]), since a program that never
/// comes up tells the user nothing.
pub async fn run(mut tunnel: X11Tunnel, display: &str, events: Sender<TerminalTransportEvent>) {
    let Some(servers) = parse_display(display) else {
        // No local X server to carry anything to: said now, rather than
        // left for the user to guess at from a window that does not appear.
        tell(&events, X11Problem::NoDisplay);
        // Each channel is closed as it comes, so the program that was to be
        // shown fails at once: a raw `Channel` dropped unclosed would leave
        // it waiting on a channel nobody consumes.
        while let Some(channel) = tunnel.next().await {
            let _ = channel.close().await;
        }
        return;
    };
    let cookie = read_local_cookie(display).unwrap_or_default();
    let told = Arc::new(AtomicBool::new(false));
    let permits = Arc::new(Semaphore::new(MAX_CHANNELS));
    let carried = Arc::new(AtomicUsize::new(0));
    // Said before the first program: a forwarding that is up and idle is
    // still a forwarding, and the user who starts nothing graphical still
    // learns that this connection can carry it.
    report(&events, display, 0);
    while let Some(channel) = tunnel.next().await {
        // Taken here rather than in the task: a bridge at its limit stops
        // reading channels, so the next program waits on the server instead
        // of on a socket this machine has no room to serve.
        let Ok(permit) = permits.clone().acquire_owned().await else {
            break;
        };
        let (servers, cookie, events, display) = (
            servers.clone(),
            cookie.clone(),
            events.clone(),
            display.to_string(),
        );
        let (told, carried) = (told.clone(), carried.clone());
        tokio::spawn(async move {
            // Counted around the whole bridge, not around the window: a
            // program whose setup packet never arrives was carried too, and
            // what the count says is how many programs are being carried.
            report(
                &events,
                &display,
                carried.fetch_add(1, Ordering::AcqRel) + 1,
            );
            bridge(channel, &servers, &cookie, &display, |problem| {
                tell_once(&told, &events, problem)
            })
            .await;
            report(
                &events,
                &display,
                carried.fetch_sub(1, Ordering::AcqRel) - 1,
            );
            drop(permit);
        });
    }
}

/// Say what the forwarding does now, for the status bar to show: the
/// display programs are carried to, and how many are being carried. A
/// window that never appears says nothing of its own; this says the
/// forwarding is there, and whether anything came over it.
fn report(events: &Sender<TerminalTransportEvent>, display: &str, channels: usize) {
    let _ = events.try_send(TerminalTransportEvent::X11Forwarding(X11Forwarding::new(
        display.to_string(),
        channels,
    )));
}

/// Say in the terminal that a program had nowhere to go. A terminal that
/// is gone takes the message with it: its shell has ended, so there is
/// nobody left to tell.
fn tell(events: &Sender<TerminalTransportEvent>, problem: X11Problem) {
    let _ = events.try_send(TerminalTransportEvent::X11Unavailable(
        describe_x11_problem(problem),
    ));
}

/// [`tell`], at most once per terminal: every program of a session with no
/// X server to go to fails the same way, and a line per program would bury
/// the shell's own output.
fn tell_once(told: &AtomicBool, events: &Sender<TerminalTransportEvent>, problem: X11Problem) {
    if !told.swap(true, Ordering::AcqRel) {
        tell(events, problem);
    }
}

/// A place the local X server may listen.
#[derive(Clone, Debug, PartialEq, Eq)]
enum LocalServer {
    /// The unix socket `/tmp/.X11-unix/Xn`, for a `:n` display.
    Unix(PathBuf),
    /// The TCP port 6000+n on the display's host.
    Tcp(String, u16),
}

/// Carry one program to the local X server: rewrite its setup packet, then
/// copy both directions until either side goes away. A server that answers
/// none of the places [`parse_display`] named is `tell`'t, so the
/// program's silence is explained.
async fn bridge(
    channel: Channel<client::Msg>,
    servers: &[LocalServer],
    cookie: &[u8],
    display: &str,
    tell: impl FnOnce(X11Problem),
) {
    let mut stream = channel.into_stream();
    let Some(packet) = read_setup(&mut stream).await else {
        return;
    };
    let packet = rewrite_setup(packet, cookie);
    for server in servers {
        match server {
            LocalServer::Unix(path) => match UnixStream::connect(path).await {
                Ok(socket) => return carry(socket, &mut stream, &packet).await,
                Err(_) => continue,
            },
            LocalServer::Tcp(host, port) => {
                match TcpStream::connect((host.as_str(), *port)).await {
                    Ok(socket) => return carry(socket, &mut stream, &packet).await,
                    Err(_) => continue,
                }
            }
        }
    }
    tell(X11Problem::Unreachable {
        display: display.to_string(),
    });
}

/// Copy a program's two streams, the rewritten setup packet written first.
async fn carry<S: AsyncRead + AsyncWrite + Unpin>(
    mut socket: S,
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    packet: &[u8],
) {
    if socket.write_all(packet).await.is_err() {
        return;
    }
    let _ = tokio::io::copy_bidirectional(&mut socket, stream).await;
}

/// Read a program's whole setup packet: the header ([`SETUP_HEADER`])
/// declares how long its auth are, and the packet is rewritten whole, so it
/// must arrive whole before the copy can start. `None` when the program
/// ends early: it was never a window.
async fn read_setup<R: AsyncRead + Unpin>(read: &mut R) -> Option<Vec<u8>> {
    let mut packet = read_exact(read, SETUP_HEADER).await?;
    let (name_len, data_len) = setup_lengths(&packet)?;
    packet.extend(read_exact(read, pad4(name_len)).await?);
    packet.extend(read_exact(read, pad4(data_len)).await?);
    Some(packet)
}

async fn read_exact<R: AsyncRead + Unpin>(read: &mut R, len: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0; len];
    read.read_exact(&mut bytes).await.ok()?;
    Some(bytes)
}

/// The auth lengths the header declares, in the packet's own byte order —
/// only `'l'` has its `CARD16`s backwards.
fn setup_lengths(header: &[u8]) -> Option<(usize, usize)> {
    if header.len() < SETUP_HEADER {
        return None;
    }
    let little = header[0] == b'l';
    Some((
        read_u16(little, &header[6..8]) as usize,
        read_u16(little, &header[8..10]) as usize,
    ))
}

fn read_u16(little: bool, bytes: &[u8]) -> u16 {
    if little {
        u16::from_le_bytes([bytes[0], bytes[1]])
    } else {
        u16::from_be_bytes([bytes[0], bytes[1]])
    }
}

/// Return the setup packet with its auth replaced by this machine's cookie:
/// the name and data the packet carries say who the program believes is
/// answering, and only a cookie the local server read from `.Xauthority`
/// lets it in. No cookie known here (an empty slice) means the packet
/// passes through, and the local server decides alone (a server that
/// demands none minds not).
fn rewrite_setup(packet: Vec<u8>, cookie: &[u8]) -> Vec<u8> {
    if cookie.is_empty() {
        return packet;
    }
    let Some((_name_len, _data_len)) = setup_lengths(&packet) else {
        return packet;
    };
    let name = b"MIT-MAGIC-COOKIE-1".to_vec();
    let little = packet[0] == b'l';
    let mut out = Vec::with_capacity(SETUP_HEADER + pad4(name.len()) + pad4(cookie.len()));
    out.extend_from_slice(&packet[..SETUP_HEADER]);
    write_u16(name.len() as u16, little, &mut out[6..8]);
    write_u16(cookie.len() as u16, little, &mut out[8..10]);
    out.extend_from_slice(&name);
    out.resize(out.len() + pad(name.len()), 0);
    out.extend_from_slice(cookie);
    out.resize(out.len() + pad(cookie.len()), 0);
    out
}

fn write_u16(value: u16, little: bool, out: &mut [u8]) {
    let bytes = if little {
        value.to_le_bytes()
    } else {
        value.to_be_bytes()
    };
    out.copy_from_slice(&bytes);
}

/// Where the local X server may listen, from a `DISPLAY` value, worth
/// trying in order. Xtrans — the code every X toolkit connects with —
/// reads `:n`, `unix:n` and `localhost:n` as this machine's own socket
/// `/tmp/.X11-unix/Xn`, an absolute path as the socket itself (as XQuartz
/// names its launchd socket), and any other `host:n` as the TCP port
/// 6000+n on `host`.
///
/// `localhost:n` is what sshd sets by default, and an X server that
/// listens on its socket alone is the common case, so guessing TCP there
/// reaches nothing; a host that is this machine's own name is a socket too,
/// which the TCP attempt that follows it then finds.
///
/// A display's screen number — the `.m` of `host:n.m` — names one of the
/// server's screens, not a place to connect to: one socket serves every
/// screen, and it is the program, not the bridge, that picks one.
fn parse_display(display: &str) -> Option<Vec<LocalServer>> {
    let (host, number) = display.split_once(':')?;
    let number: u32 = number.split('.').next()?.parse().ok()?;
    if host.starts_with('/') {
        return Some(vec![LocalServer::Unix(host.into())]);
    }
    let socket = LocalServer::Unix(format!("/tmp/.X11-unix/X{number}").into());
    let local = host.is_empty()
        || host.eq_ignore_ascii_case("unix")
        || host.eq_ignore_ascii_case("localhost");
    if local {
        return Some(vec![socket]);
    }
    Some(vec![
        // Past 59535 there is no port left for X to listen on.
        LocalServer::Tcp(host.to_string(), 6000 + number.min(59535) as u16),
        socket,
    ])
}

/// This machine's cookie for `display` — the value its X authority file
/// keeps under [`MIT_MAGIC_COOKIE`] — so a setup packet can be rewritten
/// to it. The file is read here rather than through `xauth`: that command
/// is not always installed, and a machine without it would send the
/// program's own cookie on to a server that knows nothing of it, so no
/// window would appear and nothing would say why.
///
/// `None` when there is no file to read, or no entry of this scheme in it:
/// the packet then passes through untouched.
fn read_local_cookie(display: &str) -> Option<Vec<u8>> {
    let number = display_number(display)?;
    let authority = std::env::var_os("XAUTHORITY")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".Xauthority")))?;
    let file = std::fs::read(authority).ok()?;
    pick_cookie(&file, number)
}

/// The number of `display`: `:10`, `:10.2`, `unix:10`, `localhost:10.0`
/// and the socket path `/tmp/.X11-unix/X10` all name 10.
fn display_number(display: &str) -> Option<u16> {
    let tail = match display.rsplit_once(':') {
        Some((_, tail)) => tail,
        None => display.rsplit('/').next()?.strip_prefix('X')?,
    };
    tail.split('.').next()?.parse().ok()
}

/// One entry of an X authority file. Only what picking a cookie needs: the
/// display number the entry is for, the scheme its cookie is kept under,
/// and the cookie itself.
struct Record<'a> {
    number: &'a [u8],
    scheme: &'a [u8],
    cookie: &'a [u8],
}

/// The cookie of display `number` in an authority file's `bytes`: the
/// first entry naming that number under [`MIT_MAGIC_COOKIE`].
///
/// An entry is named for the address the server wrote it under — a host
/// name, with `/unix` for a socket — and that name rarely equals the
/// environment variable (`3c5000l/unix:10` under a `localhost:10.0`), so
/// entries are matched by their number the way Xlib matches them. Every
/// entry of one display carries the cookie its server was started with, so
/// the first is as good as any.
fn pick_cookie(bytes: &[u8], number: u16) -> Option<Vec<u8>> {
    let number = number.to_string();
    let mut at = 0;
    while let Some(record) = record_at(bytes, &mut at) {
        if record.scheme == MIT_MAGIC_COOKIE && record.number == number.as_bytes() {
            return Some(record.cookie.to_vec());
        }
    }
    None
}

/// The record at `at`, with `at` moved past it. `None` at the end of the
/// file, and at a record the file ends in the middle of: a file cut short
/// while it was written still says what its whole records say.
fn record_at<'a>(bytes: &'a [u8], at: &mut usize) -> Option<Record<'a>> {
    // The family is a bare number saying what kind of address follows
    // (Internet, local, and the rest); the cookie is the same whichever
    // address an entry of a display names.
    let start = *at;
    let _family = u16::from_be_bytes(bytes.get(start..start + 2)?.try_into().ok()?);
    *at = start + 2;
    let _address = field(bytes, at)?;
    let number = field(bytes, at)?;
    let scheme = field(bytes, at)?;
    let cookie = field(bytes, at)?;
    Some(Record {
        number,
        scheme,
        cookie,
    })
}

/// The next length-prefixed field of an authority file, `at` moved past
/// it. Every length is a big-endian `u16`, whatever the machine's own byte
/// order, and the field is exactly as long as it says.
fn field<'a>(bytes: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let start = *at;
    let length = u16::from_be_bytes(bytes.get(start..start + 2)?.try_into().ok()?) as usize;
    let field = bytes.get(start + 2..start + 2 + length)?;
    *at = start + 2 + length;
    Some(field)
}

/// How many zero bytes pad `len` to its 4-byte alignment.
fn pad(len: usize) -> usize {
    (4 - len % 4) % 4
}

/// `len` rounded up to a multiple of four.
fn pad4(len: usize) -> usize {
    len + pad(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COOKIE: &[u8] = b"0123456789ab";

    #[test]
    fn setup_lengths_respect_the_packet_byte_order() {
        let little = small_setup(b'l');
        assert_eq!(setup_lengths(&little), Some((2, 4)));
        let big = small_setup(b'B');
        assert_eq!(setup_lengths(&big), Some((2, 4)));
    }

    /// A whole little-endian setup packet: the 12-byte header naming
    /// `name` and `data`, then each padded to four bytes.
    fn little_setup(name: &[u8], data: &[u8]) -> Vec<u8> {
        let mut packet = vec![b'l', 0, 11, 0, 0, 0];
        packet.extend((name.len() as u16).to_le_bytes());
        packet.extend((data.len() as u16).to_le_bytes());
        packet.extend([0, 0]);
        packet.extend_from_slice(name);
        packet.resize(packet.len() + pad(name.len()), 0);
        packet.extend_from_slice(data);
        packet.resize(packet.len() + pad(data.len()), 0);
        packet
    }

    /// A header naming a 2-byte name and a 4-byte data, in `order`'s byte
    /// order.
    fn small_setup(order: u8) -> Vec<u8> {
        let mut packet = vec![order, 0, 11, 0, 0, 0];
        if order == b'l' {
            packet.extend(2u16.to_le_bytes());
            packet.extend(4u16.to_le_bytes());
        } else {
            packet.extend(2u16.to_be_bytes());
            packet.extend(4u16.to_be_bytes());
        }
        packet.extend([0, 0]);
        packet
    }

    #[test]
    fn rewrite_setup_swaps_in_the_local_cookie() {
        let name = b"MIT-MAGIC-COOKIE-1";
        let packet = little_setup(name, &[7; 16]);
        let rewritten = rewrite_setup(packet, COOKIE);
        let (name_len, data_len) = setup_lengths(&rewritten).unwrap();
        assert_eq!(name_len, name.len());
        assert_eq!(data_len, COOKIE.len());
        assert_eq!(&rewritten[12..12 + name.len()], name);
        let at = 12 + pad4(name.len());
        assert_eq!(&rewritten[at..at + COOKIE.len()], COOKIE);
    }

    #[test]
    fn rewrite_setup_keeps_an_unanswered_packet_as_is() {
        let packet = little_setup(b"MIT-MAGIC-COOKIE-1", &[7; 16]);
        assert_eq!(rewrite_setup(packet.clone(), &[]), packet);
        // A length that outruns the packet leaves it as is too.
        let packet = vec![0; 6];
        assert_eq!(rewrite_setup(packet.clone(), COOKIE), packet);
    }

    #[test]
    fn rewrite_setup_keeps_an_unknown_schemes_lengths() {
        // A non-X byte order is taken to be big-endian; the packet still
        // names the lengths it must.
        let mut packet = little_setup(b"MIT-MAGIC-COOKIE-1", &[7; 16]);
        packet[0] = b'?';
        let rewritten = rewrite_setup(packet, COOKIE);
        assert_eq!(setup_lengths(&rewritten), Some((18, 12)));
    }

    #[test]
    fn parse_display_locates_each_kind() {
        let unix = |number: u32| {
            vec![LocalServer::Unix(
                format!("/tmp/.X11-unix/X{number}").into(),
            )]
        };
        assert_eq!(parse_display(":0"), Some(unix(0)));
        assert_eq!(parse_display("unix:10.0"), Some(unix(10)));
        // sshd's own default (`X11UseLocalhost`): Xtrans reads it as this
        // machine's socket, and an X server that listens on TCP alone is
        // the exception.
        assert_eq!(parse_display("localhost:10.0"), Some(unix(10)));
        // XQuartz names its launchd socket outright.
        assert_eq!(
            parse_display("/private/tmp/com.apple.launchd.AbCd/org.xquartz:0"),
            Some(vec![LocalServer::Unix(
                "/private/tmp/com.apple.launchd.AbCd/org.xquartz".into()
            )])
        );
        // A host of its own: its TCP port first, this machine's socket
        // behind it, for the host may be this machine's own name.
        assert_eq!(
            parse_display("3c5000l:1.2"),
            Some(vec![
                LocalServer::Tcp("3c5000l".into(), 6001),
                LocalServer::Unix("/tmp/.X11-unix/X1".into()),
            ])
        );
        assert_eq!(parse_display(""), None);
        assert_eq!(parse_display(":x"), None);
    }

    #[test]
    fn the_display_number_of_every_shape_of_display() {
        for (display, number) in [
            (":10", 10),
            (":10.2", 10),
            ("unix:10", 10),
            ("localhost:10.0", 10),
            ("3c5000l/unix:10", 10),
            ("/tmp/.X11-unix/X10", 10),
        ] {
            assert_eq!(display_number(display), Some(number), "{display}");
        }
        assert_eq!(display_number("no-number"), None);
    }

    /// One record of an authority file: a bare family, then four
    /// length-prefixed fields, every length big-endian.
    fn record(address: &[u8], number: &str, scheme: &[u8], cookie: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        // 256, "server interpreted": the family an X server writes today.
        out.extend(256u16.to_be_bytes());
        for field in [address, number.as_bytes(), scheme, cookie] {
            out.extend((field.len() as u16).to_be_bytes());
            out.extend(field);
        }
        out
    }

    /// The file a machine with its own X server and one forwarded display
    /// really has: entries named for the addresses the servers wrote them
    /// under, which no `DISPLAY` equals.
    fn authority() -> Vec<u8> {
        let mut file = record(b"weizige-pc", "0", MIT_MAGIC_COOKIE, &[0x11; 16]);
        file.extend(record(b"3c5000l", "10", MIT_MAGIC_COOKIE, &[0xd9; 16]));
        file
    }

    #[test]
    fn a_cookie_is_picked_by_its_display_number() {
        let file = authority();
        assert_eq!(pick_cookie(&file, 0), Some(vec![0x11; 16]));
        assert_eq!(pick_cookie(&file, 10), Some(vec![0xd9; 16]));
        assert_eq!(pick_cookie(&file, 11), None);
    }

    #[test]
    fn a_scheme_this_machine_cannot_answer_for_is_no_cookie() {
        let file = record(b"3c5000l", "10", b"XDM-AUTHORIZATION-1", &[0xab; 16]);
        assert_eq!(pick_cookie(&file, 10), None);
    }

    /// A file cut short while it was written: the records that are whole
    /// still answer, the one that is not does not.
    #[test]
    fn a_file_cut_short_says_what_its_whole_records_say() {
        let mut file = authority();
        file.truncate(file.len() - 4);
        assert_eq!(pick_cookie(&file, 0), Some(vec![0x11; 16]));
        assert_eq!(pick_cookie(&file, 10), None);
        assert_eq!(pick_cookie(&authority()[..2], 0), None);
        assert_eq!(pick_cookie(&[], 0), None);
    }

    /// A machine with no X server to go to is said in the terminal, in the
    /// user's words and once: a window that does not appear says nothing of
    /// its own, and every later program would fail the same way.
    #[test]
    fn the_terminal_is_told_once_why_no_window_appeared() {
        let (events, receiver) = async_channel::unbounded();
        let told = AtomicBool::new(false);
        tell(
            &events,
            X11Problem::Unreachable {
                display: ":1".to_string(),
            },
        );
        tell_once(&told, &events, X11Problem::NoDisplay);
        tell_once(&told, &events, X11Problem::NoDisplay);
        let words = |event: TerminalTransportEvent| match event {
            TerminalTransportEvent::X11Unavailable(words) => words,
            event => panic!("not a word about X11: {event:?}"),
        };
        // The display the environment named, so the user can check it.
        assert!(words(receiver.try_recv().unwrap()).contains(":1"));
        assert!(!words(receiver.try_recv().unwrap()).is_empty());
        assert_eq!(receiver.try_recv(), Err(async_channel::TryRecvError::Empty));
    }
}
