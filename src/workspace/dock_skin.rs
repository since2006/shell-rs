use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use crate::app::{CatalogIcon, ToggleTerminalBroadcast};
use crate::i18n::t;
use crate::shared::TabStrip;
use gpui_kit::base::ResizeHandleContext;
use gpui_kit::component::dock::{
    BasePanelView, DockArea, DockAreaRenderer, DockContext, DockPlacement, DockSkin, DropIndicator,
    NodeId, PanelId, PanelState, PanelStyle, TabGroupContext, TabGroupRenderer,
};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// What the leading center tab bar shows ahead of its tabs: 命令广播's
/// switch. Renderers consume this value, never the Workspace
/// entity being rendered.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct TabBarControls {
    node: Option<NodeId>,
    enabled: bool,
    count: usize,
}

impl TabBarControls {
    fn controls(self, target: &FocusHandle, cx: &App) -> impl IntoElement {
        let broadcast = target.clone();
        let label = if !self.enabled {
            t!("workspace.broadcast.title")
        } else if self.count < 2 {
            t!("workspace.broadcast.choose")
        } else {
            t!("workspace.broadcast.active", count = self.count)
        };
        // Bordered like the tab bar's own prefix: the bar's bottom line runs
        // under it, and the first tab, drawn without a left border, is set
        // off from it.
        //
        // The button is the ⌄ tab list's size (`shared::tab_list`): a 24px
        // button with the title bar's 16px icon. The bar's own 12px was too
        // small for many to find 命令广播 at all.
        h_flex()
            .id("tab-bar-controls")
            .test_support()
            .flex_shrink_0()
            .self_stretch()
            .px_2()
            .gap_1()
            .border_b_1()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("toggle-terminal-broadcast")
                    .ghost()
                    .small()
                    // A child rather than `icon`, which the button sizes to
                    // its own size.
                    .child(Icon::new(CatalogIcon::Megaphone).size_4())
                    .size_6()
                    .px_0()
                    .selected(self.enabled)
                    .accessibility_label(label)
                    .tooltip(t!("workspace.broadcast.title"))
                    .on_click(move |_, window, cx| {
                        broadcast.dispatch_action(&ToggleTerminalBroadcast, window, cx)
                    }),
            )
    }
}

/// The workspace's dock appearance: gpui-kit's `DockSkin`, plus a view that
/// fills the center while it holds no tab.
///
/// The dock draws nothing for an empty center and `DockAreaRenderer` has no
/// empty-center hook, so the placeholder rides on `center_frame`. It is drawn
/// deferred, above the empty layout the dock paints there, whenever the
/// workspace last said the center is empty (`set_center_empty`); the
/// workspace keeps that in step with `DockEvent::LayoutChanged`.
pub(super) struct WorkspaceDockSkin {
    skin: Rc<DockSkin>,
    // The center's bars: always tabs, so a lone tab looks selected as it
    // does among others, while the sidebars keep their plain title. The
    // leading one adds the broadcast control. Center bars hide the built-in
    // sidebar toggle: the title bar's list buttons show and hide the
    // sidebar.
    center_skin: Rc<DockSkin>,
    /// The center's tab groups, which the workspace keeps in step with the
    /// layout (`set_center_groups`).
    center_groups: Rc<RefCell<Vec<NodeId>>>,
    broadcast: Rc<Cell<TabBarControls>>,
    target: FocusHandle,
    area: WeakEntity<DockArea>,
    placeholder: AnyView,
    center_empty: Cell<bool>,
}

impl WorkspaceDockSkin {
    /// Build a `DockArea` wearing this skin, together with the handle its
    /// settings are changed through. `placeholder` is what the center shows
    /// while it is empty.
    pub(super) fn dock_area(
        id: &'static str,
        version: Option<usize>,
        placeholder: AnyView,
        target: FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) -> (Entity<DockArea>, Rc<Self>) {
        let mut skin = None;
        let area = cx.new(|cx| {
            let this = Rc::new(Self {
                skin: DockSkin::new(cx),
                center_skin: DockSkin::new(cx),
                center_groups: Rc::default(),
                broadcast: Rc::default(),
                target,
                area: cx.weak_entity(),
                placeholder,
                center_empty: Cell::new(false),
            });
            skin = Some(this.clone());
            DockArea::new(id, version, window, cx).with_renderer(this)
        });
        // The closure above runs before `cx.new` returns.
        let skin = skin.expect("the skin is built inside the constructor");
        skin.center_skin.set_toggle_button_visible(false, cx);
        skin.center_skin.set_panel_style(PanelStyle::TabBar, cx);
        (area, skin)
    }

    pub(super) fn is_center_empty(&self) -> bool {
        self.center_empty.get()
    }

    pub(super) fn set_broadcast(
        &self,
        node: Option<NodeId>,
        enabled: bool,
        count: usize,
        cx: &mut App,
    ) {
        let state = TabBarControls {
            node,
            enabled,
            count,
        };
        if self.broadcast.replace(state) != state {
            _ = self.area.update(cx, |_, cx| cx.notify());
        }
    }

    pub(super) fn set_center_groups(&self, groups: Vec<NodeId>, cx: &mut App) {
        if *self.center_groups.borrow() != groups {
            self.center_groups.replace(groups);
            _ = self.area.update(cx, |_, cx| cx.notify());
        }
    }

    /// Show (`true`) or hide the placeholder. The skin is not an entity, so
    /// it redraws the area itself when the value changes.
    pub(super) fn set_center_empty(&self, empty: bool, cx: &mut App) {
        if self.center_empty.replace(empty) != empty {
            _ = self.area.update(cx, |_, cx| cx.notify());
        }
    }
}

