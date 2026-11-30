//! The links ShellRS is opened with, the way bastion hosts open Xshell:
//! `ShellRS ssh://user@host:port`, or `ShellRS -url ssh://… -newtab 名称`,
//! or OSMS's `ShellRS -newtab 名称 C:\…\x.xsh` with a session file
//! (issue #3); and WinSCP: `ShellRS sftp://user@host:port`, or with
//! `/sessionname=名称` in front, or OSMS's `ShellRS /ini=… user@host:port
//! /rawsettings PasswordPlain=…` without the scheme.
//!
//! Only told apart from the `shellrs` command's arguments here; the link
//! itself is read by the app (`host::SshLink`), which says what is wrong
//! with it in a notification. Opened again, ShellRS hands the link to the
//! one already running, inside [`super::Request::Activate`].

use std::ffi::OsString;
use std::fmt;
use std::path::Path;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use serde::{Deserialize, Serialize};

use crate::host::{SessionFile, osms_password, standard_url};

/// A link to connect to, as the caller wrote it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenLink {
    /// May hold a password. Empty when the arguments named no link, so the
    /// app can say so: a second ShellRS on Windows has no console to.
    pub url: String,
    /// What to call the tab: Xshell's `-newtab`, WinSCP's `/sessionname`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
    /// The Xshell session file named in place of a link, as OSMS bastion
    /// hosts open Xshell (issue #3), read already; only without a link.
    /// A ShellRS from before session files says there is no address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionFile>,
}

impl fmt::Debug for OpenLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenLink")
            .field("url", &without_password(&self.url))
            .field("tab", &self.tab)
            .field("session", &self.session)
            .finish()
    }
}

/// `url` with its password replaced, for logs, read as the app reads it.
/// Never the text itself when it cannot be read: where the password ends is
/// unknown then.
fn without_password(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    match url::Url::parse(&standard_url(url)) {
        Ok(mut parsed) => {
            if parsed.password().is_some() {
                let _ = parsed.set_password(Some("***"));
            }
            parsed.to_string()
        }
        Err(_) => "<unreadable link>".into(),
    }
}

/// Xshell's options. `-newwin` asks for a window of its own, which means
/// nothing to ShellRS's one window.
const URL_OPTION: &str = "-url";
const TAB_OPTION: &str = "-newtab";
const WINDOW_OPTION: &str = "-newwin";

/// WinSCP's switches, written `/name[=value]` or `-name[=value]`:
/// `/sessionname=名称` names the tab, the others mean nothing to ShellRS
/// (`/newinstance` asks for a window of its own, `/ini=nul` not to read
/// WinSCP's settings, `/privatekey=` and `/hostkey=` are ShellRS's to
/// know).
const WINSCP_SWITCHES: &[&str] = &[
    SESSION_NAME,
    "newinstance",
    "privatekey",
    "hostkey",
    "passphrase",
    "rawsettings",
    "ini",
    "log",
    "timeout",
];
const SESSION_NAME: &str = "sessionname";
/// `/rawsettings`, followed by the site's settings as `name=value`
/// arguments, one of which may be its password: `PasswordPlain`.
const RAW_SETTINGS: &str = "rawsettings";
const PASSWORD_PLAIN: &str = "passwordplain";

/// The link `args` (without the program) open, or `None` when they are the
/// `shellrs` command's. Only the first argument decides, so `shellrs exec
/// web "curl http://x"` stays a command: a link launch starts with one of
/// Xshell's options, one of WinSCP's switches, the link itself or a
/// session file. A session file is read here, without a link.
pub fn link_arguments(args: &[OsString]) -> Option<OpenLink> {
    link_arguments_reading(args, SessionFile::read)
}

