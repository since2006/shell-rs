//! Xshell's session files (`.xsh`): how OSMS bastion hosts open Xshell,
//! `-newtab 名称 C:\…\Sessions\x.xsh` (issue #3), and so ShellRS, which
//! connects to the host in it as an 外部连接, the way it does to an
//! `ssh://` link. Only what the connection needs is read: the protocol,
//! address, port, user name and password. The rest of the session
//! (terminal, colors, tunnels) is left to ShellRS's settings.

use std::fmt;
use std::io::{self, Read as _};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use encoding_rs::{Encoding, GB18030, UTF_8, UTF_16BE, UTF_16LE};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::ssh_link::{SSH_PORT, tab_or_address};
use super::{LinkKind, SshLink};
use crate::i18n::t;

/// The most of a session file read: a real one is a few kilobytes.
const READ_LIMIT: u64 = 1024 * 1024;

/// The sections the connection is in.
const CONNECTION: &str = "CONNECTION";
const AUTHENTICATION: &str = "CONNECTION:AUTHENTICATION";

/// A session file named on the command line. The ShellRS the bastion host
/// opened reads it: a path relative to the folder it was opened in means
/// nothing to the ShellRS already running, which it hands the file to,
/// and the bastion host may delete the file once ShellRS is up.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionFile {
    /// As the caller wrote it, to say which file is wrong.
    pub path: String,
    /// What it holds, a password perhaps, or why it could not be read.
    text: Result<String, Unreadable>,
}

/// Why a session file could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Unreadable {
    Missing,
    /// The system's words for it.
    Failed(String),
}

impl SessionFile {
    /// Read the file at `path`. Blocking, but a session file is small.
    pub fn read(path: &str) -> Self {
        Self::from_read(path, read_capped(path))
    }

    /// The file at `path`, as reading it went.
    pub fn from_read(path: &str, read: io::Result<Vec<u8>>) -> Self {
        let text = match read {
            Ok(bytes) => Ok(decode(&bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(Unreadable::Missing),
            Err(error) => Err(Unreadable::Failed(error.to_string())),
        };
        Self {
            path: path.to_string(),
            text,
        }
    }
}

impl fmt::Debug for SessionFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionFile")
            .field("path", &self.path)
            .field("bytes", &self.text.as_ref().map(String::len))
            .finish()
    }
}

fn read_capped(path: &str) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(READ_LIMIT)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The text of a session file: UTF-16, as Xshell writes them, or UTF-8,
/// with or without a byte order mark; or else the ANSI code page of a
/// Chinese Windows, which OSMS may write in.
pub(crate) fn decode(bytes: &[u8]) -> String {
    let (encoding, mark) = Encoding::for_bom(bytes).unwrap_or_else(|| match bytes {
        // UTF-16 without the mark: the `[` the file starts with, and a
        // zero byte beside it.
        [first, 0, ..] if *first != 0 => (UTF_16LE, 0),
        [0, second, ..] if *second != 0 => (UTF_16BE, 0),
        _ if std::str::from_utf8(bytes).is_ok() => (UTF_8, 0),
        _ => (GB18030, 0),
    });
    encoding
        .decode_without_bom_handling(&bytes[mark..])
        .0
        .into_owned()
}

impl SshLink {
    /// Read `session`, named `tab` when the caller gave a name, as an
    /// `ssh://` link: the user name and password are taken whole, `#` and
    /// all. The error says what is wrong and names the file, never the
    /// password.
    pub fn from_session_file(session: &SessionFile, tab: Option<&str>) -> Result<Self, String> {
        let path = session.path.as_str();
        let text = match &session.text {
            Ok(text) => text,
            Err(Unreadable::Missing) => {
                return Err(t!("host.session_file.missing", path = path).to_string());
            }
            Err(Unreadable::Failed(error)) => {
                return Err(
                    t!("host.session_file.unreadable", path = path, error = error).to_string(),
                );
            }
        };
        let field = |section, key| value(text, section, key).filter(|value| !value.is_empty());
        if let Some(protocol) = field(CONNECTION, "Protocol")
            && !protocol.eq_ignore_ascii_case("SSH")
        {
            return Err(t!(
                "host.session_file.unsupported_protocol",
                path = path,
                protocol = protocol
            )
            .to_string());
        }
        let address = field(CONNECTION, "Host")
            .map(|host| {
                host.strip_prefix('[')
                    .and_then(|host| host.strip_suffix(']'))
                    .unwrap_or(host)
            })
            .filter(|address| !address.is_empty())
            .ok_or_else(|| t!("host.session_file.no_address", path = path).to_string())?
            .to_string();
        let port = match field(CONNECTION, "Port") {
            None => SSH_PORT,
            Some(port) => port
                .parse()
                .ok()
                .filter(|port| *port != 0)
                .ok_or_else(|| t!("host.session_file.invalid_port", path = path).to_string())?,
        };
        let user = field(AUTHENTICATION, "UserName")
            .ok_or_else(|| t!("host.session_file.no_user", path = path).to_string())?
            .to_string();
        let password = field(AUTHENTICATION, "Password").and_then(osms_password);
        Ok(Self {
            kind: LinkKind::Ssh,
            name: tab_or_address(tab, &address),
            address,
            port,
            user,
            password,
        })
    }
}

