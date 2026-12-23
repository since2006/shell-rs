use std::borrow::Cow;
use std::sync::LazyLock;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::Button,
    dock::{BasePanel, Panel, PanelEvent, TabGroup},
    h_flex,
    menu::PopupMenu,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use regex::Regex;

use crate::app::{
    CatalogIcon, CenterTab, CloseLocalTerminal, RenameLocalTerminal, RestartLocalTerminal,
};
use crate::i18n::t;
use crate::shared::{ClosableTabTitle, RenamableTab, close_tab_items, tab_bar_suffix};

use super::{
    LocalShell, LocalTerminalId, SharedTerminalTransportFactory, TerminalEvent, TerminalLifecycle,
    TerminalNotice, TerminalStatus, TerminalView, TransferDirection, ZmodemReply,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalTerminalPanelEvent {
    Input(LocalTerminalId, super::TerminalInputEvent),
    /// The user copied from the terminal: how many characters.
    Copied(usize),
    Activated(LocalTerminalId),
    Closed(LocalTerminalId),
    StatusChanged(LocalTerminalId),
    Notice(LocalTerminalId, TerminalNotice),
    /// `rz` or `sz` started (a shell of this computer can ssh on): the
    /// user chooses, and the answer goes to [`LocalTerminalPanel::zmodem_reply`].
    ZmodemAsk(LocalTerminalId, TransferDirection),
    /// The shell is in another folder now.
    WorkingDirectory(LocalTerminalId, std::path::PathBuf),
}

/// What 项目 calls one of its terminals. Its tab shows the name until the
/// shell or a program titles it, as a terminal app's tab does, or the
/// `title` it had last time until then; a name `fixed` by hand shows over
/// any title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedName {
    pub name: SharedString,
    pub fixed: bool,
    pub title: Option<SharedString>,
}

/// A local login-shell Dock tab backed by the shared terminal view.
pub struct LocalTerminalPanel {
    id: LocalTerminalId,
    /// Its name in 项目, for a terminal kept there.
    name: Option<SavedName>,
    /// The title 重命名标签 gave a plain local terminal, over the shell's,
    /// for as long as the tab is open.
    custom_title: Option<SharedString>,
    directory: Option<std::path::PathBuf>,
    /// The shell chosen for this one as it opened, which it restarts with;
    /// without one, the settings' at that moment.
    shell: Option<LocalShell>,
    terminal: Entity<TerminalView>,
    tab_group: Option<WeakEntity<TabGroup>>,
    broadcast: Option<super::BroadcastSelection>,
    _subscriptions: Vec<Subscription>,
}

