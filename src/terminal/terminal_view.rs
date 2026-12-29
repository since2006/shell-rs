use std::fs::File;
use std::io;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use alacritty_terminal::index::{Column, Line, Point as TerminalPoint, Side};
use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::COUNT;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::PopupMenu,
    scroll::Scrollbar,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use unicode_width::UnicodeWidthChar as _;

use crate::app::{
    CatalogIcon, ClearTerminal, CopyTerminal, DismissTerminalFind, FindInTerminal,
    FindNextInTerminal, FindPreviousInTerminal, PasteTerminal, ReceiveWithXmodem,
    ReceiveWithYmodem, RecordTerminal, SelectAllTerminal, SendWithXmodem, SendWithYmodem,
    StopRecordingTerminal, ToggleComposePane, parse_keys,
};
use crate::connection::{ConnectionPromptReply, Latency};
use crate::host::{Backspace, SendDelay};
use crate::i18n::{UiLocale, t};

use super::box_drawing::{self, CellMetrics};
use super::font;
use super::held_keys::RepeatingKeys;
use super::local_shell::dropped_paths;
use super::mouse::{self, MouseReport, ReportButton, ReportKind};
use super::recording::RecordingOutcome;
use super::scrollbar::ScrollbackHandle;
use super::search::SearchMark;
use super::send::delayed_steps;
use super::{
    ClickAction, ModemTransfer, SearchDirection, SharedTerminalTransportFactory,
    TerminalBackground, TerminalColors, TerminalEngine, TerminalEvent, TerminalFont, TerminalInput,
    TerminalInputEvent, TerminalInteraction, TerminalLifecycle, TerminalSize, TerminalSnapshot,
    TerminalStatus, TerminalTheme, ZmodemReply,
};

pub const TERMINAL_KEY_CONTEXT: &str = "Terminal";
/// Key context of a terminal's find bar.
pub const TERMINAL_FIND_KEY_CONTEXT: &str = "TerminalFind";

/// How long typing in the find bar pauses before the scrollback is searched.
/// A full search of a long scrollback takes a frame or more, so it waits for
/// the query to settle rather than running on every keystroke.
const FIND_DEBOUNCE: Duration = Duration::from_millis(80);

/// How long the pointer rests on a link before its address shows.
const LINK_TOOLTIP_DELAY: Duration = Duration::from_millis(500);

/// How often a selection drag held past the top or the bottom scrolls on,
/// and the most lines a step takes, however far out the pointer is.
const EDGE_SCROLL_INTERVAL: Duration = Duration::from_millis(50);
const EDGE_SCROLL_MOST: i32 = 10;

/// How far, in pixels, the pointer moves with Shift and the button down
/// before it is a drag rather than a click, under a program that has the
/// mouse.
const SHIFT_DRAG_THRESHOLD: f64 = 4.;

/// The key held to open a link with a click, as the tooltip names it.
#[cfg(target_os = "macos")]
const OPEN_LINK_KEY: &str = "⌘";
#[cfg(not(target_os = "macos"))]
const OPEN_LINK_KEY: &str = "Ctrl";

/// Whether `modifiers` hold the key that opens a link: ⌘, or Ctrl where
/// there is no ⌘. A plain click selects text, as it always has.
fn opens_links(modifiers: &Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.platform
    } else {
        modifiers.control
    }
}

/// What a key does in a terminal whose connection has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EndedKey {
    /// Enter: connect again in the same tab.
    Reconnect,
    /// Space: close the tab.
    Close,
}

/// The key's meaning once the connection has ended: a fresh press of plain
/// Enter or Space, nothing held, typed through an input method or
/// modified.
fn ended_key(event: &KeyDownEvent, lifecycle: &TerminalLifecycle) -> Option<EndedKey> {
    let ended = matches!(
        lifecycle,
        TerminalLifecycle::Exited { .. } | TerminalLifecycle::Failed(_)
    );
    if !ended
        || event.keystroke.modifiers != Modifiers::default()
        || event.is_held
        || event.prefer_character_input
    {
        return None;
    }
    match event.keystroke.key.as_str() {
        "enter" => Some(EndedKey::Reconnect),
        "space" => Some(EndedKey::Close),
        _ => None,
    }
}

/// What a terminal is called for screen readers. Asked for each time it is
/// drawn, so it follows the interface language.
type TerminalLabel = Rc<dyn Fn(&App) -> SharedString>;

/// What a terminal's owner adds to its context menu, built as the menu
/// opens.
#[derive(Clone)]
pub struct TerminalMenuItems {
    /// More to copy, below 复制.
    pub copy: CopyItems,
    /// The commands at the bottom, from the terminal's lifecycle.
    pub commands: CommandItems,
}

pub type CopyItems = Rc<dyn Fn(PopupMenu, &App) -> PopupMenu>;
pub type CommandItems = Rc<dyn Fn(PopupMenu, &TerminalLifecycle) -> PopupMenu>;

/// Whether 撰写窗格 shows, for the check of its item in the context menu.
/// The workspace owns the pane and keeps this in step.
#[derive(Clone, Copy, Debug, Default)]
pub struct ComposePaneShown(pub bool);

impl Global for ComposePaneShown {}

/// The open find bar of one terminal.
struct FindBar {
    input: Entity<InputState>,
    /// The search waiting for typing to pause, if any.
    pending: Option<Task<()>>,
    _subscription: Subscription,
}

gpui_kit::actions!(shellrs_terminal, [SendTab, SendBackTab, CopyIfSelected]);

