use gpui_kit::component::ThemeMode;
use gpui_kit::{SharedString, WindowAppearance};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub use crate::sync::SyncLocation;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::app::{ShortcutOverrides, ToolKind};
use crate::explorer::{
    ExternalEditor, FileIconStyle, FileSizeFormat, LocalFolders, QueueHeights, SftpPaneLayout,
    ShowHiddenFiles,
};
use crate::i18n::t;
use crate::network::{NetworkSettings, ProxyMode};
use crate::sftp::{DEFAULT_PARALLEL_TRANSFERS, PARALLEL_TRANSFERS_RANGE};
use crate::terminal::{
    ClickAction, DEFAULT_FONT_SIZE, DEFAULT_LINE_HEIGHT, FONT_SIZE_RANGE, HighlightRule,
    LINE_HEIGHT_RANGE, TerminalCursorStyle, TerminalInteraction, TerminalTheme,
    are_former_examples, default_rules,
};
use crate::update::Channel;

/// Everything the settings page changes. Each field falls back to its
/// default when the file does not mention it, so a file written by an older
/// version still loads.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: InterfaceLanguage,
    pub appearance: Appearance,
    /// 外观 → 常规 → 界面字号.
    pub interface: InterfaceSettings,
    /// 外观 → 终端主题.
    pub terminal_theme: TerminalThemeSettings,
    /// 外观 → 浅色背景图, 深色背景图.
    pub terminal_background: TerminalBackgroundSettings,
    pub terminal_font: TerminalFontSettings,
    /// 终端 → 终端交互.
    pub terminal_interaction: TerminalInteraction,
    /// 终端 → 侧栏功能: which tools the right sidebar offers.
    pub sidebar_tools: SidebarTools,
    /// 外观 → 标题栏功能: which buttons the title bar leaves out.
    pub title_bar: TitleBarButtons,
    /// The left sidebar's visibility, restored on the next launch.
    pub sidebar_collapsed: bool,
    /// How wide the two sidebars were dragged, for the next launch to open
    /// them so; 应用 → 窗口 → 侧栏宽度 puts them back.
    pub sidebar_widths: SidebarWidths,
    /// The right sidebar beside local terminals, switched from its tool
    /// buttons: the tool it shows, `None` while hidden. One for every local
    /// terminal, as a host keeps its own for its terminals.
    #[serde(with = "tool_by_key")]
    pub local_sidebar_tool: Option<ToolKind>,
    /// 撰写窗格 below the terminals, switched from its shortcut and the
    /// terminal's context menu: shown while true. 命令广播 shows it anyway.
    pub compose_pane: bool,
    /// 显示主机详情, switched from the button beside the host search: while
    /// true the host tree shows each host's address and notes under its
    /// name.
    pub host_details: bool,
    /// 终端 → 本地终端.
    pub local_terminal: LocalTerminalSettings,
    pub external_cli: ExternalCliSettings,
    /// 同步.
    pub sync: SyncSettings,
    pub update: UpdateSettings,
    /// 关于 → 隐私.
    pub analytics: AnalyticsSettings,
    /// The SFTP 大小 column, switched from the column title's menu rather
    /// than the settings page, as in WinSCP.
    pub file_size_format: FileSizeFormat,
    /// 显示隐藏文件 in the SFTP lists, each side on its own, switched from
    /// their toolbars and menus.
    pub show_hidden: ShowHiddenFiles,
    /// SFTP → 传输.
    pub transfers: TransferSettings,
    /// SFTP → 图标风格.
    pub file_icon_style: FileIconStyle,
    /// SFTP → 左右分栏顺序.
    pub sftp_pane_layout: SftpPaneLayout,
    /// SFTP → 文件侧栏.
    pub file_sidebar: FileSidebarSettings,
    /// SFTP → 打开文件 → 外部编辑器.
    pub external_editor: ExternalEditor,
    /// SFTP → 本地目录, and the folder last chosen for a download, which
    /// the download question keeps.
    pub local_folders: LocalFolders,
    /// How tall the user last dragged the transfer queue, in the tabs and
    /// in the sidebar's 文件.
    pub queue_heights: QueueHeights,
    /// 终端 → 通知.
    pub notifications: NotificationSettings,
    /// 关键字高亮.
    pub terminal_highlight: TerminalHighlightSettings,
    /// 应用 → 窗口.
    pub window: WindowSettings,
    /// 应用 → 网络.
    pub network: NetworkSettings,
    /// 应用 → 应用锁: zero disables locking after inactivity.
    pub app_lock_idle_minutes: u32,
    /// Keep the external CLI available behind the password gate, if enabled.
    pub app_lock_allow_cli: bool,
    /// 键盘快捷键: what the user changed of them.
    pub shortcuts: ShortcutOverrides,
    /// AI 助手: this device's own choices; the model services sync, these
    /// do not.
    pub assistant: AssistantSettings,
    /// 状态: whether its tab was open, and how it shows its hosts.
    pub status: StatusPageSettings,
}

/// 状态's own: the hosts it shows are kept with them, in the host store.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusPageSettings {
    /// The tab was open when the app quit: the next launch opens it again.
    pub open: bool,
    /// What the cards' rings show, turned by clicking one, for every card.
    pub rings: StatusRings,
    /// Whose cards show: every host's, or one top-level group's.
    pub group: StatusGroupFilter,
    /// How the hosts are laid out.
    pub view: StatusView,
}

/// How 状态 lays its hosts out (issue #229).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusView {
    /// The cards run on in one grid, under tabs of the top-level groups.
    #[default]
    Compact,
    /// The cards of each top-level group under a heading of its own.
    Group,
    /// A row a host, for a page of many, under the same tabs.
    Table,
}

impl StatusView {
    /// In the order the page offers them.
    pub const ALL: [Self; 3] = [Self::Compact, Self::Group, Self::Table];
}

/// The tabs over 状态's cards: all of them, the hosts of one top-level group
/// (its subgroups' too), or those in no group. A group gone, or with no host
/// left on the page, shows all.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusGroupFilter {
    #[default]
    All,
    Ungrouped,
    /// By the group's sync id, which no edit changes.
    Group(String),
}

/// Which side of each ring a card shows: the usual one, or what turning it
/// gives. The same on every card, as on the phones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusRings {
    /// The load average in place of the CPU.
    pub load: bool,
    /// The swap space in place of the memory.
    pub swap: bool,
    /// How busy the busiest disk is in place of the main disk's space.
    pub disk_busy: bool,
}

/// AI 助手's settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssistantSettings {
    /// 启用 AI 助手: off until the user turns it on. Off, the panel beside
    /// an SSH terminal only says where to set it up and turn it on.
    pub enabled: bool,
    /// The model service a new conversation uses, by its public id; the
    /// first in the list when it is `None` or names one that is gone.
    pub provider: Option<String>,
    /// Which of that service's models, by name; its first when it is
    /// `None` or names one the service no longer lists.
    pub model: Option<String>,
    /// 批准方式, for a conversation that has none of its own.
    pub approval: AssistantApproval,
    /// 执行方式, for a conversation that has none of its own.
    pub run_in: AssistantRunIn,
}

/// 批准方式: how commands and file reads are approved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistantApproval {
    /// 请求批准: every call is asked about.
    Ask,
    /// 帮我批准: only those marked dangerous are asked about.
    #[default]
    ApproveForMe,
    /// 完全访问权限: nothing is asked about.
    FullAccess,
}

impl AssistantApproval {
    pub fn core(self) -> shellrs_assistant::Approval {
        match self {
            Self::Ask => shellrs_assistant::Approval::Ask,
            Self::ApproveForMe => shellrs_assistant::Approval::ApproveForMe,
            Self::FullAccess => shellrs_assistant::Approval::FullAccess,
        }
    }

    pub fn of(approval: shellrs_assistant::Approval) -> Self {
        match approval {
            shellrs_assistant::Approval::Ask => Self::Ask,
            shellrs_assistant::Approval::ApproveForMe => Self::ApproveForMe,
            shellrs_assistant::Approval::FullAccess => Self::FullAccess,
        }
    }

    /// What the choice does, under its name.
    pub fn description(self) -> SharedString {
        match self {
            Self::Ask => t!("settings.assistant.approval.ask_description"),
            Self::ApproveForMe => t!("settings.assistant.approval.approve_for_me_description"),
            Self::FullAccess => t!("settings.assistant.approval.full_access_description"),
        }
    }
}