fn link_arguments_reading(
    args: &[OsString],
    read: impl FnOnce(&str) -> SessionFile,
) -> Option<OpenLink> {
    let args: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let first = args.first()?;
    if !is_option(first)
        && winscp_switch(first).is_none()
        && !looks_like_link(first)
        && !is_session_file(first)
    {
        return None;
    }
    let mut given = None;
    let mut bare = None;
    let mut session = None;
    let mut site = None;
    let mut plain_password = None;
    let mut raw_settings = false;
    let mut tab = None;
    let mut args = args.into_iter().peekable();
    while let Some(arg) = args.next() {
        let option = arg.to_lowercase();
        // `/rawsettings`'s `name=value`s run up to the next argument that
        // is something else.
        if raw_settings {
            if let Some((name, value)) = raw_setting(&arg) {
                if name.eq_ignore_ascii_case(PASSWORD_PLAIN) && !value.is_empty() {
                    plain_password = plain_password.or(Some(value.to_string()));
                }
                continue;
            }
            raw_settings = false;
        }
        if option == URL_OPTION {
            let url = args.next();
            given = given.or(url);
        } else if option == TAB_OPTION {
            // Its name, unless the next argument is something else.
            if args.peek().is_some_and(|next| {
                !next.starts_with('-') && !looks_like_link(next) && !is_session_file(next)
            }) {
                tab = tab_name(&args.next().unwrap_or_default()).or(tab);
            }
        } else if let Some((switch, value)) = winscp_switch(&arg) {
            if switch == SESSION_NAME {
                tab = value.and_then(tab_name).or(tab);
            }
            raw_settings = switch == RAW_SETTINGS;
        } else if option == WINDOW_OPTION || arg.starts_with('-') {
            // Ignored, like any option ShellRS does not know.
        } else if looks_like_link(&arg) {
            bare = bare.or(Some(arg));
        } else if is_session_file(&arg) {
            session = session.or(Some(arg));
        } else if site.is_none() && winscp_site(&arg).is_some() {
            site = Some(arg);
        }
    }
    let url = given
        .or(bare)
        .or_else(|| {
            let site = site?;
            winscp_site(&site)?.url(plain_password.as_deref())
        })
        .unwrap_or_default();
    let session = session.filter(|_| url.is_empty()).map(|path| read(&path));
    Some(OpenLink { url, tab, session })
}

fn is_option(arg: &str) -> bool {
    [URL_OPTION, TAB_OPTION, WINDOW_OPTION].contains(&arg.to_lowercase().as_str())
}

/// The name and value of one of WinSCP's switches, the name in lower case.
fn winscp_switch(arg: &str) -> Option<(String, Option<&str>)> {
    let switch = arg.strip_prefix(['/', '-'])?;
    let (name, value) = match switch.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (switch, None),
    };
    let name = name.to_lowercase();
    WINSCP_SWITCHES
        .contains(&name.as_str())
        .then_some((name, value))
}

/// A tab's name as given, without the spaces or quotes around it; `None`
/// when that leaves nothing.
fn tab_name(given: &str) -> Option<String> {
    let name = given.trim().trim_matches('"').trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// One of `/rawsettings`'s `name=value`s: a name of letters and digits.
fn raw_setting(arg: &str) -> Option<(&str, &str)> {
    let (name, value) = arg.split_once('=')?;
    (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric())).then_some((name, value))
}

/// A WinSCP site written without its scheme, `user[:password]@host[:port]`,
/// which WinSCP opens with SFTP: how OSMS bastion hosts open it. The user
/// name runs to the last `@`, and is taken as written, `#` and all.
struct WinscpSite<'a> {
    user: &'a str,
    password: Option<&'a str>,
    /// `host[:port]`, and any path after it.
    host: &'a str,
}

impl WinscpSite<'_> {
    /// The `sftp://` link it is, with the password `/rawsettings` gave when
    /// it has none of its own; `None` when that leaves nothing to log in
    /// as. OSMS gives `PasswordPlain` in Base64, as in its Xshell sessions:
    /// decoded when it decodes to text, else as it is, as WinSCP takes it.
    fn url(&self, plain_password: Option<&str>) -> Option<String> {
        let password = match (self.password, plain_password) {
            (Some(password), _) => Some(password.to_string()),
            (None, Some(plain)) => Some(
                osms_password(plain)
                    .map_or_else(|| plain.to_string(), |decoded| decoded.to_string()),
            ),
            (None, None) => None,
        };
        let user = utf8_percent_encode(self.user, NON_ALPHANUMERIC);
        Some(match password {
            Some(password) => format!(
                "sftp://{user}:{}@{}",
                utf8_percent_encode(&password, NON_ALPHANUMERIC),
                self.host
            ),
            None => format!("sftp://{user}@{}", self.host),
        })
    }
}