/// The terminal's keys that no setting changes.
pub(crate) fn terminal_key_bindings() -> Vec<KeyBinding> {
    let mut bindings = vec![
        KeyBinding::new("tab", SendTab, Some(TERMINAL_KEY_CONTEXT)),
        KeyBinding::new("shift-tab", SendBackTab, Some(TERMINAL_KEY_CONTEXT)),
    ];
    // Shift+Insert pastes on Windows and Linux, as in Xshell, PuTTY and
    // Windows Terminal, besides 粘贴's own key (issue #145); Ctrl+Insert
    // copies what is selected, as in Xshell and Windows Terminal, and with
    // nothing selected goes to the program. Selection tools, as Feishu's and
    // Yuanbao's, press it to read what was selected (issue #158). A Mac
    // keyboard has no Insert: there both go to the program.
    if !cfg!(target_os = "macos") {
        bindings.push(KeyBinding::new(
            "shift-insert",
            PasteTerminal,
            Some(TERMINAL_KEY_CONTEXT),
        ));
        bindings.push(KeyBinding::new(
            "ctrl-insert",
            CopyIfSelected,
            Some(TERMINAL_KEY_CONTEXT),
        ));
    }
    bindings
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollTarget {
    History,
    AlternateScreen,
    /// The program asked for the mouse: the wheel is reported to it.
    Report,
}

#[derive(Clone, Copy, Debug, Default)]
struct ScrollAccumulator {
    fractional_lines: f32,
    target: Option<ScrollTarget>,
}

impl ScrollAccumulator {
    fn reset(&mut self) {
        self.fractional_lines = 0.;
        self.target = None;
    }

    fn consume(&mut self, delta: ScrollDelta, line_height: Pixels, target: ScrollTarget) -> i32 {
        if self.target != Some(target) {
            self.fractional_lines = 0.;
            self.target = Some(target);
        }

        match delta {
            ScrollDelta::Lines(delta) => {
                self.fractional_lines = 0.;
                delta.y.round() as i32
            }
            ScrollDelta::Pixels(delta) => {
                self.fractional_lines += delta.y.as_f32() / line_height.as_f32().max(1.);
                let complete_lines = self.fractional_lines.trunc() as i32;
                self.fractional_lines -= complete_lines as f32;
                complete_lines.clamp(-12, 12)
            }
        }
    }
}

/// Where the grid sits on screen and how large one cell of it is.
#[derive(Clone, Copy, Debug)]
struct TerminalGeometry {
    bounds: Bounds<Pixels>,
    cell_width: Pixels,
    line_height: Pixels,
}

impl TerminalGeometry {
    fn cell_bounds(&self, column: usize, row: usize, width: usize) -> Bounds<Pixels> {
        Bounds::new(
            point(
                self.bounds.left() + self.cell_width * column as f32,
                self.bounds.top() + self.line_height * row as f32,
            ),
            size(self.cell_width * width as f32, self.line_height),
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct TerminalViewport {
    geometry: TerminalGeometry,
    columns: usize,
    rows: usize,
    display_offset: usize,
    cursor_bounds: Bounds<Pixels>,
}

impl TerminalViewport {
    /// The cell on screen under `position`, if it is over the grid.
    fn cell_at(&self, position: gpui_kit::Point<Pixels>) -> Option<(usize, usize)> {
        screen_cell(&self.geometry, self.columns, self.rows, position)
    }

    /// The cell on screen nearest `position`, which may be outside: where a
    /// drag that left the terminal is reported.
    fn nearest_cell(&self, position: gpui_kit::Point<Pixels>) -> (usize, usize) {
        let (point, _) = self.grid_point(position);
        (
            point.column.0,
            (point.line.0 + self.display_offset as i32).max(0) as usize,
        )
    }

    /// How many lines a step scrolls with a selection drag at `position`:
    /// none over the grid, up into the history (positive) above it, down
    /// below it, the more the farther out, as every editor does.
    fn edge_scroll(&self, position: gpui_kit::Point<Pixels>) -> i32 {
        let top = self.geometry.bounds.top();
        let bottom = top + self.geometry.line_height * self.rows as f32;
        let line = self.geometry.line_height.as_f32().max(1.);
        let lines =
            |distance: Pixels| (1 + (distance.as_f32() / line) as i32).min(EDGE_SCROLL_MOST);
        if position.y < top {
            lines(top - position.y)
        } else if position.y >= bottom {
            -lines(position.y - bottom)
        } else {
            0
        }
    }

    fn grid_point(&self, position: gpui_kit::Point<Pixels>) -> (TerminalPoint, Side) {
        grid_point(
            position,
            self.geometry.bounds,
            self.geometry.cell_width,
            self.geometry.line_height,
            self.display_offset,
            self.columns,
            self.rows,
        )
    }
}

/// Where Shift and the left button went down, in the window and in the text.
struct ShiftPress {
    position: gpui_kit::Point<Pixels>,
    point: TerminalPoint,
    side: Side,
}

/// The link under the pointer, and where the pointer is.
#[derive(Clone, Debug, PartialEq)]
struct HoveredLink {
    /// Which link of the snapshot, as the cells number them.
    index: usize,
    uri: SharedString,
    position: gpui_kit::Point<Pixels>,
}

pub struct TerminalView {
    engine: Entity<TerminalEngine>,
    element_id: ElementId,
    label: TerminalLabel,
    focus_handle: FocusHandle,
    marked_text: String,
    marked_selection: Range<usize>,
    viewport: Option<TerminalViewport>,
    ime_cursor_bounds: Option<Bounds<Pixels>>,
    /// Where the input method was last told the cursor is, while the
    /// terminal has the keys: see [`Self::set_viewport`].
    ime_reported: Option<Bounds<Pixels>>,
    requested_size: TerminalSize,
    /// A selection drag is under way.
    selecting: bool,
    /// Shift and the left button went down with a selection there already,
    /// under a program that has the mouse: where, for `press_selection`.
    shift_press: Option<ShiftPress>,
    /// A selection drag held past the top or the bottom: how many lines
    /// each step scrolls, up when positive, and where across the edge row
    /// the selection ends. The steps run while it is set.
    edge_scroll: Option<(i32, Column, Side)>,
    edge_scroll_task: Option<Task<()>>,
    scroll_accumulator: ScrollAccumulator,
    context_menu: Option<(Entity<PopupMenu>, gpui_kit::Point<Pixels>)>,
    context_menu_subscription: Option<Subscription>,
    menu_items: Option<TerminalMenuItems>,
    /// What the Backspace key sends: the host's choice, DEL for others.
    backspace: Backspace,
    /// 行延迟 and 字符延迟: the host's, none for others.
    send_delay: SendDelay,
    /// Text being sent a line and a character at a time. Another takes its
    /// place; typing, or the terminal starting over, ends it.
    sending: Option<Task<()>>,
    /// Files dropped on it are for ZMODEM: see [`Self::take_dropped_files`].
    /// Otherwise their paths are pasted.
    takes_dropped_files: bool,
    reconnect_action: Option<Box<dyn Action>>,
    close_action: Option<Box<dyn Action>>,
    /// Set by Enter or Space after the connection ended, until the
    /// terminal starts again: keys queued meanwhile do not act twice.
    reconnect_pending: bool,
    find: Option<FindBar>,
    cursor_visible: bool,
    /// The recording badge's dot, lit or dimmed: it blinks.
    recording_lit: bool,
    focused: bool,
    hovered_link: Option<HoveredLink>,
    /// The hovered link's address shows, the pointer having rested on it.
    link_tooltip: bool,
    link_tooltip_task: Option<Task<()>>,
    /// The button the program was told went down, until it hears it go up.
    reported_button: Option<ReportButton>,
    /// The cell the program last heard of: motion is reported once a cell.
    reported_cell: Option<(usize, usize)>,
    _subscriptions: Vec<Subscription>,
    _blink_task: Task<()>,
}

impl TerminalView {
    pub fn new(
        element_id: impl Into<ElementId>,
        label: impl Fn(&App) -> SharedString + 'static,
        factory: SharedTerminalTransportFactory,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let engine = cx.new(|cx| TerminalEngine::new(factory, cx));
        let focus_handle = cx.focus_handle();
        let subscriptions = vec![
            cx.observe(&engine, |_, _, cx| cx.notify()),
            cx.observe_global::<TerminalInteraction>(|this, cx| {
                this.cursor_visible = true;
                cx.notify();
            }),
            // The panel hears the engine's events through the view.
            cx.subscribe(&engine, |_, _, event: &TerminalEvent, cx| {
                cx.emit(event.clone())
            }),
            cx.on_focus(&focus_handle, window, |this, _, cx| {
                this.focused = true;
                this.cursor_visible = true;
                this.engine.read(cx).set_focused(true);
                cx.notify();
            }),
            cx.on_blur(&focus_handle, window, |this, _, cx| {
                this.focused = false;
                this.cursor_visible = false;
                this.selecting = false;
                this.engine.read(cx).set_focused(false);
                cx.notify();
            }),
            // An open find bar's placeholder, in the new language.
            cx.observe_global_in::<UiLocale>(window, |this, window, cx| {
                if let Some(find) = &this.find {
                    find.input.update(cx, |input, cx| {
                        input.set_placeholder(t!("terminal.find.placeholder"), window, cx)
                    });
                }
            }),
        ];
        let blink_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        // Every blink is a frame, which costs the processor
                        // where it draws: the cursor stays on there.
                        let blinking = this.engine.read(cx).cursor_blinking()
                            && !crate::app::software_rendering();
                        if this.focused && blinking {
                            this.cursor_visible = !this.cursor_visible;
                            cx.notify();
                        } else if this.focused && !this.cursor_visible {
                            this.cursor_visible = true;
                            cx.notify();
                        }
                        // A recorder's light, focused or not; lit for good
                        // where motion is to be reduced.
                        let recording = this.engine.read(cx).recording().is_some();
                        if recording && !cx.reduce_motion() {
                            this.recording_lit = !this.recording_lit;
                            cx.notify();
                        } else if !this.recording_lit {
                            this.recording_lit = true;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        Self {
            engine,
            element_id: element_id.into(),
            label: Rc::new(label),
            focus_handle,
            marked_text: String::new(),
            marked_selection: 0..0,
            viewport: None,
            ime_cursor_bounds: None,
            ime_reported: None,
            requested_size: TerminalSize::DEFAULT,
            selecting: false,
            shift_press: None,
            edge_scroll: None,
            edge_scroll_task: None,
            scroll_accumulator: ScrollAccumulator::default(),
            context_menu: None,
            context_menu_subscription: None,
            menu_items: None,
            backspace: Backspace::Delete,
            send_delay: SendDelay::default(),
            sending: None,
            takes_dropped_files: false,
            reconnect_action: None,
            close_action: None,
            reconnect_pending: false,
            find: None,
            cursor_visible: true,
            recording_lit: true,
            focused: false,
            hovered_link: None,
            link_tooltip: false,
            link_tooltip_task: None,
            reported_button: None,
            reported_cell: None,
            _subscriptions: subscriptions,
            _blink_task: blink_task,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle, cx);
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus_handle.clone()
    }

    /// What Enter and Space do once the connection has ended: reconnect,
    /// and close the tab. Only remote panels opt in, with their own
    /// terminal-scoped actions.
    pub(super) fn set_ended_actions(
        &mut self,
        reconnect: impl Action,
        close: impl Action,
        cx: &mut Context<Self>,
    ) {
        self.reconnect_action = Some(Box::new(reconnect));
        self.close_action = Some(Box::new(close));
        self.engine
            .update(cx, |engine, _| engine.enable_reconnect_on_enter());
    }

    pub fn restart(&mut self, cx: &mut Context<Self>) {
        self.reset_interaction();
        self.engine.update(cx, |engine, cx| engine.restart(cx));
    }

    pub fn restart_with_factory(
        &mut self,
        factory: SharedTerminalTransportFactory,
        cx: &mut Context<Self>,
    ) {
        self.reset_interaction();
        self.engine
            .update(cx, |engine, cx| engine.restart_with_factory(factory, cx));
    }

    /// Connect again with `factory`, what the terminal shows kept (issue
    /// #162); see [`TerminalEngine::reconnect_with_factory`].
    pub fn reconnect_with_factory(
        &mut self,
        factory: SharedTerminalTransportFactory,
        cx: &mut Context<Self>,
    ) {
        self.reset_interaction();
        self.engine
            .update(cx, |engine, cx| engine.reconnect_with_factory(factory, cx));
    }

    pub fn reply_to_prompt(&self, request_id: u64, reply: ConnectionPromptReply, cx: &App) {
        self.engine.read(cx).reply_to_prompt(request_id, reply);
    }

    pub fn send_break(&self, cx: &App) {
        self.engine.read(cx).send_break();
    }

    /// Forget everything in progress on the screen that is going away: IME
    /// composition, a selection drag, the context menu and the find bar.
    fn reset_interaction(&mut self) {
        self.reconnect_pending = false;
        self.marked_text.clear();
        self.marked_selection = 0..0;
        self.ime_cursor_bounds = None;
        self.selecting = false;
        self.scroll_accumulator.reset();
        self.context_menu = None;
        self.context_menu_subscription = None;
        self.find = None;
        self.cursor_visible = true;
        self.hovered_link = None;
        self.link_tooltip = false;
        self.link_tooltip_task = None;
        self.reported_button = None;
        self.reported_cell = None;
        self.sending = None;
    }

    pub fn shutdown(&mut self, cx: &mut Context<Self>) {
        self.reset_interaction();
        self.engine.update(cx, |engine, cx| engine.shutdown(cx));
    }

    pub fn stop(&mut self, message: &str, cx: &mut Context<Self>) {
        self.engine
            .update(cx, |engine, cx| engine.stop(message, cx));
    }

    pub fn status(&self, cx: &App) -> TerminalStatus {
        self.engine.read(cx).status()
    }

    pub fn lifecycle(&self, cx: &App) -> TerminalLifecycle {
        self.engine.read(cx).lifecycle().clone()
    }

    /// What each connection told on its way (连接日志).
    pub fn connection_log(&self, cx: &App) -> Entity<crate::shared::ConnectionLog> {
        self.engine.read(cx).connection_log()
    }

    pub fn title(&self, cx: &App) -> Option<String> {
        self.engine.read(cx).title().map(str::to_owned)
    }

    pub fn hostname(&self, cx: &App) -> Option<String> {
        self.engine.read(cx).hostname().map(str::to_owned)
    }

    /// The last lines of output, to draw again when the terminal next
    /// opens; `None` while a full-screen program has the screen.
    pub fn kept_output(&self, cx: &App) -> Option<Vec<u8>> {
        self.engine.read(cx).kept_output()
    }

    pub fn latency(&self, cx: &App) -> Option<Latency> {
        self.engine.read(cx).latency()
    }

    /// Which connection the terminal is on: counts up with every reconnect.
    pub fn generation(&self, cx: &App) -> u64 {
        self.engine.read(cx).generation()
    }

    /// The folder the shell last reported on this connection, if it has.
    pub fn directory(&self, cx: &App) -> Option<super::ReportedDirectory> {
        self.engine.read(cx).directory().cloned()
    }

    /// Where channels beside the shell open: this terminal's connection,
    /// whichever one it is on at the time.
    pub fn channels(&self, cx: &App) -> super::TerminalChannels {
        self.engine.read(cx).channels()
    }

    /// What the host reads, types and names its files in.
    pub fn charset(&self, cx: &App) -> crate::host::Charset {
        self.engine.read(cx).charset()
    }

    /// Run `command` beside the shell, on this terminal's own connection;
    /// see [`super::ExecRequest`]. `None` while the shell is not running.
    pub fn exec(
        &self,
        command: String,
        cx: &App,
    ) -> Option<std::sync::mpsc::Receiver<super::ExecOutput>> {
        self.engine.read(cx).exec(command)
    }

    /// Take up an `exec --terminal` run; see [`TerminalEngine::run_command`].
    pub fn run_command(&self, run: super::RunHandle, cx: &App) -> Result<(), super::RunFailure> {
        self.engine.read(cx).run_command(run)
    }

    pub fn screen_text(&self, cx: &App) -> String {
        self.engine.read(cx).snapshot().visible_text()
    }

    /// The last `lines` rows of output, as plain text, for the AI
    /// assistant: history and screen, not just what is in view.
    pub fn recent_text(&self, lines: usize, cx: &App) -> crate::terminal::TerminalText {
        self.engine.read(cx).recent_text(lines)
    }

    /// Copy what is selected, and say whether anything was. The status bar
    /// tells how many characters went.
    pub fn copy_selection(&self, cx: &mut Context<Self>) -> bool {
        let Some(text) = self
            .engine
            .read(cx)
            .selection_text()
            .filter(|text| !text.is_empty())
        else {
            return false;
        };
        let count = super::character_count(&text);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.emit(TerminalEvent::Copied(count));
        true
    }

    /// Select all the text, the scrollback with it. With 选中复制 on, it
    /// goes to the clipboard, as what the mouse selects does.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selecting = false;
        self.engine.update(cx, |engine, cx| engine.select_all(cx));
        if TerminalInteraction::current(cx).copy_on_select {
            self.copy_selection(cx);
        }
    }

    pub fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if !self.engine.read(cx).lifecycle().accepts_input() {
            return;
        }
        let Some(input) = cx.read_from_clipboard().as_ref().and_then(pasted) else {
            return;
        };
        self.send_input(input, cx);
    }

    /// Put `command` on the shell's input line, with `replace` in place of
    /// what is typed there, and with `run` run it; see
    /// [`TerminalEngine::enter_command`].
    pub fn enter_command(
        &mut self,
        command: &str,
        run: bool,
        replace: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let delay = self.send_delay;
        // Lines not run go on the line only as a bracketed paste, at once.
        if delay.is_none() || (!run && command.contains('\n')) {
            self.engine.read(cx).enter_command(command, run, replace)?;
        } else {
            self.engine.read(cx).takes_command()?;
            let mut steps = Vec::new();
            if replace {
                steps.push((0, b"\x05\x15".to_vec()));
            }
            let text = if run {
                format!("{command}\n")
            } else {
                command.to_owned()
            };
            steps.extend(delayed_steps(&text, delay));
            self.send_spread(steps, cx);
        }
        self.selecting = false;
        self.scroll_accumulator.reset();
        self.cursor_visible = true;
        cx.notify();
        Ok(())
    }

    /// Add the owner's items to the terminal's own in the context menu.
    /// Have the Backspace key send what `backspace` says, as the host does.
    pub fn set_backspace(&mut self, backspace: Backspace) {
        self.backspace = backspace;
    }

    /// Send pastes and commands with the waits `delay` says, as the host
    /// does.
    pub fn set_send_delay(&mut self, delay: SendDelay) {
        self.send_delay = delay;
    }

    /// Send `steps` in order, each after its wait, while the terminal takes
    /// input.
    fn send_spread(&mut self, steps: Vec<(u64, Vec<u8>)>, cx: &mut Context<Self>) {
        self.sending = Some(cx.spawn(async move |this, cx| {
            for (wait, bytes) in steps {
                if wait > 0 {
                    cx.background_executor()
                        .timer(Duration::from_millis(wait))
                        .await;
                }
                let sent = this.update(cx, |this, cx| {
                    let takes = this.lifecycle(cx).accepts_input();
                    if takes {
                        this.engine.read(cx).send_user_input(bytes);
                    }
                    takes
                });
                if !sent.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    pub fn set_menu_items(&mut self, items: TerminalMenuItems) {
        self.menu_items = Some(items);
    }

    /// Tell of files dropped on the terminal ([`TerminalEvent::FilesDropped`]),
    /// which a remote terminal uploads with ZMODEM, instead of pasting their
    /// paths as a local terminal does.
    pub fn take_dropped_files(&mut self) {
        self.takes_dropped_files = true;
    }

    /// Files dropped on the terminal: told of, or their paths pasted as
    /// the shell reads them, as Terminal.app and Windows Terminal do (issue
    /// #181). The terminal takes the focus, so typing goes on there.
    fn drop_files(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if self.takes_dropped_files {
            cx.emit(TerminalEvent::FilesDropped(paths.paths().to_vec()));
            return;
        }
        if paths.paths().is_empty() {
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.send_input(TerminalInput::Paste(dropped_paths(paths.paths())), cx);
    }

    /// See [`TerminalEngine::zmodem_reply`].
    pub fn zmodem_reply(&self, reply: ZmodemReply, cx: &App) {
        self.engine.read(cx).zmodem_reply(reply);
    }

    /// See [`TerminalEngine::start_modem`].
    pub fn start_modem(&self, transfer: ModemTransfer, cx: &App) -> Result<(), SharedString> {
        self.engine.read(cx).start_modem(transfer)
    }

    /// See [`TerminalEngine::upload_dropped`].
    pub fn upload_dropped(
        &mut self,
        files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        self.engine.read(cx).upload_dropped(files)?;
        self.selecting = false;
        self.scroll_accumulator.reset();
        self.cursor_visible = true;
        cx.notify();
        Ok(())
    }

    /// Whether the terminal is being recorded (录制当前终端).
    pub fn is_recording(&self, cx: &App) -> bool {
        self.engine.read(cx).recording().is_some()
    }

    /// Record what the terminal shows from now on into `file`, at `path`:
    /// see [`TerminalEngine::start_recording`].
    pub fn start_recording(
        &mut self,
        path: PathBuf,
        file: File,
        cx: &mut Context<Self>,
    ) -> io::Result<(u64, RecordingOutcome)> {
        self.recording_lit = true;
        self.engine
            .update(cx, |engine, cx| engine.start_recording(path, file, cx))
    }

    pub fn stop_recording(&mut self, cx: &mut Context<Self>) {
        self.engine
            .update(cx, |engine, cx| engine.stop_recording(cx));
    }

    /// The recording numbered `id` could not go on: its file could not be
    /// written.
    pub fn recording_failed(&mut self, id: u64, cx: &mut Context<Self>) {
        self.engine
            .update(cx, |engine, cx| engine.recording_failed(id, cx));
    }

    /// Clear the screen and the scrollback, keeping the prompt line.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.selecting = false;
        self.scroll_accumulator.reset();
        self.engine
            .update(cx, |engine, cx| engine.clear_keeping_prompt(cx));
    }

    /// A page of the scrollback, as the wheel scrolls it (issue #148).
    /// False in a full-screen program, which has none: the key is its.
    pub fn scroll_page(&mut self, up: bool, cx: &mut Context<Self>) -> bool {
        if self.engine.read(cx).mode().contains(TermMode::ALT_SCREEN) {
            return false;
        }
        // The text under the pointer moves on.
        self.hover_link(None, cx);
        self.engine
            .update(cx, |engine, cx| engine.scroll_page(up, cx));
        true
    }

    /// Open the find bar and put the cursor in it. An open bar selects its
    /// query again. A selection, when there is one, becomes the query.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self
            .engine
            .read(cx)
            .selection_text()
            .filter(|text| !text.is_empty() && !text.contains('\n'));
        let input = match &self.find {
            Some(find) => find.input.clone(),
            None => {
                let input = cx.new(|cx| {
                    InputState::new(window, cx).placeholder(t!("terminal.find.placeholder"))
                });
                let subscription = cx.subscribe_in(
                    &input,
                    window,
                    |this, _, event: &InputEvent, _, cx| match event {
                        InputEvent::Change => this.schedule_find(cx),
                        InputEvent::PressEnter { shift, .. } => {
                            let direction = if *shift {
                                SearchDirection::Up
                            } else {
                                SearchDirection::Down
                            };
                            this.step_find(direction, cx);
                        }
                        _ => {}
                    },
                );
                self.find = Some(FindBar {
                    input: input.clone(),
                    pending: None,
                    _subscription: subscription,
                });
                input
            }
        };
        if let Some(query) = selection {
            input.update(cx, |input, cx| input.set_value(query, window, cx));
            self.run_find(cx);
        }
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    /// Whether its find bar is open.
    pub fn is_finding(&self) -> bool {
        self.find.is_some()
    }

    /// Focus the next match up or down. A query still being typed is searched
    /// first, and that search picks the match to focus.
    pub fn step_find(&mut self, direction: SearchDirection, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        if find.pending.take().is_some() {
            self.run_find(cx);
            return;
        }
        self.engine
            .update(cx, |engine, cx| engine.step_search(direction, cx));
    }

    /// Close the find bar, drop its highlights and hand the keyboard back to
    /// the terminal.
    pub fn dismiss_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_none() {
            return;
        }
        self.engine.update(cx, |engine, cx| engine.clear_search(cx));
        self.focus(window, cx);
        cx.notify();
    }

    fn schedule_find(&mut self, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        find.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FIND_DEBOUNCE).await;
            _ = this.update(cx, |this, cx| this.run_find(cx));
        }));
    }

    fn run_find(&mut self, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        find.pending = None;
        let query = find.input.read(cx).value();
        self.engine
            .update(cx, |engine, cx| engine.set_search_query(&query, cx));
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ended_action = match ended_key(event, &self.lifecycle(cx)) {
            Some(EndedKey::Reconnect) => self.reconnect_action.as_ref(),
            Some(EndedKey::Close) => self.close_action.as_ref(),
            None => None,
        };
        if self.focus_handle.is_focused(window)
            && !self.reconnect_pending
            && let Some(action) = ended_action
        {
            // Dispatch is deferred. Latch immediately so queued key events cannot
            // restart this connection twice before its lifecycle becomes Starting.
            self.reconnect_pending = true;
            window.dispatch_action(action.boxed_clone(), cx);
            cx.stop_propagation();
            return;
        }
        if self.send_input(TerminalInput::Key(event.keystroke.clone()), cx) {
            cx.stop_propagation();
        }
    }

    fn resize(&mut self, size: TerminalSize, cx: &mut Context<Self>) {
        if size == self.requested_size {
            return;
        }
        self.requested_size = size;
        self.scroll_accumulator.reset();
        self.engine.update(cx, |engine, cx| engine.resize(size, cx));
    }

    /// The wheel. `cell` is the one under the pointer, nearest when it is
    /// off the grid, and `side` which half of it.
    fn scroll(
        &mut self,
        delta: ScrollDelta,
        line_height: Pixels,
        cell: (usize, usize),
        side: Side,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let mode = self.engine.read(cx).mode();
        // Shift scrolls the history even while the program has the mouse.
        let target = if mode.intersects(TermMode::MOUSE_MODE) && !modifiers.shift {
            ScrollTarget::Report
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            ScrollTarget::AlternateScreen
        } else {
            ScrollTarget::History
        };
        let lines = self.scroll_accumulator.consume(delta, line_height, target);
        if lines == 0 {
            return;
        }
        // The text under the pointer moves on.
        self.hover_link(None, cx);
        if target == ScrollTarget::Report {
            let button = if lines > 0 {
                ReportButton::WheelUp
            } else {
                ReportButton::WheelDown
            };
            for _ in 0..lines.unsigned_abs().min(12) {
                self.report_mouse(button, ReportKind::Press, cell, modifiers, cx);
            }
        } else if target == ScrollTarget::AlternateScreen {
            let sequence = if lines > 0 { b"\x1bOA" } else { b"\x1bOB" };
            for _ in 0..lines.unsigned_abs().min(12) {
                self.engine.read(cx).write(sequence.to_vec());
            }
        } else if self.selecting {
            // Dragging, the selection follows the pointer into the text
            // that scrolls under it.
            self.select_anew(cx);
            self.engine.update(cx, |engine, cx| {
                engine.scroll_selection(lines, cell.1, Column(cell.0), side, cx)
            });
        } else {
            self.engine
                .update(cx, |engine, cx| engine.scroll(lines, cx));
        }
    }

    /// The left button went down over text the mouse selects. With Shift,
    /// what is selected, or the last click, goes on to the pointer, however
    /// far the view has scrolled since, as in Xshell (issue #233).
    ///
    /// Under a program that has the mouse, Shift and a drag are the only way
    /// to select, so there a drag selects anew, and only letting go where
    /// the button went down takes the selection on.
    fn press_selection(
        &mut self,
        event: &MouseDownEvent,
        point: TerminalPoint,
        side: Side,
        cx: &mut Context<Self>,
    ) {
        let engine = self.engine.read(cx);
        let program_has_mouse = engine.mode().intersects(TermMode::MOUSE_MODE);
        let single = event.click_count < 2;
        if event.modifiers.shift
            && !event.modifiers.alt
            && (single || !program_has_mouse)
            && engine.selection_started()
        {
            self.selecting = true;
            self.shift_press = program_has_mouse.then_some(ShiftPress {
                position: event.position,
                point,
                side,
            });
            if !program_has_mouse {
                self.update_selection(point, side, cx);
            }
            return;
        }
        let selection_type = match event.click_count {
            2 => SelectionType::Semantic,
            count if count >= 3 => SelectionType::Lines,
            // Alt (Option on a Mac) selects a rectangle, as in PuTTY,
            // Windows Terminal and Terminal.app (issue #186). A program
            // using the mouse still hears an Alt click: Shift takes the
            // mouse back, as always.
            _ if event.modifiers.alt => SelectionType::Block,
            _ => SelectionType::Simple,
        };
        self.start_selection(point, side, selection_type, cx);
    }

    /// What Shift went down on turned out to be a drag: a new selection from
    /// there.
    fn select_anew(&mut self, cx: &mut Context<Self>) {
        if let Some(press) = self.shift_press.take() {
            self.start_selection(press.point, press.side, SelectionType::Simple, cx);
        }
    }

    fn start_selection(
        &mut self,
        point: TerminalPoint,
        side: Side,
        selection_type: SelectionType,
        cx: &mut Context<Self>,
    ) {
        self.selecting = true;
        self.shift_press = None;
        self.engine.update(cx, |engine, cx| {
            engine.start_selection(point, side, selection_type, cx)
        });
    }

    fn update_selection(&mut self, point: TerminalPoint, side: Side, cx: &mut Context<Self>) {
        self.engine
            .update(cx, |engine, cx| engine.update_selection(point, side, cx));
    }

    /// The pointer moved while dragging a selection: it ends there, and
    /// held past the top or the bottom (`lines` from `edge_scroll`), the
    /// view scrolls on by steps, taking the selection with it, until the
    /// pointer comes back or lets go.
    fn drag_selection(
        &mut self,
        position: gpui_kit::Point<Pixels>,
        point: TerminalPoint,
        side: Side,
        lines: i32,
        cx: &mut Context<Self>,
    ) {
        if let Some(press) = &self.shift_press {
            // A hand is never quite still while it clicks.
            if (position - press.position).magnitude() < SHIFT_DRAG_THRESHOLD {
                return;
            }
            self.select_anew(cx);
        }
        self.update_selection(point, side, cx);
        if lines == 0 {
            self.stop_edge_scroll();
            return;
        }
        self.edge_scroll = Some((lines, point.column, side));
        if self.edge_scroll_task.is_some() {
            return;
        }
        self.edge_scroll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EDGE_SCROLL_INTERVAL).await;
                let Ok(true) = this.update(cx, |this, cx| this.step_edge_scroll(cx)) else {
                    break;
                };
            }
        }));
    }

    /// One step of a drag held past the edge; whether to go on.
    fn step_edge_scroll(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((lines, column, side)) = self.edge_scroll.filter(|_| self.selecting) else {
            self.stop_edge_scroll();
            return false;
        };
        // The row at the edge the pointer is past.
        let row = if lines > 0 { 0 } else { usize::MAX };
        self.engine.update(cx, |engine, cx| {
            engine.scroll_selection(lines, row, column, side, cx)
        });
        true
    }

    fn stop_edge_scroll(&mut self) {
        self.edge_scroll = None;
        self.edge_scroll_task = None;
    }

    /// The mouse let go of a selection. With 选中复制 on, what it took in
    /// goes to the clipboard; a click that selected nothing leaves it be.
    fn finish_selection(&mut self, cx: &mut Context<Self>) {
        self.selecting = false;
        self.stop_edge_scroll();
        if TerminalInteraction::current(cx).copy_on_select {
            self.copy_selection(cx);
        }
    }

    /// Tell the program of the mouse, if it asked to hear of it. Shift keeps
    /// the mouse for selecting text, unless a reported button is down.
    /// Whether the program was told.
    fn report_mouse(
        &mut self,
        button: ReportButton,
        kind: ReportKind,
        cell: (usize, usize),
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        let mode = self.engine.read(cx).mode();
        let held = self.reported_button.is_some();
        if (modifiers.shift && !held) || !mouse::wants(mode, kind, held) {
            return false;
        }
        let button = match kind {
            ReportKind::Motion if self.reported_cell == Some(cell) => return true,
            ReportKind::Motion => self.reported_button.unwrap_or(ReportButton::None),
            _ => button,
        };
        let report = MouseReport {
            button,
            kind,
            column: cell.0,
            row: cell.1,
            alt: modifiers.alt,
            control: modifiers.control,
        };
        if let Some(bytes) = mouse::encode(report, mode) {
            self.engine.read(cx).write(bytes);
        }
        self.reported_cell = Some(cell);
        if kind == ReportKind::Press
            && matches!(
                button,
                ReportButton::Left | ReportButton::Middle | ReportButton::Right
            )
        {
            self.reported_button = Some(button);
        }
        true
    }

    /// A button went up: the program hears of it if it heard it go down.
    fn release_mouse(
        &mut self,
        button: ReportButton,
        cell: (usize, usize),
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        if self.reported_button == Some(button) {
            self.report_mouse(button, ReportKind::Release, cell, modifiers, cx);
            self.reported_button = None;
        }
    }

    /// The pointer moved onto a link or off one. Its address shows once the
    /// pointer rests there.
    fn hover_link(&mut self, link: Option<HoveredLink>, cx: &mut Context<Self>) {
        let same = match (&self.hovered_link, &link) {
            (Some(hovered), Some(link)) => hovered.index == link.index && hovered.uri == link.uri,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.link_tooltip = false;
        self.link_tooltip_task = link.as_ref().map(|_| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LINK_TOOLTIP_DELAY).await;
                let _ = this.update(cx, |this, cx| {
                    this.link_tooltip = true;
                    cx.notify();
                });
            })
        });
        self.hovered_link = link;
        cx.notify();
    }

    fn send_user_input(&mut self, bytes: impl Into<Vec<u8>>, cx: &mut Context<Self>) {
        self.send_input(TerminalInput::Bytes(bytes.into()), cx);
    }

    fn send_input(&mut self, input: TerminalInput, cx: &mut Context<Self>) -> bool {
        if !self.receive_input(&input, cx) {
            return false;
        }
        cx.emit(TerminalEvent::Input(TerminalInputEvent::new(
            input,
            self.generation(cx),
        )));
        true
    }

    /// Apply broadcast input without emitting it again. Each terminal encodes
    /// keys and bracketed paste using its own mode; no focus is transferred.
    pub(crate) fn receive_input(&mut self, input: &TerminalInput, cx: &mut Context<Self>) -> bool {
        if !self.lifecycle(cx).accepts_input() {
            return false;
        }
        let bytes = match input {
            TerminalInput::Key(key) => {
                let mode = self.engine.read(cx).mode();
                let Some(bytes) = encode_key(key, mode, self.backspace) else {
                    return false;
                };
                bytes
            }
            TerminalInput::Bytes(bytes) => bytes.clone(),
            TerminalInput::Paste(text) if self.send_delay.is_none() => {
                self.engine.read(cx).paste(text);
                Vec::new()
            }
            TerminalInput::Paste(text) => {
                let steps = delayed_steps(text, self.send_delay);
                self.send_spread(steps, cx);
                Vec::new()
            }
        };
        if !bytes.is_empty() {
            // Typing stops what is still being sent, Ctrl+C above all.
            self.sending = None;
            self.engine.read(cx).send_user_input(bytes);
        }
        self.hover_link(None, cx);
        self.selecting = false;
        self.scroll_accumulator.reset();
        self.cursor_visible = true;
        cx.notify();
        true
    }

    fn prepare_for_user_input(&mut self, cx: &mut Context<Self>) {
        self.selecting = false;
        self.scroll_accumulator.reset();
        self.cursor_visible = true;
        self.engine.read(cx).prepare_for_user_input();
    }

    /// Right-clicking does what 右键行为 says, unless the program asked
    /// for the mouse: the terminal element tells it and stops the click.
    fn right_click(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let action = TerminalInteraction::current(cx).right_click;
        self.click(action, event, window, cx);
    }

    /// Middle-clicking does what 中键行为 says, unless the program asked
    /// for the mouse: the terminal element tells it and stops the click.
    fn middle_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let action = TerminalInteraction::current(cx).middle_click;
        self.click(action, event, window, cx);
    }

    fn click(
        &mut self,
        action: ClickAction,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            ClickAction::Nothing => {}
            ClickAction::Paste => {
                self.focus(window, cx);
                self.paste_clipboard(cx);
            }
            ClickAction::Menu => self.open_context_menu(event, window, cx),
        }
    }

    fn open_context_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus(window, cx);
        let engine = self.engine.read(cx);
        let has_selection = engine.has_selection();
        let lifecycle = engine.lifecycle().clone();
        let can_clear = engine.accepts_clear();
        let recording = engine.recording().is_some();
        let can_transfer = lifecycle.accepts_input() && !engine.transferring();
        let can_paste = lifecycle.accepts_input()
            && cx.read_from_clipboard().as_ref().and_then(pasted).is_some();
        let action_context = self.focus_handle.clone();
        let owner_items = self.menu_items.clone();
        let compose_shown = cx
            .try_global::<ComposePaneShown>()
            .is_some_and(|shown| shown.0);
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = menu
                .action_context(action_context)
                .menu_with_icon_and_disabled(
                    t!("terminal.menu.copy"),
                    Icon::new(IconName::Copy),
                    Box::new(CopyTerminal),
                    !has_selection,
                );
            let menu = match &owner_items {
                Some(items) => (items.copy)(menu, cx),
                None => menu,
            };
            let menu = menu
                .menu_with_icon_and_disabled(
                    t!("terminal.menu.paste"),
                    Icon::new(CatalogIcon::ClipboardPaste),
                    Box::new(PasteTerminal),
                    !can_paste,
                )
                .menu_with_icon(
                    t!("terminal.menu.select_all"),
                    Icon::new(CatalogIcon::SquareDashedText),
                    Box::new(SelectAllTerminal),
                )
                .separator()
                .menu_with_icon(
                    t!("terminal.menu.find"),
                    Icon::new(IconName::Search),
                    Box::new(FindInTerminal),
                )
                .menu_with_icon_and_disabled(
                    t!("terminal.menu.clear"),
                    Icon::new(CatalogIcon::Eraser),
                    Box::new(ClearTerminal),
                    !can_clear,
                )
                .map(|menu| {
                    if recording {
                        // In the red of the recording badge's dot: once it
                        // records, stopping is what the user comes for.
                        let red = cx.theme().danger;
                        menu.menu_element_with_icon(
                            Icon::new(CatalogIcon::CircleStop).text_color(red),
                            Box::new(StopRecordingTerminal),
                            move |_, _| {
                                div()
                                    .text_color(red)
                                    .child(t!("terminal.menu.stop_recording"))
                            },
                        )
                    } else {
                        menu.menu_with_icon(
                            t!("terminal.menu.record"),
                            Icon::new(CatalogIcon::CircleDot),
                            Box::new(RecordTerminal),
                        )
                    }
                })
                // XMODEM and YMODEM have nothing to find in the output, as
                // ZMODEM has: the user starts them once the other end runs
                // its side (issue #108).
                .submenu_with_icon(
                    Some(Icon::new(CatalogIcon::ArrowDownUp)),
                    t!("terminal.menu.transfer"),
                    window,
                    cx,
                    move |menu, _, _| {
                        menu.menu_with_disabled(
                            t!("terminal.menu.send_xmodem"),
                            Box::new(SendWithXmodem),
                            !can_transfer,
                        )
                        .menu_with_disabled(
                            t!("terminal.menu.send_ymodem"),
                            Box::new(SendWithYmodem),
                            !can_transfer,
                        )
                        .separator()
                        .menu_with_disabled(
                            t!("terminal.menu.receive_xmodem"),
                            Box::new(ReceiveWithXmodem),
                            !can_transfer,
                        )
                        .menu_with_disabled(
                            t!("terminal.menu.receive_ymodem"),
                            Box::new(ReceiveWithYmodem),
                            !can_transfer,
                        )
                    },
                )
                .menu_with_check(
                    t!("terminal.menu.compose"),
                    compose_shown,
                    Box::new(ToggleComposePane),
                );
            match &owner_items {
                Some(items) => (items.commands)(menu.separator(), &lifecycle),
                None => menu,
            }
        });
        let terminal = cx.weak_entity();
        let subscription = window.subscribe(&menu, cx, move |_, _: &DismissEvent, _, cx| {
            _ = terminal.update(cx, |terminal, cx| {
                terminal.context_menu = None;
                terminal.context_menu_subscription = None;
                cx.notify();
            });
        });
        menu.focus_handle(cx).focus(window, cx);
        self.context_menu = Some((menu, event.position));
        self.context_menu_subscription = Some(subscription);
        cx.notify();
    }

    /// Keep what was painted, and say whether to tell the input method
    /// where the cursor is now: when the terminal has the keys (`typing`)
    /// and the cursor moved, or the keys just came here.
    ///
    /// On X11 GPUI tells it only when the window gets the focus and as a
    /// composition changes, and fcitx5 over XIM shows the composition in its
    /// own window without telling of it: the candidates came up wherever
    /// the cursor was when the window got the focus (issue #72).
    fn set_viewport(
        &mut self,
        viewport: TerminalViewport,
        ime_cursor_bounds: Bounds<Pixels>,
        typing: bool,
    ) -> bool {
        self.viewport = Some(viewport);
        self.ime_cursor_bounds = Some(ime_cursor_bounds);
        let reported = typing.then_some(ime_cursor_bounds);
        let moved = typing && self.ime_reported != reported;
        self.ime_reported = reported;
        moved
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        // Not composing: the screen, for Look Up. Input methods ask while
        // composing, and then get the composition as before.
        if self.marked_text.is_empty() && !range.is_empty() {
            let (text, range) = ScreenText::of(&self.engine.read(cx).snapshot()).text(range);
            adjusted_range.replace(range);
            return Some(text);
        }
        let length = self.marked_text.encode_utf16().count();
        adjusted_range.replace(0..length);
        Some(self.marked_text.clone())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.marked_selection.clone(),
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked_text.is_empty()).then(|| 0..self.marked_text.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked_text.clear();
        self.marked_selection = 0..0;
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = pasted(&item) {
            self.send_input(input, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked_text.clear();
        self.marked_selection = 0..0;
        self.send_user_input(text.as_bytes().to_vec(), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prepare_for_user_input(cx);
        self.marked_text = new_text.to_owned();
        let length = new_text.encode_utf16().count();
        self.marked_selection = new_selected_range.unwrap_or(length..length);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // Input methods place their candidates by an empty range: those
        // keep the cursor. A range of text is on screen, for Look Up.
        if self.marked_text.is_empty()
            && !range.is_empty()
            && let Some(viewport) = self.viewport
        {
            let screen = ScreenText::of(&self.engine.read(cx).snapshot());
            let (column, row, width) = screen.cell_of(range.start)?;
            let end = match screen.cell_of(range.end - 1) {
                Some((last, last_row, last_width)) if last_row == row => last + last_width,
                _ => column + width,
            };
            return Some(viewport.geometry.cell_bounds(column, row, end - column));
        }
        self.ime_cursor_bounds
            .or_else(|| self.viewport.map(|viewport| viewport.cursor_bounds))
    }

    fn character_index_for_point(
        &mut self,
        point: gpui_kit::Point<Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        if self.marked_text.is_empty() {
            let (column, row) = self.viewport?.cell_at(point)?;
            return ScreenText::of(&self.engine.read(cx).snapshot()).index_at(column, row);
        }
        Some(self.marked_selection.end)
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.marked_text.encode_utf16().count())
    }

    fn accepts_text_input(&self, _: &mut Window, cx: &mut Context<Self>) -> bool {
        self.engine.read(cx).lifecycle().accepts_input()
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.engine.read(cx).snapshot();
        let recording = self
            .engine
            .read(cx)
            .recording()
            .map(|path| SharedString::from(path.display().to_string()));
        let font = TerminalFont::current(cx);
        let scrollback = ScrollbackHandle::new(
            self.engine.read(cx).scrollback(),
            &snapshot,
            font.row_height(window),
        );
        let view = cx.entity();
        let context_menu = self.context_menu.clone();
        let element = TerminalElement {
            view: view.clone(),
            snapshot,
            focus_handle: self.focus_handle.clone(),
            cursor_visible: self.cursor_visible,
            marked_text: self.marked_text.clone(),
            marked_selection: self.marked_selection.clone(),
            requested_size: self.requested_size,
        };

        let terminal = div()
            .id(self.element_id.clone())
            .test_support()
            .key_context(TERMINAL_KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .font_family(font.family(cx))
            .text_size(font.size)
            .aria_label((self.label)(cx))
            .on_action(cx.listener(|this, _: &SendTab, _, cx| {
                this.send_user_input(vec![b'\t'], cx);
            }))
            .on_action(cx.listener(|this, _: &SendBackTab, _, cx| {
                this.send_user_input(b"\x1b[Z".to_vec(), cx);
            }))
            // The selection stays, and with none the key goes on to
            // `on_key_down`, which sends it to the program.
            .on_action(cx.listener(|this, _: &CopyIfSelected, _, cx| {
                if !this.copy_selection(cx) {
                    cx.propagate();
                }
            }))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_click))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::middle_click))
            .on_drop(cx.listener(Self::drop_files))
            .child(element)
            .when_some(context_menu, |terminal, (menu, position)| {
                terminal.child(
                    deferred(
                        anchored()
                            .position(position)
                            .snap_to_window_with_margin(px(8.))
                            .child(menu),
                    )
                    .with_priority(gpui_kit::base::POPUP_PRIORITY),
                )
            })
            // Below the pointer, so the pointer stays on the link.
            .when_some(
                self.hovered_link.clone().filter(|_| self.link_tooltip),
                |terminal, link| {
                    terminal.child(
                        deferred(
                            anchored()
                                .position(link.position + point(px(0.), px(20.)))
                                .snap_to_window_with_margin(px(8.))
                                .child(link_tooltip(link.uri, window, cx)),
                        )
                        .with_priority(1),
                    )
                },
            );

        // The find bar is the terminal's sibling, not its child: keys typed
        // into it must not bubble to the terminal's key handler, which would
        // send them to the shell (and Tab would hit `SendTab`).
        let background = TerminalColors::current(cx).background();
        div()
            .relative()
            .size_full()
            .p_2()
            // The margin and the part of a cell the grid does not fill are
            // the terminal's too.
            .bg(background)
            // Under the grid, which leaves its cells of the theme's color
            // out while there is a picture.
            .when_some(TerminalBackground::current(cx), |container, picture| {
                container.children(TerminalBackground::layers(picture, background))
            })
            // An I-beam over the text, as in other terminals; the scrollbar
            // and a link under the open key set their own pointer over it.
            .cursor_text()
            .child(terminal)
            // Over the whole margin, so the thumb lies mostly beside the text.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(
                        canvas(
                            {
                                let scrollback = scrollback.clone();
                                move |bounds, _, _| scrollback.set_viewport(bounds)
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .child(Scrollbar::vertical(&scrollback).id("terminal-scrollbar")),
            )
            // The find bar and the recording's badge share the top right
            // corner, the badge below the bar.
            .when(self.find.is_some() || recording.is_some(), |container| {
                container.child(
                    v_flex()
                        .absolute()
                        .top_2()
                        .right_4()
                        .items_end()
                        .gap_1()
                        .when_some(self.find.as_ref(), |corner, find| {
                            corner.child(self.render_find_bar(find, cx))
                        })
                        .when_some(recording, |corner, path| {
                            corner.child(self.render_recording_badge(path, cx))
                        }),
                )
            })
    }
}

