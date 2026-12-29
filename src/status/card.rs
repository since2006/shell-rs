//! A host's card on 状态: how its connection stands, and three rings (CPU,
//! memory, disk) beside its network, as on the phones. Under them, on a
//! host that has them, its GPUs and its Docker containers.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    progress::ProgressCircle,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellrs_monitor::containers::Containers;
use shellrs_monitor::{DiskUsage, Level, Snapshot};

use super::{HostStatus, Phase, StatusRing, accelerators, containers};
use crate::app::{
    AnswerStatusPrompt, CatalogIcon, FlipStatusRing, OpenTerminalFromStatus, ReconnectStatusHost,
    ShowStatusDetails,
};
use crate::connection::{AuthenticationRequest, ConnectionPrompt, ConnectionPromptKind};
use crate::host::{Host, HostId, HostOs};
use crate::i18n::t;
use crate::settings::StatusRings;
use crate::shared::{HostMark, format_percent, format_rate, load_color, numeric};

/// What a card, or a row of the table, shows of a host: taken by the panel,
/// so drawing it reads no entity.
pub(super) struct CardModel {
    pub host: HostId,
    pub name: SharedString,
    pub address: SharedString,
    pub os: Option<HostOs>,
    /// The part of its group's path the page's tab does not say.
    pub group: Option<SharedString>,
    pub status: HostStatus,
    pub prompt: Option<ConnectionPrompt>,
}

impl CardModel {
    pub fn new(
        host: &Host,
        status: &HostStatus,
        prompt: Option<ConnectionPrompt>,
        group: Option<SharedString>,
    ) -> Self {
        Self {
            host: host.id,
            name: host.name.clone(),
            address: host.address.clone(),
            os: host.os,
            group,
            status: status.clone(),
            prompt,
        }
    }

    /// What a click on the card or the row does: whatever it most needs.
    pub fn click(&self) -> Option<Box<dyn Action>> {
        match self.status.phase {
            Phase::Asking => Some(Box::new(AnswerStatusPrompt(self.host))),
            Phase::Failed(_) | Phase::Declined => Some(Box::new(ReconnectStatusHost(self.host))),
            _ if opens_details(&self.status) => Some(Box::new(ShowStatusDetails(self.host))),
            _ => None,
        }
    }

    /// Whether the host is one whose load can be read at all.
    pub fn has_figures(&self) -> bool {
        !matches!(self.status.phase, Phase::Unsupported(_) | Phase::ShellOnly)
    }
}

/// Whether a click on the host's card opens its details, rather than ask,
/// reconnect, or nothing: what the details step through from host to host.
pub(super) fn opens_details(status: &HostStatus) -> bool {
    match status.phase {
        Phase::Asking
        | Phase::Failed(_)
        | Phase::Declined
        | Phase::Unsupported(_)
        | Phase::ShellOnly => false,
        _ => status
            .reading
            .as_deref()
            .is_some_and(|reading| reading.snapshot.is_some()),
    }
}

/// Whether a host that is up has something at 90% or more, the CPU, the
/// memory or its main disk, or its GPUs are in trouble: what the page's
/// summary counts. Its containers' trouble is theirs, not the host's.
pub(super) fn is_alerting(status: &HostStatus) -> bool {
    if status.gpu.as_ref().is_some_and(|gpu| gpu.alerting()) {
        return true;
    }
    let Some(reading) = status.reading.as_deref() else {
        return false;
    };
    let Some(snapshot) = reading.snapshot.as_ref() else {
        return false;
    };
    let critical = |percent: f64| Level::of(percent) == Level::Critical;
    snapshot.cpu.as_ref().is_some_and(|cpu| critical(cpu.total))
        || critical(snapshot.memory.percent())
        || main_disk(reading.disks.as_deref()).is_some_and(|disk| critical(disk.percent()))
}

/// `/`, or the biggest disk where there is none.
pub(super) fn main_disk(disks: Option<&[DiskUsage]>) -> Option<&DiskUsage> {
    let disks = disks?;
    disks
        .iter()
        .find(|disk| disk.mount == "/")
        .or_else(|| disks.iter().max_by_key(|disk| disk.total))
}

/// The last minute's load as a share of the cores, 100 when every core has
/// a process running or waiting.
pub(super) fn load_share(snapshot: &Snapshot) -> Option<f64> {
    let load = snapshot.load.as_ref()?;
    (snapshot.core_count > 0).then(|| load.one * 100. / snapshot.core_count as f64)
}

