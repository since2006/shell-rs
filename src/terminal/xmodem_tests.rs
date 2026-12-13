//! XMODEM and YMODEM: this side's sender and receiver against each other
//! through the terminal's [`Zmodem`], a line between them that may lose or
//! change bytes, and a clock that jumps to the next deadline; the bytes
//! the protocol prescribes, against hand-made blocks; and lrzsz's `sx`,
//! `rx`, `sb` and `rb` in a container.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, UNIX_EPOCH};

use super::super::zmodem::{Shown, Zmodem, ZmodemControl};
use super::*;

/// Bytes that look like a binary file: every value, in no order a block
/// could have by chance.
fn data(len: usize, seed: u32) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 8) as u8
        })
        .collect()
}

/// One end of the line: the terminal's parser-thread side, and what its
/// screen shows.
#[derive(Default)]
struct End {
    zmodem: Zmodem,
    screen: Vec<u8>,
    notes: Vec<Note>,
}

impl End {
    /// What `fed` shows, kept; what it sends, returned.
    fn take(&mut self, fed: Fed) -> Vec<u8> {
        for shown in fed.shown {
            match shown {
                Shown::Output(bytes) => self.screen.extend(bytes),
                Shown::Note(note) => self.notes.push(note),
            }
        }
        fed.wire
    }

    fn start(&mut self, request: ModemTransfer, now: Instant) -> Vec<u8> {
        let fed = self.zmodem.control(ZmodemControl::Start(request), now);
        self.take(fed)
    }

    fn feed(&mut self, bytes: &[u8], now: Instant) -> Vec<u8> {
        let fed = self.zmodem.feed(bytes, now, true);
        self.take(fed)
    }

    fn tick(&mut self, now: Instant) -> Vec<u8> {
        let fed = self.zmodem.tick(now);
        self.take(fed)
    }

    fn cancel(&mut self, now: Instant) -> Vec<u8> {
        let fed = self.zmodem.control(ZmodemControl::Cancel, now);
        self.take(fed)
    }

    fn failures(&self) -> Vec<&Note> {
        self.notes
            .iter()
            .filter(|note| matches!(note, Note::Failed(_) | Note::Cancelled))
            .collect()
    }

    fn done(&self) -> usize {
        self.notes
            .iter()
            .filter(|note| matches!(note, Note::Done { .. }))
            .count()
    }

    fn last(&self) -> Option<&Note> {
        self.notes
            .iter()
            .rfind(|note| !matches!(note, Note::Progress { .. }))
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.screen).into_owned()
    }
}

/// The line between the two ends: what it does to each chunk one end
/// sends, the sender's first.
struct Line<'a> {
    up: Box<dyn FnMut(Vec<u8>) -> Vec<u8> + 'a>,
    down: Box<dyn FnMut(Vec<u8>) -> Vec<u8> + 'a>,
}

impl Default for Line<'_> {
    fn default() -> Self {
        Self {
            up: Box::new(|bytes| bytes),
            down: Box::new(|bytes| bytes),
        }
    }
}

/// Run `sender` and `receiver` against each other through `line`, from
/// `now`, the receiver's first words in `waiting` for the sender, until
/// neither has a transfer. The clock jumps to the next deadline whenever
/// both wait. When it ends.
fn converse(
    sender: &mut End,
    receiver: &mut End,
    mut line: Line,
    mut waiting: Vec<u8>,
    mut now: Instant,
) -> Instant {
    let mut for_receiver = Vec::new();
    for _ in 0..100_000 {
        if !waiting.is_empty() {
            let wire = sender.feed(&std::mem::take(&mut waiting), now);
            for_receiver = (line.up)(wire);
            continue;
        }
        if !for_receiver.is_empty() {
            let wire = receiver.feed(&std::mem::take(&mut for_receiver), now);
            waiting = (line.down)(wire);
            continue;
        }
        if !sender.zmodem.active() && !receiver.zmodem.active() {
            return now;
        }
        let next = [sender.zmodem.deadline(), receiver.zmodem.deadline()]
            .into_iter()
            .flatten()
            .min()
            .expect("a transfer waits for something");
        now = now.max(next);
        let wire = sender.tick(now);
        for_receiver = (line.up)(wire);
        waiting = (line.down)(receiver.tick(now));
    }
    panic!("no end: {:?} / {:?}", sender.notes, receiver.notes);
}

/// `files` written into a new folder, with their paths.
fn written(files: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, Vec<PathBuf>) {
    let folder = tempfile::tempdir().unwrap();
    let paths = files
        .iter()
        .map(|(name, content)| {
            let path = folder.path().join(name);
            fs::write(&path, content).unwrap();
            path
        })
        .collect();
    (folder, paths)
}