impl Choice for AssistantApproval {
    const ALL: &'static [Self] = &[Self::Ask, Self::ApproveForMe, Self::FullAccess];

    fn key(self) -> &'static str {
        self.core().key()
    }

    fn label(self) -> SharedString {
        match self {
            Self::Ask => t!("settings.assistant.approval.ask"),
            Self::ApproveForMe => t!("settings.assistant.approval.approve_for_me"),
            Self::FullAccess => t!("settings.assistant.approval.full_access"),
        }
    }
}

/// 执行方式: where the assistant's commands run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistantRunIn {
    /// 后台执行: on a channel of its own beside the terminal.
    #[default]
    Background,
    /// 在终端中执行: typed into the terminal.
    Terminal,
}

impl AssistantRunIn {
    pub fn core(self) -> shellrs_assistant::RunIn {
        match self {
            Self::Background => shellrs_assistant::RunIn::Background,
            Self::Terminal => shellrs_assistant::RunIn::Terminal,
        }
    }

    pub fn of(run_in: shellrs_assistant::RunIn) -> Self {
        match run_in {
            shellrs_assistant::RunIn::Background => Self::Background,
            shellrs_assistant::RunIn::Terminal => Self::Terminal,
        }
    }
}

impl Choice for AssistantRunIn {
    const ALL: &'static [Self] = &[Self::Background, Self::Terminal];

    fn key(self) -> &'static str {
        self.core().key()
    }

    fn label(self) -> SharedString {
        match self {
            Self::Background => t!("settings.assistant.run_in.background"),
            Self::Terminal => t!("settings.assistant.run_in.terminal"),
        }
    }
}

/// What 界面字号 offers, in pixels.
pub const INTERFACE_FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 12.0..=20.0;
/// gpui-kit's own base font, which the interface had before it could change;
/// on Windows 14, where its body text then is the system's own 9 points.
pub const DEFAULT_INTERFACE_FONT_SIZE: f32 = if cfg!(windows) { 14.0 } else { 16.0 };

/// 外观 → 常规.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InterfaceSettings {
    /// 界面字号: the base font in pixels, which the interface's text and
    /// spacing follow. Terminals have their own.
    pub font_size: f32,
    /// 紧凑模式: a shorter title bar and status bar, a narrower tool switch
    /// and small buttons in them, so the terminal gets more of the window.
    /// Off until the user turns it on.
    pub compact_mode: bool,
    /// 使用系统标题栏 (issue #196, Linux only): the desktop draws the
    /// windows' title bars and buttons, ShellRS's title bar a row below.
    /// Off: ShellRS draws its own frame, in its theme.
    pub system_title_bar: bool,
}

impl Default for InterfaceSettings {
    fn default() -> Self {
        Self {
            font_size: DEFAULT_INTERFACE_FONT_SIZE,
            compact_mode: false,
            system_title_bar: false,
        }
    }
}

/// The left and right sidebars' widths in pixels as the user dragged
/// them: `None` for one at its default width, which the workspace knows.
/// The right sidebar has two: AI 助手 is wider, for a conversation, and
/// keeps its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarWidths {
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub assistant: Option<f32>,
}

impl SidebarWidths {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whole pixels; what is not a width gives the default.
    fn normalized(self) -> Self {
        let width = |width: Option<f32>| {
            width
                .filter(|width| width.is_finite() && *width > 0.)
                .map(f32::round)
        };
        Self {
            left: width(self.left),
            right: width(self.right),
            assistant: width(self.assistant),
        }
    }
}

/// SFTP → 传输.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferSettings {
    /// 最大同时传输数量: how many files of an upload or a download move at
    /// once; the rest wait their turn.
    pub parallel: usize,
}

impl Default for TransferSettings {
    fn default() -> Self {
        Self {
            parallel: DEFAULT_PARALLEL_TRANSFERS,
        }
    }
}

/// SFTP → 文件侧栏: the right sidebar's 文件.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileSidebarSettings {
    /// 自动检测目录配置: on showing 文件, see whether the host's shell reports
    /// its folder and offer to set it up if not; also whether 文件 follows
    /// the terminal's folder to begin with, on a host whose 目录跟随 the
    /// user has not switched (`Host::directory_follow`). On unless turned
    /// off.
    pub detect_directory_follow: bool,
}

impl Default for FileSidebarSettings {
    fn default() -> Self {
        Self {
            detect_directory_follow: true,
        }
    }
}

/// A button of the title bar that 外观 → 标题栏功能 can hide (issue #228).
/// 设置 always shows, as the way back here, and so does the update's while
/// one waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBarButton {
    Hosts,
    Forwards,
    Credentials,
    Status,
    LocalTerminal,
    /// The ⌄ beside 新建本地终端: a terminal with another shell.
    LocalShells,
    QuickConnect,
    TemporaryConnection,
    Theme,
}

impl TitleBarButton {
    /// In the title bar's order: the left side, then the right.
    pub const ALL: [Self; 9] = [
        Self::Hosts,
        Self::Forwards,
        Self::Credentials,
        Self::Status,
        Self::LocalTerminal,
        Self::LocalShells,
        Self::QuickConnect,
        Self::TemporaryConnection,
        Self::Theme,
    ];

    /// Its name in `settings.json`, which a release can't change.
    pub fn key(self) -> &'static str {
        match self {
            Self::Hosts => "hosts",
            Self::Forwards => "forwards",
            Self::Credentials => "credentials",
            Self::Status => "status",
            Self::LocalTerminal => "local-terminal",
            Self::LocalShells => "local-shells",
            Self::QuickConnect => "quick-connect",
            Self::TemporaryConnection => "temporary-connection",
            Self::Theme => "theme",
        }
    }
}

/// 外观 → 标题栏功能 (issue #228): the title bar's buttons the user took out,
/// by `TitleBarButton::key`. Every button shows until taken out, so one added
/// later shows too; a key this version doesn't know, a newer one's button,
/// is kept for the version that does, and a value that isn't a name is
/// dropped on its own. `settings::apply` puts it where the title bar reads
/// it, as with 紧凑模式.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct TitleBarButtons {
    hidden: Vec<String>,
}

impl gpui_kit::Global for TitleBarButtons {}

impl<'de> Deserialize<'de> for TitleBarButtons {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let mut hidden: Vec<String> = Vec::new();
        for key in value["hidden"].as_array().into_iter().flatten() {
            if let Some(key) = key.as_str()
                && !hidden.iter().any(|known| known == key)
            {
                hidden.push(key.to_owned());
            }
        }
        Ok(Self { hidden })
    }
}

impl TitleBarButtons {
    pub fn shows(&self, button: TitleBarButton) -> bool {
        !self.hidden.iter().any(|key| key == button.key())
    }

    /// Show `button`, or take it out.
    pub fn set(&mut self, button: TitleBarButton, shown: bool) {
        self.hidden.retain(|key| key != button.key());
        if !shown {
            self.hidden.push(button.key().to_owned());
        }
    }

    /// Whether every button shows, a newer version's included.
    pub fn is_default(&self) -> bool {
        self.hidden.is_empty()
    }

    /// Every button back.
    pub fn reset(&mut self) {
        self.hidden.clear();
    }
}

/// 终端 → 侧栏功能: the tools the user offers in the right sidebar or takes
/// out of it, by `ToolKind::key`; a tool not in it has its default. So a
/// tool added later comes with its own default, and a key this version does
/// not know (a newer one's tool) is kept for the version that does. A value
/// that is not a yes or no is dropped on its own.
///
/// `order` is how the user lined the tools up by dragging them in 侧栏功能,
/// first to last, kept only while it differs from `ToolKind::ALL`'s, so an
/// unchanged page writes none and a file from before the feature reads the
/// same as always.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SidebarTools {
    tools: BTreeMap<String, bool>,
    order: Vec<String>,
}

