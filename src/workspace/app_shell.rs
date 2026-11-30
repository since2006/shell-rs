//! Own the startup boundary: no workspace (and no automatic connections,
//! sync or saved terminals) is created until the password is accepted,
//! unless the user explicitly allows background CLI access while locked.
use crate::app_lock::{AppLock, UnlockScreen};
use crate::cli::{CliServer, OpenLink};
use gpui_kit::*;
use std::time::Duration;

type WorkspaceFactory =
    Box<dyn FnOnce(Option<CliServer>, Vec<OpenLink>, &mut Window, &mut App) -> AnyView>;

pub struct AppShell {
    lock: Entity<AppLock>,
    unlock: Entity<UnlockScreen>,
    content: Option<AnyView>,
    factory: Option<WorkspaceFactory>,
    server: Option<CliServer>,
    pending_links: Vec<OpenLink>,
    previous_focus: Option<FocusHandle>,
    was_locked: bool,
    background_cli: bool,
    _subscription: Subscription,
}

impl AppShell {
    pub fn new(
        lock: Entity<AppLock>,
        server: Option<CliServer>,
        background_cli: bool,
        factory: impl FnOnce(Option<CliServer>, Vec<OpenLink>, &mut Window, &mut App) -> AnyView
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let locked = lock.read(cx).is_locked();
        let unlock = cx.new(|cx| UnlockScreen::new(lock.clone(), window, cx));
        let subscription =
            cx.observe_in(&lock, window, |this, _, window, cx| this.sync(window, cx));
        let mut this = Self {
            lock,
            unlock,
            content: None,
            factory: Some(Box::new(factory)),
            server,
            pending_links: Vec::new(),
            previous_focus: None,
            was_locked: locked,
            background_cli,
            _subscription: subscription,
        };
        this.sync(window, cx);
        // Keep second launches working while the workspace does not exist.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                if !this
                    .update_in(cx, |this, window, cx| {
                        let Some(server) = &this.server else {
                            return false;
                        };
                        if let Some(links) = server.take_activation() {
                            this.pending_links.extend(links);
                            crate::app::bring_forward(window, cx);
                        }
                        if crate::app::take_system_hotkey_press() {
                            if window.is_window_active() {
                                crate::app::send_back(window, cx);
                            } else {
                                crate::app::bring_forward(window, cx);
                            }
                        }
                        true
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach();
        this
    }

    fn create_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(server) = &self.server
            && let Some(links) = server.take_activation()
        {
            self.pending_links.extend(links);
        }
        if let Some(factory) = self.factory.take() {
            self.content = Some(factory(
                self.server.take(),
                std::mem::take(&mut self.pending_links),
                window,
                cx,
            ));
        }
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lock = self.lock.read(cx);
        let locked = lock.is_locked();
        let ready = lock.is_ready();
        if ready && self.content.is_none() && (!locked || self.background_cli) {
            self.create_workspace(window, cx);
            if locked {
                self.previous_focus = window.focused(cx);
            }
        }
        if locked {
            if !self.was_locked {
                self.previous_focus = window.focused(cx);
            }
            self.unlock
                .update(cx, |screen, cx| screen.focus(window, cx));
        } else if self.was_locked
            && let Some(focus) = self.previous_focus.take()
        {
            window.focus(&focus, cx);
        }
        self.was_locked = locked;
        cx.notify();
    }
}

/// Paint order of the unlock screen. Root draws the window's dialogs and
/// notifications over its content (dialogs deferred at `10 + their layer`),
/// and those left open when the app locked stay there, to be back once it is
/// unlocked; the screen goes over all of them. Popups and tooltips stay
/// above it for the screen's own; a dialog's open select closes as the
/// screen takes the focus.
const UNLOCK_SCREEN_PRIORITY: usize = gpui_kit::base::POPUP_PRIORITY - 1;

impl Render for AppShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let locked = self.lock.read(cx).is_locked();
        let content = if locked {
            // Covers the window so that nothing under it shows or takes a
            // click.
            deferred(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .child(self.unlock.clone()),
            )
            .with_priority(UNLOCK_SCREEN_PRIORITY)
            .into_any_element()
        } else {
            self.content
                .clone()
                .expect("workspace after unlock")
                .into_any_element()
        };
        div()
            .relative()
            .size_full()
            .child(crate::app_lock::activity_tracker(cx))
            .child(content)
    }
}

/// A failed single-instance reservation must not open a second writable
/// workspace. Show the reason in the window rather than terminating abruptly.
pub struct StartupFailure {
    message: SharedString,
}

impl StartupFailure {
    pub fn new(error: &std::io::Error) -> Self {
        Self {
            message: crate::i18n::t!("app_lock.start_failed", error = error),
        }
    }
}

impl Render for StartupFailure {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::{ActiveTheme as _, TitleBar, v_flex};
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                TitleBar::new()
                    .on_close_window(|_, window, cx| crate::app::close_main_window(window, cx))
                    .child("ShellRS"),
            )
            .child(
                v_flex()
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .p_6()
                    .child(div().max_w_96().text_sm().child(self.message.clone())),
            )
    }
}
