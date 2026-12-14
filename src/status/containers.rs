//! A host's Docker containers on 状态: a part of its card's bottom row,
//! and a section of its details. A container in trouble is yellow, never
//! an alarm: its trouble is its own, not the host's.

use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellrs_monitor::containers::{
    Container, ContainerState, ContainerStats, ContainerTrouble, Containers,
};

use super::ContainerOrder;
use super::details::{note, sort_header};
use crate::app::{DOCKER_ICON, ShowStatusContainers, SortStatusContainers};
use crate::host::HostId;
use crate::i18n::{t, tn};
use crate::shared::{card, format_bytes, format_percent, numeric};

/// How many containers the details list: those in trouble, then the
/// busiest.
const CONTAINERS_SHOWN: usize = 50;

/// What is wrong with a container, in a word or two.
fn describe_trouble(trouble: ContainerTrouble) -> SharedString {
    match trouble {
        ContainerTrouble::Unhealthy => t!("status.containers.unhealthy"),
        ContainerTrouble::Restarting => t!("status.containers.restarting"),
        ContainerTrouble::Crashed(code) => t!("status.containers.exited", code = code),
        ContainerTrouble::Dead => t!("status.containers.dead"),
    }
}

/// 「shop-db-1：不健康」.
fn trouble_line(container: &Container) -> Option<SharedString> {
    let trouble = container.trouble()?;
    Some(t!(
        "status.containers.trouble_line",
        name = container.name,
        trouble = describe_trouble(trouble)
    ))
}

/// The containers part of a card's bottom row: 「容器 14 ⚠ 2」, how many
/// run and how many are in trouble, those named on hover. A click opens the
/// details there.
pub(super) fn card_part(
    host: HostId,
    containers: &Containers,
    dispatch: &FocusHandle,
    cx: &App,
) -> AnyElement {
    let running = tn!("status.containers.card", containers.running());
    let troubled: Vec<SharedString> = containers.troubled().filter_map(trouble_line).collect();
    let mut tooltip = vec![running.clone()];
    if containers.stopped() > 0 {
        tooltip.push(tn!("status.containers.stopped", containers.stopped()));
    }
    tooltip.extend(troubled.iter().cloned());
    let aria = tooltip
        .iter()
        .cloned()
        .reduce(|list, next| t!("status.card.joined", list = list, next = next))
        .unwrap_or_default();
    let tooltip = tooltip
        .into_iter()
        .reduce(|list, next| format!("{list}\n{next}").into())
        .unwrap_or_default();
    let dispatch = dispatch.clone();
    // A line under the load, its icon where the rates' arrows are: the
    // count alone, what it counts in the tooltip.
    h_flex()
        .id(("status-card-containers", host.0))
        .test_support()
        .aria_label(aria)
        .flex_shrink_0()
        .gap_1()
        .px_1()
        .mr(rems(-0.25))
        .rounded(cx.theme().radius)
        .text_xs()
        .cursor_pointer()
        .hover(|style| style.bg(cx.theme().secondary_hover))
        .child(
            Icon::default()
                .path(DOCKER_ICON)
                .xsmall()
                .text_color(cx.theme().muted_foreground),
        )
        .child(numeric(containers.running().to_string(), cx))
        .when(!troubled.is_empty(), |row| {
            row.child(
                h_flex()
                    .gap_0p5()
                    .text_color(cx.theme().warning)
                    .child(Icon::new(IconName::TriangleAlert).xsmall())
                    .child(numeric(troubled.len().to_string(), cx)),
            )
        })
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx)
        })
        .on_click(move |_, window, cx| {
            // Not the card's click too.
            cx.stop_propagation();
            dispatch.dispatch_action(&ShowStatusContainers(host), window, cx)
        })
        .into_any_element()
}

