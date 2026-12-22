use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::PopupMenu,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::model::{Entry, one_line, summary};
use crate::app::{CatalogIcon, ChooseHistoryFile, CopyCommand, EnterCommand, RefreshHistory};
use crate::i18n::{UiLocale, t, tn};
use crate::shared::command_tooltip;
use crate::terminal::{ExecOutput, ExecTarget, RemoteTerminalId, exec_output};
use shellrs_monitor::history::{self as reading, LIMIT, Parsed, Reading, Shell};

/// How long a terminal not connected is left before it is asked again.
const RETRY: Duration = Duration::from_secs(2);

/// 历史命令: the commands the login's shell kept in its history file on the
/// host of the SSH terminal in front (bash's `~/.bash_history`, zsh's
/// `~/.zsh_history`, fish's; see [`reading::command`]), the newest first,
/// each once. A click puts one on the terminal's input line to edit; 执行
/// runs it there.
///
/// A host with more than one history file (a zsh login that ran bash
/// before, a `.bashrc` that runs `exec zsh`) lists them on the file's
/// name, to read another: the host keeps the one picked.
///
/// Read when the panel comes on screen and again on 刷新, beside the shell
/// on the terminal's own connection: no second login. bash, and zsh unless
/// told to write as it goes, write the file as a shell exits, so what this
/// terminal ran shows up after it does, which the panel says. What each
/// terminal's host showed last is kept, so coming back to a terminal shows
/// its list at once while it is read again. The search stays as it is from
/// one terminal to the next.
pub struct HistoryPanel {
    target: Option<ExecTarget>,
    /// The history file the target's host was told to read, `None` for the
    /// one found by itself.
    picked: Option<SharedString>,
    active: bool,
    hosts: HashMap<RemoteTerminalId, HostState>,
    /// The reading on its way; dropping it stops it.
    reading: Option<Task<()>>,
    /// Whether a reading is on its way.
    loading: bool,
    search: Entity<InputState>,
    query: String,
    scroll_handle: UniformListScrollHandle,
    /// The command a right click landed on, for the list's menu; `None`
    /// off every command.
    menu_hit: Rc<RefCell<Option<String>>>,
    /// The workspace's focus handle: the panel's buttons dispatch on it, so
    /// they work whatever is focused.
    dispatch: FocusHandle,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

#[derive(Default)]
struct HostState {
    history: Option<Rc<Reading>>,
    problem: Option<Problem>,
}

#[derive(Clone, Debug, PartialEq)]
enum Problem {
    /// The terminal is not connected, so there is no connection to read on.
    NotConnected,
    /// No history file of bash, zsh or fish to read.
    Missing,
    /// No `sh` to run the command: Windows.
    Unsupported,
    /// The command did not run, or did not finish.
    Failed(String),
}

impl HistoryPanel {
    pub fn new(dispatch: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("history.panel.search"))
                .clean_on_escape()
        });
        let subscriptions = vec![
            cx.observe_global_in::<UiLocale>(window, |this, window, cx| {
                this.search.update(cx, |search, cx| {
                    search.set_placeholder(t!("history.panel.search"), window, cx)
                });
            }),
            cx.subscribe(&search, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = input.read(cx).value().to_string();
                    this.scroll_handle.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            }),
        ];
        Self {
            target: None,
            picked: None,
            active: false,
            hosts: HashMap::new(),
            reading: None,
            loading: false,
            search,
            query: String::new(),
            scroll_handle: UniformListScrollHandle::new(),
            menu_hit: Rc::new(RefCell::new(None)),
            dispatch,
            focus_handle: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Read `target`'s host when `active`, the panel showing it, and was
    /// not before; again when the host was told to read another file,
    /// `picked` (`None` for the one found by itself).
    pub fn set_target(
        &mut self,
        target: Option<ExecTarget>,
        picked: Option<SharedString>,
        active: bool,
        cx: &mut Context<Self>,
    ) {
        if self.target == target && self.picked == picked && self.active == active {
            return;
        }
        self.target = target;
        self.picked = picked;
        self.active = active;
        self.read(cx);
        cx.notify();
    }

    /// Read the history again: 刷新.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.read(cx);
        cx.notify();
    }

    /// Start reading the target's host over, or stop when there is nothing
    /// to show. A terminal not connected is asked again every little while,
    /// so its history comes once it connects.
    fn read(&mut self, cx: &mut Context<Self>) {
        self.reading = None;
        self.loading = false;
        let Some(target) = self.target.clone().filter(|_| self.active) else {
            return;
        };
        self.loading = true;
        let command = reading::command(self.picked.as_deref());
        self.reading = Some(cx.spawn(async move |this, cx| {
            loop {
                let reply = this.update(cx, |_, cx| {
                    let view = target.view.upgrade()?;
                    view.read(cx).exec(command.clone(), cx)
                });
                let Ok(reply) = reply else { return };
                let answer = match reply {
                    Some(reply) => exec_output(reply, cx).await,
                    None => None,
                };
                let connected = answer.is_some();
                if this
                    .update(cx, |this, cx| this.record(target.terminal, answer, cx))
                    .is_err()
                    || connected
                {
                    return;
                }
                cx.background_executor().timer(RETRY).await;
            }
        }));
    }

    fn record(
        &mut self,
        terminal: RemoteTerminalId,
        answer: Option<ExecOutput>,
        cx: &mut Context<Self>,
    ) {
        let host = self.hosts.entry(terminal).or_default();
        host.problem = match answer {
            None => Some(Problem::NotConnected),
            Some(Err(error)) => Some(Problem::Failed(error)),
            Some(Ok(output)) => match reading::parse(&output) {
                Parsed::History(reading) => {
                    host.history = Some(Rc::new(reading));
                    None
                }
                Parsed::Missing => {
                    host.history = None;
                    Some(Problem::Missing)
                }
                Parsed::Unsupported => Some(Problem::Unsupported),
            },
        };
        // Not connected, it keeps asking; the spinner stops all the same.
        self.loading = false;
        cx.notify();
    }

    fn render_history(
        &self,
        reading: Rc<Reading>,
        problem: Option<Problem>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let rows = Rc::new(reading.history.matching(&self.query));
        let count = tn!("history.panel.count", reading.history.entries().len());
        let summary = format!("{count} · {}", reading.file);
        // Why the command just run is not there: fish writes it at once.
        let note_text = match reading.shell {
            Shell::Bash => Some(t!("history.panel.note.bash")),
            Shell::Zsh => Some(t!("history.panel.note.zsh")),
            Shell::Fish => None,
        };
        let refresh = self.dispatch.clone();
        let header = v_flex()
            .flex_shrink_0()
            .px_3()
            .pt_3()
            .pb_2()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .id("history-summary")
                            .test_support()
                            .aria_label(summary.clone())
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .map(|line| {
                                if reading.found.len() > 1 {
                                    line.gap_1()
                                        .child(div().flex_shrink_0().child(format!("{count} ·")))
                                        .child(self.render_file_picker(&reading))
                                } else {
                                    line.child(div().min_w_0().truncate().child(summary))
                                }
                            }),
                    )
                    .child(
                        Button::new("history-refresh")
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(CatalogIcon::RefreshCw))
                            .loading(self.loading)
                            .tooltip(t!("tools.refresh"))
                            .accessibility_label(t!("tools.refresh"))
                            .on_click(move |_, window, cx| {
                                refresh.dispatch_action(&RefreshHistory, window, cx)
                            }),
                    ),
            )
            .when_some(problem, |header, problem| {
                header.child(render_problem(&problem, cx))
            })
            .when(reading.history.truncated(), |header| {
                header.child(note(
                    "history-truncated",
                    t!("history.panel.truncated", size = LIMIT / 1024),
                    cx,
                ))
            })
            .when_some(note_text, |header, text| {
                header.child(note("history-note", text, cx))
            })
            .child(
                Input::new(&self.search)
                    .id("history-search")
                    .small()
                    .cleanable(true)
                    .prefix(Icon::new(IconName::Search).small()),
            );

        let clear_hit = self.menu_hit.clone();
        let menu_hit = self.menu_hit.clone();
        // The scrollbar goes on the list's box, which does not scroll: on
        // the scrolled rows it would scroll away with them. The menu hangs
        // off the box too, not off the rows, which are drawn after layout
        // (see the host tree).
        let list = div()
            .id("history-list")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .map(|list| {
                if rows.is_empty() {
                    let empty = if self.query.trim().is_empty() {
                        t!("history.panel.empty")
                    } else {
                        t!("history.panel.no_match")
                    };
                    list.child(
                        div()
                            .id("history-empty")
                            .test_support()
                            .aria_label(empty.clone())
                            .py_8()
                            .text_sm()
                            .text_center()
                            .text_color(cx.theme().muted_foreground)
                            .child(empty),
                    )
                } else {
                    let count = rows.len();
                    let (hit, focus, dispatch) = (
                        self.menu_hit.clone(),
                        self.focus_handle.clone(),
                        self.dispatch.clone(),
                    );
                    let now = chrono::Utc::now().timestamp();
                    list.child(
                        uniform_list("history-entries", count, move |range, _, cx| {
                            range
                                .map(|index| {
                                    let entry = &reading.history.entries()[rows[index]];
                                    div().px_3().pt_2().child(render_entry(
                                        entry,
                                        now,
                                        hit.clone(),
                                        focus.clone(),
                                        dispatch.clone(),
                                        cx,
                                    ))
                                })
                                .collect::<Vec<_>>()
                        })
                        .size_full()
                        .pb_3()
                        .track_scroll(&self.scroll_handle),
                    )
                }
            })
            .vertical_scrollbar(&self.scroll_handle)
            .capture_any_mouse_down(move |event, _, _| {
                if matches!(event.button, MouseButton::Left | MouseButton::Right) {
                    clear_hit.borrow_mut().take();
                }
            })
            .context_menu(move |menu, _, _| build_context_menu(menu_hit.borrow().clone(), menu));
        v_flex().size_full().child(header).child(list)
    }
}