/// `arg` as a WinSCP site without its scheme; `None` for anything else, a
/// path or a link above all.
fn winscp_site(arg: &str) -> Option<WinscpSite<'_>> {
    if arg.starts_with(['/', '-']) || arg.contains(['\\', ' ', '\t']) || arg.contains("://") {
        return None;
    }
    let (user_info, host) = arg.rsplit_once('@')?;
    if user_info.is_empty() || !is_host(host) {
        return None;
    }
    let (user, password) = match user_info.split_once(':') {
        Some((user, password)) => (user, Some(password).filter(|password| !password.is_empty())),
        None => (user_info, None),
    };
    (!user.is_empty()).then_some(WinscpSite {
        user,
        password,
        host,
    })
}

/// `host[:port][/path]`: a name or an IPv4 address, or an IPv6 one in
/// brackets, and a port of digits.
fn is_host(text: &str) -> bool {
    let address = text.split('/').next().unwrap_or_default();
    let (name, port, ipv6) = match address.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((name, after)) => (name, after.strip_prefix(':').unwrap_or(after), true),
            None => return false,
        },
        None => match address.split_once(':') {
            Some((name, port)) => (name, port, false),
            None => (address, "", false),
        },
    };
    let name_ok = !name.is_empty()
        && name.chars().all(|c| {
            if ipv6 {
                c.is_ascii_hexdigit() || matches!(c, ':' | '.')
            } else {
                c.is_alphanumeric() || matches!(c, '.' | '-' | '_')
            }
        });
    name_ok && port.chars().all(|c| c.is_ascii_digit())
}

/// An Xshell session file, `名称.xsh`, by its extension in any case.
fn is_session_file(arg: &str) -> bool {
    !arg.starts_with('-')
        && !looks_like_link(arg)
        && Path::new(arg)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("xsh"))
}

