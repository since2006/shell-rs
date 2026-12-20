//! A host's GPUs or NPUs on 状态: a part of its card's bottom row, and a
//! section of its details. Only trouble is red: a device unwell or hot, one
//! gone, a tool that failed or hung. How busy they are and how full their
//! memory is are how training and serving run, so neither is coloured.

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, progress::Progress, tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellrs_monitor::Level;
use shellrs_monitor::gpu::{Device, GpuError, GpuReading, GpuStatus, heat};

use super::details::note;
use crate::app::{CatalogIcon, ShowStatusGpu};
use crate::gpu::{
    describe_error, describe_health, format_memory, format_power, format_process_memory,
    format_share, format_temperature,
};
use crate::host::HostId;
use crate::i18n::{t, tn};
use crate::shared::{card, numeric};

/// The most devices a card draws a bar for; a host with more shows the
/// figures alone.
const MAX_BARS: usize = 16;
/// How many of the processes computing on them the details list, the most
/// memory first.
const PROCESSES_SHOWN: usize = 10;

/// 「GPU」, or 「NPU」 where every device is an Ascend.
fn kind(reading: Option<&GpuReading>) -> &'static str {
    if reading.is_some_and(GpuReading::all_npus) {
        "NPU"
    } else {
        "GPU"
    }
}

fn devices(gpu: &GpuStatus) -> &[Device] {
    gpu.reading
        .as_ref()
        .map_or(&[][..], |reading| reading.devices.as_slice())
}

/// The colour of a temperature: none below warm.
fn heat_color(celsius: Option<f32>, cx: &App) -> Option<Hsla> {
    match heat(celsius?) {
        Level::Normal => None,
        Level::High => Some(cx.theme().warning),
        Level::Critical => Some(cx.theme().danger),
    }
}

/// What is wrong, a line each: the readings stopped, a device gone, what a
/// tool said, a device unwell.
fn problems(gpu: &GpuStatus) -> Vec<SharedString> {
    let mut lines = Vec::new();
    if gpu.stopped {
        lines.push(t!("status.gpu.stopped"));
    }
    if gpu.missing > 0 {
        lines.push(tn!("status.gpu.missing", gpu.missing));
    }
    if let Some(reading) = &gpu.reading {
        lines.extend(
            reading
                .errors
                .iter()
                // Said once, as why the readings stopped.
                .filter(|error| !(gpu.stopped && matches!(error, GpuError::TimedOut { .. })))
                .map(|error| SharedString::from(describe_error(error))),
        );
    }
    for device in devices(gpu) {
        if device.health.level() != Level::Normal {
            lines.push(t!(
                "status.gpu.device_problem",
                device = device.label,
                problem = describe_health(&device.health)
            ));
        } else if device.alerting() {
            lines.push(t!(
                "status.gpu.device_problem",
                device = device.label,
                problem = t!(
                    "status.gpu.too_hot",
                    temperature = format_temperature(device.temperature)
                )
            ));
        }
    }
    lines
}

/// 「GPU 0 · 97% · 61.2 / 80 GB · 71 °C」.
fn device_line(device: &Device) -> String {
    format!(
        "{} · {} · {} · {}",
        device.label,
        format_share(device.utilization),
        format_memory(device.memory_used, device.memory_total),
        format_temperature(device.temperature)
    )
}

