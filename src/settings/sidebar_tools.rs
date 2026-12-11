//! 终端 → 侧栏功能: which tools the right sidebar offers, as two rows of
//! their icons, the tools it shows above and the rest below. A click on an
//! icon moves it across; dragging it does too, and dragging it inside its
//! row lines the tools up the way the sidebar shows them: as the drag
//! moves, a line fills the slot it would take and the tiles give way
//! around it. Pointing at one says what the tool does.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    setting::{SettingGroup, SettingItem},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::ToolKind;
use crate::i18n::t;

use super::SettingsStore;
use super::settings_panel::keywords;

/// How far a press may move and still be a click: GPUI's own drag
/// threshold, which is private.
const DRAG_THRESHOLD: f64 = 2.;

/// A tool's icon on its way to the other row, and the row it left.
#[derive(Clone)]
struct DraggedTool {
    tool: ToolKind,
    shown: bool,
}

impl Render for DraggedTool {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        face(self.tool, cx)
            .rounded(cx.theme().radius)
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .shadow_md()
    }
}

/// Where a drag would land: on the tile's left when it says so, on its
/// right otherwise. The page watches this state, so the slot line moves as
/// the drag does and the tiles give way to it.
#[derive(Default)]
pub(super) struct DragLanding {
    landing: Option<(ToolKind, bool)>,
}

impl DragLanding {
    /// The drag moved over `tool`'s tile, on its `after` side.
    pub(super) fn moved(&mut self, tool: ToolKind, after: bool) {
        self.landing = Some((tool, after));
    }

    /// The drag is over its own tile, or somewhere without a landing.
    pub(super) fn cleared(&mut self) {
        self.landing = None;
    }

    /// The drag let go.
    pub(super) fn ended(&mut self) {
        self.landing = None;
    }
}

/// The group: its one item is both rows, with 恢复默认 for them alone; the
/// page's 重置 puts them back too.
pub(super) fn sidebar_tools_group(
    landing: &Entity<DragLanding>,
    store: &Entity<SettingsStore>,
) -> SettingGroup {
    let (reader, dirty, reset) = (store.clone(), store.clone(), store.clone());
    let landing = landing.clone();
    let item = SettingItem::render(move |_, _, cx| {
        let tools = reader.read(cx).settings().sidebar_tools;
        let (shown, hidden): (Vec<ToolKind>, Vec<ToolKind>) = tools
            .order()
            .into_iter()
            .partition(|tool| tools.shows(*tool));
        let restore = reader.clone();
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .child(t!("settings.sidebar_tools.shown")),
                    )
                    .child(
                        Button::new("sidebar-tools-reset")
                            .ghost()
                            .xsmall()
                            .label(t!("settings.sidebar_tools.reset"))
                            .disabled(tools.is_default())
                            .on_click(move |_, _, cx| {
                                restore.update(cx, |store, cx| {
                                    store.update(|settings| settings.sidebar_tools.reset(), cx)
                                });
                            }),
                    ),
            )
            .child(row(true, &shown, &landing, &reader, cx))
            .child(
                div()
                    .pt_2()
                    .text_sm()
                    .child(t!("settings.sidebar_tools.hidden")),
            )
            .child(row(false, &hidden, &landing, &reader, cx))
    })
    .keywords(
        keywords(t!("settings.sidebar_tools.keywords"))
            .into_iter()
            .chain(ToolKind::ALL.iter().map(|tool| tool.label())),
    )
    .on_reset(
        move |cx| !dirty.read(cx).settings().sidebar_tools.is_default(),
        move |_, cx| {
            reset.update(cx, |store, cx| {
                store.update(|settings| settings.sidebar_tools.reset(), cx)
            });
        },
    );
    SettingGroup::new()
        .title(t!("settings.sidebar_tools.title"))
        .description(t!("settings.sidebar_tools.description"))
        .item(item)
}

