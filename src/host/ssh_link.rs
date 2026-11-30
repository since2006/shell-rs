//! `ssh://user[:password]@host[:port]`: how a bastion host opens Xshell, and
//! so ShellRS, on a host the user has not saved; `sftp://…` the same way is
//! how it opens WinSCP. ShellRS connects to it as an 外部连接: not saved,
//! gone with its tabs, a terminal or an SFTP tab alone.

use std::borrow::Cow;
use std::fmt;

use percent_encoding::{AsciiSet, percent_decode_str, utf8_percent_encode};
use url::{Host as UrlHost, ParseError, Url};
use zeroize::Zeroizing;

use super::{AuthKind, HostDraft};
use crate::i18n::t;

/// The port when the link names none.
pub(super) const SSH_PORT: u16 = 22;

/// What a link opens, by its scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// `ssh://`, as for Xshell: a terminal.
    Ssh,
    /// `sftp://`, as for WinSCP: an SFTP tab.
    Sftp,
}

/// What a link says to connect to.
pub struct SshLink {
    pub kind: LinkKind,
    /// The tab's name: what the bastion host called it (Xshell's
    /// `-newtab`), or else the address.
    pub name: String,
    /// Without brackets, for an IPv6 address.
    pub address: String,
    pub port: u16,
    pub user: String,
    /// Kept in memory only, never in the keychain or the database.
    pub password: Option<Zeroizing<String>>,
}

impl SshLink {
    /// Read `link`, named `tab` when the caller gave a name. The error says
    /// what is wrong without repeating the link, which may hold a password.
    pub fn parse(link: &str, tab: Option<&str>) -> Result<Self, String> {
        let link = link.trim();
        if link.is_empty() {
            return Err(t!("host.link.missing").to_string());
        }
        let malformed = || t!("host.link.malformed").to_string();
        // Without `://`, `user:password@host` would read as the scheme
        // `user`, and the error would show it.
        if !link.contains("://") {
            return Err(malformed());
        }
        let url = Url::parse(&standard_url(link)).map_err(|error| match error {
            ParseError::InvalidPort => t!("host.link.invalid_port").to_string(),
            ParseError::EmptyHost => t!("host.link.no_address").to_string(),
            _ => malformed(),
        })?;
        let kind = match url.scheme() {
            "ssh" => LinkKind::Ssh,
            "sftp" => LinkKind::Sftp,
            scheme => {
                return Err(t!("host.link.unsupported_scheme", scheme = scheme).to_string());
            }
        };
        // `ssh` is not one of the schemes the URL standard knows, so an IPv4
        // address and a domain both come back as an opaque domain, which is
        // percent-encoded when it is not ASCII.
        let address = match url.host() {
            Some(UrlHost::Domain(domain)) => decode(domain)?,
            Some(UrlHost::Ipv4(address)) => address.to_string(),
            Some(UrlHost::Ipv6(address)) => address.to_string(),
            None => String::new(),
        };
        if address.is_empty() {
            return Err(t!("host.link.no_address").to_string());
        }
        let port = match url.port() {
            Some(0) => return Err(t!("host.link.invalid_port").to_string()),
            Some(port) => port,
            None => SSH_PORT,
        };
        let user = decode(url.username())?;
        if user.is_empty() {
            return Err(t!("host.link.no_user", scheme = url.scheme()).to_string());
        }
        let password = match url.password() {
            Some(password) => Some(Zeroizing::new(decode(password)?)),
            None => None,
        }
        .filter(|password| !password.is_empty());
        Ok(Self {
            kind,
            name: tab_or_address(tab, &address),
            address,
            port,
            user,
            password,
        })
    }

    /// The host to connect to. It logs in by password: the link's, or else
    /// asked for when the server wants one.
    pub fn draft(&self) -> HostDraft {
        HostDraft::new(
            self.name.clone(),
            self.address.clone(),
            self.port,
            self.user.clone(),
            AuthKind::Password,
            None,
        )
    }
}

impl fmt::Debug for SshLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshLink")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("address", &self.address)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .finish()
    }
}