/// Where a link leads and how to open it: the address may not be its text.
fn link_tooltip(uri: SharedString, window: &mut Window, cx: &mut App) -> AnyView {
    Tooltip::element(move |_, cx| {
        v_flex()
            .id("terminal-link-tooltip")
            .test_support()
            .aria_label(uri.clone())
            .max_w(rems(32.))
            .child(uri.clone())
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("terminal.link.open_hint", key = OPEN_LINK_KEY)),
            )
    })
    .build(window, cx)
}

impl TerminalView {
    /// 录制中, while the terminal is recorded: a dot that blinks as a
    /// recorder's light, and the file it goes into on hover.
    fn render_recording_badge(&self, path: SharedString, cx: &App) -> impl IntoElement {
        let label = t!("terminal.recording.badge");
        h_flex()
            .id("terminal-recording")
            .test_support()
            .aria_label(label.clone())
            // Over the text, like the find bar: a click here selects
            // nothing underneath.
            .occlude()
            .gap_1p5()
            .px_2()
            .py_0p5()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .shadow_md()
            .text_xs()
            .text_color(cx.theme().popover_foreground)
            .tooltip(move |window, cx| {
                Tooltip::new(t!("terminal.recording.file", path = path.clone())).build(window, cx)
            })
            .child(
                div()
                    .size_2()
                    .rounded_full()
                    .bg(cx.theme().danger)
                    .when(!self.recording_lit, |dot| dot.opacity(0.3)),
            )
            .child(label)
    }