/// The GPU part of a card's bottom row: 「GPU ×8 ▇▇▇▇▇▁▇▇ 显存 72% 76 °C」,
/// a bar a device as busy as it is, red for one in trouble; each device and
/// what is wrong on hover. A click opens the details there.
pub(super) fn card_part(
    host: HostId,
    gpu: &GpuStatus,
    dispatch: &FocusHandle,
    cx: &App,
) -> AnyElement {
    let devices = devices(gpu);
    let kind = kind(gpu.reading.as_ref());
    let label = if devices.is_empty() {
        kind.to_owned()
    } else {
        format!("{kind} ×{}", devices.len())
    };
    let summary = gpu
        .reading
        .as_ref()
        .map(GpuReading::summary)
        .unwrap_or_default();
    let problems = problems(gpu);
    let lines = hover_lines(gpu);
    let mut aria = vec![SharedString::from(label.clone())];
    let dispatch = dispatch.clone();
    let row = h_flex()
        .id(("status-card-gpu", host.0))
        .test_support()
        .min_w_0()
        .gap_2()
        .px_1()
        .py_0p5()
        .rounded(cx.theme().radius)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .cursor_pointer()
        .hover(|style| style.bg(cx.theme().secondary_hover))
        .when(gpu.alerting(), |row| {
            row.child(
                Icon::new(IconName::TriangleAlert)
                    .xsmall()
                    .text_color(cx.theme().danger),
            )
        })
        .child(
            numeric(label, cx)
                .flex_shrink_0()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().foreground),
        )
        .when(
            !gpu.stopped && (1..=MAX_BARS).contains(&devices.len()),
            |row| row.child(bars(host, devices, cx)),
        );
    let row = if gpu.stopped {
        let text = t!("status.gpu.stopped_short");
        aria.push(text.clone());
        row.child(
            div()
                .min_w_0()
                .truncate()
                .text_color(cx.theme().danger)
                .child(text),
        )
    } else {
        let memory = summary.memory_percent().map(|percent| {
            t!(
                "status.gpu.memory_share",
                percent = format_share(Some(percent))
            )
        });
        let temperature = summary
            .temperature
            .map(|celsius| format_temperature(Some(celsius)));
        aria.extend(memory.clone());
        aria.extend(temperature.clone().map(SharedString::from));
        row.when_some(memory, |row, memory| {
            row.child(numeric(memory, cx).flex_shrink_0())
        })
        .when_some(temperature, |row, temperature| {
            row.child(
                numeric(temperature, cx)
                    .flex_shrink_0()
                    .when_some(heat_color(summary.temperature, cx), |text, color| {
                        text.text_color(color)
                    }),
            )
        })
    };
    let aria = aria
        .into_iter()
        .chain(problems)
        .reduce(|list, next| t!("status.card.joined", list = list, next = next))
        .unwrap_or_default();
    row.aria_label(aria)
        .tooltip(move |window, cx| tooltip(lines.clone()).build(window, cx))
        .on_click(move |_, window, cx| {
            // Not the card's click too.
            cx.stop_propagation();
            dispatch.dispatch_action(&ShowStatusGpu(host), window, cx)
        })
        .into_any_element()
}

/// Each device, then what is wrong: what hovering the card's part or the
/// table's cell tells.
fn hover_lines(gpu: &GpuStatus) -> Vec<(SharedString, bool)> {
    let devices = devices(gpu)
        .iter()
        .map(|device| (device_line(device).into(), false));
    let problems = problems(gpu).into_iter().map(|line| (line, true));
    devices.chain(problems).collect()
}

/// How busy the devices are on average, which the table sorts by.
pub(super) fn busy(gpu: &GpuStatus) -> Option<f32> {
    if gpu.stopped {
        return None;
    }
    gpu.reading.as_ref()?.summary().utilization
}

/// The parts of the table's cell: 「×8」, 「97%」, 「76 °C」; or that the
/// readings stopped.
fn cell_parts(gpu: &GpuStatus) -> Vec<SharedString> {
    if gpu.stopped {
        return vec![t!("status.gpu.stopped_short")];
    }
    let Some(reading) = gpu.reading.as_ref().filter(|r| !r.devices.is_empty()) else {
        return vec!["—".into()];
    };
    let summary = reading.summary();
    vec![
        format!("×{}", reading.devices.len()).into(),
        format_share(summary.utilization).into(),
        format_temperature(summary.temperature).into(),
    ]
}

pub(super) fn cell_label(gpu: &GpuStatus) -> SharedString {
    cell_parts(gpu)
        .into_iter()
        .reduce(|list, next| t!("status.card.joined", list = list, next = next))
        .unwrap_or_default()
}

/// The table's cell: 「⚠ ×8 97% 76 °C」, how many, how busy on average and
/// the hottest; each device and what is wrong on hover. A click opens the
/// details there.
pub(super) fn table_cell(
    host: HostId,
    gpu: &GpuStatus,
    dispatch: &FocusHandle,
    cx: &App,
) -> AnyElement {
    let lines = hover_lines(gpu);
    let dispatch = dispatch.clone();
    let hottest = gpu
        .reading
        .as_ref()
        .and_then(|reading| reading.summary().temperature);
    h_flex()
        .id(("status-row-gpu", host.0))
        .test_support()
        .aria_label(cell_label(gpu))
        .w_full()
        .justify_end()
        .gap_2()
        .cursor_pointer()
        .when(gpu.alerting(), |cell| {
            cell.child(
                Icon::new(IconName::TriangleAlert)
                    .xsmall()
                    .text_color(cx.theme().danger),
            )
        })
        .children(cell_parts(gpu).into_iter().enumerate().map(|(part, text)| {
            let color = match part {
                0 if gpu.stopped => Some(cx.theme().danger),
                0 => Some(cx.theme().muted_foreground),
                2 => heat_color(hottest, cx),
                _ => None,
            };
            numeric(text, cx)
                .flex_shrink_0()
                .when_some(color, |text, color| text.text_color(color))
        }))
        .tooltip(move |window, cx| tooltip(lines.clone()).build(window, cx))
        .on_click(move |_, window, cx| {
            // Not the row's click too.
            cx.stop_propagation();
            dispatch.dispatch_action(&ShowStatusGpu(host), window, cx)
        })
        .into_any_element()
}

