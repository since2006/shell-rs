//! Which hosts 状态 shows, by their top-level groups. Under tabs, for the
//! compact view and the table: 全部, each top-level group with a host on the
//! page, and 未分组 last; and the hosts of the chosen one. Or all of them in
//! sections, one a top-level group, for the grouped view. Each host comes
//! with the part of its group path its tab or its section does not already
//! say: a section a subgroup would be mostly rows of one card.

use crate::host::{GroupId, HostData, HostId};
use crate::settings::StatusGroupFilter;

/// A tab or a section, with how many of the page's hosts it has and how many
/// of them are alerting, so trouble in a group not shown is still told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GroupTab {
    pub filter: StatusGroupFilter,
    /// The group's name; none for 全部 and 未分组.
    pub name: Option<String>,
    pub hosts: usize,
    pub alerting: usize,
}

/// What the page shows: the chosen tab's hosts, or every section's.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Shown {
    /// None in the grouped view, or when the page's hosts are all in one
    /// top-level group, or none.
    pub tabs: Vec<GroupTab>,
    /// Which of `tabs` is chosen: the chosen filter, or 全部 if it is gone.
    pub selected: usize,
    /// The sections `hosts` falls into, one after another. None outside the
    /// grouped view, or when no host is in a group.
    pub sections: Vec<GroupTab>,
    /// In the page's order, with the group to write on the card.
    pub hosts: Vec<(HostId, Option<String>)>,
}

/// A host of the page: its top-level group, and the names along its group's
/// path.
struct Placed<'a> {
    host: HostId,
    top: StatusGroupFilter,
    names: Vec<&'a str>,
}

impl Placed<'_> {
    /// The path from its `skip`th name on, to write on the card.
    fn group(&self, skip: usize) -> Option<String> {
        let names = self.names.get(skip..).unwrap_or_default();
        (!names.is_empty()).then(|| names.join(" / "))
    }
}

/// Where each of the page's hosts (`hosts`, in the tree's order) belongs, and
/// the top-level groups they make, 未分组 last.
fn place<'a>(
    store: &'a HostData,
    hosts: &[HostId],
    alerting: impl Fn(HostId) -> bool,
) -> (Vec<Placed<'a>>, Vec<GroupTab>) {
    let placed: Vec<Placed> = hosts
        .iter()
        .filter_map(|id| store.host(*id))
        .map(|host| {
            let (top, names) = match host.group {
                Some(group) => (
                    StatusGroupFilter::Group(store.group(top(store, group))?.sync_id.to_string()),
                    store.group_names(group),
                ),
                None => (StatusGroupFilter::Ungrouped, Vec::new()),
            };
            Some(Placed {
                host: host.id,
                top,
                names,
            })
        })
        .collect::<Option<_>>()
        .unwrap_or_default();

    let mut groups: Vec<GroupTab> = Vec::new();
    for Placed { host, top, names } in &placed {
        let index = match groups.iter().position(|tab| tab.filter == *top) {
            Some(index) => index,
            None => {
                groups.push(GroupTab {
                    filter: top.clone(),
                    name: names.first().map(|name| name.to_string()),
                    hosts: 0,
                    alerting: 0,
                });
                groups.len() - 1
            }
        };
        groups[index].hosts += 1;
        groups[index].alerting += usize::from(alerting(*host));
    }
    // 未分组 last, whatever the order the hosts came in.
    groups.sort_by_key(|tab| tab.filter == StatusGroupFilter::Ungrouped);
    (placed, groups)
}

/// Sorts the page's hosts into sections of their top-level groups.
pub(super) fn in_sections(
    store: &HostData,
    hosts: &[HostId],
    alerting: impl Fn(HostId) -> bool,
) -> Shown {
    let (mut placed, groups) = place(store, hosts, alerting);
    placed.sort_by_cached_key(|placed| groups.iter().position(|tab| tab.filter == placed.top));
    let grouped = groups.iter().any(|tab| tab.name.is_some());
    Shown {
        tabs: Vec::new(),
        selected: 0,
        sections: if grouped { groups } else { Vec::new() },
        hosts: placed
            .into_iter()
            .map(|placed| (placed.host, placed.group(1)))
            .collect(),
    }
}

