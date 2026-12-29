//! The 状态 tab: the hosts it shows, in the host tree's order, as cards
//! under tabs of their top-level groups, as cards in a section a group, or
//! as a table; a host's details in place of them on a click.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    dock::{BasePanel, Panel, PanelEvent, TabGroup},
    h_flex,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu},
    scroll::ScrollableElement as _,
    tab::{Tab, TabBar},
    table::{DataTable, TableEvent, TableState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::card::{CardModel, render_card};
use super::details::{DetailsView, render_details};
use super::groups::{GroupTab, Shown, in_sections, shown};
use super::table::{Extras, HostTable};
use super::{ContainerOrder, HostStatus, Phase, ProcessOrder, StatusMonitors, StatusSection};
use crate::app::{
    CatalogIcon, CenterTab, ChooseStatusHosts, CloseStatus, CloseStatusDetails, EditHost,
    FilterStatusHosts, OpenSftpFromStatus, OpenTerminalFromStatus, ReconnectStatusHost,
    RemoveHostsFromStatus, RevealHost, STATUS_ICON, STATUS_PANEL_CONTEXT, SetStatusView,
    ShowNextStatusHost, ShowPreviousStatusHost, ShowStatusDetails,
};
use crate::host::{HostId, HostStore};
use crate::i18n::{UiLocale, t, tn};
use crate::settings::{SettingsStore, StatusGroupFilter, StatusView};
use crate::shared::{
    ClosableTabTitle, Segment, SegmentedControl, close_tab_items, numeric, tab_bar_suffix,
};

/// How narrow a card may get before the grid has one column fewer.
const CARD_MIN_WIDTH: f32 = 20.;
/// Between cards, and around the grid.
const GAP: f32 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusPanelEvent {
    Activated,
    Closed,
}

/// 状态 in the center. There is at most one: opening it again brings this
/// tab forward.
pub struct StatusPanel {
    store: Entity<HostStore>,
    settings: Entity<SettingsStore>,
    monitors: Entity<StatusMonitors>,
    focus_handle: FocusHandle,
    tab_group: Option<WeakEntity<TabGroup>>,
    /// The host whose details show in place of the cards.
    details: Option<HostId>,
    process_order: ProcessOrder,
    container_order: ContainerOrder,
    cards_scroll: ScrollHandle,
    details_scroll: ScrollHandle,
    /// The section of the details to bring into view once laid out, after
    /// a click on a card's GPUs or containers.
    scroll_to: Rc<Cell<Option<StatusSection>>>,
    /// How wide the page was last frame: how many cards make a row.
    width: Rc<Cell<Option<Pixels>>>,
    /// The card or the row right-clicked last, for the menu the page opens.
    right_clicked: Rc<Cell<Option<HostId>>>,
    /// The table view, its rows kept up to date only while it is chosen.
    table: Entity<TableState<HostTable>>,
    _subscriptions: Vec<Subscription>,
}

impl StatusPanel {
    pub fn new(
        store: Entity<HostStore>,
        settings: Entity<SettingsStore>,
        monitors: Entity<StatusMonitors>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let right_clicked = Rc::new(Cell::new(None));
        let rows = HostTable::new(focus_handle.clone(), right_clicked.clone());
        // A row opens its host's details: there is nothing to select.
        let table = cx.new(|cx| {
            TableState::new(rows, window, cx)
                .row_selectable(false)
                .col_selectable(false)
                .col_movable(false)
        });
        let subscriptions = vec![
            cx.observe(&monitors, |this, monitors, cx| {
                // Details of a host taken off the page have nothing to show.
                if let Some(host) = this.details
                    && monitors.read(cx).status(host).is_none()
                {
                    this.close_details(cx);
                }
                this.sync_table(cx);
                cx.notify();
            }),
            cx.observe(&store, |this, _, cx| {
                this.sync_table(cx);
                cx.notify();
            }),
            cx.observe(&settings, |this, _, cx| {
                this.sync_table(cx);
                cx.notify();
            }),
            cx.subscribe(&table, |_, table, event: &TableEvent, cx| {
                if let TableEvent::ColumnWidthsChanged(widths) = event {
                    table.update(cx, |table, _| table.delegate_mut().set_widths(widths));
                }
            }),
            // The table keeps its columns' titles, so it takes them again in
            // the new language.
            cx.observe_global::<UiLocale>(|this, cx| {
                this.table.update(cx, |table, cx| table.refresh(cx));
            }),
        ];
        let mut panel = Self {
            store,
            settings,
            monitors,
            focus_handle,
            tab_group: None,
            details: None,
            process_order: ProcessOrder::Cpu,
            container_order: ContainerOrder::Cpu,
            cards_scroll: ScrollHandle::new(),
            details_scroll: ScrollHandle::new(),
            scroll_to: Rc::new(Cell::new(None)),
            width: Rc::new(Cell::new(None)),
            right_clicked,
            table,
            _subscriptions: subscriptions,
        };
        panel.sync_table(cx);
        panel
    }

    pub fn tab_group(&self) -> Option<WeakEntity<TabGroup>> {
        self.tab_group.clone()
    }

    /// The host whose details show, if any.
    pub fn details(&self) -> Option<HostId> {
        self.details
    }

    pub fn show_details(&mut self, host: HostId, cx: &mut Context<Self>) {
        if self.monitors.read(cx).status(host).is_none() {
            return;
        }
        self.details = Some(host);
        self.scroll_to.set(None);
        self.details_scroll.set_offset(point(px(0.), px(0.)));
        self.monitors
            .update(cx, |monitors, cx| monitors.set_details(Some(host), cx));
        cx.notify();
    }

    /// From the host whose details show to the previous or the next whose
    /// card opens them, in the order the page shows them.
    pub fn step_details(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(host) = self
            .details
            .and_then(|host| self.neighbours(host, cx)[usize::from(forward)])
        {
            self.show_details(host, cx);
        }
    }

    /// Where `host` stands among those shown that have details to show, from
    /// 1, and how many there are; none once it has none.
    fn position(&self, host: HostId, cx: &App) -> Option<(usize, usize)> {
        let monitors = self.monitors.read(cx);
        let steps: Vec<HostId> = self
            .shown(cx)
            .hosts
            .into_iter()
            .map(|(host, _)| host)
            .filter(|host| {
                monitors
                    .status(*host)
                    .is_some_and(super::card::opens_details)
            })
            .collect();
        let at = steps.iter().position(|step| *step == host)?;
        Some((at + 1, steps.len()))
    }

    /// The host's name in the details' title, a menu of the tab's hosts to
    /// go straight to another's details; those without are greyed.
    fn host_switcher(
        &self,
        host: HostId,
        name: &SharedString,
        shown: Option<&Shown>,
        cx: &App,
    ) -> impl IntoElement {
        let store = self.store.read(cx);
        let monitors = self.monitors.read(cx);
        let hosts: Vec<(HostId, SharedString, bool)> = shown
            .map(|shown| shown.hosts.as_slice())
            .unwrap_or_default()
            .iter()
            .filter_map(|(id, _)| {
                let opens = monitors.status(*id).is_some_and(super::card::opens_details);
                Some((*id, store.host(*id)?.name.clone(), opens))
            })
            .collect();
        let dispatch = self.focus_handle.clone();
        Button::new("status-details-title")
            .ghost()
            .small()
            .min_w_0()
            .label(name.clone())
            .dropdown_caret(true)
            .tooltip(t!("status.details.switch"))
            .dropdown_menu(move |mut menu, _, _| {
                menu = menu
                    .action_context(dispatch.clone())
                    .max_h(px(420.))
                    .scrollable(true);
                for (id, name, opens) in &hosts {
                    menu = menu.menu_with_check_and_disabled(
                        name.clone(),
                        *id == host,
                        Box::new(ShowStatusDetails(*id)),
                        !opens,
                    );
                }
                menu
            })
    }

    /// The hosts before and after `host` that have details to show.
    fn neighbours(&self, host: HostId, cx: &App) -> [Option<HostId>; 2] {
        let monitors = self.monitors.read(cx);
        let hosts: Vec<HostId> = self
            .shown(cx)
            .hosts
            .into_iter()
            .map(|(host, _)| host)
            .collect();
        let Some(at) = hosts.iter().position(|shown| *shown == host) else {
            return [None, None];
        };
        let opens = |host: &&HostId| {
            monitors
                .status(**host)
                .is_some_and(super::card::opens_details)
        };
        [
            hosts[..at].iter().rev().find(opens).copied(),
            hosts[at + 1..].iter().find(opens).copied(),
        ]
    }

    /// A host's details, at its GPUs or its containers.
    pub fn show_section(&mut self, host: HostId, section: StatusSection, cx: &mut Context<Self>) {
        self.show_details(host, cx);
        if self.details == Some(host) {
            self.scroll_to.set(Some(section));
        }
    }

    pub fn close_details(&mut self, cx: &mut Context<Self>) {
        if self.details.take().is_some() {
            self.monitors
                .update(cx, |monitors, cx| monitors.set_details(None, cx));
            self.sync_table(cx);
            cx.notify();
        }
    }

    pub fn set_process_order(&mut self, order: ProcessOrder, cx: &mut Context<Self>) {
        self.process_order = order;
        cx.notify();
    }

    pub fn set_container_order(&mut self, order: ContainerOrder, cx: &mut Context<Self>) {
        self.container_order = order;
        cx.notify();
    }

    /// Take the focus, and tell the workspace this is the tab ⌘W closes.
    /// Also called when the tab is opened again while already displayed,
    /// which the tab group does not report.
    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.emit(StatusPanelEvent::Activated);
    }

    fn view(&self, cx: &App) -> StatusView {
        self.settings.read(cx).settings().status.view
    }

    /// The hosts the page shows, in the order it shows them: those of the
    /// tab chosen, or all in sections.
    fn shown(&self, cx: &App) -> Shown {
        let mut shown = self.listed(cx);
        if self.view(cx) == StatusView::Table {
            let order = self.table.read(cx).delegate().order();
            shown.hosts.sort_by_cached_key(|(host, _)| {
                order
                    .iter()
                    .position(|row| row == host)
                    .unwrap_or(usize::MAX)
            });
        }
        shown
    }

    /// The same, in the host list's order, however the table is sorted.
    fn listed(&self, cx: &App) -> Shown {
        let store = self.store.read(cx);
        let monitors = self.monitors.read(cx);
        let alerting = |host| {
            monitors.status(host).is_some_and(|status| {
                status.phase == Phase::Connected && super::card::is_alerting(status)
            })
        };
        let status = &self.settings.read(cx).settings().status;
        match status.view {
            StatusView::Group => in_sections(store, monitors.hosts(), alerting),
            StatusView::Compact | StatusView::Table => {
                shown(store, monitors.hosts(), &status.group, alerting)
            }
        }
    }

    /// What the cards or the rows show of these hosts.
    fn models(&self, hosts: Vec<(HostId, Option<String>)>, cx: &App) -> Vec<CardModel> {
        let store = self.store.read(cx);
        let monitors = self.monitors.read(cx);
        hosts
            .into_iter()
            .filter_map(|(host, group)| {
                let (host, status) = (store.host(host)?, monitors.status(host)?);
                let prompt = monitors.prompt(host.id).map(|(_, prompt)| prompt);
                Some(CardModel::new(host, status, prompt, group.map(Into::into)))
            })
            .collect()
    }

    /// Give the table the hosts as they are now. Not while a host's details
    /// show: sorted by a figure, the rows would move under ← and →.
    fn sync_table(&mut self, cx: &mut Context<Self>) {
        if self.view(cx) != StatusView::Table || self.details.is_some() {
            return;
        }
        let rows = self.models(self.listed(cx).hosts, cx);
        // Of the whole page, so choosing a tab does not change the columns.
        let monitors = self.monitors.read(cx);
        let has = |part: fn(&HostStatus) -> bool| {
            monitors
                .hosts()
                .iter()
                .filter_map(|host| monitors.status(*host))
                .any(part)
        };
        let extras = Extras {
            gpu: has(|status| status.gpu.is_some()),
            containers: has(|status| status.containers.is_some()),
        };
        self.table.update(cx, |table, cx| {
            // The row right-clicked stays its host's when the rows move.
            let marked = table.right_clicked_row();
            let host = marked.and_then(|row| table.delegate().host(row));
            if table.delegate_mut().set_rows(rows, extras) {
                table.refresh(cx);
            }
            let moved = host.and_then(|host| table.delegate().position(host));
            if moved != marked {
                table.set_right_clicked_row(moved, cx);
            }
            cx.notify();
        });
    }

    fn render_header(&self, shown: Option<&Shown>, cx: &mut Context<Self>) -> impl IntoElement {
        let dispatch = self.focus_handle.clone();
        let store = self.store.read(cx);
        let monitors = self.monitors.read(cx);
        let title = match self.details.and_then(|host| store.host(host)) {
            Some(host) => h_flex()
                .gap_1()
                .min_w_0()
                .child(
                    Button::new("status-back")
                        .ghost()
                        .small()
                        .icon(IconName::ChevronLeft)
                        .label(t!("status.tab.title"))
                        .tooltip(t!("status.details.back"))
                        .on_click({
                            let dispatch = dispatch.clone();
                            move |_, window, cx| {
                                dispatch.dispatch_action(&CloseStatusDetails, window, cx)
                            }
                        }),
                )
                .child(div().text_color(cx.theme().muted_foreground).child("/"))
                .child(self.host_switcher(host.id, &host.name, shown, cx))
                .into_any_element(),
            None => h_flex()
                .gap_3()
                .min_w_0()
                // The controls keep their room in a narrow window.
                .overflow_hidden()
                .whitespace_nowrap()
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t!("status.tab.title")),
                )
                .when_some(shown, |row, shown| {
                    row.child(summary(
                        shown.hosts.iter().map(|(host, _)| *host),
                        monitors,
                        cx,
                    ))
                })
                .into_any_element(),
        };
        let tabs = shown.filter(|shown| self.details.is_none() && !shown.tabs.is_empty());
        let steps = self
            .details
            .map(|host| (self.neighbours(host, cx), self.position(host, cx)));
        let bar = h_flex()
            .justify_between()
            .gap_3()
            .px_4()
            .py_2()
            .child(title)
            .when(
                self.details.is_none() && !monitors.hosts().is_empty(),
                |row| {
                    let choose = dispatch.clone();
                    row.child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .child(view_switch(self.view(cx), &dispatch))
                            .child(
                                Button::new("status-choose-hosts")
                                    .outline()
                                    .small()
                                    .icon(Icon::new(IconName::Plus))
                                    .label(t!("status.choose_hosts.button"))
                                    .on_click(move |_, window, cx| {
                                        choose.dispatch_action(&ChooseStatusHosts, window, cx)
                                    }),
                            ),
                    )
                },
            )
            .when_some(steps, |row, ([previous, next], position)| {
                row.child(stepper(previous, next, position, &dispatch, cx))
            });
        v_flex()
            .flex_shrink_0()
            .child(bar)
            // The tabs draw the line under the header themselves.
            .map(|header| match tabs {
                Some(shown) => header.child(group_tabs(shown, &dispatch, cx)),
                None => header.border_b_1().border_color(cx.theme().border),
            })
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let dispatch = self.focus_handle.clone();
        v_flex()
            .id("status-empty")
            .test_support()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_2()
            .p_6()
            .child(
                Icon::default()
                    .path(STATUS_ICON)
                    .large()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("status.empty.title")),
            )
            .child(
                div()
                    .max_w(rems(28.))
                    .text_center()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("status.empty.body")),
            )
            .child(
                Button::new("status-empty-choose")
                    .primary()
                    .small()
                    .mt_2()
                    .label(t!("status.choose_hosts.button"))
                    .on_click(move |_, window, cx| {
                        dispatch.dispatch_action(&ChooseStatusHosts, window, cx)
                    }),
            )
    }

    /// The cards, in the tree's order, as many to a row as fit at
    /// `CARD_MIN_WIDTH`; the cards of a row are as tall as its tallest. Run
    /// on in one grid, or in a grid a section under its heading.
    fn render_cards(
        &self,
        shown: Shown,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let rem = window.rem_size();
        let columns = self.width.get().map_or(1, |width| {
            let (card, gap) = (rem * CARD_MIN_WIDTH, rem * GAP);
            (((width - gap * 2.) + gap) / (card + gap)).floor().max(1.) as usize
        });
        let rings = self.settings.read(cx).settings().status.rings;
        let Shown {
            sections,
            mut hosts,
            ..
        } = shown;
        let grid = |hosts: Vec<(HostId, Option<String>)>| {
            div()
                .grid()
                .grid_cols(columns as u16)
                .gap(rems(GAP))
                .children(self.models(hosts, cx).into_iter().map(|card| {
                    render_card(card, rings, &self.focus_handle, &self.right_clicked, cx)
                }))
        };
        let cards: Vec<AnyElement> = if sections.is_empty() {
            vec![grid(hosts).into_any_element()]
        } else {
            sections
                .into_iter()
                .enumerate()
                .map(|(index, section)| {
                    let rest = hosts.split_off(section.hosts.min(hosts.len()));
                    let own = std::mem::replace(&mut hosts, rest);
                    v_flex()
                        .gap_2()
                        .child(section_heading(index, &section, cx))
                        .child(grid(own))
                        .into_any_element()
                })
                .collect()
        };
        let (width, panel) = (self.width.clone(), cx.entity_id());
        let clicked_blank = self.right_clicked.clone();
        let menu = self.host_menu();
        div()
            .id("status-cards")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("status-cards-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.cards_scroll)
                    .capture_any_mouse_down(move |event, _, _| {
                        if event.button == MouseButton::Right {
                            clicked_blank.set(None);
                        }
                    })
                    .child(v_flex().p(rems(GAP)).gap_4().children(cards))
                    .context_menu(menu),
            )
            .vertical_scrollbar(&self.cards_scroll)
            .child(
                canvas(
                    move |bounds, window, _| {
                        if width.get() != Some(bounds.size.width) {
                            width.set(Some(bounds.size.width));
                            window.on_next_frame(move |_, cx| cx.notify(panel));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }

    /// The hosts of the tab chosen as a table. The page keeps the keyboard,
    /// as with the cards: a click opens the details, which Esc and ← → are
    /// for.
    fn render_table(&self) -> impl IntoElement {
        let focus = self.focus_handle.clone();
        let right_clicked = self.right_clicked.clone();
        let table = self.table.clone();
        div()
            .id("status-table")
            .test_support()
            .flex_1()
            .min_h_0()
            // As the press goes down, before a row says it is the one.
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button == MouseButton::Right {
                    right_clicked.set(None);
                    return;
                }
                table.update(cx, |table, cx| table.set_right_clicked_row(None, cx));
                window.focus(&focus, cx);
                window.prevent_default();
            })
            .child(
                DataTable::new(&self.table)
                    .small()
                    .bordered(false)
                    .accessibility_label(t!("status.tab.title")),
            )
            .context_menu(self.host_menu())
    }

    /// The menu of the card or the row right-clicked last; none on empty
    /// space.
    fn host_menu(
        &self,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
        let right_clicked = self.right_clicked.clone();
        let (store, monitors) = (self.store.clone(), self.monitors.clone());
        move |menu, _, cx| match right_clicked.get() {
            Some(host) => card_menu(menu, host, store.read(cx), monitors.read(cx)),
            None => menu,
        }
    }
}

/// 紧凑 / 分组 / 表格, an icon each, as tall as the button beside it.
fn view_switch(view: StatusView, dispatch: &FocusHandle) -> impl IntoElement {
    let dispatch = dispatch.clone();
    SegmentedControl::new("status-view")
        .compact()
        .xsmall()
        .selected_index(StatusView::ALL.iter().position(|other| *other == view))
        .on_change(move |index, window, cx| {
            if let Some(view) = StatusView::ALL.get(*index) {
                dispatch.dispatch_action(&SetStatusView(*view), window, cx)
            }
        })
        .segments(StatusView::ALL.map(|view| {
            let (icon, name, hint) = match view {
                StatusView::Compact => (
                    CatalogIcon::LayoutGrid,
                    t!("status.view.compact"),
                    t!("status.view.compact_hint"),
                ),
                // A heading over cards.
                StatusView::Group => (
                    CatalogIcon::LayoutPanelTop,
                    t!("status.view.group"),
                    t!("status.view.group_hint"),
                ),
                StatusView::Table => (
                    CatalogIcon::Table,
                    t!("status.view.table"),
                    t!("status.view.table_hint"),
                ),
            };
            Segment::icon(name, Icon::new(icon).size_4()).tooltip(hint)
        }))
}

/// A section's group, how many hosts are in it and how many are alerting,
/// as its tab says in the other views.
fn section_heading(index: usize, section: &GroupTab, cx: &App) -> impl IntoElement {
    let name = group_name(section);
    h_flex()
        .id(("status-section", index))
        .test_support()
        .aria_label(group_label(&name, section.hosts, section.alerting))
        .gap_2()
        .text_sm()
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_color(cx.theme().muted_foreground)
                .child(section.hosts.to_string()),
        )
        .children(alert_count(section.alerting, cx))
}