/// Send `files` with YMODEM through `line`, into a new folder.
fn ymodem(files: &[(&str, Vec<u8>)], line: Line) -> (End, End, tempfile::TempDir) {
    let (_from, paths) = written(files);
    let into = tempfile::tempdir().unwrap();
    let (mut sender, mut receiver) = (End::default(), End::default());
    let now = Instant::now();
    let asks = receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    // The user chooses the files once the receiver runs: its first `C`
    // shows before that.
    sender.feed(&asks, now);
    assert!(
        sender
            .start(ModemTransfer::YmodemSend(paths), now)
            .is_empty()
    );
    converse(&mut sender, &mut receiver, line, Vec::new(), now);
    (sender, receiver, into)
}

/// Send `content` with XMODEM through `line`; what the receiver wrote.
fn xmodem(content: &[u8], line: Line) -> (End, End, Option<Vec<u8>>) {
    let (_from, paths) = written(&[("x.bin", content.to_vec())]);
    let into = tempfile::tempdir().unwrap();
    let target = into.path().join("got.bin");
    let (mut sender, mut receiver) = (End::default(), End::default());
    let now = Instant::now();
    // The sender runs first here, as `sx` would: its first block answers
    // the receiver's first `C`.
    sender.start(ModemTransfer::XmodemSend(paths[0].clone()), now);
    let asks = receiver.start(ModemTransfer::XmodemReceive(target.clone()), now);
    converse(&mut sender, &mut receiver, line, asks, now);
    (sender, receiver, fs::read(&target).ok())
}

/// `content` filled up with SUBs to whole blocks of 128, as XMODEM keeps it.
fn filled(content: &[u8]) -> Vec<u8> {
    let mut filled = content.to_vec();
    filled.resize(content.len().div_ceil(SHORT) * SHORT, FILLER);
    filled
}

#[test]
fn the_crc_is_xmodems() {
    // CRC-16/XMODEM's check value.
    assert_eq!(crc16(b"123456789"), 0x31c3);
    assert_eq!(sum(&[0xff, 0x02]), 0x01);
}

#[test]
fn a_block_has_its_number_complement_filler_and_check() {
    let short = block(1, b"hi", SHORT, FILLER, true);
    assert_eq!(&short[..5], &[SOH, 1, 0xfe, b'h', b'i']);
    assert!(short[5..3 + SHORT].iter().all(|byte| *byte == FILLER));
    assert_eq!(short.len(), 3 + SHORT + 2);
    assert_eq!(
        short[3 + SHORT..],
        crc16(&short[3..3 + SHORT]).to_be_bytes()
    );

    let long = block(255, &[7; LONG], LONG, FILLER, false);
    assert_eq!(&long[..3], &[STX, 255, 0]);
    assert_eq!(long.len(), 3 + LONG + 1);
    assert_eq!(long[3 + LONG], sum(&[7; LONG]));
}

#[test]
fn the_header_says_the_name_size_time_and_mode() {
    let (folder, paths) = written(&[("u-boot.bin", vec![1; 3000])]);
    let file = File::options().write(true).open(&paths[0]).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(0o14_000_000_000))
        .unwrap();
    let outgoing = Outgoing::open(&paths[0], Instant::now()).unwrap().unwrap();
    let header = header_block(&outgoing, true);
    assert_eq!(&header[..3], &[SOH, 0, 0xff]);
    let data = &header[3..3 + SHORT];
    let text = format!("u-boot.bin\03000 14000000000 {:o}\0", outgoing.mode);
    assert_eq!(&data[..text.len()], text.as_bytes());
    assert!(data[text.len()..].iter().all(|byte| *byte == 0));
    assert_eq!(
        read_header(data),
        Some(Header {
            name: "u-boot.bin".into(),
            size: Some(3000),
            modified: Some(0o14_000_000_000),
        })
    );
    drop(folder);

    // A size alone, a path, nothing after the name, and the batch's end.
    assert_eq!(
        read_header(b"dir/a.txt\x0012\0\0"),
        Some(Header {
            name: "a.txt".into(),
            size: Some(12),
            modified: None,
        })
    );
    assert_eq!(
        read_header(b"b\0\0\0"),
        Some(Header {
            name: "b".into(),
            size: None,
            modified: None,
        })
    );
    assert_eq!(read_header(&[0; SHORT]), None);
}

