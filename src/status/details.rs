//! A host's details on 状态, in place of the cards: its CPU, GPUs, memory,
//! network and disks on the left; its containers, processes, failed
//! services and system on the right, the columns one above the other where
//! the tab is narrow. The GPUs and the containers only on a host that has
//! them.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, chart::AreaChart, h_flex,
    scroll::ScrollableElement as _, tooltip::Tooltip, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellrs_monitor::{Point, ProcessLoad, Snapshot, SystemInfo};

use super::accelerators::render_gpu;
use super::card::{format_load, format_uptime, load_share};
use super::containers::render_containers;
use super::{ContainerOrder, HostReading, HostStatus, ProcessOrder, StatusSection};
use crate::app::{CatalogIcon, SortStatusProcesses};
use crate::host::Host;
use crate::i18n::{t, tn};
use crate::shared::{
    amount, card, format_bytes, format_percent, format_rate, gauge, load_color, meter, numeric,
};

/// How many processes the list shows, the busiest first.
const PROCESSES_SHOWN: usize = 30;
/// How wide a column is before the two go one above the other.
const COLUMN_WIDTH: f32 = 24.;

/// How the details are shown, which the page keeps between readings.
pub(super) struct DetailsView<'a> {
    pub process_order: ProcessOrder,
    pub container_order: ContainerOrder,
    pub scroll: &'a ScrollHandle,
    /// The section to bring into view once laid out.
    pub scroll_to: &'a Rc<Cell<Option<StatusSection>>>,
    pub dispatch: &'a FocusHandle,
}