/// 「12 天 3 小时」, 「3 小时 5 分钟」: how long a host has been up, to the
/// precision a glance wants.
pub(super) fn format_uptime(uptime: Duration) -> SharedString {
    let minutes = uptime.as_secs() / 60;
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => t!("status.uptime.minutes", minutes = minutes),
        (0, _) if minutes == 0 => t!("status.uptime.hours", hours = hours),
        (0, _) => t!(
            "status.uptime.hours_minutes",
            hours = hours,
            minutes = minutes
        ),
        (_, 0) => t!("status.uptime.days", days = days),
        _ => t!("status.uptime.days_hours", days = days, hours = hours),
    }
}

pub(super) fn render_card(
    card: CardModel,
    rings: StatusRings,
    dispatch: &FocusHandle,
    right_clicked: &Rc<Cell<Option<HostId>>>,
    cx: &App,
) -> AnyElement {
    let host = card.host;
    let reading = card.status.reading.clone();
    let snapshot = reading
        .as_deref()
        .and_then(|reading| reading.snapshot.as_ref());
    let click = card.click();
    let figures = card.has_figures();
    let live = card.status.phase.is_live();
    let pressed = right_clicked.clone();
    let terminal = dispatch.clone();
    let clicks = dispatch.clone();
    v_flex()
        .id(("status-card", host.0))
        .test_support()
        .aria_label(card.name.clone())
        .min_w_0()
        .gap_3()
        .p_3()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(crate::terminal::TerminalBackground::surface(
            cx.theme().background,
            cx,
        ))
        // The grid's menu is about the card right-clicked; capture runs
        // before the grid's, which clears it, bubbles.
        .on_mouse_down(MouseButton::Right, move |_, _, _| pressed.set(Some(host)))
        .when_some(click, |card, action| {
            card.cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .on_click(move |_, window, cx| {
                    clicks.dispatch_action(action.boxed_clone().as_ref(), window, cx)
                })
        })
        .child(
            h_flex()
                .gap_3()
                .min_w_0()
                .child(
                    HostMark::new(
                        ("status-card-mark", host.0),
                        card.name.clone(),
                        card.address.clone(),
                        card.os,
                    )
                    .without_tooltip(),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            // The name first; its group in what room is left.
                            h_flex()
                                .gap_1p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .max_w(relative(0.75))
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(card.name.clone()),
                                )
                                .when_some(card.group.clone(), |row, group| {
                                    row.child(
                                        div()
                                            .id(("status-card-group", host.0))
                                            .test_support()
                                            .aria_label(group.clone())
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(group),
                                    )
                                }),
                        )
                        .child(status_line(&card, cx)),
                )
                .child(
                    Button::new(("status-card-terminal", host.0))
                        .ghost()
                        .small()
                        .icon(Icon::new(CatalogIcon::SquareTerminal))
                        .tooltip(t!("status.card.open_terminal"))
                        .on_click(move |_, window, cx| {
                            terminal.dispatch_action(&OpenTerminalFromStatus(host), window, cx)
                        }),
                ),
        )
        .when_some(snapshot.filter(|_| figures), |column, snapshot| {
            let disk = main_disk(reading.as_deref().and_then(|r| r.disks.as_deref()));
            column.child(
                h_flex()
                    .justify_between()
                    .gap_3()
                    // What was read last, no longer the host's as it is now.
                    .when(!live, |row| row.opacity(0.5))
                    .child(
                        h_flex()
                            .gap_3()
                            .child(cpu_ring(host, snapshot, rings.load, dispatch, cx))
                            .child(memory_ring(host, snapshot, rings.swap, dispatch, cx))
                            .when_some(disk, |row, disk| {
                                row.child(disk_ring(
                                    host,
                                    snapshot,
                                    disk,
                                    rings.disk_busy,
                                    dispatch,
                                    cx,
                                ))
                            }),
                    )
                    .child(network_and_load(
                        host,
                        snapshot,
                        card.status.containers.as_deref(),
                        dispatch,
                        cx,
                    )),
            )
        })
        .when(figures, |column| {
            column.children(gpu_row(&card, dispatch, cx))
        })
        .into_any_element()
}

/// The GPUs, under a line: a row of their own, as a bar a device takes the
/// card's width; nothing on a host without.
fn gpu_row(card: &CardModel, dispatch: &FocusHandle, cx: &App) -> Option<AnyElement> {
    let gpu = card.status.gpu.as_deref()?;
    Some(
        div()
            .id(("status-card-gpu-row", card.host.0))
            .min_w_0()
            .pt_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .when(!card.status.phase.is_live(), |row| row.opacity(0.5))
            .child(accelerators::card_part(card.host, gpu, dispatch, cx))
            .into_any_element(),
    )
}