impl Serialize for SidebarTools {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap as _;
        let mut map = serializer
            .serialize_map(Some(self.tools.len() + usize::from(!self.order.is_empty())))?;
        for (key, shown) in &self.tools {
            map.serialize_entry(key, shown)?;
        }
        if !self.order.is_empty() {
            map.serialize_entry("order", &self.order)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for SidebarTools {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let values = BTreeMap::<String, serde_json::Value>::deserialize(deserializer)?;
        let mut this = Self::default();
        for (key, value) in values {
            if key == "order" {
                this.order = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|tool| tool.as_str().map(str::to_owned))
                    .collect();
            } else if let Some(shown) = value.as_bool() {
                this.tools.insert(key, shown);
            }
        }
        Ok(this)
    }
}

impl SidebarTools {
    pub fn shows(&self, tool: ToolKind) -> bool {
        self.tools
            .get(tool.key())
            .copied()
            .unwrap_or(tool.shown_by_default())
    }

    /// Offer `tool`, or not. Its default is stored as no change.
    pub fn set(&mut self, tool: ToolKind, shown: bool) {
        if shown == tool.shown_by_default() {
            self.tools.remove(tool.key());
        } else {
            self.tools.insert(tool.key().to_owned(), shown);
        }
    }

    /// The tools in the order the right sidebar beside a remote terminal
    /// offers them, first to last: the one the user dragged them into in
    /// 侧栏功能, or `ToolKind::ALL`'s while they have not. The three beside
    /// a local terminal keep their own order. A key the order names twice or never costs
    /// nothing, and a tool it misses comes after the ones it names, in
    /// `ToolKind::ALL`'s place, so one added later still shows up.
    pub fn order(&self) -> Vec<ToolKind> {
        let mut order = Vec::with_capacity(self.order.len());
        for tool in self.order.iter().filter_map(|key| ToolKind::from_key(key)) {
            if !order.contains(&tool) {
                order.push(tool);
            }
        }
        for tool in ToolKind::ALL {
            if !order.contains(&tool) {
                order.push(tool);
            }
        }
        order
    }

    /// Move `tool` after `target` when it says so, before it otherwise, and
    /// to the end of the row the tool is on when there is no target: where a
    /// drag in 侧栏功能 landed. Dropping a tool on itself, or beside one
    /// the page does not offer, changes nothing.
    pub fn move_tool(&mut self, tool: ToolKind, target: Option<(ToolKind, bool)>) {
        let shown = self.shows(tool);
        let mut order = self.order();
        let Some(from) = order.iter().position(|t| *t == tool) else {
            return;
        };
        order.remove(from);
        let at = match target {
            Some((target, _)) if target == tool => return,
            Some((target, after)) => {
                let Some(ix) = order.iter().position(|t| *t == target) else {
                    return;
                };
                if after { ix + 1 } else { ix }
            }
            None => order
                .iter()
                .rposition(|t| self.shows(*t) == shown)
                .map_or(order.len(), |ix| ix + 1),
        };
        order.insert(at, tool);
        if order == ToolKind::ALL {
            self.order.clear();
        } else {
            self.order = order
                .into_iter()
                .map(|tool| tool.key().to_owned())
                .collect();
        }
    }

    /// Whether every tool this version knows has its default, in its own
    /// order too.
    pub fn is_default(&self) -> bool {
        self.order.is_empty()
            && ToolKind::ALL
                .iter()
                .all(|tool| self.shows(*tool) == tool.shown_by_default())
    }

    /// Every tool this version knows back to its default, in its own order.
    pub fn reset(&mut self) {
        for tool in ToolKind::ALL {
            self.tools.remove(tool.key());
        }
        self.order.clear();
    }
}

/// A tool by its `ToolKind::key`. A key this version does not know, or a
/// value that is not a key, reads as no tool: one stray value must not
/// cost the rest of the file.
mod tool_by_key {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::app::ToolKind;

    pub fn serialize<S: Serializer>(
        tool: &Option<ToolKind>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        tool.map(ToolKind::key).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<ToolKind>, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(value.as_str().and_then(ToolKind::from_key))
    }
}

/// 应用 → 窗口: what the next launch restores, and how closing behaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    /// 记住窗口大小: its size, and whether it was maximized.
    pub remember_size: bool,
    /// 记住窗口位置: where it was, on which screen.
    pub remember_position: bool,
    /// Windows only: hide the window in the notification area instead of
    /// quitting when its close button is clicked. Off until enabled.
    pub close_to_tray: bool,
    /// 退出前确认: ask before quitting while any tab is open (issue #152).
    /// Unsaved files are asked about either way.
    pub confirm_quit: bool,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            remember_size: true,
            remember_position: true,
            close_to_tray: false,
            confirm_quit: true,
        }
    }
}

/// 外观 → 主题: by key, the theme used while the app is light and the one
/// while it is dark, and whether the app takes its colors or only the
/// terminals do. Either may be a theme made for the other appearance
/// (issue #223): a light interface with a dark terminal, as in Xshell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalThemeSettings {
    pub light: String,
    pub dark: String,
    /// 界面跟随主题. Off until the user turns it on: the app keeps
    /// gpui-kit's own neutral light or dark colors.
    pub app_follows: bool,
}

impl Default for TerminalThemeSettings {
    fn default() -> Self {
        Self {
            light: TerminalTheme::default_for(ThemeMode::Light).key().into(),
            dark: TerminalTheme::default_for(ThemeMode::Dark).key().into(),
            app_follows: false,
        }
    }
}

impl TerminalThemeSettings {
    /// The theme the app's colors come from for `mode`: the chosen one when
    /// the app follows it and it is made for `mode`, otherwise the default,
    /// ShellRS Light or Dark. A dark theme chosen for light colors only the
    /// terminals: the interface following it would be dark while the app is
    /// light.
    pub fn app_theme(&self, mode: ThemeMode) -> &'static TerminalTheme {
        let chosen = self.theme(mode);
        if self.app_follows && chosen.mode() == mode {
            chosen
        } else {
            TerminalTheme::default_for(mode)
        }
    }

    /// Whether both columns have their defaults, the switch aside.
    pub fn is_default_choice(&self) -> bool {
        let default = Self::default();
        self.light == default.light && self.dark == default.dark
    }

    /// Both columns back to their defaults, the switch left as it is.
    pub fn reset_choice(&mut self) {
        let default = Self::default();
        self.light = default.light;
        self.dark = default.dark;
    }

    /// The theme for `mode`, made for either appearance. A key this version
    /// does not know (from a newer one, or a typo) gives way to the default
    /// rather than failing the file.
    pub fn theme(&self, mode: ThemeMode) -> &'static TerminalTheme {
        let key = match mode {
            ThemeMode::Light => &self.light,
            ThemeMode::Dark => &self.dark,
        };
        TerminalTheme::find(key).unwrap_or_else(|| TerminalTheme::default_for(mode))
    }

    /// Use `theme`, made for either appearance, while the app is `mode`.
    pub fn choose(&mut self, mode: ThemeMode, theme: &TerminalTheme) {
        let key = theme.key().to_string();
        match mode {
            ThemeMode::Light => self.light = key,
            ThemeMode::Dark => self.dark = key,
        }
    }
}

/// 外观 → 浅色背景图, 深色背景图: the picture behind the terminals' text
/// while the app is light, and the one while it is dark.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalBackgroundSettings {
    pub light: BackgroundImageSettings,
    pub dark: BackgroundImageSettings,
}

impl TerminalBackgroundSettings {
    pub fn for_mode(&self, mode: ThemeMode) -> &BackgroundImageSettings {
        match mode {
            ThemeMode::Light => &self.light,
            ThemeMode::Dark => &self.dark,
        }
    }

    pub fn for_mode_mut(&mut self, mode: ThemeMode) -> &mut BackgroundImageSettings {
        match mode {
            ThemeMode::Light => &mut self.light,
            ThemeMode::Dark => &mut self.dark,
        }
    }

    fn normalized(self) -> Self {
        Self {
            light: self.light.normalized(),
            dark: self.dark.normalized(),
        }
    }
}

/// How much of the picture shows through the terminal's color by default.
pub const DEFAULT_BACKGROUND_OPACITY: f32 = 0.3;

/// One appearance's background picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundImageSettings {
    /// 启用: the terminals show the picture. Off until the user turns it on
    /// or chooses one.
    pub enabled: bool,
    /// 图片: ShellRS's copy of the picture the user chose, kept in the data
    /// directory's `backgrounds`. The file names it by its name there, so a
    /// portable copy can move; `SettingsStore::settings` gives it in full.
    pub image: Option<PathBuf>,
    /// 透明度: how much of the picture shows through the terminal's
    /// background color laid over it like a veil, from 0 (none) to 1 (all
    /// of it, no veil).
    pub opacity: f32,
}

