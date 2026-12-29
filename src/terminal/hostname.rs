//! Extracting the active host's hostname from terminal titles (OSC 0/2),
//! OSC 7 directory reports, and shell prompts so tabs follow nested SSH hops
//! (`host1` -> `host2` -> `host3` -> `host2`).

use std::sync::LazyLock;

use regex::Regex;

const MAX_HOSTNAME_LEN: usize = 128;

/// Validate and normalize a candidate hostname.
///
/// Rejects empty or overly long names, control characters, whitespace,
/// loopback aliases (`localhost`, `localhost.localdomain`), and bare integers
/// while preserving hostnames and IPv4 addresses.
pub(crate) fn normalize(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_HOSTNAME_LEN {
        return None;
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '_'))
    {
        return None;
    }
    let first = trimmed.as_bytes().first()?;
    let last = trimmed.as_bytes().last()?;
    if !first.is_ascii_alphanumeric() || !last.is_ascii_alphanumeric() {
        return None;
    }
    if trimmed.eq_ignore_ascii_case("localhost")
        || trimmed.eq_ignore_ascii_case("localhost.localdomain")
    {
        return None;
    }
    if !trimmed.contains('.') && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(trimmed.to_string())
}

/// Whether `short` is the short hostname label of the FQDN `fqdn`.
///
/// Prevents flickering when OSC 7 or OSC 0 reports `web-02.prod.internal` and
/// a prompt on the next chunk prints `web-02`.
pub(crate) fn is_short_prefix(fqdn: &str, short: &str) -> bool {
    !short.contains('.')
        && fqdn.bytes().any(|b| b.is_ascii_alphabetic())
        && fqdn.len() > short.len() + 1
        && fqdn.as_bytes()[short.len()] == b'.'
        && fqdn[..short.len()].eq_ignore_ascii_case(short)
}

/// Extract a hostname from an OSC 0 or OSC 2 window title, if it looks like a
/// shell title rather than a program name or command line.
pub(crate) fn from_title(title: &str) -> Option<String> {
    static USER_HOST_TITLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(?:\([^)\r\n]+\)\s+)*\[?[A-Za-z0-9._-]+@([A-Za-z0-9][A-Za-z0-9._-]*)(?::.*|\s+(?:~|/|\[?[A-Za-z]:\\).*|\s*\])?$",
        )
        .expect("user@host title pattern")
    });
    static HOST_PATH_TITLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(?:\([^)\r\n]+\)\s+)*([A-Za-z0-9][A-Za-z0-9._-]*): ?(?:~(?:/.*)?|/(?:[^/].*)?)$",
        )
        .expect("host:path title pattern")
    });

    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    if let Some(caps) = USER_HOST_TITLE.captures(title)
        && let Some(host) = caps.get(1)
    {
        return normalize(host.as_str());
    }
    if let Some(caps) = HOST_PATH_TITLE.captures(title)
        && let Some(host) = caps.get(1)
    {
        return normalize(host.as_str());
    }
    None
}

/// Extract a hostname from the text before the cursor (and, for two-line
/// box-drawing prompts like Kali/Powerlevel10k, the preceding line).
pub(crate) fn from_prompt(before_cursor: &str, prev_line: Option<&str>) -> Option<String> {
    static TWO_LINE_HOST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:\(|─|\s)[A-Za-z0-9._-]+[@㉿]([A-Za-z0-9][A-Za-z0-9._-]*)")
            .expect("two-line prompt pattern")
    });
    static BRACKETED_USER_HOST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\[[A-Za-z0-9._-]+@([A-Za-z0-9][A-Za-z0-9._-]*)(?:[:\s][^\]]*)?\]\s*[#$%>❯➜]$")
            .expect("bracketed prompt pattern")
    });
    static UNBRACKETED_USER_HOST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^[A-Za-z0-9._-]+@([A-Za-z0-9][A-Za-z0-9._-]*)(?::[^#$%>❯➜\r\n]*|\s+(?:~[^\s#$%>❯➜]*|/[^\s#$%>❯➜]*|[^\s#$%>❯➜]+)(?:\s+\([^)]+\))?)?\s*[#$%>❯➜]$",
        )
        .expect("unbracketed prompt pattern")
    });
    static HOST_PATH_PROMPT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^([A-Za-z0-9][A-Za-z0-9._-]*):(?:~(?:/[^\s#$%>❯➜]*)?|/(?:[^/\s#$%>❯➜][^\s#$%>❯➜]*)?)\s*[#$%]$",
        )
        .expect("host:path prompt pattern")
    });

    let trimmed = before_cursor.trim_end();
    let last = trimmed.chars().next_back()?;
    if !matches!(last, '#' | '$' | '%' | '>' | '❯' | '➜') {
        return None;
    }

    let trimmed_start = trimmed.trim_start();
    if (trimmed_start.starts_with('╰') || trimmed_start.starts_with('└'))
        && let Some(prev) = prev_line
    {
        let prev_start = prev.trim_start();
        if (prev_start.starts_with('╭') || prev_start.starts_with('┌'))
            && let Some(caps) = TWO_LINE_HOST.captures(prev)
            && let Some(host) = caps.get(1)
        {
            return normalize(host.as_str());
        }
    }

    let line = strip_prompt_prefixes(trimmed);
    for pattern in [
        &*BRACKETED_USER_HOST,
        &*UNBRACKETED_USER_HOST,
        &*HOST_PATH_PROMPT,
    ] {
        if let Some(caps) = pattern.captures(line)
            && let Some(host) = caps.get(1)
        {
            return normalize(host.as_str());
        }
    }
    None
}