fn group_name(tab: &GroupTab) -> SharedString {
    match (&tab.filter, &tab.name) {
        (StatusGroupFilter::All, _) => t!("status.filter.all"),
        (_, Some(name)) => name.clone().into(),
        (_, None) => t!("status.section.ungrouped"),
    }
}

/// 「生产，3 台 · 告警 1」.
fn group_label(name: &SharedString, hosts: usize, alerting: usize) -> SharedString {
    let label = t!("status.filter.tab", group = name, count = hosts);
    if alerting == 0 {
        return label;
    }
    t!(
        "status.card.joined",
        list = label,
        next = t!("status.summary.alerting", count = alerting)
    )
}

/// 「⚠ 1」, how many of a group's hosts are alerting; nothing when none is.
fn alert_count(alerting: usize, cx: &App) -> Option<Div> {
    (alerting > 0).then(|| {
        h_flex()
            .flex_shrink_0()
            .gap_0p5()
            .text_color(cx.theme().danger)
            .child(Icon::new(IconName::TriangleAlert).xsmall())
            .child(alerting.to_string())
    })
}

/// ‹ 3 / 12 ›: to the previous and the next host's details, as ← and → do.
fn stepper(
    previous: Option<HostId>,
    next: Option<HostId>,
    position: Option<(usize, usize)>,
    dispatch: &FocusHandle,
    cx: &App,
) -> impl IntoElement {
    let step = |id: &'static str,
                icon: IconName,
                tooltip: SharedString,
                action: Box<dyn Action>,
                to: Option<HostId>| {
        let dispatch = dispatch.clone();
        Button::new(id)
            .ghost()
            .small()
            .icon(icon)
            .accessibility_label(tooltip.clone())
            .tooltip_with_action(tooltip, action.as_ref(), Some(STATUS_PANEL_CONTEXT))
            .disabled(to.is_none())
            .on_click(move |_, window, cx| {
                dispatch.dispatch_action(action.boxed_clone().as_ref(), window, cx)
            })
    };
    h_flex()
        .flex_shrink_0()
        .gap_1()
        .child(step(
            "status-previous-host",
            IconName::ChevronLeft,
            t!("status.details.previous"),
            Box::new(ShowPreviousStatusHost),
            previous,
        ))
        .when_some(position, |row, (at, count)| {
            row.child(
                div()
                    .id("status-details-position")
                    .test_support()
                    .aria_label(t!("status.details.position", index = at, count = count))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(numeric(format!("{at} / {count}"), cx)),
            )
        })
        .child(step(
            "status-next-host",
            IconName::ChevronRight,
            t!("status.details.next"),
            Box::new(ShowNextStatusHost),
            next,
        ))
}

