//! XMODEM and YMODEM in a terminal (issue #108): what boot loaders and
//! small devices on a serial line have instead of ZMODEM (U-Boot's `loadx`
//! and `loady`, the loaders of microcontrollers), and lrzsz's `sx`, `rx`,
//! `sb` and `rb`. Neither opens with a header to find in the output, as
//! ZMODEM does: a receiver only says `C` (or NAK) now and then, which is
//! text as well. So the user starts each transfer from the terminal's
//! menu once the other end runs its side, as in Xshell and SecureCRT, and
//! it runs on the parser thread as a state of [`super::zmodem::Zmodem`].
//!
//! Both send blocks: SOH (128 bytes) or STX (1024), the block's number and
//! its complement, the data, and a CRC-16, or a one-byte sum when the
//! receiver starts with NAK instead of `C`. The receiver answers each with
//! ACK, or NAK for it again; EOT ends a file. YMODEM sends block 0 before
//! each file, with its name and size, and an empty one to end the batch.
//! Nothing is escaped: a line that eats control characters (XON/XOFF flow
//! control) cannot carry them.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufWriter, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use super::zmodem::{
    ABORT, CAN, Failure, Fed, Note, Progress, TransferDirection, TransferProtocol, create_unique,
    file_name_of, mode_of, modified_of, text_at_end,
};

const SOH: u8 = 0x01;
const STX: u8 = 0x02;
const EOT: u8 = 0x04;
const ACK: u8 = 0x06;
const NAK: u8 = 0x15;
/// What a receiver asks with for blocks with a CRC-16; NAK asks for sums.
const WANT_CRC: u8 = b'C';
/// What the last block of a file is filled up with: CP/M's end of file.
const FILLER: u8 = 0x1a;
const SHORT: usize = 128;
const LONG: usize = 1024;

/// How long a sender waits for the receiver to start, and a receiver for
/// the first block: a board may be reset after the user chose the file.
const START_WAIT: Duration = Duration::from_secs(60);
/// How long either side waits for an answer before it sends or asks
/// again: the protocol's 10 seconds, a 1 KB block's time at 1200 baud.
const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// How often a receiver asks for the first block meanwhile.
const ASK_EVERY: Duration = Duration::from_secs(3);
/// `C`s an XMODEM receiver asks with before it asks with NAK, for a
/// sender that only knows sums.
const CRC_ASKS: u32 = 3;
/// Times one block goes again, or is asked for again, before giving up:
/// the protocol's 10.
const RETRIES: u32 = 10;
/// A block cut short, or one that came wrong: what follows is let go
/// until the line has been quiet this long, then the block is asked for
/// again, so its rest is not read as the next one.
const QUIET: Duration = Duration::from_secs(1);
/// CANs in a row that cancel: the protocol's two.
const CANCEL_RUN: usize = 2;
/// Characters of text, instead of the ACK of the last EOT (or of YMODEM's
/// empty block 0), that say the receiver is done and gone: see
/// [`Sending::gone`].
const GONE_AFTER: usize = 2;
/// After this side stops a download, the sender may still be sending a
/// block: what comes is swallowed until the output has been quiet this
/// long, at most `DRAIN_AT_MOST`, or until Ctrl+C again.
const DRAIN_QUIET: Duration = Duration::from_millis(500);
const DRAIN_AT_MOST: Duration = Duration::from_secs(10);
/// What a drain keeps at most, for the text at its end.
const DRAIN_KEPT: usize = 16 * 1024;

/// An XMODEM or YMODEM transfer, as the user starts it from the terminal's
/// menu once the other end runs its side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModemTransfer {
    /// Send one file with XMODEM (`rx`, U-Boot's `loadx`).
    XmodemSend(PathBuf),
    /// Send files with YMODEM, in one batch (`rb`, U-Boot's `loady`).
    YmodemSend(Vec<PathBuf>),
    /// Receive one file with XMODEM (`sx`) into this file: XMODEM sends
    /// no name.
    XmodemReceive(PathBuf),
    /// Receive what YMODEM sends (`sb`) into this folder.
    YmodemReceive(PathBuf),
}

/// CRC-16/XMODEM: polynomial 0x1021, from 0, most significant bit first.
fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0, |crc, &byte| {
        (0..8).fold(crc ^ (u16::from(byte) << 8), |crc, _| {
            if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            }
        })
    })
}

