//! 状态 as a table (issue #229): a row a host, for a page of many, with the
//! cards' figures in columns to compare and sort by.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    progress::Progress,
    table::{Column, ColumnSort, TableDelegate, TableState},
    tooltip::Tooltip,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellrs_monitor::{DiskUsage, InterfaceRate, Level, Snapshot};

use super::card::{CardModel, format_load, format_uptime, load_share, main_disk, standing};
use super::{Phase, accelerators, containers};
use crate::app::{CatalogIcon, OpenTerminalFromStatus};
use crate::host::HostId;
use crate::i18n::{t, tn};
use crate::shared::{HostMark, format_percent, format_rate, load_color, numeric};

/// A column, in the order they stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Field {
    Host,
    Group,
    State,
    Latency,
    Cpu,
    Load,
    Memory,
    Disk,
    Received,
    Sent,
    Gpu,
    Containers,
    Uptime,
}

const FIELDS: [Field; 13] = [
    Field::Host,
    Field::Group,
    Field::State,
    Field::Latency,
    Field::Cpu,
    Field::Load,
    Field::Memory,
    Field::Disk,
    Field::Received,
    Field::Sent,
    Field::Gpu,
    Field::Containers,
    Field::Uptime,
];

impl Field {
    fn key(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Group => "group",
            Self::State => "state",
            Self::Latency => "latency",
            Self::Cpu => "cpu",
            Self::Load => "load",
            Self::Memory => "memory",
            Self::Disk => "disk",
            Self::Received => "received",
            Self::Sent => "sent",
            Self::Gpu => "gpu",
            Self::Containers => "containers",
            Self::Uptime => "uptime",
        }
    }

    fn title(self) -> SharedString {
        match self {
            Self::Host => t!("status.column.host"),
            Self::Group => t!("status.column.group"),
            Self::State => t!("status.column.state"),
            Self::Latency => t!("status.column.latency"),
            Self::Cpu => "CPU".into(),
            Self::Load => t!("status.ring.load"),
            Self::Memory => t!("status.ring.memory"),
            Self::Disk => t!("status.column.disk"),
            Self::Received => t!("status.column.received"),
            Self::Sent => t!("status.column.sent"),
            Self::Gpu => "GPU/NPU".into(),
            Self::Containers => t!("status.containers.title"),
            Self::Uptime => t!("status.details.uptime"),
        }
    }

    /// How wide it is until dragged. Column widths are an API boundary that
    /// takes `Pixels`.
    fn width(self) -> Pixels {
        px(match self {
            Self::Host => 180.,
            Self::Group => 110.,
            Self::State => 104.,
            Self::Latency => 84.,
            Self::Cpu | Self::Memory | Self::Disk => 124.,
            Self::Load => 72.,
            Self::Received | Self::Sent => 114.,
            Self::Gpu => 150.,
            Self::Containers => 90.,
            Self::Uptime => 130.,
        })
    }

    /// Words start on the left; figures end on the right, to compare.
    fn is_text(self) -> bool {
        matches!(self, Self::Host | Self::Group | Self::State)
    }

    /// Read from the host, so dimmed once they are no longer current.
    fn is_figure(self) -> bool {
        !self.is_text()
    }
}

/// What a column sorts a host by.
#[derive(Debug, PartialEq, PartialOrd)]
enum SortKey {
    Number(f64),
    Text(String),
}

/// Which columns the page's hosts give something to show in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Extras {
    pub gpu: bool,
    pub containers: bool,
}

/// The rows and columns, for `DataTable`: snapshots the panel hands in.
pub(super) struct HostTable {
    /// The columns shown: those with something in them.
    fields: Vec<Field>,
    /// The widths columns were dragged to.
    widths: HashMap<Field, Pixels>,
    /// In the order shown.
    rows: Vec<CardModel>,
    /// The hosts in the host list's order.
    listed: Vec<HostId>,
    /// None is the host list's order.
    sort: Option<(Field, ColumnSort)>,
    /// The page's, where the rows' actions go from.
    dispatch: FocusHandle,
    /// The row right-clicked last, for the menu the page opens.
    right_clicked: Rc<Cell<Option<HostId>>>,
}