/// A section a card can open the details at: once laid out, it scrolls
/// itself to the top of the view, which the next frame draws. Not with a
/// next-frame callback, which would run before the section is laid out.
fn section(
    id: &'static str,
    which: StatusSection,
    view: &DetailsView,
    content: impl IntoElement,
) -> impl IntoElement {
    let (scroll, pending) = (view.scroll.clone(), view.scroll_to.clone());
    div().id(id).test_support().relative().child(content).child(
        canvas(
            move |bounds, window, _| {
                if pending.get() != Some(which) {
                    return;
                }
                pending.set(None);
                let (offset, view) = (scroll.offset(), scroll.bounds());
                scroll.set_offset(point(offset.x, offset.y - (bounds.top() - view.top())));
                window.on_next_frame(|window, _| window.refresh());
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}

pub(super) fn render_details(
    host: &Host,
    status: &HostStatus,
    view: DetailsView,
    cx: &App,
) -> impl IntoElement {
    let reading = status.reading.clone().unwrap_or_default();
    let snapshot = reading.snapshot.as_ref();
    let live = status.phase.is_live();
    let scroll = view.scroll;
    let left = v_flex()
        .flex_grow(1.)
        .flex_basis(rems(COLUMN_WIDTH))
        .min_w_0()
        .gap_3()
        .when_some(snapshot, |column, snapshot| {
            column.child(render_cpu(
                reading.system.as_ref(),
                snapshot,
                &reading.history,
                cx,
            ))
        })
        .when_some(status.gpu.as_deref(), |column, gpu| {
            column.child(section(
                "status-gpu-section",
                StatusSection::Gpu,
                &view,
                render_gpu(gpu, cx),
            ))
        })
        .when_some(snapshot, |column, snapshot| {
            column
                .child(render_memory(snapshot, cx))
                .child(render_network(snapshot, &reading.history, cx))
        })
        .child(render_disks(&reading, cx));
    let right = v_flex()
        .flex_grow(1.)
        .flex_basis(rems(COLUMN_WIDTH))
        .min_w_0()
        .gap_3()
        .when_some(status.containers.as_deref(), |column, containers| {
            column.child(section(
                "status-containers-section",
                StatusSection::Containers,
                &view,
                render_containers(containers, view.container_order, view.dispatch, cx),
            ))
        })
        .when_some(snapshot, |column, snapshot| {
            column.child(render_processes(
                snapshot,
                view.process_order,
                view.dispatch,
                cx,
            ))
        })
        .when_some(reading.failed_units.as_ref(), |column, units| {
            column.child(render_services(units, cx))
        })
        .when_some(reading.system.as_ref(), |column, system| {
            column.child(render_system(
                host,
                system,
                snapshot.and_then(|s| s.uptime),
                cx,
            ))
        });
    div()
        .id("status-details")
        .test_support()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .id("status-details-scroll")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(
                    h_flex()
                        .items_start()
                        .flex_wrap()
                        .gap_3()
                        .p_3()
                        // What was read last, no longer the host's as it is.
                        .when(!live, |row| row.opacity(0.6))
                        .child(left)
                        .child(right),
                ),
        )
        .vertical_scrollbar(scroll)
}

fn render_cpu(
    system: Option<&SystemInfo>,
    snapshot: &Snapshot,
    history: &[Point],
    cx: &App,
) -> impl IntoElement {
    let cpu = snapshot.cpu.as_ref();
    let model = system
        .map(|system| system.cpu_model.clone())
        .filter(|model| !model.is_empty());
    let meta = numeric(tn!("status.details.cores", snapshot.core_count), cx)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .into_any_element();
    let part =
        |id: &'static str, label: SharedString, value: Option<f64>| meter(id, label, value, cx);
    card("status-cpu", IconName::Cpu, "CPU", Some(meta), cx)
        .when_some(model, |card, model| {
            card.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(model),
            )
        })
        .child(
            h_flex()
                .items_start()
                .gap_4()
                .child(gauge("status-cpu-gauge", cpu.map(|cpu| cpu.total), cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .grid()
                        .grid_cols(2)
                        .gap_x_4()
                        .gap_y_2()
                        .child(part(
                            "status-cpu-user",
                            t!("status.details.user"),
                            cpu.map(|cpu| cpu.user),
                        ))
                        .child(part(
                            "status-cpu-system",
                            t!("status.details.system"),
                            cpu.map(|cpu| cpu.system),
                        ))
                        .child(part(
                            "status-cpu-iowait",
                            t!("status.details.iowait"),
                            cpu.map(|cpu| cpu.iowait),
                        ))
                        .child(part(
                            "status-cpu-steal",
                            t!("status.details.steal"),
                            cpu.map(|cpu| cpu.steal),
                        )),
                ),
        )
        .when_some(cpu.filter(|cpu| cpu.cores.len() > 1), |card, cpu| {
            card.child(render_cores(&cpu.cores, cx))
        })
        .when_some(snapshot.load.as_ref(), |card, load| {
            let share = load_share(snapshot);
            card.child(
                h_flex()
                    .id("status-load")
                    .test_support()
                    .gap_3()
                    .text_sm()
                    .child(t!("status.ring.load"))
                    .child(
                        numeric(
                            t!(
                                "status.details.load_values",
                                one = format_load(load.one),
                                five = format_load(load.five),
                                fifteen = format_load(load.fifteen)
                            ),
                            cx,
                        )
                        .text_color(
                            share
                                .map_or(cx.theme().muted_foreground, |share| load_color(share, cx)),
                        ),
                    ),
            )
            .when(share.is_some_and(|share| share > 100.), |card| {
                card.child(note(t!("status.details.load_over_cores"), cx))
            })
        })
        .child(chart(
            "status-cpu-chart",
            history,
            |point| point.cpu,
            Some(100.),
            cx.theme().chart_1,
            format_percent,
        ))
}

/// The cores' loads as a bar each, as many rows as they take.
fn render_cores(cores: &[f64], cx: &App) -> impl IntoElement {
    h_flex()
        .id("status-cpu-cores")
        .test_support()
        .w_full()
        .flex_wrap()
        .gap_0p5()
        .children(cores.iter().enumerate().map(|(index, load)| {
            let color = load_color(*load, cx);
            let tooltip = t!(
                "status.details.core",
                index = index,
                load = format_percent(*load)
            );
            div()
                .id(("status-core", index as u64))
                .relative()
                .w(rems(0.375))
                .h(rems(1.5))
                .rounded_sm()
                .bg(color.opacity(0.2))
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .w_full()
                        .h(relative((load.clamp(0., 100.) / 100.) as f32))
                        .rounded_sm()
                        .bg(color),
                )
        }))
}

fn render_memory(snapshot: &Snapshot, cx: &App) -> impl IntoElement {
    let memory = &snapshot.memory;
    card(
        "status-memory",
        IconName::MemoryStick,
        t!("status.ring.memory"),
        None,
        cx,
    )
    .child(
        h_flex()
            .gap_4()
            .child(gauge("status-memory-gauge", Some(memory.percent()), cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(meter(
                                "status-memory-usage",
                                t!("status.details.physical"),
                                Some(memory.percent()),
                                cx,
                            ))
                            .child(amount(
                                "status-memory-amount",
                                memory.used(),
                                memory.total,
                                cx,
                            )),
                    )
                    .child(if memory.swap_total > 0 {
                        v_flex()
                            .gap_1p5()
                            .child(meter(
                                "status-swap-usage",
                                t!("status.details.swap"),
                                Some(memory.swap_percent()),
                                cx,
                            ))
                            .child(amount(
                                "status-swap-amount",
                                memory.swap_used(),
                                memory.swap_total,
                                cx,
                            ))
                            .into_any_element()
                    } else {
                        h_flex()
                            .justify_between()
                            .text_sm()
                            .child(t!("status.details.swap"))
                            .child(
                                div()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(t!("status.details.off")),
                            )
                            .into_any_element()
                    }),
            ),
    )
    .child(
        h_flex()
            .gap_4()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(numeric(
                t!(
                    "status.details.available",
                    amount = format_bytes(memory.available)
                ),
                cx,
            ))
            .child(numeric(
                t!(
                    "status.details.cache",
                    amount = format_bytes(memory.cached + memory.buffers)
                ),
                cx,
            )),
    )
}

fn render_network(snapshot: &Snapshot, history: &[Point], cx: &App) -> impl IntoElement {
    let busy = snapshot.busy_interfaces();
    let rate = |rate: Option<f64>| rate.map_or("—".into(), format_rate);
    let main = snapshot
        .main_interface()
        .map(|interface| interface.name.clone());
    card(
        "status-network",
        IconName::Network,
        t!("status.details.network"),
        None,
        cx,
    )
    .when(busy.is_empty(), |card| {
        card.child(note(t!("status.details.no_interfaces"), cx))
    })
    .children(busy.into_iter().map(|interface| {
        let (down, up) = (rate(interface.received), rate(interface.transmitted));
        h_flex()
            .id(SharedString::from(format!(
                "status-interface:{}",
                interface.name
            )))
            .test_support()
            .aria_label(t!("status.card.rates", down = down, up = up))
            .gap_3()
            .text_sm()
            .child(
                numeric(interface.name.clone(), cx)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_3()
                    .text_xs()
                    .child(direction(IconName::ArrowDown, cx.theme().info, down, cx))
                    .child(direction(IconName::ArrowUp, cx.theme().success, up, cx)),
            )
    }))
    .when_some(snapshot.tcp.as_ref(), |card, tcp| {
        let count = |count: Option<u64>| count.map_or("—".into(), |count| count.to_string());
        card.child(
            h_flex()
                .id("status-tcp")
                .test_support()
                .gap_4()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(numeric(
                    t!(
                        "status.details.tcp_established",
                        count = count(tcp.established)
                    ),
                    cx,
                ))
                .child(numeric(
                    t!("status.details.time_wait", count = count(tcp.time_wait)),
                    cx,
                )),
        )
    })
    .when_some(main, |card, main| {
        card.child(chart(
            "status-network-chart",
            history,
            |point| point.received,
            None,
            cx.theme().chart_2,
            format_rate,
        ))
        .child(note(t!("status.details.chart_interface", name = main), cx))
    })
}

fn direction(icon: IconName, color: Hsla, rate: String, cx: &App) -> impl IntoElement {
    h_flex()
        .gap_1()
        .child(Icon::new(icon).xsmall().text_color(color))
        .child(numeric(rate, cx))
}

/// A list's heading that sorts it by its column, with an arrow while it
/// does.
pub(super) fn sort_header(
    id: &'static str,
    label: SharedString,
    sorted: bool,
    action: Box<dyn Action>,
    dispatch: &FocusHandle,
    cx: &App,
) -> impl IntoElement {
    let dispatch = dispatch.clone();
    h_flex()
        .id(id)
        .test_support()
        .gap_0p5()
        .justify_end()
        .cursor_pointer()
        .when(sorted, |cell| cell.text_color(cx.theme().foreground))
        .child(label)
        .when(sorted, |cell| {
            cell.child(Icon::new(IconName::ArrowDown).xsmall())
        })
        .tooltip(|window, cx| Tooltip::new(t!("status.details.sort_hint")).build(window, cx))
        .on_click(move |_, window, cx| dispatch.dispatch_action(action.as_ref(), window, cx))
}

fn render_disks(reading: &HostReading, cx: &App) -> impl IntoElement {
    let io = reading
        .snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.disk_io.as_ref());
    card(
        "status-disks",
        IconName::HardDrive,
        t!("status.details.disks"),
        None,
        cx,
    )
    .when(reading.disks.as_ref().is_none_or(Vec::is_empty), |card| {
        card.child(note(t!("status.details.no_disks"), cx))
    })
    .children(reading.disks.iter().flatten().map(|disk| {
        let percent = disk.percent();
        v_flex()
            .id(SharedString::from(format!("status-disk:{}", disk.mount)))
            .test_support()
            .gap_1p5()
            .child(meter(
                SharedString::from(format!("status-disk-usage:{}", disk.mount)),
                disk.mount.clone().into(),
                Some(percent),
                cx,
            ))
            .child(amount(
                SharedString::from(format!("status-disk-amount:{}", disk.mount)),
                disk.used,
                disk.total,
                cx,
            ))
    }))
    .children(io.into_iter().flatten().map(|disk| {
        h_flex()
            .id(SharedString::from(format!("status-disk-io:{}", disk.name)))
            .test_support()
            .gap_3()
            .text_xs()
            .child(numeric(disk.name.clone(), cx).flex_1().min_w_0().truncate())
            .child(numeric(
                t!("status.details.read", rate = format_rate(disk.read)),
                cx,
            ))
            .child(numeric(
                t!("status.details.write", rate = format_rate(disk.written)),
                cx,
            ))
            .when_some(disk.busy, |row, busy| {
                row.child(
                    numeric(
                        t!("status.details.busy", percent = format_percent(busy)),
                        cx,
                    )
                    .text_color(load_color(busy, cx)),
                )
            })
    }))
}

