//! 导出为 SSH 配置: saved SSH hosts as an OpenSSH config file, for `ssh`,
//! VS Code and the other clients that read one, and for 导入主机 to read
//! back.
//!
//! - Each SSH host is a `Host` block named by an alias made from its name:
//!   blanks and the characters a `Host` line treats as patterns become `-`,
//!   and a name taken twice gets `-2`, `-3`.
//! - Its group is a comment, [`GROUP_COMMENT`], which OpenSSH skips and
//!   the import reads: the file keeps the groups through a round trip.
//! - A key credential's file is the `IdentityFile`; a proxy command is the
//!   `ProxyCommand`; jump hosts are the `ProxyJump`, by their aliases, and
//!   are exported too when outside what was asked for, so the file works
//!   on its own. An HTTP or SOCKS proxy has no line of its own in OpenSSH:
//!   it is a comment.
//! - Passwords are never written. Telnet and serial hosts are no SSH hosts
//!   and are left out, and counted.

use std::collections::{HashMap, HashSet};

use super::{GroupId, Host, HostId, HostStore, ProtocolKind, ProxyKind, Route};

/// The comment that holds a host's group in its `Host` block, followed by
/// the group's path (`生产/华东`). Read back by the import: written in
/// files, so never changed.
pub const GROUP_COMMENT: &str = "# ShellRS group:";

/// The port OpenSSH uses when a block names none.
const SSH_PORT: u16 = 22;

/// What an export wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SshConfigExport {
    pub text: String,
    /// The `Host` blocks written.
    pub hosts: usize,
    /// Telnet and serial hosts asked for, which an SSH config cannot hold.
    pub left_out: usize,
    /// Hosts reached by an HTTP or SOCKS proxy, which is only a comment.
    pub proxied: usize,
}

/// What `ProxyJump`-less words the file says, in the user's language: the
/// header and the comment for a proxy.
pub struct ExportWords<'a> {
    pub header: &'a [String],
    pub proxy: &'a dyn Fn(ProxyKind, &str, u16) -> String,
}

/// The saved hosts an export of `group` (all of them for `None`) takes:
/// those in it and in the groups inside it, in the store's order.
pub fn hosts_to_export(store: &HostStore, group: Option<GroupId>) -> Vec<HostId> {
    store
        .hosts()
        .iter()
        .filter(|host| match group {
            None => true,
            Some(group) => host
                .group
                .is_some_and(|inside| is_within(store, inside, group)),
        })
        .map(|host| host.id)
        .collect()
}

/// Whether OpenSSH can name this host the way ShellRS reaches it: SSH, and
/// not through a JumpServer bastion, whose way is a connection token.
fn expressible(host: &Host) -> bool {
    host.protocol.kind() == ProtocolKind::Ssh && !host.behind_jumpserver()
}

/// Whether `group` is `ancestor` or inside it.
fn is_within(store: &HostStore, group: GroupId, ancestor: GroupId) -> bool {
    let mut next = Some(group);
    let mut seen = HashSet::new();
    while let Some(id) = next.filter(|id| seen.insert(*id)) {
        if id == ancestor {
            return true;
        }
        next = store.group(id).and_then(|group| group.parent);
    }
    false
}

/// The path of `group`: its name after those of the groups it is in.
fn group_path(store: &HostStore, group: GroupId) -> String {
    let mut names = Vec::new();
    let mut next = Some(group);
    let mut seen = HashSet::new();
    while let Some(id) = next.filter(|id| seen.insert(*id)) {
        let Some(group) = store.group(id) else { break };
        names.push(group.name.trim().to_string());
        next = group.parent;
    }
    names.reverse();
    names.join("/")
}

