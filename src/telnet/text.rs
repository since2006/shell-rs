//! What a device prints, as text: the escape sequences taken out, a byte at
//! a time, so a sequence split across reads is still one.

/// Where the output is in an escape sequence, which is not text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Escape {
    #[default]
    None,
    Esc,
    Csi,
    /// OSC, DCS and the like, up to BEL or ST.
    String,
    StringEsc,
}

#[derive(Debug, Default)]
pub(super) struct Unescape {
    escape: Escape,
}

impl Unescape {
    /// `byte` when it is text, control characters included; `None` when it
    /// is part of an escape sequence.
    pub fn text(&mut self, byte: u8) -> Option<u8> {
        match self.escape {
            Escape::None if byte == 0x1b => self.escape = Escape::Esc,
            Escape::None => return Some(byte),
            Escape::Esc => {
                self.escape = match byte {
                    b'[' => Escape::Csi,
                    b']' | b'P' | b'X' | b'^' | b'_' => Escape::String,
                    // `ESC ( B` and the like: more to come.
                    0x20..=0x2f => Escape::Esc,
                    _ => Escape::None,
                }
            }
            Escape::Csi => {
                if (0x40..=0x7e).contains(&byte) {
                    self.escape = Escape::None;
                }
            }
            Escape::String => match byte {
                0x07 => self.escape = Escape::None,
                0x1b => self.escape = Escape::StringEsc,
                _ => {}
            },
            Escape::StringEsc => {
                self.escape = if byte == b'\\' {
                    Escape::None
                } else {
                    Escape::String
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::Unescape;

    fn text(chunks: &[&[u8]]) -> String {
        let mut unescape = Unescape::default();
        let bytes: Vec<u8> = chunks
            .iter()
            .flat_map(|chunk| chunk.iter())
            .filter_map(|byte| unescape.text(*byte))
            .collect();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn sequences_are_not_text_even_split_across_reads() {
        assert_eq!(text(&[b"\x1b[1;32m<H3C>\x1b[0m"]), "<H3C>");
        assert_eq!(text(&[b"a\x1b[", b"0m", b"b"]), "ab");
        assert_eq!(text(&[b"\x1b]0;title\x07x", b"\x1b]0;t\x1b\\y"]), "xy");
        assert_eq!(text(&[b"\x1b(Bz\r\n"]), "z\r\n");
    }
}