fn sum(data: &[u8]) -> u8 {
    data.iter().fold(0, |sum: u8, byte| sum.wrapping_add(*byte))
}

/// A block: SOH for `size` 128, STX for 1024, its number and complement,
/// `data` filled up to `size` with `filler`, then a CRC-16 or a sum.
fn block(number: u8, data: &[u8], size: usize, filler: u8, crc: bool) -> Vec<u8> {
    let mut block = Vec::with_capacity(size + 5);
    block.extend_from_slice(&[if size == LONG { STX } else { SOH }, number, !number]);
    block.extend_from_slice(data);
    block.resize(3 + size, filler);
    if crc {
        let crc = crc16(&block[3..]);
        block.extend_from_slice(&crc.to_be_bytes());
    } else {
        let sum = sum(&block[3..]);
        block.push(sum);
    }
    block
}

/// YMODEM's block 0 for `file`: its name, then its size, and (as lrzsz's
/// `sb` sends them) its modification time and mode in octal, where known.
fn header_block(file: &Outgoing, crc: bool) -> Vec<u8> {
    let mut data = file.progress.name.as_bytes().to_vec();
    data.push(0);
    let size = file.progress.size.unwrap_or_default();
    let info = match file.modified {
        Some(modified) => format!("{size} {modified:o} {:o}", file.mode),
        None => size.to_string(),
    };
    data.extend_from_slice(info.as_bytes());
    // Room for the NUL that ends it.
    data.truncate(LONG - 1);
    let size = if data.len() < SHORT { SHORT } else { LONG };
    block(0, &data, size, 0, crc)
}

/// What YMODEM's block 0 says of the file after it.
#[derive(Debug, PartialEq)]
struct Header {
    name: String,
    /// Without one, the file keeps its last block whole.
    size: Option<u64>,
    /// Seconds since the epoch.
    modified: Option<u64>,
}

/// Block 0's data: the name, a NUL, then the size in decimal and the
/// modification time in octal, apart by spaces. None for the empty one
/// that ends the batch.
fn read_header(data: &[u8]) -> Option<Header> {
    let end = data
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(data.len());
    if end == 0 {
        return None;
    }
    let rest = data.get(end + 1..).unwrap_or_default();
    let rest = &rest[..rest
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(rest.len())];
    let rest = String::from_utf8_lossy(rest);
    let mut fields = rest.split_ascii_whitespace();
    Some(Header {
        name: file_name_of(&data[..end]),
        size: fields.next().and_then(|size| size.parse().ok()),
        modified: fields
            .next()
            .and_then(|modified| u64::from_str_radix(modified, 8).ok())
            .filter(|modified| *modified > 0),
    })
}

/// An XMODEM or YMODEM transfer under way, or ended by this side and
/// waiting for the sender to stop.
pub(crate) struct ModemSession {
    side: Side,
}

enum Side {
    Sending(Box<Sending>),
    Receiving(Box<Receiving>),
    /// A download this side stopped: see `DRAIN_QUIET`.
    Draining(Drain),
}

/// What a byte, an answer or the time came to.
enum Step {
    /// Over, the other end with it: what follows is the screen's.
    Over,
    /// The other end cancelled.
    Cancelled,
    /// This side stops, with this line.
    Stop(Note),
}