/// The config file for `ids`, with the jump hosts they go through.
pub fn ssh_config(store: &HostStore, ids: &[HostId], words: &ExportWords) -> SshConfigExport {
    let wanted: Vec<&Host> = ids.iter().filter_map(|id| store.saved_host(*id)).collect();
    let left_out = wanted.iter().filter(|host| !expressible(host)).count();
    let mut hosts: Vec<&Host> = wanted
        .into_iter()
        .filter(|host| expressible(host))
        .collect();
    // The jump hosts they go through, and theirs, so that every alias a
    // `ProxyJump` names is in the file.
    let mut taken: HashSet<HostId> = hosts.iter().map(|host| host.id).collect();
    let mut next = 0;
    while next < hosts.len() {
        if let Route::Jump(hops) = &hosts[next].route {
            for hop in hops.iter().flatten() {
                // A hop behind a bastion cannot be named in a `ProxyJump`.
                if let Some(host) = store.saved_host(*hop).filter(|host| expressible(host))
                    && taken.insert(host.id)
                {
                    hosts.push(host);
                }
            }
        }
        next += 1;
    }

    let mut aliases = HashMap::new();
    let mut used = HashSet::new();
    for host in &hosts {
        let base = alias(&host.name)
            .unwrap_or_else(|| alias(&host.address).unwrap_or_else(|| "host".to_string()));
        let mut name = base.clone();
        let mut count = 1;
        while !used.insert(name.to_lowercase()) {
            count += 1;
            name = format!("{base}-{count}");
        }
        aliases.insert(host.id, name);
    }

    let mut text = String::new();
    for line in words.header {
        text.push_str(&format!("# {line}\n"));
    }
    let mut proxied = 0;
    for host in &hosts {
        let login = store.login_of(host);
        text.push_str(&format!("\nHost {}\n", aliases[&host.id]));
        if let Some(group) = host.group.map(|group| group_path(store, group))
            && !group.is_empty()
        {
            text.push_str(&format!("  {GROUP_COMMENT} {group}\n"));
        }
        text.push_str(&format!("  HostName {}\n", host.address.trim()));
        if host.port != SSH_PORT {
            text.push_str(&format!("  Port {}\n", host.port));
        }
        if !login.user.is_empty() {
            text.push_str(&format!("  User {}\n", quoted(&login.user)));
        }
        if let Some(key) = &login.key_path {
            // `%` starts a token in an IdentityFile.
            let key = key.to_string_lossy().replace('%', "%%");
            text.push_str(&format!("  IdentityFile {}\n", quoted(&key)));
        }
        match &host.route {
            Route::Direct => {}
            Route::ProxyCommand(proxy) => {
                text.push_str(&format!("  ProxyCommand {}\n", proxy.command.trim()));
            }
            Route::Jump(hops) => {
                let names: Option<Vec<&str>> = hops
                    .iter()
                    .map(|hop| hop.and_then(|id| aliases.get(&id)).map(String::as_str))
                    .collect();
                // A jump host deleted (or no longer SSH) leaves the host
                // unable to connect in ShellRS too: no shorter route.
                if let Some(names) = names.filter(|names| !names.is_empty()) {
                    text.push_str(&format!("  ProxyJump {}\n", names.join(",")));
                }
            }
            Route::Proxy(proxy) => {
                proxied += 1;
                let said = (words.proxy)(proxy.kind, proxy.host.trim(), proxy.port);
                text.push_str(&format!("  # {said}\n"));
            }
            // Left out above: a host behind a bastion has no OpenSSH
            // spelling.
            Route::JumpServer(_) => {}
        }
    }
    SshConfigExport {
        text,
        hosts: hosts.len(),
        left_out,
        proxied,
    }
}

/// A `Host` alias for `name`: blanks, the characters a `Host` line reads
/// as patterns, quotes and `#` become `-`, runs of them one, none at the
/// ends. `None` when nothing is left.
fn alias(name: &str) -> Option<String> {
    let mut alias = String::new();
    for character in name.trim().chars() {
        let plain = !(character.is_whitespace()
            || character.is_control()
            || matches!(character, '*' | '?' | '!' | '#' | ',' | '"' | '\'' | '\\'));
        match plain {
            true => alias.push(character),
            false if !alias.ends_with('-') => alias.push('-'),
            false => {}
        }
    }
    let alias = alias.trim_matches('-');
    (!alias.is_empty()).then(|| alias.to_string())
}

