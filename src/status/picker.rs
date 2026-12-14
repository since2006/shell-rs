//! 选择主机: which hosts 状态 shows, ticked in a list of the hosts it can
//! read, in the host tree's order.

use std::collections::BTreeSet;

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    checkbox::Checkbox,
    h_flex,
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::host::{HostId, HostStore};
use crate::i18n::t;
use crate::shared::{HostMark, commit_footer};

struct StatusHostPicker {
    store: Entity<HostStore>,
    search: Entity<InputState>,
    /// The hosts ticked, kept while the search hides some of them.
    chosen: BTreeSet<HostId>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl StatusHostPicker {
    fn new(store: Entity<HostStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chosen = store
            .read(cx)
            .status_hosts()
            .iter()
            .map(|host| host.id)
            .collect();
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("status.choose_hosts.search")));
        let subscriptions = vec![cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })];
        Self {
            store,
            search,
            chosen,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Put the hosts ticked on 状态, and take the rest off.
    fn commit(&mut self, cx: &mut Context<Self>) {
        let store = self.store.read(cx);
        let (mut shown, mut removed) = (Vec::new(), Vec::new());
        for host in store.hosts() {
            match (host.status_shown, self.chosen.contains(&host.id)) {
                (false, true) => shown.push(host.id),
                (true, false) => removed.push(host.id),
                _ => {}
            }
        }
        self.store.update(cx, |store, cx| {
            if !shown.is_empty() {
                store.set_hosts_status_shown(shown, true, cx);
            }
            if !removed.is_empty() {
                store.set_hosts_status_shown(removed, false, cx);
            }
        });
    }
}

impl Render for StatusHostPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let store = self.store.read(cx);
        let hosts: Vec<_> = store
            .hosts_in_tree_order()
            .into_iter()
            .filter(|host| host.can_show_status())
            .filter(|host| {
                query.is_empty()
                    || host.name.to_lowercase().contains(&query)
                    || host.address.to_lowercase().contains(&query)
            })
            .map(|host| {
                (
                    host.id,
                    host.name.clone(),
                    host.address.clone(),
                    host.os,
                    host.group.map(|group| store.group_path(group)),
                )
            })
            .collect();
        let none_at_all = !store.hosts().iter().any(|host| host.can_show_status());
        let mut rows = Vec::new();
        let mut section: Option<Option<String>> = None;
        for (id, name, address, os, group) in hosts {
            if section.as_ref() != Some(&group) {
                rows.push(
                    div()
                        .pt_2()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            group
                                .clone()
                                .unwrap_or_else(|| t!("status.section.ungrouped").to_string()),
                        )
                        .into_any_element(),
                );
                section = Some(group);
            }
            let checked = self.chosen.contains(&id);
            let entity = cx.entity().downgrade();
            rows.push(
                h_flex()
                    .gap_2()
                    .py_1()
                    .child(
                        Checkbox::new(("status-pick", id.0))
                            .checked(checked)
                            .on_click(move |checked, _, cx| {
                                let checked = *checked;
                                entity
                                    .update(cx, |picker, cx| {
                                        if checked {
                                            picker.chosen.insert(id);
                                        } else {
                                            picker.chosen.remove(&id);
                                        }
                                        cx.notify();
                                    })
                                    .ok();
                            }),
                    )
                    .child(
                        HostMark::new(
                            ("status-pick-mark", id.0),
                            name.clone(),
                            address.clone(),
                            os,
                        )
                        .small()
                        .without_tooltip(),
                    )
                    .child(div().min_w_0().truncate().child(name))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(address),
                    )
                    .into_any_element(),
            );
        }
        let empty = rows.is_empty();
        v_flex()
            .id("status-host-picker")
            .test_support()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("status.choose_hosts.note")),
            )
            .child(Input::new(&self.search).id("status-pick-search").small())
            .child(
                div()
                    .relative()
                    .h(rems(20.))
                    .child(
                        v_flex()
                            .id("status-pick-list")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .children(rows)
                            .when(empty, |list| {
                                list.child(
                                    div()
                                        .py_4()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(if none_at_all {
                                            t!("status.choose_hosts.no_ssh_hosts")
                                        } else {
                                            t!("status.choose_hosts.no_match")
                                        }),
                                )
                            }),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
    }
}

/// Open 选择主机 over the window.
pub fn open_status_host_picker(store: Entity<HostStore>, window: &mut Window, cx: &mut App) {
    let picker = cx.new(|cx| StatusHostPicker::new(store, window, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(t!("status.choose_hosts.title"))
            .overlay_closable(false)
            .child(picker.clone())
            .footer(commit_footer("status-pick-commit", t!("common.save")))
            .on_ok({
                let picker = picker.clone();
                move |_, _, cx| {
                    picker.update(cx, |picker, cx| picker.commit(cx));
                    true
                }
            })
    });
}
