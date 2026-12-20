//! The menu beside 新建本地终端 (issues #82, #203, #232): the shells installed
//! here, each opening one terminal, whatever 设置 › 终端 › 本地终端 › Shell
//! names. The computer is looked at each time the menu opens, so a WSL
//! distribution installed since is there; nothing about it is saved.

use std::rc::Rc;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::app::NewLocalTerminalWith;
use crate::i18n::t;
use crate::terminal::{InstalledShell, SharedLocalTerminalTransportProvider};

pub(super) struct LocalShells {
    provider: SharedLocalTerminalTransportProvider,
    /// What the last look found, to show while the next one runs.
    found: Option<Rc<[InstalledShell]>>,
}

impl LocalShells {
    pub(super) fn new(provider: SharedLocalTerminalTransportProvider) -> Self {
        Self {
            provider,
            found: None,
        }
    }

    /// Fill `menu` as it opens, and again when the look in the background
    /// finds other shells. Its commands go to `dispatch`.
    pub(super) fn menu(
        this: &Entity<Self>,
        dispatch: FocusHandle,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let (provider, found) = {
            let this = this.read(cx);
            (this.provider.clone(), this.found.clone())
        };
        let this = this.downgrade();
        cx.spawn_in(window, async move |menu, cx| {
            let found: Rc<[InstalledShell]> = cx
                .background_spawn(async move { provider.installed_shells() })
                .await
                .into();
            let changed = this
                .update(cx, |this, _| {
                    this.found.replace(found.clone()).as_ref() != Some(&found)
                })
                .unwrap_or_default();
            if changed {
                menu.update_in(cx, |menu, window, cx| {
                    menu.rebuild(window, cx, |menu, _, _| items(menu, Some(&found)))
                })
                .ok();
            }
        })
        .detach();
        items(menu.action_context(dispatch), found.as_deref())
    }
}

fn items(menu: PopupMenu, found: Option<&[InstalledShell]>) -> PopupMenu {
    let Some(found) = found else {
        return menu
            .item(PopupMenuItem::new(t!("workspace.title_bar.looking_for_shells")).disabled(true));
    };
    found.iter().fold(menu, |menu, shell| {
        menu.menu(
            shell.name.label(),
            Box::new(NewLocalTerminalWith(shell.command.clone())),
        )
    })
}
