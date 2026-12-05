//! Xshell's sessions (`.xsh`): the protocol, address, port and user of each
//! SSH or Telnet one, its folder the group. Its passwords are encrypted for
//! the Windows account that saved them and its keys are in its own store:
//! neither is read, as for a session file a bastion host opens.

use std::path::{Path, PathBuf};

use super::super::xshell_session::value;
use super::{ImportCandidate, default_port, parse_port};
use crate::host::ProtocolKind;

/// Where Xshell 8, 7 or 6 keeps its sessions in `documents`: the newest
/// that is there, or 8's.
pub fn default_folder(documents: &Path) -> PathBuf {
    let sessions = |version: &str| {
        documents
            .join("NetSarang Computer")
            .join(version)
            .join("Xshell")
            .join("Sessions")
    };
    ["8", "7", "6"]
        .into_iter()
        .map(sessions)
        .find(|folder| folder.is_dir())
        .unwrap_or_else(|| sessions("8"))
}

/// The host in a session file named `name`, in `group`; `None` for one
/// that is neither SSH nor Telnet, or names no host.
pub fn parse(text: &str, name: String, group: String) -> Option<ImportCandidate> {
    let field = |section: &str, key: &str| {
        value(text, section, key)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    let protocol = match field("CONNECTION", "Protocol")?
        .to_ascii_uppercase()
        .as_str()
    {
        "SSH" => ProtocolKind::Ssh,
        "TELNET" => ProtocolKind::Telnet,
        _ => return None,
    };
    let address = field("CONNECTION", "Host")?.to_string();
    let port = field("CONNECTION", "Port")
        .and_then(parse_port)
        .unwrap_or_else(|| default_port(protocol));
    let user = field("CONNECTION:AUTHENTICATION", "UserName")
        .unwrap_or_default()
        .to_string();
    Some(ImportCandidate {
        name,
        group,
        protocol,
        address,
        port,
        user,
        identity: None,
        proxy_command: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(protocol: &str, port: &str, user: &str) -> String {
        format!(
            "[CONNECTION]\r\nPort={port}\r\nHost=10.0.0.5\r\nProtocol={protocol}\r\n\
             [CONNECTION:AUTHENTICATION]\r\nUserName={user}\r\nPassword=c2VjcmV0\r\nMethod=0\r\n"
        )
    }

    #[test]
    fn ssh_and_telnet_sessions_are_read_and_the_rest_left() {
        let host = parse(
            &session("SSH", "2222", "deploy"),
            "web".into(),
            "生产".into(),
        )
        .unwrap();
        assert_eq!(
            (host.name.as_str(), host.group.as_str(), host.protocol),
            ("web", "生产", ProtocolKind::Ssh)
        );
        assert_eq!(
            (host.address.as_str(), host.port, host.user.as_str()),
            ("10.0.0.5", 2222, "deploy")
        );
        let telnet = parse(&session("TELNET", "", ""), "sw".into(), String::new()).unwrap();
        assert_eq!(
            (telnet.protocol, telnet.port, telnet.user.as_str()),
            (ProtocolKind::Telnet, 23, "")
        );
        for other in ["RLOGIN", "SERIAL", "SFTP"] {
            assert_eq!(
                parse(&session(other, "22", ""), "x".into(), String::new()),
                None
            );
        }
        assert_eq!(
            parse("[CONNECTION]\nProtocol=SSH\n", "x".into(), String::new()),
            None
        );
    }

    #[test]
    fn the_newest_xshell_with_sessions_is_where_they_are() {
        let documents = tempfile::tempdir().unwrap();
        let root = documents.path().join("NetSarang Computer");
        assert_eq!(
            default_folder(documents.path()),
            root.join("8").join("Xshell").join("Sessions")
        );
        std::fs::create_dir_all(root.join("6").join("Xshell").join("Sessions")).unwrap();
        std::fs::create_dir_all(root.join("7").join("Xshell").join("Sessions")).unwrap();
        assert_eq!(
            default_folder(documents.path()),
            root.join("7").join("Xshell").join("Sessions")
        );
    }
}