/// The tabs of the page's top-level groups, each with its count, and how
/// many of its hosts are alerting.
fn group_tabs(shown: &Shown, dispatch: &FocusHandle, cx: &App) -> impl IntoElement {
    let filters: Vec<_> = shown.tabs.iter().map(|tab| tab.filter.clone()).collect();
    let dispatch = dispatch.clone();
    div().id("status-group-tabs").test_support().child(
        TabBar::new("status-group-tab-bar")
            .underline()
            .small()
            .px_4()
            .selected_index(shown.selected)
            .on_click(move |index: &usize, window, cx| {
                if let Some(filter) = filters.get(*index) {
                    dispatch.dispatch_action(&FilterStatusHosts(filter.clone()), window, cx)
                }
            })
            .children(shown.tabs.iter().map(|tab| group_tab(tab, cx))),
    )
}

fn group_tab(tab: &GroupTab, cx: &App) -> Tab {
    let name = group_name(tab);
    let aria = group_label(&name, tab.hosts, tab.alerting);
    Tab::new()
        .label(name)
        .aria_label(aria)
        // Beside the label, as 容器 12 in Docker's tabs.
        .child(
            div()
                .ml_1()
                .text_color(cx.theme().muted_foreground)
                .child(tab.hosts.to_string()),
        )
        .when_some(alert_count(tab.alerting, cx), |tab, count| {
            tab.child(count.ml_1p5())
        })
}

