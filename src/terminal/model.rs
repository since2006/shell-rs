use std::fmt;

use alacritty_terminal::grid::Dimensions;
use gpui_kit::{App, Global, SharedString};
use serde::{Deserialize, Serialize};

use crate::i18n::t;

/// Stable identity for one local-terminal tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LocalTerminalId(pub u64);

/// Stable identity for one remote-terminal connection and its Dock tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RemoteTerminalId(pub u64);

/// The dimensions shared by the emulator and a terminal transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalSize {
    columns: usize,
    rows: usize,
    cell_width: u16,
    cell_height: u16,
}

impl TerminalSize {
    pub const DEFAULT: Self = Self::new(80, 24, 8, 16);

    pub const fn new(columns: usize, rows: usize, cell_width: u16, cell_height: u16) -> Self {
        Self {
            columns,
            rows,
            cell_width,
            cell_height,
        }
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cell_width(&self) -> u16 {
        self.cell_width
    }

    pub fn cell_height(&self) -> u16 {
        self.cell_height
    }
}

impl Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

/// Process state shown by the terminal panel and the workspace status bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalLifecycle {
    Starting,
    Running,
    Exited { code: u32, signal: Option<String> },
    Failed(String),
    Closing,
}

impl TerminalLifecycle {
    pub fn accepts_input(&self) -> bool {
        matches!(self, Self::Running)
    }

    pub fn label(&self) -> SharedString {
        match self {
            Self::Starting => t!("terminal.lifecycle.starting"),
            Self::Running => t!("terminal.lifecycle.running"),
            Self::Exited { .. } => t!("terminal.lifecycle.exited"),
            Self::Failed(_) => t!("terminal.lifecycle.failed"),
            Self::Closing => t!("terminal.lifecycle.closing"),
        }
    }
}

impl fmt::Display for TerminalLifecycle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Exited {
                code,
                signal: Some(signal),
            } => t!(
                "terminal.lifecycle.exited_signal",
                signal = signal,
                code = code
            ),
            Self::Exited { code, signal: None } => {
                t!("terminal.lifecycle.exited_code", code = code)
            }
            Self::Failed(error) => t!("terminal.lifecycle.failed_with", error = error),
            state => state.label(),
        };
        formatter.write_str(&text)
    }
}

/// What the window's status bar shows of a terminal: whether it runs, and
/// how many columns and rows its screen has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalStatus {
    lifecycle: TerminalLifecycle,
    columns: usize,
    rows: usize,
    x11: Option<X11Status>,
}

impl TerminalStatus {
    pub fn new(lifecycle: TerminalLifecycle, columns: usize, rows: usize) -> Self {
        Self {
            lifecycle,
            columns,
            rows,
            x11: None,
        }
    }

    /// The same, with what the terminal's X11 forwarding does now. Only a
    /// remote terminal whose server took the request has one.
    pub fn with_x11(mut self, x11: Option<X11Status>) -> Self {
        self.x11 = x11;
        self
    }

    pub fn lifecycle(&self) -> &TerminalLifecycle {
        &self.lifecycle
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn x11(&self) -> Option<&X11Status> {
        self.x11.as_ref()
    }
}

/// 启用 X11 转发, as the status bar shows it (PR #235): the display remote
/// programs are carried to, and how many are carried now. A forwarded
/// window opens outside ShellRS, so one that does not show up says nothing
/// of its own; this says the forwarding is there and whether anything came
/// over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct X11Status {
    display: SharedString,
    programs: usize,
}

impl X11Status {
    pub fn new(display: impl Into<SharedString>, programs: usize) -> Self {
        Self {
            display: display.into(),
            programs,
        }
    }

    pub fn display(&self) -> &SharedString {
        &self.display
    }

    pub fn programs(&self) -> usize {
        self.programs
    }
}

/// 终端 → 终端交互: mouse behavior, the default cursor, and whether closing
/// a tab asks. A global, set from the settings, because terminals do not depend on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct TerminalInteraction {
    /// 选中复制: what a selection takes in goes to the clipboard once the
    /// mouse lets go. Off until the user turns it on.
    pub copy_on_select: bool,
    /// 右键行为: the menu, unless the user chooses otherwise.
    pub right_click: ClickAction,
    /// 中键行为 (PR #180): nothing, unless the user chooses otherwise.
    pub middle_click: ClickAction,
    /// The default shape; a terminal program can request its own.
    pub cursor_style: TerminalCursorStyle,
    /// Blink by default, unless a program chooses otherwise.
    pub cursor_blinking: bool,
    /// 关闭标签前确认 (issue #205): ask before closing a terminal or an SFTP
    /// tab, which the workspace does. On unless turned off; a running
    /// transfer and unsaved files are asked about either way.
    pub confirm_close: bool,
}

impl Default for TerminalInteraction {
    fn default() -> Self {
        Self {
            copy_on_select: false,
            right_click: ClickAction::Menu,
            middle_click: ClickAction::Nothing,
            cursor_style: TerminalCursorStyle::default(),
            cursor_blinking: true,
            confirm_close: true,
        }
    }
}

impl Global for TerminalInteraction {}

impl TerminalInteraction {
    /// What the terminals do now.
    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}

/// The cursor shapes offered in 终端交互, stored by key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalCursorStyle {
    #[default]
    Block,
    Underline,
    Beam,
}

impl TerminalCursorStyle {
    pub(crate) fn shape(self) -> alacritty_terminal::vte::ansi::CursorShape {
        use alacritty_terminal::vte::ansi::CursorShape;
        match self {
            Self::Block => CursorShape::Block,
            Self::Underline => CursorShape::Underline,
            Self::Beam => CursorShape::Beam,
        }
    }
}

/// What clicking a button in a terminal does: 右键行为 or 中键行为. A
/// program that asked for the mouse hears the button instead, unless Shift
/// is held, as in xterm (issue #89).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickAction {
    /// 无动作.
    Nothing,
    /// 粘贴: the clipboard, as ⌘V does.
    Paste,
    /// 显示菜单: copy, paste, find, clear and the owner's commands.
    Menu,
}