impl ModemSession {
    /// Start `request`: a sender waits for the receiver's first word, a
    /// receiver asks for the first block. None when it could not start.
    pub(crate) fn start(request: ModemTransfer, now: Instant, fed: &mut Fed) -> Option<Box<Self>> {
        let side = match request {
            ModemTransfer::XmodemSend(path) => {
                fed.note(Note::Started(
                    TransferProtocol::Xmodem,
                    TransferDirection::Upload,
                    None,
                ));
                let opened = Outgoing::open(&path, now).and_then(|file| {
                    file.ok_or_else(|| io::Error::from(io::ErrorKind::IsADirectory))
                });
                let mut file = match opened {
                    Ok(file) => file,
                    Err(error) => {
                        // The receiver waits for blocks: the CANs end it.
                        fed.wire.extend_from_slice(&ABORT);
                        fed.note(Note::Failed(Failure::Read {
                            path,
                            error: error.to_string(),
                        }));
                        return None;
                    }
                };
                file.progress.show(now, fed);
                Side::Sending(Box::new(Sending::new(
                    false,
                    VecDeque::new(),
                    Some(file),
                    now,
                )))
            }
            ModemTransfer::YmodemSend(files) => {
                fed.note(Note::Started(
                    TransferProtocol::Ymodem,
                    TransferDirection::Upload,
                    None,
                ));
                Side::Sending(Box::new(Sending::new(true, files.into(), None, now)))
            }
            ModemTransfer::XmodemReceive(path) => {
                fed.note(Note::Started(
                    TransferProtocol::Xmodem,
                    TransferDirection::Download,
                    Some(path.clone()),
                ));
                Side::Receiving(Box::new(Receiving::new(false, path, now, fed)))
            }
            ModemTransfer::YmodemReceive(folder) => {
                fed.note(Note::Started(
                    TransferProtocol::Ymodem,
                    TransferDirection::Download,
                    Some(folder.clone()),
                ));
                Side::Receiving(Box::new(Receiving::new(true, folder, now, fed)))
            }
        };
        Some(Box::new(Self { side }))
    }

    /// When [`Self::tick`] is due.
    pub(crate) fn deadline(&self) -> Instant {
        match &self.side {
            Side::Sending(sending) => sending.deadline,
            Side::Receiving(receiving) => receiving.deadline(),
            Side::Draining(drain) => drain.deadline(),
        }
    }

    /// Take what the other end said. Once the transfer is over, what came
    /// after it, for the screen.
    pub(crate) fn feed(&mut self, input: &[u8], now: Instant, fed: &mut Fed) -> Option<Vec<u8>> {
        let (at, step) = match &mut self.side {
            Side::Sending(sending) => sending.hear(input, now, fed),
            Side::Receiving(receiving) => receiving.hear(input, now, fed),
            Side::Draining(drain) => return drain.feed(input, now),
        }?;
        self.end(step, &input[at + 1..], now, fed)
    }

    /// Time has passed: see [`Self::deadline`].
    pub(crate) fn tick(&mut self, now: Instant, fed: &mut Fed) -> Option<Vec<u8>> {
        let step = match &mut self.side {
            Side::Sending(sending) => sending.tick(now, fed),
            Side::Receiving(receiving) => receiving.tick(now, fed),
            Side::Draining(drain) => return (now >= drain.deadline()).then(|| drain.shown()),
        }?;
        self.end(step, &[], now, fed)
    }

    /// Ctrl+C: stop, or stop waiting for the sender to.
    pub(crate) fn cancel(&mut self, now: Instant, fed: &mut Fed) -> Option<Vec<u8>> {
        if let Side::Draining(drain) = &self.side {
            return Some(drain.shown());
        }
        self.stop(Note::Cancelled, &[], now, fed)
    }

    /// The connection is gone, and with it the transfer.
    pub(crate) fn disconnected(&mut self, fed: &mut Fed) {
        if !matches!(self.side, Side::Draining(_)) {
            self.discard();
            fed.note(Note::Failed(Failure::Disconnected));
        }
    }

    fn end(&mut self, step: Step, rest: &[u8], now: Instant, fed: &mut Fed) -> Option<Vec<u8>> {
        match step {
            Step::Over => {
                let mut shown = match &mut self.side {
                    Side::Sending(sending) => std::mem::take(&mut sending.after_end),
                    _ => Vec::new(),
                };
                shown.extend_from_slice(rest);
                Some(shown)
            }
            Step::Cancelled => {
                self.discard();
                fed.note(Note::Failed(Failure::Peer));
                let cans = rest.iter().take_while(|byte| **byte == CAN).count();
                Some(rest[cans..].to_vec())
            }
            Step::Stop(note) => self.stop(note, rest, now, fed),
        }
    }

    /// Stop, with `note` as the last line: the other end hears the CANs.
    /// A download then swallows what the sender still sends.
    fn stop(&mut self, note: Note, rest: &[u8], now: Instant, fed: &mut Fed) -> Option<Vec<u8>> {
        fed.wire.extend_from_slice(&ABORT);
        self.discard();
        fed.note(note);
        match self.side {
            Side::Receiving(_) => {
                self.side = Side::Draining(Drain::new(rest, now));
                None
            }
            _ => Some(rest.to_vec()),
        }
    }