fn strip_prompt_prefixes(mut line: &str) -> &str {
    static VENV_PREFIX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\([^)\r\n]+\)\s+").expect("venv prefix"));
    static BRACKET_TIME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\[\d{1,2}:\d{2}(?::\d{2})?\]\s+").expect("bracketed timestamp prefix")
    });
    static BARE_TIME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\d{1,2}:\d{2}(?::\d{2})?\s+").expect("timestamp prefix"));

    loop {
        let before = line;
        line = line.trim_start();
        if let Some(matched) = VENV_PREFIX.find(line) {
            line = &line[matched.end()..];
            continue;
        }
        if let Some(matched) = BRACKET_TIME.find(line) {
            line = &line[matched.end()..];
            continue;
        }
        if let Some(matched) = BARE_TIME.find(line) {
            line = &line[matched.end()..];
            continue;
        }
        for marker in ["╭─", "┌─", "╰─", "└─", "➜", "❯", "λ"] {
            if let Some(rest) = line.strip_prefix(marker) {
                line = rest;
                break;
            }
        }
        if line == before {
            return line;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_valid_hosts_and_rejects_noise() {
        assert_eq!(normalize("host2").as_deref(), Some("host2"));
        assert_eq!(
            normalize("  web-01.prod.local  ").as_deref(),
            Some("web-01.prod.local")
        );
        assert_eq!(normalize("10.0.0.2").as_deref(), Some("10.0.0.2"));
        assert_eq!(normalize("node_1").as_deref(), Some("node_1"));

        assert_eq!(normalize(""), None);
        assert_eq!(normalize("   "), None);
        assert_eq!(normalize("localhost"), None);
        assert_eq!(normalize("LOCALHOST.localdomain"), None);
        assert_eq!(normalize("8080"), None);
        assert_eq!(normalize("-bad"), None);
        assert_eq!(normalize("bad-"), None);
        assert_eq!(normalize("host name"), None);
        assert_eq!(normalize("host\n2"), None);
        assert_eq!(normalize(&"a".repeat(MAX_HOSTNAME_LEN + 1)), None);
    }

    #[test]
    fn detects_short_prefix_of_fqdn() {
        assert!(is_short_prefix("web-02.prod.internal", "web-02"));
        assert!(is_short_prefix("web-02.prod.internal", "WEB-02"));
        assert!(!is_short_prefix("web-02.prod.internal", "web-02.prod"));
        assert!(!is_short_prefix("web-02.prod.internal", "web-0"));
        assert!(!is_short_prefix("10.0.0.2", "10"));
        assert!(!is_short_prefix("web-02", "web-02"));
    }

    #[test]
    fn extracts_hostnames_from_osc_titles() {
        for (title, expected) in [
            ("root@host2:~", Some("host2")),
            (
                "deploy@web-02.prod.internal:/var/log/nginx",
                Some("web-02.prod.internal"),
            ),
            ("user@mac: ~/src/app", Some("mac")),
            ("[root@centos7 ~]#", Some("centos7")),
            ("(venv) root@host3:/app", Some("host3")),
            ("root@10.0.0.2:~", Some("10.0.0.2")),
            ("user@winbox C:\\Users\\user", Some("winbox")),
            ("user@host2 ~/projects", Some("host2")),
            ("host2:/etc", Some("host2")),
            ("host2: ~/src", Some("host2")),
            ("user@localhost:~", None),
            ("测试终端 1", None),
            ("✳ Claude Code", None),
            ("vim /etc/hosts", None),
            ("ssh root@host2", None),
            ("http://example.com", None),
            ("file:///tmp", None),
            ("mailto:a@b.com", None),
        ] {
            assert_eq!(from_title(title).as_deref(), expected, "title: {title:?}");
        }
    }

    #[test]
    fn extracts_hostnames_from_prompts() {
        for (before, prev, expected) in [
            ("[root@host2 ~]# ", None, Some("host2")),
            ("[deploy@app-01 /var/www]$ ", None, Some("app-01")),
            ("[root@host3]$", None, Some("host3")),
            ("root@host2:~# ", None, Some("host2")),
            (
                "ubuntu@ip-10-0-1-20:/home/ubuntu$ ",
                None,
                Some("ip-10-0-1-20"),
            ),
            (
                "deploy@web-02.prod.internal:/srv/app$ ",
                None,
                Some("web-02.prod.internal"),
            ),
            ("root@10.0.0.3:~# ", None, Some("10.0.0.3")),
            ("alice@macbook ~ % ", None, Some("macbook")),
            ("alice@macbook src % ", None, Some("macbook")),
            ("alice@macbook src (main) % ", None, Some("macbook")),
            ("(base) [root@host2 ~]# ", None, Some("host2")),
            ("(venv) ubuntu@ml-box:~/work$ ", None, Some("ml-box")),
            ("[12:34:56] root@host2:~# ", None, Some("host2")),
            ("12:34 root@host2:~# ", None, Some("host2")),
            ("host2:/app# ", None, Some("host2")),
            ("alpine-01:~# ", None, Some("alpine-01")),
            ("└─# ", Some("┌──(root㉿kali)-[~]"), Some("kali")),
            (
                "╰─$ ",
                Some("╭─deploy@bastion-02 ~/work"),
                Some("bastion-02"),
            ),
            ("╰─❯ ", Some("╭─user@node-03"), Some("node-03")),
            // Exclusions / non-prompts
            ("run:1$ ", None, None),
            ("root@host2:~# ls", None, None),
            ("root@host2:~# echo $", None, None),
            ("ssh root@host2", None, None),
            ("root@localhost:~# ", None, None),
            ("root@localhost.localdomain:~# ", None, None),
            ("http://example.com/$ ", None, None),
            ("user@host2: ", None, None),
            ("", None, None),
        ] {
            assert_eq!(
                from_prompt(before, prev).as_deref(),
                expected,
                "before={before:?} prev={prev:?}"
            );
        }
    }
}
