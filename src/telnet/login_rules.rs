//! 登录后执行的命令 of a Telnet host (issue #188): its rules, in order, as
//! SecureCRT's and Xshell's expect and send. A rule waits for its text to
//! show in what the device prints (any case), or with none for the output
//! to pause, then types its line and Enter. They start once 自动登录 is
//! done, or the connection is up without it. Pure, so the timing is tested
//! here; the transport reads the hidden ones from the keychain first.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::auto_login::line_of;
use super::text::Unescape;

/// How long the output has to pause before a rule without a text types,
/// as an SSH host's login commands wait.
const QUIET: Duration = Duration::from_millis(500);

/// How long a rule without a text waits at most: for a device that prints
/// nothing, or output that never pauses.
const LONGEST_QUIET: Duration = Duration::from_secs(3);

/// Once the text shows, how long the output has to pause before the rule
/// types: the prompt is the last thing printed while the device waits.
const SETTLE: Duration = Duration::from_millis(100);

/// Once the text shows, how long the rule waits at most.
const LONGEST_SETTLE: Duration = Duration::from_secs(1);

/// How long a rule waits for its text before the rest are given up: one
/// that never shows (a typo, a login that failed) is not left to type into
/// whatever comes much later.
pub(super) const PATIENCE: Duration = Duration::from_secs(30);

/// How much of what was printed since the rule before is kept to match.
const SEEN_LIMIT: usize = 4096;

pub(super) struct Rule {
    /// As written, for saying what was not shown.
    expect: String,
    /// What to type before Enter; `None` for a hidden rule whose secret is
    /// not saved.
    send: Option<Zeroizing<String>>,
}

impl Rule {
    pub fn new(expect: &str, send: Option<Zeroizing<String>>) -> Self {
        Self {
            expect: expect.to_owned(),
            send,
        }
    }
}

/// What the rules do next.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Type this: the line and Enter.
    Type(Zeroizing<Vec<u8>>),
    /// Stop: the rest are not typed.
    GaveUp(GiveUp),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum GiveUp {
    /// The text did not show within [`PATIENCE`].
    NotShown(String),
    /// The rule (counted from 1) hides what it types, and nothing is saved.
    NoPassword(usize),
}

pub(super) struct LoginRules {
    rules: VecDeque<Rule>,
    /// The current rule's number, from 1.
    number: usize,
    /// When the current rule began; `None` until the rules start.
    since: Option<Instant>,
    /// When output last came since then.
    output: Option<Instant>,
    /// When the current rule's text showed.
    shown: Option<Instant>,
    /// What was printed since the rule began, without escape sequences.
    seen: Vec<u8>,
    unescape: Unescape,
}

impl LoginRules {
    pub fn new(rules: Vec<Rule>) -> Self {
        Self {
            rules: rules.into(),
            number: 1,
            since: None,
            output: None,
            shown: None,
            seen: Vec::new(),
            unescape: Unescape::default(),
        }
    }

    /// 自动登录 is done, or there is none: the first rule waits from now.
    /// Once only.
    pub fn start(&mut self, now: Instant) {
        if self.since.is_none() {
            self.since = Some(now);
        }
    }

    /// Whether every rule is typed or given up.
    pub fn is_done(&self) -> bool {
        self.rules.is_empty()
    }

    /// What the device printed.
    pub fn output(&mut self, data: &[u8], now: Instant) {
        if self.since.is_none() {
            return;
        }
        self.output = Some(now);
        for &byte in data {
            if let Some(byte) = self.unescape.text(byte) {
                self.seen.push(byte);
            }
        }
        if self.seen.len() > SEEN_LIMIT {
            self.seen.drain(..self.seen.len() - SEEN_LIMIT);
        }
        if self.shown.is_none()
            && let Some(rule) = self.rules.front()
            && !rule.expect.is_empty()
            && String::from_utf8_lossy(&self.seen)
                .to_lowercase()
                .contains(&rule.expect.to_lowercase())
        {
            self.shown = Some(now);
        }
    }

    /// When the current rule is next due to be looked at; `None` before
    /// the rules start and once they are done.
    pub fn deadline(&self) -> Option<Instant> {
        let since = self.since?;
        let rule = self.rules.front()?;
        Some(if rule.expect.is_empty() {
            match self.output {
                Some(output) => (output + QUIET).min(since + LONGEST_QUIET),
                None => since + LONGEST_QUIET,
            }
        } else if let Some(shown) = self.shown {
            let output = self.output.unwrap_or(shown);
            (output + SETTLE).min(shown + LONGEST_SETTLE)
        } else {
            since + PATIENCE
        })
    }