fn render_processes(
    snapshot: &Snapshot,
    order: ProcessOrder,
    dispatch: &FocusHandle,
    cx: &App,
) -> impl IntoElement {
    let meta = snapshot.load.as_ref().and_then(|load| {
        let (running, tasks) = (load.running?, load.tasks?);
        Some(
            numeric(
                t!(
                    "status.details.running_of",
                    running = running,
                    tasks = tasks
                ),
                cx,
            )
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
        )
    });
    let mut processes: Vec<&ProcessLoad> = snapshot.processes.iter().flatten().collect();
    match order {
        ProcessOrder::Cpu => processes.sort_by(|a, b| {
            b.cpu
                .unwrap_or(0.)
                .total_cmp(&a.cpu.unwrap_or(0.))
                .then(b.memory.cmp(&a.memory))
        }),
        ProcessOrder::Memory => processes.sort_by_key(|process| std::cmp::Reverse(process.memory)),
    }
    processes.truncate(PROCESSES_SHOWN);
    let header = |id: &'static str, label: SharedString, column: ProcessOrder| {
        sort_header(
            id,
            label,
            column == order,
            Box::new(SortStatusProcesses(column)),
            dispatch,
            cx,
        )
    };
    card(
        "status-processes",
        CatalogIcon::LayoutList,
        t!("status.details.processes"),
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
                    .child(div().w(rems(3.5)).child("PID"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(t!("status.details.process_name")),
                    )
                    .child(div().w(rems(5.)).child(t!("status.details.process_user")))
                    .child(div().w(rems(4.)).child(header(
                        "status-sort-cpu",
                        "CPU".into(),
                        ProcessOrder::Cpu,
                    )))
                    .child(div().w(rems(5.5)).child(header(
                        "status-sort-memory",
                        t!("status.ring.memory"),
                        ProcessOrder::Memory,
                    ))),
            )
            .when(processes.is_empty(), |list| {
                list.child(
                    div()
                        .pt_2()
                        .child(note(t!("status.details.no_processes"), cx)),
                )
            })
            .children(processes.into_iter().map(|process| {
                h_flex()
                    .id(("status-process", process.pid as u64))
                    .test_support()
                    .gap_2()
                    .py_0p5()
                    .child(
                        numeric(process.pid.to_string(), cx)
                            .w(rems(3.5))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(process.name.clone()),
                    )
                    .child(
                        div()
                            .w(rems(5.))
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(process.user.clone().unwrap_or_default()),
                    )
                    .child(
                        numeric(process.cpu.map_or("—".into(), format_percent), cx)
                            .w(rems(4.))
                            .text_right(),
                    )
                    .child(
                        numeric(format_bytes(process.memory), cx)
                            .w(rems(5.5))
                            .text_right(),
                    )
            })),
    )
    .child(note(t!("status.details.processes_note"), cx))
}