/// Lines, the trouble red.
fn tooltip(lines: Vec<(SharedString, bool)>) -> Tooltip {
    Tooltip::element(move |_, cx| {
        v_flex()
            .gap_0p5()
            .children(lines.iter().map(|(line, trouble)| {
                div()
                    .when(*trouble, |line| line.text_color(cx.theme().danger))
                    .child(line.clone())
            }))
    })
}

/// A bar a device, as tall as it is busy: as the details' cores.
fn bars(host: HostId, devices: &[Device], cx: &App) -> impl IntoElement {
    h_flex()
        .id(("status-card-gpu-bars", host.0))
        .test_support()
        .flex_shrink_0()
        .items_end()
        .gap_0p5()
        .children(devices.iter().map(|device| {
            let color = if device.alerting() {
                cx.theme().danger
            } else {
                cx.theme().success
            };
            let busy = device.utilization.unwrap_or(0.).clamp(0., 100.) / 100.;
            div()
                .relative()
                .w(rems(0.3125))
                .h(rems(1.))
                .rounded_sm()
                .bg(color.opacity(0.2))
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .w_full()
                        .h(relative(busy))
                        .rounded_sm()
                        .bg(color),
                )
        }))
}

/// The details' section: the model and its driver, what is wrong, a row a
/// device, and the processes holding the most of their memory.
pub(super) fn render_gpu(gpu: &GpuStatus, cx: &App) -> impl IntoElement {
    let reading = gpu.reading.as_ref();
    let devices = devices(gpu);
    let meta = (!devices.is_empty()).then(|| {
        numeric(tn!("status.gpu.devices", devices.len()), cx)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    });
    let about: Vec<SharedString> = reading
        .into_iter()
        .flat_map(|reading| {
            let model = reading
                .model()
                .map(|model| SharedString::from(model.to_owned()));
            let driver = (!reading.drivers.is_empty())
                .then(|| t!("status.gpu.driver", version = reading.drivers.join(", ")));
            model.into_iter().chain(driver)
        })
        .collect();
    let about = about
        .into_iter()
        .reduce(|list, next| t!("status.card.joined", list = list, next = next));
    card("status-gpu", CatalogIcon::Gpu, kind(reading), meta, cx)
        .when_some(about, |card, about| {
            card.child(
                div()
                    .id("status-gpu-about")
                    .test_support()
                    .aria_label(about.clone())
                    .text_sm()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(about),
            )
        })
        .children(problems(gpu).into_iter().enumerate().map(|(index, line)| {
            h_flex()
                .id(("status-gpu-problem", index as u64))
                .test_support()
                .aria_label(line.clone())
                .items_start()
                .gap_1p5()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .xsmall()
                        .mt_0p5()
                        .flex_shrink_0(),
                )
                .child(div().min_w_0().child(line))
        }))
        .when(!devices.is_empty(), |card| {
            card.child(render_devices(devices, cx))
        })
        .when_some(
            reading.filter(|reading| !reading.processes.is_empty()),
            |card, reading| card.child(render_processes(reading, cx)),
        )
}

