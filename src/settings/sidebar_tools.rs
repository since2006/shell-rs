//! 终端 → 侧栏功能: which tools the right sidebar offers, as two rows of
//! their icons, the tools it shows above and the rest below. A click on an
//! icon moves it across; dragging it does too, and dragging it before or
//! after another icon lines the tools up the way the sidebar beside a
//! remote terminal shows them. While a drag is on, a line in the gap beside
//! a tile shows where a drop would place the tool; it is drawn over the
//! gap, so the tiles stay where they are under the pointer. The three
//! beside a local terminal keep their own order. Pointing at an icon says
//! what the tool does.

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

/// Where a drag would land: beside a tool's tile, after it when it says
/// so. The page watches it, so the slot line follows the drag; the line is
/// drawn only while a drag is on, so a drag let go where nothing takes it
/// leaves none behind, and each drag starts without one.
#[derive(Default)]
pub(super) struct DragLanding {
    landing: Option<(ToolKind, bool)>,
}

impl DragLanding {
    fn set(&mut self, landing: Option<(ToolKind, bool)>, cx: &mut Context<Self>) {
        if self.landing != landing {
            self.landing = landing;
            cx.notify();
        }
    }
}

/// Put the slot beside `landing`'s tool, or take it away.
fn land(landing: &Entity<DragLanding>, at: Option<(ToolKind, bool)>, cx: &mut App) {
    landing.update(cx, |landing, cx| landing.set(at, cx));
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

/// The line in the gap beside a tile, `after` it or before, where a drop
/// would place the tool. It stands over the gap rather than in the row, so
/// the tiles don't move under the pointer: when they gave way to it, a
/// pointer aimed between two tiles ended up on no tile, and the drop went
/// to the end of the row.
fn slot_line(after: bool, cx: &App) -> impl IntoElement {
    // Half the row's gap, and half the line, outside the tile's edge.
    let outside = rems(-0.1875);
    div()
        .id("sidebar-tools-slot")
        .test_support()
        .absolute()
        .top_0()
        .bottom_0()
        .w_0p5()
        .map(|line| {
            if after {
                line.right(outside)
            } else {
                line.left(outside)
            }
        })
        .rounded_full()
        .bg(cx.theme().primary)
}

/// A row: the tools that are `shown`, or those that are not, in the
/// sidebar's order. The whole row takes a drag. Let go in a gap, on the
/// slot line, the tool goes where the line is; on the row's own space,
/// where there is no line, a tool from this row goes to its end, and one
/// from the other row only changes rows, keeping its place in the order.
fn row(
    shown: bool,
    tools: &[ToolKind],
    landing: &Entity<DragLanding>,
    store: &Entity<SettingsStore>,
    cx: &App,
) -> impl IntoElement {
    let dropping = (landing.clone(), store.clone(), tools.to_vec());
    let empty = if shown {
        t!("settings.sidebar_tools.shown_empty")
    } else {
        t!("settings.sidebar_tools.hidden_empty")
    };
    // Where the line stands, while a drag is on.
    let spot = cx
        .has_active_drag()
        .then(|| landing.read(cx).landing)
        .flatten();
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
            let (landing, store, in_row) = &dropping;
            let slot = landing
                .read(cx)
                .landing
                .filter(|(target, _)| in_row.contains(target) && *target != dragged.tool);
            land(landing, None, cx);
            if dragged.shown != shown {
                show(store, dragged.tool, shown, cx);
            }
            match slot {
                Some(slot) => place(store, dragged.tool, Some(slot), cx),
                None if dragged.shown == shown => place(store, dragged.tool, None, cx),
                None => {}
            }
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
                row.children(tools.iter().map(|tool| {
                    let slot = spot
                        .filter(|(target, _)| target == tool)
                        .map(|(_, after)| after);
                    tile(*tool, shown, slot, landing, store, cx)
                }))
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
/// there, and dragging it before or after another tile lines it up; with
/// `slot`, the line beside it, after it when true. The line stays while the
/// pointer is in the gap beside the tile, where it is drawn, and goes when
/// it leaves those, so a drop on the row's own space has none. Pointing at
/// the tile says what the tool does and what a click or a drag does.
fn tile(
    tool: ToolKind,
    shown: bool,
    slot: Option<bool>,
    landing: &Entity<DragLanding>,
    store: &Entity<SettingsStore>,
    cx: &App,
) -> impl IntoElement {
    let toggle = store.clone();
    let hover = cx.theme().accent;
    let (moving, clicking, starting) = (landing.clone(), landing.clone(), landing.clone());
    let dropping = (landing.clone(), store.clone());
    face(tool, cx)
        .id(SharedString::from(format!("sidebar-tool-{}", tool.key())))
        .test_support()
        .aria_label(tool.label())
        .relative()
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
                    // 项目's place in the order changes nothing: the three
                    // beside a local terminal keep theirs.
                    .when(tool != ToolKind::Projects, |tip| {
                        tip.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(t!("settings.sidebar_tools.drag")),
                        )
                    })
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
                land(&clicking, None, cx);
                show(&toggle, tool, !shown, cx);
            }
        })
        // The tile the drag is over, lit up beside the slot line.
        .drag_over::<DraggedTool>(move |style, dragged, _, cx| {
            if dragged.tool == tool {
                style
            } else {
                style.bg(cx.theme().muted)
            }
        })
        .on_drag_move(move |event: &DragMoveEvent<DraggedTool>, window, cx| {
            let position = event.event.position;
            if !event.bounds.contains(&position) {
                // The row's gap, either side: `gap_1`.
                let gap = rems(0.25).to_pixels(window.rem_size());
                let beside = event.bounds.dilate(gap);
                let ours = moving
                    .read(cx)
                    .landing
                    .is_some_and(|(target, _)| target == tool);
                let in_gap = (event.bounds.top()..event.bounds.bottom()).contains(&position.y)
                    && beside.contains(&position);
                if ours && !in_gap {
                    land(&moving, None, cx);
                }
                return;
            }
            let at = (event.drag(cx).tool != tool).then(|| {
                let after = (event.event.position.x - event.bounds.origin.x)
                    / event.bounds.size.width
                    > 0.5;
                (tool, after)
            });
            land(&moving, at, cx);
        })
        .on_drop(move |dragged: &DraggedTool, _, cx| {
            let (landing, store) = &dropping;
            let landed = landing.read(cx).landing;
            land(landing, None, cx);
            cx.stop_propagation();
            if dragged.tool == tool {
                return;
            }
            if dragged.shown != shown {
                show(store, dragged.tool, shown, cx);
            }
            // The side the pointer was on; a flick let go in the frame it
            // started has none yet, and goes before.
            let after = landed.is_some_and(|(target, after)| target == tool && after);
            place(store, dragged.tool, Some((tool, after)), cx);
        })
        .on_drag(DraggedTool { tool, shown }, move |dragged, _, _, cx| {
            land(&starting, None, cx);
            cx.new(|_| dragged.clone())
        })
        .when_some(slot, |tile, after| tile.child(slot_line(after, cx)))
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
