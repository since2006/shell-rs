//! One dialog for a JumpServer bastion: importing its assets, and syncing
//! hosts already entered through it. Both read the bastion through the
//! same fetcher; the sync tab is only offered once a bastion has a saved
//! source.

use std::sync::Arc;

use gpui_kit::component::{
    Sizable as _, WindowExt as _,
    tab::{Tab, TabBar},
    v_flex,
};
use gpui_kit::*;

use crate::host::HostStore;
use crate::i18n::t;
use crate::shared::dismiss_form_error;

use super::dialog::{ImportHandler, JumpServerDialog};
use super::fetch::JumpServerFetch;
use super::sync::{JumpServerSyncDialog, SyncHandler};

/// Which half of the JumpServer dialog is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpServerTab {
    Import,
    Sync,
}

pub struct JumpServerDialogHub {
    store: Entity<HostStore>,
    fetcher: Arc<dyn JumpServerFetch>,
    import: Entity<JumpServerDialog>,
    sync: Option<Entity<JumpServerSyncDialog>>,
    mode: JumpServerTab,
    on_imported: ImportHandler,
    on_synced: SyncHandler,
    _subscriptions: Vec<Subscription>,
}

impl JumpServerDialogHub {
    fn new(
        store: Entity<HostStore>,
        fetcher: Arc<dyn JumpServerFetch>,
        mode: JumpServerTab,
        on_imported: ImportHandler,
        on_synced: SyncHandler,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let import = cx.new(|cx| JumpServerDialog::new(store.clone(), fetcher.clone(), window, cx));
        let subscription = cx.observe(&import, |_, _, cx| cx.notify());
        let mut this = Self {
            store,
            fetcher,
            import,
            sync: None,
            mode: JumpServerTab::Import,
            on_imported,
            on_synced,
            _subscriptions: vec![subscription],
        };
        if mode == JumpServerTab::Sync {
            this.open_sync(window, cx);
            this.mode = JumpServerTab::Sync;
        }
        this
    }

    fn open_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sync.is_some() {
            return;
        }
        let sync = cx.new(|cx| {
            JumpServerSyncDialog::new(
                self.store.clone(),
                self.fetcher.clone(),
                self.on_synced.clone(),
                window,
                cx,
            )
        });
        let subscription = cx.observe(&sync, |_, _, cx| cx.notify());
        self._subscriptions.push(subscription);
        self.sync = Some(sync);
    }

    fn select(&mut self, mode: JumpServerTab, window: &mut Window, cx: &mut Context<Self>) {
        if mode == JumpServerTab::Sync {
            if self.store.read(cx).jumpserver_servers().is_empty() {
                return;
            }
            self.open_sync(window, cx);
        }
        self.mode = mode;
        cx.notify();
    }
}

impl Render for JumpServerDialogHub {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_sources = !self.store.read(cx).jumpserver_servers().is_empty();
        let selected = match self.mode {
            JumpServerTab::Import => 0,
            JumpServerTab::Sync => 1,
        };
        let tabs = TabBar::new("jms-tab-bar")
            .underline()
            .small()
            .selected_index(selected)
            .on_click(cx.listener(|this, index: &usize, window, cx| {
                let mode = match *index {
                    1 => JumpServerTab::Sync,
                    _ => JumpServerTab::Import,
                };
                this.select(mode, window, cx);
            }))
            .child(Tab::new().label(t!("jumpserver.tab.import")))
            .child(
                Tab::new()
                    .label(t!("jumpserver.tab.sync"))
                    .disabled(!has_sources),
            );
        let body = match self.mode {
            JumpServerTab::Import => self.import.clone().into_any_element(),
            JumpServerTab::Sync => match &self.sync {
                Some(sync) => sync.clone().into_any_element(),
                None => self.import.clone().into_any_element(),
            },
        };
        v_flex()
            .id("jumpserver-dialog-hub")
            .w_full()
            .gap_3()
            .child(div().id("jms-tabs").test_support().child(tabs))
            .child(body)
    }
}

/// Open the JumpServer dialog on `mode`, reading through `fetcher`. Once the
/// user imports or syncs, the outcome goes to its handler, and focus goes
/// back to `return_focus`.
#[allow(clippy::too_many_arguments)]
pub fn open_jumpserver_dialog(
    store: Entity<HostStore>,
    fetcher: Arc<dyn JumpServerFetch>,
    mode: JumpServerTab,
    on_imported: ImportHandler,
    on_synced: SyncHandler,
    return_focus: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    let hub = cx.new(|cx| {
        JumpServerDialogHub::new(store, fetcher, mode, on_imported, on_synced, window, cx)
    });
    window.open_dialog(cx, move |dialog, window, cx| {
        let viewport = window.viewport_size();
        let return_focus = return_focus.clone();
        let dialog = dialog
            .title(t!("jumpserver.title"))
            .w(rems(72.)
                .to_pixels(window.rem_size())
                .min(viewport.width * 0.94))
            .margin_top(viewport.height * 0.05)
            .max_h(viewport.height * 0.9)
            .overlay_closable(false)
            .child(hub.clone());
        let footer = {
            let hub = hub.read(cx);
            match hub.mode {
                JumpServerTab::Import => hub.import.read(cx).footer(hub.import.clone()),
                JumpServerTab::Sync => match &hub.sync {
                    Some(sync) => sync.read(cx).footer(sync.clone()),
                    None => hub.import.read(cx).footer(hub.import.clone()),
                },
            }
        };
        let dialog = dialog.footer(footer);
        let hub_ok = hub.clone();
        let hub_close = hub.clone();
        dialog
            .on_ok(move |_, window, cx| {
                let (mode, import, on_imported, sync) = {
                    let hub = hub_ok.read(cx);
                    (
                        hub.mode,
                        hub.import.clone(),
                        hub.on_imported.clone(),
                        hub.sync.clone(),
                    )
                };
                match mode {
                    JumpServerTab::Import => {
                        import.update(cx, |view, cx| view.commit(&on_imported, window, cx))
                    }
                    JumpServerTab::Sync => match sync {
                        Some(sync) => sync.update(cx, |view, cx| view.apply(window, cx)),
                        None => false,
                    },
                }
            })
            .on_close(move |_, window, cx| {
                let (import, sync) = {
                    let hub = hub_close.read(cx);
                    (hub.import.clone(), hub.sync.clone())
                };
                import.update(cx, |view, _| view.stop());
                if let Some(sync) = sync {
                    sync.update(cx, |view, _| view.stop());
                }
                dismiss_form_error(window, cx);
                return_focus.focus(window, cx);
            })
    });
}