impl LocalTerminalPanel {
    pub fn new(
        id: LocalTerminalId,
        factory: SharedTerminalTransportFactory,
        name: Option<SavedName>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fixed = name.as_ref().map(|name| name.name.clone());
        let terminal = cx.new(|cx| {
            TerminalView::new(
                ("local-terminal", id.0),
                move |_| fixed.clone().unwrap_or_else(|| default_title(id)),
                factory,
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.observe(&terminal, move |_, _, cx| {
                cx.emit(LocalTerminalPanelEvent::StatusChanged(id));
                cx.notify();
            }),
            cx.subscribe(
                &terminal,
                move |this, _, event: &TerminalEvent, cx| match event {
                    TerminalEvent::Input(input) => {
                        cx.emit(LocalTerminalPanelEvent::Input(id, input.clone()));
                    }
                    TerminalEvent::Copied(count) => {
                        cx.emit(LocalTerminalPanelEvent::Copied(*count));
                    }
                    TerminalEvent::Notice(notice) => {
                        cx.emit(LocalTerminalPanelEvent::Notice(id, notice.clone()));
                    }
                    TerminalEvent::ZmodemAsk(direction) => {
                        cx.emit(LocalTerminalPanelEvent::ZmodemAsk(id, *direction));
                    }
                    TerminalEvent::WorkingDirectory(folder) => {
                        this.directory = Some(folder.clone());
                        cx.emit(LocalTerminalPanelEvent::WorkingDirectory(
                            id,
                            folder.clone(),
                        ));
                    }
                    _ => {}
                },
            ),
        ];

        Self {
            id,
            name,
            custom_title: None,
            terminal,
            directory: None,
            shell: None,
            tab_group: None,
            broadcast: None,
            _subscriptions: subscriptions,
        }
    }

    /// 「本地终端 1」, or its name in 项目: what a notification calls it,
    /// whatever title the shell gives the tab.
    pub fn default_title(&self) -> SharedString {
        self.name
            .as_ref()
            .map_or_else(|| default_title(self.id), |name| name.name.clone())
    }

    /// Opened with this shell, not the one the settings name.
    pub fn set_shell(&mut self, shell: LocalShell) {
        self.shell = Some(shell);
    }

    pub fn shell(&self) -> Option<&LocalShell> {
        self.shell.as_ref()
    }

    pub fn directory(&self) -> Option<&std::path::Path> {
        self.directory.as_deref()
    }

    pub fn tab_group(&self) -> Option<WeakEntity<TabGroup>> {
        self.tab_group.clone()
    }

    pub fn terminal(&self) -> &Entity<TerminalView> {
        &self.terminal
    }

    /// What the user chose for the transfer `rz` or `sz` started.
    pub fn zmodem_reply(&self, reply: ZmodemReply, cx: &App) {
        self.terminal.read(cx).zmodem_reply(reply, cx);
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

    pub fn status(&self, cx: &App) -> TerminalStatus {
        self.terminal.read(cx).status(cx)
    }

    /// Start anew with `factory`, which runs the shell chosen for this
    /// terminal, or the one the settings name now.
    pub fn restart(
        &mut self,
        factory: SharedTerminalTransportFactory,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.terminal.update(cx, |terminal, cx| {
            terminal.restart_with_factory(factory, cx)
        });
        let focus = self.terminal.read(cx).focus_handle();
        window.focus(&focus, cx);
    }

    /// Call it by its name in 项目, renamed there.
    pub fn set_name(&mut self, name: SavedName, cx: &mut Context<Self>) {
        if self.name.as_ref() != Some(&name) {
            self.name = Some(name);
            cx.notify();
        }
    }

    /// The title its shell or a program gives it, short: `None` before one
    /// does. 项目 shows it for a terminal's name, as the tab does.
    pub fn shell_title(&self, cx: &App) -> Option<SharedString> {
        let computer = crate::app::computer_name();
        if let Some(host) = self.terminal.read(cx).hostname(cx)
            && let Some(here) = computer.as_deref()
            && !is_this_host(&host, here)
        {
            return Some(host.into());
        }
        let title = self.terminal.read(cx).title(cx)?;
        Some(short_title(&title, computer.as_deref()).into_owned().into())
    }

    pub(crate) fn display_title(&self, cx: &App) -> SharedString {
        if let Some(name) = self.name.as_ref().filter(|name| name.fixed) {
            return name.name.clone();
        }
        if let Some(title) = &self.custom_title {
            return title.clone();
        }
        self.shell_title(cx)
            .or_else(|| self.name.as_ref().and_then(|name| name.title.clone()))
            .unwrap_or_else(|| self.default_title())
    }
}

/// Plain local terminals only: one of 项目 is renamed there.
impl RenamableTab for LocalTerminalPanel {
    /// What the tab goes back to: the shell's title as it is now, or the
    /// numbered name before the shell has set one. Saving it unchanged
    /// keeps the tab following the shell.
    fn default_title(&self, cx: &App) -> SharedString {
        self.shell_title(cx)
            .unwrap_or_else(|| LocalTerminalPanel::default_title(self))
    }
    fn tab_title(&self, cx: &App) -> SharedString {
        self.display_title(cx)
    }
    fn set_custom_title(&mut self, title: Option<SharedString>, cx: &mut Context<Self>) {
        self.custom_title = title;
        cx.notify();
    }
}

impl EventEmitter<PanelEvent> for LocalTerminalPanel {}
impl EventEmitter<LocalTerminalPanelEvent> for LocalTerminalPanel {}

impl Focusable for LocalTerminalPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.terminal.read(cx).focus_handle()
    }
}

impl BasePanel for LocalTerminalPanel {
    fn panel_name(&self) -> &'static str {
        "LocalTerminalPanel"
    }

