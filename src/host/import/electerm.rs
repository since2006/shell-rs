//! electerm 的「导出全部数据」JSON：`bookmarks` 是主机，`bookmarkGroups`
//! 用 `bookmarkIds` 收纳主机、`bookmarkGroupIds` 套分组。只取 SSH 和
//! Telnet 的地址、端口、用户名和分组；RDP、VNC 等其他会话不读。密码虽然
//! 在导出文件里是明文，按其他客户端的惯例不导入，连接时再输入。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{ImportCandidate, default_port, group_path, parse_port};
use crate::host::ProtocolKind;

#[derive(Debug, Deserialize)]
struct Export {
    #[serde(default)]
    bookmarks: Vec<Bookmark>,
    #[serde(default, rename = "bookmarkGroups")]
    bookmark_groups: Vec<Group>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Port {
    Number(u16),
    Text(String),
}

#[derive(Debug, Deserialize)]
struct Bookmark {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    host: String,
    #[serde(default)]
    port: Option<Port>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Group {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default, rename = "bookmarkIds")]
    bookmark_ids: Option<Vec<String>>,
    #[serde(default, rename = "bookmarkGroupIds")]
    parent_ids: Option<Vec<String>>,
}

/// The newest electerm export in `documents`, or the name electerm gives
/// it when exporting into that folder. The timestamped name is what electerm
/// actually writes; the plain one is a convenient drop-in.
pub fn default_file(documents: &Path) -> PathBuf {
    let plain = documents.join("electerm-all-data.json");
    std::fs::read_dir(documents)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name();
            if !path.is_file()
                || !name
                    .to_str()
                    .is_some_and(|name| name.ends_with("electerm-all-data.json"))
            {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, path))
        })
        .max_by_key(|(time, _)| *time)
        .map(|(_, path)| path)
        .unwrap_or(plain)
}

/// The bookmarks in `text`, in file order, or why it is no electerm export.
pub fn parse(text: &str) -> Result<Vec<ImportCandidate>, String> {
    let export: Export = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let groups: Vec<&Group> = export.bookmark_groups.iter().collect();
    let by_id: HashMap<&str, &Group> = groups
        .iter()
        .filter(|group| !group.id.is_empty())
        .map(|group| (group.id.as_str(), *group))
        .collect();
    Ok(export
        .bookmarks
        .iter()
        .filter_map(|bookmark| candidate(bookmark, &groups, &by_id))
        .collect())
}

fn candidate(
    bookmark: &Bookmark,
    groups: &[&Group],
    by_id: &HashMap<&str, &Group>,
) -> Option<ImportCandidate> {
    let protocol = match bookmark.kind.as_deref().unwrap_or("ssh") {
        "ssh" => ProtocolKind::Ssh,
        "telnet" => ProtocolKind::Telnet,
        _ => return None,
    };
    let address = bookmark.host.trim();
    if address.is_empty() {
        return None;
    }
    let port = match &bookmark.port {
        Some(Port::Number(port)) if *port != 0 => *port,
        Some(Port::Text(port)) => parse_port(port).unwrap_or_else(|| default_port(protocol)),
        _ => default_port(protocol),
    };
    Some(ImportCandidate {
        name: bookmark.title.trim().to_string(),
        group: group_of(&bookmark.id, groups, by_id),
        protocol,
        address: address.to_string(),
        port,
        user: bookmark
            .username
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string(),
        identity: None,
        proxy_command: None,
    })
}

/// The group path of a bookmark: its first group in file order, after the
/// names of the groups that contain that group. A broken parent chain or a
/// cycle stops there.
fn group_of(bookmark_id: &str, groups: &[&Group], by_id: &HashMap<&str, &Group>) -> String {
    let Some(group) = groups.iter().find(|group| {
        group
            .bookmark_ids
            .as_ref()
            .is_some_and(|ids| ids.iter().any(|id| id == bookmark_id))
    }) else {
        return String::new();
    };
    let mut names = vec![group.title.as_str()];
    let mut seen: HashSet<&str> = HashSet::new();
    seen.insert(group.id.as_str());
    let mut current = *group;
    while let Some(parent_id) = current
        .parent_ids
        .as_ref()
        .and_then(|parents| parents.first())
        .map(String::as_str)
    {
        if !seen.insert(parent_id) {
            break;
        }
        let Some(parent) = by_id.get(parent_id) else {
            break;
        };
        names.push(parent.title.as_str());
        current = parent;
    }
    group_path(&names.iter().rev().copied().collect::<Vec<_>>().join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_come_in_file_order_with_their_groups() {
        let candidates = parse(
            r#"{
                "bookmarks": [
                    {"id":"web","title":"web-01","host":"10.0.1.1","port":2222,"username":"deploy","type":"ssh"},
                    {"id":"switch","title":"","host":"10.0.1.2","username":"admin","type":"telnet"},
                    {"id":"remote","title":"remote","host":"10.0.1.3","type":"rdp"},
                    {"id":"empty","title":"root","host":"  ","type":"ssh"}
                ],
                "bookmarkGroups": [
                    {"id":"inner","title":"华东","bookmarkIds":["web"],"bookmarkGroupIds":["outer"]},
                    {"id":"outer","title":"生产","bookmarkIds":["switch"],"bookmarkGroupIds":[]}
                ]
            }"#,
        )
        .unwrap();
        assert_eq!(
            candidates
                .iter()
                .map(|candidate| (
                    candidate.name.as_str(),
                    candidate.group.as_str(),
                    candidate.protocol,
                    candidate.address.as_str(),
                    candidate.port,
                    candidate.user.as_str(),
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "web-01",
                    "生产/华东",
                    ProtocolKind::Ssh,
                    "10.0.1.1",
                    2222,
                    "deploy",
                ),
                ("", "生产", ProtocolKind::Telnet, "10.0.1.2", 23, "admin",),
            ]
        );
    }

    #[test]
    fn a_broken_export_is_reported() {
        assert!(parse("{not json").is_err());
    }

    #[test]
    fn the_newest_export_in_documents_is_the_default() {
        let documents = tempfile::tempdir().unwrap();
        let export = "2026-01-02-03-04-05-electerm-all-data.json";
        std::fs::write(documents.path().join(export), "{}").unwrap();
        let older = "2026-01-01-03-04-05-electerm-all-data.json";
        let older_path = documents.path().join(older);
        std::fs::write(&older_path, "{}").unwrap();
        let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&older_path)
            .unwrap()
            .set_modified(earlier)
            .unwrap();
        assert_eq!(default_file(documents.path()).file_name().unwrap(), export);
        assert_eq!(
            default_file(documents.path().join("missing").as_path())
                .file_name()
                .unwrap(),
            "electerm-all-data.json"
        );
    }
}