fn render_services(units: &[String], cx: &App) -> impl IntoElement {
    card(
        "status-services",
        IconName::CircleX,
        t!("status.details.services"),
        None,
        cx,
    )
    .when(units.is_empty(), |card| {
        card.child(
            h_flex()
                .gap_1p5()
                .text_sm()
                .child(
                    Icon::new(IconName::CircleCheck)
                        .small()
                        .text_color(cx.theme().success),
                )
                .child(t!("status.details.no_failed_services")),
        )
    })
    .children(units.iter().map(|unit| {
        h_flex()
            .id(SharedString::from(format!("status-unit:{unit}")))
            .test_support()
            .gap_1p5()
            .text_sm()
            .child(
                Icon::new(IconName::CircleX)
                    .small()
                    .text_color(cx.theme().danger),
            )
            .child(numeric(unit.clone(), cx).min_w_0().truncate())
    }))
}

fn render_system(
    host: &Host,
    system: &SystemInfo,
    uptime: Option<std::time::Duration>,
    cx: &App,
) -> impl IntoElement {
    let field = |id: &'static str, label: SharedString, value: String| {
        v_flex()
            .min_w_0()
            .gap_0p5()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(
                div()
                    .id(id)
                    .test_support()
                    .aria_label(value.clone())
                    .text_sm()
                    .truncate()
                    .child(value),
            )
    };
    card(
        "status-system",
        IconName::Info,
        t!("status.details.system_info"),
        None,
        cx,
    )
    .child(
        div()
            .grid()
            .grid_cols(2)
            .gap_x_4()
            .gap_y_3()
            .child(field(
                "status-host-name",
                t!("status.details.host_name"),
                system.host_name.clone(),
            ))
            .child(field(
                "status-address",
                t!("status.details.address"),
                host.address.to_string(),
            ))
            .child(field(
                "status-os",
                t!("status.details.os"),
                system.os.clone(),
            ))
            .child(field(
                "status-kernel",
                t!("status.details.kernel"),
                system.kernel.clone(),
            ))
            .child(field(
                "status-arch",
                t!("status.details.arch"),
                system.arch.clone(),
            ))
            .child(field(
                "status-uptime",
                t!("status.details.uptime"),
                uptime
                    .map(|uptime| format_uptime(uptime).to_string())
                    .unwrap_or_default(),
            )),
    )
}