/// Where a host's connection stands: its dot or icon, and the words.
pub(super) struct Standing {
    pub text: SharedString,
    color: Hsla,
    icon: Option<Icon>,
    /// Waits for the user, or failed: the words take the colour too.
    pressing: bool,
}

impl Standing {
    pub fn mark(&self) -> AnyElement {
        match &self.icon {
            Some(icon) => icon
                .clone()
                .xsmall()
                .text_color(self.color)
                .into_any_element(),
            None => div()
                .flex_shrink_0()
                .size_2()
                .rounded_full()
                .bg(self.color)
                .into_any_element(),
        }
    }

    pub fn text_color(&self, cx: &App) -> Hsla {
        if self.pressing {
            self.color
        } else {
            cx.theme().muted_foreground
        }
    }
}

/// How `host` stands: 「在线」 while it is read.
pub(super) fn standing(host: &CardModel, cx: &App) -> Standing {
    let theme = cx.theme();
    let status = &host.status;
    let (color, text, icon): (Hsla, SharedString, Option<Icon>) = match &status.phase {
        Phase::Connected => match (&status.problem, &status.reading) {
            (Some(problem), _) => (
                theme.warning,
                t!("status.card.read_failed", reason = problem),
                Some(Icon::new(IconName::TriangleAlert)),
            ),
            (None, Some(_)) => (theme.success, t!("status.card.online"), None),
            (None, None) => (theme.success, t!("status.card.reading"), None),
        },
        Phase::Idle => (theme.muted_foreground, t!("status.card.idle"), None),
        Phase::Queued => (theme.warning, t!("status.card.queued"), None),
        Phase::Connecting => (theme.warning, t!("status.card.connecting"), None),
        Phase::Asking => (
            theme.warning,
            asking(host.prompt.as_ref()),
            Some(Icon::new(CatalogIcon::KeyRound)),
        ),
        Phase::Reconnecting { attempt, reason } => (
            theme.warning,
            t!(
                "status.card.reconnecting",
                attempt = attempt,
                reason = reason
            ),
            None,
        ),
        Phase::Unsupported(Some(system)) => (
            theme.muted_foreground,
            t!("status.card.unsupported_named", system = system),
            None,
        ),
        Phase::Unsupported(None) => (theme.muted_foreground, t!("status.card.unsupported"), None),
        Phase::ShellOnly => (theme.muted_foreground, t!("status.card.shell_only"), None),
        Phase::Declined => (theme.muted_foreground, t!("status.card.declined"), None),
        Phase::Failed(reason) => (
            theme.danger,
            t!("status.card.failed", reason = reason),
            Some(Icon::new(IconName::CircleX)),
        ),
    };
    Standing {
        text,
        color,
        icon,
        pressing: matches!(status.phase, Phase::Asking | Phase::Failed(_)),
    }
}

/// The dot and what it means: 「在线 · 23 ms · 运行 12 天」 while up, else
/// where the connection stands.
fn status_line(card: &CardModel, cx: &App) -> impl IntoElement {
    let standing = standing(card, cx);
    let mut parts = vec![standing.text.clone()];
    if let (Phase::Connected, None, Some(reading)) = (
        &card.status.phase,
        &card.status.problem,
        card.status.reading.as_deref(),
    ) {
        if let Some(latency) = reading.latency {
            parts.push(t!("status.card.latency", ms = latency.as_millis()));
        }
        if let Some(uptime) = reading.snapshot.as_ref().and_then(|s| s.uptime) {
            parts.push(t!("status.card.uptime", uptime = format_uptime(uptime)));
        }
    }
    let text = parts
        .into_iter()
        .reduce(|list, next| t!("status.card.joined", list = list, next = next))
        .unwrap_or_default();
    let tooltip = text.clone();
    h_flex()
        .id(("status-card-line", card.host.0))
        .test_support()
        .aria_label(text.clone())
        .min_w_0()
        .gap_1p5()
        .text_xs()
        .text_color(standing.text_color(cx))
        .child(standing.mark())
        .child(div().min_w_0().truncate().child(text))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
}

