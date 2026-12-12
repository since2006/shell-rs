//! 使用系统标题栏 (issue #196): on Linux, who draws the windows' frames.
//!
//! ShellRS draws its own title bar, window buttons, shadow and resize edges
//! (gpui-kit's `TitleBar` and the window border of `Root`) unless 外观 ›
//! 常规 hands them to the desktop. The windows used to take GPUI's default,
//! the desktop's frame: on KDE, UKUI and most X11 desktops a title bar in
//! the system's colors stood above ShellRS's own. GNOME draws no frames, so
//! there ShellRS had its own already.
//!
//! The desktop has the last word. An X11 session without a compositor cannot
//! show a window's own frame, and a Wayland compositor may answer with its
//! own or, like GNOME's, have none to give: the window reports what it got,
//! and gpui-kit leaves out its buttons and border under the desktop's frame.
//! Other platforms keep the frames they have always had.

use gpui_kit::*;

/// 使用系统标题栏: whether the desktop draws the windows' title bars and
/// buttons. Off by default. `settings::apply` sets it; a window opened
/// later, such as 查找文件, asks for what it holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemTitleBar(pub bool);

impl Global for SystemTitleBar {}

impl SystemTitleBar {
    /// The choice the settings hold; off before they are applied.
    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    /// What a new window asks the desktop for: nothing outside Linux, where
    /// a window has one kind of frame.
    pub fn decorations(self) -> Option<WindowDecorations> {
        cfg!(target_os = "linux").then(|| self.frame())
    }

    /// The frame the choice stands for.
    fn frame(self) -> WindowDecorations {
        if self.0 {
            WindowDecorations::Server
        } else {
            WindowDecorations::Client
        }
    }

    /// Ask again for every open window, the one being updated (`window`) and
    /// the others: the choice changed. Each redraws with what the desktop
    /// grants.
    pub fn request(self, window: &mut Window, cx: &mut App) {
        let Some(decorations) = self.decorations() else {
            return;
        };
        window.request_decorations(decorations);
        let updating = window.window_handle().window_id();
        for other in cx.windows() {
            if other.window_id() != updating {
                // A window that is closing has no frame left to change.
                let _ = other.update(cx, |_, window, _| window.request_decorations(decorations));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SystemTitleBar;
    use gpui_kit::{TestAppContext, WindowDecorations};

    /// Off, ShellRS draws the frame; on, the desktop does.
    #[test]
    fn the_choice_stands_for_whose_frame() {
        assert_eq!(SystemTitleBar(false).frame(), WindowDecorations::Client);
        assert_eq!(SystemTitleBar(true).frame(), WindowDecorations::Server);
    }

    /// Only Linux windows ask: elsewhere the system's frame is the only one.
    #[test]
    fn only_linux_windows_ask_for_a_frame() {
        let asked = SystemTitleBar(false).decorations();
        if cfg!(target_os = "linux") {
            assert_eq!(asked, Some(WindowDecorations::Client));
        } else {
            assert_eq!(asked, None);
        }
    }

    #[gpui_kit::test]
    fn shellrs_draws_the_frame_until_the_settings_say_otherwise(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert_eq!(SystemTitleBar::get(cx), SystemTitleBar(false));
            cx.set_global(SystemTitleBar(true));
            assert_eq!(SystemTitleBar::get(cx), SystemTitleBar(true));
        });
    }
}