impl Default for BackgroundImageSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            image: None,
            opacity: DEFAULT_BACKGROUND_OPACITY,
        }
    }
}

impl BackgroundImageSettings {
    /// The picture the terminals show, when they show one.
    pub fn shown(&self) -> Option<&Path> {
        self.image.as_deref().filter(|_| self.enabled)
    }

    fn normalized(self) -> Self {
        Self {
            enabled: self.enabled,
            image: self.image.filter(|image| !image.as_os_str().is_empty()),
            opacity: if self.opacity.is_finite() {
                self.opacity.clamp(0., 1.)
            } else {
                DEFAULT_BACKGROUND_OPACITY
            },
        }
    }
}

/// 关键字高亮: whether terminals color their text by the rules, and the
/// rules, in the order they win where they overlap. Off until the user turns
/// it on. A file without the rules gets the examples a new installation
/// starts with, ready once it is on; one the user emptied stays empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalHighlightSettings {
    /// 启用关键字高亮. Off, no rule colors anything or notifies.
    pub enabled: bool,
    #[serde(deserialize_with = "readable_rules")]
    pub rules: Vec<HighlightRule>,
}

impl Default for TerminalHighlightSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            rules: default_rules(),
        }
    }
}

/// The rules the file holds that this version can read. One it cannot (a
/// color from a newer version, a hand-made typo) is dropped on its own:
/// failing the whole file would put every setting back to its default.
fn readable_rules<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<HighlightRule>, D::Error> {
    let values = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

/// 终端 → 本地终端.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalTerminalSettings {
    /// The program new and restarted local terminals run, a path or a
    /// command with any arguments, as typed. `None` is the system's default
    /// shell, found anew each time.
    pub shell: Option<String>,
    /// 保留终端内容: a 项目 terminal's last lines of output, kept when it
    /// closes and drawn again when it opens. On until the user turns it off.
    pub keep_output: bool,
}

impl Default for LocalTerminalSettings {
    fn default() -> Self {
        Self {
            shell: None,
            keep_output: true,
        }
    }
}

/// 终端 → 通知: what a terminal may tell the user about while they look
/// elsewhere. Both on until the user turns them off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationSettings {
    /// 程序发送的通知: OSC 9 and 777.
    pub programs: bool,
    /// 响铃时通知.
    pub bell: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            programs: true,
            bell: true,
        }
    }
}

/// 外部 CLI.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExternalCliSettings {
    /// Whether the `shellrs` command may use the saved hosts. Off until
    /// the user turns it on.
    pub enabled: bool,
}

/// 同步: where it goes through. Its keys and a WebDAV password are in the
/// keychain, its state in the database.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSettings {
    /// Where, while sync is on.
    pub location: Option<SyncLocation>,
}

/// 关于 → 应用更新.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// 自动升级: look for a newer ShellRS in the background and download
    /// it. On unless the user turns it off.
    pub automatic: bool,
    /// 更新渠道. A release build starts on the channel it was built for.
    pub channel: Channel,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            automatic: true,
            channel: Channel::of_this_build().unwrap_or(Channel::Stable),
        }
    }
}

/// 关于 → 隐私.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalyticsSettings {
    /// 发送匿名使用统计. On unless the user turns it off.
    pub enabled: bool,
}

impl Default for AnalyticsSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

impl Choice for Channel {
    const ALL: &'static [Self] = &[Self::Stable, Self::Beta];

    fn key(self) -> &'static str {
        Channel::key(self)
    }

    fn label(self) -> SharedString {
        match self {
            Self::Stable => t!("settings.channel.stable"),
            Self::Beta => "Beta".into(),
        }
    }
}

impl Choice for FileIconStyle {
    const ALL: &'static [Self] = &[Self::Monochrome, Self::Color];

    fn key(self) -> &'static str {
        match self {
            Self::Monochrome => "monochrome",
            Self::Color => "color",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::Monochrome => t!("settings.file_icons.monochrome"),
            Self::Color => t!("settings.file_icons.color"),
        }
    }
}

impl Choice for SftpPaneLayout {
    const ALL: &'static [Self] = &[Self::LocalLeft, Self::RemoteLeft];

    fn key(self) -> &'static str {
        match self {
            Self::LocalLeft => "local_left",
            Self::RemoteLeft => "remote_left",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::LocalLeft => t!("settings.sftp_pane_layout.local_left"),
            Self::RemoteLeft => t!("settings.sftp_pane_layout.remote_left"),
        }
    }
}

impl Choice for TerminalCursorStyle {
    const ALL: &'static [Self] = &[Self::Block, Self::Underline, Self::Beam];

    fn key(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Underline => "underline",
            Self::Beam => "beam",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::Block => t!("settings.cursor_style.block"),
            Self::Underline => t!("settings.cursor_style.underline"),
            Self::Beam => t!("settings.cursor_style.beam"),
        }
    }
}

impl Choice for ClickAction {
    const ALL: &'static [Self] = &[Self::Nothing, Self::Paste, Self::Menu];

    fn key(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Paste => "paste",
            Self::Menu => "menu",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::Nothing => t!("settings.click_action.nothing"),
            Self::Paste => t!("settings.click_action.paste"),
            Self::Menu => t!("settings.click_action.menu"),
        }
    }
}

impl AppSettings {
    /// The global CLI switch always applies, including behind the password gate.
    pub fn is_external_cli_allowed(&self, locked: bool) -> bool {
        self.external_cli.enabled && (!locked || self.app_lock_allow_cli)
    }

    /// The settings with every number in the range the app accepts. Applied
    /// to what the file holds and to every change, so neither a hand-edited
    /// file nor a typed value can give the terminal a size of zero.
    pub fn normalized(mut self) -> Self {
        self.terminal_font = self.terminal_font.normalized();
        // Whole pixels in range; what is not a number gives the default.
        let size = self.interface.font_size;
        self.interface.font_size = if size.is_finite() {
            size.clamp(
                *INTERFACE_FONT_SIZE_RANGE.start(),
                *INTERFACE_FONT_SIZE_RANGE.end(),
            )
            .round()
        } else {
            DEFAULT_INTERFACE_FONT_SIZE
        };
        self.sidebar_widths = self.sidebar_widths.normalized();
        self.terminal_background = self.terminal_background.normalized();
        // The examples of old as they came are today's presets.
        if are_former_examples(&self.terminal_highlight.rules) {
            self.terminal_highlight.rules = default_rules();
        }
        self.transfers.parallel = self.transfers.parallel.clamp(
            *PARALLEL_TRANSFERS_RANGE.start(),
            *PARALLEL_TRANSFERS_RANGE.end(),
        );
        self.local_terminal.shell = self
            .local_terminal
            .shell
            .map(|shell| shell.trim().to_string())
            .filter(|shell| !shell.is_empty());
        self.external_editor = self.external_editor.normalized();
        self.local_folders = self.local_folders.normalized();
        self.queue_heights = self.queue_heights.normalized();
        self
    }
}

/// 终端 → 字体配置.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalFontSettings {
    /// `None` is the theme's monospace family (Menlo on macOS).
    pub family: Option<String>,
    /// Pixels.
    pub size: f32,
    /// A multiple of `size`.
    pub line_height: f32,
}

impl Default for TerminalFontSettings {
    fn default() -> Self {
        Self {
            family: None,
            size: DEFAULT_FONT_SIZE,
            line_height: DEFAULT_LINE_HEIGHT,
        }
    }
}

impl TerminalFontSettings {
    /// Whole pixels, and line heights to two decimals, each within the
    /// terminal's range. A value that is not a number falls back to its
    /// default.
    fn normalized(mut self) -> Self {
        let clamp = |value: f32, range: std::ops::RangeInclusive<f32>, default: f32| {
            if value.is_finite() {
                value.clamp(*range.start(), *range.end())
            } else {
                default
            }
        };
        self.size = clamp(self.size, FONT_SIZE_RANGE, DEFAULT_FONT_SIZE).round();
        self.line_height =
            (clamp(self.line_height, LINE_HEIGHT_RANGE, DEFAULT_LINE_HEIGHT) * 100.).round() / 100.;
        self.family = self.family.filter(|family| !family.trim().is_empty());
        self
    }
}

