//! How a connection logs in to a host, with every secret named by where it
//! is kept rather than held. The app builds one from what it saved and
//! hands it to a worker, which never reads the app's own records.

use std::path::PathBuf;

use super::secret::SecretRef;

/// The private keys in `~/.ssh` a [`LoginMethod::NoPassword`] login tries,
/// in order: OpenSSH's defaults, less the ones it has dropped.
pub const DEFAULT_KEY_FILES: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

/// Which authentication methods a login tries. Each one starts by asking
/// the server to let the user in with nothing at all, which a server without
/// authentication grants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginMethod {
    /// A password, saved or asked for.
    Password,
    /// Whatever needs nothing typed: the SSH agent, then the default keys in
    /// `~/.ssh`. A server that wants a password is refused, not asked.
    NoPassword,
    /// One private key file.
    Key,
    /// Only the SSH agent's keys.
    Agent,
    /// Nothing but the server's own `none` method, which alone decides. A
    /// JumpServer connection token that named no value is tried this way,
    /// with the token in the user name; if the server wants anything else
    /// the login is refused, never answered with a key or a password.
    None,
}

/// Everything a login needs. Two equal values log in the same way, which is
/// how the app tells whether an edit has to reconnect a host: it holds
/// nothing that only changes what the user sees, such as a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostLogin {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub method: LoginMethod,
    /// The private key of [`LoginMethod::Key`], and `None` for every other
    /// method.
    pub key_path: Option<PathBuf>,
    /// The saved password the password step reads: the endpoint's own, or a
    /// password credential's. Every other login keeps the endpoint's for a
    /// server that asks for a password after the key.
    pub password: SecretRef,
    /// How the connection reaches the host.
    pub route: LoginRoute,
    /// The connection carries the terminal and nothing beside it: no
    /// channel of its own for the commands run beside the shell. A bastion
    /// host that opened ShellRS with a link serves one session per
    /// connection and ends it when another channel comes and goes, as
    /// Xshell and OpenSSH never make it do; and a host set to it (a switch
    /// or firewall that hangs or hangs up on another channel). A JumpServer
    /// route is the exception: koko serves an exec channel beside the shell
    /// (v3.10 and v5 alike), which is what
    /// [`Self::exec_beside_the_shell`] answers.
    pub shell_only: bool,
    /// The one-time codes the host fills in when the server asks for one.
    /// Boxed: few hosts have them, and logins are copied about.
    pub totp: Option<Box<TotpLogin>>,
    /// Also offer the server the old ciphers and key exchanges OpenSSH has
    /// dropped, last, for a server that has nothing newer (issue #4). One
    /// that has still agrees on a newer one ([`crate::algorithms`]).
    pub legacy_algorithms: bool,
}

/// A host that answers the server's one-time code questions itself, with
/// the current code of its saved secret (RFC 6238: six digits, every 30
/// seconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TotpLogin {
    /// What a question says when it asks for the code, matched without
    /// regard to case; `None` for the usual wordings
    /// ([`crate::totp::prompt_matches`]).
    pub prompt: Option<String>,
    /// Where the secret is saved.
    pub secret: SecretRef,
}

impl HostLogin {
    /// `user@host:port` reached directly by `method`, with the endpoint's
    /// own password.
    pub fn new(
        host: impl Into<String>,
        port: u16,
        user: impl Into<String>,
        method: LoginMethod,
    ) -> Self {
        let host = host.into();
        let user = user.into();
        Self {
            password: SecretRef::password(&user, &host, port),
            host,
            port,
            user,
            method,
            key_path: None,
            route: LoginRoute::Direct,
            shell_only: false,
            totp: None,
            legacy_algorithms: false,
        }
    }

    /// The same login, reaching the host by `route`.
    pub fn with_route(mut self, route: LoginRoute) -> Self {
        self.route = route;
        self
    }

    /// `user@host:port`, for messages and as the key of resumable transfers.
    pub fn endpoint(&self) -> String {
        format!("{}@{}:{}", self.user, self.host, self.port)
    }

    /// Whether the way there goes through a JumpServer bastion host.
    pub fn behind_jumpserver(&self) -> bool {
        matches!(self.route, LoginRoute::JumpServer(_))
    }

    /// Whether an exec channel may be opened beside the shell even when
    /// the terminal is shell-only. A JumpServer route may: koko serves one
    /// (v3.10 and v5 alike), both for the system probe and for the
    /// sidebar's tools (系统监控, 网络连接). Everywhere else a shell-only
    /// host may hang up on another channel, so it is given none.
    pub fn exec_beside_the_shell(&self) -> bool {
        !self.shell_only
            || matches!(
                self.route,
                LoginRoute::JumpServer(JumpServerAccess::Bastion(_))
            )
    }

