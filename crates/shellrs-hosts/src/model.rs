use gpui_shared_string::SharedString;
use rand::{Rng as _, distr::Alphanumeric};

use crate::secrets::SecretRef;

use super::{CredentialId, Protocol, ProtocolKind, SerialSettings, TelnetSettings};

/// Stable identity of a host. Never reused within a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HostId(pub u64);

/// The identity a host shows outside the app, such as
/// `Jwg5rHvXCxw89paM`: what 复制 ID copies, so a script or another tool can
/// name the machine. Random letters and digits, not derived from
/// [`HostId`]: that one is an allocator detail that can come back after a
/// restart, while this one is never reused and stays with its host
/// through renames and address changes. It names a host; it grants
/// nothing.
///
/// A credential uses one the same way to name its password in the keychain.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PublicId(SharedString);

impl PublicId {
    const LEN: usize = 16;

    /// A new id: 16 characters from 62, about 95 random bits.
    pub fn generate() -> Self {
        let id: String = rand::rng()
            .sample_iter(&Alphanumeric)
            .take(Self::LEN)
            .map(char::from)
            .collect();
        Self(id.into())
    }

    /// A new id that `in_use` does not already claim. Sixteen random
    /// characters practically never collide, but ids must be unique.
    pub fn generate_unused(in_use: impl Fn(&PublicId) -> bool) -> Self {
        loop {
            let id = Self::generate();
            if !in_use(&id) {
                return id;
            }
        }
    }

    /// Whether `text` looks like an id: sixteen ASCII letters and digits.
    pub fn has_shape(text: &str) -> bool {
        text.len() == Self::LEN && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
    }

    /// An id read back from the database.
    pub(crate) fn from_stored(id: String) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for PublicId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Stable identity of a host group (a folder in the host tree).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupId(pub u64);

/// How a host logs in on its own, without a credential. A key, or a
/// password shared by several hosts, is a credential.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AuthKind {
    /// A password typed into the host form, or asked for at each connection
    /// when none was saved.
    #[default]
    Password,
    /// Nothing typed: the server lets the user in as they are, or the SSH
    /// agent or a default key in `~/.ssh` does. A server that wants a
    /// password is refused rather than asked.
    NoPassword,
}

impl AuthKind {
    /// The stored spelling. Kept separate from any label so translating the
    /// UI cannot rewrite what is already in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            AuthKind::Password => "password",
            AuthKind::NoPassword => "no-password",
        }
    }

    /// Parse a stored spelling. Anything else is the default: `credential`,
    /// which a host using a credential stores, keeps the default here.
    pub fn from_stored(value: &str) -> Self {
        match value {
            "no-password" => AuthKind::NoPassword,
            _ => AuthKind::Password,
        }
    }
}

/// How a connection reaches a host, as the host form's 「连接方式」 offers it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Route {
    /// A TCP connection from this machine.
    #[default]
    Direct,
    /// Through other saved hosts, one after another: this machine logs in to
    /// the first, which opens a channel to the second, and so on to the
    /// host. Only this list counts, and of the jump hosts' own routes only
    /// the first one's proxy or proxy command, as it is reached from this
    /// machine (issue #175); a jump host's own jump hosts do not.
    ///
    /// `None` is a jump host that has been deleted. It stays in its place
    /// so that the host fails to connect, saying why, rather than quietly
    /// skipping a hop or going direct.
    Jump(Vec<Option<HostId>>),
    /// Through an HTTP or SOCKS5 proxy.
    Proxy(ProxySettings),
    /// Through an external command whose stdin and stdout carry the
    /// connection's bytes, OpenSSH's `ProxyCommand` (`ncat`, `cloudflared
    /// access ssh`, `tailcat ssh`, …).
    ProxyCommand(ProxyCommandSettings),
}

impl Route {
    /// The jump hosts this route goes through, deleted ones left out.
    pub fn jump_hosts(&self) -> impl Iterator<Item = HostId> + '_ {
        let hops = match self {
            Route::Jump(hops) => hops.as_slice(),
            _ => &[],
        };
        hops.iter().flatten().copied()
    }
}

/// The proxy of a host that connects through one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProxySettings {
    pub kind: ProxyKind,
    pub host: SharedString,
    pub port: u16,
    /// For a proxy that wants a user name and password; its password is in
    /// the keychain.
    pub user: Option<SharedString>,
}

impl ProxySettings {
    pub fn new(kind: ProxyKind, host: impl Into<SharedString>, port: u16) -> Self {
        Self {
            kind,
            host: host.into(),
            port,
            user: None,
        }
    }

    /// Log in to the proxy as `user`. An empty name is no name.
    pub fn with_user(mut self, user: impl Into<SharedString>) -> Self {
        let user = user.into();
        self.user = (!user.is_empty()).then_some(user);
        self
    }

    /// Where the proxy's password lives in the keychain. Only a proxy with
    /// a user name has one; hosts behind the same proxy as the same user
    /// share it.
    pub fn password_secret(&self) -> Option<SecretRef> {
        self.user
            .as_ref()
            .map(|user| SecretRef::proxy(user.as_ref(), self.host.as_ref(), self.port))
    }
}

/// The command a host connects through, OpenSSH's `ProxyCommand`: an
/// external process whose stdin and stdout carry the connection's bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProxyCommandSettings {
    /// The command line, with `%h` (address), `%p` (port) and `%r` (user)
    /// still to be expanded for the host being reached.
    pub command: SharedString,
}

impl ProxyCommandSettings {
    pub fn new(command: impl Into<SharedString>) -> Self {
        Self {
            command: command.into(),
        }
    }
}

pub use shellrs_ssh::ProxyKind;

/// Which pane of a host's SFTP tab a bookmark belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BookmarkSide {
    Local,
    Remote,
}

impl BookmarkSide {
    pub fn from_remote(remote: bool) -> Self {
        if remote { Self::Remote } else { Self::Local }
    }

    /// The stored spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            BookmarkSide::Local => "local",
            BookmarkSide::Remote => "remote",
        }
    }

    pub fn from_stored(value: &str) -> Option<Self> {
        match value {
            "local" => Some(BookmarkSide::Local),
            "remote" => Some(BookmarkSide::Remote),
            _ => None,
        }
    }
}

