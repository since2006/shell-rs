//! What terminals tell the user while they look elsewhere: notifications
//! programs ask for, the bell, and lines a 关键字高亮 rule tells of. The
//! system's notification when the window is not in front, one in the window
//! when another tab is. And what a remote file open with a program here
//! needs the user for, which its SFTP tab tells in the window: the system's
//! notification too while the window is away, the user being in that
//! program.

use std::time::{Duration, Instant};

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::*;

use super::Workspace;
use crate::analytics::Counter;
use crate::app::CenterTab;
use crate::explorer::{CopyNotice, ExplorerId};
use crate::i18n::t;
use crate::settings::NotificationSettings;
use crate::shared::RenamableTab as _;
use crate::terminal::{LocalTerminalId, RemoteTerminalId, TerminalNotice};

/// How often one terminal may notify: a program at most every 2 seconds,
/// the bell and 关键字高亮 rules (all of them together) every 10. More in
/// between are dropped.
const PROGRAM_INTERVAL: Duration = Duration::from_secs(2);
const BELL_INTERVAL: Duration = Duration::from_secs(10);
const KEYWORD_INTERVAL: Duration = Duration::from_secs(10);

/// Where a notice goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Delivery {
    /// The system's notification center: the window is not in front.
    System,
    /// A notification in the window.
    InApp,
    None,
}

/// Where `notice` goes. A program asked to notify, so it does so even over
/// its own terminal; the bell rings for typing too (a Tab with nothing to
/// complete), and a keyword the user sees colored on screen, or typed
/// (`grep ERROR`), is no news, so these only tell of a terminal out of
/// sight. A rule that notifies is its own switch.
pub(super) fn delivery(
    notice: &TerminalNotice,
    settings: NotificationSettings,
    window_active: bool,
    in_sight: bool,
) -> Delivery {
    let (allowed, quiet_in_sight) = match notice {
        TerminalNotice::Program { .. } => (settings.programs, false),
        TerminalNotice::Bell { .. } => (settings.bell, true),
        TerminalNotice::Keyword { .. } => (true, true),
    };
    if !allowed {
        Delivery::None
    } else if !window_active {
        Delivery::System
    } else if in_sight && quiet_in_sight {
        Delivery::None
    } else {
        Delivery::InApp
    }
}

/// The title and body: the tab's name first, so a notification says which
/// terminal it is from, and a program cannot pass for another application.
pub(super) fn notice_text(tab: &str, notice: &TerminalNotice) -> (String, String) {
    match notice {
        TerminalNotice::Program {
            title: Some(title),
            body,
        } => (
            t!("workspace.notice.titled", tab = tab, title = title).to_string(),
            body.clone(),
        ),
        TerminalNotice::Program { title: None, body } => (tab.to_string(), body.clone()),
        TerminalNotice::Bell { line } => (
            t!("workspace.notice.bell", tab = tab).to_string(),
            line.clone(),
        ),
        TerminalNotice::Keyword { rule, line } => (
            t!("workspace.notice.titled", tab = tab, title = rule).to_string(),
            line.clone(),
        ),
    }
}

/// Whether a notice may go out now, the last of its kind having gone at
/// `last`.
pub(super) fn due(last: Option<Instant>, now: Instant, interval: Duration) -> bool {
    last.is_none_or(|last| now.saturating_duration_since(last) >= interval)
}

/// The system notification's tag: one terminal's newest replaces its last,
/// and a click on it says which terminal to show.
pub(super) fn notice_tag(tab: CenterTab) -> Option<String> {
    match tab {
        CenterTab::Terminal(id) => Some(format!("terminal:remote:{}", id.0)),
        CenterTab::LocalTerminal(id) => Some(format!("terminal:local:{}", id.0)),
        _ => None,
    }
}

/// The tag of what the copy of `path`, opened from the SFTP tab or 文件
/// `explorer`, needs: its newest replaces its last, and a click shows that
/// tab, or the terminal of 文件.
pub(super) fn copy_notice_tag(explorer: ExplorerId, path: &str) -> String {
    format!("sftp:{}:{path}", explorer.0)
}

pub(super) fn tab_of_tag(tag: &str) -> Option<CenterTab> {
    if let Some(rest) = tag.strip_prefix("sftp:") {
        let (id, _) = rest.split_once(':')?;
        return Some(CenterTab::Explorer(ExplorerId(id.parse().ok()?)));
    }
    let rest = tag.strip_prefix("terminal:")?;
    let (kind, id) = rest.split_once(':')?;
    let id = id.parse().ok()?;
    match kind {
        "remote" => Some(CenterTab::Terminal(RemoteTerminalId(id))),
        "local" => Some(CenterTab::LocalTerminal(LocalTerminalId(id))),
        _ => None,
    }
}