    /// The same login, as an SFTP client's: its bastion route mints an
    /// `sftp` token rather than an `ssh` one. Every other login is itself,
    /// for an SFTP client asks for the same things a terminal does.
    pub fn as_sftp(&self) -> Self {
        let mut login = self.clone();
        if let LoginRoute::JumpServer(JumpServerAccess::Bastion(jump)) = &mut login.route {
            jump.as_mut().sftp = true;
        }
        login
    }
}

/// How a connection reaches a host, with every jump host's login looked up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LoginRoute {
    #[default]
    Direct,
    /// Through these hosts, in order. The first jump host may carry its own
    /// `Proxy` or `ProxyCommand` route; each later hop is reached through the
    /// one before it.
    Jump(Vec<JumpLogin>),
    Proxy(ProxyLogin),
    /// Through a `ProxyCommand`: an external process whose stdin and stdout
    /// carry the connection's bytes.
    ProxyCommand(ProxyCommandLogin),
    /// Through a JumpServer bastion host: the connection mints a
    /// short-lived connection token from the bastion's API, then logs in at
    /// the bastion's terminal port with it. The asset's own credentials
    /// never leave the bastion.
    JumpServer(JumpServerAccess),
}

/// The way through a JumpServer bastion: the bastion to mint tokens at, or
/// the news that the source naming it is gone, so the host fails to
/// connect saying so rather than quietly going direct to the asset.
/// Boxed: the login is large, and most routes are not one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JumpServerAccess {
    Bastion(Box<JumpServerLogin>),
    /// The source the host names has been deleted.
    SourceGone,
}

/// The JumpServer bastion host a connection mints its token at: the
/// server, the organization, and what to authenticate the API with. The
/// asset and account name the session the token opens; `host` and
/// [`Self::terminal_port`] are where the SSH client dials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JumpServerLogin {
    /// The bastion's API address, as the source saved it, such as
    /// `https://jms.example.com`.
    pub base_url: String,
    /// The host the SSH connection dials: the base URL's own host name.
    pub host: String,
    /// The bastion's terminal port (koko), 2222 as JumpServer sets it up.
    pub terminal_port: u16,
    /// The organization the asset and account live in, or `None` for the
    /// account's own default.
    pub org: Option<String>,
    /// The asset to enter, by its id at the bastion, a UUID.
    pub asset: String,
    /// The account to enter with, by the name a connection token takes:
    /// its id on JumpServer 5, its username on 3; the bastion's `@USER`
    /// uses the user's own credential.
    pub account: String,
    /// Whether the session is an SFTP client's (a `sftp` protocol token),
    /// rather than a terminal's `ssh` one.
    pub sftp: bool,
    /// How the client authenticates to the bastion's API.
    pub auth: JumpServerAuth,
    /// Where the bastion's secret is kept: the password's, or the AccessKey
    /// secret's.
    pub secret: SecretRef,
}

/// How a JumpServer source authenticates its API calls. The secret itself
/// stays in the keychain, named by [`JumpServerLogin::secret`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JumpServerAuth {
    /// The user's password, exchanged for a Bearer token. An account that
    /// wants a one-time code cannot work this way.
    Password { username: String },
    /// An AccessKey from the user's profile page; every request is signed.
    AccessKey { id: String },
}

impl LoginRoute {
    /// The proxy's password entry, for a route through a proxy that has one.
    pub fn proxy_password(&self) -> Option<SecretRef> {
        match self {
            LoginRoute::Proxy(proxy) => proxy.password(),
            _ => None,
        }
    }
}

/// One jump host on the way to a host.
#[derive(Clone, Debug)]
pub enum JumpLogin {
    Host {
        /// What the user calls it, for the questions and errors of its hop.
        name: String,
        /// How it logs in, directly from the hop before it.
        login: Box<HostLogin>,
    },
    /// A jump host that has been deleted: the route cannot be taken.
    Deleted,
}

/// Equal when they log in the same way: renaming a jump host does not make
/// the hosts behind it reconnect.
impl PartialEq for JumpLogin {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (JumpLogin::Host { login: mine, .. }, JumpLogin::Host { login: theirs, .. }) => {
                mine == theirs
            }
            (JumpLogin::Deleted, JumpLogin::Deleted) => true,
            _ => false,
        }
    }
}

impl Eq for JumpLogin {}

