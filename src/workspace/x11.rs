//! 启用 X11 转发 that does not work: a remote terminal whose host forwards
//! X11 says so once a connection, the first time it finds out (the server
//! would not, this computer has no X server, or it could not be reached),
//! with a way to the connection log, which has the rest.

use gpui_kit::component::{
    Sizable as _, WindowExt as _, button::Button, notification::Notification,
};
use gpui_kit::*;

use crate::app::{CenterTab, ShowConnectionLog};
use crate::i18n::t;
use crate::terminal::{RemoteTerminalId, X11Trouble};

use super::Workspace;

/// Marks a terminal's notification that its X11 forwarding does not work,
/// so the next connection's replaces it.
struct X11Notification;

impl Workspace {
    /// Say that terminal `id`'s X11 forwarding does not work, and why.
    pub(super) fn tell_x11_unavailable(
        &mut self,
        id: RemoteTerminalId,
        trouble: &X11Trouble,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.terminals.get(&id) else {
            return;
        };
        let name = panel.read(cx).host().name.clone();
        let message = match trouble {
            X11Trouble::Refused => t!("workspace.x11.refused", name = name),
            X11Trouble::NoDisplay => t!("workspace.x11.no_display", name = name),
            X11Trouble::Unreachable { display } => {
                t!("workspace.x11.unreachable", name = name, display = display)
            }
        };
        let dispatch = self.focus_handle.clone();
        window.push_notification(
            Notification::warning(message)
                .id1::<X11Notification>(SharedString::from(format!("terminal-{}", id.0)))
                .title(t!("workspace.x11.title"))
                .action(move |_, _, _| {
                    let dispatch = dispatch.clone();
                    Button::new("x11-connection-log")
                        .outline()
                        .small()
                        .label(t!("shared.connection_log.menu"))
                        .on_click(move |_, window, cx| {
                            dispatch.dispatch_action(
                                &ShowConnectionLog(CenterTab::Terminal(id)),
                                window,
                                cx,
                            )
                        })
                }),
            cx,
        );
    }
}