#[test]
fn ymodem_takes_files_whole_with_their_names_and_times() {
    let files = [
        ("empty.txt", Vec::new()),
        ("one", data(1, 1)),
        ("block", data(128, 2)),
        ("block and one", data(129, 3)),
        ("kilo", data(1024, 4)),
        ("kilo and one", data(1025, 5)),
        ("报告.bin", data(70_000, 6)),
    ];
    let (_from, paths) = written(&files);
    let modified = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    File::options()
        .write(true)
        .open(&paths[6])
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let into = tempfile::tempdir().unwrap();
    let (mut sender, mut receiver) = (End::default(), End::default());
    let now = Instant::now();
    let asks = receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    sender.feed(&asks, now);
    sender.start(ModemTransfer::YmodemSend(paths), now);
    converse(&mut sender, &mut receiver, Line::default(), Vec::new(), now);

    assert!(sender.failures().is_empty(), "{:?}", sender.notes);
    assert!(receiver.failures().is_empty(), "{:?}", receiver.notes);
    assert_eq!((sender.done(), receiver.done()), (7, 7));
    for (name, content) in &files {
        assert_eq!(
            &fs::read(into.path().join(name)).unwrap(),
            content,
            "{name}"
        );
    }
    assert_eq!(
        fs::metadata(into.path().join("报告.bin"))
            .unwrap()
            .modified()
            .unwrap(),
        modified
    );
    assert!(matches!(
        receiver.notes[0],
        Note::Started(TransferProtocol::Ymodem, TransferDirection::Download, _)
    ));
    // The receiver's first `C`, before the user chose the files.
    assert_eq!(sender.text(), "C");
}

#[test]
fn ymodem_keeps_what_the_folder_has() {
    let into = tempfile::tempdir().unwrap();
    fs::write(into.path().join("a.txt"), b"mine").unwrap();
    let (_from, paths) = written(&[("a.txt", b"theirs".to_vec())]);
    let (mut sender, mut receiver) = (End::default(), End::default());
    let now = Instant::now();
    receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    sender.start(ModemTransfer::YmodemSend(paths), now);
    converse(
        &mut sender,
        &mut receiver,
        Line::default(),
        b"C".to_vec(),
        now,
    );
    assert_eq!(fs::read(into.path().join("a.txt")).unwrap(), b"mine");
    assert_eq!(fs::read(into.path().join("a (1).txt")).unwrap(), b"theirs");
}

#[test]
fn xmodem_takes_a_file_filled_up_to_its_last_block() {
    for size in [0, 1, 127, 128, 129, 1000, 5000] {
        let content = data(size, size as u32);
        let (sender, receiver, got) = xmodem(&content, Line::default());
        assert!(sender.failures().is_empty(), "{size}: {:?}", sender.notes);
        assert!(
            receiver.failures().is_empty(),
            "{size}: {:?}",
            receiver.notes
        );
        assert_eq!(got.unwrap(), filled(&content), "{size}");
        assert!(matches!(
            receiver.last(),
            Some(Note::Done { name, size: got, .. }) if name == "got.bin" && *got == filled(&content).len() as u64
        ));
        assert!(matches!(
            sender.last(),
            Some(Note::Done { size: sent, .. }) if *sent == size as u64
        ));
    }
}

#[test]
fn a_block_that_comes_wrong_is_asked_for_again() {
    let content = data(10_000, 9);
    // The fourth chunk the sender sends (the header, then data) has a byte
    // changed on the way, once; the sixth is cut short.
    let mut chunks = 0;
    let line = Line {
        up: Box::new(move |mut bytes| {
            chunks += 1;
            if chunks == 4 {
                bytes[100] ^= 0x40;
            }
            if chunks == 6 {
                bytes.truncate(500);
            }
            bytes
        }),
        down: Box::new(|bytes| bytes),
    };
    let (sender, receiver, into) = ymodem(&[("f", content.clone())], line);
    assert!(receiver.failures().is_empty(), "{:?}", receiver.notes);
    assert_eq!(fs::read(into.path().join("f")).unwrap(), content);
    assert_eq!(sender.done(), 1);
}

#[test]
fn a_block_sent_again_for_a_lost_ack_is_kept_once() {
    let content = data(5000, 11);
    // The receiver's ACK of the second data block is lost: the sender
    // sends it again once its wait is over.
    let mut acks = 0;
    let line = Line {
        up: Box::new(|bytes| bytes),
        down: Box::new(move |bytes: Vec<u8>| {
            if bytes.contains(&ACK) {
                acks += 1;
                if acks == 3 {
                    return Vec::new();
                }
            }
            bytes
        }),
    };
    let (sender, receiver, into) = ymodem(&[("f", content.clone())], line);
    assert!(sender.failures().is_empty(), "{:?}", sender.notes);
    assert!(receiver.failures().is_empty(), "{:?}", receiver.notes);
    assert_eq!(fs::read(into.path().join("f")).unwrap(), content);
}

#[test]
fn an_xmodem_sender_that_knows_only_sums_gets_nak() {
    let content = data(300, 12);
    // It does not hear `C`, only NAK, which the receiver falls back to.
    let line = Line {
        up: Box::new(|bytes| bytes),
        down: Box::new(|bytes: Vec<u8>| {
            bytes.into_iter().filter(|byte| *byte != WANT_CRC).collect()
        }),
    };
    let (sender, receiver, got) = xmodem(&content, line);
    assert!(receiver.failures().is_empty(), "{:?}", receiver.notes);
    assert_eq!(got.unwrap(), filled(&content));
    assert_eq!(sender.done(), 1);
}

