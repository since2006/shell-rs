//! Application-level wiring: actions, key bindings, assets.

mod actions;
mod app_icon;
mod assets;
mod computer;
mod keystrokes;
#[cfg(target_os = "macos")]
mod menu_bar;
mod opened_folders;
mod paths;
mod quit;
mod rendering;
mod shortcuts;
mod system_hotkey;
#[cfg(windows)]
mod tray;
mod window_decorations;
mod window_hiding;

pub use actions::*;
pub use app_icon::show_logo_when_unbundled;
pub use assets::{AppAssets, CatalogIcon, DOCKER_ICON, STATUS_ICON};
pub use computer::computer_name;
pub use keystrokes::{parse_keys, unparse_keys};
#[cfg(target_os = "macos")]
pub use menu_bar::show_menu_bar;
pub use opened_folders::{note_opened_urls, take_opened_folders};
pub use paths::{
    PORTABLE_BIN, PORTABLE_DATA, SETUP_UNINSTALLER, analytics_path, cli_endpoint, cli_socket_path,
    compose_history_path, data_dir, database_path, keys_dir, portable_root, settings_path,
    terminal_output_dir, updates_dir, window_state_path,
};
pub use quit::{quit_held_back, set_quit_guard};
pub use rendering::{SOFTWARE_FRAME_INTERVAL, frame_due, note_renderer, software_rendering};
pub use shortcuts::{
    Refusal, SHORTCUTS, Shortcut, ShortcutGroup, ShortcutOverrides, apply_shortcuts, check,
    fixed_bindings, key_caps, key_text, listen_for_system_hotkey,
};
pub use system_hotkey::{system_hotkey_available, take_system_hotkey_press};
#[cfg(windows)]
pub use tray::listen_for_tray;
#[cfg(windows)]
pub(crate) use tray::sync as sync_window_tray;
pub use window_decorations::SystemTitleBar;
pub use window_hiding::{
    MainWindow, bring_forward, close_main_window, hide_when_closed, quit_on_close, restore_window,
    send_back,
};

use gpui_kit::component::Theme;
use gpui_kit::*;

use crate::host::{ErrorMessage, OpenError};
use crate::i18n::t;

/// Key context of the host panel, for bindings that only apply there.
pub const HOST_PANEL_CONTEXT: &str = "HostPanel";
/// Key context of the host panel's tree, inside `HOST_PANEL_CONTEXT`: the
/// arrow keys move through it, not through the search field.
pub const HOST_TREE_CONTEXT: &str = "HostTree";
pub const RECENT_HOSTS_CONTEXT: &str = "RecentHosts";
/// Key context of the port-forwarding list.
pub const FORWARD_PANEL_CONTEXT: &str = "ForwardPanel";
/// Key context of the credential list.
pub const CREDENTIAL_PANEL_CONTEXT: &str = "CredentialPanel";
/// Key contexts of the two SFTP file lists.
/// Key context of an editor tab.
pub const EDITOR_CONTEXT: &str = "FileEditor";
/// Key context of the image in a preview.
pub const IMAGE_PREVIEW_CONTEXT: &str = "ImagePreview";
pub const LOCAL_FILE_LIST_CONTEXT: &str = "LocalFileList";
pub const REMOTE_FILE_LIST_CONTEXT: &str = "RemoteFileList";
/// The 查找文件 window of an SFTP tab.
pub const FIND_FILES_CONTEXT: &str = "FindFiles";
/// 状态, where Escape goes back from a host's details to the cards.
pub const STATUS_PANEL_CONTEXT: &str = "StatusPanel";

/// What Linux desktops match ShellRS's windows to its launcher by, for its
/// icon in the dock: Wayland's app_id and X11's `WM_CLASS`, as
/// `packaging/linux/shellrs.desktop` names them. Unused elsewhere.
pub const DESKTOP_APP_ID: &str = "shellrs";

/// The identity the system shows ShellRS's notifications and taskbar button
/// under: the macOS bundle's, which the Windows setup gives its shortcuts
/// too. A portable copy has one of its own, so that next to an installed
/// copy it gets its own taskbar button and pinning it pins this copy.
pub fn app_identity() -> &'static str {
    if portable_root().is_some() {
        "com.shellrs.ShellRS.Portable"
    } else {
        "com.shellrs.ShellRS"
    }
}