/// A setting with a fixed set of values, shown as a dropdown.
pub trait Choice: Copy + PartialEq + 'static {
    /// Every value, in the order the dropdown lists them.
    const ALL: &'static [Self];
    /// How the value is written in the settings file.
    fn key(self) -> &'static str;
    fn label(self) -> SharedString;

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|choice| choice.key() == key)
    }
}

impl Choice for ProxyMode {
    const ALL: &'static [Self] = &[Self::System, Self::Off, Self::Manual];

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Off => "off",
            Self::Manual => "manual",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::System => t!("settings.network.proxy.system"),
            Self::Off => t!("settings.network.proxy.off"),
            Self::Manual => t!("settings.network.proxy.manual"),
        }
    }
}

/// 界面语言, for ShellRS's text and gpui-kit's own. It changes the window
/// at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterfaceLanguage {
    // A settings file written before there was English says `zh-CN`, as
    // the default was then, and stays Chinese.
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "zh-CN")]
    SimplifiedChinese,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "ja")]
    Japanese,
}

impl Choice for InterfaceLanguage {
    const ALL: &'static [Self] = &[
        Self::System,
        Self::SimplifiedChinese,
        Self::English,
        Self::Japanese,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::SimplifiedChinese => "zh-CN",
            Self::English => "en",
            Self::Japanese => "ja",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::System => t!("settings.choice.system"),
            // A language is named in itself, so it can be found by someone
            // who cannot read the rest of the menu.
            Self::SimplifiedChinese => "简体中文".into(), // i18n: keep
            Self::English => "English".into(),
            Self::Japanese => "日本語".into(), // i18n: keep
        }
    }
}

impl InterfaceLanguage {
    /// The locale the interface runs in. `system` is the operating system's
    /// preferred language tag, such as `zh-Hans-CN`, `ja-JP` or `en-US`; any
    /// Chinese gets Simplified Chinese, the only Chinese there is, Japanese
    /// Japanese, and anything else English. When the system does not say,
    /// the interface stays Chinese.
    pub fn locale(self, system: Option<&str>) -> &'static str {
        match self {
            Self::SimplifiedChinese => "zh-CN",
            Self::English => "en",
            Self::Japanese => "ja",
            Self::System => match system {
                Some(tag) => {
                    let language = tag.split(['-', '_']).next().unwrap_or_default();
                    if language.eq_ignore_ascii_case("zh") {
                        "zh-CN"
                    } else if language.eq_ignore_ascii_case("ja") {
                        "ja"
                    } else {
                        "en"
                    }
                }
                None => "zh-CN",
            },
        }
    }

    /// `locale` with the operating system's preferred language.
    pub fn resolved(self) -> &'static str {
        self.locale(sys_locale::get_locale().as_deref())
    }
}

/// 应用外观.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    #[serde(rename = "dark")]
    Dark,
    #[serde(rename = "light")]
    Light,
    #[default]
    #[serde(rename = "system")]
    System,
}

impl Choice for Appearance {
    const ALL: &'static [Self] = &[Self::Dark, Self::Light, Self::System];

    fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::Dark => t!("settings.appearance.dark"),
            Self::Light => t!("settings.appearance.light"),
            Self::System => t!("settings.choice.system"),
        }
    }
}

impl Appearance {
    /// The theme to use while the window has `window` appearance.
    pub fn theme_mode(self, window: WindowAppearance) -> ThemeMode {
        match self {
            Self::Dark => ThemeMode::Dark,
            Self::Light => ThemeMode::Light,
            Self::System => window.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_pictures_are_off_until_chosen_and_a_stray_value_is_put_right() {
        // A file from before has none.
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let background = settings.terminal_background.for_mode(mode);
            assert_eq!(*background, BackgroundImageSettings::default());
            assert!(!background.enabled && background.image.is_none());
            assert_eq!(background.opacity, DEFAULT_BACKGROUND_OPACITY);
            assert_eq!(background.shown(), None);
        }

        let settings: AppSettings = serde_json::from_str(
            r#"{"terminal_background":{
                "light":{"enabled":true,"image":"","opacity":7},
                "dark":{"enabled":true,"image":"night.png","opacity":-1}}}"#,
        )
        .unwrap();
        let settings = settings.normalized();
        let light = &settings.terminal_background.light;
        assert_eq!((light.image.as_deref(), light.opacity), (None, 1.));
        // On, but with nothing to show.
        assert_eq!(light.shown(), None);
        let dark = &settings.terminal_background.dark;
        assert_eq!(dark.shown(), Some(Path::new("night.png")));
        assert_eq!(dark.opacity, 0.);