impl Workspace {
    /// A terminal has something to tell: say it where the user will see it.
    pub(super) fn on_terminal_notice(
        &mut self,
        tab: CenterTab,
        notice: &TerminalNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = self.settings().read(cx).settings().notifications;
        // In sight is on screen: the tab in front of its group, beside
        // another in a split as well.
        let in_sight = self.visible_center_tabs(cx).contains(&tab);
        let delivery = delivery(notice, settings, window.is_window_active(), in_sight);
        let (Some(tag), Some(tab_title)) = (notice_tag(tab), self.notice_tab_title(tab, cx)) else {
            return;
        };
        if delivery == Delivery::None {
            return;
        }
        let (kind, interval) = match notice {
            TerminalNotice::Program { .. } => ("program", PROGRAM_INTERVAL),
            TerminalNotice::Bell { .. } => ("bell", BELL_INTERVAL),
            TerminalNotice::Keyword { .. } => ("keyword", KEYWORD_INTERVAL),
        };
        let key = format!("{tag}:{kind}");
        // The executor's clock, which tests can move on.
        let now = cx.background_executor().now();
        if !due(self.notice_times.get(&key).copied(), now, interval) {
            return;
        }
        self.notice_times.insert(key, now);
        self.count(match notice {
            TerminalNotice::Program { .. } => Counter::NoticeProgram,
            TerminalNotice::Bell { .. } => Counter::NoticeBell,
            TerminalNotice::Keyword { .. } => Counter::NoticeKeyword,
        });
        let (title, body) = notice_text(&tab_title, notice);
        match delivery {
            Delivery::System => cx.show_system_notification(SystemNotification {
                tag: tag.into(),
                title: title.into(),
                body: body.into(),
                actions: Vec::new(),
            }),
            Delivery::InApp => {
                let workspace = cx.weak_entity();
                let notification = Notification::new()
                    .id1::<TerminalNoticeTag>(SharedString::from(tag))
                    .title(title)
                    .message(body)
                    .on_click(move |_, window, cx| {
                        _ = workspace.update(cx, |workspace, cx| {
                            workspace.show_notice_tab(tab, window, cx)
                        });
                    });
                window.push_notification(notification, cx);
            }
            Delivery::None => {}
        }
    }

    /// A remote file open with a program here needs the user. Its SFTP tab
    /// or 文件 has told them in the window; while the window is away, the
    /// system's notification tells them where they are: the SFTP tab, or
    /// the terminal of 文件.
    pub(super) fn on_copy_notice(
        &mut self,
        explorer: ExplorerId,
        notice: &CopyNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.is_window_active() {
            return;
        }
        let tab = match self.sidebar_terminal(explorer) {
            Some(terminal) => self
                .terminals
                .get(&terminal)
                .map(|panel| panel.read(cx).tab_title(cx)),
            None => self
                .explorers
                .get(&explorer)
                .map(|panel| panel.read(cx).tab_title(cx)),
        };
        let Some(tab) = tab else {
            return;
        };
        cx.show_system_notification(SystemNotification {
            tag: copy_notice_tag(explorer, &notice.path).into(),
            title: t!(
                "workspace.notice.titled",
                tab = tab,
                title = notice.title.as_str()
            ),
            body: notice.body.clone().into(),
            actions: Vec::new(),
        });
    }

    /// A system notification was clicked: bring the window forward on the
    /// tab it came from (a terminal, an SFTP tab), if that is still open.
    pub(super) fn on_notice_clicked(
        &mut self,
        tag: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        crate::app::bring_forward(window, cx);
        if let Some(tab) = tab_of_tag(tag) {
            self.show_notice_tab(tab, window, cx);
        }
    }

    fn show_notice_tab(&self, tab: CenterTab, window: &mut Window, cx: &mut Context<Self>) {
        // A terminal's 文件 is shown with its terminal.
        let tab = match tab {
            CenterTab::Explorer(id) => self.sidebar_terminal(id).map_or(tab, CenterTab::Terminal),
            tab => tab,
        };
        let target = match tab {
            CenterTab::Explorer(id) => self
                .explorers
                .get(&id)
                .map(|panel| (panel.read(cx).tab_group(), panel.entity_id())),
            CenterTab::Terminal(id) => self
                .terminals
                .get(&id)
                .map(|panel| (panel.read(cx).tab_group(), panel.entity_id())),
            CenterTab::LocalTerminal(id) => self
                .local_terminals
                .get(&id)
                .map(|panel| (panel.read(cx).tab_group(), panel.entity_id())),
            _ => None,
        };
        if let Some((group, panel)) = target {
            self.activate_tab(group, panel, window, cx);
        }
    }