/// The operating system running on a host, as reported by the host's own
/// shell after it connects.
///
/// Each variant owns four things that must stay in step: the spelling kept in
/// the database, the name shown to a person, the icon embedded in
/// `app/assets.rs`, and the brand's own colour. Adding a distribution means
/// one line here, one icon file, and one arm in `ssh/probe.rs`.
///
/// The colours are the published brand values, which is why they are literals
/// rather than theme tokens: here the colour *is* the data, the one case the
/// design guides allow. Keeping them in this table is what stops them from
/// leaking into render code.
macro_rules! host_os {
    ($($variant:ident => $stored:literal, $label:literal, $icon:literal, $brand:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum HostOs {
            $($variant,)*
        }

        impl HostOs {
            /// Every variant, for tests that must cover the whole table.
            pub const ALL: &'static [HostOs] = &[$(HostOs::$variant,)*];

            /// How the database spells it. Kept separate from `label` so
            /// translating the UI cannot rewrite what is already stored.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $stored,)* }
            }

            /// What a person sees, in a tooltip or the status bar.
            pub fn label(self) -> &'static str {
                match self { $(Self::$variant => $label,)* }
            }

            /// Path into the application asset bundle.
            pub fn icon_path(self) -> &'static str {
                match self { $(Self::$variant => concat!("icons/os/", $icon, ".svg"),)* }
            }

            /// The brand's published colour as `0xRRGGBB`, for the badge
            /// behind the mark.
            ///
            /// `None` means the mark is monochrome and should follow the
            /// theme instead. That is how Apple's is meant to be drawn, and
            /// the honest answer where a project publishes no single colour.
            pub fn brand_color(self) -> Option<u32> {
                match self { $(Self::$variant => $brand,)* }
            }

            /// What to draw the mark itself in, on top of [`Self::brand_color`].
            ///
            /// White, the way nearly every brand draws its own mark, except on
            /// the light ones where the brand uses a dark mark instead.
            pub fn brand_foreground(self) -> Option<u32> {
                self.brand_color().map(|color| {
                    if is_light(color) {
                        BRAND_DARK_MARK
                    } else {
                        BRAND_LIGHT_MARK
                    }
                })
            }

            /// Read back a stored spelling. An unknown one means the row was
            /// written by a newer build, so it is treated as undetected.
            pub fn from_stored(value: &str) -> Option<Self> {
                match value {
                    $($stored => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

host_os! {
    Ubuntu   => "ubuntu",    "Ubuntu",           "ubuntu",      Some(0xE9_5420);
    Debian   => "debian",    "Debian",           "debian",      Some(0xA8_1D33);
    Fedora   => "fedora",    "Fedora",           "fedora",      Some(0x51_A2DA);
    RedHat   => "rhel",      "Red Hat",          "redhat",      Some(0xEE_0000);
    CentOs   => "centos",    "CentOS",           "centos",      Some(0x26_2577);
    Rocky    => "rocky",     "Rocky Linux",      "rockylinux",  Some(0x10_B981);
    // AlmaLinux publishes no single flat colour, so its mark follows the theme.
    Alma     => "almalinux", "AlmaLinux",        "almalinux",   None;
    Arch     => "arch",      "Arch Linux",       "archlinux",   Some(0x17_93D1);
    Alpine   => "alpine",    "Alpine Linux",     "alpinelinux", Some(0x0D_597F);
    Suse     => "suse",      "openSUSE",         "opensuse",    Some(0x73_BA25);
    Gentoo   => "gentoo",    "Gentoo",           "gentoo",      Some(0x54_487A);
    Kali     => "kali",      "Kali Linux",       "kalilinux",   Some(0x55_7C94);
    Manjaro  => "manjaro",   "Manjaro",          "manjaro",     Some(0x35_BFA4);
    Raspbian => "raspbian",  "Raspberry Pi OS",  "raspberrypi", Some(0xA2_2846);
    Linux    => "linux",     "Linux",            "linux",       Some(0xFC_C624);
    MacOs    => "macos",     "macOS",            "apple",       None;
    Windows  => "windows",   "Windows",          "windows",     Some(0x00_78D4);
    FreeBsd  => "freebsd",   "FreeBSD",          "freebsd",     Some(0xAB_2B28);
    OpenBsd  => "openbsd",   "OpenBSD",          "openbsd",     Some(0xF2_CA30);
    NetBsd   => "netbsd",    "NetBSD",           "netbsd",      Some(0xFF_6600);
}

impl HostOs {
    /// Whether the host runs Linux, any distribution of it: what the system
    /// monitor can read.
    pub fn is_linux(self) -> bool {
        !matches!(
            self,
            HostOs::MacOs | HostOs::Windows | HostOs::FreeBsd | HostOs::OpenBsd | HostOs::NetBsd
        )
    }
}

/// Drawn on top of a light brand colour.
const BRAND_DARK_MARK: u32 = 0x00_0000;
/// Drawn on top of every other brand colour.
const BRAND_LIGHT_MARK: u32 = 0xFF_FFFF;

/// Whether a brand colour is light enough that the brand puts a dark mark on
/// it. The threshold sits well above the point where white text would fail,
/// because a logo silhouette is not body text and nearly every brand draws its
/// own mark in white; only the yellows go the other way.
fn is_light(color: u32) -> bool {
    super::mark::luminance(color) > 0.5
}

/// A saved host: an SSH or Telnet server, or a serial port of this computer. `group`
/// is `None` for a host that sits at the root of the tree rather than
/// inside a folder.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Host {
    pub id: HostId,
    /// Set once when the host is created; editing never changes it.
    pub public_id: PublicId,
    pub name: SharedString,
    /// SSH, Telnet or serial, for good: see [`Protocol`].
    pub protocol: Protocol,
    /// The host name or IP address it is reached at: 「地址」 in the form.
    /// A serial host's device, such as `/dev/cu.usbserial-1410` or `COM3`.
    pub address: SharedString,
    pub port: u16,
    /// The user it logs in as. For a host using a credential this is the
    /// credential's user, which the store keeps in step, unless the host
    /// names another to log in as with it. A Telnet host's may be empty:
    /// its device asks only for a password.
    pub user: SharedString,
    /// How a host logs in on its own. A host using a credential keeps
    /// the default here. For a Telnet host, [`AuthKind::Password`] is 自动登录
    /// with its own user and password, and [`AuthKind::NoPassword`] no
    /// 自动登录 at all.
    pub auth: AuthKind,
    /// The credential it logs in with instead of `auth`, if any.
    pub credential: Option<CredentialId>,
    /// Whether `user` is the credential's, following it as it changes,
    /// rather than one the host form names to log in as with the
    /// credential (issue #112). Never without a credential; the store sets
    /// it.
    pub user_from_credential: bool,
    /// How a connection reaches it.
    pub route: Route,
    pub group: Option<GroupId>,
    /// Whatever the user wants to remember about it; empty for none.
    pub notes: SharedString,
    /// The one-time codes it fills in, for an SSH host that does; `None`
    /// for every other. The secret they come from is in the keychain
    /// ([`Self::totp_secret`]).
    pub totp: Option<TotpSettings>,
    /// What an SSH host's terminal types once logged in, a line at a time
    /// (issue #138); empty for nothing, and always for every other host.
    pub login_commands: SharedString,
    /// 允许旧算法: an SSH host also offers its server the old ciphers and
    /// key exchanges OpenSSH has dropped, last (issue #4). Never another
    /// host.
    pub legacy_algorithms: bool,
    /// What a Telnet host types once logged in, as rules (issue #188), in
    /// order; empty for nothing, and always for every other host. What a
    /// hidden rule sends is in the keychain ([`Self::login_rule_secret`]).
    pub login_rules: Vec<LoginRule>,
    /// What the Backspace key sends in its terminal.
    pub backspace: Backspace,
    /// 编码格式: what its terminal reads and types in.
    pub charset: Charset,
    /// How its terminal spreads out text sent in one go.
    pub send_delay: SendDelay,
    /// 空闲保活: what its terminal sends once nothing has been typed into
    /// it for a while; `None` for nothing.
    pub idle_keepalive: Option<IdleKeepalive>,
    /// 网络设备 / 受限 Shell: an SSH host's terminal opens its shell and
    /// nothing beside it, no system probe and no commands of the right
    /// sidebar, for a switch or firewall that hangs or hangs up on another
    /// channel (issue #102). Never another host.
    pub shell_only: bool,
    /// 启用 X11 转发: an SSH host's terminal asks its server to forward X11,
    /// so a program run in it shows its windows on this computer's X
    /// server, as `ssh -Y` does. Never another host.
    pub x11_forwarding: bool,
    /// Order among hosts in the same group.
    pub sort_order: i64,
    /// Detected on every successful connection and persisted, so the tree can
    /// show the right mark before anyone connects. `None` until a probe
    /// succeeds, and the host tree falls back to the name's first letter.
    pub os: Option<HostOs>,
    /// The right sidebar's tool as the host's terminals last had it, `None`
    /// while hidden: the next terminal of the host in front brings it back.
    /// Written by the sidebar, never by the host form. The tool's key
    /// (`ToolKind::key` in the app), kept as it is even when this version
    /// has no such tool.
    pub sidebar_tool: Option<SharedString>,
    /// 目录跟随 in the host's 文件 as the user last switched it, `None`
    /// until then: the app's setting decides. Written by the sidebar, never
    /// by the host form.
    pub directory_follow: Option<bool>,
    /// 同步浏览 in the host's SFTP tabs as the user last switched it: the
    /// next tab of the host starts with it. Off until switched on. Written
    /// by the SFTP tab, never by the host form, and not synced: browsing
    /// follows this computer's folders.
    pub sync_browsing: bool,
    /// Whether the 状态 tab shows the host (在状态页中显示). Off until the
    /// user puts it there. Written by the tab and the host's menu, never by
    /// the host form, and not synced: each computer watches its own choice
    /// of hosts. Only an SSH host is shown, whatever this says.
    pub status_shown: bool,
    /// The history file 历史命令 reads on an SSH host, as the user picked
    /// it among those the host has (`~/.zhistory`); `None` for the one the
    /// app finds. Only ever one [`shellrs_sync::is_history_file`] takes,
    /// for it goes into a command run on the host. Written by 历史命令,
    /// never by the host form, and synced: the file is the host's, whatever
    /// computer reads it.
    pub history_file: Option<SharedString>,
    /// When the user last changed what syncs of it, in milliseconds since
    /// the epoch; 0 for a host sync brought. `os` and the like are not
    /// edits.
    pub edited_ms: u64,
}

impl Host {
    /// Whether 状态 can read the host: an SSH host that runs commands, not
    /// a network device or restricted shell (`shell_only`).
    pub fn can_show_status(&self) -> bool {
        self.is_ssh() && !self.shell_only
    }

    /// A host with a fresh [`PublicId`]. The store makes sure it is not
    /// one another host already has.
    pub fn new(id: HostId, draft: HostDraft) -> Self {
        Self {
            id,
            public_id: PublicId::generate(),
            name: draft.name,
            protocol: draft.protocol,
            address: draft.address,
            port: draft.port,
            user: draft.user,
            auth: draft.auth,
            credential: draft.credential,
            user_from_credential: false,
            route: draft.route,
            group: draft.group,
            notes: draft.notes,
            totp: draft.totp,
            login_commands: draft.login_commands,
            legacy_algorithms: draft.legacy_algorithms,
            login_rules: draft.login_rules,
            backspace: draft.backspace,
            charset: draft.charset,
            send_delay: draft.send_delay,
            idle_keepalive: draft.idle_keepalive,
            shell_only: draft.shell_only,
            x11_forwarding: draft.x11_forwarding,
            sort_order: 0,
            os: None,
            sidebar_tool: None,
            directory_follow: None,
            sync_browsing: false,
            status_shown: false,
            history_file: None,
            edited_ms: 0,
        }
    }

    /// `user@address:port`, as shown in the status bar; a Telnet host's
    /// `address:port`, its user being only what 自动登录 types; a serial
    /// host's device and line, `/dev/cu.usbserial-1410 · 115200 8N1`.
    pub fn endpoint(&self) -> String {
        match &self.protocol {
            Protocol::Ssh => format!("{}@{}:{}", self.user, self.address, self.port),
            Protocol::Telnet(_) => format!("{}:{}", self.address, self.port),
            Protocol::Serial(settings) => format!("{} · {}", self.address, settings.summary()),
        }
    }

    pub fn kind(&self) -> ProtocolKind {
        self.protocol.kind()
    }

    pub fn is_ssh(&self) -> bool {
        self.protocol.is_ssh()
    }

    pub fn is_serial(&self) -> bool {
        self.protocol.is_serial()
    }

    /// Whether the address is a literal IP address rather than a name, so a
    /// command can say which of the two it copies.
    pub fn address_is_ip(&self) -> bool {
        is_ip_address(&self.address)
    }

    /// Where this host's login password lives in the system keychain.
    /// Keyed by the endpoint, so renaming or copying a host keeps the
    /// password and two hosts on the same account share one entry.
    pub fn password_secret(&self) -> SecretRef {
        SecretRef::password(self.user.as_ref(), self.address.as_ref(), self.port)
    }

    /// Where the secret of this host's one-time codes lives in the
    /// keychain: keyed by the host, so it stays whoever the host logs in
    /// as, and a copy of the host gets one of its own.
    pub fn totp_secret(&self) -> SecretRef {
        SecretRef::totp(self.public_id.as_str())
    }

    /// Where what the login rule `rule` sends hidden lives in the keychain:
    /// keyed by the host and the rule, so a copy of the host gets its own.
    pub fn login_rule_secret(&self, rule: &str) -> SecretRef {
        SecretRef::login_rule(self.public_id.as_str(), rule)
    }

    /// The keychain entries of what its login rules send hidden, for a
    /// Telnet host that has such rules.
    pub fn hidden_rule_secrets(&self) -> Vec<SecretRef> {
        if !self.protocol.is_telnet() {
            return Vec::new();
        }
        self.login_rules
            .iter()
            .filter(|rule| rule.hidden)
            .map(|rule| self.login_rule_secret(&rule.id))
            .collect()
    }

    /// The editable fields, for pre-filling the host form.
    pub fn draft(&self) -> HostDraft {
        HostDraft {
            name: self.name.clone(),
            protocol: self.protocol.clone(),
            address: self.address.clone(),
            port: self.port,
            user: self.user.clone(),
            auth: self.auth,
            credential: self.credential,
            route: self.route.clone(),
            group: self.group,
            notes: self.notes.clone(),
            totp: self.totp.clone(),
            login_commands: self.login_commands.clone(),
            legacy_algorithms: self.legacy_algorithms,
            login_rules: self.login_rules.clone(),
            backspace: self.backspace,
            charset: self.charset,
            send_delay: self.send_delay,
            idle_keepalive: self.idle_keepalive.clone(),
            shell_only: self.shell_only,
            x11_forwarding: self.x11_forwarding,
        }
    }

    /// The lines its terminal types once logged in, in order; none for a
    /// host that types nothing. A blank line between two is an Enter.
    pub fn login_lines(&self) -> Vec<String> {
        if !self.is_ssh() {
            return Vec::new();
        }
        self.login_commands.lines().map(str::to_owned).collect()
    }
}

/// A host that fills in the one-time codes its server asks for when it
/// logs in (TOTP: six digits, a new one every 30 seconds), with a secret in
/// the keychain. SSH only: the server asks in keyboard-interactive
/// questions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TotpSettings {
    /// What the server's question says, matched without regard to case;
    /// `None` for the usual wordings, such as `Verification code`.
    pub prompt: Option<SharedString>,
}

/// One of a Telnet host's login rules (issue #188, as SecureCRT's and
/// Xshell's expect and send): once its terminal shows `expect`, type `send`
/// and Enter. They run in order, from when 自动登录 is done (or the
/// connection is up, without it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginRule {
    /// Names the rule's keychain entry when it is hidden: 1 to 16 letters
    /// and digits, none of the host's other rules'. Kept through edits,
    /// moves and copies of the host.
    pub id: SharedString,
    /// What to wait for, matched anywhere in the output since the rule
    /// before, without regard to case; empty to wait for the output to
    /// pause.
    pub expect: SharedString,
    /// What to type before Enter; empty for Enter alone, and always for a
    /// hidden rule, whose is in the keychain.
    pub send: SharedString,
    /// Whether what it types is a secret (an `enable` password), kept in
    /// the keychain and never shown.
    pub hidden: bool,
}

impl LoginRule {
    const ID_LEN: usize = 8;

    /// A rule with a new id.
    pub fn new(
        expect: impl Into<SharedString>,
        send: impl Into<SharedString>,
        hidden: bool,
    ) -> Self {
        let id: String = rand::rng()
            .sample_iter(&Alphanumeric)
            .take(Self::ID_LEN)
            .map(char::from)
            .collect();
        Self {
            id: id.into(),
            expect: expect.into(),
            send: send.into(),
            hidden,
        }
    }

    /// Whether it does nothing: a row of the form left blank.
    fn is_blank(&self) -> bool {
        !self.hidden && self.expect.trim().is_empty() && self.send.is_empty()
    }
}

/// What the Backspace key sends in a host's terminal: DEL, as most
/// terminals do, or Ctrl+H, which some network devices want (an H3C switch
/// reached with old algorithms, issue #102).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Backspace {
    #[default]
    Delete,
    ControlH,
}