/// The first `key` in `[section]`, as Windows reads an INI file: names in
/// any case, the value up to the line's end, `=` and `#` included.
pub(crate) fn value<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            inside = name.trim().eq_ignore_ascii_case(section);
        } else if inside
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case(key)
        {
            return Some(value.trim());
        }
    }
    None
}

/// The password OSMS writes into a session: the text in Base64 (issue #3),
/// as it also passes WinSCP's `PasswordPlain`. Xshell's own sessions keep
/// theirs encrypted for the Windows account that saved them, which decodes
/// to bytes that are no text: `None`, asked for at login instead, as when a
/// link has none.
pub fn osms_password(value: &str) -> Option<Zeroizing<String>> {
    let bytes = Zeroizing::new(BASE64.decode(value).ok()?);
    let text = std::str::from_utf8(&bytes).ok()?;
    (!text.is_empty() && !text.chars().any(char::is_control))
        .then(|| Zeroizing::new(text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The session OSMSApploader 1.1.1 writes, from issue #3.
    const OSMS: &str = "[CONNECTION]\r\n\
        Port=50022\r\n\
        Protocol=SSH\r\n\
        Host=example.invalid\r\n\
        [TERMINAL]\r\n\
        CodePage=65001\r\n\
        Type=xterm\r\n\
        CJKAmbiAsWide=1\r\n\
        [CONNECTION:AUTHENTICATION]\r\n\
        Password=dGVzdC1wYXNzd29yZA==\r\n\
        Method=2\r\n\
        UserName=test-user#test-verification\r\n";

    fn session(text: &str) -> SessionFile {
        SessionFile::from_read(r"C:\Temp\nsfocus\Sessions\test.xsh", Ok(text.into()))
    }

    fn password(link: &SshLink) -> Option<&str> {
        link.password.as_deref().map(String::as_str)
    }

    #[test]
    fn an_osms_session_connects_with_its_user_and_password_whole() {
        let link = SshLink::from_session_file(&session(OSMS), Some("测试会话")).unwrap();
        assert_eq!(link.kind, LinkKind::Ssh);
        assert_eq!(link.name, "测试会话");
        assert_eq!(
            (link.address.as_str(), link.port),
            ("example.invalid", 50022)
        );
        assert_eq!(link.user, "test-user#test-verification");
        assert_eq!(password(&link), Some("test-password"));
        // Without a tab name, the address.
        let link = SshLink::from_session_file(&session(OSMS), None).unwrap();
        assert_eq!(link.name, "example.invalid");
    }

    #[test]
    fn a_password_with_what_a_link_would_escape_comes_through() {
        let text = OSMS.replace(
            "dGVzdC1wYXNzd29yZA==",
            &BASE64.encode("p@ss:w/o?r#d%41 密码"),
        );
        let link = SshLink::from_session_file(&session(&text), None).unwrap();
        assert_eq!(password(&link), Some("p@ss:w/o?r#d%41 密码"));
    }

    #[test]
    fn xshells_own_encrypted_password_is_asked_for_instead() {
        // Like Xshell 7's: RC4 for the Windows account, and a checksum.
        let bytes: Vec<u8> = (0..48u8).map(|i| i.wrapping_mul(149) ^ 0x9b).collect();
        assert!(std::str::from_utf8(&bytes).is_err());
        let encrypted = BASE64.encode(&bytes);
        for password_value in [encrypted.as_str(), "not base64!", "", "AA=="] {
            let text = OSMS.replace("dGVzdC1wYXNzd29yZA==", password_value);
            let link = SshLink::from_session_file(&session(&text), None).unwrap();
            assert_eq!(password(&link), None, "{password_value:?}");
        }
        let text = OSMS.replace("Password=dGVzdC1wYXNzd29yZA==\r\n", "");
        let link = SshLink::from_session_file(&session(&text), None).unwrap();
        assert_eq!(password(&link), None);
    }

    #[test]
    fn the_file_is_read_in_the_encodings_xshell_and_osms_write() {
        let expected = |text: String| {
            let link = SshLink::from_session_file(&session(&text), None).unwrap();
            assert_eq!(link.user, "test-user#test-verification");
            assert_eq!(password(&link), Some("test-password"));
        };
        let utf16 = |little: bool, mark: bool| {
            let mut bytes: Vec<u8> = Vec::new();
            let units = mark
                .then_some(0xfeff)
                .into_iter()
                .chain(OSMS.encode_utf16());
            for unit in units {
                let pair = if little {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                };
                bytes.extend(pair);
            }
            decode(&bytes)
        };
        expected(utf16(true, true));
        expected(utf16(false, true));
        expected(utf16(true, false));
        expected(utf16(false, false));
        expected(decode(&[b"\xef\xbb\xbf", OSMS.as_bytes()].concat()));
        // GBK, in a user name that is not ASCII.
        let chinese = OSMS.replace("test-user", "运维");
        let (gbk, _, _) = GB18030.encode(&chinese);
        let text = decode(&gbk);
        assert_eq!(
            SshLink::from_session_file(&session(&text), None)
                .unwrap()
                .user,
            "运维#test-verification"
        );
    }

    #[test]
    fn keys_are_read_in_their_own_section_in_any_case() {
        let text = "[CONNECTION:PROXY]\nHost=proxy.example\nPort=1080\n\
            [connection]\n host = 10.0.0.9 \nPORT=2222\n\
            [Connection:Authentication]\nusername=root\nPassword=\n\
            [CONNECTION]\nHost=later.example\n";
        let link = SshLink::from_session_file(&session(text), None).unwrap();
        assert_eq!((link.address.as_str(), link.port), ("10.0.0.9", 2222));
        assert_eq!(link.user, "root");
        assert_eq!(password(&link), None);
        // The port is SSH's when not given, the protocol SSH, and an IPv6
        // address loses its brackets.
        let text = "[CONNECTION]\nHost=[::1]\n[CONNECTION:AUTHENTICATION]\nUserName=root\n";
        let link = SshLink::from_session_file(&session(text), None).unwrap();
        assert_eq!((link.address.as_str(), link.port), ("::1", 22));
    }

    #[test]
    fn what_is_wrong_is_said_naming_the_file_and_not_the_password() {
        let without = |line: &str| OSMS.replace(line, "");
        for (text, expected) in [
            (OSMS.replace("Protocol=SSH", "Protocol=TELNET"), "TELNET"),
            (without("Host=example.invalid\r\n"), "没有地址"),
            (OSMS.replace("Host=example.invalid", "Host=[]"), "没有地址"),
            (OSMS.replace("Port=50022", "Port=0"), "端口无效"),
            (OSMS.replace("Port=50022", "Port=65536"), "端口无效"),
            (OSMS.replace("Port=50022", "Port=ssh"), "端口无效"),
            (
                without("UserName=test-user#test-verification\r\n"),
                "没有用户名",
            ),
            (String::new(), "没有地址"),
        ] {
            let error = SshLink::from_session_file(&session(&text), None).unwrap_err();
            assert!(error.contains(expected), "{error}");
            assert!(error.contains("test.xsh"), "{error}");
            assert!(!error.contains("test-password"), "{error}");
        }
        let missing = SessionFile::from_read("gone.xsh", Err(io::ErrorKind::NotFound.into()));
        let error = SshLink::from_session_file(&missing, None).unwrap_err();
        assert!(
            error.contains("找不到") && error.contains("gone.xsh"),
            "{error}"
        );
        let denied = SessionFile::from_read(
            "locked.xsh",
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "access denied",
            )),
        );
        let error = SshLink::from_session_file(&denied, None).unwrap_err();
        assert!(
            error.contains("locked.xsh") && error.contains("access denied"),
            "{error}"
        );
    }

    #[test]
    fn a_file_is_read_from_disk_with_its_path_kept() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("test.xsh");
        std::fs::write(&path, OSMS).unwrap();
        let path = path.to_str().unwrap();
        let read = SessionFile::read(path);
        assert_eq!(read.path, path);
        assert_eq!(read.text, Ok(OSMS.to_string()));
        let gone = folder.path().join("gone.xsh");
        assert_eq!(
            SessionFile::read(gone.to_str().unwrap()).text,
            Err(Unreadable::Missing)
        );
    }

    #[test]
    fn debug_never_shows_what_the_file_holds() {
        let shown = format!("{:?}", session(OSMS));
        assert!(!shown.contains("dGVzdC1wYXNzd29yZA"), "{shown}");
        assert!(shown.contains("test.xsh"), "{shown}");
        // It reaches the ShellRS already running as it was read.
        let wire = serde_json::to_string(&session(OSMS)).unwrap();
        assert_eq!(
            serde_json::from_str::<SessionFile>(&wire).unwrap(),
            session(OSMS)
        );
    }
}
