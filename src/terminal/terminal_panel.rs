use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::{
    Icon, IconName, Sizable as _, WindowExt as _,
    dock::{BasePanel, Panel, PanelEvent, TabGroup},
    menu::PopupMenu,
    notification::Notification,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{
    CatalogIcon, CenterTab, CloseEndedTerminal, CloseTerminal, CopyHostAddress, CopyHostId,
    DisconnectTerminal, DuplicateTerminal, EditHost, OpenSftpFromTerminal, ReconnectTerminal,
    RenameTerminal, RevealHost, SendBreak, ShowConnectionLog,
};
use crate::connection::{ConnectionPrompt, ConnectionPromptReply, RememberedSecrets};
use crate::host::{ConnectionState, Host, HostConnection, HostId, HostOs, HostStore, ProtocolKind};
use crate::i18n::t;
use crate::shared::{
    ClosableTabTitle, ConnectionLog, HostMark, LatencyLabel, RenamableTab, close_tab_items,
    tab_bar_suffix,
};

use super::{
    HostTerminalTransports, RemoteTerminalId, ReportedDirectory, SharedTerminalTransportFactory,
    TerminalEvent, TerminalLifecycle, TerminalMenuItems, TerminalNotice, TerminalStatus,
    TerminalView, TransferDirection, X11Trouble, ZmodemReply, in_charset, keeping_alive,
    typing_on_login,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalPanelEvent {
    Input(RemoteTerminalId, super::TerminalInputEvent),
    /// The user copied from the terminal: how many characters.
    Copied(usize),
    Activated(RemoteTerminalId, HostId),
    Closed(RemoteTerminalId, HostId),
    StatusChanged(RemoteTerminalId, HostId),
    /// Connected, again after each reconnection.
    Connected(RemoteTerminalId, HostId),
    /// The shell ended on its own (see [`TerminalEvent::Exited`]): the
    /// right sidebar's 文件 lets go of the connection once its transfers
    /// are done.
    ShellExited(RemoteTerminalId),
    PromptRequested(RemoteTerminalId, HostId, ConnectionPrompt),
    HostOsDetected(HostId, HostOs),
    /// The connection failed on a server of old algorithms only, which the
    /// tab's login did not offer: [`TerminalPanel::reconnect_allowing_legacy_algorithms`]
    /// gets past it (issue #4).
    NeedsLegacyAlgorithms(RemoteTerminalId, HostId),
    /// The host forwards X11, but it does not work on this connection.
    X11Unavailable(RemoteTerminalId, X11Trouble),
    Notice(RemoteTerminalId, TerminalNotice),
    /// The shell reported another folder; the right sidebar's 文件 follows.
    DirectoryChanged(RemoteTerminalId, ReportedDirectory),
    /// `rz` or `sz` started: the user chooses, and the answer goes to
    /// [`TerminalPanel::zmodem_reply`].
    ZmodemAsk(RemoteTerminalId, TransferDirection),
    /// Files dropped on the terminal, for [`TerminalPanel::upload_dropped`].
    FilesDropped(RemoteTerminalId, Vec<PathBuf>),
}

/// A remote-host Dock panel backed by the shared terminal engine: an SSH
/// host's, a Telnet host's or a serial host's.
pub struct TerminalPanel {
    id: RemoteTerminalId,
    host_id: HostId,
    store: Entity<HostStore>,
    terminal: Entity<TerminalView>,
    transports: HostTerminalTransports,
    /// The host as it was when the tab opened: what the tab shows, what
    /// it offers (only SSH has SFTP, only a serial port no address to copy)
    /// and what it connects with, every reconnection included. Editing or
    /// deleting the host leaves it alone: connecting the host anew takes
    /// the new settings, while duplicating a tab copies its snapshot.
    /// Only the system this tab's own connections find is written in.
    host: Host,
    connection: HostConnection,
    /// What the user typed for this tab's connections and the server took
    /// (a password the host does not save): its reconnections, and the
    /// tabs opened from it, are not asked again (issue #156).
    remembered: RememberedSecrets,
    /// Opened from a link (外部连接): nothing beside the terminal.
    external: bool,
    tab_group: Option<WeakEntity<TabGroup>>,
    broadcast: Option<super::BroadcastSelection>,
    /// A title the user gave this tab, to tell apart several connections to
    /// the same host. Lives as long as the tab, like the rest of the layout.
    custom_title: Option<SharedString>,
    /// Applied once, after this copy's first successful connection.
    initial_directory: Option<ReportedDirectory>,
    _subscriptions: Vec<Subscription>,
}

/// A new tab's own snapshot, independent of later changes to its source.
pub(crate) struct TerminalCopy {
    host: Host,
    connection: HostConnection,
    remembered: RememberedSecrets,
    external: bool,
    title: Option<SharedString>,
    directory: Option<ReportedDirectory>,
}

impl TerminalCopy {
    /// A new terminal of the host, with what another connection to it was
    /// typed: 打开终端 on a card of 状态. `None` once the host is gone.
    pub(crate) fn with_secrets(
        store: &HostStore,
        host_id: HostId,
        remembered: RememberedSecrets,
    ) -> Option<Self> {
        let host = store.host(host_id)?.clone();
        Some(Self {
            connection: store.connection_of(&host),
            external: store.is_external(host_id),
            host,
            remembered,
            title: None,
            directory: None,
        })
    }

    /// A new terminal of the host whose shell starts in `folder`, with what
    /// another tab's connection was typed: 在新终端中打开 on an SFTP tab
    /// (issue #198). `None` once the host is gone.
    pub(crate) fn in_folder(
        store: &HostStore,
        host_id: HostId,
        remembered: RememberedSecrets,
        folder: String,
    ) -> Option<Self> {
        let host = store.host(host_id)?.clone();
        Some(Self {
            connection: store.connection_of(&host),
            external: store.is_external(host_id),
            host,
            remembered,
            title: None,
            directory: Some(ReportedDirectory {
                host: None,
                path: folder,
            }),
        })
    }
}

impl TerminalPanel {
    pub fn new(
        id: RemoteTerminalId,
        host_id: HostId,
        store: Entity<HostStore>,
        transports: HostTerminalTransports,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (host, connection, external) = {
            let store = store.read(cx);
            let host = store
                .host(host_id)
                .cloned()
                .expect("terminal hosts must exist in the store");
            let connection = store.connection_of(&host);
            (host, connection, store.is_external(host_id))
        };
        Self::from_copy(
            id,
            TerminalCopy {
                host,
                connection,
                remembered: RememberedSecrets::default(),
                external,
                title: None,
                directory: None,
            },
            store,
            transports,
            window,
            cx,
        )
    }

    pub(crate) fn copy_for_new_tab(&self, cx: &App) -> TerminalCopy {
        TerminalCopy {
            host: self.host.clone(),
            connection: self.connection.clone(),
            remembered: self.remembered.copy(),
            external: self.external,
            title: self.custom_title.clone(),
            directory: self
                .host
                .is_ssh()
                .then(|| self.terminal.read(cx).directory(cx))
                .flatten(),
        }
    }

    pub(crate) fn from_copy(
        id: RemoteTerminalId,
        copy: TerminalCopy,
        store: Entity<HostStore>,
        transports: HostTerminalTransports,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let TerminalCopy {
            host,
            connection,
            remembered,
            external,
            title,
            directory,
        } = copy;
        let host_id = host.id;
        let protocol = host.kind();
        // A copy's folder is restored after what the host types once logged
        // in, which may well change it (`sudo -i`); without those, as soon
        // as the shell is up.
        let mut typed = host.login_lines();
        let directory = match directory {
            Some(directory) if !typed.is_empty() => {
                typed.extend(directory.cd_command());
                None
            }
            directory => directory,
        };
        let terminal = cx.new(|cx| {
            let name = host.name.clone();
            let mut terminal = TerminalView::new(
                ("terminal", id.0),
                move |_| t!("terminal.remote.label", host = name),
                typing_as(
                    &host,
                    typed,
                    transports.factory_for(&connection, &remembered),
                ),
                window,
                cx,
            );
            terminal.set_menu_items(remote_menu_items(
                id,
                host_id,
                protocol,
                host.address_is_ip(),
                store.clone(),
            ));
            terminal.set_ended_actions(ReconnectTerminal(id), CloseEndedTerminal(id), cx);
            terminal.set_backspace(host.backspace);
            terminal.set_send_delay(host.send_delay);
            terminal.take_dropped_files();
            terminal
        });
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&terminal, |this, _, cx| {
                cx.emit(TerminalPanelEvent::StatusChanged(this.id, this.host_id));
                cx.notify();
            }),
            cx.subscribe_in(
                &terminal,
                window,
                |this, _, event: &TerminalEvent, window, cx| match event {
                    TerminalEvent::Input(input) => {
                        cx.emit(TerminalPanelEvent::Input(this.id, input.clone()));
                    }
                    TerminalEvent::Copied(count) => {
                        cx.emit(TerminalPanelEvent::Copied(*count));
                    }
                    TerminalEvent::Started => {
                        if let Some(command) = this
                            .initial_directory
                            .take()
                            .and_then(|directory| directory.cd_command())
                        {
                            // Started means authentication and the shell channel
                            // are ready. The command goes only to the new tab.
                            if let Err(error) = this.terminal.update(cx, |terminal, cx| {
                                terminal.enter_command(&command, true, false, cx)
                            }) {
                                window.push_notification(
                                    Notification::error(t!(
                                        "terminal.remote.restore_directory_failed",
                                        error = error
                                    )),
                                    cx,
                                );
                            }
                        }
                        cx.emit(TerminalPanelEvent::Connected(this.id, this.host_id));
                    }
                    TerminalEvent::Exited => cx.emit(TerminalPanelEvent::ShellExited(this.id)),
                    TerminalEvent::PromptRequested(prompt) => {
                        cx.emit(TerminalPanelEvent::PromptRequested(
                            this.id,
                            this.host_id,
                            prompt.clone(),
                        ));
                    }
                    TerminalEvent::HostOsDetected(os) => {
                        this.host.os = Some(*os);
                        cx.emit(TerminalPanelEvent::HostOsDetected(this.host_id, *os));
                    }
                    TerminalEvent::NeedsLegacyAlgorithms => {
                        cx.emit(TerminalPanelEvent::NeedsLegacyAlgorithms(
                            this.id,
                            this.host_id,
                        ));
                    }
                    TerminalEvent::X11Unavailable(trouble) => {
                        cx.emit(TerminalPanelEvent::X11Unavailable(this.id, trouble.clone()));
                    }
                    TerminalEvent::Notice(notice) => {
                        cx.emit(TerminalPanelEvent::Notice(this.id, notice.clone()));
                    }
                    TerminalEvent::DirectoryChanged(directory) => {
                        cx.emit(TerminalPanelEvent::DirectoryChanged(
                            this.id,
                            directory.clone(),
                        ));
                    }
                    TerminalEvent::ZmodemAsk(direction) => {
                        cx.emit(TerminalPanelEvent::ZmodemAsk(this.id, *direction));
                    }
                    TerminalEvent::FilesDropped(files) => {
                        cx.emit(TerminalPanelEvent::FilesDropped(this.id, files.clone()));
                    }
                    // Only a local transport tells.
                    TerminalEvent::WorkingDirectory(_) => {}
                },
            ),
        ];

        Self {
            id,
            host_id,
            store,
            terminal,
            transports,
            host,
            connection,
            remembered,
            external,
            tab_group: None,
            broadcast: None,
            custom_title: title,
            initial_directory: directory,
            _subscriptions: subscriptions,
        }
    }

    pub fn id(&self) -> RemoteTerminalId {
        self.id
    }

    pub fn host_id(&self) -> HostId {
        self.host_id
    }

    /// The host as the tab took it (see the field).
    pub fn host(&self) -> &Host {
        &self.host
    }

    pub fn detected_hostname(&self, cx: &App) -> Option<SharedString> {
        self.terminal.read(cx).hostname(cx).map(SharedString::from)
    }

    pub fn connection(&self) -> &HostConnection {
        &self.connection
    }

    /// What this tab's connections were typed and kept, for a tab opened
    /// from it to take a copy of (see the field).
    pub fn remembered(&self) -> &RememberedSecrets {
        &self.remembered
    }

    /// Whether only the terminal runs on its connection: a link's, a
    /// Telnet host's or a serial host's.
    pub fn shell_only(&self) -> bool {
        self.external || !self.host.is_ssh()
    }

    pub fn tab_group(&self) -> Option<WeakEntity<TabGroup>> {
        self.tab_group.clone()
    }

    fn tab_menu(&self, cx: &Context<Self>) -> TabMenu {
        let store = self.store.read(cx);
        TabMenu {
            id: self.id,
            host_id: self.host_id,
            host_is_ip: self.host.address_is_ip(),
            protocol: self.host.kind(),
            running: self.lifecycle(cx) == TerminalLifecycle::Running,
            host_exists: store.host(self.host_id).is_some(),
            host_is_ssh: store.host(self.host_id).is_some_and(|host| host.is_ssh()),
            editable: !store.is_temporary(self.host_id),
            group: self.tab_group.clone(),
            panel: cx.entity_id(),
        }
    }

    /// What each connection of the tab told on its way (连接日志).
    pub fn connection_log(&self, cx: &App) -> Entity<ConnectionLog> {
        self.terminal.read(cx).connection_log(cx)
    }

    pub fn terminal(&self) -> &Entity<TerminalView> {
        &self.terminal
    }

    pub(crate) fn set_broadcast_selection(
        &mut self,
        selection: Option<super::BroadcastSelection>,
        cx: &mut Context<Self>,
    ) {
        if self.broadcast != selection {
            self.broadcast = selection;
            cx.notify();
        }
    }

    pub fn lifecycle(&self, cx: &App) -> TerminalLifecycle {
        self.terminal.read(cx).lifecycle(cx)
    }

    /// Where this tab's own connection stands.
    pub fn connection_state(&self, cx: &App) -> ConnectionState {
        match self.lifecycle(cx) {
            TerminalLifecycle::Starting => ConnectionState::Connecting,
            TerminalLifecycle::Running => ConnectionState::Connected,
            TerminalLifecycle::Exited { .. }
            | TerminalLifecycle::Failed(_)
            | TerminalLifecycle::Closing => ConnectionState::Disconnected,
        }
    }

    /// The terminal's state and size, for the window's status bar.
    pub fn status(&self, cx: &App) -> TerminalStatus {
        self.terminal.read(cx).status(cx)
    }

    /// Connect again as the tab first did, typing what the host types once
    /// logged in again too. What the terminal showed stays above the new
    /// connection's output (issue #162).
    pub fn reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let factory = typing_as(
            &self.host,
            self.host.login_lines(),
            self.transports
                .factory_for(&self.connection, &self.remembered),
        );
        self.terminal.update(cx, |terminal, cx| {
            terminal.reconnect_with_factory(factory, cx)
        });
        let focus = self.terminal.read(cx).focus_handle();
        window.focus(&focus, cx);
    }

    /// [`Self::reconnect`], the tab's login offering the old algorithms
    /// from now on, as the user allowed them for its host.
    pub fn reconnect_allowing_legacy_algorithms(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let HostConnection::Ssh(login) = &mut self.connection {
            login.legacy_algorithms = true;
            self.host.legacy_algorithms = true;
        }
        self.reconnect(window, cx);
    }

    pub fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.terminal.update(cx, |terminal, cx| {
            terminal.stop(&t!("terminal.notice.disconnected"), cx)
        });
    }

    /// What the user chose for the transfer `rz` or `sz` started.
    pub fn zmodem_reply(&self, reply: ZmodemReply, cx: &App) {
        self.terminal.read(cx).zmodem_reply(reply, cx);
    }

    /// Upload `files`, dropped on the terminal, with ZMODEM: `rz` typed for
    /// them. Says why not.
    pub fn upload_dropped(
        &mut self,
        files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        self.terminal
            .update(cx, |terminal, cx| terminal.upload_dropped(files, cx))
    }

    /// 发送 Break, for a Telnet or serial host's terminal.
    pub fn send_break(&self, cx: &App) {
        if self.host.kind().sends_break() {
            self.terminal.read(cx).send_break(cx);
        }
    }

    pub fn cancel_connection(&mut self, cx: &mut Context<Self>) {
        self.terminal.update(cx, |terminal, cx| {
            terminal.stop(&t!("terminal.notice.cancelled"), cx)
        });
    }

    pub fn reply_to_prompt(&self, request_id: u64, reply: ConnectionPromptReply, cx: &App) {
        self.terminal
            .read(cx)
            .reply_to_prompt(request_id, reply, cx);
    }
}