/// A value as a config line takes it: in quotes when it has blanks.
fn quoted(value: &str) -> String {
    match value.contains(char::is_whitespace) {
        true => format!("\"{value}\""),
        false => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{
        AuthKind, CredentialDraft, CredentialKind, GroupDraft, HostDraft, Protocol,
        ProxyCommandSettings, ProxySettings, SerialSettings, TelnetSettings,
    };

    fn words() -> (Vec<String>, impl Fn(ProxyKind, &str, u16) -> String) {
        (
            vec!["Exported from ShellRS.".to_string()],
            |kind: ProxyKind, host: &str, port: u16| format!("proxy {kind:?} {host}:{port}"),
        )
    }

    fn export(store: &HostStore, ids: &[HostId]) -> SshConfigExport {
        let (header, proxy) = words();
        ssh_config(
            store,
            ids,
            &ExportWords {
                header: &header,
                proxy: &proxy,
            },
        )
    }

    fn host(name: &str, address: &str, port: u16, user: &str) -> HostDraft {
        HostDraft::new(name, address, port, user, AuthKind::NoPassword, None)
    }

    #[test]
    fn ssh_hosts_become_host_blocks_with_their_groups_keys_and_routes() {
        let mut store = HostStore::empty();
        let production = store.insert_group_unnotified(GroupDraft::new("生产", None));
        let east = store.insert_group_unnotified(GroupDraft::new("华东", Some(production)));
        let key = store.insert_credential_unnotified(
            CredentialDraft::new("deploy", CredentialKind::Key, "deploy")
                .with_key_path("/Users/me/my keys/deploy%1"),
        );
        let jump = store.insert_unnotified(host("跳板 机", "10.0.0.1", 22, "ops"));
        let mut web = host("web*01", "10.0.1.1", 2222, "");
        web.group = Some(east);
        web.credential = Some(key);
        web.route = Route::Jump(vec![Some(jump)]);
        let web = store.insert_unnotified(web);
        let mut db = host("db", "10.0.1.2", 22, "root");
        db.group = Some(production);
        db.route = Route::ProxyCommand(ProxyCommandSettings::new(
            "cloudflared access ssh --hostname %h",
        ));
        let db = store.insert_unnotified(db);
        let mut cache = host("db", "10.0.1.3", 22, "root");
        cache.route = Route::Proxy(ProxySettings::new(ProxyKind::Socks5, "proxy.local", 1080));
        let cache = store.insert_unnotified(cache);

        let exported = export(&store, &[web, db, cache]);
        assert_eq!(
            exported.text,
            "\
# Exported from ShellRS.

Host web-01
  # ShellRS group: 生产/华东
  HostName 10.0.1.1
  Port 2222
  User deploy
  IdentityFile \"/Users/me/my keys/deploy%%1\"
  ProxyJump 跳板-机

Host db
  # ShellRS group: 生产
  HostName 10.0.1.2
  User root
  ProxyCommand cloudflared access ssh --hostname %h

Host db-2
  HostName 10.0.1.3
  User root
  # proxy Socks5 proxy.local:1080

Host 跳板-机
  HostName 10.0.0.1
  User ops
"
        );
        // The jump host came along.
        assert_eq!(
            (exported.hosts, exported.left_out, exported.proxied),
            (4, 0, 1)
        );
    }

    #[test]
    fn telnet_and_serial_hosts_are_left_out_and_counted() {
        let mut store = HostStore::empty();
        let mut telnet = host("sw", "10.0.2.1", 23, "");
        telnet.protocol = Protocol::Telnet(TelnetSettings::default());
        let telnet = store.insert_unnotified(telnet);
        let mut serial = host("console", "/dev/ttyUSB0", 1, "");
        serial.protocol = Protocol::Serial(SerialSettings::default());
        let serial = store.insert_unnotified(serial);
        let exported = export(&store, &[telnet, serial]);
        assert_eq!((exported.hosts, exported.left_out), (0, 2));
        assert_eq!(exported.text, "# Exported from ShellRS.\n");
    }

    #[test]
    fn a_group_takes_the_groups_inside_it() {
        let mut store = HostStore::empty();
        let production = store.insert_group_unnotified(GroupDraft::new("生产", None));
        let east = store.insert_group_unnotified(GroupDraft::new("华东", Some(production)));
        let other = store.insert_group_unnotified(GroupDraft::new("开发", None));
        let mut inside = host("web", "10.0.1.1", 22, "root");
        inside.group = Some(east);
        let inside = store.insert_unnotified(inside);
        let mut outside = host("dev", "10.0.9.1", 22, "root");
        outside.group = Some(other);
        let outside = store.insert_unnotified(outside);
        let loose = store.insert_unnotified(host("loose", "10.0.9.2", 22, "root"));
        assert_eq!(hosts_to_export(&store, Some(production)), [inside]);
        assert_eq!(hosts_to_export(&store, None), [inside, outside, loose]);
    }

    #[test]
    fn aliases_are_names_a_host_line_reads_as_one() {
        assert_eq!(alias("web 01").as_deref(), Some("web-01"));
        assert_eq!(alias(" *db?, \"x\" ").as_deref(), Some("db-x"));
        assert_eq!(alias("生产#1").as_deref(), Some("生产-1"));
        assert_eq!(alias(" !* "), None);
    }
}
