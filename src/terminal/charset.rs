//! 编码格式 (issue #117): a host's terminal in an encoding other than
//! UTF-8, such as an old system in GBK. The emulator reads UTF-8 alone, so
//! the output is decoded on the parser thread before it gets there (after
//! ZMODEM, whose bytes are not text), and what goes to the server is
//! encoded on the way: the keys, pastes, replies to queries, what the host
//! types once logged in and `exec --terminal`'s command alike. UTF-8, the
//! default, passes as it always has, untouched.

use std::sync::mpsc;

use encoding_rs::Encoding;

use super::{
    SharedTerminalTransportFactory, TerminalTransport, TerminalTransportCommand,
    TerminalTransportFactory,
};
use crate::host::Charset;

/// The encoding `charset` names; `None` for UTF-8, which needs no change.
pub(super) fn encoding_of(charset: Charset) -> Option<&'static Encoding> {
    match charset {
        Charset::Utf8 => None,
        Charset::Gbk => Some(encoding_rs::GBK),
        Charset::Big5 => Some(encoding_rs::BIG5),
        Charset::ShiftJis => Some(encoding_rs::SHIFT_JIS),
        Charset::EucJp => Some(encoding_rs::EUC_JP),
    }
}

/// `factory`'s connections, their terminal in `charset`.
pub fn in_charset(
    factory: SharedTerminalTransportFactory,
    charset: Charset,
) -> SharedTerminalTransportFactory {
    if charset == Charset::Utf8 {
        factory
    } else {
        std::sync::Arc::new(InCharset { factory, charset })
    }
}

struct InCharset {
    factory: SharedTerminalTransportFactory,
    charset: Charset,
}

impl TerminalTransportFactory for InCharset {
    fn create(&self) -> Box<dyn TerminalTransport> {
        self.factory.create()
    }

    fn login_commands(&self) -> &[String] {
        self.factory.login_commands()
    }

    fn charset(&self) -> Charset {
        self.charset
    }
}

/// The output's decoder, which carries a character split between two reads
/// over to the next.
pub(super) struct OutputDecoder(encoding_rs::Decoder);

impl OutputDecoder {
    pub fn new(encoding: &'static Encoding) -> Self {
        Self(encoding.new_decoder_without_bom_handling())
    }

    /// `bytes` as UTF-8. A byte the encoding has no character for comes out
    /// as U+FFFD; control characters and escape sequences, being ASCII,
    /// pass as they are.
    pub fn decode(&mut self, bytes: &[u8]) -> Vec<u8> {
        let capacity = self
            .0
            .max_utf8_buffer_length(bytes.len())
            .unwrap_or(bytes.len() * 3 + 16);
        let mut text = String::with_capacity(capacity);
        let (_, read, _) = self.0.decode_to_string(bytes, &mut text, false);
        debug_assert_eq!(read, bytes.len());
        text.into_bytes()
    }
}

/// `bytes`, which the terminal wrote as UTF-8, in `encoding`. A character
/// the encoding lacks goes as `?`, as other terminals send it; bytes that
/// are not UTF-8 go as they are.
pub(super) fn encode_input(bytes: &[u8], encoding: &'static Encoding) -> Vec<u8> {
    if bytes.is_ascii() {
        return bytes.to_vec();
    }
    let mut out = Vec::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        let mut text = chunk.valid();
        let mut encoder = encoding.new_encoder();
        while !text.is_empty() {
            let room = encoder
                .max_buffer_length_from_utf8_without_replacement(text.len())
                .unwrap_or(text.len() * 4 + 16);
            let start = out.len();
            out.resize(start + room, 0);
            let (result, read, written) =
                encoder.encode_from_utf8_without_replacement(text, &mut out[start..], true);
            out.truncate(start + written);
            text = &text[read..];
            if let encoding_rs::EncoderResult::Unmappable(_) = result {
                out.push(b'?');
            }
        }
        out.extend_from_slice(chunk.invalid());
    }
    out
}