#[test]
fn a_sender_with_no_receiver_gives_up_after_a_minute() {
    let (_from, paths) = written(&[("f", data(10, 1))]);
    let mut sender = End::default();
    let now = Instant::now();
    sender.start(ModemTransfer::YmodemSend(paths), now);
    assert!(sender.zmodem.active());
    assert!(sender.tick(now + Duration::from_secs(59)).is_empty());
    assert!(sender.zmodem.active());
    let wire = sender.tick(now + START_WAIT);
    assert!(wire.starts_with(&[CAN; 10]), "{wire:?}");
    assert_eq!(sender.last(), Some(&Note::Failed(Failure::NoReceiver)));
    assert!(!sender.zmodem.active());
}

#[test]
fn a_receiver_with_no_sender_asks_and_gives_up() {
    let into = tempfile::tempdir().unwrap();
    let target = into.path().join("got.bin");
    let mut receiver = End::default();
    let now = Instant::now();
    assert_eq!(
        receiver.start(ModemTransfer::XmodemReceive(target.clone()), now),
        [WANT_CRC]
    );
    let mut asked = Vec::new();
    let mut given_up = None;
    while receiver.zmodem.active() {
        let at = receiver.zmodem.deadline().unwrap();
        let wire = receiver.tick(at);
        if wire.ends_with(&ABORT) {
            given_up = Some(at);
        }
        asked.extend(wire);
    }
    // `C` three times, then NAK for a sender that knows only sums, then
    // the CANs once a minute has passed.
    assert_eq!(&asked[..3], &[WANT_CRC, WANT_CRC, NAK]);
    assert!(asked.ends_with(&ABORT));
    assert_eq!(given_up, Some(now + START_WAIT));
    assert_eq!(receiver.last(), Some(&Note::Failed(Failure::NoSender)));
    // A file the user chose to replace stays as it was.
    assert!(!target.exists());
}

#[test]
fn what_the_receiver_says_before_it_starts_shows_and_its_asks_do_not() {
    let (_from, paths) = written(&[("f", data(10, 1))]);
    let mut sender = End::default();
    let now = Instant::now();
    sender.start(ModemTransfer::YmodemSend(paths), now);
    let wire = sender.feed(b"## Ready for binary (ymodem) download\r\nCCC", now);
    assert_eq!(sender.text(), "## Ready for binary (ymodem) download\r\n");
    // The header, once: the `C`s after it wait for its ACK.
    assert_eq!(&wire[..5], &[SOH, 0, 0xff, b'f', 0]);
    assert_eq!(wire.len(), 3 + SHORT + 2);
}

#[test]
fn ymodem_answers_a_files_first_eot_with_nak_and_ends_with_the_empty_header() {
    let into = tempfile::tempdir().unwrap();
    let mut receiver = End::default();
    let now = Instant::now();
    receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    let mut header = b"a.txt\x005".to_vec();
    header.resize(SHORT, 0);
    assert_eq!(
        receiver.feed(&block(0, &header, SHORT, 0, true), now),
        [ACK, WANT_CRC]
    );
    assert_eq!(
        receiver.feed(&block(1, b"hello", SHORT, FILLER, true), now),
        [ACK]
    );
    assert_eq!(receiver.feed(&[EOT], now), [NAK]);
    assert_eq!(receiver.feed(&[EOT], now), [ACK, WANT_CRC]);
    assert_eq!(fs::read(into.path().join("a.txt")).unwrap(), b"hello");
    // The empty header ends the batch; what follows is the screen's.
    let end = [block(0, &[], SHORT, 0, true), b"\r\n$ ".to_vec()].concat();
    assert_eq!(receiver.feed(&end, now), [ACK]);
    assert!(!receiver.zmodem.active());
    assert!(receiver.text().ends_with("\r\n$ "));
    assert_eq!(receiver.done(), 1);
}

#[test]
fn a_block_out_of_order_ends_it() {
    let into = tempfile::tempdir().unwrap();
    let target = into.path().join("got.bin");
    let mut receiver = End::default();
    let now = Instant::now();
    receiver.start(ModemTransfer::XmodemReceive(target.clone()), now);
    receiver.feed(&block(1, b"one", SHORT, FILLER, true), now);
    let wire = receiver.feed(&block(3, b"three", SHORT, FILLER, true), now);
    assert!(wire.starts_with(&ABORT));
    assert_eq!(receiver.last(), Some(&Note::Failed(Failure::OutOfOrder)));
    assert!(!target.exists());
}

#[test]
fn a_block_turned_down_ten_times_is_given_up() {
    let (_from, paths) = written(&[("f", data(10, 1))]);
    let mut sender = End::default();
    let now = Instant::now();
    sender.start(ModemTransfer::XmodemSend(paths[0].clone()), now);
    let first = sender.feed(b"C", now);
    for _ in 0..RETRIES {
        assert_eq!(sender.feed(&[NAK], now), first);
    }
    assert!(sender.feed(&[NAK], now).starts_with(&ABORT));
    assert_eq!(sender.last(), Some(&Note::Failed(Failure::Rejected)));
}