impl HostTable {
    pub fn new(dispatch: FocusHandle, right_clicked: Rc<Cell<Option<HostId>>>) -> Self {
        let mut table = Self {
            fields: Vec::new(),
            widths: HashMap::new(),
            rows: Vec::new(),
            listed: Vec::new(),
            sort: None,
            dispatch,
            right_clicked,
        };
        table.set_rows(Vec::new(), Extras::default());
        table
    }

    /// Show these hosts, given in the host list's order. Whether the columns
    /// changed, which the table takes again on a `refresh`.
    pub fn set_rows(&mut self, rows: Vec<CardModel>, extras: Extras) -> bool {
        let grouped = rows.iter().any(|row| row.group.is_some());
        let fields: Vec<Field> = FIELDS
            .into_iter()
            .filter(|field| match field {
                Field::Group => grouped,
                Field::Gpu => extras.gpu,
                Field::Containers => extras.containers,
                _ => true,
            })
            .collect();
        let changed = fields != self.fields;
        self.fields = fields;
        // Sorted by a column that is gone, the rows would be in an order
        // nothing explains.
        if self
            .sort
            .is_some_and(|(field, _)| !self.fields.contains(&field))
        {
            self.sort = None;
        }
        self.listed = rows.iter().map(|row| row.host).collect();
        self.rows = rows;
        self.sort_rows();
        changed
    }

    /// The hosts, in the order shown.
    pub fn order(&self) -> Vec<HostId> {
        self.rows.iter().map(|row| row.host).collect()
    }

    pub fn host(&self, row: usize) -> Option<HostId> {
        self.rows.get(row).map(|row| row.host)
    }

    pub fn position(&self, host: HostId) -> Option<usize> {
        self.rows.iter().position(|row| row.host == host)
    }

    pub fn set_widths(&mut self, widths: &[Pixels]) {
        self.widths
            .extend(self.fields.iter().copied().zip(widths.iter().copied()));
    }

    /// A click on a title, or on its arrow: the most first, then the least,
    /// then back to the host list's order.
    fn next_sort(&self, field: Field) -> Option<(Field, ColumnSort)> {
        match self.sort.filter(|(sorted, _)| *sorted == field) {
            Some((_, ColumnSort::Descending)) => Some((field, ColumnSort::Ascending)),
            Some(_) => None,
            None => Some((field, ColumnSort::Descending)),
        }
    }

    fn set_sort(&mut self, sort: Option<(Field, ColumnSort)>) {
        self.sort = sort;
        self.sort_rows();
    }

    /// Hosts that have nothing to compare come last, either way round; ties
    /// keep the host list's order.
    fn sort_rows(&mut self) {
        let listed = &self.listed;
        self.rows
            .sort_by_cached_key(|row| listed.iter().position(|host| *host == row.host));
        let Some((field, sort)) = self.sort else {
            return;
        };
        let mut rows: Vec<(Option<SortKey>, CardModel)> = std::mem::take(&mut self.rows)
            .into_iter()
            .map(|row| (sort_key(&row, field), row))
            .collect();
        rows.sort_by(|(a, _), (b, _)| match (a, b) {
            (Some(a), Some(b)) => {
                let order = a.partial_cmp(b).unwrap_or(Ordering::Equal);
                if sort == ColumnSort::Descending {
                    order.reverse()
                } else {
                    order
                }
            }
            (a, b) => a.is_none().cmp(&b.is_none()),
        });
        self.rows = rows.into_iter().map(|(_, row)| row).collect();
    }
}

/// The host's last reading of its load, unless it is one that has none.
fn snapshot(row: &CardModel) -> Option<&Snapshot> {
    row.status
        .reading
        .as_deref()
        .filter(|_| row.has_figures())
        .and_then(|reading| reading.snapshot.as_ref())
}