fn render_devices(devices: &[Device], cx: &App) -> impl IntoElement {
    let heading = |text: SharedString| div().text_right().child(text);
    v_flex()
        .text_xs()
        .child(
            h_flex()
                .gap_2()
                .pb_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .text_color(cx.theme().muted_foreground)
                .child(div().w(rems(4.)))
                .child(div().flex_1().min_w(rems(4.)).child(t!("status.gpu.usage")))
                .child(
                    div()
                        .flex_1()
                        .min_w(rems(4.))
                        .child(t!("status.gpu.memory")),
                )
                .child(heading(t!("status.gpu.temperature")).w(rems(3.)))
                .child(heading(t!("status.gpu.power")).w(rems(3.))),
        )
        .children(devices.iter().enumerate().map(|(index, device)| {
            let about: Vec<(SharedString, bool)> = [
                Some((device.name.clone().into(), false)),
                device.bus_id.clone().map(|bus| (bus.into(), false)),
                device.pstate.clone().map(|state| (state.into(), false)),
                Some((
                    t!(
                        "status.gpu.health",
                        health = describe_health(&device.health)
                    ),
                    device.health.level() != Level::Normal,
                )),
            ]
            .into_iter()
            .flatten()
            .collect();
            let temperature_color = heat_color(device.temperature, cx);
            h_flex()
                .id(("status-gpu-device", index as u64))
                .test_support()
                .aria_label(device_line(device))
                .gap_2()
                .py_0p5()
                .child(
                    h_flex()
                        .w(rems(4.))
                        .flex_shrink_0()
                        .gap_1()
                        .child(
                            div()
                                .size_1p5()
                                .flex_shrink_0()
                                .rounded_full()
                                .when(device.alerting(), |dot| dot.bg(cx.theme().danger)),
                        )
                        .child(numeric(device.label.clone(), cx).truncate()),
                )
                .child(share_bar(
                    SharedString::from(format!("status-gpu-usage-{index}")),
                    device.utilization,
                    format_share(device.utilization),
                    rems(2.5),
                    cx.theme().success,
                    cx,
                ))
                .child(share_bar(
                    SharedString::from(format!("status-gpu-memory-{index}")),
                    device.memory_percent(),
                    format_memory(device.memory_used, device.memory_total),
                    rems(6.5),
                    cx.theme().info,
                    cx,
                ))
                .child(
                    numeric(format_temperature(device.temperature), cx)
                        .w(rems(3.))
                        .text_right()
                        .when_some(temperature_color, |text, color| text.text_color(color)),
                )
                .child(
                    numeric(format_power(device.power), cx)
                        .w(rems(3.))
                        .text_right(),
                )
                .tooltip(move |window, cx| tooltip(about.clone()).build(window, cx))
        }))
}

/// A bar and its figure, sharing what a column gives them.
fn share_bar(
    id: SharedString,
    percent: Option<f32>,
    text: String,
    width: Rems,
    color: Hsla,
    cx: &App,
) -> impl IntoElement {
    h_flex()
        .flex_1()
        .min_w(rems(4.))
        .gap_1p5()
        .child(
            div().flex_1().min_w(rems(1.5)).child(
                Progress::new(id)
                    .small()
                    .value(percent.unwrap_or(0.))
                    .color(color),
            ),
        )
        .child(numeric(text, cx).w(width).flex_shrink_0().text_right())
}

fn render_processes(reading: &GpuReading, cx: &App) -> impl IntoElement {
    let mut processes: Vec<_> = reading.processes.iter().collect();
    processes.sort_by_key(|process| std::cmp::Reverse(process.memory));
    let more = processes.len().saturating_sub(PROCESSES_SHOWN);
    processes.truncate(PROCESSES_SHOWN);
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
                .child(div().flex_1().min_w_0().child(t!("status.gpu.process")))
                .child(div().w(rems(5.)).child(t!("status.details.process_user")))
                .child(div().w(rems(4.)).child(t!("status.gpu.device")))
                .child(
                    div()
                        .w(rems(4.5))
                        .text_right()
                        .child(t!("status.gpu.memory")),
                ),
        )
        .children(processes.into_iter().map(|process| {
            let device = process
                .device
                .and_then(|index| reading.devices.get(index))
                .map(|device| device.label.clone())
                .unwrap_or_default();
            h_flex()
                .id(("status-gpu-process", process.pid as u64))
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
                        .child(process.title().to_owned()),
                )
                .child(
                    div()
                        .w(rems(5.))
                        .truncate()
                        .text_color(cx.theme().muted_foreground)
                        .child(process.user.clone().unwrap_or_default()),
                )
                .child(numeric(device, cx).w(rems(4.)).truncate())
                .child(
                    numeric(format_process_memory(process.memory), cx)
                        .w(rems(4.5))
                        .text_right(),
                )
        }))
        .when(more > 0, |list| {
            list.child(
                div()
                    .pt_1()
                    .child(note(tn!("status.gpu.more_processes", more), cx)),
            )
        })
}