/// Sorts the page's hosts under the tabs.
pub(super) fn shown(
    store: &HostData,
    hosts: &[HostId],
    chosen: &StatusGroupFilter,
    alerting: impl Fn(HostId) -> bool,
) -> Shown {
    let (placed, groups) = place(store, hosts, alerting);
    let tabs = if groups.len() < 2 {
        Vec::new()
    } else {
        let all = GroupTab {
            filter: StatusGroupFilter::All,
            name: None,
            hosts: groups.iter().map(|tab| tab.hosts).sum(),
            alerting: groups.iter().map(|tab| tab.alerting).sum(),
        };
        std::iter::once(all).chain(groups.iter().cloned()).collect()
    };
    let selected = tabs
        .iter()
        .position(|tab| tab.filter == *chosen)
        .unwrap_or(0);
    // The hosts shown all in one top-level group: the cards need not say it.
    let scope = match tabs.get(selected) {
        Some(tab) => tab.filter.clone(),
        None => groups
            .first()
            .map_or(StatusGroupFilter::All, |tab| tab.filter.clone()),
    };
    let skip = usize::from(scope != StatusGroupFilter::All);
    let hosts = placed
        .into_iter()
        .filter(|placed| scope == StatusGroupFilter::All || placed.top == scope)
        .map(|placed| (placed.host, placed.group(skip)))
        .collect();
    Shown {
        tabs,
        selected,
        sections: Vec::new(),
        hosts,
    }
}