fn disk(row: &CardModel) -> Option<&DiskUsage> {
    let reading = row
        .status
        .reading
        .as_deref()
        .filter(|_| row.has_figures())?;
    main_disk(reading.disks.as_deref())
}

fn interface(row: &CardModel) -> Option<&InterfaceRate> {
    snapshot(row)?.main_interface()
}

/// What most needs looking at, the highest.
fn urgency(row: &CardModel) -> f64 {
    f64::from(match row.status.phase {
        Phase::Connected if row.status.problem.is_none() => 0u8,
        Phase::Queued | Phase::Connecting => 1,
        Phase::Idle => 2,
        Phase::Unsupported(_) | Phase::ShellOnly => 3,
        Phase::Connected => 4,
        Phase::Reconnecting { .. } => 5,
        Phase::Declined => 6,
        Phase::Asking => 7,
        Phase::Failed(_) => 8,
    })
}

fn sort_key(row: &CardModel, field: Field) -> Option<SortKey> {
    let number = match field {
        Field::Host => return Some(SortKey::Text(row.name.to_lowercase())),
        Field::Group => {
            return row
                .group
                .as_ref()
                .map(|group| SortKey::Text(group.to_lowercase()));
        }
        Field::State => Some(urgency(row)),
        Field::Latency => row
            .status
            .reading
            .as_deref()
            .filter(|_| row.has_figures())
            .and_then(|reading| reading.latency)
            .map(|latency| latency.as_secs_f64()),
        Field::Cpu => snapshot(row)
            .and_then(|snapshot| snapshot.cpu.as_ref())
            .map(|cpu| cpu.total),
        Field::Load => snapshot(row)
            .and_then(|snapshot| snapshot.load.as_ref())
            .map(|load| load.one),
        Field::Memory => snapshot(row).map(|snapshot| snapshot.memory.percent()),
        Field::Disk => disk(row).map(DiskUsage::percent),
        Field::Received => interface(row).and_then(|interface| interface.received),
        Field::Sent => interface(row).and_then(|interface| interface.transmitted),
        Field::Gpu => row
            .status
            .gpu
            .as_deref()
            .filter(|_| row.has_figures())
            .and_then(accelerators::busy)
            .map(f64::from),
        Field::Containers => row
            .status
            .containers
            .as_deref()
            .filter(|_| row.has_figures())
            .map(|containers| containers.running() as f64),
        Field::Uptime => snapshot(row)
            .and_then(|snapshot| snapshot.uptime)
            .map(|uptime| uptime.as_secs_f64()),
    };
    number.map(SortKey::Number)
}

/// What a cell says. None where the host has nothing to say there, or not
/// yet.
fn cell_text(row: &CardModel, field: Field, cx: &App) -> Option<SharedString> {
    match field {
        Field::Host => Some(row.name.clone()),
        Field::Group => row.group.clone(),
        Field::State => Some(standing(row, cx).text),
        Field::Gpu => row
            .status
            .gpu
            .as_deref()
            .filter(|_| row.has_figures())
            .map(accelerators::cell_label),
        Field::Containers => row
            .status
            .containers
            .as_deref()
            .filter(|_| row.has_figures())
            .map(|containers| tn!("status.containers.card", containers.running())),
        _ => {
            let SortKey::Number(number) = sort_key(row, field)? else {
                return None;
            };
            Some(match field {
                Field::Latency => {
                    t!("status.card.latency", ms = (number * 1000.).round() as u64)
                }
                Field::Load => format_load(number).into(),
                Field::Received | Field::Sent => format_rate(number).into(),
                Field::Uptime => format_uptime(std::time::Duration::from_secs_f64(number)),
                _ => format_percent(number).into(),
            })
        }
    }
}

