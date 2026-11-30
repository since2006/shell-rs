//! On macOS the window's close button hides ShellRS instead of closing it.
//!
//! ShellRS has one main window, and the workspace in it owns everything that
//! runs: connections, transfers, port forwards, the external CLI. Closing
//! it would stop all of that yet leave the app in the Dock with no window,
//! and the Dock icon could not bring one back. So, like Mac terminals,
//! closing hides the app: the Dock icon, ⌘Tab or opening ShellRS again
//! shows the window as it was, and ⌘Q quits. Windows can opt into hiding in
//! the notification area; otherwise it and Linux quit when the window
//! closes, after the quit guard asks about unsaved changes.

use gpui_kit::{AnyWindowHandle, App, Global, Window};

/// The workspace's window: the one the Dock icon brings back. Others, such
/// as an SFTP tab's 查找文件, come and go beside it.
#[derive(Clone, Copy)]
pub struct MainWindow(pub AnyWindowHandle);

impl Global for MainWindow {}

/// What keeps the main window's size and place for the next launch, as
/// `hide_when_closed` was given it: the workspace's, which this module does
/// not know.
struct KeepPlace(fn(&Window, &App));

impl Global for KeepPlace {}

fn keep_place(window: &Window, cx: &App) {
    if let Some(KeepPlace(keep)) = cx.try_global::<KeepPlace>() {
        keep(window, cx);
    }
}

/// Make the window's close button hide ShellRS on macOS. Elsewhere closing
/// quits, after asking the quit guard, unless Windows hides in the tray.
///
/// `keep_place` keeps the window's size and place for the next launch first,
/// read from the window while it is still whole: closing takes it down on
/// Windows and Linux before ShellRS quits. Kept even when the guard then
/// holds the quit back, as it is where the window is.
pub fn hide_when_closed(window: &Window, cx: &mut App, keep_place: fn(&Window, &App)) {
    cx.set_global(KeepPlace(keep_place));
    window.on_window_should_close(cx, may_close);
}

/// Whether the main window may close, asked when the system closes it.
fn may_close(window: &mut Window, cx: &mut App) -> bool {
    #[cfg(target_os = "macos")]
    {
        keep_place(window, cx);
        cx.hide();
        false
    }
    // Read before the tray hides the window.
    #[cfg(windows)]
    {
        keep_place(window, cx);
        if super::tray::hide_on_close(window, cx) {
            return false;
        }
        !super::quit::quit_held_back(window, cx)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        quit_on_close(window, cx)
    }
}

/// What closing the main window does where it quits (Linux, and Windows
/// without the tray): keep its place, then quit unless the guard holds it
/// back, asking. Whether the window may close now.
pub fn quit_on_close(window: &mut Window, cx: &mut App) -> bool {
    keep_place(window, cx);
    !super::quit::quit_held_back(window, cx)
}

/// The close button gpui-kit draws in the main window's title bar where
/// the window decorates itself (Linux, as under GNOME), given to its
/// `on_close_window`: the same as the system's close. By itself the button
/// takes the window down with no should-close, so the guard never asked and
/// the window's place was never kept (issue #172).
pub fn close_main_window(window: &mut Window, cx: &mut App) {
    if may_close(window, cx) {
        window.remove_window();
    }
}

/// Show the window again, in front of other apps: when the Dock icon is
/// clicked, or ShellRS is opened again while it runs.
pub fn bring_forward(window: &mut Window, cx: &mut App) {
    // Activating alone may leave a hidden app's windows hidden.
    #[cfg(target_os = "macos")]
    if let Some(main_thread) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(main_thread).unhide(None);
    }
    // GPUI restores minimized windows, but does not show a hidden HWND.
    #[cfg(windows)]
    super::tray::show_window(window);
    cx.activate(true);
    window.activate_window();
}

/// Put ShellRS away, when 显示或隐藏 ShellRS is pressed with it in front:
/// hidden on macOS, as ⌘H does, minimized elsewhere.
pub fn send_back(window: &mut Window, cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        cx.hide();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = cx;
        window.minimize_window();
    }
}

/// Put a maximized window back to its size before. Zooming again does on
/// macOS and Linux; on Windows GPUI's zoom only maximizes, so the system
/// is asked.
pub fn restore_window(window: &Window) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_RESTORE, ShowWindow};
        // GPUI's own `window_handle` is the app's handle, not the system's.
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            // SAFETY: the handle is this open window's.
            unsafe { ShowWindow(handle.hwnd.get() as *mut core::ffi::c_void, SW_RESTORE) };
        }
    }
    #[cfg(not(windows))]
    window.zoom_window();
}
