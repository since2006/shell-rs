//! What happened on the way to a host, as it happens: the server's
//! authentication banner, which a tab shows (issue #212), and the steps of
//! the login for its connection log.
//!
//! Typed, like everything the core says: the app words each entry. A
//! connection tells them through [`crate::SshPrompts::logging`]; one with
//! nobody to tell (a test of the login, a port forward) says nothing.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use crate::ProxyKind;

/// Something that happened on the way to a host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub at: SystemTime,
    /// The jump host it happened at, by name; `None` at the host itself.
    pub jump_host: Option<String>,
    pub event: LogEvent,
}

/// One step, as `ssh -v` would tell it. Never a secret: not a password,
/// an answer typed or a key's contents; what the server says (its banner,
/// its questions) made safe to show, see [`safe_banner`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogEvent {
    /// Connecting over the network to `host:port`.
    Connecting { host: String, port: u16 },
    /// Connecting to `host:port` through the proxy at `proxy_host:proxy_port`.
    ConnectingThroughProxy {
        kind: ProxyKind,
        proxy_host: String,
        proxy_port: u16,
        host: String,
        port: u16,
    },
    /// Starting the proxy command, as it runs.
    StartingProxyCommand { command: String },
    /// Asking the jump host to open the way on to `host:port`.
    OpeningThroughJumpHost { host: String, port: u16 },
    /// The way to the server is open: to `address` when it is a socket of
    /// this computer's.
    Connected { address: Option<String> },
    /// The server's identification line, `SSH-2.0-OpenSSH_9.6` and the like.
    ServerVersion(String),
    /// The algorithms agreed on. No MAC with a cipher that authenticates
    /// itself (`chacha20-poly1305`, AES-GCM).
    Algorithms {
        kex: String,
        host_key: String,
        cipher: String,
        mac: Option<String>,
    },
    /// The server's key, and whether it was the one trusted before.
    HostKey {
        algorithm: String,
        fingerprint: String,
        trust: HostKeyTrust,
    },
    /// The server's authentication banner (`SSH_MSG_USERAUTH_BANNER`): a
    /// notice before the login, or what it waits for, such as Tailscale's
    /// sign-in link. Lines end in `\n`.
    Banner(String),
    /// Logging in as `user`, to a server that takes `methods`
    /// (`publickey`, `password`, `keyboard-interactive`).
    AuthMethods { user: String, methods: Vec<String> },
    /// Trying one way in.
    Trying(AuthAttempt),
    /// A keyboard-interactive exchange: what the server says and asks.
    KeyboardQuestions {
        instructions: String,
        prompts: Vec<String>,
    },
    /// The server's answer to the way tried last, when it is not in.
    Answer(AuthAnswer),
    /// Logged in.
    LoggedIn,
    /// The server forwards X11 from the shell to `display`, this computer's
    /// X server (`DISPLAY`).
    X11Forwarding { display: String },
    /// The server would not forward X11 (`X11Forwarding no`, no `xauth`),
    /// or did not answer: the shell runs without.
    X11Refused,
    /// X11 is to be forwarded, but this computer names no X server
    /// (`DISPLAY`): nothing was asked.
    X11NoDisplay,
    /// A program on the server, connected from `from`, opens a window.
    X11Channel { from: String },
    /// This computer's X server at `display` could not be reached, as
    /// `error` says: the program's window is refused.
    X11DisplayUnreachable { display: String, error: String },
    /// A program came with another cookie than the one the server was
    /// given, and was refused.
    X11WrongCookie,
}

/// How the server's key compares with the ones trusted before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKeyTrust {
    /// It is one of them.
    Known,
    /// None was trusted; the user trusted this one, now saved.
    Trusted,
    /// Another was; the user took this one in its place.
    Replaced,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthAttempt {
    /// A key of the SSH agent, by its comment or else its fingerprint.
    AgentKey {
        key: String,
    },
    /// A private key file.
    KeyFile {
        path: PathBuf,
    },
    /// A password: the one saved, or else one typed.
    Password {
        saved: bool,
    },
    KeyboardInteractive,
}