impl HistoryPanel {
    /// The file read, a button listing the host's history files to read
    /// another, each with its shell.
    fn render_file_picker(&self, reading: &Reading) -> impl IntoElement {
        let (found, current, dispatch) = (
            reading.found.clone(),
            reading.file.clone(),
            self.dispatch.clone(),
        );
        Button::new("history-file")
            .ghost()
            .xsmall()
            .min_w_0()
            .label(reading.file.clone())
            .dropdown_caret(true)
            .tooltip(t!("history.panel.pick_file"))
            .dropdown_menu(move |mut menu, _, _| {
                menu = menu.action_context(dispatch.clone());
                for (shell, file) in &found {
                    menu = menu.menu_with_check(
                        format!("{file} · {}", shell.name()),
                        *file == current,
                        Box::new(ChooseHistoryFile(file.clone())),
                    );
                }
                menu
            })
    }
}

impl Focusable for HistoryPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for HistoryPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let host = self
            .target
            .as_ref()
            .and_then(|target| self.hosts.get(&target.terminal));
        let history = host.and_then(|host| host.history.clone());
        let problem = host.and_then(|host| host.problem.clone());
        v_flex()
            .id("history")
            .test_support()
            .track_focus(&self.focus_handle)
            .size_full()
            .map(|panel| match (history, problem) {
                // A list from before a failed reading still says something;
                // the failure goes above it.
                (Some(history), problem @ (None | Some(Problem::Failed(_)))) => {
                    panel.child(self.render_history(history, problem, cx))
                }
                (_, Some(problem)) => panel.child(div().p_3().child(render_problem(&problem, cx))),
                (None, None) => panel.child(
                    h_flex()
                        .id("history-loading")
                        .test_support()
                        .gap_2()
                        .justify_center()
                        .py_8()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(Spinner::new().small())
                        .child(t!("tools.reading")),
                ),
            })
    }
}