impl Backspace {
    pub const ALL: [Backspace; 2] = [Backspace::Delete, Backspace::ControlH];

    /// How the database and sync spell it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Delete => "delete",
            Self::ControlH => "control-h",
        }
    }

    pub fn from_stored(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|backspace| backspace.as_str() == text)
    }

    /// The byte the key sends.
    pub fn byte(self) -> u8 {
        match self {
            Self::Delete => 0x7f,
            Self::ControlH => 0x08,
        }
    }
}

/// 编码格式: the character encoding a host's terminal reads and types in,
/// as Xshell and SecureCRT have one per session. UTF-8, the default, for
/// nearly every server; the others for older systems and devices set up
/// in a national one (a Chinese one in GBK, issue #117).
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
}

/// 行延迟 and 字符延迟, as Xshell and SecureCRT have them: how a host's
/// terminal sends text that goes in one go (a paste, the compose pane, a
/// snippet), for a network device that drops what comes faster than it
/// reads, such as a switch on a serial console. Both zero, the default, it
/// all goes at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SendDelay {
    /// Milliseconds after a line's Enter before the next line.
    pub line_ms: u32,
    /// Milliseconds between two characters of a line.
    pub character_ms: u32,
}

impl SendDelay {
    pub const MAX_LINE_MS: u32 = 10_000;
    pub const MAX_CHARACTER_MS: u32 = 1_000;

