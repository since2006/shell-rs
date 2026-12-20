//! 状态 (issue #220): its tab, the hosts it shows, and the questions its
//! connections ask, which wait on their cards until clicked.

use gpui_kit::component::dock::{DockPlacement, panel_handle};
use gpui_kit::*;

use super::front::follow_focus;
use super::workspace_view::{PromptOwner, Workspace};
use crate::app::{
    AnswerStatusPrompt, CenterTab, ChooseStatusHosts, CloseStatus, CloseStatusDetails,
    FilterStatusHosts, FlipStatusRing, OpenSftpFromStatus, OpenStatus, OpenTerminalFromStatus,
    ReconnectStatusHost, RemoveHostsFromStatus, SetStatusView, ShowHostsOnStatus,
    ShowNextStatusHost, ShowPreviousStatusHost, ShowStatusContainers, ShowStatusDetails,
    ShowStatusGpu, SortStatusContainers, SortStatusProcesses,
};
use crate::host::{HostId, HostStore};
use crate::i18n::t;
use crate::settings::SettingsStore;
use crate::status::{
    SharedStatusTransportProvider, StatusMonitors, StatusMonitorsEvent, StatusPanel,
    StatusPanelEvent, StatusRing, StatusSection, open_status_host_picker,
};
use crate::terminal::TerminalCopy;

impl Workspace {
    /// 状态, while it is open. There is only ever one.
    pub fn status_tab(&self) -> Option<&Entity<StatusPanel>> {
        self.status_tab.as_ref()
    }

    pub fn status_monitors(&self) -> &Entity<StatusMonitors> {
        &self.status_monitors
    }

    /// How 状态 reads its hosts. Production only: without it nothing
    /// connects, and the cards say where they stand.
    pub fn set_status_provider(
        &mut self,
        provider: SharedStatusTransportProvider,
        cx: &mut Context<Self>,
    ) {
        self.status_monitors
            .update(cx, |monitors, cx| monitors.set_provider(provider, cx));
    }

    /// Open 状态, or bring it forward: one place, as the settings are.
    pub(super) fn on_open_status(
        &mut self,
        _: &OpenStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_status(window, cx);
    }