    fn render_find_bar(&self, find: &FindBar, cx: &App) -> impl IntoElement {
        let has_query = !find.input.read(cx).value().is_empty();
        let position = self
            .engine
            .read(cx)
            .search_position()
            .filter(|_| has_query && find.pending.is_none());
        let navigate = position.is_some_and(|position| position.total() > 0);
        h_flex()
            .key_context(TERMINAL_FIND_KEY_CONTEXT)
            // Keep the terminal underneath from taking clicks on the bar,
            // which would move focus and start a selection there.
            .occlude()
            .w_80()
            .gap_1()
            .p_1()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .shadow_md()
            .child(
                Input::new(&find.input)
                    .id("terminal-find")
                    .small()
                    .appearance(false)
                    .prefix(Icon::new(IconName::Search).small()),
            )
            .when_some(position, |bar, position| {
                let label = position.label();
                bar.child(
                    div()
                        .id("terminal-find-count")
                        .test_support()
                        .aria_label(label.clone())
                        .flex_none()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(label),
                )
            })
            .child(
                Button::new("terminal-find-previous")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronUp)
                    .tooltip(t!("terminal.find.previous"))
                    .disabled(!navigate)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(FindPreviousInTerminal), cx)
                    }),
            )
            .child(
                Button::new("terminal-find-next")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronDown)
                    .tooltip(t!("terminal.find.next"))
                    .disabled(!navigate)
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(FindNextInTerminal), cx)
                    }),
            )
            .child(
                Button::new("terminal-find-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip(t!("terminal.find.close"))
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(DismissTerminalFind), cx)
                    }),
            )
    }
}