/// 「6 台主机 · 在线 4 · 告警 1 · 未连接 1」 of the hosts shown, the counts
/// that are not 0.
fn summary(
    hosts: impl Iterator<Item = HostId>,
    monitors: &StatusMonitors,
    cx: &App,
) -> impl IntoElement {
    let (mut total, mut online, mut alerting, mut away) = (0, 0, 0, 0);
    for host in hosts {
        total += 1;
        let Some(status) = monitors.status(host) else {
            continue;
        };
        match status.phase {
            Phase::Connected => {
                online += 1;
                if super::card::is_alerting(status) {
                    alerting += 1;
                }
            }
            Phase::Queued | Phase::Connecting | Phase::Asking => {}
            _ => away += 1,
        }
    }
    let part = |id: &'static str, color: Hsla, icon: Option<IconName>, text: SharedString| {
        h_flex()
            .id(id)
            .test_support()
            .aria_label(text.clone())
            .gap_1()
            .child(match icon {
                Some(icon) => Icon::new(icon)
                    .xsmall()
                    .text_color(color)
                    .into_any_element(),
                None => div().size_2().rounded_full().bg(color).into_any_element(),
            })
            .child(text)
    };
    h_flex()
        .gap_3()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(tn!("status.summary.hosts", total))
        .child(part(
            "status-summary-online",
            cx.theme().success,
            None,
            t!("status.summary.online", count = online),
        ))
        .when(alerting > 0, |row| {
            row.child(part(
                "status-summary-alerting",
                cx.theme().danger,
                Some(IconName::TriangleAlert),
                t!("status.summary.alerting", count = alerting),
            ))
        })
        .when(away > 0, |row| {
            row.child(part(
                "status-summary-away",
                cx.theme().muted_foreground,
                None,
                t!("status.summary.away", count = away),
            ))
        })
}