/// What the window says when the local database cannot be opened: the run
/// goes on, keeping its changes in memory only.
pub fn database_unavailable(error: &anyhow::Error) -> SharedString {
    let error = match error.downcast_ref::<OpenError>() {
        Some(error) => error.message(),
        None => error.to_string().into(),
    };
    t!("app.database_unavailable", error = error)
}

/// Initialize GPUI Kit and everything global to the application.
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    crate::editor::register_languages();
    // Before ours: rebuilding the keymap starts from gpui-kit's own.
    shortcuts::keep_kit_bindings(cx);
    deepen_list_hover(cx);
    // gpui-kit's own text in the language ShellRS's is in: the saved one,
    // which `main` set before anything was built.
    crate::i18n::set_locale(crate::i18n::locale());
    // The defaults; the settings bring the user's changes once read.
    apply_shortcuts(&ShortcutOverrides::default(), cx);
    cx.on_action(|_: &Quit, cx: &mut App| quit::quit(cx));
    #[cfg(target_os = "macos")]
    menu_bar::handle_actions(cx);
    cx.on_action(|_: &ShowApp, cx: &mut App| {
        if let Some(MainWindow(window)) = cx.try_global().copied() {
            cx.defer(move |cx| {
                _ = window.update(cx, |_, window, cx| bring_forward(window, cx));
            });
        }
    });
}

/// How much of a selected row's color hover gets in the dark appearance.
/// Selected rows there have the deepened hover color itself; hover with all
/// of it would look the same.
const DARK_HOVER_SHARE: f32 = 0.5;

/// Use a stronger version of the theme's neutral list hover color throughout
/// the app. Dark, the stronger one is for selected rows
/// (`selected_row_color`) and hover, in lists and tables, gets half of it.
pub(crate) fn deepen_list_hover(cx: &mut App) {
    let theme = Theme::global_mut(cx);
    let hover = theme.list_hover;
    let deeper = hover.alpha(((hover.a + 0.2) * 1.2).min(1.0));
    if theme.is_dark() {
        let faint = deeper.alpha(deeper.a * DARK_HOVER_SHARE);
        theme.list_hover = faint;
        theme.tokens.list_hover = faint.into();
        theme.table_hover = faint;
        theme.tokens.table_hover = faint.into();
    } else {
        theme.list_hover = deeper;
        theme.tokens.list_hover = deeper.into();
    }
    Theme::sync_base(cx);
}

/// The deepened list hover: light the hover itself, dark the full color
/// hover has only a share of.
fn deepened_hover(theme: &Theme) -> Hsla {
    let hover = theme.list_hover;
    if theme.is_dark() {
        hover.alpha((hover.a / DARK_HOVER_SHARE).min(1.0))
    } else {
        hover
    }
}

/// The selected row of the sidebar's lists (hosts, port forwards,
/// credentials) and of the recent hosts, so that it stands out from hover.
/// Light, three times the list hover's contrast against the sidebar; dark,
/// where that glares, the deepened hover.
pub(crate) fn selected_row_color(theme: &Theme) -> Hsla {
    let sidebar = theme.sidebar;
    let hover = sidebar.blend(deepened_hover(theme));
    let mut selected = hover.alpha(1.0);
    if theme.is_dark() {
        return selected;
    }
    selected.l = (sidebar.l + (hover.l - sidebar.l) * 3.0).clamp(0.0, 1.0);
    selected
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};

    use super::{DESKTOP_APP_ID, deepen_list_hover, deepened_hover};

    #[test]
    fn windows_carry_the_linux_launchers_window_class() {
        let desktop = include_str!("../../packaging/linux/shellrs.desktop");
        assert!(
            desktop
                .lines()
                .any(|line| line == format!("StartupWMClass={DESKTOP_APP_ID}"))
        );
    }

    #[gpui_kit::test]
    fn dark_hover_is_fainter_than_a_selected_row(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::component::init(cx);
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                Theme::change(mode, None, cx);
                deepen_list_hover(cx);
                let theme = cx.theme();
                let selected = deepened_hover(theme);
                assert!(selected.a > 0.9, "{mode:?}: {selected:?}");
                match mode {
                    ThemeMode::Light => assert_eq!(theme.list_hover, selected),
                    ThemeMode::Dark => {
                        assert!((theme.list_hover.a * 2. - selected.a).abs() < 0.01);
                        assert_eq!(theme.table_hover, theme.list_hover);
                    }
                }
            }
        });
    }
}