        let mut background = BackgroundImageSettings {
            opacity: f32::NAN,
            ..BackgroundImageSettings::default()
        };
        background = background.normalized();
        assert_eq!(background.opacity, DEFAULT_BACKGROUND_OPACITY);
        background.image = Some("night.png".into());
        assert_eq!(background.shown(), None, "off, it shows nothing");
    }

    #[test]
    fn app_lock_cli_access_requires_the_global_switch_and_explicit_permission() {
        for enabled in [false, true] {
            for allowed in [false, true] {
                let mut settings = AppSettings::default();
                settings.external_cli.enabled = enabled;
                settings.app_lock_allow_cli = allowed;
                assert_eq!(settings.is_external_cli_allowed(false), enabled);
                assert_eq!(settings.is_external_cli_allowed(true), enabled && allowed);
            }
        }
    }

    #[test]
    fn the_file_spells_each_value_as_its_key() {
        fn check<T: Choice + Serialize + for<'de> Deserialize<'de> + std::fmt::Debug>() {
            for &choice in T::ALL {
                let json = serde_json::to_string(&choice).unwrap();
                assert_eq!(json, format!("\"{}\"", choice.key()));
                assert_eq!(serde_json::from_str::<T>(&json).unwrap(), choice);
                assert_eq!(T::from_key(choice.key()), Some(choice));
            }
        }
        check::<InterfaceLanguage>();
        check::<Appearance>();
        check::<ClickAction>();
        check::<TerminalCursorStyle>();
        check::<FileIconStyle>();
        check::<SftpPaneLayout>();
        check::<ProxyMode>();
        assert_eq!(Appearance::from_key("sepia"), None);
    }

    #[test]
    fn a_file_missing_a_setting_keeps_its_default() {
        let settings: AppSettings = serde_json::from_str(r#"{"appearance":"dark"}"#).unwrap();
        assert_eq!(settings.appearance, Appearance::Dark);
        assert_eq!(settings.app_lock_idle_minutes, 0);
        assert!(!settings.app_lock_allow_cli);
        assert_eq!(settings.language, InterfaceLanguage::default());
        let settings: AppSettings = serde_json::from_str(r#"{"later":1}"#).unwrap();
        assert_eq!(settings, AppSettings::default());
        assert_eq!(settings.file_size_format, FileSizeFormat::Kilobytes);
        let settings: AppSettings =
            serde_json::from_str(r#"{"file_size_format":"short"}"#).unwrap();
        assert_eq!(settings.file_size_format, FileSizeFormat::Short);
        // The SFTP lists show color icons, as in WinSCP, unless asked not to.
        assert_eq!(AppSettings::default().file_icon_style, FileIconStyle::Color);
        assert_eq!(
            AppSettings::default().sftp_pane_layout,
            SftpPaneLayout::LocalLeft
        );
        // Hidden files are left out unless the file says otherwise, for
        // each side on its own.
        assert_eq!(
            AppSettings::default().show_hidden,
            ShowHiddenFiles::default()
        );
        let settings: AppSettings =
            serde_json::from_str(r#"{"show_hidden":{"remote":true}}"#).unwrap();
        assert!(settings.show_hidden.remote);
        assert!(!settings.show_hidden.local);
        // 文件 looks for and follows the terminal's folder unless told not to.
        assert!(AppSettings::default().file_sidebar.detect_directory_follow);
        let settings: AppSettings = serde_json::from_str(r#"{"file_sidebar":{}}"#).unwrap();
        assert!(settings.file_sidebar.detect_directory_follow);
        let settings: AppSettings =
            serde_json::from_str(r#"{"file_sidebar":{"detect_directory_follow":false}}"#).unwrap();
        assert!(!settings.file_sidebar.detect_directory_follow);
    }

    /// 侧栏功能: every tool but GPU/NPU until the user says otherwise, and
    /// only what differs from that in the file.
    #[test]
    fn the_sidebar_offers_its_usual_tools_until_told_otherwise() {
        let tools = AppSettings::default().sidebar_tools;
        assert!(tools.is_default());
        assert!(tools.shows(ToolKind::Monitor));
        assert!(!tools.shows(ToolKind::Gpu));

        let mut tools = SidebarTools::default();
        tools.set(ToolKind::Gpu, true);
        tools.set(ToolKind::Docker, false);
        assert!(!tools.is_default());
        assert_eq!(
            serde_json::to_value(&tools).unwrap(),
            serde_json::json!({"docker": false, "gpu": true})
        );
        // Back to its default is no change at all.
        tools.set(ToolKind::Docker, true);
        assert_eq!(
            serde_json::to_value(&tools).unwrap(),
            serde_json::json!({"gpu": true})
        );
        tools.reset();
        assert_eq!(tools, SidebarTools::default());

        // A newer version's tool is kept; a value that is no yes or no
        // costs only itself.
        let settings: AppSettings = serde_json::from_str(
            r#"{"sidebar_tools":{"gpu":true,"k8s":true,"docker":"no","history":false}}"#,
        )
        .unwrap();
        let tools = settings.sidebar_tools;
        assert!(tools.shows(ToolKind::Gpu));
        assert!(tools.shows(ToolKind::Docker));
        assert!(!tools.shows(ToolKind::History));
        assert_eq!(
            serde_json::to_value(&tools).unwrap(),
            serde_json::json!({"gpu": true, "history": false, "k8s": true})
        );
        let mut tools = tools;
        tools.reset();
        assert!(tools.is_default());
        assert_eq!(
            serde_json::to_value(&tools).unwrap(),
            serde_json::json!({"k8s": true}),
            "not this version's to reset"
        );
    }

    /// 外观 → 标题栏功能 (issue #228): every button shows until taken out,
    /// and a newer version's button it doesn't know stays out.
    #[test]
    fn the_title_bar_shows_every_button_until_one_is_taken_out() {
        let settings = AppSettings::default();
        assert!(
            TitleBarButton::ALL
                .iter()
                .all(|button| settings.title_bar.shows(*button))
        );
        assert!(settings.title_bar.is_default());

        let mut buttons = TitleBarButtons::default();
        buttons.set(TitleBarButton::Forwards, false);
        buttons.set(TitleBarButton::LocalShells, false);
        buttons.set(TitleBarButton::LocalShells, false);
        assert!(!buttons.shows(TitleBarButton::Forwards));
        assert!(!buttons.shows(TitleBarButton::LocalShells));
        assert!(buttons.shows(TitleBarButton::LocalTerminal));
        assert_eq!(
            serde_json::to_value(&buttons).unwrap(),
            serde_json::json!({"hidden": ["forwards", "local-shells"]})
        );
        buttons.set(TitleBarButton::Forwards, true);
        assert!(buttons.shows(TitleBarButton::Forwards));

        // A key it doesn't know is kept, a value that is no name dropped,
        // and the rest of the settings read as ever.
        let settings: AppSettings = serde_json::from_str(
            r#"{"title_bar":{"hidden":["theme","clock",3,"theme"]},"compose_pane":true}"#,
        )
        .unwrap();
        assert!(settings.compose_pane);
        assert!(!settings.title_bar.shows(TitleBarButton::Theme));
        assert_eq!(
            serde_json::to_value(&settings.title_bar).unwrap(),
            serde_json::json!({"hidden": ["theme", "clock"]})
        );
        let mut buttons = settings.title_bar;
        buttons.reset();
        assert!(buttons.is_default());
        let settings: AppSettings = serde_json::from_str(r#"{"title_bar":7}"#).unwrap();
        assert!(settings.title_bar.is_default());
    }

    /// 侧栏功能: dragging the icons lines them up, and dragging them back
    /// to the usual order leaves nothing behind in the file.
    #[test]
    fn dragging_the_sidebar_tools_lays_them_out() {
        let mut tools = SidebarTools::default();
        assert_eq!(tools.order(), ToolKind::ALL.to_vec());

        // 文件 first, before 命令片段.
        tools.move_tool(ToolKind::Files, Some((ToolKind::Snippets, false)));
        assert!(!tools.is_default());
        assert_eq!(tools.order()[0], ToolKind::Files);
        assert_eq!(tools.order()[1], ToolKind::Snippets);

        // The order is in the file, first to last.
        let json = serde_json::to_value(&tools).unwrap();
        assert_eq!(json["order"][0], "files");
        assert_eq!(json["order"][1], "snippets");
        assert_eq!(json["order"][2], "history");

        // Back to the usual order is no change at all.
        tools.move_tool(ToolKind::Files, Some((ToolKind::History, true)));
        assert!(tools.is_default());
        assert_eq!(tools, SidebarTools::default());

        // A drop on the row itself takes the tool to the end of its row.
        let mut tools = SidebarTools::default();
        tools.move_tool(ToolKind::Files, None);
        assert_eq!(tools.order()[0], ToolKind::Snippets);
        assert_eq!(tools.order()[1], ToolKind::History);
        assert_eq!(tools.order()[2], ToolKind::Assistant);
        assert_eq!(
            tools.order().last(),
            Some(&ToolKind::Files),
            "the end of the row it is shown on"
        );

        // A key the order names twice or not at all costs nothing, one it
        // names keeps its place, and a tool a newer version offers joins
        // at its usual place.
        let settings: AppSettings = serde_json::from_str(
            r#"{"sidebar_tools":{"order":["files","files","snippets","k8s","gpu"]}}"#,
        )
        .unwrap();
        let mut tools = settings.sidebar_tools;
        assert_eq!(tools.order()[0], ToolKind::Files);
        assert_eq!(tools.order()[1], ToolKind::Snippets);
        assert_eq!(tools.order()[2], ToolKind::Gpu);
        assert_eq!(
            tools.order().last(),
            Some(&ToolKind::Projects),
            "in ToolKind::ALL's place"
        );

        tools.reset();
        assert_eq!(tools, SidebarTools::default());
    }

    /// The sidebar beside local terminals: hidden until opened, by key in
    /// the file, and hidden again for a value it does not know.
    #[test]
    fn the_local_sidebar_keeps_its_tool_by_key() {
        assert_eq!(AppSettings::default().local_sidebar_tool, None);
        assert!(ToolKind::Projects.shown_by_default());
        let settings = AppSettings {
            local_sidebar_tool: Some(ToolKind::Projects),
            ..AppSettings::default()
        };
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json["local_sidebar_tool"], "projects");
        let read: AppSettings = serde_json::from_value(json).unwrap();
        assert_eq!(read, settings);
        for stray in [r#""notes""#, "3", "{}", "null"] {
            let read: AppSettings = serde_json::from_str(&format!(
                r#"{{"local_sidebar_tool":{stray},"sidebar_tools":{{"gpu":true}}}}"#
            ))
            .unwrap();
            assert_eq!(read.local_sidebar_tool, None, "{stray}");
            assert!(read.sidebar_tools.shows(ToolKind::Gpu));
        }
    }

    /// 保留终端内容 is on in a file from before it, as in a new one.
    #[test]
    fn terminal_output_is_kept_unless_turned_off() {
        assert!(AppSettings::default().local_terminal.keep_output);
        let read: AppSettings =
            serde_json::from_str(r#"{"local_terminal":{"shell":"/bin/zsh"}}"#).unwrap();
        assert!(read.local_terminal.keep_output);
        let read: AppSettings =
            serde_json::from_str(r#"{"local_terminal":{"keep_output":false}}"#).unwrap();
        assert!(!read.local_terminal.keep_output);
    }

    /// 界面字号: gpui-kit's 16 (14 on Windows) until changed, whole pixels
    /// within 12–20.
    #[test]
    fn the_interface_font_stays_as_it_was_until_changed() {
        let default = if cfg!(windows) { 14. } else { 16. };
        assert_eq!(AppSettings::default().interface.font_size, default);
        let settings: AppSettings = serde_json::from_str(r#"{"interface":{}}"#).unwrap();
        assert_eq!(settings.interface.font_size, default);
        for (written, kept) in [
            (14., 14.),
            (14.6, 15.),
            (8., 12.),
            (30., 20.),
            (f32::NAN, default),
        ] {
            let settings = AppSettings {
                interface: InterfaceSettings {
                    font_size: written,
                    ..InterfaceSettings::default()
                },
                ..AppSettings::default()
            };
            assert_eq!(settings.normalized().interface.font_size, kept, "{written}");
        }
    }

    /// 紧凑模式: off on a fresh install and on settings written by a
    /// version that did not have it; on only when asked for.
    #[test]
    fn compact_mode_is_off_until_turned_on() {
        assert!(!AppSettings::default().interface.compact_mode);
        let settings: AppSettings = serde_json::from_str(r#"{"interface":{}}"#).unwrap();
        assert!(!settings.interface.compact_mode);
        let settings: AppSettings =
            serde_json::from_str(r#"{"interface":{"compact_mode":true}}"#).unwrap();
        assert!(settings.interface.compact_mode);
    }

    /// 使用系统标题栏: ShellRS draws its own frame on a fresh install and
    /// with settings written before the choice was there.
    #[test]
    fn shellrs_draws_its_frame_until_asked_for_the_systems() {
        assert!(!AppSettings::default().interface.system_title_bar);
        let settings: AppSettings = serde_json::from_str(r#"{"interface":{}}"#).unwrap();
        assert!(!settings.interface.system_title_bar);
        let settings: AppSettings =
            serde_json::from_str(r#"{"interface":{"system_title_bar":true}}"#).unwrap();
        assert!(settings.interface.system_title_bar);
    }

    /// 最大同时传输数量: three unless the file says otherwise, and never
    /// beyond what the settings page offers.
    #[test]
    fn transfers_run_three_at_once_unless_the_file_says_otherwise() {
        assert_eq!(AppSettings::default().transfers.parallel, 3);
        let settings: AppSettings = serde_json::from_str(r#"{"transfers":{}}"#).unwrap();
        assert_eq!(settings.transfers.parallel, 3);
        let settings: AppSettings =
            serde_json::from_str(r#"{"transfers":{"parallel":6}}"#).unwrap();
        assert_eq!(settings.normalized().transfers.parallel, 6);
        for (written, kept) in [(0, 1), (50, 10)] {
            let settings = AppSettings {
                transfers: TransferSettings { parallel: written },
                ..AppSettings::default()
            };
            assert_eq!(settings.normalized().transfers.parallel, kept);
        }
    }

    #[test]
    fn local_terminals_run_the_default_shell_unless_the_file_names_one() {
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.local_terminal.shell, None);
        let settings: AppSettings =
            serde_json::from_str(r#"{"local_terminal":{"shell":" /bin/zsh -l "}}"#).unwrap();
        assert_eq!(
            settings.normalized().local_terminal.shell.as_deref(),
            Some("/bin/zsh -l")
        );
        let blank = AppSettings {
            local_terminal: LocalTerminalSettings {
                shell: Some("  ".into()),
                ..LocalTerminalSettings::default()
            },
            ..AppSettings::default()
        };
        assert_eq!(blank.normalized(), AppSettings::default());
    }

    #[test]
    fn notifications_are_on_unless_the_file_says_otherwise() {
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(settings.notifications.programs && settings.notifications.bell);
        let settings: AppSettings =
            serde_json::from_str(r#"{"notifications":{"bell":false}}"#).unwrap();
        assert!(settings.notifications.programs && !settings.notifications.bell);
    }

    #[test]
    fn highlight_rules_start_as_examples_and_stay_as_the_user_leaves_them() {
        // Off, with the examples each on and quiet, ready for when it is.
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(!settings.terminal_highlight.enabled);
        assert_eq!(settings.terminal_highlight.rules, default_rules());
        assert!(
            default_rules()
                .iter()
                .all(|rule| rule.enabled && !rule.notify)
        );
        let settings: AppSettings =
            serde_json::from_str(r#"{"terminal_highlight":{"enabled":true,"rules":[]}}"#).unwrap();
        assert!(settings.terminal_highlight.enabled);
        assert!(settings.terminal_highlight.rules.is_empty());
        let json = serde_json::to_value(AppSettings::default()).unwrap();
        assert_eq!(
            json["terminal_highlight"]["rules"][1],
            serde_json::json!({
                "enabled": true,
                "pattern": r"\b(?:SUCCESS|SUCCEEDED|OK|PASSED|DONE|READY|HEALTHY|UP|ESTABLISHED|NORMAL|ONLINE|PERMIT|ACTIVE|RUNNING|UNSPEC)\b",
                "note": "成功、正常、连通",
                "color": "#22913e",
                "notify": false
            })
        );
    }

    #[test]
    fn the_examples_of_old_become_the_presets_and_the_users_rules_stay() {
        let examples = r##"{"terminal_highlight":{"enabled":true,"rules":[
            {"enabled":true,"pattern":"ERROR","note":"Error","color":"#e5484d","notify":false},
            {"enabled":true,"pattern":"WARN","note":"Warning","color":"#f5b51c","notify":false},
            {"enabled":true,"pattern":"\\b\\d{1,3}(\\.\\d{1,3}){3}\\b","note":"IPv4 address",
             "color":"#2d8ce6","notify":false}]}}"##;
        let settings: AppSettings = serde_json::from_str(examples).unwrap();
        let settings = settings.normalized();
        assert!(settings.terminal_highlight.enabled);
        assert_eq!(settings.terminal_highlight.rules, default_rules());

        let edited = examples.replace(r#""WARN""#, r#""WARNING""#);
        let settings: AppSettings = serde_json::from_str(&edited).unwrap();
        let rules = settings.normalized().terminal_highlight.rules;
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[1].pattern, "WARNING");
    }

    #[test]
    fn a_rule_this_version_cannot_read_costs_only_itself() {
        let settings: AppSettings = serde_json::from_str(
            r##"{
                "appearance": "dark",
                "terminal_highlight": {"rules": [
                    {"pattern": "FATAL", "color": "orange"},
                    {"pattern": "OOM", "color": "#D946EF", "notify": true},
                    {"pattern": ""},
                    7
                ]}
            }"##,
        )
        .unwrap();
        assert_eq!(settings.appearance, Appearance::Dark);
        let rules = &settings.terminal_highlight.rules;
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].pattern, "OOM");
        assert_eq!(rules[0].color.to_hex(), "#d946ef");
        assert!(rules[0].enabled && rules[0].notify);
        // A row added and not filled in yet stays, to be filled in.
        assert_eq!(rules[1], HighlightRule::default());
    }

    #[test]
    fn terminal_themes_fall_back_to_the_default_for_their_appearance() {
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        let themes = &settings.terminal_theme;
        assert_eq!(themes.light, "shellrs-light");
        assert_eq!(themes.dark, "shellrs-dark");
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            assert_eq!(themes.theme(mode), TerminalTheme::default_for(mode));
        }

        // A key from a newer version gives way on its own side only; a
        // dark theme for light is kept (issue #223).
        let settings: AppSettings = serde_json::from_str(
            r#"{"appearance":"dark","terminal_theme":{"light":"shellrs-dark","dark":"sepia"}}"#,
        )
        .unwrap();
        assert_eq!(settings.appearance, Appearance::Dark);
        let themes = &settings.terminal_theme;
        assert_eq!(
            themes.theme(ThemeMode::Light),
            TerminalTheme::default_for(ThemeMode::Dark)
        );
        assert_eq!(
            themes.theme(ThemeMode::Dark),
            TerminalTheme::default_for(ThemeMode::Dark)
        );

        // Choosing a theme sets the side it is chosen for, by key.
        let mut themes = TerminalThemeSettings::default();
        let dark = TerminalTheme::for_mode(ThemeMode::Dark).last().unwrap();
        themes.choose(ThemeMode::Dark, dark);
        assert_eq!(themes.theme(ThemeMode::Dark), dark);
        assert_eq!(
            themes.theme(ThemeMode::Light),
            TerminalTheme::default_for(ThemeMode::Light)
        );
        assert_eq!(
            serde_json::to_value(&themes).unwrap(),
            serde_json::json!({"light": "shellrs-light", "dark": dark.key(), "app_follows": false})
        );

        // The app stays neutral, the default's colors, gpui-kit's own,
        // unless told to follow; the terminals have the theme either way.
        assert_eq!(
            themes.app_theme(ThemeMode::Dark),
            TerminalTheme::default_for(ThemeMode::Dark)
        );
        let settings: AppSettings =
            serde_json::from_str(r#"{"terminal_theme":{"dark":"nord","app_follows":true}}"#)
                .unwrap();
        let themes = &settings.terminal_theme;
        assert_eq!(themes.theme(ThemeMode::Dark).key(), "nord");
        assert_eq!(themes.app_theme(ThemeMode::Dark).key(), "nord");
        assert!(!themes.is_default_choice());

        // A theme for the other appearance colors the terminals only, even
        // with the app following: Nord while light keeps the app light.
        let mut themes = themes.clone();
        let nord = TerminalTheme::find("nord").unwrap();
        themes.choose(ThemeMode::Light, nord);
        assert_eq!(themes.light, "nord");
        assert_eq!(themes.theme(ThemeMode::Light), nord);
        assert_eq!(
            themes.app_theme(ThemeMode::Light),
            TerminalTheme::default_for(ThemeMode::Light)
        );
    }

    #[test]
    fn the_window_is_remembered_unless_the_file_says_otherwise() {
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(settings.window.remember_size && settings.window.remember_position);
        let settings: AppSettings =
            serde_json::from_str(r#"{"window":{"remember_position":false}}"#).unwrap();
        assert!(settings.window.remember_size && !settings.window.remember_position);
    }

    #[test]
    fn closing_to_the_tray_is_opt_in_and_keeps_older_window_settings() {
        for json in ["{}", r#"{"window":{"remember_position":false}}"#] {
            let settings: AppSettings = serde_json::from_str(json).unwrap();
            assert!(!settings.window.close_to_tray);
            assert!(settings.window.confirm_quit, "asks unless turned off");
        }
        let settings: AppSettings =
            serde_json::from_str(r#"{"window":{"close_to_tray":true}}"#).unwrap();
        assert!(settings.window.close_to_tray);
        assert!(settings.window.remember_size && settings.window.remember_position);
    }

    #[test]
    fn terminals_show_the_menu_and_copy_only_on_command_unless_the_file_says_otherwise() {
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(!settings.terminal_interaction.copy_on_select);
        assert_eq!(settings.terminal_interaction.right_click, ClickAction::Menu);
        assert_eq!(
            settings.terminal_interaction.middle_click,
            ClickAction::Nothing
        );
        let settings: AppSettings =
            serde_json::from_str(r#"{"terminal_interaction":{"right_click":"paste"}}"#).unwrap();
        assert!(!settings.terminal_interaction.copy_on_select);
        assert_eq!(
            settings.terminal_interaction.right_click,
            ClickAction::Paste
        );
        assert_eq!(
            settings.terminal_interaction.middle_click,
            ClickAction::Nothing
        );
        assert_eq!(
            settings.terminal_interaction.cursor_style,
            TerminalCursorStyle::Block
        );
        assert!(settings.terminal_interaction.cursor_blinking);
        assert!(
            settings.terminal_interaction.confirm_close,
            "asks unless turned off"
        );
        let settings: AppSettings = serde_json::from_str(
            r#"{"terminal_interaction":{"cursor_style":"underline","cursor_blinking":false}}"#,
        )
        .unwrap();
        assert_eq!(
            settings.terminal_interaction.cursor_style,
            TerminalCursorStyle::Underline
        );
        assert!(!settings.terminal_interaction.cursor_blinking);
    }

    #[test]
    fn automatic_updates_are_on_unless_the_file_says_otherwise() {
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(settings.update.automatic);
        let settings: AppSettings = serde_json::from_str(r#"{"update":{}}"#).unwrap();
        assert!(settings.update.automatic);
        let settings: AppSettings =
            serde_json::from_str(r#"{"update":{"automatic":false}}"#).unwrap();
        assert!(!settings.update.automatic);
    }

    #[test]
    fn usage_statistics_are_sent_unless_the_file_says_otherwise() {
        let settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(settings.analytics.enabled);
        let settings: AppSettings = serde_json::from_str(r#"{"analytics":{}}"#).unwrap();
        assert!(settings.analytics.enabled);
        let settings: AppSettings =
            serde_json::from_str(r#"{"analytics":{"enabled":false}}"#).unwrap();
        assert!(!settings.analytics.enabled);
    }

    #[test]
    fn the_update_channel_is_the_builds_until_one_is_chosen() {
        // A development build has no channel of its own.
        let settings: AppSettings = serde_json::from_str(r#"{"update":{}}"#).unwrap();
        assert_eq!(settings.update.channel, Channel::Stable);
        let settings: AppSettings =
            serde_json::from_str(r#"{"update":{"channel":"beta"}}"#).unwrap();
        assert_eq!(settings.update.channel, Channel::Beta);
        assert_eq!(
            serde_json::to_value(&settings.update).unwrap()["channel"],
            "beta"
        );
        assert_eq!(Channel::from_key("beta"), Some(Channel::Beta));
    }

    #[test]
    fn terminal_font_numbers_are_kept_in_range_and_rounded() {
        let font = |size, line_height| TerminalFontSettings {
            family: Some("Menlo".into()),
            size,
            line_height,
        };
        let normalized = AppSettings {
            // What stepping 1.54 by 0.1 leaves behind.
            terminal_font: font(13.4, 1.54 + 0.1),
            ..AppSettings::default()
        }
        .normalized()
        .terminal_font;
        assert_eq!((normalized.size, normalized.line_height), (13., 1.64));

        let normalized = font(2., 9.).normalized();
        assert_eq!(
            (normalized.size, normalized.line_height),
            (*FONT_SIZE_RANGE.start(), *LINE_HEIGHT_RANGE.end())
        );
        let normalized = font(f32::NAN, f32::INFINITY).normalized();
        assert_eq!(
            (normalized.size, normalized.line_height),
            (DEFAULT_FONT_SIZE, DEFAULT_LINE_HEIGHT)
        );
        let blank = TerminalFontSettings {
            family: Some("  ".into()),
            ..TerminalFontSettings::default()
        };
        assert_eq!(blank.normalized().family, None);
        // The default already is what the terminal had before.
        assert_eq!(
            TerminalFontSettings::default().normalized(),
            TerminalFontSettings::default()
        );
    }

    #[test]
    fn following_the_system_language_picks_chinese_japanese_or_english() {
        let system = InterfaceLanguage::System;
        assert_eq!(system.locale(Some("zh-Hans-CN")), "zh-CN");
        assert_eq!(system.locale(Some("zh_TW")), "zh-CN");
        assert_eq!(system.locale(Some("ZH")), "zh-CN");
        assert_eq!(system.locale(Some("en-US")), "en");
        assert_eq!(system.locale(Some("ja-JP")), "ja");
        assert_eq!(system.locale(Some("ja")), "ja");
        assert_eq!(system.locale(Some("ko-KR")), "en");
        assert_eq!(system.locale(None), "zh-CN");
        assert_eq!(InterfaceLanguage::English.locale(Some("zh-CN")), "en");
        assert_eq!(InterfaceLanguage::Japanese.locale(Some("en-US")), "ja");
        assert_eq!(
            InterfaceLanguage::SimplifiedChinese.locale(Some("en-US")),
            "zh-CN"
        );
    }

    #[test]
    fn japanese_is_kept_in_the_settings_file_as_ja() {
        let json = serde_json::to_string(&InterfaceLanguage::Japanese).expect("json");
        assert_eq!(json, "\"ja\"");
        let read: InterfaceLanguage = serde_json::from_str(&json).expect("read");
        assert_eq!(read, InterfaceLanguage::Japanese);
    }

    #[test]
    fn following_the_system_appearance_uses_the_window() {
        let system = Appearance::System;
        assert_eq!(system.theme_mode(WindowAppearance::Dark), ThemeMode::Dark);
        assert_eq!(
            system.theme_mode(WindowAppearance::VibrantLight),
            ThemeMode::Light
        );
        assert_eq!(
            Appearance::Light.theme_mode(WindowAppearance::Dark),
            ThemeMode::Light
        );
        assert_eq!(
            Appearance::Dark.theme_mode(WindowAppearance::Light),
            ThemeMode::Dark
        );
    }
}