    /// Throw away the file half received; an upload's stays as it is.
    fn discard(&mut self) {
        if let Side::Receiving(receiving) = &mut self.side
            && let Some(incoming) = receiving.file.take()
        {
            drop(incoming.writer);
            let _ = std::fs::remove_file(&incoming.path);
        }
    }
}

/// See `DRAIN_QUIET`.
struct Drain {
    kept: Vec<u8>,
    quiet_at: Instant,
    since: Instant,
}

impl Drain {
    fn new(rest: &[u8], now: Instant) -> Self {
        Self {
            kept: rest.to_vec(),
            quiet_at: now + DRAIN_QUIET,
            since: now,
        }
    }

    fn deadline(&self) -> Instant {
        self.quiet_at.min(self.since + DRAIN_AT_MOST)
    }

    fn feed(&mut self, input: &[u8], now: Instant) -> Option<Vec<u8>> {
        if input.is_empty() {
            return None;
        }
        self.kept.extend_from_slice(input);
        let over = self.kept.len().saturating_sub(DRAIN_KEPT);
        self.kept.drain(..over);
        self.quiet_at = now + DRAIN_QUIET;
        (now >= self.since + DRAIN_AT_MOST).then(|| self.shown())
    }

    /// What the screen shows once the sender stopped: the text it ended
    /// with, the shell's prompt after it.
    fn shown(&self) -> Vec<u8> {
        text_at_end(&self.kept).to_vec()
    }
}

/// A file going up.
struct Outgoing {
    progress: Progress,
    path: PathBuf,
    file: File,
    modified: Option<u32>,
    mode: u32,
    /// The number of the block going out.
    number: u8,
    /// The file's bytes in it.
    out: u64,
}

impl Outgoing {
    /// `path` to send; None when it is not a file.
    fn open(path: &Path, now: Instant) -> io::Result<Option<Self>> {
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Ok(None);
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        Ok(Some(Self {
            progress: Progress::new(name, Some(metadata.len()), now),
            path: path.to_path_buf(),
            file,
            modified: modified_of(&metadata),
            mode: mode_of(&metadata),
            number: 1,
            out: 0,
        }))
    }

    fn remaining(&self) -> u64 {
        self.progress
            .size
            .unwrap_or_default()
            .saturating_sub(self.progress.done)
    }

    /// The next `len` bytes of the file; fewer only at its end.
    fn read(&mut self, len: usize) -> io::Result<Vec<u8>> {
        let mut data = vec![0; len];
        let mut filled = 0;
        while filled < len {
            match self.file.read(&mut data[filled..]) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        data.truncate(filled);
        Ok(data)
    }
}

/// What the receiver's next `C` or NAK asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    /// YMODEM's block 0: the next file's, or the empty one.
    Header,
    Data,
}

/// What went out last, waiting for ACK.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    Header,
    Data,
    Eot,
    /// YMODEM's empty block 0.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SendPhase {
    Asked(Wanted),
    Sent(Sent),
}

struct Sending {
    ymodem: bool,
    /// YMODEM's files still to go.
    files: VecDeque<PathBuf>,
    file: Option<Outgoing>,
    /// The receiver asked for CRCs (`C`), not sums (NAK).
    crc: bool,
    phase: SendPhase,
    /// What went out last, again on NAK or once `deadline` passes.
    pending: Vec<u8>,
    /// Times it went again.
    retries: u32,
    /// The receiver turned it down (NAK), rather than said nothing.
    rejected: bool,
    deadline: Instant,
    /// The receiver has asked for something.
    heard: bool,
    cans: usize,
    /// What came instead of the ACK of the last EOT: see [`Self::gone`].
    after_end: Vec<u8>,
}

impl Sending {
    fn new(ymodem: bool, files: VecDeque<PathBuf>, file: Option<Outgoing>, now: Instant) -> Self {
        Self {
            ymodem,
            files,
            file,
            crc: true,
            phase: SendPhase::Asked(if ymodem { Wanted::Header } else { Wanted::Data }),
            pending: Vec::new(),
            retries: 0,
            rejected: false,
            deadline: now + START_WAIT,
            heard: false,
            cans: 0,
            after_end: Vec::new(),
        }
    }