fn render_problem(problem: &Problem, cx: &App) -> impl IntoElement {
    let (text, color) = match problem {
        Problem::NotConnected => (
            t!("history.panel.not_connected"),
            cx.theme().muted_foreground,
        ),
        Problem::Missing => (t!("history.panel.missing"), cx.theme().muted_foreground),
        Problem::Unsupported => (t!("history.panel.unsupported"), cx.theme().muted_foreground),
        Problem::Failed(error) => (t!("tools.read_failed", error = error), cx.theme().danger),
    };
    div()
        .id("history-message")
        .test_support()
        .aria_label(text.clone())
        .text_sm()
        .text_color(color)
        .child(text)
}

/// A line under the summary.
fn note(id: &'static str, text: SharedString, cx: &App) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .aria_label(text.clone())
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn build_context_menu(hit: Option<String>, menu: PopupMenu) -> PopupMenu {
    let Some(command) = hit else {
        return menu;
    };
    menu.menu_with_icon(
        t!("tools.menu.insert"),
        Icon::new(CatalogIcon::SquareTerminal),
        Box::new(EnterCommand {
            command: command.clone(),
            run: false,
        }),
    )
    .menu_with_icon(
        t!("tools.run"),
        Icon::new(CatalogIcon::Play),
        Box::new(EnterCommand {
            command: command.clone(),
            run: true,
        }),
    )
    .separator()
    .menu_with_icon(
        t!("history.menu.copy"),
        Icon::new(IconName::Copy),
        Box::new(CopyCommand(command)),
    )
}

/// A command's card: the command on one line, when it last ran and how
/// often below. Every card has the same lines, so they are all as tall as
/// the list takes them to be.
fn render_entry(
    entry: &Entry,
    now: i64,
    menu_hit: Rc<RefCell<Option<String>>>,
    focus: FocusHandle,
    dispatch: FocusHandle,
    cx: &App,
) -> impl IntoElement {
    let command = entry.command.clone();
    let line = one_line(entry);
    let summary = summary(entry, now);
    let id = SharedString::from(format!("history-entry:{command}"));
    let enter = EnterCommand {
        command: command.clone(),
        run: false,
    };
    let run = EnterCommand {
        command: command.clone(),
        run: true,
    };
    let tooltip = command_tooltip(&command, cx);
    let mono = cx.theme().mono_font_family.clone();
    h_flex()
        .id(id.clone())
        .test_support()
        .aria_label(format!("{line} · {summary}"))
        .gap_2()
        .py_2()
        .pl_3()
        .pr_2()
        .rounded(cx.theme().radius)
        .bg(cx.theme().tokens.group_box)
        .text_color(cx.theme().group_box_foreground)
        // A click puts it on the terminal's line; the border says it can.
        .border_1()
        .border_color(cx.theme().tokens.group_box)
        .hover({
            let border = cx.theme().border;
            move |style| style.border_color(border)
        })
        .cursor_pointer()
        .on_click({
            let dispatch = dispatch.clone();
            move |_, window, cx| dispatch.dispatch_action(&enter, window, cx)
        })
        // A right click puts the menu on this command. The menu's commands
        // are dispatched from what is focused, which may be nothing.
        .on_mouse_down(MouseButton::Right, {
            let command = command.clone();
            move |_, window, cx| {
                menu_hit.replace(Some(command.clone()));
                focus.focus(window, cx);
            }
        })
        // The whole of a command too long for its line.
        .when_some(tooltip, |card, tooltip| card.tooltip(tooltip))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().truncate().font_family(mono).text_xs().child(line))
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(summary),
                ),
        )
        .child(
            // As tall as the card's two lines allow: an easy target.
            Button::new(SharedString::from(format!("history-run:{command}")))
                .ghost()
                .icon(Icon::new(CatalogIcon::Play))
                .tooltip(t!("tools.run"))
                .accessibility_label(t!("tools.run"))
                .on_click(move |_, window, cx| {
                    // Not the card's click too, which would only put it on
                    // the line.
                    cx.stop_propagation();
                    dispatch.dispatch_action(&run, window, cx);
                }),
        )
}