    pub fn new(line_ms: u32, character_ms: u32) -> Self {
        Self {
            line_ms,
            character_ms,
        }
    }

    /// No waits: the text goes in one write.
    pub fn is_none(self) -> bool {
        self == Self::default()
    }

    /// Each wait within what the app takes.
    pub fn clamped(self) -> Self {
        Self::new(
            self.line_ms.min(Self::MAX_LINE_MS),
            self.character_ms.min(Self::MAX_CHARACTER_MS),
        )
    }
}

/// 空闲保活 (issue #128): what a host's terminal sends by itself once
/// nothing has been typed into it for `minutes`, and again after every
/// `minutes` more, so that a bastion host or a shell's `TMOUT` does not end
/// the session as idle. SSH's own keepalive does not count there: they go
/// by what is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdleKeepalive {
    pub minutes: u32,
    pub send: IdleSend,
}

impl IdleKeepalive {
    /// What the host form offers.
    pub const MINUTES: [u32; 5] = [1, 5, 10, 20, 30];
    /// The longest the app takes, a day.
    pub const MAX_MINUTES: u32 = 1440;

    pub fn new(minutes: u32, send: IdleSend) -> Self {
        Self { minutes, send }
    }

    /// As the database and sync have it; `None` for one that sends nothing,
    /// or something this version does not know.
    pub fn from_stored(minutes: u32, send: &str, command: &str) -> Option<Self> {
        let send = match send {
            "enter" => IdleSend::Enter,
            "nul" => IdleSend::Nul,
            "command" => IdleSend::Command(command.to_owned().into()),
            _ => return None,
        };
        Self::new(minutes, send).tidied()
    }

