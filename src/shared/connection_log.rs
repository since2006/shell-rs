//! A tab's connection log (issue #212): what happened on the way to its
//! host each time it connected, as `ssh -v` tells it, to read and copy when
//! a connection does not come up. Kept in memory with the tab, never a
//! secret (see [`crate::ssh::LogEvent`]).

use std::collections::VecDeque;
use std::time::SystemTime;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, WindowExt as _,
    button::Button,
    dialog::{DialogClose, DialogFooter},
    v_flex,
};
use gpui_kit::*;

use super::text_block;
use crate::i18n::t;
use crate::ssh::{LogEntry, describe_log_entry};

/// How many lines a tab keeps: the oldest go first.
const LIMIT: usize = 2000;

/// How wide the dialog is: a timestamp and an algorithm line.
const DIALOG_WIDTH: f32 = 52.;

/// What one tab's connections told, oldest first.
#[derive(Default)]
pub struct ConnectionLog {
    lines: VecDeque<LogLine>,
}

#[derive(Clone, Debug)]
struct LogLine {
    at: SystemTime,
    kind: LogLineKind,
}

/// One thing that happened, worded when shown.
#[derive(Clone, Debug)]
pub enum LogLineKind {
    /// A connection starts: the tab's first, or `again` after it.
    Connecting { again: bool },
    /// A step on the way, as the SSH layer tells it.
    Step(LogEntry),
    /// The terminal's shell is up.
    ShellOpened,
    /// SFTP is up.
    SftpReady,
    /// The connection did not come up, and why, in words.
    Failed(String),
    /// The connection went away, and why, in words.
    Lost(String),
    /// The shell ended.
    Exited { code: u32, signal: Option<String> },
    /// The user ended it, in the words the tab said it in.
    Stopped(String),
}

impl ConnectionLog {
    pub fn push(&mut self, kind: LogLineKind) {
        let at = match &kind {
            LogLineKind::Step(entry) => entry.at,
            _ => SystemTime::now(),
        };
        if self.lines.len() == LIMIT {
            self.lines.pop_front();
        }
        self.lines.push_back(LogLine { at, kind });
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The log as text: a line each, its time first, in the interface
    /// language. A connection after the first starts after a blank line.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for line in &self.lines {
            if matches!(line.kind, LogLineKind::Connecting { again: true }) && !text.is_empty() {
                text.push('\n');
            }
            let time = chrono::DateTime::<chrono::Local>::from(line.at).format("%H:%M:%S%.3f");
            text.push_str(&format!("{time}  {}\n", line.kind.words()));
        }
        text.pop();
        text
    }
}

impl LogLineKind {
    fn words(&self) -> String {
        match self {
            Self::Connecting { again: false } => t!("shared.connection_log.connecting"),
            Self::Connecting { again: true } => t!("shared.connection_log.reconnecting"),
            // What the server said is on lines of its own: they line up
            // under the time.
            Self::Step(entry) => {
                return describe_log_entry(entry).replace('\n', "\n              ");
            }
            Self::ShellOpened => t!("shared.connection_log.shell_opened"),
            Self::SftpReady => t!("shared.connection_log.sftp_ready"),
            Self::Failed(error) => t!("shared.connection_log.failed", error = error),
            Self::Lost(reason) => t!("shared.connection_log.lost", reason = reason),
            Self::Exited { code, signal: None } => {
                t!("shared.connection_log.exited", code = code)
            }
            Self::Exited {
                code,
                signal: Some(signal),
            } => t!(
                "shared.connection_log.exited_signal",
                code = code,
                signal = signal
            ),
            Self::Stopped(message) => return message.clone(),
        }
        .to_string()
    }
}

/// Open `log` in a dialog titled after the tab, `name`, that follows it
/// as more is told: a connection still trying shows each step as it comes.
pub fn open_connection_log(
    log: Entity<ConnectionLog>,
    name: SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| ConnectionLogView::new(log, cx));
    window.open_dialog(cx, move |dialog, window, cx| {
        let text: SharedString = view.read(cx).log.read(cx).text().into();
        let footer = DialogFooter::new()
            .child(
                Button::new("connection-log-copy")
                    .outline()
                    .label(t!("shared.connection_log.copy"))
                    .disabled(text.is_empty())
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                        window.push_notification(t!("shared.connection_log.copied"), cx);
                    }),
            )
            .child(DialogClose::new().trigger(|button| button.label(t!("common.close"))));
        dialog
            .title(t!("shared.connection_log.title", name = name.clone()))
            // Dialog geometry is an API boundary that takes `Pixels`; the
            // width follows the interface zoom through the rem.
            .w(rems(DIALOG_WIDTH).to_pixels(window.rem_size()))
            .max_h(window.viewport_size().height * 0.9)
            .overlay_closable(false)
            .child(view.clone())
            .footer(footer)
    });
}

/// The dialog's body: the log, and what it keeps.
struct ConnectionLogView {
    log: Entity<ConnectionLog>,
    _changes: Subscription,
}

impl ConnectionLogView {
    fn new(log: Entity<ConnectionLog>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&log, |_, _, cx| cx.notify());
        Self {
            log,
            _changes: changes,
        }
    }
}

impl Render for ConnectionLogView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.read(cx);
        let body = if log.is_empty() {
            div()
                .id("connection-log-empty")
                .test_support()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(t!("shared.connection_log.empty"))
                .into_any_element()
        } else {
            text_block("connection-log".into(), log.text().into(), cx)
                .min_h_0()
                .flex_1()
                .overflow_y_scroll()
                .whitespace_nowrap()
                .overflow_x_scroll()
                .into_any_element()
        };
        v_flex().gap_2().min_h_0().child(body).child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(t!("shared.connection_log.kept")),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::{ConnectionLog, LIMIT, LogLineKind};
    use crate::ssh::{LogEntry, LogEvent};

    #[test]
    fn the_log_reads_a_line_a_step_and_keeps_the_latest() {
        crate::i18n::isolate_thread();
        crate::i18n::set_locale("zh-CN");
        let mut log = ConnectionLog::default();
        let step = |event| {
            LogLineKind::Step(LogEntry {
                at: SystemTime::now(),
                jump_host: None,
                event,
            })
        };
        log.push(LogLineKind::Connecting { again: false });
        log.push(step(LogEvent::Banner("a\nb".into())));
        log.push(LogLineKind::Failed("连接超时".into()));
        log.push(LogLineKind::Connecting { again: true });
        log.push(step(LogEvent::LoggedIn));
        let text = log.text();
        let lines: Vec<&str> = text
            .lines()
            .map(|line| line.get(14..).unwrap_or(line))
            .collect();
        assert_eq!(
            lines,
            [
                "开始连接",
                "服务器的横幅消息：",
                "    a",
                "    b",
                "连接失败：连接超时",
                "",
                "重新连接",
                "登录成功"
            ],
            "{text}"
        );
        // Each line starts with its time.
        let time = &text[..14];
        assert!(
            time.chars().enumerate().all(|(ix, char)| match ix {
                2 | 5 => char == ':',
                8 => char == '.',
                12 | 13 => char == ' ',
                _ => char.is_ascii_digit(),
            }),
            "{time}"
        );
        for _ in 0..LIMIT {
            log.push(LogLineKind::ShellOpened);
        }
        assert_eq!(log.lines.len(), LIMIT);
        assert!(!log.text().contains("开始连接"));
    }
}
