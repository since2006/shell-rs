//! The words of 历史命令's list: a command's history in a line. What a host's
//! history holds is read and parsed in the monitor core
//! (`shellrs_monitor::history`).

pub use shellrs_monitor::history::Entry;

use crate::i18n::{t, tn};

/// The command on one line: a command of several lines shows its line
/// breaks as 「↵」.
pub fn one_line(entry: &Entry) -> String {
    crate::shared::one_line(&entry.command)
}

/// 「3 分钟前 · 执行 5 次」, or without a time 「执行 5 次」.
pub fn summary(entry: &Entry, now: i64) -> String {
    let runs = tn!("history.entry.runs", entry.runs);
    match entry.last_run {
        Some(at) => format!("{} · {runs}", format_when(at, now)),
        None => runs.into(),
    }
}

/// How long ago `at` was, at `now`: 「刚刚」, 「5 分钟前」, 「3 小时前」,
/// 「2 天前」, and further back the day, 「2026-08-15」.
pub fn format_when(at: i64, now: i64) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    const MONTH: i64 = 30 * DAY;
    // A host whose clock runs ahead says its commands ran in the future.
    let ago = now - at;
    match ago {
        ..MINUTE => t!("history.when.just_now").into(),
        MINUTE..HOUR => tn!("history.when.minutes", ago / MINUTE).into(),
        HOUR..DAY => tn!("history.when.hours", ago / HOUR).into(),
        DAY..=MONTH => tn!("history.when.days", ago / DAY).into(),
        _ => chrono::DateTime::from_timestamp(at, 0)
            .map(|time| {
                time.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d")
                    .to_string()
            })
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_reads_as_how_long_ago_it_was() {
        let now = 1_727_846_400;
        assert_eq!(format_when(now - 20, now), "刚刚");
        assert_eq!(format_when(now + 300, now), "刚刚");
        assert_eq!(format_when(now - 5 * 60, now), "5 分钟前");
        assert_eq!(format_when(now - 3 * 3600 - 59, now), "3 小时前");
        assert_eq!(format_when(now - 2 * 86_400, now), "2 天前");
        assert_eq!(format_when(now - 30 * 86_400, now), "30 天前");
        let long_ago = format_when(now - 60 * 86_400, now);
        assert!(long_ago.starts_with("2024-08-0"), "{long_ago}");
    }

    #[test]
    fn english_says_how_long_ago_and_how_often() {
        crate::i18n::isolate_thread();
        crate::i18n::set_locale("en");
        let now = 1_727_846_400;
        assert_eq!(format_when(now - 20, now), "Just now");
        assert_eq!(format_when(now - 60, now), "1 minute ago");
        assert_eq!(format_when(now - 5 * 60, now), "5 minutes ago");
        assert_eq!(format_when(now - 3600, now), "1 hour ago");
        assert_eq!(format_when(now - 2 * 86_400, now), "2 days ago");
        let entry = Entry {
            command: "ls".into(),
            last_run: Some(now - 86_400),
            runs: 1,
        };
        assert_eq!(summary(&entry, now), "1 day ago · Ran once");
        let again = Entry {
            last_run: None,
            runs: 4,
            ..entry
        };
        assert_eq!(summary(&again, now), "Ran 4 times");
    }

    #[test]
    fn a_command_of_several_lines_shows_on_one() {
        let entry = Entry {
            command: "for f in *\ndo echo $f\ndone".into(),
            last_run: Some(100),
            runs: 2,
        };
        assert_eq!(one_line(&entry), "for f in * ↵ do echo $f ↵ done");
        assert_eq!(summary(&entry, 100 + 120), "2 分钟前 · 执行 2 次");
        let untimed = Entry {
            last_run: None,
            ..entry
        };
        assert_eq!(summary(&untimed, 0), "执行 2 次");
    }
}