    pub(super) fn open_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.status_tab.clone() {
            let group = panel.read(cx).tab_group();
            self.activate_tab(group, panel.entity_id(), window, cx);
            // Already displayed, the group reports nothing, so the panel
            // takes the focus itself.
            panel.update(cx, |panel, cx| panel.show(window, cx));
            return;
        }
        let panel = self.new_status_panel(window, cx);
        self.dock_area.update(cx, |area, cx| {
            area.add_panel_view(panel_handle(panel), DockPlacement::Center, None, window, cx);
        });
        self.remember_status_open(true, cx);
    }

    /// Make the 状态 panel and follow it; the caller puts it in the dock.
    fn new_status_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<StatusPanel> {
        let (store, settings, monitors) = (
            self.store.clone(),
            self.settings().clone(),
            self.status_monitors.clone(),
        );
        let panel = cx.new(|cx| StatusPanel::new(store, settings, monitors, window, cx));
        self.follow_status_panel(panel.clone(), window, cx);
        panel
    }

    /// Follow the 状态 panel in the dock: which tab is in front, and its
    /// closing.
    pub(super) fn follow_status_panel(
        &mut self,
        panel: Entity<StatusPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscription = cx.subscribe_in(
            &panel,
            window,
            |this, _, event: &StatusPanelEvent, window, cx| {
                match event {
                    StatusPanelEvent::Activated => {
                        this.set_active_tab(Some(CenterTab::Status), window, cx);
                    }
                    StatusPanelEvent::Closed => {
                        this.status_tab = None;
                        if this.active_tab == Some(CenterTab::Status) {
                            this.set_active_tab(None, window, cx);
                        }
                    }
                }
                cx.notify();
            },
        );
        self._subscriptions.push(subscription);
        let focus = panel.read(cx).focus_handle(cx);
        self._subscriptions
            .push(follow_focus(CenterTab::Status, &focus, window, cx));
        self.status_tab = Some(panel);
    }

    pub(super) fn on_close_status(
        &mut self,
        _: &CloseStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            self.dock_area
                .update(cx, |area, cx| area.remove_panel(panel, window, cx));
        }
        // Closed by the user, not by quitting: the next launch leaves it so.
        self.remember_status_open(false, cx);
    }

    /// Whether the next launch opens 状态 again.
    fn remember_status_open(&self, open: bool, cx: &mut Context<Self>) {
        let settings: &Entity<SettingsStore> = self.settings();
        if settings.read(cx).settings().status.open != open {
            settings.update(cx, |settings, cx| {
                settings.update(|settings| settings.status.open = open, cx)
            });
        }
    }

    pub(super) fn on_choose_status_hosts(
        &mut self,
        _: &ChooseStatusHosts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        open_status_host_picker(self.store.clone(), window, cx);
    }

    pub(super) fn on_show_hosts_on_status(
        &mut self,
        action: &ShowHostsOnStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hosts = readable(self.store.read(cx), &action.0);
        if !hosts.is_empty() {
            self.store.update(cx, |store, cx| {
                store.set_hosts_status_shown(hosts, true, cx)
            });
        }
        self.open_status(window, cx);
    }

    pub(super) fn on_remove_hosts_from_status(
        &mut self,
        action: &RemoveHostsFromStatus,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hosts = action.0.clone();
        self.store.update(cx, |store, cx| {
            store.set_hosts_status_shown(hosts, false, cx)
        });
    }

    pub(super) fn on_show_status_details(
        &mut self,
        action: &ShowStatusDetails,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            panel.update(cx, |panel, cx| panel.show_details(action.0, cx));
        }
    }

    pub(super) fn on_show_status_gpu(
        &mut self,
        action: &ShowStatusGpu,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            panel.update(cx, |panel, cx| {
                panel.show_section(action.0, StatusSection::Gpu, cx)
            });
        }
    }

    pub(super) fn on_show_status_containers(
        &mut self,
        action: &ShowStatusContainers,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            panel.update(cx, |panel, cx| {
                panel.show_section(action.0, StatusSection::Containers, cx)
            });
        }
    }

    pub(super) fn on_close_status_details(
        &mut self,
        _: &CloseStatusDetails,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            panel.update(cx, |panel, cx| panel.close_details(cx));
        }
    }

    pub(super) fn on_show_previous_status_host(
        &mut self,
        _: &ShowPreviousStatusHost,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            panel.update(cx, |panel, cx| panel.step_details(false, cx));
        }
    }

    pub(super) fn on_show_next_status_host(
        &mut self,
        _: &ShowNextStatusHost,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            panel.update(cx, |panel, cx| panel.step_details(true, cx));
        }
    }

    pub(super) fn on_sort_status_processes(
        &mut self,
        action: &SortStatusProcesses,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            panel.update(cx, |panel, cx| panel.set_process_order(action.0, cx));
        }
    }

    pub(super) fn on_sort_status_containers(
        &mut self,
        action: &SortStatusContainers,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.status_tab.clone() {
            panel.update(cx, |panel, cx| panel.set_container_order(action.0, cx));
        }
    }

    /// Show one tab's hosts, for this launch and the next.
    pub(super) fn on_filter_status_hosts(
        &mut self,
        action: &FilterStatusHosts,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let group = action.0.clone();
        self.settings().update(cx, |settings, cx| {
            settings.update(|settings| settings.status.group = group, cx)
        });
    }

    /// Lay the hosts out another way, for this launch and the next.
    pub(super) fn on_set_status_view(
        &mut self,
        action: &SetStatusView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = action.0;
        self.settings().update(cx, |settings, cx| {
            settings.update(|settings| settings.status.view = view, cx)
        });
        // What had the keyboard, a group's tab, may go with the last view.
        if self.active_tab == Some(CenterTab::Status)
            && let Some(panel) = &self.status_tab
        {
            window.focus(&panel.read(cx).focus_handle(cx), cx);
        }
    }

    /// Turn a ring of every card over, for this launch and the next.
    pub(super) fn on_flip_status_ring(
        &mut self,
        action: &FlipStatusRing,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ring = action.0;
        self.settings().update(cx, |settings, cx| {
            settings.update(
                |settings| {
                    let rings = &mut settings.status.rings;
                    match ring {
                        StatusRing::Cpu => rings.load = !rings.load,
                        StatusRing::Memory => rings.swap = !rings.swap,
                        StatusRing::Disk => rings.disk_busy = !rings.disk_busy,
                    }
                },
                cx,
            )
        });
    }

    /// Open the question a card waits on: one at a time, in turn with the
    /// others the window asks, never by itself.
    pub(super) fn on_answer_status_prompt(
        &mut self,
        action: &AnswerStatusPrompt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = action.0;
        let Some((generation, prompt)) = self.status_monitors.read(cx).prompt(host) else {
            return;
        };
        let owner = PromptOwner::Status(host, generation);
        let asked = self
            .prompt_queue
            .iter()
            .any(|(queued, _, _)| *queued == owner)
            || self
                .active_prompt
                .is_some_and(|(active, _, _)| active == owner);
        if !asked {
            self.enqueue_prompt(owner, host, prompt, window, cx);
        }
    }

    pub(super) fn on_reconnect_status_host(
        &mut self,
        action: &ReconnectStatusHost,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = action.0;
        self.status_monitors
            .update(cx, |monitors, cx| monitors.reconnect(host, cx));
        self.cancel_status_prompts(host, window, cx);
    }

    /// A terminal of the card's host, logging in with what its connection
    /// was typed, as 复制会话 does.
    pub(super) fn on_open_terminal_from_status(
        &mut self,
        action: &OpenTerminalFromStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let remembered = self.status_monitors.read(cx).remembered(action.0).copy();
        let Some(copy) = TerminalCopy::with_secrets(self.store.read(cx), action.0, remembered)
        else {
            return;
        };
        self.open_remote_terminal(action.0, Some(copy), None, window, cx);
    }

    pub(super) fn on_open_sftp_from_status(
        &mut self,
        action: &OpenSftpFromStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let remembered = self.status_monitors.read(cx).remembered(action.0).copy();
        self.open_explorer(action.0, remembered, window, cx);
    }

    pub(super) fn on_status_monitors_event(
        &mut self,
        event: &StatusMonitorsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            // A question of a run that is over, or answered elsewhere, has
            // nobody to answer to.
            StatusMonitorsEvent::PhaseChanged(host) => {
                let monitors = self.status_monitors.read(cx);
                if monitors.prompt(*host).is_none() {
                    self.cancel_status_prompts(*host, window, cx);
                }
            }
        }
    }

    /// Drop the questions of `host`'s connections on 状态.
    fn cancel_status_prompts(&mut self, host: HostId, window: &mut Window, cx: &mut Context<Self>) {
        let of_host =
            |owner: &PromptOwner| matches!(owner, PromptOwner::Status(id, _) if *id == host);
        self.prompt_queue.retain(|(owner, _, _)| !of_host(owner));
        if let Some((owner, _, _)) = self.active_prompt
            && of_host(&owner)
        {
            self.cancel_prompts_for_owner(owner, window, cx);
        }
    }

    /// Who is asking, for a question of 状态: it may have started while
    /// the user was looking at the cards, not at a tab of the host.
    pub(super) fn status_prompt_origin(&self, host: HostId, cx: &App) -> Option<String> {
        let host = self.store.read(cx).host(host)?;
        Some(t!("workspace.status.prompt_origin", host = host.name).to_string())
    }

    pub(super) fn status_prompt_is_live(&self, host: HostId, generation: u64, cx: &App) -> bool {
        self.status_monitors.read(cx).generation(host) == Some(generation)
    }

    pub(super) fn reply_to_status_prompt(
        &self,
        host: HostId,
        generation: u64,
        request_id: u64,
        reply: crate::connection::ConnectionPromptReply,
        cx: &mut App,
    ) {
        self.status_monitors.update(cx, |monitors, cx| {
            monitors.reply_to_prompt(host, generation, request_id, reply, cx)
        });
    }
}

/// The hosts of `hosts` 状态 can read: SSH hosts that run commands.
fn readable(store: &HostStore, hosts: &[HostId]) -> Vec<HostId> {
    hosts
        .iter()
        .filter(|id| store.host(**id).is_some_and(|host| host.can_show_status()))
        .copied()
        .collect()
}