/// What the card asks the user to click for.
fn asking(prompt: Option<&ConnectionPrompt>) -> SharedString {
    match prompt.map(ConnectionPrompt::kind) {
        Some(ConnectionPromptKind::UnknownHost(_)) => t!("status.card.asking_unknown_host"),
        Some(ConnectionPromptKind::HostKeyChanged(_)) => t!("status.card.asking_key_changed"),
        Some(ConnectionPromptKind::Authentication(prompt)) => match prompt.request() {
            AuthenticationRequest::Passphrase { .. } => t!("status.card.asking_passphrase"),
            AuthenticationRequest::Password { .. }
            | AuthenticationRequest::KeyboardInteractive { .. } => {
                t!("status.card.asking_password")
            }
        },
        None => t!("status.card.asking_password"),
    }
}

fn cpu_ring(
    host: HostId,
    snapshot: &Snapshot,
    load: bool,
    dispatch: &FocusHandle,
    cx: &App,
) -> AnyElement {
    let hint = if load {
        t!("status.ring.hint_cpu")
    } else {
        t!("status.ring.hint_load")
    };
    let flip = Some((StatusRing::Cpu, hint));
    if load {
        let value = snapshot.load.as_ref().map(|load| format_load(load.one));
        ring(
            ("status-ring-load", host.0),
            t!("status.ring.load"),
            load_share(snapshot),
            value,
            flip,
            dispatch,
            cx,
        )
    } else {
        let total = snapshot.cpu.as_ref().map(|cpu| cpu.total);
        ring(
            ("status-ring-cpu", host.0),
            "CPU".into(),
            total,
            None,
            flip,
            dispatch,
            cx,
        )
    }
}

fn memory_ring(
    host: HostId,
    snapshot: &Snapshot,
    swap: bool,
    dispatch: &FocusHandle,
    cx: &App,
) -> AnyElement {
    let memory = &snapshot.memory;
    // No swap to show: the memory alone, and nothing to turn.
    if memory.swap_total == 0 {
        return ring(
            ("status-ring-memory", host.0),
            t!("status.ring.memory"),
            Some(memory.percent()),
            None,
            None,
            dispatch,
            cx,
        );
    }
    let hint = if swap {
        t!("status.ring.hint_memory")
    } else {
        t!("status.ring.hint_swap")
    };
    if swap {
        ring(
            ("status-ring-swap", host.0),
            t!("status.ring.swap"),
            Some(memory.swap_percent()),
            None,
            Some((StatusRing::Memory, hint)),
            dispatch,
            cx,
        )
    } else {
        ring(
            ("status-ring-memory", host.0),
            t!("status.ring.memory"),
            Some(memory.percent()),
            None,
            Some((StatusRing::Memory, hint)),
            dispatch,
            cx,
        )
    }
}

fn disk_ring(
    host: HostId,
    snapshot: &Snapshot,
    disk: &DiskUsage,
    busy: bool,
    dispatch: &FocusHandle,
    cx: &App,
) -> AnyElement {
    let title = t!("status.ring.disk", mount = disk.mount);
    // A host that tells no disk I/O has only the space to show.
    if snapshot.disk_io.is_none() {
        return ring(
            ("status-ring-disk", host.0),
            title,
            Some(disk.percent()),
            None,
            None,
            dispatch,
            cx,
        );
    }
    let hint = if busy {
        t!("status.ring.hint_disk_space")
    } else {
        t!("status.ring.hint_disk_busy")
    };
    if busy {
        ring(
            ("status-ring-disk-busy", host.0),
            "I/O".into(),
            snapshot.disk_busy(),
            None,
            Some((StatusRing::Disk, hint)),
            dispatch,
            cx,
        )
    } else {
        ring(
            ("status-ring-disk", host.0),
            title,
            Some(disk.percent()),
            None,
            Some((StatusRing::Disk, hint)),
            dispatch,
            cx,
        )
    }
}