/// The name of a tab the caller called `tab`, without the spaces around
/// it, or else `address`.
pub(super) fn tab_or_address(tab: Option<&str>, address: &str) -> String {
    tab.map(str::trim)
        .filter(|tab| !tab.is_empty())
        .unwrap_or(address)
        .to_string()
}

/// What ends the user name and password for the URL standard.
const USER_INFO_ENDS: &AsciiSet = &AsciiSet::EMPTY.add(b'/').add(b'?').add(b'#');

/// `link` with the user name and password Xshell reads in an `ssh://` link
/// encoded so the URL standard reads them too. Xshell takes them up to the
/// last `@`, past any `/`: bastion hosts put the account and the target
/// into the user name
/// (`ssh://ops@corp.example/10.20.0.9/root/client:secret@bastion:8013`,
/// issue #32). A `?` or `#` there, as passwords hold, stays in them alike.
/// The standard ends them at the first of those, and WinSCP at the first
/// `/`, so an `sftp://` link is left as it is: an `@` in its path stays in
/// the path.
pub fn standard_url(link: &str) -> Cow<'_, str> {
    let Some((scheme, rest)) = link.split_once("://") else {
        return Cow::Borrowed(link);
    };
    let Some(at) = rest.rfind('@') else {
        return Cow::Borrowed(link);
    };
    let user_info = &rest[..at];
    if !scheme.eq_ignore_ascii_case("ssh") || !user_info.contains(['/', '?', '#']) {
        return Cow::Borrowed(link);
    }
    let user_info = utf8_percent_encode(user_info, USER_INFO_ENDS);
    Cow::Owned(format!("{scheme}://{user_info}{}", &rest[at..]))
}