    /// The minutes within what the app takes and the command on one line;
    /// `None` without either.
    pub fn tidied(self) -> Option<Self> {
        if self.minutes == 0 {
            return None;
        }
        let send = match self.send {
            IdleSend::Command(command) => {
                // A space in front stays: many shells then leave the
                // command out of their history.
                let line: String = command.chars().filter(|c| !c.is_control()).collect();
                let line = line.trim_end();
                if line.is_empty() {
                    return None;
                }
                IdleSend::Command(line.to_owned().into())
            }
            send => send,
        };
        Some(Self::new(self.minutes.min(Self::MAX_MINUTES), send))
    }
}

/// What 空闲保活 sends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum IdleSend {
    /// Enter, which every `TMOUT` starts again at.
    #[default]
    Enter,
    /// A NUL byte, which a shell shows nothing of: typing to a bastion
    /// host and zsh's `TMOUT`, not to bash's.
    Nul,
    /// A line, and Enter after it.
    Command(SharedString),
}

impl IdleSend {
    /// How the database and sync spell it.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Enter => "enter",
            Self::Nul => "nul",
            Self::Command(_) => "command",
        }
    }

    pub fn command(&self) -> Option<&SharedString> {
        match self {
            Self::Command(command) => Some(command),
            _ => None,
        }
    }
}

/// IPv6 literals are accepted with or without the brackets a URL puts around
/// them.
fn is_ip_address(host: &str) -> bool {
    let host = host.trim();
    let bare = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host);
    bare.parse::<std::net::IpAddr>().is_ok()
}

/// A folder in the host tree. Groups nest: `parent` is `None` for a
/// top-level folder.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct HostGroup {
    pub id: GroupId,
    pub name: SharedString,
    pub parent: Option<GroupId>,
    /// Order among groups with the same parent.
    pub sort_order: i64,
    /// Whether the group is expanded in the host tree across launches.
    pub expanded: bool,
    /// The group's id on every device it syncs to. The store makes sure no
    /// other group has it.
    pub sync_id: PublicId,
    /// When the user last changed it; see [`Host::edited_ms`].
    pub edited_ms: u64,
}

impl HostGroup {
    pub fn new(id: GroupId, draft: GroupDraft) -> Self {
        Self {
            id,
            name: draft.name,
            parent: draft.parent,
            sort_order: 0,
            expanded: true,
            sync_id: PublicId::generate(),
            edited_ms: 0,
        }
    }

    /// The editable fields, for pre-filling the group form.
    pub fn draft(&self) -> GroupDraft {
        GroupDraft {
            name: self.name.clone(),
            parent: self.parent,
        }
    }
}

/// The values the host form commits.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct HostDraft {
    pub name: SharedString,
    pub protocol: Protocol,
    pub address: SharedString,
    pub port: u16,
    pub user: SharedString,
    pub auth: AuthKind,
    pub credential: Option<CredentialId>,
    pub route: Route,
    pub group: Option<GroupId>,
    pub notes: SharedString,
    pub totp: Option<TotpSettings>,
    /// See [`Host::login_commands`].
    pub login_commands: SharedString,
    /// See [`Host::legacy_algorithms`].
    pub legacy_algorithms: bool,
    /// See [`Host::login_rules`].
    pub login_rules: Vec<LoginRule>,
    /// See [`Host::backspace`].
    pub backspace: Backspace,
    /// See [`Host::charset`].
    pub charset: Charset,
    /// See [`Host::send_delay`].
    pub send_delay: SendDelay,
    /// See [`Host::idle_keepalive`].
    pub idle_keepalive: Option<IdleKeepalive>,
    /// See [`Host::shell_only`].
    pub shell_only: bool,
    /// See [`Host::x11_forwarding`].
    pub x11_forwarding: bool,
}

impl HostDraft {
    pub fn new(
        name: impl Into<SharedString>,
        address: impl Into<SharedString>,
        port: u16,
        user: impl Into<SharedString>,
        auth: AuthKind,
        group: Option<GroupId>,
    ) -> Self {
        Self {
            name: name.into(),
            protocol: Protocol::Ssh,
            address: address.into(),
            port,
            user: user.into(),
            auth,
            credential: None,
            route: Route::Direct,
            group,
            notes: SharedString::default(),
            totp: None,
            login_commands: SharedString::default(),
            legacy_algorithms: false,
            login_rules: Vec::new(),
            backspace: Backspace::Delete,
            charset: Charset::Utf8,
            send_delay: SendDelay::default(),
            idle_keepalive: None,
            shell_only: false,
            x11_forwarding: false,
        }
    }

    /// A serial host on `device`. What only SSH uses keeps its default.
    pub fn serial(
        name: impl Into<SharedString>,
        device: impl Into<SharedString>,
        settings: SerialSettings,
        group: Option<GroupId>,
    ) -> Self {
        Self {
            protocol: Protocol::Serial(settings),
            ..Self::new(name, device, SSH_PORT, "", AuthKind::NoPassword, group)
        }
    }

    /// A Telnet host at `address:port`, without 自动登录. What only SSH uses
    /// keeps its default.
    pub fn telnet(
        name: impl Into<SharedString>,
        address: impl Into<SharedString>,
        port: u16,
        group: Option<GroupId>,
    ) -> Self {
        Self {
            protocol: Protocol::Telnet(TelnetSettings::default()),
            ..Self::new(name, address, port, "", AuthKind::NoPassword, group)
        }
    }

    /// Log in with a saved credential instead of `auth`. A draft whose user
    /// is empty, or the credential's, logs in as the credential's user and
    /// follows it; any other user logs in as that one with the credential.
    pub fn with_credential(mut self, credential: CredentialId) -> Self {
        self.credential = Some(credential);
        self
    }

    /// Reach the host some other way than directly.
    pub fn with_route(mut self, route: Route) -> Self {
        self.route = route;
        self
    }

    pub fn with_notes(mut self, notes: impl Into<SharedString>) -> Self {
        self.notes = notes.into();
        self
    }

    /// Fill in one-time codes, for an SSH host.
    pub fn with_totp(mut self, totp: Option<TotpSettings>) -> Self {
        self.totp = totp;
        self
    }

    /// Type `commands` into the terminal once logged in, for an SSH host:
    /// as typed in a form, without the blank lines around them.
    pub fn with_login_commands(mut self, commands: &str) -> Self {
        self.login_commands = tidy_commands(commands).into();
        self
    }

    /// Also offer the old algorithms, for an SSH host.
    pub fn with_legacy_algorithms(mut self, allowed: bool) -> Self {
        self.legacy_algorithms = allowed;
        self
    }

