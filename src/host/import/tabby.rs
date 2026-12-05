//! Tabby's `config.yaml`: its SSH and Telnet profiles, each in its group.
//! Groups are listed under `groups`, inside one another by
//! `parentGroupId`, and named in a profile by their id; older versions
//! wrote the group's name in the profile itself. Templates and Tabby's
//! built-in profiles are no hosts. Passwords are in Tabby's vault or the
//! system keychain and a jump host is another profile: neither is read, as
//! `ProxyJump` is not from `~/.ssh/config`. The fields are as Tabby's
//! source declares them (`tabby-core`'s `Profile` and `ProfileGroup`,
//! `tabby-ssh`'s `SSHProfileOptions`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use yaml_rust2::{Yaml, YamlLoader};

use super::{ImportCandidate, default_port, group_path, home_of, parse_port, usable_identity};
use crate::host::ProtocolKind;

/// Whom Tabby logs in as when a profile names no user.
const TABBY_USER: &str = "root";

/// The profiles in `text`, or why it is no YAML.
pub fn parse(text: &str, ssh_dir: &Path) -> Result<Vec<ImportCandidate>, String> {
    let documents = YamlLoader::load_from_str(text).map_err(|error| error.to_string())?;
    let Some(config) = documents.first() else {
        return Ok(Vec::new());
    };
    let groups: HashMap<&str, Group> = config["groups"]
        .as_vec()
        .into_iter()
        .flatten()
        .filter_map(|group| {
            let name = group["name"].as_str()?;
            let parent = group["parentGroupId"].as_str();
            Some((group["id"].as_str()?, Group { name, parent }))
        })
        .collect();
    let home = home_of(ssh_dir);
    Ok(config["profiles"]
        .as_vec()
        .into_iter()
        .flatten()
        .filter_map(|profile| candidate(profile, &groups, &home, ssh_dir))
        .collect())
}

/// A group of profiles: its name, and the group it is in.
struct Group<'a> {
    name: &'a str,
    parent: Option<&'a str>,
}

/// The path of the group `id`: its name after those of the groups it is in.
fn group_path_of(id: &str, groups: &HashMap<&str, Group>) -> String {
    let mut names = Vec::new();
    let mut next = Some(id);
    // A loop of parents ends somewhere.
    while let Some(id) = next.filter(|_| names.len() < super::MAX_FOLDER_DEPTH) {
        let Some(group) = groups.get(id) else { break };
        names.push(group.name);
        next = group.parent;
    }
    names.reverse();
    group_path(&names.join("/"))
}

fn candidate(
    profile: &Yaml,
    groups: &HashMap<&str, Group>,
    home: &Path,
    ssh_dir: &Path,
) -> Option<ImportCandidate> {
    if profile["isTemplate"].as_bool() == Some(true) || profile["isBuiltin"].as_bool() == Some(true)
    {
        return None;
    }
    let protocol = match profile["type"].as_str()? {
        "ssh" => ProtocolKind::Ssh,
        "telnet" => ProtocolKind::Telnet,
        _ => return None,
    };
    let options = &profile["options"];
    let address = text(&options["host"])?;
    let port = match &options["port"] {
        Yaml::Integer(port) => u16::try_from(*port).ok().filter(|port| *port != 0),
        Yaml::String(port) => parse_port(port.trim()),
        _ => None,
    }
    .unwrap_or_else(|| default_port(protocol));
    let ssh = protocol == ProtocolKind::Ssh;
    let user = text(&options["user"]).unwrap_or_else(|| match ssh {
        true => TABBY_USER.to_string(),
        false => String::new(),
    });
    let group = match text(&profile["group"]) {
        Some(group) if groups.contains_key(group.as_str()) => group_path_of(&group, groups),
        // An older Tabby's group, by its name; an id no group has is none.
        Some(group) if groups.is_empty() => group_path(&group),
        _ => String::new(),
    };
    let identity = options["privateKeys"]
        .as_vec()
        .filter(|_| ssh)
        .into_iter()
        .flatten()
        .filter_map(Yaml::as_str)
        // Tabby fills in the host and the user, as OpenSSH does.
        .map(|key| key.replace("%h", &address).replace("%r", &user))
        .filter_map(|key| key_file(&key, home))
        .find(|path| usable_identity(path, ssh_dir));
    let proxy_command = text(&options["proxyCommand"]).filter(|_| ssh);
    Some(ImportCandidate {
        name: text(&profile["name"]).unwrap_or_else(|| address.clone()),
        group,
        protocol,
        address,
        port,
        user,
        identity,
        proxy_command,
    })
}

/// A key file a profile names: a path, `~/…`, or a `file://` address.
/// Keys kept in Tabby's vault (`vault://…`) are not files.
fn key_file(key: &str, home: &Path) -> Option<PathBuf> {
    let key = key.trim();
    if key.starts_with("file://") {
        return url::Url::parse(key).ok()?.to_file_path().ok();
    }
    if key.is_empty() || key.contains("://") {
        return None;
    }
    Some(match key.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(key),
    })
}