#[test]
fn the_output_after_an_upload_is_the_screens() {
    let (_from, paths) = written(&[("f", b"hi".to_vec())]);
    let mut sender = End::default();
    let now = Instant::now();
    sender.start(ModemTransfer::XmodemSend(paths[0].clone()), now);
    assert_eq!(sender.feed(b"C", now)[0], SOH);
    assert_eq!(sender.feed(&[ACK], now), [EOT]);
    assert!(
        sender
            .feed(&[ACK, b'\r', b'\n', b'=', b'>', b' '], now)
            .is_empty()
    );
    assert!(!sender.zmodem.active());
    assert!(sender.text().ends_with("\r\n=> "));
    assert_eq!(sender.done(), 1);
}

#[test]
fn text_instead_of_the_last_ack_ends_it_without_another_eot() {
    // lrzsz's `rx` threw its ACK of the EOT away as it exited: the shell
    // talks instead. Another EOT would be Ctrl+D to that shell.
    let (_from, paths) = written(&[("f", b"hi".to_vec())]);
    let mut sender = End::default();
    let now = Instant::now();
    sender.start(ModemTransfer::XmodemSend(paths[0].clone()), now);
    sender.feed(&[NAK], now);
    assert_eq!(sender.feed(&[ACK], now), [EOT]);
    assert!(sender.feed(b"T", now).is_empty());
    assert!(sender.zmodem.active());
    assert!(sender.feed(b"AKEN\r\n# ", now).is_empty());
    assert!(!sender.zmodem.active());
    assert!(
        sender.text().ends_with("TAKEN\r\n# "),
        "{:?}",
        sender.text()
    );
    assert!(matches!(sender.last(), Some(Note::Done { .. })));

    // A byte of noise is not the receiver gone: EOT goes again.
    let mut sender = End::default();
    sender.start(ModemTransfer::XmodemSend(paths[0].clone()), now);
    sender.feed(&[NAK], now);
    sender.feed(&[ACK], now);
    assert!(sender.feed(&[0xff], now).is_empty());
    assert_eq!(sender.tick(now + ANSWER_WAIT), [EOT]);
    assert_eq!(sender.feed(&[ACK], now + ANSWER_WAIT), Vec::<u8>::new());
    assert!(!sender.zmodem.active());
    assert!(matches!(sender.last(), Some(Note::Done { .. })));

    // YMODEM's empty block 0 too.
    let mut sender = End::default();
    sender.start(ModemTransfer::YmodemSend(paths.clone()), now);
    sender.feed(b"C", now);
    sender.feed(&[ACK, WANT_CRC], now);
    sender.feed(&[ACK], now);
    assert_eq!(sender.feed(&[ACK, WANT_CRC], now).len(), 3 + SHORT + 2);
    sender.feed(b"\r\n$ ", now);
    assert!(!sender.zmodem.active());
    assert!(sender.text().ends_with("\r\n$ "));
    assert_eq!(sender.done(), 1);
}

#[test]
fn ctrl_c_stops_a_download_and_swallows_the_rest_of_the_block() {
    let into = tempfile::tempdir().unwrap();
    let mut receiver = End::default();
    let now = Instant::now();
    receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    let mut header = b"big.bin\x00100000".to_vec();
    header.resize(SHORT, 0);
    receiver.feed(&block(0, &header, SHORT, 0, true), now);
    let data_block = block(1, &data(LONG, 3), LONG, FILLER, true);
    receiver.feed(&data_block[..300], now);
    let screen = receiver.screen.len();

    let wire = receiver.cancel(now);
    assert_eq!(wire, ABORT);
    assert_eq!(receiver.last(), Some(&Note::Cancelled));
    assert!(!into.path().join("big.bin").exists());
    // Keys still go nowhere: the sender may send on for a while.
    assert!(receiver.zmodem.active());
    receiver.feed(&data_block[300..], now);
    receiver.feed(b"\r\nrb: cancelled\r\n$ ", now + Duration::from_millis(100));
    assert_eq!(receiver.screen.len(), screen);
    receiver.tick(now + Duration::from_millis(700));
    assert!(!receiver.zmodem.active());
    assert_eq!(
        String::from_utf8_lossy(&receiver.screen[screen..]),
        "\r\nrb: cancelled\r\n$ "
    );
}

#[test]
fn ctrl_c_again_stops_waiting_for_the_sender() {
    let into = tempfile::tempdir().unwrap();
    let mut receiver = End::default();
    let now = Instant::now();
    receiver.start(ModemTransfer::XmodemReceive(into.path().join("x")), now);
    receiver.cancel(now);
    receiver.feed(b"$ ", now);
    assert!(receiver.zmodem.active());
    receiver.cancel(now);
    assert!(!receiver.zmodem.active());
    assert!(receiver.text().ends_with("$ "));
}