    /// What to do by `now`, once the current rule is due.
    pub fn poll(&mut self, now: Instant) -> Option<Step> {
        if self.deadline()? > now {
            return None;
        }
        let rule = self.rules.pop_front()?;
        if !rule.expect.is_empty() && self.shown.is_none() {
            self.rules.clear();
            return Some(Step::GaveUp(GiveUp::NotShown(rule.expect)));
        }
        let Some(send) = rule.send else {
            self.rules.clear();
            return Some(Step::GaveUp(GiveUp::NoPassword(self.number)));
        };
        self.number += 1;
        self.since = Some(now);
        self.output = None;
        self.shown = None;
        self.seen.clear();
        Some(Step::Type(line_of(send.as_bytes())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(expect: &str, send: &str) -> Rule {
        Rule::new(expect, Some(Zeroizing::new(send.to_owned())))
    }

    fn typed(step: Option<Step>) -> Option<String> {
        match step {
            Some(Step::Type(line)) => Some(String::from_utf8(line.to_vec()).unwrap()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_rule_waits_for_its_text_then_for_the_prompt_to_settle() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut rules = LoginRules::new(vec![
            rule("<H3C>", "super"),
            rule("password:", ""),
            rule("", "screen-length disable"),
        ]);
        // Nothing until they start; what came before does not count.
        rules.output(b"<H3C>", at(0));
        assert_eq!(rules.deadline(), None);
        rules.start(at(10));
        assert_eq!(rules.deadline(), Some(at(10) + PATIENCE));
        assert_eq!(rules.poll(at(20)), None);

        // The text, coloured and split across reads, of any case.
        rules.output(b"Info: welcome\r\n\x1b[1m<h3", at(100));
        rules.output(b"c>\x1b[0m", at(150));
        assert_eq!(rules.deadline(), Some(at(250)));
        assert_eq!(rules.poll(at(200)), None);
        assert_eq!(typed(rules.poll(at(250))).as_deref(), Some("super\r"));

        // The next looks only at what comes after.
        assert_eq!(rules.deadline(), Some(at(250) + PATIENCE));
        rules.output(b"super\r\n Password:", at(300));
        assert_eq!(typed(rules.poll(at(400))).as_deref(), Some("\r"));

        // Without a text, once the output pauses.
        rules.output(b"\r\nUser privilege level is 3\r\n<H3C>", at(500));
        assert_eq!(rules.poll(at(900)), None);
        assert_eq!(
            typed(rules.poll(at(1000))).as_deref(),
            Some("screen-length disable\r")
        );
        assert!(rules.is_done());
        assert_eq!(rules.deadline(), None);
    }

    #[test]
    fn output_that_never_settles_is_typed_into_at_last() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut rules = LoginRules::new(vec![rule("#", "terminal length 0"), rule("", "show ver")]);
        rules.start(at(0));
        rules.output(b"Router#", at(100));
        for ms in (150..1100).step_by(50) {
            rules.output(b".", at(ms));
            assert_eq!(rules.poll(at(ms)), None);
        }
        assert_eq!(
            typed(rules.poll(at(1100))).as_deref(),
            Some("terminal length 0\r")
        );
        // Nothing printed: the next waits its longest.
        assert_eq!(rules.deadline(), Some(at(1100) + LONGEST_QUIET));
    }

    #[test]
    fn a_text_that_never_shows_gives_the_rest_up() {
        let start = Instant::now();
        let mut rules = LoginRules::new(vec![rule("Switch>", "enable"), rule("", "show run")]);
        rules.start(start);
        rules.output(b"Login incorrect\r\nlogin: ", start);
        assert_eq!(
            rules.poll(start + PATIENCE - Duration::from_millis(1)),
            None
        );
        assert_eq!(
            rules.poll(start + PATIENCE),
            Some(Step::GaveUp(GiveUp::NotShown("Switch>".into())))
        );
        assert!(rules.is_done());
    }

    #[test]
    fn a_hidden_rule_with_nothing_saved_gives_up_when_due() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut rules = LoginRules::new(vec![
            rule(">", "enable"),
            Rule::new("Password:", None),
            rule("#", "show run"),
        ]);
        rules.start(at(0));
        rules.output(b"Switch>", at(0));
        assert_eq!(typed(rules.poll(at(100))).as_deref(), Some("enable\r"));
        rules.output(b"enable\r\nPassword: ", at(150));
        assert_eq!(
            rules.poll(at(250)),
            Some(Step::GaveUp(GiveUp::NoPassword(2)))
        );
        assert!(rules.is_done());
    }
}