/// Offer `tool`, or not: written to the settings at once, as every field
/// of the page is.
fn show(store: &Entity<SettingsStore>, tool: ToolKind, shown: bool, cx: &mut App) {
    store.update(cx, |store, cx| {
        store.update(|settings| settings.sidebar_tools.set(tool, shown), cx)
    });
}

/// Line `tool` up where the drag landed, or at the end of its row: written
/// to the settings at once, as every field of the page is.
fn place(
    store: &Entity<SettingsStore>,
    tool: ToolKind,
    target: Option<(ToolKind, bool)>,
    cx: &mut App,
) {
    store.update(cx, |store, cx| {
        store.update(
            |settings| settings.sidebar_tools.move_tool(tool, target),
            cx,
        )
    });
}

/// The line that fills the slot a drag would take, between the tiles it
/// came down between: the drop places the tool right there.
fn landing_line(cx: &App) -> Div {
    div()
        .w_1()
        .h_12()
        .flex_shrink_0()
        .rounded(cx.theme().radius)
        .bg(cx.theme().primary)
}

/// A row: the tools that are `shown`, or those that are not, in the
/// sidebar's order. The whole row takes a drag: over a tile the slot line
/// shows the side it would land on, and a drop on the row itself, where
/// the tiles leave gaps, takes the tool to the row's end.
fn row(
    shown: bool,
    tools: &[ToolKind],
    landing: &Entity<DragLanding>,
    store: &Entity<SettingsStore>,
    cx: &App,
) -> impl IntoElement {
    let dropping = (landing.clone(), store.clone());
    let empty = if shown {
        t!("settings.sidebar_tools.shown_empty")
    } else {
        t!("settings.sidebar_tools.hidden_empty")
    };
    div()
        .id(if shown {
            "sidebar-tools-shown"
        } else {
            "sidebar-tools-hidden"
        })
        .test_support()
        .w_full()
        .min_h_20()
        .p_1p5()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        // The tools not shown wait in a box of their own.
        .when(!shown, |row| row.border_dashed())
        .drag_over::<DraggedTool>(move |style, _, _, cx| {
            style.border_color(cx.theme().primary).bg(cx.theme().muted)
        })
        .on_drop(move |dragged: &DraggedTool, _, cx| {
            let (landing, store) = &dropping;
            landing.update(cx, |landing, _| landing.ended());
            if dragged.shown != shown {
                show(store, dragged.tool, shown, cx);
            }
            place(store, dragged.tool, None, cx);
        })
        .map(|row| {
            if tools.is_empty() {
                row.child(
                    div()
                        .px_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(empty),
                )
            } else {
                // The line stands where the drop would place the tool:
                // before the tile it came down on the left of, after the
                // one it came down on the right of.
                let spot = landing.read(cx).landing;
                let mut children = Vec::with_capacity(tools.len() + 1);
                for tool in tools {
                    if spot == Some((*tool, false)) {
                        children.push(landing_line(cx).into_any_element());
                    }
                    children.push(tile(*tool, shown, landing, store, cx).into_any_element());
                    if spot == Some((*tool, true)) {
                        children.push(landing_line(cx).into_any_element());
                    }
                }
                row.children(children)
            }
        })
}

/// What a tool looks like in a row and on its way: its icon, as the switch
/// shows it, over its name.
fn face(tool: ToolKind, cx: &App) -> Div {
    v_flex()
        .w_20()
        .py_2()
        .px_1()
        .gap_1()
        .items_center()
        .child(tool.icon().text_color(cx.theme().foreground))
        .child(
            div()
                .w_full()
                .text_center()
                .truncate()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tool.label()),
        )
}