    /// Text instead of the ACK of the file's EOT, or of YMODEM's empty
    /// block 0: the receiver is done and the shell, or the boot loader,
    /// talks. lrzsz's `rx` and `rb` empty the terminal's queues as they
    /// exit, and on a Linux terminal that can throw away the ACK they
    /// just sent; sending EOT again would then type Ctrl+D into the shell,
    /// which logs out of a console. Taken as the ACK; a byte of noise
    /// does not count.
    fn gone(&mut self, sent: Sent, byte: u8, now: Instant, fed: &mut Fed) -> Option<Step> {
        // YMODEM's receiver asks for the next file: it has the EOT.
        if self.ymodem && sent == Sent::Eot && byte == WANT_CRC {
            return self
                .acknowledged(sent, now, fed)
                .or_else(|| self.send_header(now, fed));
        }
        self.after_end.push(byte);
        let text = self
            .after_end
            .iter()
            .filter(|byte| byte.is_ascii_graphic() || matches!(byte, b' ' | b'\r' | b'\n'))
            .count();
        if text < GONE_AFTER {
            return None;
        }
        if sent == Sent::Eot {
            if let Some(file) = self.file.take() {
                fed.note(file.progress.done(TransferDirection::Upload, now));
            }
            // Gone before it had the rest of the batch.
            if !self.files.is_empty() {
                fed.note(Note::Failed(Failure::Peer));
            }
        }
        Some(Step::Over)
    }

    /// Take what the receiver said, up to where the transfer ends.
    fn hear(&mut self, input: &[u8], now: Instant, fed: &mut Fed) -> Option<(usize, Step)> {
        for (at, &byte) in input.iter().enumerate() {
            if byte == CAN {
                self.cans += 1;
                if self.cans >= CANCEL_RUN {
                    return Some((at, Step::Cancelled));
                }
                continue;
            }
            self.cans = 0;
            let step = match self.phase {
                SendPhase::Asked(wanted) if matches!(byte, WANT_CRC | NAK) => {
                    self.heard = true;
                    self.crc = byte == WANT_CRC;
                    match wanted {
                        Wanted::Header => self.send_header(now, fed),
                        Wanted::Data => self.send_data(now, fed),
                    }
                }
                // What the receiver says before it starts, such as U-Boot's
                // "Ready for binary (ymodem) download".
                SendPhase::Asked(_) => {
                    if !self.heard {
                        fed.output(&[byte]);
                    }
                    None
                }
                SendPhase::Sent(sent) => match byte {
                    ACK => self.acknowledged(sent, now, fed),
                    NAK => self.again(true, now, fed),
                    _ if matches!(sent, Sent::Eot | Sent::End) => self.gone(sent, byte, now, fed),
                    _ => None,
                },
            };
            if let Some(step) = step {
                return Some((at, step));
            }
        }
        None
    }

    fn tick(&mut self, now: Instant, fed: &mut Fed) -> Option<Step> {
        if now < self.deadline {
            return None;
        }
        match self.phase {
            SendPhase::Sent(_) => self.again(false, now, fed),
            SendPhase::Asked(_) => Some(Step::Stop(Note::Failed(if self.heard {
                Failure::NoAnswer
            } else {
                Failure::NoReceiver
            }))),
        }
    }

    fn send(&mut self, bytes: Vec<u8>, sent: Sent, now: Instant, fed: &mut Fed) {
        self.after_end.clear();
        fed.wire.extend_from_slice(&bytes);
        self.pending = bytes;
        self.phase = SendPhase::Sent(sent);
        self.retries = 0;
        self.rejected = false;
        self.deadline = now + ANSWER_WAIT;
    }

    /// Send what went out last again: the receiver turned it down
    /// (`rejected`) or said nothing.
    fn again(&mut self, rejected: bool, now: Instant, fed: &mut Fed) -> Option<Step> {
        self.rejected |= rejected;
        self.retries += 1;
        if self.retries > RETRIES {
            return Some(Step::Stop(Note::Failed(if self.rejected {
                Failure::Rejected
            } else {
                Failure::NoAnswer
            })));
        }
        fed.wire.extend_from_slice(&self.pending);
        self.deadline = now + ANSWER_WAIT;
        None
    }