struct TerminalElement {
    view: Entity<TerminalView>,
    snapshot: TerminalSnapshot,
    focus_handle: FocusHandle,
    cursor_visible: bool,
    marked_text: String,
    marked_selection: Range<usize>,
    requested_size: TerminalSize,
}

struct TerminalPaintState {
    hitbox: Hitbox,
    viewport: TerminalViewport,
    lines: Vec<ShapedLine>,
    backgrounds: Vec<PaintQuad>,
    /// Box drawing and blocks, each clipped to its cell.
    drawn: Vec<(Bounds<Pixels>, PaintQuad)>,
    preedit: Vec<PreeditPaintCell>,
    cursor: Option<PaintQuad>,
    ime_cursor_bounds: Bounds<Pixels>,
}

struct PreeditPaintCell {
    bounds: Bounds<Pixels>,
    line: ShapedLine,
    background: PaintQuad,
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = TerminalPaintState;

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
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let bounds = window.pixel_snap_bounds(bounds);
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let cell_width = font::cell_width(text_style.font(), font_size, window);
        let line_height = TerminalFont::current(cx).row_height(window);
        let columns = ((bounds.size.width / cell_width).floor() as usize).max(2);
        let rows = ((bounds.size.height / line_height).floor() as usize).max(1);
        let requested_size = TerminalSize::new(
            columns,
            rows,
            cell_width.as_f32().round().clamp(1., u16::MAX as f32) as u16,
            line_height.as_f32().round().clamp(1., u16::MAX as f32) as u16,
        );
        if requested_size != self.requested_size {
            let terminal = self.view.clone();
            cx.defer(move |cx| {
                terminal.update(cx, |terminal, cx| terminal.resize(requested_size, cx));
            });
        }

        let palette = TerminalPalette::new(cx);
        // With a picture behind the terminal, a run of the theme's own
        // background is left out to let it show; the veil over it has that
        // color already.
        let left_out = TerminalBackground::current(cx).map(|_| palette.background);
        let geometry = TerminalGeometry {
            bounds,
            cell_width,
            line_height,
        };
        // The link under the pointer, lit a little brighter.
        let hovered_link = screen_cell(
            &geometry,
            self.snapshot.columns,
            self.snapshot.rows,
            window.mouse_position(),
        )
        .and_then(|(column, row)| {
            self.snapshot
                .cells
                .get(row * self.snapshot.columns + column)?
                .link
        });
        let scale = window.scale_factor();
        let metrics = CellMetrics::new(cell_width, line_height, font_size, scale);
        let mut lines = Vec::with_capacity(self.snapshot.rows);
        let mut backgrounds = Vec::new();
        let mut drawn = Vec::new();
        for (row_index, row) in self
            .snapshot
            .cells
            .chunks(self.snapshot.columns)
            .enumerate()
        {
            let mut text = String::new();
            let mut runs = Vec::new();
            let mut background_start = 0;
            let mut background_color = None;

            for (column, cell) in row.iter().enumerate() {
                let (foreground, background) = palette.cell_colors(
                    cell.foreground,
                    cell.background,
                    cell.flags,
                    &self.snapshot.colors,
                );
                let cell_background = if cell.selected {
                    palette.selection
                } else {
                    match cell.search {
                        SearchMark::Focused => cx.theme().warning,
                        SearchMark::Match => cx.theme().warning.opacity(0.35),
                        SearchMark::None => background,
                    }
                };
                if column == 0 {
                    background_color = Some(cell_background);
                } else if background_color != Some(cell_background) {
                    push_background(
                        &mut backgrounds,
                        geometry,
                        background_start..column,
                        row_index,
                        background_color.unwrap_or(palette.background),
                        left_out,
                    );
                    background_start = column;
                    background_color = Some(cell_background);
                }

                let character = painted_cell_text(&cell.character, cell.flags);
                let font = terminal_font(text_style.font(), cell.flags);
                // A rule's color, dimmed as the program dimmed the text.
                let highlight = cell.highlight.map(|highlight| {
                    let color = highlight.hsla();
                    if cell.flags.contains(Flags::DIM) {
                        color.opacity(0.66)
                    } else {
                        color
                    }
                });
                // Links always show as links, blue whatever color the
                // program gave them.
                let link = cell
                    .link
                    .map(|link| palette.link(hovered_link == Some(link)));
                // A rule colors a link's text too; the underline still says
                // it is one.
                let text_color = highlight.or(link).unwrap_or(foreground);
                let color = if cell.selected {
                    palette.foreground
                } else if cell.search == SearchMark::Focused {
                    cx.theme().warning_foreground
                } else {
                    text_color
                };
                // Drawn here, a space in the line keeps the cell.
                let mut characters = character.chars();
                let shapes = match (characters.next(), characters.next()) {
                    (Some(character), None) => box_drawing::shapes(character, metrics),
                    _ => None,
                };
                let character = match shapes {
                    Some(shapes) => {
                        let cell = geometry.cell_bounds(column, row_index, 1);
                        drawn.extend(
                            box_drawing::quads(&shapes, cell.origin, scale, color)
                                .map(|quad| (cell, quad)),
                        );
                        " "
                    }
                    None => character,
                };
                let len = character.len();
                text.push_str(character);
                runs.push(TextRun {
                    len,
                    font,
                    color,
                    background_color: None,
                    underline: match link {
                        Some(color) => Some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(color),
                            wavy: false,
                        }),
                        None => {
                            cell.flags
                                .intersects(Flags::ALL_UNDERLINES)
                                .then_some(UnderlineStyle {
                                    thickness: px(1.),
                                    color: Some(text_color),
                                    wavy: cell.flags.contains(Flags::UNDERCURL),
                                })
                        }
                    },
                    strikethrough: cell.flags.contains(Flags::STRIKEOUT).then_some(
                        StrikethroughStyle {
                            thickness: px(1.),
                            color: Some(text_color),
                        },
                    ),
                });
            }
            push_background(
                &mut backgrounds,
                geometry,
                background_start..row.len(),
                row_index,
                background_color.unwrap_or(palette.background),
                left_out,
            );
            let line = window.text_system().shape_line(
                text.into(),
                font_size,
                &runs,
                // `force_width` is the width of one glyph cell, not the maximum
                // width of the complete line. Passing the row width here sends
                // every character after the first one towards the right edge.
                Some(cell_width),
            );
            lines.push(line);
        }

        let cursor_bounds = geometry.cell_bounds(
            self.snapshot
                .cursor_column
                .min(self.snapshot.columns.saturating_sub(1)),
            self.snapshot
                .cursor_row
                .unwrap_or_default()
                .min(self.snapshot.rows.saturating_sub(1)),
            1,
        );
        let viewport = TerminalViewport {
            geometry,
            columns: self.snapshot.columns,
            rows: self.snapshot.rows,
            display_offset: self.snapshot.display_offset,
            cursor_bounds,
        };
        let (preedit, ime_cursor_bounds) = build_preedit(
            &self.marked_text,
            self.marked_selection.clone(),
            self.snapshot.cursor_column,
            self.snapshot.cursor_row,
            viewport,
            text_style.font(),
            font_size,
            &palette,
            palette.selection,
            window,
        );
        let cursor = self
            .snapshot
            .cursor_row
            .filter(|_| {
                self.marked_text.is_empty()
                    && self.cursor_visible
                    && self.focus_handle.is_focused(window)
            })
            .and_then(|_| cursor_quad(cursor_bounds, self.snapshot.cursor_shape, &palette));

        TerminalPaintState {
            hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
            viewport,
            lines,
            backgrounds,
            drawn,
            preedit,
            cursor,
            ime_cursor_bounds,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        state: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.handle_input(
            &self.focus_handle,
            RepeatingKeys(ElementInputHandler::new(bounds, self.view.clone())),
            cx,
        );
        let view = self.view.clone();
        let viewport = state.viewport;
        let ime_cursor_bounds = state.ime_cursor_bounds;
        let typing = self.focus_handle.is_focused(window) && window.is_window_active();
        if view.update(cx, |view, _| {
            view.set_viewport(viewport, ime_cursor_bounds, typing)
        }) {
            window.invalidate_character_coordinates();
        }

        let mask = ContentMask { bounds };
        window.with_content_mask(Some(mask), |window| {
            for background in state.backgrounds.drain(..) {
                window.paint_quad(background);
            }
            for (row, line) in state.lines.iter().enumerate() {
                let _ = line.paint(
                    point(
                        bounds.left(),
                        bounds.top() + state.viewport.geometry.line_height * row as f32,
                    ),
                    state.viewport.geometry.line_height,
                    TextAlign::Left,
                    Some(bounds.size.width),
                    window,
                    cx,
                );
            }
            for (cell, quad) in state.drawn.drain(..) {
                window.with_content_mask(Some(ContentMask { bounds: cell }), |window| {
                    window.paint_quad(quad)
                });
            }
            for cell in state.preedit.drain(..) {
                window.paint_quad(cell.background);
                let _ = cell.line.paint(
                    cell.bounds.origin,
                    cell.bounds.size.height,
                    TextAlign::Left,
                    Some(cell.bounds.size.width),
                    window,
                    cx,
                );
            }
            if let Some(cursor) = state.cursor.take() {
                window.paint_quad(cursor);
            }
        });

        let hitbox = state.hitbox.clone();
        let view = self.view.clone();
        let viewport = state.viewport;
        let links = Rc::new(ScreenLinks::new(&self.snapshot));

        // A hand over a link while the key that opens it is held; pressing
        // or letting go of the key changes it at once.
        let pointer_on_link = hitbox.is_hovered(window)
            && viewport
                .cell_at(window.mouse_position())
                .and_then(|cell| links.at(cell))
                .is_some();
        if pointer_on_link {
            if opens_links(&window.modifiers()) {
                window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
            }
            let view = view.clone();
            window.on_modifiers_changed(move |_, _, cx| view.update(cx, |_, cx| cx.notify()));
        }

        // A click opens a link with ⌘ held; otherwise it goes to the program
        // that asked for the mouse, or selects text. The program hears the
        // middle and the right button too, as in xterm; when it does not,
        // they go on to 中键行为 and 右键行为.
        window.on_mouse_event({
            let (hitbox, view, links) = (hitbox.clone(), view.clone(), links.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if !phase.bubble() || !hitbox.is_hovered(window) {
                    return;
                }
                let Some(cell) = viewport.cell_at(event.position) else {
                    return;
                };
                let button = match event.button {
                    MouseButton::Left => ReportButton::Left,
                    MouseButton::Middle => ReportButton::Middle,
                    MouseButton::Right => ReportButton::Right,
                    _ => return,
                };
                if button == ReportButton::Left
                    && opens_links(&event.modifiers)
                    && let Some((_, uri)) = links.at(cell)
                {
                    cx.open_url(uri);
                    view.update(cx, |view, cx| view.hover_link(None, cx));
                    cx.stop_propagation();
                    return;
                }
                let reported = view.update(cx, |view, cx| {
                    view.focus(window, cx);
                    view.report_mouse(button, ReportKind::Press, cell, event.modifiers, cx)
                });
                if reported {
                    cx.stop_propagation();
                } else if button == ReportButton::Left {
                    let (point, side) = viewport.grid_point(event.position);
                    view.update(cx, |view, cx| view.press_selection(event, point, side, cx));
                    cx.stop_propagation();
                }
            }
        });

        // The link under the pointer, for its tooltip; and motion, for a
        // program that asked for it. A drag that leaves the terminal is
        // reported at its edge.
        window.on_mouse_event({
            let (hitbox, view, links) = (hitbox.clone(), view.clone(), links.clone());
            move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let cell = hitbox
                    .is_hovered(window)
                    .then(|| viewport.cell_at(event.position))
                    .flatten();
                let link = cell
                    .and_then(|cell| links.at(cell))
                    .map(|(index, uri)| HoveredLink {
                        index,
                        uri: uri.clone(),
                        position: event.position,
                    });
                view.update(cx, |view, cx| {
                    view.hover_link(link, cx);
                    let cell = match (cell, view.reported_button) {
                        (_, Some(_)) => Some(viewport.nearest_cell(event.position)),
                        (cell, None) => cell,
                    };
                    if let Some(cell) = cell {
                        view.report_mouse(
                            ReportButton::None,
                            ReportKind::Motion,
                            cell,
                            event.modifiers,
                            cx,
                        );
                    }
                });
            }
        });

        // A reported button going up is reported wherever it is let go.
        window.on_mouse_event({
            let view = view.clone();
            move |event: &MouseUpEvent, phase, _, cx| {
                if !phase.capture() {
                    return;
                }
                let button = match event.button {
                    MouseButton::Left => ReportButton::Left,
                    MouseButton::Middle => ReportButton::Middle,
                    MouseButton::Right => ReportButton::Right,
                    _ => return,
                };
                let cell = viewport.nearest_cell(event.position);
                view.update(cx, |view, cx| {
                    view.release_mouse(button, cell, event.modifiers, cx)
                });
            }
        });

        let view = self.view.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if !phase.capture() || !view.read(cx).selecting {
                return;
            }
            if event.dragging() {
                let (point, side) = viewport.grid_point(event.position);
                let lines = viewport.edge_scroll(event.position);
                view.update(cx, |view, cx| {
                    view.drag_selection(event.position, point, side, lines, cx)
                });
            } else {
                // Let go where the window did not hear it.
                view.update(cx, |view, cx| view.finish_selection(cx));
            }
        });

        let view = self.view.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if event.button != MouseButton::Left || !phase.capture() || !view.read(cx).selecting {
                return;
            }
            let (point, side) = viewport.grid_point(event.position);
            view.update(cx, |view, cx| {
                view.update_selection(point, side, cx);
                view.finish_selection(cx);
            });
        });

        let hitbox = state.hitbox.clone();
        let view = self.view.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if !phase.bubble() || !hitbox.should_handle_scroll(window) {
                return;
            }
            let cell = viewport.nearest_cell(event.position);
            let (_, side) = viewport.grid_point(event.position);
            view.update(cx, |view, cx| {
                view.scroll(
                    event.delta,
                    viewport.geometry.line_height,
                    cell,
                    side,
                    event.modifiers,
                    cx,
                )
            });
            cx.stop_propagation();
        });
    }
}