fn text(value: &Yaml) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home with a key of its own in `.ssh`.
    fn home() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        let key = ssh.join("deploy");
        std::fs::write(&key, "key").unwrap();
        (home, ssh, key)
    }

    fn found(text: &str, ssh: &Path) -> Vec<(String, String, ProtocolKind, String, u16, String)> {
        parse(text, ssh)
            .unwrap()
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
            .collect()
    }

    #[test]
    fn ssh_and_telnet_profiles_come_with_their_groups() {
        let (_home, ssh, key) = home();
        let key = url::Url::from_file_path(&key).unwrap();
        let text = format!(
            r#"version: 3
profiles:
  - type: ssh
    name: web-01
    group: 3f2a9c1e-prod
    id: ssh:custom:web-01:1
    options:
      host: 10.0.0.1
      user: deploy
      privateKeys:
        - vault://ssh-key/deploy
        - {key}
  - type: ssh
    name: db
    options:
      host: db.example.com
      port: 2222
      proxyCommand: cloudflared access ssh --hostname %h
  - type: telnet
    name: 交换机
    group: 3f2a9c1e-prod
    options:
      host: 192.168.1.1
  - type: serial
    name: console
    options:
      port: /dev/ttyUSB0
  - type: local
    name: zsh
  - type: ssh
    name: no address
    options:
      user: root
groups:
  - id: 3f2a9c1e-prod
    name: 生产/华东
"#
        );
        assert_eq!(
            found(&text, &ssh),
            [
                (
                    "web-01".into(),
                    "生产/华东".into(),
                    ProtocolKind::Ssh,
                    "10.0.0.1".into(),
                    22,
                    "deploy".into()
                ),
                (
                    "db".into(),
                    "".into(),
                    ProtocolKind::Ssh,
                    "db.example.com".into(),
                    2222,
                    "root".into()
                ),
                (
                    "交换机".into(),
                    "生产/华东".into(),
                    ProtocolKind::Telnet,
                    "192.168.1.1".into(),
                    23,
                    "".into()
                ),
            ]
        );
        let hosts = parse(&text, &ssh).unwrap();
        assert_eq!(hosts[0].identity.as_deref(), Some(&*ssh.join("deploy")));
        assert_eq!(
            hosts[1].proxy_command.as_deref(),
            Some("cloudflared access ssh --hostname %h")
        );
        assert_eq!(hosts[2].identity, None);
    }

    #[test]
    fn an_older_tabby_names_the_group_and_keys_by_path() {
        let (_home, ssh, _) = home();
        let text = "profiles:\n  - type: ssh\n    name: web\n    group: Legacy\n    options:\n      host: web.example.com\n      privateKeys: [\"~/.ssh/deploy\", \"~/.ssh/missing\"]\n";
        let hosts = parse(text, &ssh).unwrap();
        assert_eq!(hosts[0].group, "Legacy");
        assert_eq!(hosts[0].identity.as_deref(), Some(&*ssh.join("deploy")));
        // A group id that no group has is no group.
        let text = format!("{text}groups:\n  - id: other\n    name: Other\n");
        assert_eq!(parse(&text, &ssh).unwrap()[0].group, "");
    }

    #[test]
    fn groups_nest_and_templates_and_built_ins_are_no_hosts() {
        let (_home, ssh, _) = home();
        std::fs::write(ssh.join("10.0.0.9.key"), "key").unwrap();
        let text = "\
profiles:
  - type: ssh
    name: web
    group: east
    options:
      host: 10.0.0.9
      privateKeys: [\"~/.ssh/%h.key\"]
  - type: ssh
    name: template
    isTemplate: true
    options:
      host: 10.0.0.10
  - type: telnet
    name: Telnet session
    isBuiltin: true
    options:
      host: 10.0.0.11
groups:
  - id: east
    name: 华东
    parentGroupId: prod
  - id: prod
    name: 生产
  - id: loop-a
    name: A
    parentGroupId: loop-b
  - id: loop-b
    name: B
    parentGroupId: loop-a
";
        let hosts = parse(text, &ssh).unwrap();
        assert_eq!(hosts.len(), 1, "{hosts:?}");
        assert_eq!(hosts[0].group, "生产/华东");
        assert_eq!(
            hosts[0].identity.as_deref(),
            Some(&*ssh.join("10.0.0.9.key"))
        );
        let groups: HashMap<&str, Group> = [
            (
                "a",
                Group {
                    name: "A",
                    parent: Some("b"),
                },
            ),
            (
                "b",
                Group {
                    name: "B",
                    parent: Some("a"),
                },
            ),
        ]
        .into_iter()
        .collect();
        // A loop of parents still ends.
        assert!(group_path_of("a", &groups).split('/').count() <= super::super::MAX_FOLDER_DEPTH);
    }

    #[test]
    fn what_is_no_yaml_says_why() {
        let (_home, ssh, _) = home();
        assert!(parse("profiles: [unclosed", &ssh).is_err());
        assert_eq!(parse("", &ssh), Ok(Vec::new()));
        assert_eq!(parse("version: 3\n", &ssh), Ok(Vec::new()));
    }
}