/// A ring with its share, or `value`, in the middle and its title under it,
/// red with a warning at 90%. `flip` turns every card's ring of its kind to
/// its other side on a click, and says so.
fn ring(
    id: impl Into<ElementId>,
    title: SharedString,
    percent: Option<f64>,
    value: Option<String>,
    flip: Option<(StatusRing, SharedString)>,
    dispatch: &FocusHandle,
    cx: &App,
) -> AnyElement {
    let id: ElementId = id.into();
    let color = percent.map_or(cx.theme().muted_foreground, |percent| {
        load_color(percent, cx)
    });
    let critical = percent.is_some_and(|percent| Level::of(percent) == Level::Critical);
    let shown = value.unwrap_or_else(|| {
        percent.map_or("—".into(), |percent| {
            format!("{}", percent.round() as u32)
        })
    });
    let label = match percent {
        Some(percent) => format!("{title} {}", format_percent(percent)),
        None => format!("{title} —"),
    };
    let dispatch = dispatch.clone();
    v_flex()
        .id(id.clone())
        .test_support()
        .aria_label(label)
        .items_center()
        .gap_1()
        .w(rems(4.))
        .child(
            ProgressCircle::new(ElementId::NamedChild(id.into(), "circle".into()))
                .value(percent.unwrap_or(0.).clamp(0., 100.) as f32)
                .color(color)
                .size(rems(3.5))
                .child(
                    numeric(shown, cx)
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color),
                ),
        )
        .child(
            h_flex()
                .max_w_full()
                .gap_0p5()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .when(critical, |row| {
                    row.child(
                        Icon::new(IconName::TriangleAlert)
                            .xsmall()
                            .text_color(cx.theme().danger),
                    )
                })
                .child(div().min_w_0().truncate().child(title)),
        )
        .when_some(flip, |tile, (ring, hint)| {
            tile.cursor_pointer()
                .rounded(cx.theme().radius)
                .hover(|style| style.bg(cx.theme().secondary_hover))
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .on_click(move |_, window, cx| {
                    // Not the card's click too.
                    cx.stop_propagation();
                    dispatch.dispatch_action(&FlipStatusRing(ring), window, cx)
                })
        })
        .into_any_element()
}

/// The main interface's rates, down over up, the last minute's load, and
/// how many containers run: as tall as the rings, so a host with Docker
/// takes no more room than one without.
fn network_and_load(
    host: HostId,
    snapshot: &Snapshot,
    containers: Option<&Containers>,
    dispatch: &FocusHandle,
    cx: &App,
) -> impl IntoElement {
    let rate = |rate: Option<f64>| rate.map_or("—".into(), format_rate);
    let interface = snapshot.main_interface();
    v_flex()
        .id(("status-card-network", host.0))
        .test_support()
        .flex_shrink_0()
        .items_end()
        .gap_1()
        .text_xs()
        // Four lines in a ring's height.
        .line_height(rems(1.))
        .when_some(interface, |column, interface| {
            let (down, up) = (rate(interface.received), rate(interface.transmitted));
            column
                .aria_label(t!("status.card.rates", down = down, up = up))
                .child(direction(IconName::ArrowDown, cx.theme().info, down, cx))
                .child(direction(IconName::ArrowUp, cx.theme().success, up, cx))
        })
        .when_some(snapshot.load.as_ref(), |column, load| {
            column.child(
                numeric(t!("status.card.load", load = format_load(load.one)), cx)
                    .text_color(cx.theme().muted_foreground),
            )
        })
        .when_some(containers, |column, containers| {
            column.child(containers::card_part(host, containers, dispatch, cx))
        })
}

fn direction(icon: IconName, color: Hsla, rate: String, cx: &App) -> impl IntoElement {
    h_flex()
        .gap_1()
        .child(Icon::new(icon).xsmall().text_color(color))
        .child(numeric(rate, cx))
}

/// 「0.52」.
pub(super) fn format_load(load: f64) -> String {
    format!("{load:.2}")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use shellrs_monitor::DiskUsage;

    use super::{format_uptime, main_disk};

    #[test]
    fn uptime_reads_to_a_glance() {
        crate::i18n::isolate_thread();
        crate::i18n::set_locale("zh-CN");
        assert_eq!(format_uptime(Duration::from_secs(59)), "0 分钟");
        assert_eq!(format_uptime(Duration::from_secs(3 * 3600)), "3 小时");
        assert_eq!(
            format_uptime(Duration::from_secs(3 * 3600 + 5 * 60)),
            "3 小时 5 分钟"
        );
        assert_eq!(format_uptime(Duration::from_secs(12 * 86_400)), "12 天");
        assert_eq!(
            format_uptime(Duration::from_secs(12 * 86_400 + 3 * 3600 + 59)),
            "12 天 3 小时"
        );
    }

    #[test]
    fn the_main_disk_is_the_root_or_the_biggest() {
        let disk = |mount: &str, total: u64| DiskUsage {
            mount: mount.into(),
            total,
            used: 0,
            available: total,
        };
        let disks = [disk("/data", 9), disk("/", 1), disk("/srv", 5)];
        assert_eq!(main_disk(Some(&disks)).unwrap().mount, "/");
        let disks = [disk("/data", 9), disk("/srv", 50)];
        assert_eq!(main_disk(Some(&disks)).unwrap().mount, "/srv");
        assert!(main_disk(Some(&[])).is_none());
        assert!(main_disk(None).is_none());
    }
}