/// The kind of proxy a host connects through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProxyKind {
    /// An HTTP proxy, which the connection asks to `CONNECT` to the host.
    #[default]
    Http,
    Socks5,
}

impl ProxyKind {
    /// Every kind, in the order a form lists them.
    pub const ALL: [ProxyKind; 2] = [ProxyKind::Http, ProxyKind::Socks5];

    /// The stored spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            ProxyKind::Http => "http",
            ProxyKind::Socks5 => "socks5",
        }
    }

    pub fn from_stored(value: &str) -> Option<Self> {
        match value {
            "http" => Some(ProxyKind::Http),
            "socks5" => Some(ProxyKind::Socks5),
            _ => None,
        }
    }
}

/// The proxy a connection goes through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyLogin {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
}

/// A host reached through an external command whose stdin and stdout carry
/// the SSH bytes, OpenSSH's `ProxyCommand`: `ncat`, `cloudflared access
/// ssh`, `tailcat ssh`, and so on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyCommandLogin {
    /// The command line as the user wrote it, with `%h`, `%p` and `%r` to
    /// be expanded for the host being reached.
    pub command: String,
}

impl ProxyLogin {
    /// Where the proxy's password is kept: only a proxy with a user name
    /// has one.
    pub fn password(&self) -> Option<SecretRef> {
        self.user
            .as_ref()
            .map(|user| SecretRef::proxy(user, &self.host, self.port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_reads_its_endpoints_password() {
        let login = HostLogin::new("10.0.0.1", 22, "root", LoginMethod::Password);
        assert_eq!(login.password, SecretRef::password("root", "10.0.0.1", 22));
        assert_eq!(login.endpoint(), "root@10.0.0.1:22");
        assert_eq!(login.route, LoginRoute::Direct);
        assert!(!login.shell_only);
    }

    #[test]
    fn a_shell_only_bastion_route_still_opens_an_exec_channel() {
        let bastion = JumpServerLogin {
            base_url: "https://jms.example.com".into(),
            host: "jms.example.com".into(),
            terminal_port: 2222,
            org: None,
            asset: "asset-1".into(),
            account: "root".into(),
            sftp: false,
            auth: JumpServerAuth::Password {
                username: "ops".into(),
            },
            secret: SecretRef::jumpserver("source-1"),
        };
        let mut login = HostLogin::new("10.0.0.9", 22, "root", LoginMethod::NoPassword).with_route(
            LoginRoute::JumpServer(JumpServerAccess::Bastion(Box::new(bastion))),
        );
        assert!(
            login.exec_beside_the_shell(),
            "a bastion route opens a channel beside its shell"
        );
        login.shell_only = true;
        assert!(
            login.exec_beside_the_shell(),
            "koko serves an exec channel beside the shell"
        );
        // Every other shell-only host hangs up on another channel.
        login.route = LoginRoute::Direct;
        assert!(!login.exec_beside_the_shell());
        login.shell_only = false;
        assert!(login.exec_beside_the_shell());
    }

    #[test]
    fn a_jump_hosts_name_is_not_part_of_the_login() {
        let hop = |name: &str, host: &str| JumpLogin::Host {
            name: name.into(),
            login: Box::new(HostLogin::new(host, 22, "root", LoginMethod::Password)),
        };
        assert_eq!(hop("one", "10.0.0.1"), hop("other", "10.0.0.1"));
        assert_ne!(hop("one", "10.0.0.1"), hop("one", "10.0.0.2"));
        assert_ne!(hop("one", "10.0.0.1"), JumpLogin::Deleted);
        assert_eq!(JumpLogin::Deleted, JumpLogin::Deleted);
    }

    #[test]
    fn only_a_proxy_with_a_user_has_a_password() {
        let proxy = |user: Option<&str>| ProxyLogin {
            kind: ProxyKind::Socks5,
            host: "127.0.0.1".into(),
            port: 7890,
            user: user.map(Into::into),
        };
        assert_eq!(proxy(None).password(), None);
        assert_eq!(
            LoginRoute::Proxy(proxy(Some("me"))).proxy_password(),
            Some(SecretRef::proxy("me", "127.0.0.1", 7890))
        );
        assert_eq!(LoginRoute::Direct.proxy_password(), None);
    }

    #[test]
    fn proxy_kinds_keep_their_stored_spelling() {
        for kind in ProxyKind::ALL {
            assert_eq!(ProxyKind::from_stored(kind.as_str()), Some(kind));
        }
        assert_eq!(ProxyKind::Socks5.as_str(), "socks5");
        assert_eq!(ProxyKind::from_stored("ftp"), None);
    }
}
