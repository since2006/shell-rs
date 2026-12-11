use std::rc::Rc;

use gpui_kit::component::dock::PanelId;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::PopupMenu,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::tab_list::TabStrip;
use crate::app::{CenterTab, ToggleHostPanel};
use crate::host::ConnectionState;
use crate::i18n::t;

type MenuBuilder = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// A dock tab title: a leading mark, the label and, for closable panels, a
/// close button that dispatches the panel's close action. A panel may also
/// give the title a context menu, which opens on a right click anywhere on it.
///
/// Closing goes through an action rather than `TabGroup::close_panel` on
/// purpose: the group refuses to close the last panel of a region, while the
/// workspace wants every tab closable (an empty center shows the recent
/// hosts instead) and removes the panel from the dock itself.
///
/// Double-clicking the title shows or hides the host sidebar, the way a
/// double click on an editor tab gives it the room elsewhere. A middle click
/// on a closable one closes it, as browsers and Windows Terminal do (#65).
///
/// The context menu and the clicks hang on the title rather than on
/// the dock's `Tab`, which the application does not render. The tab's own
/// horizontal padding is therefore outside them; clicks there only select.
#[derive(IntoElement)]
pub struct ClosableTabTitle {
    id: ElementId,
    leading: AnyElement,
    label: SharedString,
    trailing: Option<AnyElement>,
    close: Option<(ElementId, Box<dyn Action>)>,
    menu: Option<MenuBuilder>,
    modified: bool,
    connection_state: Option<ConnectionState>,
    listed: Option<(CenterTab, PanelId)>,
}

impl ClosableTabTitle {
    /// `id` identifies the tab and must be unique among the tabs of a bar:
    /// the context menu keeps its open state under it.
    pub fn new(
        id: impl Into<ElementId>,
        leading: impl IntoElement,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            leading: leading.into_any_element(),
            label: label.into(),
            trailing: None,
            close: None,
            menu: None,
            modified: false,
            connection_state: None,
            listed: None,
        }
    }

    /// Say which center tab this title is on, and the panel that draws it,
    /// so the tab bar can list the tab when it does not fit (`TabStrip`).
    pub fn listed(mut self, tab: CenterTab, panel: EntityId) -> Self {
        self.listed = Some((tab, PanelId::from(panel)));
        self
    }

    /// Show a status indicator after the label (and modified dot) and before
    /// the close button.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// Show this tab's own connection state, never its host's aggregate state:
    /// a connection that is not up greys the label, as the panel greys the
    /// mark it passes in (`HostMark::connection_state`). Colour means
    /// connected; there is no dot to look for. Tabs that do not own a remote
    /// connection leave this unset.
    pub fn connection_state(mut self, state: ConnectionState) -> Self {
        self.connection_state = Some(state);
        self
    }

    /// Mark the tab as holding changes not saved yet: a dot after the label,
    /// as editors do.
    pub fn modified(mut self, modified: bool) -> Self {
        self.modified = modified;
        self
    }

    /// Show a close button that dispatches `action` on the focused path.
    pub fn closable(mut self, id: impl Into<ElementId>, action: Box<dyn Action>) -> Self {
        self.close = Some((id.into(), action));
        self
    }

    /// Open a menu built by `builder` on a right click. The builder runs when
    /// the menu opens, not while the tab renders.
    pub fn context_menu(
        mut self,
        builder: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> Self {
        self.menu = Some(Rc::new(builder));
        self
    }
}

impl RenderOnce for ClosableTabTitle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let offline = self
            .connection_state
            .is_some_and(|state| !state.is_connected());
        let middle_close = self.close.as_ref().map(|(_, action)| action.boxed_clone());
        let row = h_flex()
            .id("title")
            .gap_1()
            .child(self.leading)
            .child(
                div()
                    // A long title, such as a command line a shell names the
                    // tab after, gives way rather than the tab bar. The
                    // ellipsis cuts it to width; clipping would also cut
                    // the descenders of g and p, as the tab sets the line
                    // height to the font size.
                    .max_w(rems(20.))
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when(offline, |label| {
                        label.text_color(cx.theme().muted_foreground)
                    })
                    .child(self.label.clone()),
            )
            .when(self.modified, |row| {
                row.child(
                    div()
                        .id("modified")
                        .test_support()
                        .aria_label(t!("shared.tab.unsaved"))
                        .size_1p5()
                        .rounded_full()
                        .bg(cx.theme().muted_foreground),
                )
            })
            .when_some(self.trailing, |row, trailing| row.child(trailing))
            .when_some(self.close, |row, (id, action)| {
                row.child(
                    Button::new(id)
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .tooltip(t!("common.close"))
                        .on_click(move |_, window, cx| {
                            // Closing must not also select or drag the tab.
                            cx.stop_propagation();
                            window.dispatch_action(action.boxed_clone(), cx);
                        }),
                )
            });
        let label = self.label.clone();
        div()
            .id(self.id)
            // Where the title lands against the tab bar's viewport says
            // whether the tab fits; the bar offers the ones that do not.
            .when_some(self.listed, |title, (tab, panel)| {
                title.child(
                    canvas(
                        move |bounds, window, cx| {
                            TabStrip::measured(panel, tab, label, bounds, window, cx)
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
            })
            // The first click selects the tab as usual.
            .on_click(|event, window, cx| {
                if event.click_count() == 2 {
                    window.dispatch_action(Box::new(ToggleHostPanel), cx);
                }
            })
            .when_some(middle_close, |title, action| {
                title.on_aux_click(move |event, window, cx| {
                    if event.is_middle_click() {
                        cx.stop_propagation();
                        window.dispatch_action(action.boxed_clone(), cx);
                    }
                })
            })
            .test_support()
            .aria_label(self.label)
            .child(match self.menu {
                Some(menu) => row
                    .context_menu(move |popup, window, cx| menu(popup, window, cx))
                    .into_any_element(),
                None => row.into_any_element(),
            })
    }
}