/// The menu of a card or a row: what its host offers from here.
fn card_menu(
    menu: PopupMenu,
    host: HostId,
    store: &HostStore,
    monitors: &StatusMonitors,
) -> PopupMenu {
    if store.host(host).is_none() {
        return menu;
    }
    let reconnect = monitors
        .status(host)
        .is_some_and(|status| !matches!(status.phase, Phase::ShellOnly));
    menu.menu_with_icon(
        t!("status.card.open_terminal"),
        Icon::new(CatalogIcon::SquareTerminal),
        Box::new(OpenTerminalFromStatus(host)),
    )
    .menu_with_icon(
        t!("host.menu.open_sftp"),
        Icon::new(CatalogIcon::FolderTree),
        Box::new(OpenSftpFromStatus(host)),
    )
    .when(reconnect, |menu| {
        menu.menu_with_icon(
            t!("status.card.reconnect"),
            Icon::new(CatalogIcon::RefreshCw),
            Box::new(ReconnectStatusHost(host)),
        )
    })
    .separator()
    .menu_with_icon(
        t!("status.card.reveal_host"),
        Icon::new(CatalogIcon::LocateFixed),
        Box::new(RevealHost(host)),
    )
    .menu_with_icon(
        t!("host.menu.edit_host"),
        Icon::new(CatalogIcon::Pencil),
        Box::new(EditHost(host)),
    )
    .separator()
    .menu_with_icon(
        t!("host.menu.remove_from_status"),
        Icon::new(CatalogIcon::CircleMinus),
        Box::new(RemoveHostsFromStatus(vec![host])),
    )
}

