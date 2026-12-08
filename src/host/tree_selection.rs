//! What is selected in the host tree: one row, or several hosts picked with
//! ⌘ / Ctrl and Shift clicks (issue #201). Groups are never among several,
//! so a command for them reaches only hosts the user sees selected. Kept by
//! what the rows stand for, as rows come and go around them.

use super::{HostId, HostNode};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TreeSelection {
    /// The row selected, or with several hosts the one clicked last: the
    /// arrow keys go on from it.
    cursor: Option<HostNode>,
    /// The hosts selected while there are several, at least two; else empty.
    several: Vec<HostId>,
    /// The row a Shift click selects from.
    anchor: Option<HostNode>,
}

impl TreeSelection {
    pub fn one(node: HostNode) -> Self {
        Self {
            cursor: Some(node),
            several: Vec::new(),
            anchor: Some(node),
        }
    }

    pub fn cursor(&self) -> Option<HostNode> {
        self.cursor
    }

    /// Whether `node`'s row is selected, alone or among several.
    pub fn contains(&self, node: HostNode) -> bool {
        if self.several.is_empty() {
            self.cursor == Some(node)
        } else {
            self.is_among_several(node)
        }
    }

    pub fn has_several(&self) -> bool {
        !self.several.is_empty()
    }

    pub fn is_among_several(&self, node: HostNode) -> bool {
        node.host_id().is_some_and(|id| self.several.contains(&id))
    }

    /// The several hosts selected, in the order of `rows`.
    pub fn several_in(&self, rows: impl Iterator<Item = HostNode>) -> Vec<HostId> {
        rows.filter(|node| self.is_among_several(*node))
            .filter_map(HostNode::host_id)
            .collect()
    }

    /// ⌘ / Ctrl click: add a host to the selection, or take it out. A group
    /// is left as it is.
    pub fn toggle(&mut self, node: HostNode) {
        let Some(id) = node.host_id() else {
            return;
        };
        let mut hosts = self.hosts();
        if let Some(ix) = hosts.iter().position(|host| *host == id) {
            hosts.remove(ix);
        } else {
            hosts.push(id);
        }
        self.anchor = Some(node);
        self.set_hosts(hosts, node);
    }

    /// Shift click: select the hosts between the anchor and `node` in
    /// `rows`, instead of those selected. Nothing changes with no host
    /// there.
    pub fn extend(&mut self, node: HostNode, rows: &[HostNode]) {
        let position = |node| rows.iter().position(|row| *row == node);
        let Some(to) = position(node) else {
            return;
        };
        let from = self.anchor.or(self.cursor).and_then(position).unwrap_or(to);
        let anchor = rows[from];
        let hosts: Vec<HostId> = rows[from.min(to)..=from.max(to)]
            .iter()
            .filter_map(|row| row.host_id())
            .collect();
        // Where the range ends: its host nearest the click.
        let end = if from <= to {
            hosts.last()
        } else {
            hosts.first()
        };
        if let Some(end) = end.copied() {
            self.set_hosts(hosts, HostNode::Host(end));
            self.anchor = Some(anchor);
        }
    }

    /// Forget what no longer shows in `rows`.
    pub fn retain(&mut self, rows: &[HostNode]) {
        let shows = |node: &HostNode| rows.contains(node);
        self.anchor = self.anchor.filter(shows);
        self.cursor = self.cursor.filter(shows);
        if self.has_several() {
            let mut hosts = std::mem::take(&mut self.several);
            hosts.retain(|id| shows(&HostNode::Host(*id)));
            match (self.cursor, hosts.last()) {
                (Some(cursor), _) => self.set_hosts(hosts, cursor),
                (None, Some(last)) => {
                    let last = HostNode::Host(*last);
                    self.set_hosts(hosts, last);
                }
                (None, None) => {}
            }
        }
    }

    /// The hosts selected, one or several.
    fn hosts(&self) -> Vec<HostId> {
        if self.has_several() {
            self.several.clone()
        } else {
            self.cursor
                .and_then(HostNode::host_id)
                .into_iter()
                .collect()
        }
    }