impl DockAreaRenderer for WorkspaceDockSkin {
    fn frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.skin.frame(window, cx)
    }

    fn split_frame(
        &self,
        node: NodeId,
        axis: Axis,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.skin.split_frame(node, axis, window, cx).when(
            crate::terminal::TerminalBackground::current(cx).is_some(),
            |frame| frame.bg(cx.theme().background.opacity(0.)),
        )
    }

    fn render_split_handle(
        &self,
        handle: &ResizeHandleContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.skin.render_split_handle(handle, window, cx)
    }

    fn closed_dock_extent(&self, placement: DockPlacement) -> Pixels {
        self.skin.closed_dock_extent(placement)
    }

    fn center_frame(&self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.skin
            .center_frame(window, cx)
            .relative()
            .when(self.center_empty.get(), |frame| {
                // Deferred, so it paints after the empty layout's own
                // background, which the dock draws later in the same frame.
                frame.child(deferred(
                    div().absolute().inset_0().child(self.placeholder.clone()),
                ))
            })
    }

    fn render_dock(
        &self,
        dock: &DockContext,
        content: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.skin.render_dock(dock, content, window, cx)
    }

    fn build_placeholder(
        &self,
        state: &PanelState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<dyn BasePanelView>> {
        self.skin.build_placeholder(state, window, cx)
    }

    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(WorkspaceTabBar {
            skin: self.skin.tab_group_renderer(),
            center_skin: self.center_skin.tab_group_renderer(),
            center_groups: self.center_groups.clone(),
            broadcast: self.broadcast.clone(),
            target: self.target.clone(),
        })
    }
}

/// A center tab bar, in a column as base lays the bars out, that a mouse
/// wheel scrolls sideways (#66).
///
/// The bar scrolls only along itself, dropping vertical deltas, while a
/// mouse wheel turns only vertically: tabs scrolled out of view could be
/// reached only with Shift held. A vertical turn is sent again as the
/// sideways one Shift makes. Only a wheel's, which comes in lines; a
/// trackpad swipes sideways itself.
fn wheel_scrolls_tabs(tabs: AnyElement) -> Div {
    v_flex()
        .on_scroll(|event, window, cx| {
            let ScrollDelta::Lines(lines) = event.delta else {
                return;
            };
            if lines.x != 0. || lines.y == 0. {
                return;
            }
            cx.stop_propagation();
            let sideways = ScrollEvent {
                delta: ScrollDelta::Lines(point(lines.y, 0.)),
                ..event.clone()
            };
            window.defer(cx, move |window, cx| {
                window.dispatch_event(sideways.to_platform_input(), cx);
            });
        })
        .child(tabs)
}

/// Add the permanent broadcast toggle ahead of the leading center tab strip.
/// Dock's renderer still owns tabs, dragging, overflow, menus and focus.
struct WorkspaceTabBar {
    skin: Rc<dyn TabGroupRenderer>,
    center_skin: Rc<dyn TabGroupRenderer>,
    center_groups: Rc<RefCell<Vec<NodeId>>>,
    broadcast: Rc<Cell<TabBarControls>>,
    target: FocusHandle,
}

impl WorkspaceTabBar {
    /// A center group's bar. Its tabs' controls list the ones that do not
    /// fit (#210), so they learn first which tabs share the bar.
    fn center_tabs(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let panels: Vec<PanelId> = group
            .panels()
            .iter()
            .map(|panel| panel.panel_id(cx))
            .collect();
        TabStrip::set_group(&panels, cx);
        self.center_skin.render_tab_bar(group, window, cx)
    }
}

impl TabGroupRenderer for WorkspaceTabBar {
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.skin.frame(group, window, cx).when(
            crate::terminal::TerminalBackground::current(cx).is_some(),
            |frame| frame.bg(cx.theme().background.opacity(0.)),
        )
    }
    fn content_frame(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.skin.content_frame(group, window, cx)
    }
    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        // 撰写窗格 draws its own title bar.
        if let [panel] = group.panels()
            && panel.panel_name(cx) == "ComposePane"
        {
            return Empty.into_any_element();
        }
        let state = self.broadcast.get();
        if state.node != Some(group.node()) {
            return if self.center_groups.borrow().contains(&group.node()) {
                wheel_scrolls_tabs(self.center_tabs(group, window, cx)).into_any_element()
            } else {
                self.skin.render_tab_bar(group, window, cx)
            };
        }
        let tabs = self.center_tabs(group, window, cx);
        h_flex()
            .w_full()
            .bg(cx.theme().tokens.tab_bar)
            .child(state.controls(&self.target, cx))
            // A column, as base lays out the other bars: in a block `div`
            // the bar's height is indefinite, so the toolbar box on its
            // right, `h_full`, shrinks to its buttons and its bottom border
            // sits above the bar's (#44).
            .child(
                wheel_scrolls_tabs(tabs)
                    .id("center-tab-bar")
                    .test_support()
                    .flex_1()
                    .min_w_0(),
            )
            .into_any_element()
    }
    fn render_active_panel(
        &self,
        panel: AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.skin.render_active_panel(panel, group, window, cx)
    }
    fn render_drop_indicator(
        &self,
        indicator: DropIndicator,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.skin.render_drop_indicator(indicator, window, cx)
    }
    fn render_empty(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.skin.render_empty(group, window, cx)
    }
}