impl EventEmitter<PanelEvent> for StatusPanel {}
impl EventEmitter<StatusPanelEvent> for StatusPanel {}

impl Focusable for StatusPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for StatusPanel {
    /// Never changes once released: the layout is saved under it.
    fn panel_name(&self) -> &'static str {
        "StatusPanel"
    }

    /// Closing goes through `CloseStatus`; see `ClosableTabTitle`.
    fn closable(&self, _: &App) -> bool {
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if active {
            self.show(window, cx);
        }
        // The hosts are read only while the page shows.
        self.monitors
            .update(cx, |monitors, cx| monitors.set_visible(active, cx));
    }

    fn on_added_to(&mut self, group: WeakEntity<TabGroup>, _: &mut Window, _: &mut Context<Self>) {
        self.tab_group = Some(group);
    }

    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.tab_group = None;
        self.monitors.update(cx, |monitors, cx| {
            monitors.set_details(None, cx);
            monitors.set_visible(false, cx);
            monitors.log_out(cx);
        });
        cx.emit(StatusPanelEvent::Closed);
    }
}

impl Panel for StatusPanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (group, panel) = (self.tab_group.clone(), cx.entity_id());
        ClosableTabTitle::new(
            "status-tab",
            Icon::default().path(STATUS_ICON).small(),
            t!("status.tab.title"),
        )
        .closable("close-status", Box::new(CloseStatus))
        .listed(CenterTab::Status, panel)
        .context_menu(move |menu, _, cx| tab_menu(menu, group.clone(), panel, cx))
    }

    /// The list of the tabs that do not fit, when some do not.
    fn title_suffix(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        tab_bar_suffix(cx.entity_id(), self.focus_handle(cx), None, cx)
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        tab_menu(menu, self.tab_group.clone(), cx.entity_id(), cx)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

fn tab_menu(
    menu: PopupMenu,
    group: Option<WeakEntity<TabGroup>>,
    panel: EntityId,
    cx: &App,
) -> PopupMenu {
    close_tab_items(menu, CenterTab::Status, group, panel, cx)
}

impl Render for StatusPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.monitors.read(cx).hosts().is_empty();
        let tabular = !empty && self.details.is_none() && self.view(cx) == StatusView::Table;
        let shown = (!empty).then(|| self.shown(cx));
        let header = self.render_header(shown.as_ref(), cx).into_any_element();
        let body = match self.details {
            _ if empty => self.render_empty(cx).into_any_element(),
            Some(host) => {
                let store = self.store.read(cx);
                let monitors = self.monitors.read(cx);
                match (store.host(host), monitors.status(host)) {
                    (Some(host), Some(status)) => render_details(
                        host,
                        status,
                        DetailsView {
                            process_order: self.process_order,
                            container_order: self.container_order,
                            scroll: &self.details_scroll,
                            scroll_to: &self.scroll_to,
                            dispatch: &self.focus_handle,
                        },
                        cx,
                    )
                    .into_any_element(),
                    _ => div().into_any_element(),
                }
            }
            None if tabular => self.render_table().into_any_element(),
            None => self
                .render_cards(shown.unwrap_or_else(|| self.shown(cx)), window, cx)
                .into_any_element(),
        };
        v_flex()
            .id("status")
            .test_support()
            .key_context(STATUS_PANEL_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(crate::terminal::TerminalBackground::surface(
                cx.theme().background,
                cx,
            ))
            .text_color(cx.theme().foreground)
            .child(header)
            .child(body)
    }
}