#[test]
fn the_other_end_cancelling_ends_it() {
    let into = tempfile::tempdir().unwrap();
    let mut receiver = End::default();
    let now = Instant::now();
    receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    let mut header = b"a\x00100000".to_vec();
    header.resize(SHORT, 0);
    receiver.feed(&block(0, &header, SHORT, 0, true), now);
    receiver.feed(&block(1, &data(LONG, 1), LONG, FILLER, true), now);
    let wire = receiver.feed(&[&[CAN; 10][..], b"\r\n$ "].concat(), now);
    assert!(wire.is_empty());
    assert_eq!(receiver.last(), Some(&Note::Failed(Failure::Peer)));
    assert!(!into.path().join("a").exists());
    assert!(!receiver.zmodem.active());
    assert!(receiver.text().ends_with("\r\n$ "));

    // A CAN in a block's data is data.
    let mut sender = End::default();
    let (_from, paths) = written(&[("f", vec![CAN; 300])]);
    sender.start(ModemTransfer::XmodemSend(paths[0].clone()), now);
    sender.feed(b"C", now);
    let (_got, mut receiver) = (tempfile::tempdir().unwrap(), End::default());
    receiver.start(ModemTransfer::XmodemReceive(_got.path().join("x")), now);
    let wire = receiver.feed(&block(1, &[CAN; SHORT], SHORT, FILLER, true), now);
    assert_eq!(wire, [ACK]);
    assert!(receiver.zmodem.active());
}

#[test]
fn a_lost_connection_ends_it_and_the_file_half_received() {
    let into = tempfile::tempdir().unwrap();
    let mut receiver = End::default();
    let now = Instant::now();
    receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    let mut header = b"a\x00100000".to_vec();
    header.resize(SHORT, 0);
    receiver.feed(&block(0, &header, SHORT, 0, true), now);
    assert!(into.path().join("a").exists());
    let fed = receiver.zmodem.disconnected();
    receiver.take(fed);
    assert_eq!(receiver.last(), Some(&Note::Failed(Failure::Disconnected)));
    assert!(!into.path().join("a").exists());
    assert!(!receiver.zmodem.active());
}

#[test]
fn a_file_that_cannot_be_read_is_said_and_the_rest_go() {
    let (_from, mut paths) = written(&[("b", b"bee".to_vec())]);
    paths.insert(0, PathBuf::from("/no/such/file"));
    let (mut sender, mut receiver) = (End::default(), End::default());
    let into = tempfile::tempdir().unwrap();
    let now = Instant::now();
    receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    sender.start(ModemTransfer::YmodemSend(paths), now);
    converse(
        &mut sender,
        &mut receiver,
        Line::default(),
        b"C".to_vec(),
        now,
    );
    assert!(
        matches!(&sender.notes[1], Note::FileFailed { name, .. } if name == "file"),
        "{:?}",
        sender.notes
    );
    assert_eq!(fs::read(into.path().join("b")).unwrap(), b"bee");

    // XMODEM's one file: the receiver hears the CANs at once.
    let mut sender = End::default();
    let wire = sender.start(ModemTransfer::XmodemSend("/no/such/file".into()), now);
    assert_eq!(wire, ABORT);
    assert!(matches!(
        sender.last(),
        Some(Note::Failed(Failure::Read { .. }))
    ));
    assert!(!sender.zmodem.active());
}

#[test]
fn nothing_else_starts_while_one_runs() {
    let into = tempfile::tempdir().unwrap();
    let mut end = End::default();
    let now = Instant::now();
    end.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    // A second start is dropped, and ZMODEM's header is not looked for.
    assert!(
        end.start(ModemTransfer::XmodemReceive(into.path().join("x")), now)
            .is_empty()
    );
    let fed = end.zmodem.feed(
        b"rz waiting to receive.**\x18B0100000023be50\r\n",
        now,
        true,
    );
    assert!(fed.ask.is_none());
    assert_eq!(
        end.notes
            .iter()
            .filter(|note| matches!(note, Note::Started(..)))
            .count(),
        1
    );
}

#[test]
fn a_transfer_ends_with_the_time_it_takes() {
    // 64 KB in YMODEM's kilobyte blocks: an answer for each, with no
    // waiting on a line that loses nothing.
    let content = data(64 * 1024, 21);
    let (_from, paths) = written(&[("f", content)]);
    let into = tempfile::tempdir().unwrap();
    let (mut sender, mut receiver) = (End::default(), End::default());
    let now = Instant::now();
    receiver.start(ModemTransfer::YmodemReceive(into.path().into()), now);
    sender.start(ModemTransfer::YmodemSend(paths), now);
    let ended = converse(
        &mut sender,
        &mut receiver,
        Line::default(),
        b"C".to_vec(),
        now,
    );
    assert_eq!(ended, now);
}