/// The details' section: a row a container running, paused or in trouble,
/// those in trouble first and why, then the busiest; how many others are
/// stopped in the title.
pub(super) fn render_containers(
    containers: &Containers,
    order: ContainerOrder,
    dispatch: &FocusHandle,
    cx: &App,
) -> impl IntoElement {
    let stats = containers.stats.as_ref();
    let taken = |container: &Container| -> ContainerStats {
        stats
            .and_then(|stats| stats.get(&container.id))
            .copied()
            .unwrap_or_default()
    };
    let mut rows: Vec<(&Container, ContainerStats)> = containers
        .list
        .iter()
        .filter(|container| container.listed())
        .map(|container| (container, taken(container)))
        .collect();
    rows.sort_by(|(a, a_stats), (b, b_stats)| {
        let memory = || b_stats.memory.cmp(&a_stats.memory);
        b.trouble()
            .is_some()
            .cmp(&a.trouble().is_some())
            .then_with(|| match order {
                ContainerOrder::Cpu => b_stats
                    .cpu
                    .unwrap_or(-1.)
                    .total_cmp(&a_stats.cpu.unwrap_or(-1.))
                    .then_with(memory),
                ContainerOrder::Memory => memory(),
            })
    });
    let more = rows.len().saturating_sub(CONTAINERS_SHOWN);
    rows.truncate(CONTAINERS_SHOWN);
    let mut meta = vec![tn!("status.containers.running", containers.running())];
    if containers.stopped() > 0 {
        meta.push(tn!("status.containers.stopped", containers.stopped()));
    }
    let meta = meta
        .into_iter()
        .reduce(|list, next| t!("status.card.joined", list = list, next = next))
        .map(|meta| {
            div()
                .id("status-containers-meta")
                .test_support()
                .aria_label(meta.clone())
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(meta)
                .into_any_element()
        });
    let header = |id: &'static str, label: SharedString, column: ContainerOrder| {
        sort_header(
            id,
            label,
            column == order,
            Box::new(SortStatusContainers(column)),
            dispatch,
            cx,
        )
    };
    let unread = stats.is_none();
    card(
        "status-containers",
        Icon::default().path(DOCKER_ICON),
        t!("status.containers.title"),
        meta,
        cx,
    )
    .child(
        v_flex()
            .text_xs()
            .child(
                h_flex()
                    .gap_2()
                    .pb_1()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .text_color(cx.theme().muted_foreground)
                    .child(div().w(rems(0.5)))
                    .child(div().flex_1().min_w_0().child(t!("status.containers.name")))
                    .child(div().w(rems(4.)).child(header(
                        "status-containers-sort-cpu",
                        "CPU".into(),
                        ContainerOrder::Cpu,
                    )))
                    .child(div().w(rems(5.)).child(header(
                        "status-containers-sort-memory",
                        t!("status.ring.memory"),
                        ContainerOrder::Memory,
                    )))
                    .child(
                        div()
                            .w(rems(8.))
                            .text_right()
                            .child(t!("status.containers.network")),
                    ),
            )
            .when(rows.is_empty(), |list| {
                list.child(
                    div()
                        .pt_2()
                        .child(note(t!("status.containers.none_running"), cx)),
                )
            })
            .children(
                rows.into_iter()
                    .map(|(container, stats)| render_row(container, stats, unread, cx)),
            )
            .when(more > 0, |list| {
                list.child(
                    div()
                        .pt_1()
                        .child(note(tn!("status.containers.more", more), cx)),
                )
            }),
    )
    .child(note(t!("status.containers.note"), cx))
}

fn render_row(
    container: &Container,
    stats: ContainerStats,
    unread: bool,
    cx: &App,
) -> impl IntoElement {
    let trouble = container.trouble();
    let dot = match (&container.state, trouble) {
        (_, Some(_)) => cx.theme().warning,
        (ContainerState::Running(_), None) => cx.theme().success,
        _ => cx.theme().muted_foreground,
    };
    // Why it is not simply running: what is wrong, or that it is paused.
    let state = match (&container.state, trouble) {
        (_, Some(trouble)) => Some((describe_trouble(trouble), cx.theme().warning)),
        (ContainerState::Paused, None) => {
            Some((t!("status.containers.paused"), cx.theme().muted_foreground))
        }
        _ => None,
    };
    let figure = |value: Option<String>| -> String {
        match value {
            Some(value) => value,
            // Not running, or what it takes not read yet.
            None if unread && container.running() => "…".into(),
            None => "—".into(),
        }
    };
    let cpu = figure(stats.cpu.map(format_percent));
    let memory = figure(stats.memory.map(format_bytes));
    let network =
        figure(stats.received.zip(stats.sent).map(|(received, sent)| {
            format!("{} / {}", format_bytes(received), format_bytes(sent))
        }));
    h_flex()
        .id(SharedString::from(format!(
            "status-container:{}",
            container.name
        )))
        .test_support()
        .aria_label(match &state {
            Some((state, _)) => t!(
                "status.containers.trouble_line",
                name = container.name,
                trouble = state
            ),
            None => container.name.clone().into(),
        })
        .gap_2()
        .py_0p5()
        .child(
            div()
                .w(rems(0.5))
                .flex_shrink_0()
                .child(div().size_1p5().rounded_full().bg(dot)),
        )
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_1p5()
                .child(
                    div()
                        .flex_shrink(1.)
                        .min_w(rems(3.))
                        .truncate()
                        .child(container.name.clone()),
                )
                .when_some(container.project.clone(), |cell, project| {
                    cell.child(
                        div()
                            .flex_shrink(1.)
                            .min_w_0()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(project),
                    )
                })
                .when_some(state, |cell, (state, color)| {
                    cell.child(div().flex_shrink_0().text_color(color).child(state))
                }),
        )
        .child(numeric(cpu, cx).w(rems(4.)).text_right())
        .child(numeric(memory, cx).w(rems(5.)).text_right())
        .child(
            numeric(network, cx)
                .w(rems(8.))
                .truncate()
                .text_right()
                .text_color(cx.theme().muted_foreground),
        )
}
