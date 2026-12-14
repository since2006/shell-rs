//! The 状态 tab: a card for each host it shows, in the host tree's order
//! and grouped as there; a host's details in place of the cards on a click.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    dock::{BasePanel, Panel, PanelEvent, TabGroup},
    h_flex,
    menu::{ContextMenuExt as _, PopupMenu},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::card::{CardModel, render_card};
use super::details::{DetailsView, render_details};
use super::{ContainerOrder, Phase, ProcessOrder, StatusMonitors, StatusSection};
use crate::app::{
    CatalogIcon, CenterTab, ChooseStatusHosts, CloseStatus, CloseStatusDetails, EditHost,
    OpenSftpFromStatus, OpenTerminalFromStatus, ReconnectStatusHost, RemoveHostsFromStatus,
    RevealHost, STATUS_PANEL_CONTEXT,
};
use crate::host::{HostId, HostStore};
use crate::i18n::{t, tn};
use crate::settings::SettingsStore;
use crate::shared::{ClosableTabTitle, close_tab_items, tab_bar_suffix};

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
    /// The card right-clicked last, for the menu the grid opens.
    right_clicked: Rc<Cell<Option<HostId>>>,
    _subscriptions: Vec<Subscription>,
}

impl StatusPanel {
    pub fn new(
        store: Entity<HostStore>,
        settings: Entity<SettingsStore>,
        monitors: Entity<StatusMonitors>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe(&monitors, |this, monitors, cx| {
                // Details of a host taken off the page have nothing to show.
                if let Some(host) = this.details
                    && monitors.read(cx).status(host).is_none()
                {
                    this.close_details(cx);
                }
                cx.notify();
            }),
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&settings, |_, _, cx| cx.notify()),
        ];
        Self {
            store,
            settings,
            monitors,
            focus_handle: cx.focus_handle(),
            tab_group: None,
            details: None,
            process_order: ProcessOrder::Cpu,
            container_order: ContainerOrder::Cpu,
            cards_scroll: ScrollHandle::new(),
            details_scroll: ScrollHandle::new(),
            scroll_to: Rc::new(Cell::new(None)),
            width: Rc::new(Cell::new(None)),
            right_clicked: Rc::new(Cell::new(None)),
            _subscriptions: subscriptions,
        }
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

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                .child(
                    div()
                        .id("status-details-title")
                        .test_support()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(host.name.clone()),
                )
                .into_any_element(),
            None => h_flex()
                .gap_3()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t!("status.tab.title")),
                )
                .when(!monitors.hosts().is_empty(), |row| {
                    row.child(summary(monitors, cx))
                })
                .into_any_element(),
        };
        h_flex()
            .flex_shrink_0()
            .justify_between()
            .gap_3()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(title)
            .when(
                self.details.is_none() && !monitors.hosts().is_empty(),
                |row| {
                    row.child(
                        Button::new("status-choose-hosts")
                            .outline()
                            .small()
                            .icon(Icon::new(IconName::Plus))
                            .label(t!("status.choose_hosts.button"))
                            .on_click(move |_, window, cx| {
                                dispatch.dispatch_action(&ChooseStatusHosts, window, cx)
                            }),
                    )
                },
            )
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
                Icon::new(CatalogIcon::LayoutDashboard)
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

    /// The cards, a section for each group in the tree's order, as many to a
    /// row as fit at `CARD_MIN_WIDTH`; the cards of a row are as tall as
    /// its tallest.
    fn render_cards(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rem = window.rem_size();
        let columns = self.width.get().map_or(1, |width| {
            let (card, gap) = (rem * CARD_MIN_WIDTH, rem * GAP);
            (((width - gap * 2.) + gap) / (card + gap)).floor().max(1.) as usize
        });
        let rings = self.settings.read(cx).settings().status.rings;
        let store = self.store.read(cx);
        let monitors = self.monitors.read(cx);
        // Runs of hosts in one group, in the page's order.
        let mut sections: Vec<(Option<String>, Vec<CardModel>)> = Vec::new();
        for host in monitors.hosts() {
            let (Some(host), Some(status)) = (store.host(*host), monitors.status(*host)) else {
                continue;
            };
            let group = host.group.map(|group| store.group_path(group));
            let card = CardModel::new(host, status, monitors.prompt(host.id).map(|(_, p)| p));
            match sections.last_mut() {
                Some((last, cards)) if *last == group => cards.push(card),
                _ => sections.push((group, vec![card])),
            }
        }
        let grouped = sections.iter().any(|(group, _)| group.is_some());
        let dispatch = self.focus_handle.clone();
        let (width, panel) = (self.width.clone(), cx.entity_id());
        let clicked_blank = self.right_clicked.clone();
        let clicked_menu = self.right_clicked.clone();
        let store_for_menu = self.store.clone();
        let monitors_for_menu = self.monitors.clone();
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
                    .child(
                        v_flex().p(rems(GAP)).gap_4().children(
                            sections
                                .into_iter()
                                .enumerate()
                                .map(|(index, (group, cards))| {
                                    v_flex()
                                        .gap_2()
                                        .when(grouped, |section| {
                                            section.child(
                                                div()
                                                    .id(("status-section", index))
                                                    .test_support()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(group.unwrap_or_else(|| {
                                                        t!("status.section.ungrouped").to_string()
                                                    })),
                                            )
                                        })
                                        .child(
                                            div()
                                                .grid()
                                                .grid_cols(columns as u16)
                                                .gap(rems(GAP))
                                                .children(cards.into_iter().map(|card| {
                                                    render_card(
                                                        card,
                                                        rings,
                                                        &dispatch,
                                                        &self.right_clicked,
                                                        cx,
                                                    )
                                                })),
                                        )
                                }),
                        ),
                    )
                    .context_menu(move |menu, _, cx| {
                        let Some(host) = clicked_menu.get() else {
                            return menu;
                        };
                        card_menu(
                            menu,
                            host,
                            store_for_menu.read(cx),
                            monitors_for_menu.read(cx),
                        )
                    }),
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
}

/// 「6 台主机 · 在线 4 · 告警 1 · 未连接 1」, the counts that are not 0.
fn summary(monitors: &StatusMonitors, cx: &App) -> impl IntoElement {
    let (mut online, mut alerting, mut away) = (0, 0, 0);
    for host in monitors.hosts() {
        let Some(status) = monitors.status(*host) else {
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
        .child(tn!("status.summary.hosts", monitors.hosts().len()))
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

/// The menu of a card: what its host offers from here.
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
            Icon::new(CatalogIcon::LayoutDashboard).small(),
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
            None => self.render_cards(window, cx).into_any_element(),
        };
        v_flex()
            .id("status")
            .test_support()
            .key_context(STATUS_PANEL_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_header(cx))
            .child(body)
    }
}