fn painted_cell_text(character: &str, flags: Flags) -> &str {
    if flags.intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
        // Keep one shaped glyph for every emulator grid cell. In particular, a
        // wide-character spacer must remain present so the following glyph does
        // not move one column to the left.
        " "
    } else {
        character
    }
}

fn terminal_font(mut font: Font, flags: Flags) -> Font {
    // BOLD_ITALIC and DIM_BOLD are aliases composed from the basic flag bits.
    // Testing them with `intersects` would make every bold glyph italic and
    // every dim glyph bold, which is both semantically wrong and visibly soft.
    if flags.contains(Flags::BOLD) {
        font = font.bold();
    }
    if flags.contains(Flags::ITALIC) {
        font = font.italic();
    }
    font
}

#[derive(Debug, PartialEq, Eq)]
struct PreeditCellLayout {
    text: String,
    width: usize,
    utf16_range: Range<usize>,
}

fn preedit_cell_layouts(text: &str) -> Vec<PreeditCellLayout> {
    let mut layouts: Vec<PreeditCellLayout> = Vec::new();
    let mut utf16_offset = 0;

    for character in text.chars() {
        let utf16_len = character.len_utf16();
        let width = character.width().unwrap_or(1);
        if width == 0
            && let Some(previous) = layouts.last_mut()
        {
            previous.text.push(character);
            previous.utf16_range.end += utf16_len;
        } else {
            layouts.push(PreeditCellLayout {
                text: character.to_string(),
                width: width.max(1),
                utf16_range: utf16_offset..utf16_offset + utf16_len,
            });
        }
        utf16_offset += utf16_len;
    }

    layouts
}

fn advance_grid_position(column: &mut usize, row: &mut usize, width: usize, columns: usize) {
    if *column + width > columns {
        *column = 0;
        *row = row.saturating_add(1);
    }
    *column += width;
    if *column >= columns {
        *column = 0;
        *row = row.saturating_add(1);
    }
}

fn preedit_caret_position(
    layouts: &[PreeditCellLayout],
    utf16_index: usize,
    cursor_column: usize,
    cursor_row: usize,
    columns: usize,
) -> (usize, usize) {
    let mut column = cursor_column.min(columns.saturating_sub(1));
    let mut row = cursor_row;
    if utf16_index == 0 {
        return (column, row);
    }

    for layout in layouts {
        let width = layout.width.min(columns).max(1);
        if column + width > columns {
            column = 0;
            row = row.saturating_add(1);
        }
        if utf16_index <= layout.utf16_range.start {
            return (column, row);
        }
        advance_grid_position(&mut column, &mut row, width, columns);
        if utf16_index <= layout.utf16_range.end {
            return (column, row);
        }
    }

    (column, row)
}

#[allow(clippy::too_many_arguments)]
fn build_preedit(
    text: &str,
    selection: Range<usize>,
    cursor_column: usize,
    cursor_row: Option<usize>,
    viewport: TerminalViewport,
    font: Font,
    font_size: Pixels,
    palette: &TerminalPalette,
    selection_color: Hsla,
    window: &mut Window,
) -> (Vec<PreeditPaintCell>, Bounds<Pixels>) {
    let Some(cursor_row) = cursor_row else {
        return (Vec::new(), viewport.cursor_bounds);
    };
    if text.is_empty() {
        return (Vec::new(), viewport.cursor_bounds);
    }

    let layouts = preedit_cell_layouts(text);
    let text_utf16_len = text.encode_utf16().count();
    let caret_index = selection.end.min(text_utf16_len);
    let selection = selection.start.min(text_utf16_len)..selection.end.min(text_utf16_len);
    let mut column = cursor_column.min(viewport.columns.saturating_sub(1));
    let mut row = cursor_row.min(viewport.rows.saturating_sub(1));
    let caret = preedit_caret_position(&layouts, caret_index, column, row, viewport.columns);
    let mut painted = Vec::with_capacity(layouts.len());

    for layout in layouts {
        let width = layout.width.min(viewport.columns).max(1);
        if column + width > viewport.columns {
            column = 0;
            row = row.saturating_add(1);
        }
        let cell_bounds = viewport.geometry.cell_bounds(column, row, width);
        if row < viewport.rows {
            let selected = !selection.is_empty()
                && selection.start < layout.utf16_range.end
                && selection.end > layout.utf16_range.start;
            let run = TextRun {
                len: layout.text.len(),
                font: font.clone(),
                color: palette.foreground,
                background_color: None,
                underline: Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(palette.cursor),
                    wavy: false,
                }),
                strikethrough: None,
            };
            let line = window.text_system().shape_line(
                layout.text.into(),
                font_size,
                &[run],
                Some(viewport.geometry.cell_width * width as f32),
            );
            // The composition covers the cells it lies on, as other
            // terminals draw it: with the cursor back inside a line, the
            // text after it would otherwise show through (#64).
            let background = if selected {
                selection_color
            } else {
                palette.background
            };
            painted.push(PreeditPaintCell {
                bounds: cell_bounds,
                line,
                background: fill(cell_bounds, background),
            });
        }

        advance_grid_position(&mut column, &mut row, width, viewport.columns);
    }

    let caret_column = caret.0.min(viewport.columns.saturating_sub(1));
    let caret_row = caret.1.min(viewport.rows.saturating_sub(1));
    (
        painted,
        viewport.geometry.cell_bounds(caret_column, caret_row, 1),
    )
}

/// A run of cells in `color`; none for one in `left_out`, the color that
/// is under the grid already.
fn push_background(
    quads: &mut Vec<PaintQuad>,
    geometry: TerminalGeometry,
    columns: Range<usize>,
    row: usize,
    color: Hsla,
    left_out: Option<Hsla>,
) {
    if columns.is_empty() || left_out == Some(color) {
        return;
    }
    quads.push(fill(
        geometry.cell_bounds(columns.start, row, columns.len()),
        color,
    ));
}

fn cursor_quad(
    bounds: Bounds<Pixels>,
    shape: CursorShape,
    palette: &TerminalPalette,
) -> Option<PaintQuad> {
    let cursor = match shape {
        CursorShape::Hidden => return None,
        CursorShape::Block => bounds,
        CursorShape::Underline => Bounds::new(
            point(bounds.left(), bounds.bottom() - px(2.)),
            size(bounds.size.width, px(2.)),
        ),
        CursorShape::Beam => Bounds::new(bounds.origin, size(px(2.), bounds.size.height)),
        CursorShape::HollowBlock => {
            return Some(outline(bounds, palette.cursor, BorderStyle::Solid));
        }
    };
    Some(fill(cursor, palette.cursor.opacity(0.75)))
}

/// The cell on screen under `position`, if it is over the grid.
fn screen_cell(
    geometry: &TerminalGeometry,
    columns: usize,
    rows: usize,
    position: gpui_kit::Point<Pixels>,
) -> Option<(usize, usize)> {
    let local = position - geometry.bounds.origin;
    if local.x < px(0.) || local.y < px(0.) || columns == 0 || rows == 0 {
        return None;
    }
    let column = (local.x / geometry.cell_width).floor() as usize;
    let row = (local.y / geometry.line_height).floor() as usize;
    (column < columns && row < rows).then_some((column, row))
}

/// The screen as one text, rows joined by newlines, with where each
/// character sits: what macOS Look Up (a three-finger tap, a force click)
/// reads through the input handler while nothing is being composed.
/// shortcut: a soft-wrapped word reads as two words; join wrapped rows if
/// that matters.
struct ScreenText {
    text: Vec<u16>,
    /// Each character's UTF-16 start, column, row and width in cells.
    chars: Vec<(usize, usize, usize, usize)>,
}

