//! 编码格式: the character encoding a host works in. The terminal reads and
//! types in it, and SFTP, whose version 3 says nothing of encodings, has
//! file names as the bytes the server keeps: a host in GBK names its files
//! in GBK (issue #117).

use encoding_rs::Encoding;

/// The character encoding a host's terminal reads and types in and its file
/// names are in, as Xshell and SecureCRT have one per session. UTF-8, the
/// default, for nearly every server; the others for older systems and
/// devices set up in a national one (a Chinese one in GBK, issue #117).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Charset {
    #[default]
    Utf8,
    Gbk,
    Big5,
    ShiftJis,
    EucJp,
}

impl Charset {
    pub const ALL: [Charset; 5] = [
        Charset::Utf8,
        Charset::Gbk,
        Charset::Big5,
        Charset::ShiftJis,
        Charset::EucJp,
    ];

    /// How the database and sync spell it: the encoding's WHATWG label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Gbk => "gbk",
            Self::Big5 => "big5",
            Self::ShiftJis => "shift_jis",
            Self::EucJp => "euc-jp",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|charset| charset.as_str() == text)
    }

    /// The encoding; `None` for UTF-8, which needs no change.
    pub fn encoding(self) -> Option<&'static Encoding> {
        match self {
            Self::Utf8 => None,
            Self::Gbk => Some(encoding_rs::GBK),
            Self::Big5 => Some(encoding_rs::BIG5),
            Self::ShiftJis => Some(encoding_rs::SHIFT_JIS),
            Self::EucJp => Some(encoding_rs::EUC_JP),
        }
    }

    /// `bytes` as text, if that text is these very bytes in this encoding:
    /// what a name must be before it is sent back to mean the same file.
    /// Some encodings have two spellings of one character, and only one of
    /// them comes back.
    pub fn decode(self, bytes: &[u8]) -> Option<String> {
        let Some(encoding) = self.encoding() else {
            return std::str::from_utf8(bytes).ok().map(str::to_string);
        };
        let text = encoding.decode_without_bom_handling_and_without_replacement(bytes)?;
        (self.encode(&text)? == bytes).then(|| text.into_owned())
    }

    /// `text` in this encoding; `None` when a character of it is not in it.
    pub fn encode(self, text: &str) -> Option<Vec<u8>> {
        let Some(encoding) = self.encoding() else {
            return Some(text.as_bytes().to_vec());
        };
        let (bytes, _, unmappable) = encoding.encode(text);
        (!unmappable).then(|| bytes.into_owned())
    }

    /// `bytes` to be seen only, U+FFFD where this encoding has nothing for
    /// them, and one at least: a name [`decode`](Self::decode) refused is
    /// never mistaken for one that can be sent.
    pub fn decode_lossy(self, bytes: &[u8]) -> String {
        let encoding = self.encoding().unwrap_or(encoding_rs::UTF_8);
        let (text, _) = encoding.decode_without_bom_handling(bytes);
        let mut text = text.into_owned();
        if !text.contains(char::REPLACEMENT_CHARACTER) {
            text.push(char::REPLACEMENT_CHARACTER);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::Charset;

    #[test]
    fn a_name_comes_back_as_the_bytes_it_was() {
        for (charset, bytes, text) in [
            (Charset::Utf8, "中文.txt".as_bytes(), "中文.txt"),
            (Charset::Gbk, b"\xd6\xd0\xce\xc4.txt".as_slice(), "中文.txt"),
            // 0x5C, a backslash, as a second byte.
            (Charset::Big5, b"\xa5\x5c.txt", "功.txt"),
            (Charset::ShiftJis, b"\x95\x5c.txt", "表.txt"),
            (Charset::EucJp, b"\xc6\xfc\xcb\xdc.txt", "日本.txt"),
        ] {
            assert_eq!(charset.decode(bytes).as_deref(), Some(text), "{charset:?}");
            assert_eq!(charset.encode(text).as_deref(), Some(bytes), "{charset:?}");
        }
        for charset in Charset::ALL {
            assert_eq!(charset.decode(b"/srv/a b").as_deref(), Some("/srv/a b"));
        }
    }

    /// Whatever two bytes a server sends, a name is refused or comes back
    /// as they were, and never holds a separator the bytes did not.
    #[test]
    fn no_pair_of_bytes_comes_back_as_another() {
        for charset in Charset::ALL {
            for pair in 0..=u16::MAX {
                let bytes = pair.to_be_bytes();
                match charset.decode(&bytes) {
                    Some(text) => {
                        assert_eq!(charset.encode(&text).as_deref(), Some(&bytes[..]));
                        for separator in [b'/', 0] {
                            assert_eq!(
                                text.contains(char::from(separator)),
                                bytes.contains(&separator),
                                "{charset:?} {bytes:?}"
                            );
                        }
                    }
                    None => assert!(
                        charset
                            .decode_lossy(&bytes)
                            .contains(char::REPLACEMENT_CHARACTER)
                    ),
                }
            }
        }
    }

    #[test]
    fn what_the_encoding_lacks_is_refused() {
        assert_eq!(Charset::Utf8.decode(b"\xd6\xd0\xce\xc4.txt"), None);
        assert_eq!(Charset::Gbk.decode(b"\xff.txt"), None);
        assert_eq!(Charset::Gbk.encode("😀.txt"), None);
        assert_eq!(Charset::ShiftJis.encode("们"), None);
    }
}