impl TableDelegate for HostTable {
    fn columns_count(&self, _: &App) -> usize {
        self.fields.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    /// Titled as it is asked for, in the interface language.
    fn column(&self, col_ix: usize, _: &App) -> Column {
        let field = self.fields[col_ix];
        let sort = self
            .sort
            .filter(|(sorted, _)| *sorted == field)
            .map_or(ColumnSort::Default, |(_, sort)| sort);
        let width = self.widths.get(&field).copied();
        Column::new(field.key(), field.title())
            .min_width(px(56.))
            .width(width.unwrap_or_else(|| field.width()))
            .movable(false)
            .sort(sort)
            // The name stays in sight however far the figures scroll.
            .when(field == Field::Host, Column::fixed_left)
            .when(!field.is_text(), Column::text_right)
    }

    /// A click on a title sorts, not only one on its arrow.
    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let field = self.fields[col_ix];
        h_flex()
            .id(ElementId::Name(
                format!("status-column:{}", field.key()).into(),
            ))
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .when(!field.is_text(), |title| title.justify_end())
            .on_click(cx.listener(move |table, _, _, cx| {
                cx.stop_propagation();
                let delegate = table.delegate_mut();
                delegate.set_sort(delegate.next_sort(field));
                // The table keeps the arrows in its columns, which only a
                // `refresh` gives it again.
                table.refresh(cx);
                cx.notify();
            }))
            .child(div().min_w_0().truncate().child(field.title()))
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        let field = self.fields[col_ix];
        self.set_sort((sort != ColumnSort::Default).then_some((field, sort)));
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, cx: &App) -> Option<SharedString> {
        cell_text(self.rows.get(row_ix)?, self.fields[col_ix], cx)
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let Some(row) = self.rows.get(row_ix) else {
            return div().id(("status-empty-row", row_ix));
        };
        let host = row.host;
        let right_clicked = self.right_clicked.clone();
        let dispatch = self.dispatch.clone();
        div()
            .id(("status-row", host.0))
            .group(row_group(host))
            // Noted as the press goes down: the table's own menu, empty,
            // keeps it from coming back up to the page's.
            .capture_any_mouse_down(move |event, _, _| {
                if event.button == MouseButton::Right {
                    right_clicked.set(Some(host));
                }
            })
            .when_some(row.click(), |row, action| {
                row.cursor_pointer().on_click(move |_, window, cx| {
                    dispatch.dispatch_action(action.boxed_clone().as_ref(), window, cx)
                })
            })
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(row) = self.rows.get(row_ix) else {
            return div().into_any_element();
        };
        let field = self.fields[col_ix];
        let cell = match field {
            Field::Host => return host_cell(row, &self.dispatch),
            Field::Group => {
                return div()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .children(row.group.clone())
                    .into_any_element();
            }
            Field::State => return state_cell(row, cx),
            Field::Cpu | Field::Memory | Field::Disk => share_cell(row, field, cx),
            Field::Gpu => row
                .status
                .gpu
                .as_deref()
                .filter(|_| row.has_figures())
                .map(|gpu| accelerators::table_cell(row.host, gpu, &self.dispatch, cx)),
            Field::Containers => row
                .status
                .containers
                .as_deref()
                .filter(|_| row.has_figures())
                .map(|list| {
                    h_flex()
                        .w_full()
                        .justify_end()
                        .child(containers::card_part(row.host, list, &self.dispatch, cx))
                        .into_any_element()
                }),
            _ => cell_text(row, field, cx).map(|text| {
                let color = (field == Field::Load)
                    .then(|| snapshot(row).and_then(load_share))
                    .flatten()
                    .and_then(|share| pressing_color(share, cx));
                numeric(text, cx)
                    .truncate()
                    .when_some(color, |text, color| text.text_color(color))
                    .into_any_element()
            }),
        };
        // A host without GPUs or Docker has no such cell; one not read yet
        // has its figures to come.
        let absent = if matches!(field, Field::Gpu | Field::Containers) {
            ""
        } else {
            "—"
        };
        match cell {
            Some(cell) => div()
                .w_full()
                // What was read last, no longer the host's as it is now.
                .when(field.is_figure() && !row.status.phase.is_live(), |cell| {
                    cell.opacity(0.5)
                })
                .child(cell)
                .into_any_element(),
            None => div()
                .text_color(cx.theme().muted_foreground)
                .child(absent)
                .into_any_element(),
        }
    }
}