impl EventEmitter<PanelEvent> for TerminalPanel {}
impl EventEmitter<TerminalPanelEvent> for TerminalPanel {}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.terminal.read(cx).focus_handle()
    }
}

impl BasePanel for TerminalPanel {
    fn panel_name(&self) -> &'static str {
        "TerminalPanel"
    }

    /// Closing goes through `CloseTerminal`; see `ClosableTabTitle`. Saying
    /// no here also keeps the dock from adding a second 「关闭」 to the 「…」
    /// menu, beside the tab's own close commands.
    fn closable(&self, _: &App) -> bool {
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !active {
            return;
        }
        let focus = self.terminal.read(cx).focus_handle();
        window.focus(&focus, cx);
        cx.emit(TerminalPanelEvent::Activated(self.id, self.host_id));
    }

    fn on_added_to(&mut self, group: WeakEntity<TabGroup>, _: &mut Window, _: &mut Context<Self>) {
        self.tab_group = Some(group);
    }

    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.tab_group = None;
        self.terminal
            .update(cx, |terminal, cx| terminal.shutdown(cx));
        let id = self.host_id;
        cx.emit(TerminalPanelEvent::Closed(self.id, id));
    }
}

impl Panel for TerminalPanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = self.id;
        let (address, os) = (self.host.address.clone(), self.host.os);
        let tab_menu = self.tab_menu(cx);
        let state = self.connection_state(cx);
        let mark = super::BroadcastSelection::lead(
            self.broadcast.clone(),
            CenterTab::Terminal(id),
            self.tab_title(cx),
            HostMark::new(
                ("terminal-tab-os", id.0),
                self.host.name.clone(),
                address,
                os,
            )
            .protocol(self.host.kind())
            .connection_state(state)
            .small(),
        );
        ClosableTabTitle::new(("terminal-tab", id.0), mark, self.tab_title(cx))
            .connection_state(state)
            .closable(("close-terminal", id.0), Box::new(CloseTerminal(id)))
            .listed(CenterTab::Terminal(id), cx.entity_id())
            .context_menu(move |menu, _, cx| tab_menu.build(menu, cx))
    }

    /// The list of the tabs that do not fit, then the connection's latest
    /// round trip. The latency shows only while the shell runs, so a
    /// dropped connection leaves no stale number. SFTP and 重新连接 are in
    /// the tab's menu and the terminal's, not here, where they took room.
    fn title_suffix(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let terminal = self.terminal.read(cx);
        let latency = (terminal.lifecycle(cx) == TerminalLifecycle::Running)
            .then(|| terminal.latency(cx))
            .flatten()
            .map(|latency| {
                LatencyLabel::new(("terminal-latency", self.id.0), latency).into_any_element()
            });
        tab_bar_suffix(cx.entity_id(), self.focus_handle(cx), latency, cx)
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        self.tab_menu(cx).build(menu, cx)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

/// What a remote terminal adds to its context menu: copying the host's
/// address and ID below 复制, and the connection's commands at the bottom.
/// Only an SSH host has SFTP to open, and a serial host no address to copy;
/// a deleted host has neither.
fn remote_menu_items(
    id: RemoteTerminalId,
    host_id: HostId,
    protocol: ProtocolKind,
    address_is_ip: bool,
    store: Entity<HostStore>,
) -> TerminalMenuItems {
    let copy = Rc::new(move |menu: PopupMenu, cx: &App| {
        // Named after what the address is, as in the tab's menu.
        let copy_host = if address_is_ip {
            t!("terminal.remote.copy_ip")
        } else {
            t!("terminal.remote.copy_host_name")
        };
        let exists = store.read(cx).host(host_id).is_some();
        menu.when(protocol.has_address() && exists, |menu| {
            menu.menu_with_icon(
                copy_host,
                Icon::new(CatalogIcon::ClipboardCopy),
                Box::new(CopyHostAddress(host_id)),
            )
        })
        .menu_with_icon(
            t!("terminal.remote.copy_id"),
            Icon::new(CatalogIcon::ClipboardCopy),
            Box::new(CopyHostId(host_id)),
        )
    });
    let commands = Rc::new(move |menu: PopupMenu, lifecycle: &TerminalLifecycle| {
        let connected = matches!(
            lifecycle,
            TerminalLifecycle::Starting | TerminalLifecycle::Running
        );
        menu.when(protocol.is_ssh(), |menu| {
            menu.menu_with_icon(
                t!("terminal.remote.open_sftp"),
                Icon::new(CatalogIcon::FolderTree),
                Box::new(OpenSftpFromTerminal(id)),
            )
        })
        .menu_with_icon(
            t!("terminal.remote.reconnect"),
            Icon::new(CatalogIcon::RefreshCw),
            Box::new(ReconnectTerminal(id)),
        )
        .menu_with_icon_and_disabled(
            t!("terminal.remote.disconnect"),
            Icon::new(CatalogIcon::Unplug),
            Box::new(DisconnectTerminal(id)),
            !connected,
        )
    });
    TerminalMenuItems { copy, commands }
}

/// The commands of one remote terminal tab, as a snapshot taken while the tab
/// renders. The tab's context menu and the tab bar's 「…」 menu both build
/// from it, so the two always list the same commands.
#[derive(Clone)]
struct TabMenu {
    id: RemoteTerminalId,
    host_id: HostId,
    host_is_ip: bool,
    /// What the host is: an SSH host's tab has SFTP, a Telnet or serial
    /// host's 发送 Break, and all but a serial host's the address.
    protocol: ProtocolKind,
    /// Whether the terminal is connected, which a break needs.
    running: bool,
    /// The host is still there: deleted, it has nothing to connect to,
    /// open SFTP on, copy or edit.
    host_exists: bool,
    /// It is an SSH host now, which a new SFTP connection needs whatever
    /// the tab's own protocol.
    host_is_ssh: bool,
    /// A saved host; a temporary one has nothing to edit, and is in no
    /// list to show it in.
    editable: bool,
    group: Option<WeakEntity<TabGroup>>,
    panel: EntityId,
}

impl RenamableTab for TerminalPanel {
    /// The detected hostname when one has been seen (following nested SSH
    /// hops), else the host's name when the tab opened.
    fn default_title(&self, cx: &App) -> SharedString {
        self.detected_hostname(cx)
            .unwrap_or_else(|| self.host.name.clone())
    }
    /// The tab's label: its own title when it has one, else the host name.
    fn tab_title(&self, cx: &App) -> SharedString {
        self.custom_title
            .clone()
            .unwrap_or_else(|| self.default_title(cx))
    }
    fn set_custom_title(&mut self, title: Option<SharedString>, cx: &mut Context<Self>) {
        self.custom_title = title;
        cx.notify();
    }
}

impl TabMenu {
    fn build(&self, menu: PopupMenu, cx: &App) -> PopupMenu {
        let (id, host_id) = (self.id, self.host_id);
        let copy_host = if self.host_is_ip {
            t!("terminal.remote.copy_ip")
        } else {
            t!("terminal.remote.copy_host_name")
        };
        let exists = self.host_exists;
        let mut menu = menu
            .menu_with_icon(
                t!("terminal.remote.rename"),
                Icon::new(CatalogIcon::Pencil),
                Box::new(RenameTerminal(id)),
            )
            .when(exists, |menu| {
                menu.menu_with_icon(
                    t!("terminal.remote.duplicate"),
                    Icon::new(IconName::Copy),
                    Box::new(DuplicateTerminal(id)),
                )
            });
        let protocol = self.protocol;
        menu = menu
            .when(protocol.sends_break(), |menu| {
                menu.menu_with_icon_and_disabled(
                    t!("terminal.remote.send_break"),
                    Icon::new(CatalogIcon::Zap),
                    Box::new(SendBreak(id)),
                    !self.running,
                )
            })
            .when(self.host_is_ssh, |menu| {
                menu.menu_with_icon(
                    t!("terminal.remote.open_sftp"),
                    Icon::new(CatalogIcon::FolderTree),
                    Box::new(OpenSftpFromTerminal(id)),
                )
            })
            .when(protocol.has_address() && exists, |menu| {
                menu.menu_with_icon(
                    copy_host,
                    Icon::new(IconName::Copy),
                    Box::new(CopyHostAddress(host_id)),
                )
            })
            // As in the terminal's own menu, after the address.
            .when(exists, |menu| {
                menu.menu_with_icon(
                    t!("terminal.remote.copy_id"),
                    Icon::new(IconName::Copy),
                    Box::new(CopyHostId(host_id)),
                )
            });
        menu = menu
            .menu_with_icon(
                t!("terminal.remote.reconnect"),
                Icon::new(CatalogIcon::RefreshCw),
                Box::new(ReconnectTerminal(id)),
            )
            // What the connections of an SSH terminal told on their way.
            .when(protocol.is_ssh(), |menu| {
                menu.menu_with_icon(
                    t!("shared.connection_log.menu"),
                    Icon::new(CatalogIcon::ScrollText),
                    Box::new(ShowConnectionLog(CenterTab::Terminal(id))),
                )
            });
        if self.editable && exists {
            menu = menu
                .menu_with_icon(
                    t!("terminal.remote.edit_host"),
                    Icon::new(CatalogIcon::Pencil),
                    Box::new(EditHost(host_id)),
                )
                .menu_with_icon(
                    t!("terminal.remote.reveal_host"),
                    Icon::new(CatalogIcon::LocateFixed),
                    Box::new(RevealHost(host_id)),
                );
        }
        let menu = menu.separator();
        close_tab_items(
            menu,
            CenterTab::Terminal(id),
            self.group.clone(),
            self.panel,
            cx,
        )
    }
}

/// `factory`'s connections, typing as `host` says: `login` once logged in,
/// 空闲保活 while idle, all in its encoding.
fn typing_as(
    host: &Host,
    login: Vec<String>,
    factory: SharedTerminalTransportFactory,
) -> SharedTerminalTransportFactory {
    keeping_alive(
        in_charset(typing_on_login(factory, login), host.charset),
        host.idle_keepalive.clone(),
        host.backspace,
    )
}

impl Render for TerminalPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.terminal.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::typing_as;
    use crate::host::{Backspace, Charset, Host, HostDraft, HostId, IdleKeepalive, IdleSend};
    use crate::terminal::{TerminalTransport, TerminalTransportFactory};

    struct Nothing;

    impl TerminalTransportFactory for Nothing {
        fn create(&self) -> Box<dyn TerminalTransport> {
            unreachable!()
        }
    }

    #[test]
    fn a_host_s_connections_type_as_it_says() {
        let draft = HostDraft::telnet("switch", "10.0.0.5", 23, None);
        let plain = Host::new(HostId(1), draft.clone());
        let factory = typing_as(&plain, Vec::new(), Arc::new(Nothing));
        assert!(factory.idle_input().is_none());
        assert!(factory.login_commands().is_empty());

        let host = Host::new(
            HostId(1),
            draft
                .with_charset(Charset::Gbk)
                .with_backspace(Backspace::ControlH)
                .with_idle_keepalive(Some(IdleKeepalive::new(10, IdleSend::Nul))),
        );
        let factory = typing_as(&host, vec!["ls".into()], Arc::new(Nothing));
        let idle = factory.idle_input().unwrap();
        assert_eq!(idle.after, Duration::from_secs(600));
        assert_eq!(idle.send, IdleSend::Nul);
        assert_eq!(idle.backspace, Backspace::ControlH);
        assert_eq!(factory.login_commands(), ["ls"]);
        assert_eq!(factory.charset(), Charset::Gbk);
    }
}