/// A tool in its row: a click moves it to the other, as does dragging it
/// there, and dragging it inside its own row lines it up; pointing at it
/// says what it does and what a click or a drag does.
fn tile(
    tool: ToolKind,
    shown: bool,
    landing: &Entity<DragLanding>,
    store: &Entity<SettingsStore>,
    cx: &App,
) -> impl IntoElement {
    let toggle = store.clone();
    let hover = cx.theme().accent;
    let landing_style = landing.clone();
    let landing_move = landing.clone();
    let landing_click = landing.clone();
    let dropping = (landing.clone(), store.clone());
    face(tool, cx)
        .id(SharedString::from(format!("sidebar-tool-{}", tool.key())))
        .test_support()
        .aria_label(tool.label())
        .rounded(cx.theme().radius)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .tooltip(move |window, cx| {
            Tooltip::element(move |_, cx| {
                v_flex()
                    .max_w_72()
                    .gap_1()
                    .child(div().font_weight(FontWeight::MEDIUM).child(tool.label()))
                    .child(div().text_sm().child(description(tool)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(t!("settings.sidebar_tools.drag")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(if shown {
                                t!("settings.sidebar_tools.click_to_hide")
                            } else {
                                t!("settings.sidebar_tools.click_to_show")
                            }),
                    )
            })
            .build(window, cx)
        })
        // A quick flick lets go in the frame it starts, and still clicks:
        // the drop has moved it already.
        .on_click(move |event, _, cx| {
            let flicked = match event {
                ClickEvent::Mouse(click) => {
                    (click.up.position - click.down.position).magnitude() > DRAG_THRESHOLD
                }
                _ => false,
            };
            if !flicked {
                landing_click.update(cx, |landing, _| landing.ended());
                show(&toggle, tool, !shown, cx);
            }
        })
        // The tile the drag is over, lit up beside the slot line.
        .drag_over::<DraggedTool>(move |style, dragged, _, cx| {
            if dragged.tool == tool && landing_style.read(cx).landing.is_none() {
                return style;
            }
            style.bg(cx.theme().muted)
        })
        .on_drag_move(move |event: &DragMoveEvent<DraggedTool>, _, cx| {
            if !event.bounds.contains(&event.event.position) {
                return;
            }
            if event.drag(cx).tool == tool {
                landing_move.update(cx, |landing, _| landing.cleared());
            } else {
                let after = (event.event.position.x - event.bounds.origin.x)
                    / event.bounds.size.width
                    > 0.5;
                landing_move.update(cx, |landing, _| landing.moved(tool, after));
            }
        })
        .on_drop(move |dragged: &DraggedTool, _, cx| {
            let (landing, store) = &dropping;
            let landed = landing.read(cx).landing;
            landing.update(cx, |landing, _| landing.ended());
            if dragged.tool == tool {
                cx.stop_propagation();
                return;
            }
            if dragged.shown != shown {
                show(store, dragged.tool, shown, cx);
            }
            if let Some((target, after)) = landed
                && target == tool
            {
                place(store, dragged.tool, Some((tool, after)), cx);
            }
            cx.stop_propagation();
        })
        .on_drag(DraggedTool { tool, shown }, |dragged, _, _, cx| {
            cx.new(|_| dragged.clone())
        })
}

/// What a tool of the right sidebar is for, in a line.
pub(super) fn description(tool: ToolKind) -> SharedString {
    match tool {
        ToolKind::Snippets => t!("settings.sidebar_tools.snippets"),
        ToolKind::History => t!("settings.sidebar_tools.history"),
        ToolKind::Files => t!("settings.sidebar_tools.files"),
        ToolKind::Assistant => t!("settings.sidebar_tools.assistant"),
        ToolKind::Tmux => t!("settings.sidebar_tools.tmux"),
        ToolKind::Docker => t!("settings.sidebar_tools.docker"),
        ToolKind::Kubernetes => t!("settings.sidebar_tools.kubernetes"),
        ToolKind::Services => t!("settings.sidebar_tools.services"),
        ToolKind::Processes => t!("settings.sidebar_tools.processes"),
        ToolKind::Connections => t!("settings.sidebar_tools.connections"),
        ToolKind::Monitor => t!("settings.sidebar_tools.monitor"),
        ToolKind::Gpu => t!("settings.sidebar_tools.gpu"),
        ToolKind::Projects => t!("settings.sidebar_tools.projects"),
    }
}