    /// Type as `rules` say once logged in, for a Telnet host.
    pub fn with_login_rules(mut self, rules: Vec<LoginRule>) -> Self {
        self.login_rules = rules;
        self
    }

    pub fn with_backspace(mut self, backspace: Backspace) -> Self {
        self.backspace = backspace;
        self
    }

    pub fn with_charset(mut self, charset: Charset) -> Self {
        self.charset = charset;
        self
    }

    pub fn with_send_delay(mut self, send_delay: SendDelay) -> Self {
        self.send_delay = send_delay;
        self
    }

    /// Send something once nothing has been typed for a while: as
    /// [`IdleKeepalive::tidied`] leaves it.
    pub fn with_idle_keepalive(mut self, keepalive: Option<IdleKeepalive>) -> Self {
        self.idle_keepalive = keepalive.and_then(IdleKeepalive::tidied);
        self
    }

    /// Open the shell alone, for an SSH host.
    pub fn with_shell_only(mut self, shell_only: bool) -> Self {
        self.shell_only = shell_only;
        self
    }

    /// Forward X11 from the terminal, for an SSH host.
    pub fn with_x11_forwarding(mut self, forwarding: bool) -> Self {
        self.x11_forwarding = forwarding;
        self
    }

    /// The keychain entry this draft would log in with. Matches
    /// [`Host::password_secret`] once the draft is applied.
    pub fn password_secret(&self) -> SecretRef {
        SecretRef::password(self.user.as_ref(), self.address.as_ref(), self.port)
    }

    /// The draft with surrounding blanks removed, an empty name taken as
    /// the address and an empty user name as [`super::DEFAULT_USER`] (a
    /// Telnet host may have none; one using a credential takes the
    /// credential's), or the first thing wrong with it,
    /// in the order the host form checks. What the form cannot leave out
    /// of a draft (a credential to pick, a proxy password without a user)
    /// is the caller's to check.
    pub fn validated(mut self) -> Result<Self, HostDraftError> {
        self.name = self.name.trim().to_string().into();
        self.address = self.address.trim().to_string().into();
        if let Protocol::Serial(settings) = self.protocol {
            return self.validated_serial(settings);
        }
        if let Protocol::Telnet(settings) = &mut self.protocol {
            settings.user_prompt = settings.user_prompt.trim().to_string().into();
            settings.password_prompt = settings.password_prompt.trim().to_string().into();
            // The codes are asked in SSH's questions only, only an SSH
            // host's terminal types what it is told to, and only SSH has
            // algorithms to agree on and X11 to forward. A Telnet host's
            // jump hosts have their own.
            self.totp = None;
            self.login_commands = SharedString::default();
            self.legacy_algorithms = false;
            self.shell_only = false;
            self.x11_forwarding = false;
        } else {
            // Only a Telnet host logs in by what its terminal shows.
            self.login_rules = Vec::new();
        }
        self.login_rules = tidy_rules(std::mem::take(&mut self.login_rules));
        if let Some(totp) = &mut self.totp {
            let prompt = totp.prompt.as_deref().map(str::trim).unwrap_or_default();
            totp.prompt = (!prompt.is_empty()).then(|| prompt.to_string().into());
        }
        if self.address.is_empty() {
            return Err(HostDraftError::Address);
        }
        if self.name.is_empty() {
            self.name = self.address.clone();
        }
        if self.port == 0 {
            return Err(HostDraftError::Port);
        }
        let user = self.user.trim();
        self.user = if user.is_empty() && !self.protocol.is_telnet() && self.credential.is_none() {
            super::DEFAULT_USER.into()
        } else {
            user.to_string().into()
        };
        match &mut self.route {
            Route::Direct => {}
            Route::Jump(hops) if hops.is_empty() => return Err(HostDraftError::NoJumpHosts),
            Route::Jump(hops) if hops.contains(&None) => {
                return Err(HostDraftError::DeletedJumpHost);
            }
            Route::Jump(_) => {}
            Route::Proxy(proxy) => {
                proxy.host = proxy.host.trim().to_string().into();
                if proxy.host.is_empty() {
                    return Err(HostDraftError::ProxyAddress);
                }
                if proxy.port == 0 {
                    return Err(HostDraftError::ProxyPort);
                }
                let user = proxy.user.as_deref().map(str::trim).unwrap_or_default();
                proxy.user = (!user.is_empty()).then(|| user.to_string().into());
            }
            // An SSH login's, as in OpenSSH.
            Route::ProxyCommand(_) if self.protocol.is_telnet() => {
                return Err(HostDraftError::ProxyCommandNeedsSsh);
            }
            Route::ProxyCommand(proxy) => {
                proxy.command = proxy.command.trim().to_string().into();
                if proxy.command.is_empty() {
                    return Err(HostDraftError::ProxyCommand);
                }
            }
        }
        self.notes = self.notes.trim().to_string().into();
        self.login_commands = tidy_commands(&self.login_commands).into();
        self.send_delay = self.send_delay.clamped();
        self.idle_keepalive = self.idle_keepalive.and_then(IdleKeepalive::tidied);
        Ok(self)
    }

    /// [`Self::validated`] for a serial host, which needs a device and a
    /// rate and keeps none of what only SSH uses.
    fn validated_serial(self, settings: SerialSettings) -> Result<Self, HostDraftError> {
        if self.address.is_empty() {
            return Err(HostDraftError::Device);
        }
        if settings.baud == 0 {
            return Err(HostDraftError::Baud);
        }
        let name = if self.name.is_empty() {
            self.address.clone()
        } else {
            self.name.clone()
        };
        let notes = self.notes.trim().to_string();
        Ok(Self::serial(name, self.address, settings, self.group)
            .with_notes(notes)
            .with_backspace(self.backspace)
            .with_charset(self.charset)
            .with_send_delay(self.send_delay.clamped())
            .with_idle_keepalive(self.idle_keepalive))
    }
}

/// Rules as the form took them: no blank rows, what to wait for without
/// blanks around it, nothing in what a hidden rule sends, and an id of its
/// own for each.
fn tidy_rules(rules: Vec<LoginRule>) -> Vec<LoginRule> {
    let mut tidy: Vec<LoginRule> = Vec::with_capacity(rules.len());
    for mut rule in rules {
        if rule.is_blank() {
            continue;
        }
        rule.expect = rule.expect.trim().to_string().into();
        if rule.hidden {
            rule.send = SharedString::default();
        }
        let taken = |id: &SharedString| tidy.iter().any(|other| &other.id == id);
        if !shellrs_sync::is_rule_id(&rule.id) || taken(&rule.id) {
            loop {
                let fresh = LoginRule::new("", "", false).id;
                if !taken(&fresh) {
                    rule.id = fresh;
                    break;
                }
            }
        }
        tidy.push(rule);
    }
    tidy
}