    /// Select `hosts`, with the cursor at `cursor`; one host left is
    /// selected as a click on it would.
    fn set_hosts(&mut self, hosts: Vec<HostId>, cursor: HostNode) {
        match hosts[..] {
            [] => {
                self.cursor = None;
                self.several = Vec::new();
            }
            [host] => {
                self.cursor = Some(HostNode::Host(host));
                self.several = Vec::new();
            }
            _ => {
                self.cursor = Some(cursor);
                self.several = hosts;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TreeSelection;
    use crate::host::{GroupId, HostId, HostNode};

    const fn host(id: u64) -> HostNode {
        HostNode::Host(HostId(id))
    }

    const GROUP: HostNode = HostNode::Group(GroupId(1));
    const OTHER_GROUP: HostNode = HostNode::Group(GroupId(2));

    /// A group of hosts 1 and 2, one of host 3, and host 4 outside both.
    const ROWS: [HostNode; 6] = [GROUP, host(1), host(2), OTHER_GROUP, host(3), host(4)];

    fn several(selection: &TreeSelection) -> Vec<u64> {
        selection
            .several_in(ROWS.into_iter())
            .into_iter()
            .map(|id| id.0)
            .collect()
    }

    #[test]
    fn a_toggle_adds_a_host_and_takes_it_out_again() {
        let mut selection = TreeSelection::one(host(4));
        selection.toggle(host(1));
        // In the order of the rows, not of the clicks.
        assert_eq!(several(&selection), [1, 4]);
        assert!(selection.contains(host(4)) && !selection.contains(host(2)));

        // Back to one: selected as a click on it would.
        selection.toggle(host(1));
        assert!(!selection.has_several());
        assert_eq!(selection.cursor(), Some(host(4)));
        selection.toggle(host(4));
        assert_eq!(selection.cursor(), None);
    }

    #[test]
    fn groups_are_never_among_several() {
        let mut selection = TreeSelection::one(GROUP);
        selection.toggle(host(1));
        assert!(!selection.has_several(), "the group gave way");
        assert_eq!(selection.cursor(), Some(host(1)));
        selection.toggle(host(2));
        selection.toggle(OTHER_GROUP);
        assert_eq!(several(&selection), [1, 2]);

        selection.extend(host(4), &ROWS);
        assert_eq!(several(&selection), [2, 3, 4], "across the group's row");
        assert!(!selection.contains(OTHER_GROUP));
    }

    #[test]
    fn extending_again_starts_from_the_same_row() {
        let mut selection = TreeSelection::one(host(2));
        selection.extend(host(4), &ROWS);
        assert_eq!(several(&selection), [2, 3, 4]);
        selection.extend(host(1), &ROWS);
        assert_eq!(several(&selection), [1, 2]);
        assert_eq!(selection.cursor(), Some(host(1)));
        // Back on the row it began from, one is left.
        selection.extend(host(2), &ROWS);
        assert!(!selection.has_several());
        // From a group's row, the hosts after it; with nothing selected,
        // the row alone; a group by itself changes nothing.
        let mut selection = TreeSelection::one(GROUP);
        selection.extend(host(2), &ROWS);
        assert_eq!(several(&selection), [1, 2]);
        let mut selection = TreeSelection::default();
        selection.extend(GROUP, &ROWS);
        assert_eq!(selection, TreeSelection::default());
        selection.extend(host(3), &ROWS);
        assert_eq!(selection.cursor(), Some(host(3)));
    }

    /// Folded away, filtered out or deleted: no command reaches what does
    /// not show.
    #[test]
    fn what_no_longer_shows_is_no_longer_selected() {
        let mut selection = TreeSelection::one(host(1));
        selection.extend(host(4), &ROWS);
        selection.retain(&[GROUP, OTHER_GROUP, host(3), host(4)]);
        assert_eq!(several(&selection), [3, 4]);
        selection.retain(&[OTHER_GROUP, host(3)]);
        assert!(!selection.has_several());
        assert_eq!(selection.cursor(), Some(host(3)));
        selection.retain(&[]);
        assert_eq!(selection, TreeSelection::default());
    }
}