/// The top-level group a group is in, itself if it is one.
fn top(store: &HostData, group: GroupId) -> GroupId {
    let mut top = group;
    // A cycle is refused on the way in; refuse to hang on one anyway.
    for _ in 0..=store.groups().len() {
        match store.group(top).and_then(|group| group.parent) {
            Some(parent) => top = parent,
            None => break,
        }
    }
    top
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{AuthKind, GroupDraft, HostDraft};

    // The seed: 生产 has web-01, web-02 and db-01; 测试 staging-api and
    // qa-runner; 开发 dev-box.
    const WEB_01: HostId = HostId(1);
    const DB_01: HostId = HostId(3);
    const STAGING_API: HostId = HostId(4);

    fn sync_id(store: &HostData, name: &str) -> StatusGroupFilter {
        let group = store.groups().iter().find(|g| g.name == name).unwrap();
        StatusGroupFilter::Group(group.sync_id.to_string())
    }

    fn names(tabs: &[GroupTab]) -> Vec<(Option<&str>, usize, usize)> {
        tabs.iter()
            .map(|tab| (tab.name.as_deref(), tab.hosts, tab.alerting))
            .collect()
    }

    #[test]
    fn one_tab_a_top_level_group_after_all_and_ungrouped_last() {
        let mut store = HostData::seed();
        let loose = store.insert_unnotified(HostDraft::new(
            "loose",
            "10.0.7.1",
            22,
            "root",
            AuthKind::Password,
            None,
        ));
        let hosts = [loose, WEB_01, DB_01, STAGING_API];
        let shown = shown(&store, &hosts, &StatusGroupFilter::All, |host| {
            host == DB_01
        });
        assert_eq!(
            names(&shown.tabs),
            [
                (None, 4, 1),
                (Some("生产"), 2, 1),
                (Some("测试"), 1, 0),
                (None, 1, 0)
            ]
        );
        assert_eq!(shown.tabs[3].filter, StatusGroupFilter::Ungrouped);
        assert_eq!(shown.selected, 0);
        // All of them, each saying its group.
        assert_eq!(
            shown.hosts,
            [
                (loose, None),
                (WEB_01, Some("生产".into())),
                (DB_01, Some("生产".into())),
                (STAGING_API, Some("测试".into()))
            ]
        );
    }

    #[test]
    fn a_group_shows_its_hosts_and_those_of_its_subgroups() {
        let mut store = HostData::seed();
        let production = store.groups()[0].id;
        let databases = store.insert_group_unnotified(GroupDraft::new("数据库", Some(production)));
        let db = store.insert_unnotified(HostDraft::new(
            "db-02",
            "10.0.2.6",
            22,
            "root",
            AuthKind::Password,
            Some(databases),
        ));
        let hosts = [WEB_01, db, STAGING_API];
        let chosen = sync_id(&store, "生产");
        let shown = shown(&store, &hosts, &chosen, |_| false);
        assert_eq!(shown.selected, 1);
        // The tab says 生产; the card the rest of the path.
        assert_eq!(shown.hosts, [(WEB_01, None), (db, Some("数据库".into()))]);
        let all = super::shown(&store, &hosts, &StatusGroupFilter::All, |_| false);
        assert_eq!(all.hosts[1], (db, Some("生产 / 数据库".into())));
    }

    #[test]
    fn hosts_all_in_one_group_have_no_tabs_nor_say_it() {
        let store = HostData::seed();
        let chosen = sync_id(&store, "测试");
        let shown = shown(&store, &[WEB_01, DB_01], &chosen, |_| false);
        assert!(shown.tabs.is_empty());
        assert_eq!(shown.hosts, [(WEB_01, None), (DB_01, None)]);
    }

    #[test]
    fn the_grouped_view_has_a_section_a_top_level_group_and_the_ungrouped_last() {
        let mut store = HostData::seed();
        let production = store.groups()[0].id;
        let databases = store.insert_group_unnotified(GroupDraft::new("数据库", Some(production)));
        let add = |store: &mut HostData, name: &str, group| {
            store.insert_unnotified(HostDraft::new(
                name,
                "10.0.2.6",
                22,
                "root",
                AuthKind::Password,
                group,
            ))
        };
        let db = add(&mut store, "db-02", Some(databases));
        let loose = add(&mut store, "loose", None);
        // Even out of the tree's order, a group's hosts come together.
        let hosts = [loose, WEB_01, STAGING_API, db];
        let shown = in_sections(&store, &hosts, |host| host == db);
        assert!(shown.tabs.is_empty());
        assert_eq!(
            names(&shown.sections),
            [(Some("生产"), 2, 1), (Some("测试"), 1, 0), (None, 1, 0)]
        );
        // The heading says 生产; the card the rest of the path.
        assert_eq!(
            shown.hosts,
            [
                (WEB_01, None),
                (db, Some("数据库".into())),
                (STAGING_API, None),
                (loose, None)
            ]
        );
    }

    #[test]
    fn hosts_in_no_group_at_all_have_no_sections() {
        let mut store = HostData::empty();
        let loose = store.insert_unnotified(HostDraft::new(
            "loose",
            "10.0.7.1",
            22,
            "root",
            AuthKind::Password,
            None,
        ));
        let shown = in_sections(&store, &[loose], |_| false);
        assert!(shown.sections.is_empty());
        assert_eq!(shown.hosts, [(loose, None)]);
    }

    #[test]
    fn a_tab_gone_shows_all() {
        let store = HostData::seed();
        let gone = StatusGroupFilter::Group("no-such-group".into());
        let shown = shown(&store, &[WEB_01, STAGING_API], &gone, |_| false);
        assert_eq!(shown.selected, 0);
        assert_eq!(shown.hosts.len(), 2);
        let ungrouped = super::shown(
            &store,
            &[WEB_01, STAGING_API],
            &StatusGroupFilter::Ungrouped,
            |_| false,
        );
        assert_eq!(ungrouped.selected, 0);
    }
}