    /// The next file's block 0, or the empty one once there is none.
    fn send_header(&mut self, now: Instant, fed: &mut Fed) -> Option<Step> {
        while let Some(path) = self.files.pop_front() {
            match Outgoing::open(&path, now) {
                Ok(Some(mut file)) => {
                    let header = header_block(&file, self.crc);
                    file.progress.show(now, fed);
                    self.file = Some(file);
                    self.send(header, Sent::Header, now, fed);
                    return None;
                }
                Ok(None) => {}
                Err(error) => fed.note(Note::FileFailed {
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string()),
                    error: error.to_string(),
                }),
            }
        }
        let end = block(0, &[], SHORT, 0, self.crc);
        self.send(end, Sent::End, now, fed);
        None
    }

    /// The file's next block, or EOT at its end. YMODEM sends 1 KB, and
    /// 128 bytes once no more is left; XMODEM 128 bytes, which every
    /// receiver takes.
    fn send_data(&mut self, now: Instant, fed: &mut Fed) -> Option<Step> {
        let Some(file) = self.file.as_mut() else {
            return Some(Step::Stop(Note::Failed(Failure::OutOfOrder)));
        };
        let size = if self.ymodem && file.remaining() > SHORT as u64 {
            LONG
        } else {
            SHORT
        };
        let data = match file.read(size) {
            Ok(data) => data,
            Err(error) => {
                return Some(Step::Stop(Note::Failed(Failure::Read {
                    path: file.path.clone(),
                    error: error.to_string(),
                })));
            }
        };
        if data.is_empty() {
            self.send(vec![EOT], Sent::Eot, now, fed);
        } else {
            file.out = data.len() as u64;
            let block = block(file.number, &data, size, FILLER, self.crc);
            self.send(block, Sent::Data, now, fed);
        }
        None
    }

    fn acknowledged(&mut self, sent: Sent, now: Instant, fed: &mut Fed) -> Option<Step> {
        match sent {
            // The receiver asks for the data next.
            Sent::Header => {
                self.phase = SendPhase::Asked(Wanted::Data);
                self.deadline = now + START_WAIT;
                None
            }
            Sent::Data => {
                if let Some(file) = self.file.as_mut() {
                    file.progress.done += std::mem::take(&mut file.out);
                    file.number = file.number.wrapping_add(1);
                    file.progress.show(now, fed);
                }
                self.send_data(now, fed)
            }
            Sent::Eot => {
                if let Some(file) = self.file.take() {
                    fed.note(file.progress.done(TransferDirection::Upload, now));
                }
                if !self.ymodem {
                    return Some(Step::Over);
                }
                self.phase = SendPhase::Asked(Wanted::Header);
                self.deadline = now + START_WAIT;
                None
            }
            Sent::End => Some(Step::Over),
        }
    }
}

/// A file coming down.
struct Incoming {
    progress: Progress,
    path: PathBuf,
    writer: BufWriter<File>,
    modified: Option<u64>,
}