impl ScreenText {
    fn new<'a>(columns: usize, cells: impl IntoIterator<Item = (&'a str, Flags)>) -> Self {
        let mut screen = Self {
            text: Vec::new(),
            chars: Vec::new(),
        };
        for (index, (character, flags)) in cells.into_iter().enumerate() {
            let (column, row) = (index % columns.max(1), index / columns.max(1));
            if column == 0 && row > 0 {
                screen.text.push(u16::from(b'\n'));
            }
            if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let width = if flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            screen.chars.push((screen.text.len(), column, row, width));
            let character = if character.is_empty() { " " } else { character };
            screen.text.extend(character.encode_utf16());
        }
        screen
    }

    fn of(snapshot: &TerminalSnapshot) -> Self {
        Self::new(
            snapshot.columns,
            snapshot
                .cells
                .iter()
                .map(|cell| (cell.character.as_str(), cell.flags)),
        )
    }

    /// Where the character covering the cell starts.
    fn index_at(&self, column: usize, row: usize) -> Option<usize> {
        self.chars
            .iter()
            .find(|&&(_, c, r, width)| r == row && (c..c + width).contains(&column))
            .map(|&(start, ..)| start)
    }

    /// The column, row and width of the character `index` falls in.
    fn cell_of(&self, index: usize) -> Option<(usize, usize, usize)> {
        let at = self.chars.partition_point(|&(start, ..)| start <= index);
        self.chars
            .get(at.checked_sub(1)?)
            .map(|&(_, column, row, width)| (column, row, width))
    }

    /// The text of `range`, clipped to the screen, and the range it is.
    fn text(&self, range: Range<usize>) -> (String, Range<usize>) {
        let end = range.end.min(self.text.len());
        let start = range.start.min(end);
        (String::from_utf16_lossy(&self.text[start..end]), start..end)
    }
}

/// Which link each cell on screen belongs to, for the pointer's handlers.
struct ScreenLinks {
    columns: usize,
    cells: Vec<Option<usize>>,
    links: Vec<SharedString>,
}

impl ScreenLinks {
    fn new(snapshot: &TerminalSnapshot) -> Self {
        Self {
            columns: snapshot.columns,
            cells: snapshot.cells.iter().map(|cell| cell.link).collect(),
            links: snapshot.links.clone(),
        }
    }

    fn at(&self, (column, row): (usize, usize)) -> Option<(usize, &SharedString)> {
        let link = (*self.cells.get(row * self.columns + column)?)?;
        Some((link, self.links.get(link)?))
    }
}

fn grid_point(
    position: gpui_kit::Point<Pixels>,
    bounds: Bounds<Pixels>,
    cell_width: Pixels,
    line_height: Pixels,
    display_offset: usize,
    columns: usize,
    rows: usize,
) -> (TerminalPoint, Side) {
    let grid_width = cell_width.as_f32() * columns as f32;
    let local_x = (position.x - bounds.left()).as_f32();
    let local_y = (position.y - bounds.top()).as_f32();
    let clamped_x = local_x.clamp(0., grid_width.max(0.));
    let clamped_y = local_y.clamp(0., line_height.as_f32() * rows as f32);
    let column =
        ((clamped_x / cell_width.as_f32()).floor() as usize).min(columns.saturating_sub(1));
    let row =
        ((clamped_y / line_height.as_f32()).floor() as usize).min(rows.saturating_sub(1)) as i32;
    let side = if local_x <= 0. {
        Side::Left
    } else if local_x >= grid_width {
        Side::Right
    } else if (clamped_x % cell_width.as_f32()) / cell_width.as_f32() < 0.5 {
        Side::Left
    } else {
        Side::Right
    };
    (
        TerminalPoint::new(Line(row - display_offset as i32), Column(column)),
        side,
    )
}

/// The colors of the terminal theme in effect, for one frame.
struct TerminalPalette {
    theme: &'static TerminalTheme,
    foreground: Hsla,
    background: Hsla,
    cursor: Hsla,
    selection: Hsla,
}

impl TerminalPalette {
    fn new(cx: &App) -> Self {
        let theme = TerminalColors::current(cx);
        Self {
            theme,
            foreground: theme.foreground(),
            background: theme.background(),
            cursor: theme.cursor(),
            selection: theme.selection(),
        }
    }

    /// A link's color, and a hovered link's: the theme's blue and bright
    /// blue, so they read on its background.
    fn link(&self, hovered: bool) -> Hsla {
        self.theme.indexed(if hovered { 12 } else { 4 })
    }

    fn cell_colors(
        &self,
        foreground: Color,
        background: Color,
        flags: Flags,
        overrides: &[Option<Rgb>; COUNT],
    ) -> (Hsla, Hsla) {
        let mut foreground = self.resolve(foreground, overrides);
        let mut background = self.resolve(background, overrides);
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut foreground, &mut background);
        }
        if flags.contains(Flags::DIM) {
            foreground = foreground.opacity(0.66);
        }
        (foreground, background)
    }

    fn resolve(&self, color: Color, overrides: &[Option<Rgb>; COUNT]) -> Hsla {
        let index = match color {
            Color::Spec(color) => return rgb_to_hsla(color),
            Color::Indexed(index) => index as usize,
            Color::Named(color) => color as usize,
        };
        if let Some(color) = overrides.get(index).copied().flatten() {
            return rgb_to_hsla(color);
        }
        let dim = |index: u8| self.theme.indexed(index).opacity(0.66);
        match color {
            Color::Named(NamedColor::Foreground | NamedColor::BrightForeground) => self.foreground,
            Color::Named(NamedColor::DimForeground) => self.foreground.opacity(0.66),
            Color::Named(NamedColor::Background) => self.background,
            Color::Named(NamedColor::Cursor) => self.cursor,
            Color::Named(NamedColor::DimBlack) => dim(0),
            Color::Named(NamedColor::DimRed) => dim(1),
            Color::Named(NamedColor::DimGreen) => dim(2),
            Color::Named(NamedColor::DimYellow) => dim(3),
            Color::Named(NamedColor::DimBlue) => dim(4),
            Color::Named(NamedColor::DimMagenta) => dim(5),
            Color::Named(NamedColor::DimCyan) => dim(6),
            Color::Named(NamedColor::DimWhite) => dim(7),
            Color::Named(named) => self.theme.indexed(named as u8),
            Color::Indexed(index) => self.theme.indexed(index),
            Color::Spec(_) => unreachable!(),
        }
    }
}

fn rgb_to_hsla(color: Rgb) -> Hsla {
    rgb(((color.r as u32) << 16) | ((color.g as u32) << 8) | color.b as u32).into()
}

/// What 粘贴 sends for `item`: its text, as a paste. With an image and no
/// text, the Ctrl+V key (issue #181): Claude Code and Codex read an image
/// from the clipboard themselves when it is pressed, and nothing else
/// reaches them from a clipboard without text.
fn pasted(item: &ClipboardItem) -> Option<TerminalInput> {
    if let Some(text) = item.text() {
        return Some(TerminalInput::Paste(text));
    }
    item.entries()
        .iter()
        .any(|entry| matches!(entry, ClipboardEntry::Image(_)))
        .then(|| TerminalInput::Key(parse_keys("ctrl-v").expect("Ctrl+V is a key")))
}

/// `keystroke` as the terminal sends it in `mode`, Backspace as
/// `backspace` says: with Ctrl, the other of DEL and Ctrl+H, as xterm.
pub(crate) fn encode_key(
    keystroke: &Keystroke,
    mode: TermMode,
    backspace: Backspace,
) -> Option<Vec<u8>> {
    if keystroke.modifiers.platform {
        return None;
    }
    let kitty = mode.intersects(
        TermMode::DISAMBIGUATE_ESC_CODES
            | TermMode::REPORT_EVENT_TYPES
            | TermMode::REPORT_ALL_KEYS_AS_ESC,
    );
    if kitty && let Some(sequence) = encode_kitty_key(keystroke) {
        return Some(sequence);
    }
    let modifiers = keystroke.modifiers;
    let key = keystroke.key.as_str();
    let modifier = 1
        + u8::from(modifiers.shift)
        + u8::from(modifiers.alt) * 2
        + u8::from(modifiers.control) * 4;
    let app_cursor = mode.contains(TermMode::APP_CURSOR);
    if let Some(sequence) = encode_named_key(key, modifier, app_cursor, kitty) {
        return Some(sequence);
    }
    let mut sequence = match key {
        "enter" => vec![b'\r'],
        "tab" if modifiers.shift => b"\x1b[Z".to_vec(),
        "tab" => vec![b'\t'],
        "backspace" if modifiers.control && backspace == Backspace::ControlH => vec![0x7f],
        "backspace" => vec![backspace.byte()],
        "escape" => vec![0x1b],
        _ if modifiers.control => {
            let character = keystroke.key_char.as_deref().unwrap_or(key);
            let byte = character.as_bytes().first().copied()?;
            match byte.to_ascii_lowercase() {
                b'a'..=b'z' => vec![byte.to_ascii_lowercase() - b'a' + 1],
                b' ' | b'@' => vec![0],
                b'[' => vec![0x1b],
                b'\\' => vec![0x1c],
                b']' => vec![0x1d],
                b'^' => vec![0x1e],
                b'_' => vec![0x1f],
                b'?' => vec![0x7f],
                _ => return None,
            }
        }
        _ if modifiers.alt => keystroke.key_char.as_ref()?.as_bytes().to_vec(),
        _ => return None,
    };
    if modifiers.alt {
        sequence.insert(0, 0x1b);
    }
    Some(sequence)
}

/// The arrows, Home and End, the editing keys and F1–F12, as xterm sends
/// them and `xterm-256color`'s terminfo tells programs: with modifiers, one
/// sequence carrying them as `modifier` (Shift 2, Alt 3, Ctrl 5, added up),
/// so Shift+F5 is `CSI 15;2~`, Midnight Commander's copy under a new name
/// (issue #145). Dropping them sent Ctrl+F5 as F5. `None` for other keys.
fn encode_named_key(key: &str, modifier: u8, app_cursor: bool, kitty: bool) -> Option<Vec<u8>> {
    let modified = modifier > 1;
    // `CSI 1;m A`; alone `SS3 A` where `ss3`, else `CSI A`.
    let letter = |final_byte: char, ss3: bool| {
        if modified {
            format!("\x1b[1;{modifier}{final_byte}")
        } else if ss3 {
            format!("\x1bO{final_byte}")
        } else {
            format!("\x1b[{final_byte}")
        }
    };
    let tilde = |number: u8| {
        if modified {
            format!("\x1b[{number};{modifier}~")
        } else {
            format!("\x1b[{number}~")
        }
    };
    let sequence = match key {
        "up" => letter('A', app_cursor),
        "down" => letter('B', app_cursor),
        "right" => letter('C', app_cursor),
        "left" => letter('D', app_cursor),
        // As xterm: zsh with oh-my-zsh turns the mode on and binds only
        // these, terminfo's khome and kend (#70).
        "home" => letter('H', app_cursor),
        "end" => letter('F', app_cursor),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => letter('P', true),
        "f2" => letter('Q', true),
        // The kitty keyboard protocol numbers F3: its `CSI 1;m R` reads as
        // the answer to a cursor position query.
        "f3" if kitty && modified => tilde(13),
        "f3" => letter('R', true),
        "f4" => letter('S', true),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        _ => return None,
    };
    Some(sequence.into_bytes())
}

