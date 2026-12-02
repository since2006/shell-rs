use gpui_kit::component::{
    ActiveTheme as _, IconName, Selectable as _, Sizable as _, TitleBar,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{
    CatalogIcon, NewLocalTerminal, NewTemporaryConnection, OpenSettings, QuickConnect, ShowUpdate,
    ToggleCredentialList, ToggleForwardList, ToggleHostList, ToggleHostPanel, ToggleTheme,
};
use crate::i18n::t;
use crate::settings::{CompactMode, DEFAULT_INTERFACE_FONT_SIZE};
use crate::shared::tinted;
use crate::update::UpdateBadge;

use super::sidebar::SidebarMode;

/// The title bar's rem, independent of the user's 界面字号: the bar's height
/// is fixed in pixels, so what it holds is too. gpui-kit draws the window
/// buttons (最小化/最大化/关闭) itself at a rem-based icon size and a fixed
/// 34px width we cannot reach; scaling this rem is the one lever we have to
/// grow their icons with the taller bar. Normal mode uses a larger rem so
/// those icons — and the other buttons' — fill the 40px bar; 紧凑模式 keeps
/// the platform default for the 32px bar.
const TITLE_BAR_REM: Pixels = px(DEFAULT_INTERFACE_FONT_SIZE + 2.);
const COMPACT_TITLE_BAR_REM: Pixels = px(DEFAULT_INTERFACE_FONT_SIZE);

/// Bar height, in absolute pixels: 40 normally, 32 in 紧凑模式. The rem does
/// not follow 界面字号, so neither does this. The window buttons gpui-kit
/// draws on Windows and Linux keep their fixed 34px hit area; only their
/// icons scale with the bar's rem.
const TITLE_BAR_HEIGHT: Pixels = px(40.);
const COMPACT_TITLE_BAR_HEIGHT: Pixels = px(32.);

/// The custom title bar (issue #170). On the left the app name, the
/// sidebar's lists and a new local terminal; on the right the connections
/// that need no saved host, the update when one waits, the theme and
/// 设置. Every button dispatches an action on `target` (the workspace's
/// focus handle) so the workspace handles it even when nothing is focused.
///
/// The buttons keep their default, medium size, as the right sidebar's
/// tool switch does: small ones drew the icons too small. 紧凑模式 is the
/// exception: it shortens the bar and uses small buttons throughout. The
/// whole bar, the window buttons gpui-kit draws on Windows and Linux
/// included, is laid out at [`TITLE_BAR_REM`]: window chrome the same at
/// every 界面字号, as the bar's height is.
///
/// `sidebar` is what the left dock is showing, or `None` while it is hidden;
/// `forwards` is how many port forwards are running, which only assistive
/// technology is told; `update` is the newer ShellRS waiting to be
/// installed, when there is one.
pub fn render_title_bar(
    sidebar: Option<SidebarMode>,
    forwards: usize,
    update: Option<UpdateBadge>,
    target: &FocusHandle,
    cx: &App,
) -> impl IntoElement {
    let dark = cx.theme().is_dark();
    let compact = CompactMode::get(cx);
    let (lists, new_local, quick, temporary, theme, show_update, settings) = (
        target.clone(),
        target.clone(),
        target.clone(),
        target.clone(),
        target.clone(),
        target.clone(),
        target.clone(),
    );
    // A list's button shows that list, or hides the sidebar when it is the
    // one up, as the right sidebar's tool buttons do. Up, it says so, with
    // ⌘B, which hides the sidebar as well and brings the same list back.
    let list_button =
        |id: &'static str, icon: CatalogIcon, mode: SidebarMode, name: SharedString| {
            let showing = sidebar == Some(mode);
            let button = Button::new(id).icon(icon).selected(showing);
            let button = if compact { button.small() } else { button };
            if showing {
                button.tooltip_with_action(
                    t!("workspace.title_bar.hide_sidebar"),
                    &ToggleHostPanel,
                    None,
                )
            } else {
                button.tooltip(name)
            }
        };
    // The title bar drags the window on mouse down; keep clicks on its
    // controls from starting a drag.
    let no_drag = |_: &MouseDownEvent, _: &mut Window, cx: &mut App| cx.stop_propagation();
    FixedRem::new(
        if compact {
            COMPACT_TITLE_BAR_REM
        } else {
            TITLE_BAR_REM
        },
        TitleBar::new()
            .h(if compact {
                COMPACT_TITLE_BAR_HEIGHT
            } else {
                TITLE_BAR_HEIGHT
            })
            .on_close_window(|_, window, cx| crate::app::close_main_window(window, cx))
            .child(
                h_flex()
                    .when(compact, |flex| flex.gap_2())
                    .when(!compact, |flex| flex.gap_3())
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child("ShellRS"),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .on_mouse_down(MouseButton::Left, no_drag)
                            .child(
                                // Which list the sidebar shows. The choice stays
                                // marked while that list is up, and a hidden
                                // sidebar marks none.
                                ButtonGroup::new("sidebar-mode")
                                    .when(compact, |group| group.small())
                                    .ghost()
                                    .child(
                                        list_button(
                                            "show-hosts",
                                            CatalogIcon::Server,
                                            SidebarMode::Hosts,
                                            t!("workspace.title_bar.hosts"),
                                        )
                                        .accessibility_label(t!("workspace.title_bar.hosts")),
                                    )
                                    .child(
                                        list_button(
                                            "show-forwards",
                                            CatalogIcon::ArrowLeftRight,
                                            SidebarMode::Forwards,
                                            t!("workspace.title_bar.forwards"),
                                        )
                                        // An icon like the others, no count beside
                                        // it (issue #170). Forwards run whether or
                                        // not their list is showing, so assistive
                                        // technology still hears how many.
                                        .accessibility_label(match forwards {
                                            0 => t!("workspace.title_bar.forwards"),
                                            running => t!(
                                                "workspace.title_bar.forwards_running",
                                                count = running
                                            ),
                                        }),
                                    )
                                    .child(
                                        list_button(
                                            "show-credentials",
                                            CatalogIcon::KeyRound,
                                            SidebarMode::Credentials,
                                            t!("workspace.title_bar.credentials"),
                                        )
                                        .accessibility_label(t!("workspace.title_bar.credentials")),
                                    )
                                    .on_click(move |picked: &Vec<usize>, window, cx| match picked
                                        .first()
                                    {
                                        Some(0) => {
                                            lists.dispatch_action(&ToggleHostList, window, cx)
                                        }
                                        Some(1) => {
                                            lists.dispatch_action(&ToggleForwardList, window, cx)
                                        }
                                        Some(2) => {
                                            lists.dispatch_action(&ToggleCredentialList, window, cx)
                                        }
                                        _ => {}
                                    }),
                            )
                            .child(
                                // A command beside the lists, not one of them:
                                // outside their group, so it is never marked.
                                Button::new("new-local-terminal")
                                    .when(compact, |button| button.small())
                                    .ghost()
                                    .icon(CatalogIcon::Terminal)
                                    .accessibility_label(t!("workspace.title_bar.local_terminal"))
                                    .tooltip_with_action(
                                        t!("workspace.title_bar.new_local_terminal"),
                                        &NewLocalTerminal,
                                        None,
                                    )
                                    .on_click(move |_, window, cx| {
                                        new_local.dispatch_action(&NewLocalTerminal, window, cx)
                                    }),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .justify_end()
                    .when(compact, |flex| flex.px_1())
                    .when(!compact, |flex| flex.px_2())
                    .gap_1()
                    .on_mouse_down(MouseButton::Left, no_drag)
                    .child(
                        Button::new("title-quick-connect")
                            .when(compact, |button| button.small())
                            .ghost()
                            .icon(IconName::Search)
                            .tooltip(t!("workspace.title_bar.quick_connect"))
                            .accessibility_label(t!("workspace.title_bar.quick_connect"))
                            .on_click(move |_, window, cx| {
                                quick.dispatch_action(&QuickConnect, window, cx)
                            }),
                    )
                    .child(
                        // Saved hosts are made in the host list; up here is the
                        // quick way in, to a host that is not saved.
                        Button::new("temporary-connection")
                            .when(compact, |button| button.small())
                            .ghost()
                            .icon(CatalogIcon::Zap)
                            .accessibility_label(t!("workspace.title_bar.temporary_connection"))
                            .tooltip(t!("workspace.title_bar.temporary_connection_tooltip"))
                            .on_click(move |_, window, cx| {
                                temporary.dispatch_action(&NewTemporaryConnection, window, cx)
                            }),
                    )
                    .children(update.map(|update| {
                        // The one coloured button up here, in the colour of
                        // what it says: the only sign that an update waits.
                        Button::new("update-available")
                            .when(compact, |button| button.small())
                            .custom(tinted(
                                if update.trouble {
                                    cx.theme().warning
                                } else {
                                    cx.theme().success
                                },
                                cx,
                            ))
                            .icon(CatalogIcon::CircleArrowUp)
                            .tooltip(update.label.clone())
                            .accessibility_label(update.label)
                            .on_click(move |_, window, cx| {
                                show_update.dispatch_action(&ShowUpdate, window, cx)
                            })
                    }))
                    .child(
                        Button::new("theme-toggle")
                            .when(compact, |button| button.small())
                            .ghost()
                            .icon(if dark { IconName::Sun } else { IconName::Moon })
                            .tooltip(if dark {
                                t!("workspace.title_bar.to_light")
                            } else {
                                t!("workspace.title_bar.to_dark")
                            })
                            .on_click(move |_, window, cx| {
                                theme.dispatch_action(&ToggleTheme, window, cx)
                            }),
                    )
                    .child(
                        Button::new("open-settings")
                            .when(compact, |button| button.small())
                            .ghost()
                            .icon(CatalogIcon::Settings)
                            .accessibility_label(t!("workspace.title_bar.settings"))
                            .tooltip_with_action(
                                t!("workspace.title_bar.open_settings"),
                                &OpenSettings,
                                None,
                            )
                            .on_click(move |_, window, cx| {
                                settings.dispatch_action(&OpenSettings, window, cx)
                            }),
                    ),
            ),
    )
}

/// `child` laid out and drawn with `rem` as its rem instead of the window's
/// (界面字号). It adds no box of its own: the child's layout is its layout,
/// as with `deferred`. The caller picks the rem per 紧凑模式 so the bar's
/// contents — including gpui-kit's own window buttons — scale with its height.
struct FixedRem {
    rem: Pixels,
    child: AnyElement,
}

impl FixedRem {
    fn new(rem: Pixels, child: impl IntoElement) -> Self {
        Self {
            rem,
            child: child.into_any_element(),
        }
    }
}

impl Element for FixedRem {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let rem = self.rem;
        let child = &mut self.child;
        let layout_id = window.with_rem_size(Some(rem), |window| child.request_layout(window, cx));
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let rem = self.rem;
        let child = &mut self.child;
        window.with_rem_size(Some(rem), |window| {
            child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let rem = self.rem;
        let child = &mut self.child;
        window.with_rem_size(Some(rem), |window| child.paint(window, cx));
    }
}
