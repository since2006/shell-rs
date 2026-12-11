//! electerm's export of all its data: one JSON file with the `bookmarks`,
//! the hosts, and the `bookmarkGroups`. A group lists the ids of its
//! bookmarks in `bookmarkIds` and of the groups inside it in
//! `bookmarkGroupIds`, so a group's parent is the group that lists it, as
//! electerm's own tree reads them (`bookmark-group-tree.js`). A bookmark
//! electerm has in no group of the user's is in its 默认 group, which is
//! no group here. Only SSH and
//! Telnet bookmarks are read, their address, port, username and group;
//! RDP, VNC and the other sessions are not. The export holds passwords in
//! cleartext, but as with the other clients they are not imported: they are
//! entered when connecting.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Deserialize;

use super::{ImportCandidate, Places, default_port, group_path, parse_port};
use crate::host::ProtocolKind;

/// The id of electerm's 默认 group (`defaultBookmarkGroupId`), which it
/// keeps outermost whatever lists it, and which is named in the language
/// electerm had when it made it. A bookmark there is in no group here.
const DEFAULT_GROUP: &str = "default";

/// The end of the name electerm gives an export of all its data, after the
/// time it was made.
const EXPORT_NAME: &str = "electerm-all-data.json";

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

/// The newest electerm export in Documents, Downloads or on the desktop:
/// electerm asks where to save each one, and these are where it most likely
/// went. Without one, the name in Documents, for the dialog to say there is
/// none and offer to choose the file.
pub fn default_file(places: &Places) -> PathBuf {
    [&places.documents, &places.downloads, &places.desktop]
        .into_iter()
        .flat_map(|folder| exports_in(folder))
        .max_by_key(|(time, _)| *time)
        .map(|(_, path)| path)
        .unwrap_or_else(|| places.documents.join(EXPORT_NAME))
}

/// The electerm exports in `folder`, with when each was last written. The
/// name electerm gives one is the time it was made, then [`EXPORT_NAME`].
fn exports_in(folder: &Path) -> impl Iterator<Item = (SystemTime, PathBuf)> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file()
                || !entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.ends_with(EXPORT_NAME))
            {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, path))
        })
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
/// in, outermost first. electerm's 默认 group is no group: a bookmark in it
/// has none, and a group inside it starts the path. Groups inside one
/// another in a loop, which electerm breaks when it shows them, stop
/// before the path repeats.
fn group_of(bookmark_id: &str, groups: &[Group], parents: &HashMap<&str, &Group>) -> String {
    if bookmark_id.is_empty() {
        return String::new();
    }
    let mut current = groups.iter().find(|group| {
        group
            .bookmark_ids
            .iter()
            .flatten()
            .any(|id| id == bookmark_id)
    });
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    while let Some(group) =
        current.filter(|group| group.id != DEFAULT_GROUP && seen.insert(group.id.as_str()))
    {
        names.push(group.title.as_str());
        current = parents.get(group.id.as_str()).copied();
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

    /// electerm's 默认 group is no group: a bookmark in it has none, and a
    /// group inside it starts the path.
    #[test]
    fn the_default_group_is_no_group() {
        let candidates = parse(
            r#"{
                "bookmarks": [
                    {"id":"web","title":"web","host":"10.0.4.1","type":"ssh"},
                    {"id":"db","title":"db","host":"10.0.4.2","type":"ssh"}
                ],
                "bookmarkGroups": [
                    {"id":"default","title":"默认","bookmarkIds":["web"],"bookmarkGroupIds":["lab"]},
                    {"id":"lab","title":"测试","bookmarkIds":["db"],"bookmarkGroupIds":[]}
                ]
            }"#,
        )
        .unwrap();
        assert_eq!(
            candidates
                .iter()
                .map(|candidate| candidate.group.as_str())
                .collect::<Vec<_>>(),
            ["", "测试"]
        );
    }

    #[test]
    fn a_broken_export_is_reported() {
        assert!(parse("{not json").is_err());
    }

    /// The newest export in Documents, Downloads or on the desktop is the
    /// default; without one, electerm's name for it in Documents.
    #[test]
    fn the_newest_export_nearby_is_the_default() {
        let home = tempfile::tempdir().unwrap();
        let places = Places::around(&home.path().join(".ssh"));
        assert_eq!(
            default_file(&places),
            home.path().join("Documents").join(EXPORT_NAME)
        );
        let now = SystemTime::now();
        let day = std::time::Duration::from_secs(86_400);
        let write = |folder: &str, name: &str, age: u32| {
            let folder = home.path().join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join(name);
            std::fs::write(&path, "{}").unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(now - day * age)
                .unwrap();
            path
        };
        write("Documents", "2026-01-01-03-04-05-electerm-all-data.json", 3);
        let newest = write("Downloads", "2026-01-03-03-04-05-electerm-all-data.json", 1);
        write("Desktop", "2026-01-02-03-04-05-electerm-all-data.json", 2);
        // Newer still, but no electerm export.
        write("Downloads", "notes.json", 0);
        assert_eq!(default_file(&places), newest);
    }
}