/// The server's answer to a way in that did not let the user in: a way
/// that did is told by [`LogEvent::LoggedIn`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthAnswer {
    /// Accepted, but the server wants another way too: `methods`.
    Partial { methods: Vec<String> },
    /// Refused; what the server still takes.
    Rejected { methods: Vec<String> },
}

/// Where a connection tells its [`LogEntry`]s, on whichever thread it runs.
pub type LogSink = Arc<dyn Fn(LogEntry) + Send + Sync>;

/// `banner` without anything a terminal would act on, as OpenSSH shows it:
/// a server can say anything there, before anyone has logged in. Escape
/// sequences go whole, so a coloured banner reads as its plain text; other
/// control characters go, but tabs and line ends, which become `\n`. Blank
/// lines at either end go too. Empty when nothing is left to show.
pub fn safe_banner(banner: &str) -> String {
    let mut text = String::with_capacity(banner.len());
    let mut chars = banner.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            '\n' | '\t' => text.push(char),
            // A line end, by itself or before `\n`.
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    text.push('\n');
                }
            }
            '\u{1b}' => skip_escape(&mut chars),
            // A C1 control sequence introducer means what `ESC [` does.
            '\u{9b}' => skip_until_final(&mut chars),
            '\u{9d}' => skip_string(&mut chars),
            char if char.is_control() => {}
            char => text.push(char),
        }
    }
    let text = text.trim_end();
    let start = text
        .char_indices()
        .take_while(|(_, char)| char.is_whitespace())
        .filter(|(_, char)| *char == '\n')
        .last()
        .map_or(0, |(ix, _)| ix + 1);
    text[start..].to_string()
}

/// Skip the rest of an escape sequence, its `ESC` already taken.
fn skip_escape(chars: &mut std::iter::Peekable<std::str::Chars>) {
    match chars.next() {
        Some('[') => skip_until_final(chars),
        // OSC, DCS, APC, PM and SOS: a string, to its terminator.
        Some(']' | 'P' | '_' | '^' | 'X') => skip_string(chars),
        // A character set: `ESC ( B` and the like take one more.
        Some('(' | ')' | '*' | '+' | '#' | '%') => {
            chars.next();
        }
        _ => {}
    }
}

/// Skip a control sequence's parameters and its final character.
fn skip_until_final(chars: &mut std::iter::Peekable<std::str::Chars>) {
    for char in chars.by_ref() {
        if ('\u{40}'..='\u{7e}').contains(&char) {
            break;
        }
    }
}

/// Skip a control string: to `BEL`, `ESC \` or `ST`.
fn skip_string(chars: &mut std::iter::Peekable<std::str::Chars>) {
    while let Some(char) = chars.next() {
        match char {
            '\u{7}' | '\u{9c}' => break,
            '\u{1b}' => {
                if chars.peek() == Some(&'\\') {
                    chars.next();
                }
                break;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::safe_banner;

    #[test]
    fn a_plain_banner_is_kept_as_it_is() {
        let banner = "# Tailscale SSH requires an additional check.\n\
                      # To authenticate, visit: https://login.tailscale.com/a/la01d736289d2a\n";
        assert_eq!(
            safe_banner(banner),
            "# Tailscale SSH requires an additional check.\n\
             # To authenticate, visit: https://login.tailscale.com/a/la01d736289d2a"
        );
    }

    #[test]
    fn line_ends_become_newlines_and_blank_ends_go() {
        assert_eq!(
            safe_banner("\r\n\r\n  Hello\r\n\tWorld\rAgain\r\n\r\n"),
            "  Hello\n\tWorld\nAgain"
        );
        assert_eq!(safe_banner("\r\n \n"), "");
    }

    #[test]
    fn escape_sequences_go_whole() {
        // Colours, a title, a cursor move, a character set, C1 controls.
        let banner = "\u{1b}[1;31mWarning\u{1b}[0m: \u{1b}]0;owned\u{7}authorized \
                      \u{1b}]8;;http://evil\u{1b}\\users\u{1b}(B only\u{1b}[2J\u{9b}5A\u{7}\u{8}\u{0}.";
        assert_eq!(safe_banner(banner), "Warning: authorized users only.");
    }

    #[test]
    fn other_text_stays() {
        assert_eq!(safe_banner("授权用户专用 — ✓"), "授权用户专用 — ✓");
    }
}
