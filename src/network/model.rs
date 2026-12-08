//! What 应用 › 网络 holds: which proxy ShellRS's own requests go through.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use gpui_kit::SharedString;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::i18n::t;

/// 应用 › 网络. This computer's own: networks differ, so it does not sync.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    /// 代理.
    pub proxy: ProxyMode,
    /// The server of 手动设置, kept while another choice is on. Its password
    /// is in the keychain.
    pub server: Option<ProxyServer>,
}

impl NetworkSettings {
    /// The proxy server requests go through, with 手动设置 on.
    pub fn manual(&self) -> Option<&ProxyServer> {
        self.server
            .as_ref()
            .filter(|server| self.proxy == ProxyMode::Manual && server.check().is_ok())
    }

    /// What is in force: 手动设置 without a server that can be used, as only
    /// a settings file edited by hand has it, follows the system.
    pub fn mode(&self) -> ProxyMode {
        match self.proxy {
            ProxyMode::Manual if self.manual().is_none() => ProxyMode::System,
            mode => mode,
        }
    }
}

/// 代理, stored by key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    /// 跟随系统: the system's HTTP and HTTPS proxy (macOS, Windows), or the
    /// environment's.
    #[default]
    System,
    /// 不使用代理.
    Off,
    /// 手动设置.
    Manual,
}

/// The kind of a proxy server, stored by key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyProtocol {
    #[default]
    Http,
    Socks5,
}

impl ProxyProtocol {
    /// Every kind, in the order the form lists them.
    pub const ALL: [ProxyProtocol; 2] = [ProxyProtocol::Http, ProxyProtocol::Socks5];

    pub fn label(self) -> SharedString {
        match self {
            Self::Http => t!("host.proxy_kind.http"),
            Self::Socks5 => t!("host.proxy_kind.socks5"),
        }
    }

    /// The scheme reqwest knows it by. `socks5h` leaves looking names up to
    /// the proxy: a computer without its own way out often cannot.
    fn scheme(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Socks5 => "socks5h",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxyServer {
    pub protocol: ProxyProtocol,
    /// A host name or an IP address, nothing more.
    pub host: String,
    pub port: u16,
    /// For a proxy that asks who it is for.
    pub user: Option<String>,
}

/// Why a proxy server cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyServerError {
    NoHost,
    /// More than a host name or an IP address: `http://…`, `host:port`.
    BadHost,
    BadPort,
}

impl ProxyServer {
    pub fn check(&self) -> Result<(), ProxyServerError> {
        if self.host.is_empty() {
            return Err(ProxyServerError::NoHost);
        }
        let is_name = self
            .host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'));
        if !is_name && self.host.parse::<Ipv6Addr>().is_err() {
            return Err(ProxyServerError::BadHost);
        }
        if self.port == 0 {
            return Err(ProxyServerError::BadPort);
        }
        self.url(None).map(|_| ())
    }

    /// `host:port`, an IPv6 address in brackets.
    fn authority(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// The proxy as reqwest takes it, with its login inside: never to be
    /// shown or logged.
    pub(super) fn url(&self, password: Option<&str>) -> Result<Url, ProxyServerError> {
        let address = format!("{}://{}", self.protocol.scheme(), self.authority());
        let mut url = Url::parse(&address).map_err(|_| ProxyServerError::BadHost)?;
        if let Some(user) = &self.user {
            url.set_username(user)
                .and_then(|()| url.set_password(password))
                .map_err(|()| ProxyServerError::BadHost)?;
        }
        Ok(url)
    }

    /// `HTTP 代理 · user@10.0.0.1:8080`, as the settings show it.
    pub fn summary(&self) -> SharedString {
        let address = match &self.user {
            Some(user) => format!("{user}@{}", self.authority()),
            None => self.authority(),
        };
        format!("{} · {address}", self.protocol.label()).into()
    }
}

/// Whether `target` is this computer or on its network, which a proxy set
/// by hand is not asked for: a NAS that syncs, a model served here. Only
/// the address itself is looked at, no name is looked up.
pub(super) fn is_local(target: &Url) -> bool {
    match target.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            // A name without a dot is the local network's.
            !name.contains('.')
                || [".localhost", ".local", ".lan", ".internal", ".home.arpa"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
        Some(Host::Ipv4(address)) => is_local_address(address.into()),
        Some(Host::Ipv6(address)) => is_local_address(address.into()),
        None => false,
    }
}

fn is_local_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_local_v4(address),
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(address) => is_local_v4(address),
            None => {
                address.is_loopback()
                    || address.is_unique_local()
                    || address.is_unicast_link_local()
            }
        },
    }
}