/// `scheme://…`, whatever the scheme: the app says which ones it opens.
fn looks_like_link(arg: &str) -> bool {
    let Some((scheme, _)) = arg.split_once("://") else {
        return false;
    };
    let mut chars = scheme.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without a disk: a session file holds its own path.
    fn link(args: &[&str]) -> Option<OpenLink> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        link_arguments_reading(&args, session_file)
    }

    fn session_file(path: &str) -> SessionFile {
        SessionFile::from_read(path, Ok(path.into()))
    }

    fn open(url: &str, tab: Option<&str>) -> Option<OpenLink> {
        Some(OpenLink {
            url: url.into(),
            tab: tab.map(str::to_string),
            session: None,
        })
    }

    fn open_session(path: &str, tab: Option<&str>) -> Option<OpenLink> {
        Some(OpenLink {
            url: String::new(),
            tab: tab.map(str::to_string),
            session: Some(session_file(path)),
        })
    }

    #[test]
    fn a_link_on_its_own_opens() {
        let url = "ssh://b478e26f-811b-4a90-81c3-74929127898a@172.16.0.28:12024";
        assert_eq!(link(&[url]), open(url, None));
    }

    #[test]
    fn xshells_options_are_understood_in_any_case_and_order() {
        let url = "ssh://deploy:secret@10.0.0.9:2222";
        assert_eq!(
            link(&["-url", url, "-newtab", "生产库"]),
            open(url, Some("生产库"))
        );
        assert_eq!(
            link(&["-NewTab", " 生产库 ", "-newwin", "-URL", url]),
            open(url, Some("生产库"))
        );
        // `-newtab` without a name.
        assert_eq!(link(&["-newtab", url]), open(url, None));
        assert_eq!(link(&["-newwin", url, "-newtab"]), open(url, None));
        // `-url` wins over a bare link, and the first of each counts.
        assert_eq!(
            link(&["ssh://a@b", "-url", url, "-url", "ssh://c@d"]),
            open(url, None)
        );
        // Unknown options are passed over, their values with them unless
        // they look like a link.
        assert_eq!(link(&["-newwin", "-folder", "x", url]), open(url, None));
    }

    #[test]
    fn winscps_switches_are_understood_too() {
        // How JumpServer opens WinSCP: the link alone.
        let url = "sftp://b478e26f:secret@172.16.0.28:12024";
        assert_eq!(link(&[url]), open(url, None));
        assert_eq!(
            link(&["/sessionname=生产库", url]),
            open(url, Some("生产库"))
        );
        assert_eq!(
            link(&[
                "/newinstance",
                "/ini=nul",
                "-SessionName=\"文件 服务器\"",
                url
            ]),
            open(url, Some("文件 服务器"))
        );
        assert_eq!(
            link(&[
                "/rawsettings",
                "Compression=1",
                url,
                "/hostkey=ssh-ed25519 255 x"
            ]),
            open(url, None)
        );
        assert_eq!(link(&["/sessionname=生产库"]), open("", Some("生产库")));
    }

    #[test]
    fn an_xshell_session_file_opens_as_osms_names_it() {
        // How OSMSApploader 1.1.1 opens Xshell (issue #3).
        let path = r"C:\Temp\nsfocus\Sessions\test.xsh";
        assert_eq!(
            link(&["-newtab", "测试会话", path]),
            open_session(path, Some("测试会话"))
        );
        // On its own, in any case, and not taken for the tab's name.
        assert_eq!(link(&["/tmp/A.XSH"]), open_session("/tmp/A.XSH", None));
        assert_eq!(link(&["-newtab", path]), open_session(path, None));
        assert_eq!(
            link(&["-newwin", "a.xsh", "b.xsh", "-newtab", "名称"]),
            open_session("a.xsh", Some("名称"))
        );
        // A link wins, and the file is not read.
        let url = "ssh://root@10.0.0.9";
        let args: Vec<OsString> = ["-newtab", "名称", path, "-url", url]
            .iter()
            .map(OsString::from)
            .collect();
        assert_eq!(
            link_arguments_reading(&args, |_| panic!("read")),
            open(url, Some("名称"))
        );
    }

    #[test]
    fn osms_opens_winscp_with_a_site_without_its_scheme() {
        use base64::Engine as _;
        use base64::engine::general_purpose::STANDARD as BASE64;

        use crate::host::{LinkKind, SshLink};

        // As OSMSApploader opens WinSCP (made-up values): the user name
        // carries the bastion host's token after `#`, the password comes in
        // Base64 as a raw setting.
        let password = BASE64.encode("p@ss:w#rd 1");
        let plain = format!("PasswordPlain={password}");
        let opened = link(&[
            r"/ini=C:\Users\me\AppData\Local\Temp\nsfocus\SCPSessions\ops@10.0.0.5_~.ini",
            "/hostkey=*",
            "ops#4f2a9c@10.0.0.9:22",
            "/newinstance",
            "/rawsettings",
            &plain,
            "Utf=1",
        ])
        .unwrap();
        assert_eq!(
            (opened.tab.as_deref(), opened.session.is_none()),
            (None, true)
        );
        let site = SshLink::parse(&opened.url, None).unwrap();
        assert_eq!(site.kind, LinkKind::Sftp);
        assert_eq!(site.user, "ops#4f2a9c");
        assert_eq!((site.address.as_str(), site.port), ("10.0.0.9", 22));
        assert_eq!(
            site.password.as_deref().map(String::as_str),
            Some("p@ss:w#rd 1")
        );
        // Nor does the password show.
        assert!(!format!("{opened:?}").contains("p%40ss"));

        let password_of = |args: &[&str]| {
            let opened = link(args).unwrap();
            SshLink::parse(&opened.url, None)
                .unwrap()
                .password
                .map(|password| password.to_string())
        };
        // Not Base64 of text: as WinSCP takes it.
        assert_eq!(
            password_of(&[
                "/rawsettings",
                "PasswordPlain=plain-pass!",
                "ops@db.example"
            ]),
            Some("plain-pass!".into())
        );
        // The site's own comes first; the raw settings end at what is not
        // one, and a value of theirs is no site.
        assert_eq!(
            password_of(&["/rawsettings", "PasswordPlain=other", "ops:own@db.example"]),
            Some("own".into())
        );
        let site = SshLink::parse(
            &link(&[
                "/rawsettings",
                "Utf=1",
                "PasswordPlain=a@b.example",
                "ops@db.example",
            ])
            .unwrap()
            .url,
            None,
        )
        .unwrap();
        assert_eq!(site.address, "db.example");
        assert_eq!(
            site.password.as_deref().map(String::as_str),
            Some("a@b.example")
        );
        assert_eq!(
            link(&["/newinstance", "ops@[::1]:2222"]).unwrap().url,
            "sftp://ops@[::1]:2222"
        );
        assert_eq!(
            link(&["/newinstance", "ops@db.example/srv/"]).unwrap().url,
            "sftp://ops@db.example/srv/"
        );
        // A path or a file with an `@` in its name is no site.
        for arg in [
            r"C:\Temp\ops@10.0.0.5_~.ini",
            "ops@10.0.0.5_~.ini",
            "@db.example",
            "ops@",
            "ops@:22",
            "ops@db.example:ssh",
            "/tmp/ops@db.example",
        ] {
            assert_eq!(link(&["/newinstance", arg]).unwrap().url, "", "{arg}");
        }
    }

    #[test]
    fn options_without_a_link_still_open_so_the_app_can_say_why() {
        assert_eq!(link(&["-newtab", "生产库"]), open("", Some("生产库")));
        assert_eq!(link(&["-url"]), open("", None));
    }

    #[test]
    fn the_commands_arguments_are_left_to_the_command() {
        for args in [
            &[][..],
            &["list"],
            &["exec", "web", "curl http://example.com"],
            &["upload", "web", "./a", "/tmp/"],
            &["--help"],
            &["-h"],
            &["--version"],
            &["ssh-not-a-link"],
            &["://nothing-before"],
            &["/tmp/sessionname"],
            &["/usr/bin/sftp://x"],
            &["root@10.0.0.9"],
            &["upload", "web", "./a.xsh", "/tmp/"],
            &[".xsh"],
            &["-.xsh"],
        ] {
            assert_eq!(link(args), None, "{args:?}");
        }
    }

    #[test]
    fn debug_hides_the_password() {
        let shown = format!(
            "{:?}",
            OpenLink {
                url: "ssh://deploy:hunter2@10.0.0.9".into(),
                tab: None,
                session: None,
            }
        );
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(shown.contains("deploy"), "{shown}");
        let unreadable = format!(
            "{:?}",
            OpenLink {
                url: "ssh://deploy:hunter2@[bad".into(),
                tab: None,
                session: None,
            }
        );
        assert!(!unreadable.contains("hunter2"), "{unreadable}");
        // A user name past the first `/`, as Xshell reads it.
        let slashed = format!(
            "{:?}",
            OpenLink {
                url: "ssh://ops@corp/10.20.0.9/root:hunter2@bastion:8013".into(),
                tab: None,
                session: None,
            }
        );
        assert!(!slashed.contains("hunter2"), "{slashed}");
        assert!(slashed.contains("bastion:8013"), "{slashed}");
        // Nor the session file's.
        let session = format!(
            "{:?}",
            OpenLink {
                url: String::new(),
                tab: None,
                session: Some(SessionFile::from_read(
                    "test.xsh",
                    Ok(b"Password=aHVudGVyMg==".to_vec()),
                )),
            }
        );
        assert!(!session.contains("aHVudGVyMg"), "{session}");
        assert!(session.contains("test.xsh"), "{session}");
    }
}