    fn notice_tab_title(&self, tab: CenterTab, cx: &App) -> Option<String> {
        match tab {
            CenterTab::Terminal(id) => Some(self.terminals.get(&id)?.read(cx).tab_title(cx).into()),
            CenterTab::LocalTerminal(id) => Some(
                self.local_terminals
                    .get(&id)?
                    .read(cx)
                    .default_title()
                    .to_string(),
            ),
            _ => None,
        }
    }
}

/// The in-window notifications of terminals, one a terminal at a time.
struct TerminalNoticeTag;

#[cfg(test)]
mod tests {
    use super::{
        BELL_INTERVAL, CenterTab, Delivery, Duration, ExplorerId, Instant, LocalTerminalId,
        NotificationSettings, RemoteTerminalId, TerminalNotice, copy_notice_tag, delivery, due,
        notice_tag, notice_text, tab_of_tag,
    };

    fn program(title: Option<&str>) -> TerminalNotice {
        TerminalNotice::Program {
            title: title.map(str::to_string),
            body: "完成".into(),
        }
    }

    fn bell() -> TerminalNotice {
        TerminalNotice::Bell {
            line: "y/N?".into(),
        }
    }

    fn keyword() -> TerminalNotice {
        TerminalNotice::keyword("错误", "12:00 ERROR boom")
    }

    #[test]
    fn the_system_tells_of_a_window_away_and_the_window_of_another_tab() {
        let on = NotificationSettings::default();
        for notice in [program(None), bell(), keyword()] {
            assert_eq!(delivery(&notice, on, false, true), Delivery::System);
            assert_eq!(delivery(&notice, on, true, false), Delivery::InApp);
        }
        // In sight, a program still notifies; the bell and a keyword do not.
        assert_eq!(delivery(&program(None), on, true, true), Delivery::InApp);
        assert_eq!(delivery(&bell(), on, true, true), Delivery::None);
        assert_eq!(delivery(&keyword(), on, true, true), Delivery::None);
        let off = NotificationSettings {
            programs: false,
            bell: false,
        };
        assert_eq!(delivery(&program(None), off, false, false), Delivery::None);
        assert_eq!(delivery(&bell(), off, false, false), Delivery::None);
        // A rule's own switch says whether it notifies.
        assert_eq!(delivery(&keyword(), off, false, false), Delivery::System);
    }

    #[test]
    fn a_notice_is_titled_with_its_tab() {
        assert_eq!(
            notice_text("web-01", &program(Some("构建"))),
            ("web-01：构建".to_string(), "完成".to_string())
        );
        assert_eq!(
            notice_text("web-01", &program(None)),
            ("web-01".to_string(), "完成".to_string())
        );
        assert_eq!(
            notice_text("本地终端 1", &bell()),
            ("本地终端 1：响铃".to_string(), "y/N?".to_string())
        );
        assert_eq!(
            notice_text("web-01", &keyword()),
            ("web-01：错误".to_string(), "12:00 ERROR boom".to_string())
        );
    }

    #[test]
    fn notices_are_spaced_out() {
        let start = Instant::now();
        assert!(due(None, start, BELL_INTERVAL));
        assert!(!due(
            Some(start),
            start + Duration::from_secs(9),
            BELL_INTERVAL
        ));
        assert!(due(
            Some(start),
            start + Duration::from_secs(10),
            BELL_INTERVAL
        ));
    }

    #[test]
    fn a_tag_names_its_terminal() {
        for tab in [
            CenterTab::Terminal(RemoteTerminalId(3)),
            CenterTab::LocalTerminal(LocalTerminalId(12)),
        ] {
            assert_eq!(tab_of_tag(&notice_tag(tab).unwrap()), Some(tab));
        }
        assert_eq!(notice_tag(CenterTab::Settings), None);
        assert_eq!(tab_of_tag("terminal:local:x"), None);
        assert_eq!(tab_of_tag("other:local:1"), None);
    }

    #[test]
    fn a_copys_tag_names_its_sftp_tab_and_file() {
        // A path may hold colons; the file tells its notices apart.
        let tag = copy_notice_tag(ExplorerId(4), "/srv/a:b/nginx.conf");
        assert_eq!(tag, "sftp:4:/srv/a:b/nginx.conf");
        assert_ne!(tag, copy_notice_tag(ExplorerId(4), "/srv/other.conf"));
        assert_eq!(tab_of_tag(&tag), Some(CenterTab::Explorer(ExplorerId(4))));
        assert_eq!(tab_of_tag("sftp:x:/srv/a"), None);
    }
}