fn row_group(host: HostId) -> SharedString {
    format!("status-row-{}", host.0).into()
}

/// The mark and the name, and 打开终端 while the pointer is on the row.
fn host_cell(row: &CardModel, dispatch: &FocusHandle) -> AnyElement {
    let host = row.host;
    let dispatch = dispatch.clone();
    h_flex()
        .w_full()
        .min_w_0()
        .gap_2()
        .child(
            HostMark::new(
                ("status-row-mark", host.0),
                row.name.clone(),
                row.address.clone(),
                row.os,
            )
            .small()
            .without_tooltip(),
        )
        .child(div().flex_1().min_w_0().truncate().child(row.name.clone()))
        .child(
            div()
                .flex_shrink_0()
                .invisible()
                .group_hover(row_group(host), |style| style.visible())
                .child(
                    Button::new(("status-row-terminal", host.0))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(CatalogIcon::SquareTerminal))
                        .tooltip(t!("status.card.open_terminal"))
                        .on_click(move |_, window, cx| {
                            // Not the row's click too.
                            cx.stop_propagation();
                            dispatch.dispatch_action(&OpenTerminalFromStatus(host), window, cx)
                        }),
                ),
        )
        .into_any_element()
}

fn state_cell(row: &CardModel, cx: &App) -> AnyElement {
    let standing = standing(row, cx);
    let text = standing.text.clone();
    h_flex()
        .id(("status-row-state", row.host.0))
        .test_support()
        .aria_label(text.clone())
        .w_full()
        .min_w_0()
        .gap_1p5()
        .text_color(standing.text_color(cx))
        .child(standing.mark())
        .child(div().min_w_0().truncate().child(text.clone()))
        .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
        .into_any_element()
}

/// The colour of a figure at 70% or more; none below.
fn pressing_color(percent: f64, cx: &App) -> Option<Hsla> {
    (Level::of(percent) != Level::Normal).then(|| load_color(percent, cx))
}

/// A bar and its figure, with a warning at 90%. The bars of a column are all
/// as long, the warning or not, so they compare.
fn share_cell(row: &CardModel, field: Field, cx: &App) -> Option<AnyElement> {
    let SortKey::Number(percent) = sort_key(row, field)? else {
        return None;
    };
    let critical = Level::of(percent) == Level::Critical;
    // Which disk it is, which the card's ring says.
    let mount = disk(row)
        .filter(|_| field == Field::Disk)
        .map(|disk| t!("status.ring.disk", mount = disk.mount));
    let id = format!("status-row-{}-{}", field.key(), row.host.0);
    Some(
        h_flex()
            .id(ElementId::Name(id.clone().into()))
            .w_full()
            .gap_1p5()
            .child(
                div().flex_1().min_w(rems(1.)).child(
                    Progress::new(ElementId::Name(format!("{id}-bar").into()))
                        .xsmall()
                        .value(percent.clamp(0., 100.) as f32)
                        .color(load_color(percent, cx)),
                ),
            )
            .child(div().flex_shrink_0().w(rems(0.75)).when(critical, |slot| {
                slot.child(
                    Icon::new(IconName::TriangleAlert)
                        .xsmall()
                        .text_color(cx.theme().danger),
                )
            }))
            .child(
                numeric(format_percent(percent), cx)
                    .w(rems(3.25))
                    .flex_shrink_0()
                    .text_right()
                    .when_some(pressing_color(percent, cx), |text, color| {
                        text.text_color(color)
                    }),
            )
            .when_some(mount, |cell, mount| {
                cell.tooltip(move |window, cx| Tooltip::new(mount.clone()).build(window, cx))
            })
            .into_any_element(),
    )
}