    /// Closing goes through `CloseLocalTerminal`; see `ClosableTabTitle`.
    /// Saying no here also keeps the dock from adding a second 「关闭」 to the
    /// 「…」 menu, beside the tab's own close commands.
    fn closable(&self, _: &App) -> bool {
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if active {
            let focus = self.terminal.read(cx).focus_handle();
            window.focus(&focus, cx);
            cx.emit(LocalTerminalPanelEvent::Activated(self.id));
        }
    }

    fn on_added_to(&mut self, group: WeakEntity<TabGroup>, _: &mut Window, _: &mut Context<Self>) {
        self.tab_group = Some(group);
    }

    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.tab_group = None;
        self.terminal
            .update(cx, |terminal, cx| terminal.shutdown(cx));
        cx.emit(LocalTerminalPanelEvent::Closed(self.id));
    }
}

impl Panel for LocalTerminalPanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, group, panel) = (self.id, self.tab_group.clone(), cx.entity_id());
        let mark = super::BroadcastSelection::lead(
            self.broadcast.clone(),
            CenterTab::LocalTerminal(id),
            self.display_title(cx),
            Icon::new(CatalogIcon::Terminal).small(),
        );
        ClosableTabTitle::new(
            ("local-terminal-tab", self.id.0),
            mark,
            self.display_title(cx),
        )
        .closable(
            ("close-local-terminal", self.id.0),
            Box::new(CloseLocalTerminal(self.id)),
        )
        .listed(CenterTab::LocalTerminal(id), panel)
        .context_menu(move |menu, _, cx| tab_menu(menu, id, group.clone(), panel, cx))
    }

    /// The list of the tabs that do not fit, when some do not. 重新启动 is
    /// in the tab's menu, not here, where it took room.
    fn title_suffix(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        tab_bar_suffix(cx.entity_id(), self.focus_handle(cx), None, cx)
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        tab_menu(menu, self.id, self.tab_group.clone(), cx.entity_id(), cx)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for LocalTerminalPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lifecycle = self.terminal.read(cx).lifecycle(cx);
        let show_restart = matches!(
            lifecycle,
            TerminalLifecycle::Exited { .. } | TerminalLifecycle::Failed(_)
        );
        let id = self.id;

        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(self.terminal.clone()))
            .when(show_restart, |column| {
                column.child(
                    h_flex()
                        .id(("local-terminal-exit", id.0))
                        .test_support()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().muted)
                        .text_sm()
                        .child(lifecycle.to_string())
                        .child(
                            Button::new(("restart-local-terminal", id.0))
                                .small()
                                .icon(Icon::new(CatalogIcon::RefreshCw))
                                .label(t!("terminal.local.restart"))
                                .on_click(move |_, window, cx| {
                                    window.dispatch_action(Box::new(RestartLocalTerminal(id)), cx)
                                }),
                        ),
                )
            })
    }
}

/// A title up to this long shows whole, `xuz@mac:~/src` as it is: the
/// folder alone, `src` or `~`, says too little.
const WHOLE_TITLE_CHARS: usize = 30;

/// The shell's title, short enough to tell tabs apart by.
///
/// - Shells title a window `user@host:~/src/app` (oh-my-zsh, bash on
///   Debian and Fedora). On `this_host`, a title longer than
///   [`WHOLE_TITLE_CHARS`] shows as the folder alone, `app`: the user and
///   host are the same on every local tab. A host ssh'd to from here keeps
///   the whole title.
/// - The Windows console titles a window with the whole path of what runs
///   in it (`C:\Windows\system32\cmd.exe - ping localhost`), which leaves a
///   tab little else; each such path shows as the program's name, `cmd`.
fn short_title<'a>(title: &'a str, this_host: Option<&str>) -> Cow<'a, str> {
    static USER_HOST_FOLDER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[^@\s]+@([^:\s]+): ?([~/].*)$").expect("pattern"));
    static PROGRAM_PATH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\b[a-z]:\\(?:[^\\/:*?"<>|\r\n]+\\)*([^\\/:*?"<>|\r\n]+?)\.exe\b"#)
            .expect("pattern")
    });
    if let Some(this_host) = this_host
        && title.chars().count() > WHOLE_TITLE_CHARS
        && let Some(parts) = USER_HOST_FOLDER.captures(title)
        && is_this_host(&parts[1], this_host)
    {
        let path = parts.get(2).expect("group").as_str();
        return match path.trim_end_matches('/') {
            "" => Cow::Borrowed("/"),
            path => Cow::Borrowed(path.rsplit('/').next().unwrap_or(path)),
        };
    }
    PROGRAM_PATH.replace_all(title, "$1")
}