impl Incoming {
    fn new(path: PathBuf, file: File, size: Option<u64>, now: Instant) -> Self {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            progress: Progress::new(name, size, now),
            path,
            writer: BufWriter::with_capacity(64 * 1024, file),
            modified: None,
        }
    }

    /// Write it all out, with the time it was last changed where the
    /// sender said.
    fn close(self) -> io::Result<()> {
        let file = self
            .writer
            .into_inner()
            .map_err(|error| error.into_error())?;
        if let Some(seconds) = self.modified {
            let _ = file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expecting {
    /// YMODEM's block 0.
    Header,
    Data,
}

struct Receiving {
    ymodem: bool,
    /// YMODEM's folder, or XMODEM's file.
    target: PathBuf,
    crc: bool,
    expecting: Expecting,
    /// The number of the next data block.
    number: u8,
    /// XMODEM's is made at its first block: a transfer that never starts
    /// leaves a file the user chose to replace as it was.
    file: Option<Incoming>,
    /// The block being read.
    block: Vec<u8>,
    /// Letting what comes go until the line is quiet: see `QUIET`.
    purging: bool,
    /// YMODEM answers a file's first EOT with NAK, and the one sent again
    /// with ACK: a byte of noise does not end the file.
    eot: bool,
    /// Files received whole.
    received: u32,
    retries: u32,
    asks: u32,
    started: Instant,
    /// A block has come: the sender is there.
    begun: bool,
    heard_at: Instant,
    said_at: Instant,
    cans: usize,
}

impl Receiving {
    fn new(ymodem: bool, target: PathBuf, now: Instant, fed: &mut Fed) -> Self {
        fed.wire.push(WANT_CRC);
        Self {
            ymodem,
            target,
            crc: true,
            expecting: if ymodem {
                Expecting::Header
            } else {
                Expecting::Data
            },
            number: 1,
            file: None,
            block: Vec::new(),
            purging: false,
            eot: false,
            received: 0,
            retries: 0,
            asks: 1,
            started: now,
            begun: false,
            heard_at: now,
            said_at: now,
            cans: 0,
        }
    }

    fn deadline(&self) -> Instant {
        if self.purging || !self.block.is_empty() {
            self.heard_at + QUIET
        } else if !self.begun {
            (self.said_at + ASK_EVERY).min(self.started + START_WAIT)
        } else {
            self.said_at.max(self.heard_at) + ANSWER_WAIT
        }
    }

    fn say(&mut self, byte: u8, now: Instant, fed: &mut Fed) {
        fed.wire.push(byte);
        self.said_at = now;
    }

    /// Take what the sender sent, up to where the transfer ends.
    fn hear(&mut self, input: &[u8], now: Instant, fed: &mut Fed) -> Option<(usize, Step)> {
        if !input.is_empty() {
            self.heard_at = now;
        }
        for (at, &byte) in input.iter().enumerate() {
            if self.purging {
                continue;
            }
            if !self.block.is_empty() {
                self.block.push(byte);
                if self.block.len() == self.block_len() {
                    let block = std::mem::take(&mut self.block);
                    if let Some(step) = self.take(&block, now, fed) {
                        return Some((at, step));
                    }
                }
                continue;
            }
            match byte {
                SOH | STX => {
                    self.cans = 0;
                    self.block.push(byte);
                }
                CAN => {
                    self.cans += 1;
                    if self.cans >= CANCEL_RUN {
                        return Some((at, Step::Cancelled));
                    }
                }
                EOT => {
                    self.cans = 0;
                    if let Some(step) = self.end_of_file(now, fed) {
                        return Some((at, step));
                    }
                }
                // What the sender says before it starts, as lrzsz's `sx`
                // does; noise between blocks is let go.
                _ => {
                    self.cans = 0;
                    if !self.begun {
                        fed.output(&[byte]);
                    }
                }
            }
        }
        None
    }

    fn block_len(&self) -> usize {
        let size = if self.block[0] == STX { LONG } else { SHORT };
        3 + size + if self.crc { 2 } else { 1 }
    }

    fn tick(&mut self, now: Instant, fed: &mut Fed) -> Option<Step> {
        if self.purging || !self.block.is_empty() {
            if now < self.heard_at + QUIET {
                return None;
            }
            self.purging = false;
            self.block.clear();
            return self.ask_again(Failure::Corrupt, now, fed);
        }
        if !self.begun {
            if now >= self.started + START_WAIT {
                return Some(Step::Stop(Note::Failed(Failure::NoSender)));
            }
            if now >= self.said_at + ASK_EVERY {
                self.asks += 1;
                if !self.ymodem && self.asks > CRC_ASKS {
                    self.crc = false;
                }
                let ask = if self.crc { WANT_CRC } else { NAK };
                self.say(ask, now, fed);
            }
            return None;
        }
        if now >= self.said_at.max(self.heard_at) + ANSWER_WAIT {
            return self.ask_again(Failure::NoAnswer, now, fed);
        }
        None
    }

    /// Ask for the block again: it came wrong (`failure` Corrupt), or not
    /// at all.
    fn ask_again(&mut self, failure: Failure, now: Instant, fed: &mut Fed) -> Option<Step> {
        self.retries += 1;
        if self.retries > RETRIES {
            return Some(Step::Stop(Note::Failed(failure)));
        }
        let ask = if self.expecting == Expecting::Header {
            WANT_CRC
        } else {
            NAK
        };
        self.say(ask, now, fed);
        None
    }

    /// A whole block came.
    fn take(&mut self, block: &[u8], now: Instant, fed: &mut Fed) -> Option<Step> {
        self.begun = true;
        let size = if block[0] == STX { LONG } else { SHORT };
        let (number, complement) = (block[1], block[2]);
        let data = &block[3..3 + size];
        let check = &block[3 + size..];
        let intact = complement == !number
            && if self.crc {
                check == crc16(data).to_be_bytes()
            } else {
                check == [sum(data)]
            };
        if !intact {
            self.purging = true;
            return None;
        }
        self.retries = 0;
        match self.expecting {
            Expecting::Header if number == 0 => self.header(data, now, fed),
            Expecting::Data if number == self.number => self.data(data, now, fed),
            // Sent again: the ACK did not get there.
            Expecting::Data if number == self.number.wrapping_sub(1) => {
                self.say(ACK, now, fed);
                if self.ymodem && number == 0 {
                    self.say(WANT_CRC, now, fed);
                }
                None
            }
            _ => Some(Step::Stop(Note::Failed(Failure::OutOfOrder))),
        }
    }

    /// YMODEM's block 0: a file to make, or the end of the batch.
    fn header(&mut self, data: &[u8], now: Instant, fed: &mut Fed) -> Option<Step> {
        let Some(header) = read_header(data) else {
            self.say(ACK, now, fed);
            return Some(Step::Over);
        };
        match create_unique(&self.target, &header.name) {
            Ok((path, created)) => {
                let mut incoming = Incoming::new(path, created, header.size, now);
                incoming.modified = header.modified;
                incoming.progress.show(now, fed);
                self.file = Some(incoming);
                self.expecting = Expecting::Data;
                self.number = 1;
                self.eot = false;
                self.say(ACK, now, fed);
                self.say(WANT_CRC, now, fed);
                None
            }
            Err(error) => Some(Step::Stop(Note::Failed(Failure::Write {
                path: self.target.join(&header.name),
                error: error.to_string(),
            }))),
        }
    }

    /// XMODEM's file, made at its first block.
    fn make_file(&mut self, now: Instant) -> Result<(), Step> {
        if self.file.is_none() {
            let created = File::create(&self.target).map_err(|error| {
                Step::Stop(Note::Failed(Failure::Write {
                    path: self.target.clone(),
                    error: error.to_string(),
                }))
            })?;
            self.file = Some(Incoming::new(self.target.clone(), created, None, now));
        }
        Ok(())
    }

    fn data(&mut self, data: &[u8], now: Instant, fed: &mut Fed) -> Option<Step> {
        if let Err(step) = self.make_file(now) {
            return Some(step);
        }
        let file = self.file.as_mut()?;
        // YMODEM's size leaves the filler out.
        let keep = match file.progress.size {
            Some(size) => size
                .saturating_sub(file.progress.done)
                .min(data.len() as u64) as usize,
            None => data.len(),
        };
        if let Err(error) = file.writer.write_all(&data[..keep]) {
            return Some(Step::Stop(Note::Failed(Failure::Write {
                path: file.path.clone(),
                error: error.to_string(),
            })));
        }
        file.progress.done += keep as u64;
        file.progress.show(now, fed);
        self.number = self.number.wrapping_add(1);
        self.eot = false;
        self.say(ACK, now, fed);
        None
    }

    fn end_of_file(&mut self, now: Instant, fed: &mut Fed) -> Option<Step> {
        if self.expecting == Expecting::Header {
            // Sent again: the ACK did not get there.
            if self.received > 0 {
                self.say(ACK, now, fed);
                self.say(WANT_CRC, now, fed);
            }
            return None;
        }
        if self.ymodem && !self.eot {
            self.eot = true;
            self.say(NAK, now, fed);
            return None;
        }
        // An XMODEM file of nothing: EOT for its first block.
        if let Err(step) = self.make_file(now) {
            return Some(step);
        }
        self.begun = true;
        self.eot = false;
        self.say(ACK, now, fed);
        if let Some(file) = self.file.take() {
            let (done, path) = (
                file.progress.done(TransferDirection::Download, now),
                file.path.clone(),
            );
            if let Err(error) = file.close() {
                let _ = std::fs::remove_file(&path);
                return Some(Step::Stop(Note::Failed(Failure::Write {
                    path,
                    error: error.to_string(),
                })));
            }
            fed.note(done);
            self.received += 1;
        }
        if !self.ymodem {
            return Some(Step::Over);
        }
        self.expecting = Expecting::Header;
        self.say(WANT_CRC, now, fed);
        None
    }
}

#[cfg(test)]
#[path = "xmodem_tests.rs"]
mod tests;