/// A key as the kitty keyboard protocol tells it apart, once a program
/// asked for that: `CSI code ; modifiers u` for Esc, and for Enter, Tab,
/// Backspace, the space bar and characters typed with modifiers other than
/// Shift alone. Shift+Enter, which otherwise sends what Enter does, is how
/// Claude Code takes a new line. Every other key goes as it does without
/// the protocol, which the protocol keeps: plain Enter still runs `reset`
/// after a program that left the protocol on.
///
/// Only what the protocol's first flag asks for, and only presses: a
/// program asking for more gets this much and reads the rest as it would
/// without the protocol.
fn encode_kitty_key(keystroke: &Keystroke) -> Option<Vec<u8>> {
    let modifiers = keystroke.modifiers;
    let (code, text) = match keystroke.key.as_str() {
        "escape" => (27, false),
        "enter" => (13, false),
        "tab" => (9, false),
        "backspace" => (127, false),
        "space" => (32, true),
        key => {
            let mut characters = key.chars();
            let character = characters.next()?;
            if characters.next().is_some() {
                // A named key: arrows, F1… go as they do without the protocol.
                return None;
            }
            // Letters by their lowercase, as the protocol numbers them.
            (u32::from(character.to_ascii_lowercase()), true)
        }
    };
    let modified = modifiers.control || modifiers.alt || (modifiers.shift && !text);
    if !modified && code != 27 {
        return None;
    }
    let modifier = 1
        + u8::from(modifiers.shift)
        + u8::from(modifiers.alt) * 2
        + u8::from(modifiers.control) * 4;
    Some(
        if modifier == 1 {
            format!("\x1b[{code}u")
        } else {
            format!("\x1b[{code};{modifier}u")
        }
        .into_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::term::TermMode;
    use alacritty_terminal::term::cell::Flags;
    use gpui_kit::{Bounds, FontStyle, FontWeight, Keystroke, ScrollDelta, font, point, px, size};

    use super::{
        Backspace, ScreenText, ScrollAccumulator, ScrollTarget, encode_key, grid_point,
        painted_cell_text, preedit_caret_position, preedit_cell_layouts, terminal_font,
    };

    fn key(source: &str) -> Keystroke {
        crate::app::parse_keys(source).unwrap()
    }

    #[test]
    fn look_up_reads_the_screen_by_cell() {
        let plain = Flags::empty();
        // `a你😀` over `ok  `: 你 takes two cells, 😀 two UTF-16 units.
        let screen = ScreenText::new(
            4,
            [
                ("a", plain),
                ("你", Flags::WIDE_CHAR),
                ("", Flags::WIDE_CHAR_SPACER),
                ("😀", plain),
                ("o", plain),
                ("k", plain),
                ("", plain),
                (" ", plain),
            ],
        );
        assert_eq!(screen.text(0..100), ("a你😀\nok  ".to_owned(), 0..9));
        assert_eq!(screen.index_at(2, 0), Some(1), "the spacer half of 你");
        assert_eq!(screen.index_at(3, 0), Some(2));
        assert_eq!(screen.index_at(1, 1), Some(6));
        assert_eq!(screen.cell_of(1), Some((1, 0, 2)));
        assert_eq!(screen.cell_of(3), Some((3, 0, 1)), "inside 😀");
        assert_eq!(screen.cell_of(6), Some((1, 1, 1)));
        assert_eq!(screen.text(5..7), ("ok".to_owned(), 5..7));
    }

    #[test]
    fn enter_reconnects_and_space_closes_only_on_a_fresh_plain_key_once_stopped() {
        use super::{EndedKey, ended_key};

        let stopped = super::TerminalLifecycle::Exited {
            code: 0,
            signal: None,
        };
        let event = gpui_kit::KeyDownEvent {
            keystroke: key("enter"),
            is_held: false,
            prefer_character_input: false,
        };
        assert_eq!(ended_key(&event, &stopped), Some(EndedKey::Reconnect));
        assert_eq!(
            ended_key(&event, &super::TerminalLifecycle::Failed("offline".into())),
            Some(EndedKey::Reconnect)
        );
        let mut space = event.clone();
        space.keystroke = key("space");
        assert_eq!(ended_key(&space, &stopped), Some(EndedKey::Close));
        for state in [
            super::TerminalLifecycle::Starting,
            super::TerminalLifecycle::Running,
            super::TerminalLifecycle::Closing,
        ] {
            assert_eq!(ended_key(&event, &state), None);
            assert_eq!(ended_key(&space, &state), None);
        }
        for name in [
            "shift-enter",
            "ctrl-enter",
            "alt-enter",
            "cmd-enter",
            "shift-space",
            "ctrl-space",
            "a",
        ] {
            let mut modified = event.clone();
            modified.keystroke = key(name);
            assert_eq!(ended_key(&modified, &stopped), None, "{name}");
        }
        let mut held = space.clone();
        held.is_held = true;
        assert_eq!(ended_key(&held, &stopped), None);
        let mut character_input = event;
        character_input.prefer_character_input = true;
        assert_eq!(ended_key(&character_input, &stopped), None);
    }

    /// Some network devices take Ctrl+H for Backspace (issue #102); Ctrl
    /// with it sends the other, as xterm.
    #[test]
    fn backspace_sends_what_the_host_says() {
        let sent = |name: &str, backspace| encode_key(&key(name), TermMode::default(), backspace);
        assert_eq!(sent("backspace", Backspace::Delete), Some(vec![0x7f]));
        assert_eq!(sent("ctrl-backspace", Backspace::Delete), Some(vec![0x7f]));
        assert_eq!(
            sent("alt-backspace", Backspace::Delete),
            Some(vec![0x1b, 0x7f])
        );
        assert_eq!(sent("backspace", Backspace::ControlH), Some(vec![0x08]));
        assert_eq!(
            sent("ctrl-backspace", Backspace::ControlH),
            Some(vec![0x7f])
        );
        assert_eq!(
            sent("alt-backspace", Backspace::ControlH),
            Some(vec![0x1b, 0x08])
        );
    }

    #[test]
    fn encodes_control_and_cursor_keys() {
        assert_eq!(
            encode_key(&key("ctrl-c"), TermMode::default(), Backspace::Delete),
            Some(vec![3])
        );
        assert_eq!(
            encode_key(&key("up"), TermMode::APP_CURSOR, Backspace::Delete),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            encode_key(&key("shift-up"), TermMode::default(), Backspace::Delete),
            Some(b"\x1b[1;2A".to_vec())
        );
    }

    #[test]
    fn home_and_end_follow_the_cursor_key_mode() {
        for (name, normal, application) in [
            ("home", b"\x1b[H", b"\x1bOH"),
            ("end", b"\x1b[F", b"\x1bOF"),
        ] {
            assert_eq!(
                encode_key(&key(name), TermMode::default(), Backspace::Delete),
                Some(normal.to_vec())
            );
            assert_eq!(
                encode_key(&key(name), TermMode::APP_CURSOR, Backspace::Delete),
                Some(application.to_vec())
            );
        }
        // With a modifier the mode makes no difference, as for the arrows.
        assert_eq!(
            encode_key(&key("shift-home"), TermMode::APP_CURSOR, Backspace::Delete),
            Some(b"\x1b[1;2H".to_vec())
        );
    }

    /// As `xterm-256color`'s terminfo has them (`infocmp -1`), which
    /// programs such as Midnight Commander read (issue #145).
    #[test]
    fn function_and_editing_keys_carry_their_modifiers() {
        for (name, sequence) in [
            ("f1", "\x1bOP"),
            ("f5", "\x1b[15~"),
            ("insert", "\x1b[2~"),
            ("shift-f1", "\x1b[1;2P"),        // kf13
            ("shift-f3", "\x1b[1;2R"),        // kf15
            ("shift-f4", "\x1b[1;2S"),        // kf16
            ("shift-f5", "\x1b[15;2~"),       // kf17
            ("shift-f6", "\x1b[17;2~"),       // kf18
            ("ctrl-f5", "\x1b[15;5~"),        // kf29
            ("alt-f5", "\x1b[15;3~"),         // kf53, no Esc before it
            ("ctrl-shift-f12", "\x1b[24;6~"), // kf48
            ("shift-insert", "\x1b[2;2~"),    // kIC
            ("shift-delete", "\x1b[3;2~"),    // kDC
            ("ctrl-delete", "\x1b[3;5~"),     // kDC5
            ("shift-pageup", "\x1b[5;2~"),    // kPRV
            ("shift-pagedown", "\x1b[6;2~"),  // kNXT
            ("alt-up", "\x1b[1;3A"),          // kUP3
        ] {
            assert_eq!(
                encode_key(&key(name), TermMode::default(), Backspace::Delete),
                Some(sequence.as_bytes().to_vec()),
                "{name}"
            );
        }
        // The kitty protocol numbers F3, whose letter form reads as a
        // cursor position; the rest go as they do without it.
        let kitty = TermMode::DISAMBIGUATE_ESC_CODES;
        for (name, sequence) in [
            ("shift-f3", "\x1b[13;2~"),
            ("f3", "\x1bOR"),
            ("shift-f5", "\x1b[15;2~"),
            ("ctrl-f1", "\x1b[1;5P"),
        ] {
            assert_eq!(
                encode_key(&key(name), kitty, Backspace::Delete),
                Some(sequence.as_bytes().to_vec()),
                "{name}"
            );
        }
    }

    #[test]
    fn keys_are_told_apart_once_a_program_asks() {
        let kitty = TermMode::DISAMBIGUATE_ESC_CODES | TermMode::REPORT_ALTERNATE_KEYS;
        for (name, sequence) in [
            ("shift-enter", "\x1b[13;2u"),
            ("alt-enter", "\x1b[13;3u"),
            ("ctrl-enter", "\x1b[13;5u"),
            ("escape", "\x1b[27u"),
            ("shift-tab", "\x1b[9;2u"),
            ("alt-backspace", "\x1b[127;3u"),
            ("ctrl-space", "\x1b[32;5u"),
            ("ctrl-c", "\x1b[99;5u"),
            ("ctrl-shift-a", "\x1b[97;6u"),
            ("alt-b", "\x1b[98;3u"),
        ] {
            assert_eq!(
                encode_key(&key(name), kitty, Backspace::Delete),
                Some(sequence.as_bytes().to_vec()),
                "{name}"
            );
        }
        // What only one key sends goes as it does without the protocol.
        for (name, sequence) in [
            ("enter", "\r"),
            ("tab", "\t"),
            ("backspace", "\x7f"),
            ("up", "\x1b[A"),
            ("shift-up", "\x1b[1;2A"),
            ("pagedown", "\x1b[6~"),
        ] {
            assert_eq!(
                encode_key(&key(name), kitty, Backspace::Delete),
                Some(sequence.as_bytes().to_vec()),
                "{name}"
            );
        }
        // Text is typed, Shift or not.
        for name in ["a", "shift-a", "space", "shift-space"] {
            assert_eq!(
                encode_key(&key(name), kitty, Backspace::Delete),
                None,
                "{name}"
            );
        }
        // Without the protocol Shift+Enter is Enter, as everywhere.
        assert_eq!(
            encode_key(&key("shift-enter"), TermMode::default(), Backspace::Delete),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode_key(&key("alt-enter"), TermMode::default(), Backspace::Delete),
            Some(b"\x1b\r".to_vec())
        );
    }

    #[test]
    fn leaves_platform_shortcuts_for_actions() {
        assert_eq!(
            encode_key(&key("cmd-t"), TermMode::default(), Backspace::Delete),
            None
        );
    }

    #[test]
    fn wide_character_spacers_keep_their_grid_column() {
        assert_eq!(painted_cell_text("你", Flags::WIDE_CHAR), "你");
        assert_eq!(painted_cell_text("", Flags::WIDE_CHAR_SPACER), " ");
        assert_eq!(painted_cell_text("", Flags::LEADING_WIDE_CHAR_SPACER), " ");
        assert_eq!(painted_cell_text("secret", Flags::HIDDEN), " ");
    }

    #[test]
    fn ansi_bold_does_not_accidentally_make_text_italic() {
        let bold = terminal_font(font("Menlo"), Flags::BOLD);
        assert_eq!(bold.weight, FontWeight::BOLD);
        assert_eq!(bold.style, FontStyle::Normal);

        let italic = terminal_font(font("Menlo"), Flags::ITALIC);
        assert_eq!(italic.weight, FontWeight::NORMAL);
        assert_eq!(italic.style, FontStyle::Italic);
    }

    #[test]
    fn grid_hit_testing_clamps_to_viewport_and_applies_scrollback_offset() {
        let bounds = Bounds::new(point(px(10.), px(20.)), size(px(80.), px(40.)));
        let (top_left, left_side) =
            grid_point(point(px(0.), px(0.)), bounds, px(10.), px(20.), 3, 8, 2);
        assert_eq!(top_left.line.0, -3);
        assert_eq!(top_left.column.0, 0);
        assert_eq!(left_side, alacritty_terminal::index::Side::Left);

        let (bottom_right, right_side) =
            grid_point(point(px(200.), px(200.)), bounds, px(10.), px(20.), 3, 8, 2);
        assert_eq!(bottom_right.line.0, -2);
        assert_eq!(bottom_right.column.0, 7);
        assert_eq!(right_side, alacritty_terminal::index::Side::Right);
    }

    #[test]
    fn pixel_scrolling_accumulates_full_lines_and_resets_between_modes() {
        let mut accumulator = ScrollAccumulator::default();
        assert_eq!(
            accumulator.consume(
                ScrollDelta::Pixels(point(px(0.), px(4.))),
                px(10.),
                ScrollTarget::History,
            ),
            0
        );
        assert_eq!(
            accumulator.consume(
                ScrollDelta::Pixels(point(px(0.), px(7.))),
                px(10.),
                ScrollTarget::History,
            ),
            1
        );
        assert_eq!(
            accumulator.consume(
                ScrollDelta::Pixels(point(px(0.), px(-12.))),
                px(10.),
                ScrollTarget::History,
            ),
            -1
        );

        assert_eq!(
            accumulator.consume(
                ScrollDelta::Pixels(point(px(0.), px(9.))),
                px(10.),
                ScrollTarget::AlternateScreen,
            ),
            0
        );
        assert_eq!(
            accumulator.consume(
                ScrollDelta::Pixels(point(px(0.), px(2.))),
                px(10.),
                ScrollTarget::AlternateScreen,
            ),
            1
        );
    }

    #[test]
    fn preedit_layout_uses_utf16_ranges_and_terminal_cell_widths() {
        let layouts = preedit_cell_layouts("a你e\u{301}😀");
        assert_eq!(layouts.len(), 4);
        assert_eq!(layouts[0].width, 1);
        assert_eq!(layouts[1].width, 2);
        assert_eq!(layouts[1].utf16_range, 1..2);
        assert_eq!(layouts[2].text, "e\u{301}");
        assert_eq!(layouts[2].utf16_range, 2..4);
        assert_eq!(layouts[3].width, 2);
        assert_eq!(layouts[3].utf16_range, 4..6);

        assert_eq!(preedit_caret_position(&layouts, 2, 2, 3, 5), (0, 4));
        assert_eq!(preedit_caret_position(&layouts, 6, 2, 3, 5), (3, 4));
    }
}