/// Against lrzsz's `sx`, `rx`, `sb` and `rb`, in a container on a real
/// terminal. Needs Docker, the `debian:stable-slim` image and the network
/// (lrzsz comes from Debian's packages); run with
/// `cargo test --lib terminal::xmodem -- --ignored` (CI: `shells.yml`).
#[cfg(unix)]
mod lrzsz {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::testing::{Pty, pty};

    /// A container, removed when dropped.
    struct Container(String);

    impl Drop for Container {
        fn drop(&mut self) {
            crate::testing::sh(&format!("docker rm -f {} >/dev/null 2>&1", self.0), None);
        }
    }

    /// A shell in /tmp of a container with lrzsz, on a terminal of its
    /// own, waited for until it shows its prompt. Not `docker run -t`: the
    /// Docker client then reads the keys for its detach sequence, and holds
    /// back a byte it reads alone that starts it, which XMODEM's unescaped
    /// data has (ZMODEM escapes them). So this terminal is made raw, the
    /// container reads a pipe, and `script` makes the terminal in there.
    fn start() -> (Pty, Container) {
        let container = Container(format!("shellrs-xmodem-{:08x}", rand::random::<u32>()));
        let script = "apt-get update -qq >/dev/null 2>&1; apt-get install -y -qq lrzsz >/dev/null 2>&1; echo READY; exec script -qfc sh /dev/null";
        let pty = pty(&[
            "sh",
            "-c",
            &format!(
                "stty raw -echo; exec docker run --rm --name {} -i -w /tmp debian:stable-slim sh -c '{script}'",
                container.0
            ),
        ]);
        let started = Instant::now();
        let mut seen = String::new();
        while !seen.contains("READY") {
            assert!(started.elapsed() < Duration::from_secs(300), "{seen}");
            if let Ok(bytes) = pty.output.recv_timeout(Duration::from_millis(100)) {
                seen.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
        while pty.output.recv_timeout(Duration::from_millis(500)).is_ok() {}
        (pty, container)
    }

    /// Type `line`, start `request` as the user would once it runs, and
    /// let the terminal's side take the output until the transfer is over
    /// and the output shows `until` (spelled with quotes in `line`, so its
    /// echo does not count). What the screen showed, and the notes.
    fn talk(pty: &mut Pty, line: &str, request: ModemTransfer, until: &str) -> (String, Vec<Note>) {
        let mut end = End::default();
        pty.write(line.as_bytes());
        let wire = end.start(request, Instant::now());
        pty.write(&wire);
        let started = Instant::now();
        let mut transferred = false;
        loop {
            assert!(
                started.elapsed() < Duration::from_secs(180),
                "{}\n{:?}",
                end.text(),
                end.notes
            );
            let now = Instant::now();
            let wire = match pty.output.recv_timeout(Duration::from_millis(10)) {
                Ok(bytes) => end.feed(&bytes, now),
                Err(_) => end.tick(now),
            };
            if !wire.is_empty() {
                pty.write(&wire);
            }
            transferred |= end.zmodem.active();
            if transferred && !end.zmodem.active() && end.text().contains(until) {
                return (end.text(), end.notes);
            }
        }
    }

    /// Type `line` and wait for `until`, no transfer about.
    fn plain(pty: &mut Pty, line: &str, until: &str) -> String {
        pty.write(line.as_bytes());
        let started = Instant::now();
        let mut seen = String::new();
        while !seen.contains(until) {
            assert!(started.elapsed() < Duration::from_secs(30), "{seen}");
            if let Ok(bytes) = pty.output.recv_timeout(Duration::from_millis(100)) {
                seen.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
        seen
    }

    fn sha256(data: &[u8]) -> String {
        Sha256::digest(data)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The hash `sha256sum` printed for `name`.
    fn printed_hash<'a>(screen: &'a str, name: &str) -> &'a str {
        screen
            .lines()
            .filter(|line| line.trim_end().ends_with(&format!("  {name}")))
            .find_map(|line| {
                line.split_whitespace()
                    .find(|word| word.len() == 64 && word.chars().all(|c| c.is_ascii_hexdigit()))
            })
            .unwrap_or_else(|| panic!("no hash of {name} in {screen}"))
    }

    fn no_failures(notes: &[Note]) {
        assert!(
            !notes
                .iter()
                .any(|note| matches!(note, Note::Failed(_) | Note::Cancelled)),
            "{notes:?}"
        );
    }

    #[test]
    #[ignore = "needs Docker"]
    fn sb_and_rb_of_lrzsz_send_and_take_files() {
        let (mut pty, _container) = start();
        let folder = tempfile::tempdir().unwrap();

        // Down: random bytes of an odd size, every byte value among them,
        // and a small text, in one batch.
        let screen = plain(
            &mut pty,
            "head -c 300001 /dev/urandom > random; echo hello > small; sha256sum random; echo HA''SHED\r",
            "HASHED",
        );
        let hash = printed_hash(&screen, "random").to_string();
        let (_, notes) = talk(
            &mut pty,
            "sb random small; echo SE''NT\r",
            ModemTransfer::YmodemReceive(folder.path().into()),
            "SENT",
        );
        no_failures(&notes);
        let random = fs::read(folder.path().join("random")).unwrap();
        assert_eq!(random.len(), 300_001);
        assert_eq!(sha256(&random), hash);
        assert_eq!(fs::read(folder.path().join("small")).unwrap(), b"hello\n");

        // Up: other bytes, under other names.
        let up = folder.path().join("up");
        fs::write(&up, data(200_003, 7)).unwrap();
        let dot = folder.path().join("dot.txt");
        fs::write(&dot, b"dot\n").unwrap();
        let (_, notes) = talk(
            &mut pty,
            "rb; echo TA''KEN\r",
            ModemTransfer::YmodemSend(vec![up, dot]),
            "TAKEN",
        );
        no_failures(&notes);
        let screen = plain(
            &mut pty,
            "sha256sum up; cat dot.txt; echo CH''ECKED\r",
            "CHECKED",
        );
        assert_eq!(printed_hash(&screen, "up"), sha256(&data(200_003, 7)));
        assert!(screen.contains("dot\r\n"));
    }

    #[test]
    #[ignore = "needs Docker"]
    fn sx_and_rx_of_lrzsz_send_and_take_a_file() {
        let (mut pty, _container) = start();
        let folder = tempfile::tempdir().unwrap();

        // Down, in 128-byte blocks and in kilobyte ones (`sx -k`).
        let screen = plain(
            &mut pty,
            "head -c 100003 /dev/urandom > random; sha256sum random; echo HA''SHED\r",
            "HASHED",
        );
        let hash = printed_hash(&screen, "random").to_string();
        for (line, name) in [
            ("sx random; echo SE''NT\r", "short.bin"),
            ("sx -k random; echo SE''NT\r", "long.bin"),
        ] {
            let target = folder.path().join(name);
            let (_, notes) = talk(
                &mut pty,
                line,
                ModemTransfer::XmodemReceive(target.clone()),
                "SENT",
            );
            no_failures(&notes);
            let got = fs::read(&target).unwrap();
            // Filled up to whole blocks; what it holds is the file.
            assert!(got.len() >= 100_003 && got.len() < 100_003 + LONG, "{name}");
            assert_eq!(sha256(&got[..100_003]), hash, "{name}");
            assert!(got[100_003..].iter().all(|byte| *byte == FILLER), "{name}");
        }

        // Up: `rx` keeps the blocks whole, filler and all.
        let up = folder.path().join("up");
        let content = data(50_001, 8);
        fs::write(&up, &content).unwrap();
        let (_, notes) = talk(
            &mut pty,
            "rx up; echo TA''KEN\r",
            ModemTransfer::XmodemSend(up),
            "TAKEN",
        );
        no_failures(&notes);
        let screen = plain(&mut pty, "sha256sum up; echo CH''ECKED\r", "CHECKED");
        assert_eq!(printed_hash(&screen, "up"), sha256(&filled(&content)));
    }

    #[test]
    #[ignore = "needs Docker"]
    fn ctrl_c_stops_the_sb_of_lrzsz() {
        let (mut pty, _container) = start();
        let folder = tempfile::tempdir().unwrap();
        plain(
            &mut pty,
            "head -c 3000000 /dev/urandom > big; echo MA''DE\r",
            "MADE",
        );
        let mut end = End::default();
        pty.write(b"sb big; echo ST''OPPED\r");
        let wire = end.start(
            ModemTransfer::YmodemReceive(folder.path().into()),
            Instant::now(),
        );
        pty.write(&wire);
        let started = Instant::now();
        let mut cancelled = false;
        while end.zmodem.active() || !end.text().contains("STOPPED") {
            assert!(
                started.elapsed() < Duration::from_secs(120),
                "{}",
                end.text()
            );
            let now = Instant::now();
            let wire = match pty.output.recv_timeout(Duration::from_millis(10)) {
                Ok(bytes) => end.feed(&bytes, now),
                Err(_) => end.tick(now),
            };
            pty.write(&wire);
            let far = end
                .notes
                .iter()
                .any(|note| matches!(note, Note::Progress { done, .. } if *done > 200_000));
            if far && !cancelled {
                cancelled = true;
                let wire = end.cancel(Instant::now());
                pty.write(&wire);
            }
        }
        assert!(end.notes.contains(&Note::Cancelled), "{:?}", end.notes);
        assert!(!folder.path().join("big").exists());
        // The prompt shows again, and takes a command.
        let screen = plain(&mut pty, "echo A''LIVE\r", "ALIVE");
        assert!(screen.contains("ALIVE"));
    }
}
