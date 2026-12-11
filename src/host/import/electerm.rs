//! electerm's export of all its data: one JSON file with the `bookmarks`,
//! the hosts, and the `bookmarkGroups`. A group lists the ids of its
//! bookmarks in `bookmarkIds` and of the groups inside it in
//! `bookmarkGroupIds`, so a group's parent is the group that lists it, as
//! electerm's own tree reads them (`bookmark-group-tree.js`). Only SSH and
//! Telnet bookmarks are read, their address, port, username and group;
//! RDP, VNC and the other sessions are not. The export holds passwords in
//! cleartext, but as with the other clients they are not imported: they are
//! entered when connecting.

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
    /// The groups inside this one, not the one it is in.
    #[serde(default, rename = "bookmarkGroupIds")]
    child_ids: Option<Vec<String>>,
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
    // Each group's parent: the first group, in file order, that lists it,
    // as electerm's `findBookmarkGroupParent` finds it.
    let mut parents: HashMap<&str, &Group> = HashMap::new();
    for group in &export.bookmark_groups {
        for child in group.child_ids.iter().flatten() {
            if !child.is_empty() {
                parents.entry(child.as_str()).or_insert(group);
            }
        }
    }
    Ok(export
        .bookmarks
        .iter()
        .filter_map(|bookmark| candidate(bookmark, &export.bookmark_groups, &parents))
        .collect())
}

fn candidate(
    bookmark: &Bookmark,
    groups: &[Group],
    parents: &HashMap<&str, &Group>,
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
        group: group_of(&bookmark.id, groups, parents),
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

/// The group path of a bookmark: its first group in file order (as
/// electerm's `findBookmarkGroupId`), after the names of the groups it is
/// in, outermost first. Groups inside one another in a loop, which electerm
/// breaks when it shows them, stop before the path repeats.
fn group_of(bookmark_id: &str, groups: &[Group], parents: &HashMap<&str, &Group>) -> String {
    if bookmark_id.is_empty() {
        return String::new();
    }
    let Some(group) = groups.iter().find(|group| {
        group
            .bookmark_ids
            .iter()
            .flatten()
            .any(|id| id == bookmark_id)
    }) else {
        return String::new();
    };
    let mut names = vec![group.title.as_str()];
    let mut seen = HashSet::from([group.id.as_str()]);
    let mut current = group;
    while let Some(parent) = parents.get(current.id.as_str()) {
        if !seen.insert(parent.id.as_str()) {
            break;
        }
        names.push(parent.title.as_str());
        current = parent;
    }
    names.reverse();
    group_path(&names.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A group lists the groups inside it in `bookmarkGroupIds`: 华东 is
    /// inside 生产 here, though it comes first in the file.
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
                    {"id":"inner","title":"华东","bookmarkIds":["web"],"bookmarkGroupIds":[]},
                    {"id":"outer","title":"生产","bookmarkIds":["switch"],"bookmarkGroupIds":["inner"]}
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

    /// Three levels, each group listed by the one it is in; a bookmark in
    /// no group has none.
    #[test]
    fn nested_groups_read_from_the_outermost() {
        let candidates = parse(
            r#"{
                "bookmarks": [
                    {"id":"db","title":"db-01","host":"10.0.2.1","type":"ssh"},
                    {"id":"loose","title":"loose","host":"10.0.2.2","type":"ssh"}
                ],
                "bookmarkGroups": [
                    {"id":"top","title":"生产","bookmarkIds":[],"bookmarkGroupIds":["mid"]},
                    {"id":"mid","title":"华东","bookmarkIds":[],"bookmarkGroupIds":["leaf"]},
                    {"id":"leaf","title":"数据库","bookmarkIds":["db"],"bookmarkGroupIds":[]}
                ]
            }"#,
        )
        .unwrap();
        assert_eq!(
            candidates
                .iter()
                .map(|candidate| candidate.group.as_str())
                .collect::<Vec<_>>(),
            ["生产/华东/数据库", ""]
        );
    }

    /// Groups inside one another in a loop give a path that stops before
    /// it repeats, rather than never ending.
    #[test]
    fn a_loop_of_groups_stops_before_it_repeats() {
        let candidates = parse(
            r#"{
                "bookmarks": [{"id":"web","title":"web","host":"10.0.3.1"}],
                "bookmarkGroups": [
                    {"id":"a","title":"A","bookmarkIds":["web"],"bookmarkGroupIds":["b"]},
                    {"id":"b","title":"B","bookmarkIds":[],"bookmarkGroupIds":["a"]}
                ]
            }"#,
        )
        .unwrap();
        assert_eq!(candidates[0].group, "B/A");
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
