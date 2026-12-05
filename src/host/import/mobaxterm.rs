//! MobaXterm's sessions, as `MobaXterm.ini` keeps them and its export
//! (`.mxtsessions`) writes them: a section per folder, `[Bookmarks]`,
//! `[Bookmarks_1]` and on, its path in `SubRep` (`Prod\East`), then a line
//! per session, `name=[; logout]#icon#type%host%port%user%…#…`. MobaXterm
//! documents none of it; the fields are as reverse-engineered in
//! <https://gist.github.com/Ruzgfpegk/ab597838e4abbe8de30d7224afd062ea>.
//! Type 0 is SSH, its key file the 15th field; 1 is Telnet, the next in
//! MobaXterm's list of kinds (RDP is 4, VNC 5, SFTP 7, as documented), its
//! fields other than host and port unknown. The others (RDP, VNC, FTP,
//! serial, …) are not hosts ShellRS keeps; nor are jump hosts read, as
//! from `~/.ssh/config`. Passwords are in MobaXterm's own encrypted store
//! and not read.

use std::path::{Path, PathBuf};

use super::{ImportCandidate, default_port, group_path, parse_port, usable_identity};
use crate::host::ProtocolKind;

/// Where an SSH session's key file is among its fields.
const KEY_FIELD: usize = 14;

/// The SSH and Telnet sessions in `text`, in the order it lists them.
pub fn parse(text: &str, ssh_dir: &Path) -> Vec<ImportCandidate> {
    let mut found = Vec::new();
    let mut bookmarks = false;
    let mut group = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            let section = section.trim().to_ascii_lowercase();
            bookmarks = section == "bookmarks" || section.starts_with("bookmarks_");
            group.clear();
            continue;
        }
        if !bookmarks {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.eq_ignore_ascii_case("SubRep") {
            group = group_path(value);
        } else if let Some(host) = session(key, value.trim(), &group, ssh_dir) {
            found.push(host);
        }
    }
    found
}

/// A session line's host: `[; logout]#icon#type%host%port%user%…#…`.
fn session(name: &str, value: &str, group: &str, ssh_dir: &Path) -> Option<ImportCandidate> {
    let mut parts = value.split('#');
    // Empty, or `; logout`; then the icon's number.
    parts.next()?;
    parts.next()?.trim().parse::<u32>().ok()?;
    let fields: Vec<&str> = parts.next()?.split('%').map(str::trim).collect();
    let protocol = match *fields.first()? {
        "0" => ProtocolKind::Ssh,
        "1" => ProtocolKind::Telnet,
        _ => return None,
    };
    let address = fields.get(1).filter(|address| !address.is_empty())?;
    let port = fields
        .get(2)
        .and_then(|port| parse_port(port))
        .unwrap_or_else(|| default_port(protocol));
    let ssh = protocol == ProtocolKind::Ssh;
    let user = fields.get(3).filter(|_| ssh).copied().unwrap_or_default();
    let identity = fields
        .get(KEY_FIELD)
        .filter(|_| ssh)
        .and_then(|key| key_file(key))
        .filter(|path| usable_identity(path, ssh_dir));
    Some(ImportCandidate {
        name: match name {
            "" => address.to_string(),
            name => name.to_string(),
        },
        group: group.to_string(),
        protocol,
        address: address.to_string(),
        port,
        user: user.to_string(),
        identity,
        proxy_command: None,
    })
}

/// A key file as MobaXterm writes it: drive C as `_CurrentDrive_`.
fn key_file(key: &str) -> Option<PathBuf> {
    (!key.is_empty()).then(|| PathBuf::from(key.replace("_CurrentDrive_", "C")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "[Misc]\r\nAutoSave=1\r\n\
        [Bookmarks]\r\nSubRep=\r\nImgNum=42\r\n\
        web-01=#109#0%10.0.0.1%22%deploy%%-1%-1%%%%%0%0%0%%%-1%0%0%0%%1080%%0%0%1#MobaFont%10%0%0%-1%15%236,236,236%30,30,30%180,180,192%0%-1%0%%xterm%-1%0%_Std_Colors_0_%80%24%0%1%-1%<none>%%0%0%-1#0# #-1\r\n\
        桌面=#91#4%10.0.0.9%3389%admin%0%-1%-1#MobaFont#0# #-1\r\n\
        [Bookmarks_1]\r\nSubRep=生产\\华东\r\nImgNum=41\r\n\
        交换机=#98#1%192.168.1.1%%%%2%%%%%0%0%%1080%#MobaFont%10#0# #-1\r\n\
        db=#109#0%db.example.com%2222%%%-1%-1#MobaFont#0# #-1\r\n\
        [Bookmarks_2]\r\nSubRep=空的\r\nImgNum=41\r\n";

    fn parse(text: &str) -> Vec<ImportCandidate> {
        super::parse(text, Path::new("/nowhere/.ssh"))
    }

    #[test]
    fn ssh_and_telnet_sessions_come_with_their_folders() {
        let hosts: Vec<_> = parse(INI)
            .into_iter()
            .map(|host| {
                (
                    host.name,
                    host.group,
                    host.protocol,
                    host.address,
                    host.port,
                    host.user,
                )
            })
            .collect();
        assert_eq!(
            hosts,
            [
                (
                    "web-01".into(),
                    "".into(),
                    ProtocolKind::Ssh,
                    "10.0.0.1".into(),
                    22,
                    "deploy".into()
                ),
                (
                    "交换机".into(),
                    "生产/华东".into(),
                    ProtocolKind::Telnet,
                    "192.168.1.1".into(),
                    23,
                    "".into()
                ),
                (
                    "db".into(),
                    "生产/华东".into(),
                    ProtocolKind::Ssh,
                    "db.example.com".into(),
                    2222,
                    "".into()
                ),
            ]
        );
    }

    #[test]
    fn a_session_that_logs_out_and_one_with_a_key_file_are_read() {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        let key = ssh.join("deploy");
        std::fs::write(&key, "key").unwrap();
        let mut fields = vec!["0", "10.0.0.1", "22", "deploy"];
        fields.resize(KEY_FIELD, "");
        let key_text = key.to_string_lossy().into_owned();
        fields.push(&key_text);
        let text = format!(
            "[Bookmarks]\r\nweb=; logout#109#{}#MobaFont#0# #-1\r\n\
             sw=#98#1%10.0.0.2%2323%2%%#MobaFont#0# #-1\r\n",
            fields.join("%")
        );
        let hosts = super::parse(&text, &ssh);
        assert_eq!(hosts.len(), 2, "{hosts:?}");
        assert_eq!(
            (hosts[0].name.as_str(), hosts[0].user.as_str()),
            ("web", "deploy")
        );
        assert_eq!(hosts[0].identity.as_deref(), Some(key.as_path()));
        // Telnet's fields after the port are not known: no user from them.
        assert_eq!((hosts[1].port, hosts[1].user.as_str()), (2323, ""));
        assert_eq!(
            key_file("_CurrentDrive_:\\Keys\\id"),
            Some(PathBuf::from("C:\\Keys\\id"))
        );
    }

    #[test]
    fn lines_outside_the_bookmarks_are_no_sessions() {
        assert!(parse("[Misc]\nweb=#109#0%10.0.0.1%22%root%#x\n").is_empty());
        assert!(
            parse(
                "[Bookmarks]\nweb=not a session\nempty=#109#0%%22%root#x\nicon=#abc#0%h%22%u#x\n"
            )
            .is_empty()
        );
    }
}