/// With 100.64.0.0/10, where Tailscale has its addresses.
fn is_local_v4(address: Ipv4Addr) -> bool {
    let [a, b, ..] = address.octets();
    address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || (a == 100 && (64..128).contains(&b))
}

#[cfg(test)]
mod tests {
    use super::{
        NetworkSettings, ProxyMode, ProxyProtocol, ProxyServer, ProxyServerError, is_local,
    };

    fn server(host: &str, port: u16) -> ProxyServer {
        ProxyServer {
            host: host.into(),
            port,
            ..ProxyServer::default()
        }
    }

    #[test]
    fn the_settings_file_spells_them_so() {
        let settings = NetworkSettings {
            proxy: ProxyMode::Manual,
            server: Some(ProxyServer {
                protocol: ProxyProtocol::Socks5,
                user: Some("me".into()),
                ..server("10.0.0.1", 1080)
            }),
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            json,
            r#"{"proxy":"manual","server":{"protocol":"socks5","host":"10.0.0.1","port":1080,"user":"me"}}"#
        );
        assert_eq!(
            serde_json::from_str::<NetworkSettings>(&json).unwrap(),
            settings
        );
        for (mode, key) in [(ProxyMode::System, "system"), (ProxyMode::Off, "off")] {
            assert_eq!(serde_json::to_string(&mode).unwrap(), format!("\"{key}\""));
        }
    }

    #[test]
    fn a_server_is_a_name_or_an_address_and_a_port() {
        for host in ["127.0.0.1", "proxy.example.com", "proxy_1", "fd00::1"] {
            assert_eq!(server(host, 8080).check(), Ok(()), "{host}");
        }
        assert_eq!(server("", 8080).check(), Err(ProxyServerError::NoHost));
        for host in ["http://proxy", "proxy:8080", "me@proxy", "a b", "proxy/"] {
            assert_eq!(
                server(host, 8080).check(),
                Err(ProxyServerError::BadHost),
                "{host}"
            );
        }
        assert_eq!(server("proxy", 0).check(), Err(ProxyServerError::BadPort));
    }

    #[test]
    fn manual_without_a_server_follows_the_system() {
        let mut settings = NetworkSettings {
            proxy: ProxyMode::Manual,
            server: None,
        };
        assert_eq!(settings.mode(), ProxyMode::System);
        settings.server = Some(server("", 1));
        assert_eq!(settings.mode(), ProxyMode::System);
        settings.server = Some(server("proxy", 8080));
        assert_eq!(settings.mode(), ProxyMode::Manual);
        // Kept, not used, while another choice is on.
        settings.proxy = ProxyMode::Off;
        assert_eq!(settings.manual(), None);
    }

    #[test]
    fn the_login_survives_the_url() {
        let server = ProxyServer {
            protocol: ProxyProtocol::Socks5,
            user: Some("corp\\me@x".into()),
            ..server("fd00::1", 1080)
        };
        let url = server.url(Some("p:@/ss %1")).unwrap();
        assert_eq!(url.scheme(), "socks5h");
        assert_eq!(url.host_str(), Some("[fd00::1]"));
        assert!(!url.as_str().contains("p:@/ss"), "escaped");
    }

    #[test]
    fn this_computer_and_its_network_are_local() {
        for address in [
            "http://localhost:11434",
            "http://127.0.0.1",
            "http://[::1]:8080",
            "https://192.168.1.10:5006/dav",
            "http://10.1.2.3",
            "http://172.31.0.1",
            "http://169.254.1.1",
            "http://100.100.1.1",
            "http://[fd00::1]",
            "http://[fe80::1]",
            "http://[::ffff:10.0.0.1]",
            "http://nas",
            "https://nas.local",
            "https://NAS.lan.",
        ] {
            assert!(is_local(&address.parse().unwrap()), "{address}");
        }
        for address in [
            "https://dl.shellrs.com",
            "https://dav.jianguoyun.com/dav",
            "http://172.32.0.1",
            "http://100.128.0.1",
            "http://8.8.8.8",
            "http://[2606:4700::1]",
        ] {
            assert!(!is_local(&address.parse().unwrap()), "{address}");
        }
    }
}