/// Commands to type as the form took them: one line end, and none of the
/// blank lines around them. A line keeps its own spaces: one in front
/// keeps a command out of the shell's history, as some set it to.
fn tidy_commands(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let typed = |line: &&str| !line.trim().is_empty();
    match (lines.iter().position(typed), lines.iter().rposition(typed)) {
        (Some(first), Some(last)) => lines[first..=last].join("\n"),
        _ => String::new(),
    }
}

/// The port of an SSH host that names none, also what a serial host keeps
/// in the column it has no use for.
pub const SSH_PORT: u16 = 22;

/// The port of a Telnet host that names none.
pub const TELNET_PORT: u16 = 23;

/// Why a host draft cannot be saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostDraftError {
    Address,
    Port,
    Device,
    Baud,
    NoJumpHosts,
    DeletedJumpHost,
    ProxyAddress,
    ProxyPort,
    ProxyCommand,
    /// A proxy command is an SSH host's way only.
    ProxyCommandNeedsSsh,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_host_name_uses_the_trimmed_address() {
        for (name, expected) in [
            ("", "example.com"),
            (" \t ", "example.com"),
            (" web-01 ", "web-01"),
        ] {
            let draft = HostDraft::new(name, " example.com ", 2222, "", AuthKind::Password, None)
                .validated()
                .unwrap();
            assert_eq!(draft.name.as_ref(), expected);
            assert_eq!(draft.address.as_ref(), "example.com");
            assert_eq!(draft.user.as_ref(), super::super::DEFAULT_USER);
            assert_eq!(draft.port, 2222);
        }
    }

    #[test]
    fn a_host_still_requires_an_address_with_or_without_a_name() {
        for name in ["", " ", "web-01"] {
            for address in ["", " \t "] {
                let error = HostDraft::new(name, address, 22, "root", AuthKind::Password, None)
                    .validated()
                    .unwrap_err();
                assert_eq!(error, HostDraftError::Address);
            }
        }
        let error = HostDraft::new("", "example.com", 0, "root", AuthKind::Password, None)
            .validated()
            .unwrap_err();
        assert_eq!(error, HostDraftError::Port);
    }

    #[test]
    fn a_serial_host_needs_a_device_and_a_rate_and_keeps_nothing_of_ssh() {
        let settings = SerialSettings::default();
        let draft = HostDraft::serial(" ", " /dev/ttyUSB0 ", settings, Some(GroupId(2)))
            .with_notes(" 机柜 3 ")
            .validated()
            .unwrap();
        assert_eq!(draft.name.as_ref(), "/dev/ttyUSB0");
        assert_eq!(draft.address.as_ref(), "/dev/ttyUSB0");
        assert_eq!(draft.protocol, Protocol::Serial(settings));
        assert_eq!(draft.user.as_ref(), "");
        assert_eq!(draft.route, Route::Direct);
        assert_eq!(draft.group, Some(GroupId(2)));
        assert_eq!(draft.notes.as_ref(), "机柜 3");

        let error = HostDraft::serial("console", " ", settings, None)
            .validated()
            .unwrap_err();
        assert_eq!(error, HostDraftError::Device);
        let silent = SerialSettings {
            baud: 0,
            ..settings
        };
        let error = HostDraft::serial("console", "COM3", silent, None)
            .validated()
            .unwrap_err();
        assert_eq!(error, HostDraftError::Baud);
    }

    #[test]
    fn only_an_ssh_host_allows_old_algorithms() {
        let ssh = HostDraft::new("web", "10.0.0.1", 22, "root", AuthKind::Password, None)
            .with_legacy_algorithms(true)
            .validated()
            .unwrap();
        assert!(ssh.legacy_algorithms);
        assert!(Host::new(HostId(1), ssh.clone()).draft().legacy_algorithms);
        let telnet = HostDraft::telnet("switch", "10.0.0.5", 23, None)
            .with_legacy_algorithms(true)
            .validated()
            .unwrap();
        assert!(!telnet.legacy_algorithms);
        let serial = HostDraft::serial("console", "COM3", SerialSettings::default(), None)
            .with_legacy_algorithms(true)
            .validated()
            .unwrap();
        assert!(!serial.legacy_algorithms);
    }

    #[test]
    fn only_an_ssh_host_forwards_x11() {
        let ssh = HostDraft::new("web", "10.0.0.1", 22, "root", AuthKind::Password, None)
            .with_x11_forwarding(true)
            .validated()
            .unwrap();
        assert!(ssh.x11_forwarding);
        assert!(Host::new(HostId(1), ssh.clone()).draft().x11_forwarding);
        let telnet = HostDraft::telnet("switch", "10.0.0.5", 23, None)
            .with_x11_forwarding(true)
            .validated()
            .unwrap();
        assert!(!telnet.x11_forwarding);
        let serial = HostDraft::serial("console", "COM3", SerialSettings::default(), None)
            .with_x11_forwarding(true)
            .validated()
            .unwrap();
        assert!(!serial.x11_forwarding);
    }

    #[test]
    fn login_commands_lose_the_blank_lines_around_them_and_stay_with_ssh() {
        let ssh = |commands: &str| {
            HostDraft::new("web", "10.0.0.1", 22, "root", AuthKind::Password, None)
                .with_login_commands(commands)
                .validated()
                .unwrap()
                .login_commands
        };
        assert_eq!(
            ssh("\r\n  \r\ncd /srv/app\r\n\r\n source .env  \r\n\n").as_ref(),
            "cd /srv/app\n\n source .env  "
        );
        assert_eq!(ssh(" \n\t\n").as_ref(), "");
        let host = Host::new(
            HostId(1),
            HostDraft::new("web", "10.0.0.1", 22, "root", AuthKind::Password, None)
                .with_login_commands(&ssh("sudo -i\n\ncd /srv")),
        );
        assert_eq!(host.login_lines(), ["sudo -i", "", "cd /srv"]);

        // Only an SSH host's terminal types them.
        let telnet = HostDraft::telnet("switch", "10.0.0.5", 23, None)
            .with_login_commands("enable")
            .validated()
            .unwrap();
        assert_eq!(telnet.login_commands.as_ref(), "");
        let serial = HostDraft::serial("console", "COM3", SerialSettings::default(), None)
            .with_login_commands("ls")
            .validated()
            .unwrap();
        assert_eq!(serial.login_commands.as_ref(), "");
    }

    #[test]
    fn a_proxy_command_is_trimmed_and_only_an_ssh_hosts() {
        let route = |command: &str| Route::ProxyCommand(ProxyCommandSettings::new(command));
        let ssh = HostDraft::new("app", "10.0.0.5", 22, "deploy", AuthKind::NoPassword, None)
            .with_route(route("  nc %h %p \n"))
            .validated()
            .unwrap();
        assert_eq!(ssh.route, route("nc %h %p"));
        assert_eq!(
            HostDraft::new("app", "10.0.0.5", 22, "deploy", AuthKind::NoPassword, None)
                .with_route(route("  "))
                .validated(),
            Err(HostDraftError::ProxyCommand)
        );
        assert_eq!(
            HostDraft::telnet("switch", "10.0.0.5", 23, None)
                .with_route(route("nc %h %p"))
                .validated(),
            Err(HostDraftError::ProxyCommandNeedsSsh)
        );
    }

    #[test]
    fn a_telnet_host_may_have_no_user_and_keeps_its_prompts_trimmed() {
        let mut draft = HostDraft::telnet("", " 10.0.0.5 ", 23, None);
        draft.protocol = Protocol::Telnet(TelnetSettings {
            user_prompt: " Username: ".into(),
            password_prompt: "".into(),
        });
        let draft = draft.validated().unwrap();
        assert_eq!(
            draft.user.as_ref(),
            "",
            "not root: the device may ask only for a password"
        );
        assert_eq!(draft.name.as_ref(), "10.0.0.5");
        assert_eq!(
            draft.protocol.telnet().unwrap().user_prompt.as_ref(),
            "Username:"
        );
        assert_eq!(
            HostDraft::telnet("x", "", 23, None).validated(),
            Err(HostDraftError::Address)
        );
        let host = Host::new(HostId(1), draft);
        assert_eq!(host.endpoint(), "10.0.0.5:23");
        assert_eq!(host.kind(), ProtocolKind::Telnet);
    }

    #[test]
    fn a_serial_host_shows_its_device_and_line_where_ssh_shows_its_endpoint() {
        let ssh = Host::new(
            HostId(1),
            HostDraft::new("web", "10.0.0.1", 22, "root", AuthKind::Password, None),
        );
        assert_eq!(ssh.endpoint(), "root@10.0.0.1:22");
        let serial = Host::new(
            HostId(2),
            HostDraft::serial("console", "COM3", SerialSettings::default(), None),
        );
        assert_eq!(serial.endpoint(), "COM3 · 115200 8N1");
        assert!(serial.is_serial());
        assert!(!ssh.is_serial());
    }

    #[test]
    fn the_distributions_are_linux_and_the_rest_are_not() {
        let not_linux: Vec<_> = HostOs::ALL
            .iter()
            .filter(|os| !os.is_linux())
            .map(|os| os.label())
            .collect();
        assert_eq!(
            not_linux,
            ["macOS", "Windows", "FreeBSD", "OpenBSD", "NetBSD"]
        );
    }

    #[test]
    fn public_ids_are_sixteen_letters_and_digits() {
        let id = PublicId::generate();
        assert_eq!(id.as_str().len(), 16);
        assert!(id.as_str().chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(PublicId::generate(), id);

        let taken = [id.clone()];
        assert_ne!(PublicId::generate_unused(|id| taken.contains(id)), id);
    }

    #[test]
    fn ip_literals_are_told_apart_from_host_names() {
        assert!(is_ip_address("10.0.1.21"));
        assert!(is_ip_address("::1"));
        assert!(is_ip_address("[fe80::1]"));
        assert!(!is_ip_address("web-01.example.com"));
        assert!(!is_ip_address("localhost"));
        assert!(!is_ip_address(""));
    }

    #[test]
    fn every_operating_system_round_trips_through_the_database_spelling() {
        for os in HostOs::ALL {
            assert_eq!(HostOs::from_stored(os.as_str()), Some(*os));
            assert!(!os.label().is_empty());
            assert!(os.icon_path().starts_with("icons/os/"));
        }
    }

    #[test]
    fn the_light_brands_get_a_dark_mark_and_the_rest_get_white() {
        // Tux is black on yellow, and OpenBSD's Puffy likewise.
        assert_eq!(HostOs::Linux.brand_foreground(), Some(0x00_0000));
        assert_eq!(HostOs::OpenBsd.brand_foreground(), Some(0x00_0000));
        // Everything else follows the usual white-on-brand treatment.
        assert_eq!(HostOs::Ubuntu.brand_foreground(), Some(0xFF_FFFF));
        assert_eq!(HostOs::Debian.brand_foreground(), Some(0xFF_FFFF));
        assert_eq!(HostOs::Windows.brand_foreground(), Some(0xFF_FFFF));
    }

    #[test]
    fn a_monochrome_mark_leaves_the_colour_to_the_theme() {
        assert_eq!(HostOs::MacOs.brand_color(), None);
        assert_eq!(HostOs::MacOs.brand_foreground(), None);
    }

    #[test]
    fn stored_spellings_and_icons_are_unique() {
        let mut spellings: Vec<_> = HostOs::ALL.iter().map(|os| os.as_str()).collect();
        spellings.sort_unstable();
        let count = spellings.len();
        spellings.dedup();
        assert_eq!(spellings.len(), count, "两个变体用了同一个存储拼写");
    }

    #[test]
    fn an_unknown_spelling_reads_as_undetected() {
        assert_eq!(HostOs::from_stored("plan9"), None);
        assert_eq!(HostOs::from_stored(""), None);
    }

    #[test]
    fn a_new_host_has_not_been_probed_yet() {
        let host = Host::new(
            HostId(1),
            HostDraft::new("s", "h", 22, "root", AuthKind::Password, None),
        );
        assert_eq!(host.os, None);
    }

    #[test]
    fn a_password_is_the_default_and_spellings_round_trip() {
        assert_eq!(AuthKind::default(), AuthKind::Password);
        for auth in [AuthKind::Password, AuthKind::NoPassword] {
            assert_eq!(AuthKind::from_stored(auth.as_str()), auth);
        }
        assert_eq!(AuthKind::from_stored("credential"), AuthKind::Password);
    }
}

/// The values the group form commits.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GroupDraft {
    pub name: SharedString,
    pub parent: Option<GroupId>,
}

impl GroupDraft {
    pub fn new(name: impl Into<SharedString>, parent: Option<GroupId>) -> Self {
        Self {
            name: name.into(),
            parent,
        }
    }
}

/// Where a group path such as `生产/数据库` puts a host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupPlan {
    Existing(Option<GroupId>),
    /// Into groups made for it: `names` one inside the other, the first
    /// under `parent`.
    Create {
        parent: Option<GroupId>,
        names: Vec<String>,
    },
}

/// Why a group path names no one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupPathError {
    /// A level between two slashes is empty, as in `生产//数据库`.
    EmptyLevel { path: String },
    /// Several groups have the same path, so it picks none of them.
    Ambiguous { count: usize, path: String },
}
