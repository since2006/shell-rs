//! 设置: the settings tab, the settings it edits and how they are applied.

mod app_theme;
mod apply;
mod assistant_page;
mod background_images;
mod compact;
mod external_editor_editor;
mod highlight_rules;
mod local_folder_editor;
mod local_shell_editor;
mod model;
mod network_page;
mod settings_panel;
mod shortcuts_editor;
mod sidebar_tools;
mod store;
mod sync_page;
mod terminal_themes;
mod title_bar_buttons;

pub use apply::apply;
pub use compact::CompactMode;
pub use model::{
    AnalyticsSettings, AppSettings, Appearance, AssistantApproval, AssistantRunIn,
    AssistantSettings, BackgroundImageSettings, Choice, DEFAULT_BACKGROUND_OPACITY,
    DEFAULT_INTERFACE_FONT_SIZE, ExternalCliSettings, INTERFACE_FONT_SIZE_RANGE, InterfaceLanguage,
    InterfaceSettings, LocalTerminalSettings, NotificationSettings, SidebarTools, SidebarWidths,
    StatusGroupFilter, StatusPageSettings, StatusRings, StatusView, SyncLocation, SyncSettings,
    TerminalBackgroundSettings, TerminalFontSettings, TerminalHighlightSettings,
    TerminalThemeSettings, TitleBarButton, TitleBarButtons, UpdateSettings, WindowSettings,
};
pub use settings_panel::{SettingsPanel, SettingsPanelEvent};
pub use store::{SettingsProblem, SettingsStore, SettingsStoreEvent};
