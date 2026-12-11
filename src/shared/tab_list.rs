//! The list of the center tabs that do not fit their tab bar (#210), as
//! JetBrains IDEs have it: a ⌄ at the head of the bar's controls, before
//! the latency, that lists the tabs cut off and shows the one picked.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gpui_kit::component::dock::PanelId;
use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::DropdownMenu as _,
};
use gpui_kit::*;

use crate::app::{CenterTab, ShowTab};
use crate::i18n::t;

/// Which center tabs fit their tab bar, as each title found when it was
/// last drawn, with what the tab says; and which tabs share a bar, as the
/// bar said before drawing them.
///
/// The bar draws its tabs before they are laid out, so it goes by the last
/// frame; a title that finds a change asks for the next one. A tab not drawn
/// yet counts as fitting: a new tab is scrolled into view.
///
/// A tab's controls are drawn while its tab group is, so the tab cannot ask
/// the group for its other tabs; the workspace's tab bar puts them here
/// first (`set_group`).
#[derive(Default)]
pub struct TabStrip {
    tabs: RefCell<HashMap<PanelId, StripTab>>,
    groups: RefCell<HashMap<PanelId, Rc<[PanelId]>>>,
}

struct StripTab {
    tab: CenterTab,
    label: SharedString,
    hidden: bool,
}

impl Global for TabStrip {}

impl TabStrip {
    pub fn init(cx: &mut App) {
        cx.default_global::<Self>();
    }

    /// The tabs of one bar, in order, about to be drawn.
    pub fn set_group(panels: &[PanelId], cx: &App) {
        let Some(strip) = cx.try_global::<Self>() else {
            return;
        };
        let mut groups = strip.groups.borrow_mut();
        if panels
            .first()
            .and_then(|panel| groups.get(panel))
            .is_some_and(|group| **group == *panels)
        {
            return;
        }
        let group: Rc<[PanelId]> = panels.into();
        for panel in panels {
            groups.insert(*panel, group.clone());
        }
    }

    /// The tabs among `panels` that were cut off, in the order given, each
    /// with its label.
    pub fn hidden(panels: &[PanelId], cx: &App) -> Vec<(CenterTab, SharedString)> {
        let Some(strip) = cx.try_global::<Self>() else {
            return Vec::new();
        };
        let tabs = strip.tabs.borrow();
        panels
            .iter()
            .filter_map(|panel| tabs.get(panel))
            .filter(|tab| tab.hidden)
            .map(|tab| (tab.tab, tab.label.clone()))
            .collect()
    }

    /// Forget the tabs not among `panels`, the ones the center still holds.
    pub fn retain(panels: &HashSet<PanelId>, cx: &App) {
        if let Some(strip) = cx.try_global::<Self>() {
            strip
                .tabs
                .borrow_mut()
                .retain(|panel, _| panels.contains(panel));
            strip
                .groups
                .borrow_mut()
                .retain(|panel, _| panels.contains(panel));
        }
    }

    /// The tabs sharing `panel`'s bar, when any of them was cut off.
    fn group_with_hidden(panel: PanelId, cx: &App) -> Option<Rc<[PanelId]>> {
        let strip = cx.try_global::<Self>()?;
        let group = strip.groups.borrow().get(&panel)?.clone();
        let tabs = strip.tabs.borrow();
        group
            .iter()
            .any(|panel| tabs.get(panel).is_some_and(|tab| tab.hidden))
            .then_some(group)
    }

    /// A title drawn at `bounds`, against the viewport its tab bar clips it
    /// to. Whole, or it counts as cut off: a tab half showing is as hard to
    /// read as one scrolled away.
    pub(super) fn measured(
        panel: PanelId,
        tab: CenterTab,
        label: SharedString,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // A tab being dragged is also drawn under the pointer, where
        // nothing cuts it off; the bar's own copy says how it sits.
        if cx.has_active_drag() {
            return;
        }
        let Some(strip) = cx.try_global::<Self>() else {
            return;
        };
        let viewport = window.content_mask().bounds;
        let slack = px(0.5);
        let hidden =
            bounds.left() < viewport.left() - slack || bounds.right() > viewport.right() + slack;
        let mut tabs = strip.tabs.borrow_mut();
        let was_hidden = tabs.get(&panel).is_some_and(|tab| tab.hidden);
        tabs.insert(panel, StripTab { tab, label, hidden });
        if hidden != was_hidden {
            window.on_next_frame(|window, _| window.refresh());
        }
    }
}

/// What a center tab puts at the head of its bar's controls (its
/// `title_suffix`): the list of the tabs that do not fit, when some do not,
/// then `rest`, such as the connection's latency. `panel` is the tab's own
/// panel; `dispatch` is where the list's commands start, the tab's focus.
pub fn tab_bar_suffix(
    panel: EntityId,
    dispatch: FocusHandle,
    rest: Option<AnyElement>,
    cx: &App,
) -> Option<AnyElement> {
    let list = TabStrip::group_with_hidden(PanelId::from(panel), cx)
        .map(|panels| tab_list_button(panels, dispatch));
    if list.is_none() && rest.is_none() {
        return None;
    }
    Some(
        h_flex()
            .gap_1()
            .children(list)
            .children(rest)
            .into_any_element(),
    )
}

/// The ⌄ itself. Its icon is the title bar's 16px, not the 12px of the
/// bar's own extra-small toolbar buttons, which is too small to find; the
/// button stays 24px, short of the bar's 33px, so its hover leaves the bar
/// room. The list is read when it opens.
fn tab_list_button(panels: Rc<[PanelId]>, dispatch: FocusHandle) -> impl IntoElement {
    Button::new("tab-list-button")
        .ghost()
        .small()
        .tab_stop(false)
        // A child rather than `icon`, which the button sizes to its own size.
        .child(Icon::new(IconName::ChevronDown).size_4())
        .size_6()
        .px_0()
        .tooltip(t!("shared.tab_list.title"))
        .dropdown_menu(move |mut menu, _, cx| {
            menu = menu.action_context(dispatch.clone()).scrollable(true);
            for (tab, label) in TabStrip::hidden(&panels, cx) {
                menu = menu.menu(label, Box::new(ShowTab(tab)));
            }
            menu
        })
        .anchor(Anchor::TopRight)
}