/// The last three minutes of one figure, oldest on the left. `max` fixes the
/// top, as for a share; without it the top is the highest point.
fn chart(
    id: &'static str,
    history: &[Point],
    value: fn(&Point) -> Option<f64>,
    max: Option<f64>,
    color: Hsla,
    format: fn(f64) -> String,
) -> impl IntoElement {
    let points: Vec<(SharedString, f64)> = history
        .iter()
        .filter_map(|point| {
            let at = point.at.as_secs();
            Some((
                SharedString::from(format!("{}:{:02}", at / 60, at % 60)),
                value(point)?,
            ))
        })
        .collect();
    let top = max.unwrap_or_else(|| points.iter().map(|(_, value)| *value).fold(1., f64::max));
    div().h(rems(6.)).w_full().when(points.len() > 1, |frame| {
        frame.child(
            AreaChart::new(points)
                .id(id)
                .x(|(at, _)| at.clone())
                .y(|(_, value)| *value)
                .stroke(color)
                .fill(color.opacity(0.15))
                .linear()
                .x_axis(false)
                .grid(false)
                .y_domain(0., top)
                .tooltip_value(move |_, _, value| format(value).into()),
        )
    })
}

/// A quiet line under a card's figures.
pub(super) fn note(text: SharedString, cx: &App) -> impl IntoElement {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}
