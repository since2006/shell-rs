use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::*;

use crate::app::SystemTitleBar;
use crate::explorer::{
    ExternalEditor, FileIconStyle, FileSizeFormat, LocalFolders, QueueHeights, SftpPaneLayout,
    ShowHiddenFiles,
};
use crate::host::ShowHostDetails;
use crate::i18n::UiLocale;
use crate::terminal::{
    BackgroundImage, TerminalBackground, TerminalColors, TerminalFont, TerminalHighlights,
    TerminalInteraction, is_font_installed,
};

use super::app_theme::{ui_theme, ui_theme_name};
use super::compact::CompactMode;
use super::{AppSettings, TitleBarButtons};

/// Bring the window in line with the settings: the theme chosen for the
/// appearance, in the app and its terminals, and the terminals' background
/// picture for it, the interface's font size, who draws the window frames,
/// the locale, the terminal font,
/// mouse and highlight rules, the keyboard shortcuts, the SFTP size format and
/// icons, how many files SFTP moves at once, whether it shows hidden files,
/// and whether the host tree shows its hosts' details.
/// Does nothing where they already agree, so it can run on every settings
/// change and every change of the system appearance.
pub fn apply(settings: AppSettings, window: &mut Window, cx: &mut App) {
    // Here, not only on a settings change: following the system, the theme
    // changes with the appearance.
    let mode = settings.appearance.theme_mode(window.appearance());
    let chosen = settings.terminal_theme.theme(mode);
    let app = settings.terminal_theme.app_theme(mode);
    let picture = settings.terminal_background.for_mode(mode);
    let background = TerminalBackground::new(
        picture
            .shown()
            .map(|image| BackgroundImage::new(image, picture.opacity)),
    );
    let showing_picture = picture.shown().is_some();
    let was_showing_picture = TerminalBackground::current(cx).is_some();
    // The editors' colors are the terminals' theme, whatever the app's
    // (issue #231).
    let code = chosen;
    if cx.theme().mode != mode
        || *cx.theme().theme_name() != ui_theme_name(app, code, cx)
        || showing_picture != was_showing_picture
    {
        let config = ui_theme(app, code, cx);
        let theme = Theme::global_mut(cx);
        match mode {
            ThemeMode::Light => theme.light_theme = config,
            ThemeMode::Dark => theme.dark_theme = config,
        }
        Theme::change(mode, Some(window), cx);
        if showing_picture {
            Theme::update(cx, |theme| {
                theme.colors.tab_bar = theme.colors.tab_bar.opacity(0.);
                theme.colors.tab_active = theme.colors.tab_active.opacity(0.45);
                theme.colors.tab = theme.colors.tab.opacity(0.);
                theme.colors.table = theme.colors.table.opacity(0.);
                theme.colors.table_even = theme.colors.table_even.opacity(0.);
                theme.colors.table_head = theme.colors.table_head.opacity(0.25);
                theme.colors.table_foot = theme.colors.table_foot.opacity(0.25);
                theme.colors.list = theme.colors.list.opacity(0.);
                theme.colors.list_even = theme.colors.list_even.opacity(0.);
                theme.colors.group_box = theme.colors.group_box.opacity(0.3);
                theme.colors.button = theme.colors.button.opacity(0.7);
                theme.colors.button_secondary = theme.colors.button_secondary.opacity(0.7);
                let editor = &mut std::sync::Arc::make_mut(&mut theme.highlight_theme).style;
                editor.editor_background = Some(theme.colors.background.opacity(0.));
                editor.editor_gutter_background = Some(theme.colors.background.opacity(0.));
                editor.editor_active_line =
                    editor.editor_active_line.map(|color| color.opacity(0.4));
            });
        }
        // The theme change resets the list hover to the theme's own.
        crate::app::deepen_list_hover(cx);
    }

    // 界面字号: the base font the interface's sizes follow. After the theme,
    // whose change keeps it.
    let font_size = px(settings.interface.font_size);
    if cx.theme().font_size != font_size {
        Theme::global_mut(cx).font_size = font_size;
        Theme::sync_base(cx);
        window.refresh();
    }

    // 标题栏功能: the title bar reads this global when it renders.
    if cx.try_global::<TitleBarButtons>() != Some(&settings.title_bar) {
        cx.set_global(settings.title_bar.clone());
        window.refresh();
    }

    // 紧凑模式: the bars and docks read this global when they render. The
    // workspace resizes the sidebars on the same settings change.
    let compact = CompactMode(settings.interface.compact_mode);
    if cx.try_global::<CompactMode>() != Some(&compact) {
        cx.set_global(compact);
        window.refresh();
    }

    // 使用系统标题栏: the open windows ask the desktop again. The first time
    // round the main window has just opened with the choice.
    let title_bar = SystemTitleBar(settings.interface.system_title_bar);
    let current = cx.try_global::<SystemTitleBar>().copied();
    if current != Some(title_bar) {
        cx.set_global(title_bar);
        if current.is_some() {
            title_bar.request(window, cx);
        }
    }

    let colors = TerminalColors::new(chosen);
    if cx.try_global::<TerminalColors>() != Some(&colors) {
        cx.set_global(colors);
        window.refresh();
    }

    // The appearance's own picture, so it changes with the theme.
    if cx.try_global::<TerminalBackground>() != Some(&background) {
        cx.set_global(background);
        cx.refresh_windows();
    }

    // Text is translated where it is drawn, so a redraw has it in the new
    // language; entities that hand text to gpui-kit to keep observe
    // `UiLocale` and give it again.
    let locale = settings.language.resolved();
    if cx.try_global::<UiLocale>() != Some(&UiLocale(locale)) {
        crate::i18n::set_locale(locale);
        cx.set_global(UiLocale(locale));
        window.refresh();
    }
    // Only the production main window installs the native tray service.
    #[cfg(windows)]
    crate::app::sync_window_tray(settings.window.close_to_tray, window, cx);

    let font = settings.terminal_font;
    let font = TerminalFont {
        // A family uninstalled since it was chosen gives way to the default.
        family: font
            .family
            .filter(|family| is_font_installed(family, cx))
            .map(SharedString::from),
        size: px(font.size),
        line_height: font.line_height,
    };
    if cx.try_global::<TerminalFont>() != Some(&font) {
        cx.set_global(font);
        window.refresh();
    }

    // Terminals observe cursor changes; mouse behavior is read on input.
    if cx.try_global::<TerminalInteraction>() != Some(&settings.terminal_interaction) {
        cx.set_global(settings.terminal_interaction);
    }

    // Compiled once here for every terminal, which observe it; only when
    // the rules change, not on every change of the system appearance.
    let highlight = settings.terminal_highlight;
    let unchanged = cx
        .try_global::<TerminalHighlights>()
        .is_some_and(|current| {
            current
                .set()
                .is_made_of(highlight.enabled, &highlight.rules)
        });
    if !unchanged {
        cx.set_global(TerminalHighlights::new(highlight.enabled, highlight.rules));
    }

    // Rebuilds the keymap only when the user's changes differ from the
    // ones it was built with.
    crate::app::apply_shortcuts(&settings.shortcuts, cx);

    if cx.try_global::<FileSizeFormat>() != Some(&settings.file_size_format) {
        cx.set_global(settings.file_size_format);
        window.refresh();
    }

    if cx.try_global::<FileIconStyle>() != Some(&settings.file_icon_style) {
        cx.set_global(settings.file_icon_style);
        window.refresh();
    }

    if cx.try_global::<SftpPaneLayout>() != Some(&settings.sftp_pane_layout) {
        cx.set_global(settings.sftp_pane_layout);
        window.refresh();
    }

    // For the SFTP worker threads, which have no app to look in.
    crate::sftp::set_parallel_transfers(settings.transfers.parallel);

    // The SFTP lists observe it and list their rows again.
    if cx.try_global::<ShowHiddenFiles>() != Some(&settings.show_hidden) {
        cx.set_global(settings.show_hidden);
    }

    // Read when a file list's menu opens and when the command runs.
    if cx.try_global::<ExternalEditor>() != Some(&settings.external_editor) {
        cx.set_global(settings.external_editor.clone());
    }

    // Read when an SFTP tab opens and when it asks where to download to.
    if cx.try_global::<LocalFolders>() != Some(&settings.local_folders) {
        cx.set_global(settings.local_folders.clone());
    }

    // Read when a transfer queue first shows.
    if cx.try_global::<QueueHeights>() != Some(&settings.queue_heights) {
        cx.set_global(settings.queue_heights);
    }

    // The host tree observes it and lays its rows out again.
    let host_details = ShowHostDetails(settings.host_details);
    if cx.try_global::<ShowHostDetails>() != Some(&host_details) {
        cx.set_global(host_details);
    }
}
