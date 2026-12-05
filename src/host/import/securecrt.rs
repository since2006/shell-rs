//! SecureCRT's sessions: a `.ini` file each in its `Sessions` folder, its
//! folders the groups, its name the session's. A line is typed and its
//! name quoted: `S:"Hostname"=…` is text and `D:"[SSH2] Port"=00000016` a
//! number in hex. SSH2, SSH1 and Telnet sessions are read; the others
//! (serial, RDP, …) are not, nor the passwords, which are encrypted.

use std::path::{Path, PathBuf};

use super::{ImportCandidate, Places, default_port, usable_identity};
use crate::host::ProtocolKind;

/// Where SecureCRT keeps its sessions on this system.
pub fn default_folder(places: &Places) -> PathBuf {
    if cfg!(windows) {
        places
            .config
            .join("VanDyke")
            .join("Config")
            .join("Sessions")
    } else if cfg!(target_os = "macos") {
        places
            .config
            .join("VanDyke")
            .join("SecureCRT")
            .join("Config")
            .join("Sessions")
    } else {
        places
            .home
            .join(".vandyke")
            .join("SecureCRT")
            .join("Config")
            .join("Sessions")
    }
}

/// The host in a session file named `name`, in `group`; `None` for a file
/// that is no session (a folder's settings, the defaults), or one neither
/// SSH nor Telnet.
pub fn parse(text: &str, name: String, group: String, ssh_dir: &Path) -> Option<ImportCandidate> {
    if name.eq_ignore_ascii_case("__FolderData__")
        || (group.is_empty() && name.eq_ignore_ascii_case("Default"))
    {
        return None;
    }
    let field = |kind: char, key: &str| {
        let prefix = format!("{kind}:\"{key}\"=");
        text.lines()
            .find_map(|line| line.trim_start().strip_prefix(&prefix))
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    let protocol = field('S', "Protocol Name")?.to_ascii_uppercase();
    let (protocol, port_key) = match protocol.as_str() {
        "SSH2" => (ProtocolKind::Ssh, "[SSH2] Port"),
        "SSH1" => (ProtocolKind::Ssh, "[SSH1] Port"),
        "TELNET" => (ProtocolKind::Telnet, "Port"),
        _ => return None,
    };
    let address = field('S', "Hostname")?.to_string();
    let port = field('D', port_key)
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port != 0)
        .unwrap_or_else(|| default_port(protocol));
    let user = field('S', "Username").unwrap_or_default().to_string();
    let identity = field('S', "Identity Filename V2")
        .filter(|_| protocol == ProtocolKind::Ssh)
        .and_then(|value| private_key(value, ssh_dir));
    Some(ImportCandidate {
        name,
        group,
        protocol,
        address,
        port,
        user,
        identity,
        proxy_command: None,
    })
}

/// The private key an identity setting names: `path::rawkey` and the like,
/// the path often the public half's, `….pub`, beside the private one.
fn private_key(value: &str, ssh_dir: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(value.split("::").next()?.trim());
    let private = match path.extension().is_some_and(|extension| extension == "pub") {
        true => path.with_extension(""),
        false => path,
    };
    usable_identity(&private, ssh_dir).then_some(private)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(protocol: &str, port: Option<(&str, &str)>, identity: Option<&Path>) -> String {
        let mut text = format!(
            "S:\"Protocol Name\"={protocol}\r\nS:\"Hostname\"=10.0.0.7\r\nS:\"Username\"=ops\r\n\
             S:\"Password V2\"=02:abcdef\r\n"
        );
        if let Some((key, value)) = port {
            text.push_str(&format!("D:\"{key}\"={value}\r\n"));
        }
        if let Some(identity) = identity {
            text.push_str(&format!(
                "S:\"Identity Filename V2\"={}::rawkey\r\n",
                identity.display()
            ));
        }
        text
    }

    #[test]
    fn ssh_and_telnet_sessions_are_read_with_ports_in_hex() {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        std::fs::write(ssh.join("ops"), "key").unwrap();
        std::fs::write(ssh.join("ops.pub"), "public").unwrap();

        let host = parse(
            &session(
                "SSH2",
                Some(("[SSH2] Port", "000008ae")),
                Some(&ssh.join("ops.pub")),
            ),
            "web".into(),
            "生产/华东".into(),
            &ssh,
        )
        .unwrap();
        assert_eq!(
            (
                host.name.as_str(),
                host.group.as_str(),
                host.protocol,
                host.port
            ),
            ("web", "生产/华东", ProtocolKind::Ssh, 2222)
        );
        assert_eq!(
            (host.address.as_str(), host.user.as_str()),
            ("10.0.0.7", "ops")
        );
        // The public half named, the private one used.
        assert_eq!(host.identity.as_deref(), Some(&*ssh.join("ops")));

        let telnet = parse(
            &session("Telnet", Some(("Port", "00000017")), None),
            "sw".into(),
            String::new(),
            &ssh,
        )
        .unwrap();
        assert_eq!((telnet.protocol, telnet.port), (ProtocolKind::Telnet, 23));
        let ssh1 = parse(
            &session("SSH1", None, None),
            "old".into(),
            String::new(),
            &ssh,
        )
        .unwrap();
        assert_eq!((ssh1.protocol, ssh1.port), (ProtocolKind::Ssh, 22));
        assert_eq!(
            parse(
                &session("Serial", None, None),
                "com".into(),
                String::new(),
                &ssh
            ),
            None
        );
    }

    #[test]
    fn folder_settings_and_the_defaults_are_no_sessions() {
        let ssh = Path::new("/nowhere/.ssh");
        let text = session("SSH2", None, None);
        assert_eq!(
            parse(&text, "__FolderData__".into(), "生产".into(), ssh),
            None
        );
        assert_eq!(parse(&text, "Default".into(), String::new(), ssh), None);
        // A session of that name in a folder is one.
        assert!(parse(&text, "Default".into(), "生产".into(), ssh).is_some());
    }
}
