//! The connection log's entries in the user's words (issue #212), worded
//! when shown, so a language switch shows at once. What the server said
//! (its banner, its questions) stays as it came.

use super::{AuthAnswer, AuthAttempt, HostKeyTrust, LogEntry, LogEvent, ProxyKind};
use crate::i18n::t;

/// `entry` in words: which jump host it happened at, if one, then what
/// happened. Lines after the first, what the server said, are its own.
pub fn describe_log_entry(entry: &LogEntry) -> String {
    let text = describe_log_event(&entry.event);
    match &entry.jump_host {
        Some(name) => t!("ssh.log.at_jump_host", name = name, text = text).to_string(),
        None => text,
    }
}

fn describe_log_event(event: &LogEvent) -> String {
    match event {
        LogEvent::Connecting { host, port } => {
            t!("ssh.log.connecting", address = address(host, *port))
        }
        LogEvent::ConnectingThroughProxy {
            kind,
            proxy_host,
            proxy_port,
            host,
            port,
        } => t!(
            "ssh.log.connecting_through_proxy",
            address = address(host, *port),
            kind = match kind {
                ProxyKind::Http => "HTTP",
                ProxyKind::Socks5 => "SOCKS5",
            },
            proxy = address(proxy_host, *proxy_port)
        ),
        LogEvent::StartingProxyCommand { command } => {
            t!("ssh.log.starting_proxy_command", command = command)
        }
        LogEvent::OpeningThroughJumpHost { host, port } => {
            t!(
                "ssh.log.opening_through_jump_host",
                address = address(host, *port)
            )
        }
        LogEvent::Connected {
            address: Some(address),
        } => t!("ssh.log.connected_to", address = address),
        LogEvent::Connected { address: None } => t!("ssh.log.connected"),
        LogEvent::ServerVersion(version) => t!("ssh.log.server_version", version = version),
        LogEvent::Algorithms {
            kex,
            host_key,
            cipher,
            mac: Some(mac),
        } => t!(
            "ssh.log.algorithms",
            kex = kex,
            host_key = host_key,
            cipher = cipher,
            mac = mac
        ),
        LogEvent::Algorithms {
            kex,
            host_key,
            cipher,
            mac: None,
        } => t!(
            "ssh.log.algorithms_aead",
            kex = kex,
            host_key = host_key,
            cipher = cipher
        ),
        LogEvent::HostKey {
            algorithm,
            fingerprint,
            trust,
        } => {
            let key = format!("{algorithm} {fingerprint}");
            match trust {
                HostKeyTrust::Known => t!("ssh.log.host_key_known", key = key),
                HostKeyTrust::Trusted => t!("ssh.log.host_key_trusted", key = key),
                HostKeyTrust::Replaced => t!("ssh.log.host_key_replaced", key = key),
            }
        }
        LogEvent::Banner(banner) => {
            return format!("{}\n{}", t!("ssh.log.banner"), indented(banner));
        }
        LogEvent::AuthMethods { user, methods } => t!(
            "ssh.log.auth_methods",
            user = user,
            methods = methods.join(", ")
        ),
        LogEvent::Trying(attempt) => match attempt {
            AuthAttempt::AgentKey { key } => t!("ssh.log.trying_agent_key", key = key),
            AuthAttempt::KeyFile { path } => {
                t!("ssh.log.trying_key_file", path = path.display().to_string())
            }
            AuthAttempt::Password { saved: true } => t!("ssh.log.trying_saved_password"),
            AuthAttempt::Password { saved: false } => t!("ssh.log.trying_typed_password"),
            AuthAttempt::KeyboardInteractive => t!("ssh.log.trying_keyboard_interactive"),
        },
        LogEvent::KeyboardQuestions {
            instructions,
            prompts,
        } => {
            let mut text = if prompts.is_empty() {
                t!("ssh.log.keyboard_message").to_string()
            } else {
                let prompts: Vec<&str> = prompts.iter().map(|prompt| prompt.trim()).collect();
                t!(
                    "ssh.log.keyboard_questions",
                    questions = prompts.join(" / ")
                )
                .to_string()
            };
            if !instructions.is_empty() {
                text.push('\n');
                text.push_str(&indented(instructions));
            }
            return text;
        }
        LogEvent::Answer(AuthAnswer::Partial { methods }) => {
            t!("ssh.log.partial", methods = methods.join(", "))
        }
        LogEvent::Answer(AuthAnswer::Rejected { methods }) if methods.is_empty() => {
            t!("ssh.log.rejected")
        }
        LogEvent::Answer(AuthAnswer::Rejected { methods }) => {
            t!("ssh.log.rejected_with", methods = methods.join(", "))
        }
        LogEvent::LoggedIn => t!("ssh.log.logged_in"),
        LogEvent::X11Forwarding { display } => t!("ssh.log.x11_forwarding", display = display),
        LogEvent::X11Refused => t!("ssh.log.x11_refused"),
        LogEvent::X11NoDisplay => t!("ssh.log.x11_no_display"),
        LogEvent::X11Channel { from } => t!("ssh.log.x11_channel", from = from),
        LogEvent::X11DisplayUnreachable { display, error } => t!(
            "ssh.log.x11_display_unreachable",
            display = display,
            error = error
        ),
        LogEvent::X11WrongCookie => t!("ssh.log.x11_wrong_cookie"),
    }
    .to_string()
}

/// `host:port`, an IPv6 address in brackets.
fn address(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// What the server said, set off by an indent.
fn indented(text: &str) -> String {
    text.lines()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    fn entry(jump_host: Option<&str>, event: LogEvent) -> String {
        describe_log_entry(&LogEntry {
            at: SystemTime::UNIX_EPOCH,
            jump_host: jump_host.map(str::to_string),
            event,
        })
    }

    #[test]
    fn entries_are_worded_with_the_jump_host_they_happened_at() {
        crate::i18n::isolate_thread();
        crate::i18n::set_locale("zh-CN");
        assert_eq!(
            entry(
                Some("bastion"),
                LogEvent::Connecting {
                    host: "::1".into(),
                    port: 22
                }
            ),
            "[跳板 bastion] 正在连接 [::1]:22"
        );
        assert_eq!(
            entry(None, LogEvent::Banner("Visit:\n  https://x.test".into())),
            "服务器的横幅消息：\n    Visit:\n      https://x.test"
        );
        assert_eq!(
            entry(
                None,
                LogEvent::Answer(AuthAnswer::Rejected {
                    methods: vec!["publickey".into(), "password".into()]
                })
            ),
            "被拒绝，服务器还接受：publickey, password"
        );
    }
}