/// Whether `host` in a title names this computer, `this_host`: whole, or
/// up to its first dot as prompts write it.
fn is_this_host(host: &str, this_host: &str) -> bool {
    let short = this_host.split('.').next().unwrap_or(this_host);
    host.eq_ignore_ascii_case(this_host) || host.eq_ignore_ascii_case(short)
}

/// 「本地终端 1」, in the interface language.
fn default_title(id: LocalTerminalId) -> SharedString {
    t!("terminal.local.title", number = id.0)
}

/// The commands of a local terminal tab, shared by its context menu and the
/// tab bar's 「…」 menu.
fn tab_menu(
    menu: PopupMenu,
    id: LocalTerminalId,
    group: Option<WeakEntity<TabGroup>>,
    panel: EntityId,
    cx: &App,
) -> PopupMenu {
    let menu = menu
        .menu_with_icon(
            t!("terminal.local.rename"),
            Icon::new(CatalogIcon::Pencil),
            Box::new(RenameLocalTerminal(id)),
        )
        .menu_with_icon(
            t!("terminal.local.restart"),
            Icon::new(CatalogIcon::RefreshCw),
            Box::new(RestartLocalTerminal(id)),
        )
        .separator();
    close_tab_items(menu, CenterTab::LocalTerminal(id), group, panel, cx)
}

#[cfg(test)]
mod tests {
    use super::short_title;

    #[test]
    fn a_programs_path_in_the_title_shows_as_its_name() {
        for (title, shown) in [
            (
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
                "powershell",
            ),
            (r"C:\Windows\system32\cmd.exe", "cmd"),
            (
                r"C:\WINDOWS\system32\cmd.exe - ping  localhost",
                "cmd - ping  localhost",
            ),
            (r"C:\Program Files\PowerShell\7\pwsh.exe", "pwsh"),
            (r"管理员: C:\Windows\system32\cmd.exe", "管理员: cmd"),
            // What is not a program's path stays.
            ("xuz@mac: ~/src", "xuz@mac: ~/src"),
            (r"D:\work", r"D:\work"),
            ("vim notes.exe.txt", "vim notes.exe.txt"),
        ] {
            assert_eq!(short_title(title, None), shown, "{title}");
        }
    }

    #[test]
    fn this_computers_user_and_host_show_as_the_folder() {
        let here = Some("XuzdeMacBook-Pro.local");
        for (title, shown) in [
            (
                "xuz@XuzdeMacBook-Pro:~/Documents/Projects/GoProjects/go-dock",
                "go-dock",
            ),
            ("xuz@xuzdemacbook-pro: ~/Documents/src/", "src"),
            ("root@XuzdeMacBook-Pro.local:/var/log", "log"),
            ("xuz@XuzdeMacBook-Pro:~/My Projects/app one", "app one"),
            ("administrator@XuzdeMacBook-Pro.local:~", "~"),
            ("administrator@XuzdeMacBook-Pro.local:/", "/"),
            // A short title shows whole.
            ("xuz@XuzdeMacBook-Pro:~", "xuz@XuzdeMacBook-Pro:~"),
            ("xuz@XuzdeMacBook-Pro:~/src", "xuz@XuzdeMacBook-Pro:~/src"),
            // Another host, ssh'd to from here, keeps its name.
            (
                "root@web-01.example.com:/var/log/nginx",
                "root@web-01.example.com:/var/log/nginx",
            ),
            // Not a folder: what runs, or another kind of title.
            (
                "xuz@XuzdeMacBook-Pro: vim /etc/nginx/nginx.conf",
                "xuz@XuzdeMacBook-Pro: vim /etc/nginx/nginx.conf",
            ),
            ("claude", "claude"),
            ("ssh root@web-01", "ssh root@web-01"),
        ] {
            assert_eq!(short_title(title, here), shown, "{title}");
        }
        // With no name for this computer, nothing is taken for it.
        assert_eq!(
            short_title("xuz@XuzdeMacBook-Pro:~/Documents/src", None),
            "xuz@XuzdeMacBook-Pro:~/Documents/src"
        );
    }
}