/// The commands for the transport, each `Write` in `encoding`, through a
/// thread of their own: everything that types into the terminal sends on
/// one channel, so encoding it here covers them all. The thread ends with
/// either side, and with it the other.
pub(super) fn encoding_commands(
    commands: mpsc::Receiver<TerminalTransportCommand>,
    encoding: &'static Encoding,
) -> mpsc::Receiver<TerminalTransportCommand> {
    let (encoded, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("shellrs-terminal-encoding".into())
        .spawn(move || {
            for command in commands {
                let command = match command {
                    TerminalTransportCommand::Write(bytes) => {
                        TerminalTransportCommand::Write(encode_input(&bytes, encoding))
                    }
                    other => other,
                };
                if encoded.send(command).is_err() {
                    break;
                }
            }
        })
        .expect("terminal encoding thread");
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gbk_output_reads_as_utf_8_even_split_between_reads() {
        let mut decoder = OutputDecoder::new(encoding_rs::GBK);
        // 中文 in GBK, colored, split inside the second character.
        let gbk = b"\x1b[31m\xd6\xd0\xce\xc4\x1b[0m\r\n";
        let (one, two) = gbk.split_at(7);
        let mut decoded = decoder.decode(one);
        decoded.extend(decoder.decode(two));
        assert_eq!(
            String::from_utf8(decoded).unwrap(),
            "\x1b[31m中文\x1b[0m\r\n"
        );
    }

    #[test]
    fn an_escape_in_the_middle_of_a_character_is_still_an_escape() {
        let mut decoder = OutputDecoder::new(encoding_rs::GBK);
        let decoded = decoder.decode(b"\xd6\x1b[0m");
        assert_eq!(String::from_utf8(decoded).unwrap(), "\u{fffd}\x1b[0m");
    }

    #[test]
    fn typing_goes_in_the_host_s_encoding() {
        assert_eq!(
            encode_input("ls 中文\r".as_bytes(), encoding_rs::GBK),
            b"ls \xd6\xd0\xce\xc4\r"
        );
        assert_eq!(
            encode_input("日本".as_bytes(), encoding_rs::SHIFT_JIS),
            b"\x93\xfa\x96\x7b"
        );
        assert_eq!(
            encode_input("日本".as_bytes(), encoding_rs::EUC_JP),
            b"\xc6\xfc\xcb\xdc"
        );
        assert_eq!(
            encode_input("繁體".as_bytes(), encoding_rs::BIG5),
            b"\xc1\x63\xc5\xe9"
        );
        // What GBK has no character for goes as `?`, not as `&#…;`.
        assert_eq!(encode_input("a😀b".as_bytes(), encoding_rs::GBK), b"a?b");
        // Keys and replies are ASCII, and bytes that are not UTF-8 stay.
        assert_eq!(encode_input(b"\x1b[A\x03", encoding_rs::GBK), b"\x1b[A\x03");
        assert_eq!(encode_input(b"\xff\xfe", encoding_rs::GBK), b"\xff\xfe");
    }

    #[test]
    fn writes_are_encoded_on_their_way_and_the_rest_pass() {
        let (commands, receiver) = mpsc::channel();
        let encoded = encoding_commands(receiver, encoding_rs::GBK);
        commands
            .send(TerminalTransportCommand::Write("中".as_bytes().to_vec()))
            .unwrap();
        commands
            .send(TerminalTransportCommand::WriteData(vec![0xe4, 0xb8, 0xad]))
            .unwrap();
        commands.send(TerminalTransportCommand::Shutdown).unwrap();
        drop(commands);
        let got: Vec<_> = encoded.iter().collect();
        assert!(matches!(&got[0], TerminalTransportCommand::Write(bytes) if bytes == b"\xd6\xd0"));
        // A transfer's bytes are not text.
        assert!(
            matches!(&got[1], TerminalTransportCommand::WriteData(bytes) if bytes == &[0xe4, 0xb8, 0xad])
        );
        assert!(matches!(got[2], TerminalTransportCommand::Shutdown));
        assert_eq!(got.len(), 3);
    }
}