/// The text a link percent-encodes: `p%40ss` is `p@ss`.
fn decode(text: &str) -> Result<String, String> {
    percent_decode_str(text)
        .decode_utf8()
        .map(|text| text.into_owned())
        .map_err(|_| t!("host.link.unreadable").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(link: &str) -> SshLink {
        SshLink::parse(link, None).unwrap()
    }

    #[test]
    fn a_bastion_token_logs_in_as_the_user() {
        let link = parse("ssh://b478e26f-811b-4a90-81c3-74929127898a@172.16.0.28:12024");
        assert_eq!(link.user, "b478e26f-811b-4a90-81c3-74929127898a");
        assert_eq!(link.address, "172.16.0.28");
        assert_eq!(link.port, 12024);
        assert!(link.password.is_none());
        assert_eq!(link.name, "172.16.0.28");
        assert_eq!(link.kind, LinkKind::Ssh);

        let draft = link.draft();
        assert_eq!(draft.address.as_ref(), "172.16.0.28");
        assert_eq!(draft.user.as_ref(), "b478e26f-811b-4a90-81c3-74929127898a");
        assert_eq!(draft.port, 12024);
        assert_eq!(draft.auth, AuthKind::Password);
        assert_eq!(draft.group, None);
    }

    #[test]
    fn the_tab_name_and_an_encoded_password_come_through() {
        let link = SshLink::parse(
            "SSH://deploy:p%40ss%3Aword@db.example.com",
            Some(" 生产库 "),
        )
        .unwrap();
        assert_eq!(link.name, "生产库");
        assert_eq!(link.user, "deploy");
        assert_eq!(link.address, "db.example.com");
        assert_eq!(link.port, 22);
        assert_eq!(
            link.password.as_deref().map(String::as_str),
            Some("p@ss:word")
        );
        // An empty password is none.
        assert!(parse("ssh://deploy:@db.example.com").password.is_none());
        // An empty tab name is no name.
        assert_eq!(
            SshLink::parse("ssh://deploy@db", Some("  ")).unwrap().name,
            "db"
        );
    }

    #[test]
    fn an_sftp_link_is_read_alike_and_opens_sftp() {
        // How JumpServer opens WinSCP.
        let link = parse("sftp://b478e26f:p%40ss@172.16.0.28:12024");
        assert_eq!(link.kind, LinkKind::Sftp);
        assert_eq!(link.user, "b478e26f");
        assert_eq!(link.address, "172.16.0.28");
        assert_eq!(link.port, 12024);
        assert_eq!(link.password.as_deref().map(String::as_str), Some("p@ss"));
        assert_eq!(link.draft().auth, AuthKind::Password);
        // The port is SSH's when not given, and a path is passed over.
        let link = parse("SFTP://root@files.example/srv/data/");
        assert_eq!(link.kind, LinkKind::Sftp);
        assert_eq!((link.address.as_str(), link.port), ("files.example", 22));
    }

    #[test]
    fn the_user_ends_at_the_last_at_sign() {
        // How JumpServer names the account and the asset in one user name.
        let link = parse("ssh://admin@root@10.1.1.1@jms.example.com:2222");
        assert_eq!(link.user, "admin@root@10.1.1.1");
        assert_eq!(link.address, "jms.example.com");
        assert_eq!(link.port, 2222);
    }

    #[test]
    fn an_ssh_user_name_and_password_run_to_the_last_at_sign_as_in_xshell() {
        // A bastion host naming its account, the target and the target's
        // account in one user name (issue #32).
        let link = parse("ssh://ops@corp.example/10.20.0.9/root/client:pa55@bastion.example:8013");
        assert_eq!(link.user, "ops@corp.example/10.20.0.9/root/client");
        assert_eq!(link.password.as_deref().map(String::as_str), Some("pa55"));
        assert_eq!(link.address, "bastion.example");
        assert_eq!(link.port, 8013);
        assert_eq!(link.name, "bastion.example");
        assert_eq!(link.draft().user.as_ref(), link.user);
        // Without a password, and with what the URL standard would end the
        // password at.
        let link = parse("ssh://ops@corp.example/10.20.0.9/root@[::1]:2200");
        assert_eq!(link.user, "ops@corp.example/10.20.0.9/root");
        assert_eq!((link.address.as_str(), link.port), ("::1", 2200));
        let link = parse("SSH://root:p/a?s#s%40@db.example");
        assert_eq!(link.user, "root");
        assert_eq!(
            link.password.as_deref().map(String::as_str),
            Some("p/a?s#s@")
        );
        assert_eq!((link.address.as_str(), link.port), ("db.example", 22));
    }

    #[test]
    fn an_sftp_link_ends_the_user_name_at_the_first_slash_as_in_winscp() {
        let link = parse("sftp://root@files.example:2222/home/ops@corp/");
        assert_eq!(link.user, "root");
        assert_eq!((link.address.as_str(), link.port), ("files.example", 2222));
    }

    #[test]
    fn an_ipv6_address_loses_its_brackets() {
        let link = parse("ssh://root@[::1]:2200/");
        assert_eq!(link.address, "::1");
        assert_eq!(link.port, 2200);
        assert_eq!(link.name, "::1");
    }

    #[test]
    fn a_non_ascii_domain_is_decoded() {
        assert_eq!(parse("ssh://root@测试.example").address, "测试.example");
    }

    #[test]
    fn what_is_wrong_is_said_without_repeating_the_link() {
        for (link, expected) in [
            ("", "没有要连接的地址"),
            ("   ", "没有要连接的地址"),
            ("scp://root:secret@h", "只支持 ssh:// 和 sftp://"),
            ("ftp://root:secret@h", "只支持 ssh:// 和 sftp://"),
            ("ssh://h:22", "没有用户名"),
            ("sftp://h:22", "应为 sftp://用户@地址"),
            ("ssh://:secret@h", "没有用户名"),
            ("ssh://root:secret@", "没有地址"),
            ("ssh://root:secret@h:0", "端口无效"),
            ("ssh://root:secret@h:65536", "端口无效"),
            ("ssh://root:secret@h:port", "端口无效"),
            ("root:secret@h", "格式不对"),
        ] {
            let error = SshLink::parse(link, None).unwrap_err();
            assert!(error.contains(expected), "{link:?}: {error}");
            assert!(!error.contains("secret"), "{link:?}: {error}");
        }
    }

    #[test]
    fn debug_never_shows_the_password() {
        let link = parse("ssh://root:hunter2@h");
        let shown = format!("{link:?}");
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(shown.contains("***"), "{shown}");
    }
}
