//! 历史命令's reading of a host's history file: one command that finds the
//! history files the host has and prints the end of the one to read, the
//! parsers for what it prints, one for each shell's way of writing its
//! file, and the history they give, each command once. The desktop's right
//! sidebar and the mobile apps' 历史命令 read hosts with it.
//!
//! The file to read may be one the user picked, kept with the host and
//! synced: it goes into the command only as [`is_history_file`] takes it.

use std::collections::HashMap;

/// A history file 历史命令 may be told to read: `~/` and a path in the
/// login's home folder, or a path from `/`; letters, digits, `.`, `_`, `-`
/// and `/` only, no part empty, `.` or `..`, at most 255 bytes. Every file
/// the app looks for is one (`~/.zsh_history`,
/// `~/.local/share/fish/fish_history`), and none says anything to the
/// shell on the host that the app's command runs in.
pub fn is_history_file(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix('/')) else {
        return false;
    };
    path.len() <= 255
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'/'))
        && rest
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The most of the history file a reading takes, from its end: thousands
/// of commands, well within what a reading's output may hold. A file kept
/// longer (`HISTFILESIZE` set high) is read for its newest commands.
pub const LIMIT: u64 = 512 * 1024;

/// The shells whose history files 历史命令 reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
}

impl Shell {
    /// Its program's name, which the command prints for it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
        }
    }

    fn named(name: &str) -> Option<Self> {
        match name {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            _ => None,
        }
    }
}

/// What 历史命令 runs on the host: the history files it has, each with its
/// shell; which shell's file it read, the home folder and the file, how
/// long the file is, and its last `LIMIT` bytes, each under an `@@` line of
/// its own; `@@missing` when there is no such file to read.
///
/// The files it looks for: bash's `~/.bash_history`; zsh's `~/.zsh_history`
/// (oh-my-zsh, Prezto, macOS, grml), `~/.zhistory` (zim, Prezto before) and
/// `~/.histfile` (zsh's own first-run setup), under `$ZDOTDIR` when that is
/// set; fish's `~/.local/share/fish/fish_history` (under `$XDG_DATA_HOME`
/// when set). It reads `picked` (the host's `history_file`, as the user
/// picked it in the list) when it is one of them; else the first of the
/// login's shell (`$SHELL`, which sshd sets from the account); else, as for
/// a login whose `.bashrc` runs `exec zsh` and has no `.bash_history`, the
/// one changed last. A `HISTFILE` set in the shell's own startup files is
/// not seen: this runs in `sh`, and running the user's `.zshrc` to learn it
/// would take its time and do whatever else it does (start tmux, print a
/// banner).
///
/// One line, in single quotes for `sh -c`, so that whatever the login shell
/// is (bash, zsh, fish, csh) it hands the script to `sh` untouched: the
/// script has no single quote, no `!` for csh to expand, and no `\\` for
/// fish to take as an escape. `picked` goes in only as
/// [`is_history_file`] takes it, which says nothing to a shell; else it is
/// as if none were.
pub fn command(picked: Option<&str>) -> String {
    let picked = match picked.filter(|file| is_history_file(file)) {
        Some(file) => match file.strip_prefix("~/") {
            Some(path) => format!("\"$HOME/{path}\""),
            None => format!("\"{file}\""),
        },
        None => String::new(),
    };
    format!(
        "sh -c 'w={picked}; f=; s=; l=; k=; n=; m=; echo @@found; \
         for t in bash zsh fish; do case $t in \
         bash) set -- \"$HOME/.bash_history\";; \
         zsh) z=${{ZDOTDIR:-$HOME}}; set -- \"$z/.zsh_history\" \"$z/.zhistory\" \"$z/.histfile\";; \
         *) set -- \"${{XDG_DATA_HOME:-$HOME/.local/share}}/fish/fish_history\";; esac; \
         for c in \"$@\"; do if test -f \"$c\" && test -r \"$c\"; then echo \"$t $c\"; \
         if test \"$c\" = \"$w\"; then f=$c; s=$t; fi; \
         if test -z \"$l\" && test \"$t\" = \"${{SHELL##*/}}\"; then l=$c; k=$t; fi; \
         if test -z \"$n\" || test -n \"$(find \"$c\" -newer \"$n\")\"; then n=$c; m=$t; fi; \
         fi; done; done; \
         if test -z \"$f\"; then f=$l; s=$k; fi; if test -z \"$f\"; then f=$n; s=$m; fi; \
         if test -n \"$f\"; then echo @@shell; echo \"$s\"; echo @@home; echo \"$HOME\"; \
         echo @@file; echo \"$f\"; echo @@size; wc -c < \"$f\"; \
         echo @@history; tail -c {LIMIT} \"$f\"; else echo @@missing; fi'"
    )
}

/// A history file read.
#[derive(Debug, PartialEq)]
pub struct Reading {
    pub shell: Shell,
    /// The file, the home folder written `~`: 「~/.zsh_history」.
    pub file: String,
    /// The history files the host has that 历史命令 may be told to read,
    /// each with its shell, written as `file` is; `file` among them.
    pub found: Vec<(Shell, String)>,
    pub history: History,
}

/// What the command's output said.
#[derive(Debug, PartialEq)]
pub enum Parsed {
    History(Reading),
    /// No history file, or not one the login can read.
    Missing,
    /// Not what the command prints: no `sh` there to run it.
    Unsupported,
}

/// The output as it came: zsh's file is not UTF-8 until it is unmetafied.
pub fn parse(output: &[u8]) -> Parsed {
    // The history comes last, as it is: a command may start with 「@@」.
    const MARK: &[u8] = b"@@history\n";
    let at = output
        .windows(MARK.len())
        .position(|window| window == MARK)
        .filter(|&at| at == 0 || output[at - 1] == b'\n');
    let (head, body) = match at {
        Some(at) => (&output[..at], &output[at + MARK.len()..]),
        None => (output, &[][..]),
    };
    let head = String::from_utf8_lossy(head);
    let field = |name: &str| {
        let mut lines = head.lines().map(str::trim);
        lines.find(|line| *line == name).and_then(|_| lines.next())
    };
    let Some(size) = field("@@size") else {
        return if head.lines().any(|line| line.trim() == "@@missing") {
            Parsed::Missing
        } else {
            Parsed::Unsupported
        };
    };
    let Some(shell) = field("@@shell").and_then(Shell::named) else {
        return Parsed::Unsupported;
    };
    let home = field("@@home");
    let file = shown_file(field("@@file").unwrap_or_default(), home);
    let found = head
        .lines()
        .skip_while(|line| line.trim() != "@@found")
        .skip(1)
        .take_while(|line| !line.starts_with("@@"))
        .filter_map(|line| {
            let (shell, path) = line.split_once(' ')?;
            let file = shown_file(path, home);
            Some((Shell::named(shell)?, file)).filter(|(_, file)| is_history_file(file))
        })
        .collect();
    let truncated = size.parse::<u64>().unwrap_or_default() > LIMIT;
    let body = if truncated {
        whole_lines(body, shell)
    } else {
        body
    };
    let commands = match shell {
        Shell::Bash => bash_commands(&String::from_utf8_lossy(body)),
        Shell::Zsh => zsh_commands(&String::from_utf8_lossy(&unmetafy(body))),
        Shell::Fish => fish_commands(&String::from_utf8_lossy(body)),
    };
    Parsed::History(Reading {
        shell,
        file,
        found,
        history: History::new(commands, truncated),
    })
}

/// `file` with the home folder it is in written `~`.
fn shown_file(file: &str, home: Option<&str>) -> String {
    let home = home
        .filter(|home| !home.is_empty())
        .map(|home| home.trim_end_matches('/'));
    match home.and_then(|home| file.strip_prefix(home)) {
        Some(rest) if rest.starts_with('/') => format!("~/{}", rest.trim_start_matches('/')),
        _ => file.to_owned(),
    }
}

/// The end of a file read from its middle, from its first whole command:
/// the line cut off goes, and for zsh the lines it goes on to (a line
/// ending in 「\」 goes on to the next). fish's lines after a command's are
/// its time and paths, which belong to no command until the next one.
fn whole_lines(body: &[u8], shell: Shell) -> &[u8] {
    let mut body = body;
    loop {
        let Some(end) = body.iter().position(|&byte| byte == b'\n') else {
            return &[];
        };
        let goes_on = shell == Shell::Zsh && end > 0 && body[end - 1] == b'\\';
        body = &body[end + 1..];
        if !goes_on {
            return body;
        }
    }
}

/// The commands of bash's history file, the oldest first, each with when it
/// ran when bash kept that.
///
/// With `HISTTIMEFORMAT` set, bash writes 「#1727846400」 before each
/// command, and a command of several lines as its lines; the lines up to
/// the next time are one command, the way bash reads them back. Without
/// times, every line is a command.
fn bash_commands(body: &str) -> Vec<(String, Option<i64>)> {
    let mut commands: Vec<(String, Option<i64>)> = Vec::new();
    let mut time = None;
    // Whether the last command came after a time, so a line with no time
    // of its own belongs to it.
    let mut timed = false;
    for line in body.lines() {
        if let Some(seconds) = timestamp(line) {
            time = Some(seconds);
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        match (time.take(), commands.last_mut()) {
            (None, Some((command, _))) if timed => {
                command.push('\n');
                command.push_str(line);
            }
            (at, _) => {
                timed = at.is_some();
                commands.push((line.to_owned(), at));
            }
        }
    }
    commands
}

/// The time bash writes before a command: 「#」 and the seconds since 1970.
fn timestamp(line: &str) -> Option<i64> {
    let digits = line.strip_prefix('#')?.trim_end();
    seconds(digits)
}

fn seconds(digits: &str) -> Option<i64> {
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// zsh's file as it was before zsh wrote it: zsh keeps its strings
/// 「metafied」, a byte it uses for itself (0x83–0xa2, and NUL) written as
/// 0x83 and the byte with 0x20 flipped, and writes them so. UTF-8 is full
/// of such bytes: 「你」 is e4 bd a0, which the file has as e4 bd 83 80.
fn unmetafy(body: &[u8]) -> Vec<u8> {
    const META: u8 = 0x83;
    let mut bytes = Vec::with_capacity(body.len());
    let mut meta = false;
    for &byte in body {
        if meta {
            bytes.push(byte ^ 0x20);
            meta = false;
        } else if byte == META {
            meta = true;
        } else {
            bytes.push(byte);
        }
    }
    bytes
}

/// The commands of zsh's history file, the oldest first.
///
/// A line is a command, or with `EXTENDED_HISTORY` (oh-my-zsh sets it)
/// 「: 1727846400:0;」 and the command, the time it started and how long it
/// ran. zsh writes a command of several lines with a 「\」 ending every
/// line but its last.
fn zsh_commands(body: &str) -> Vec<(String, Option<i64>)> {
    let mut commands = Vec::new();
    let mut lines = body.lines();
    while let Some(first) = lines.next() {
        let mut command = first.to_owned();
        while command.ends_with('\\') {
            command.pop();
            command.push('\n');
            match lines.next() {
                Some(line) => command.push_str(line),
                None => break,
            }
        }
        let (at, command) = match zsh_time(&command) {
            Some((at, rest)) => (Some(at), rest.to_owned()),
            None => (None, command),
        };
        if !command.trim().is_empty() {
            commands.push((command, at));
        }
    }
    commands
}

/// The start time and the command of an `EXTENDED_HISTORY` line.
fn zsh_time(line: &str) -> Option<(i64, &str)> {
    let (times, command) = line.strip_prefix(": ")?.split_once(';')?;
    let (start, elapsed) = times.split_once(':')?;
    seconds(elapsed)?;
    Some((seconds(start)?, command))
}

/// The commands of fish's history file, the oldest first: an entry is
/// 「- cmd: 」 and the command on its line, a 「\」 written 「\\」 and a line
/// break 「\n」, then 「  when: 」 and its time, then the paths it used.
fn fish_commands(body: &str) -> Vec<(String, Option<i64>)> {
    let mut commands: Vec<(String, Option<i64>)> = Vec::new();
    for line in body.lines() {
        if let Some(command) = line.strip_prefix("- cmd: ") {
            commands.push((fish_unescape(command), None));
        } else if let Some(when) = line.strip_prefix("  when: ")
            && let Some((_, at)) = commands.last_mut()
        {
            *at = seconds(when.trim());
        }
    }
    commands.retain(|(command, _)| !command.trim().is_empty());
    commands
}

fn fish_unescape(command: &str) -> String {
    let mut text = String::with_capacity(command.len());
    let mut chars = command.chars();
    while let Some(char) = chars.next() {
        if char != '\\' {
            text.push(char);
            continue;
        }
        match chars.next() {
            Some('n') => text.push('\n'),
            Some('\\') => text.push('\\'),
            Some(other) => {
                text.push('\\');
                text.push(other);
            }
            None => text.push('\\'),
        }
    }
    text
}

/// A command of the history, listed once however often it ran.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub command: String,
    /// When it last ran, in seconds since 1970, when bash kept the time
    /// (`HISTTIMEFORMAT` set).
    pub last_run: Option<i64>,
    /// How many times the history holds it.
    pub runs: usize,
}

/// A host's history: each command once, the newest first.
#[derive(Debug, PartialEq)]
pub struct History {
    entries: Vec<Entry>,
    /// Whether the file was longer than a reading takes, so older commands
    /// are left out.
    truncated: bool,
}

impl History {
    /// From the commands of the history file, the oldest first.
    pub fn new(commands: Vec<(String, Option<i64>)>, truncated: bool) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for (command, at) in commands.into_iter().rev() {
            if let Some(&index) = seen.get(&command) {
                entries[index].runs += 1;
                continue;
            }
            seen.insert(command.clone(), entries.len());
            entries.push(Entry {
                command,
                last_run: at,
                runs: 1,
            });
        }
        Self { entries, truncated }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The entries holding every word of `query`, regardless of case: their
    /// indexes, the newest first.
    pub fn matching(&self, query: &str) -> Vec<usize> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                let command = entry.command.to_lowercase();
                words.iter().all(|word| command.contains(word.as_str()))
            })
            .map(|(index, _)| index)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(parsed: Parsed) -> Vec<(String, Option<i64>, usize)> {
        let Parsed::History(reading) = parsed else {
            panic!("no history: {parsed:?}");
        };
        reading
            .history
            .entries()
            .iter()
            .map(|entry| (entry.command.clone(), entry.last_run, entry.runs))
            .collect()
    }

    fn entry(command: &str, last_run: Option<i64>, runs: usize) -> (String, Option<i64>, usize) {
        (command.to_owned(), last_run, runs)
    }

    /// What the command prints for `file` of `shell`, the host's only
    /// history file, `body` its end.
    fn output(shell: &str, file: &str, size: u64, body: &[u8]) -> Vec<u8> {
        let mut output = format!(
            "@@found\n{shell} /root/{file}\n\
             @@shell\n{shell}\n@@home\n/root\n@@file\n/root/{file}\n@@size\n{size}\n@@history\n"
        )
        .into_bytes();
        output.extend_from_slice(body);
        output
    }

    fn bash(body: &str) -> Vec<u8> {
        output("bash", ".bash_history", body.len() as u64, body.as_bytes())
    }

    /// What zsh writes for `text`: see [`unmetafy`].
    fn metafy(text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        for &byte in text.as_bytes() {
            if byte == 0 || (0x83..=0xa2).contains(&byte) {
                bytes.extend_from_slice(&[0x83, byte ^ 0x20]);
            } else {
                bytes.push(byte);
            }
        }
        bytes
    }

    #[test]
    fn every_line_is_a_command_the_newest_first_once_each() {
        let output = bash("ls\ncd /var/log\nls\ntail -f syslog\n\n");
        assert_eq!(
            listed(parse(&output)),
            [
                entry("tail -f syslog", None, 1),
                entry("ls", None, 2),
                entry("cd /var/log", None, 1),
            ]
        );
    }

    #[test]
    fn the_times_bash_keeps_go_with_their_commands() {
        let output = bash(
            "#1727846400\nls\n\
             #1727846460\nfor f in *.log\ndo gzip $f\ndone\n\
             #1727846520\nls\n",
        );
        assert_eq!(
            listed(parse(&output)),
            [
                entry("ls", Some(1727846520), 2),
                entry("for f in *.log\ndo gzip $f\ndone", Some(1727846460), 1),
            ]
        );
    }

    #[test]
    fn commands_from_before_the_times_stay_lines_of_their_own() {
        let output = bash("uptime\ndf -h\n#1727846400\nfree -m\n");
        assert_eq!(
            listed(parse(&output)),
            [
                entry("free -m", Some(1727846400), 1),
                entry("df -h", None, 1),
                entry("uptime", None, 1),
            ]
        );
        // A comment is a command, not a time.
        let output = bash("# backup\n#12a\n");
        assert_eq!(
            listed(parse(&output)),
            [entry("#12a", None, 1), entry("# backup", None, 1)]
        );
    }

    /// zsh as it writes with oh-my-zsh: times, a command of several lines,
    /// and Chinese, which comes out whole only once unmetafied.
    #[test]
    fn zsh_s_file_reads_with_its_times_lines_and_characters() {
        // Written by zsh 5.9 (`print -s`, `fc -W`, `setopt
        // extended_history`): 「你」 is e4 bd a0, here e4 bd 83 80.
        let mut body = b": 1796302934:0;echo \xe4\xbd\x83\x80\xe5\xa5\xbd\n".to_vec();
        body.extend_from_slice(b": 1796302940:3;for f in *\\\ndo echo $f\\\ndone\n");
        body.extend_from_slice(b": 1796302950:0;ls -l\n");
        body.extend_from_slice(&metafy(": 1796302960:0;git commit -m \"修复：上传\"\n"));
        body.extend_from_slice(b": 1796302970:0;ls -l\n");
        let Parsed::History(reading) =
            parse(&output("zsh", ".zsh_history", body.len() as u64, &body))
        else {
            panic!("no history");
        };
        assert_eq!(reading.shell, Shell::Zsh);
        assert_eq!(reading.file, "~/.zsh_history");
        assert_eq!(
            listed(Parsed::History(reading)),
            [
                entry("ls -l", Some(1796302970), 2),
                entry("git commit -m \"修复：上传\"", Some(1796302960), 1),
                entry("for f in *\ndo echo $f\ndone", Some(1796302940), 1),
                entry("echo 你好", Some(1796302934), 1),
            ]
        );

        // Without EXTENDED_HISTORY every line is a command, and one that
        // looks like a time but is not stays as it is.
        let body = b"uptime\n: not a time;ls\n";
        assert_eq!(
            listed(parse(&output("zsh", ".histfile", 22, body))),
            [entry(": not a time;ls", None, 1), entry("uptime", None, 1)]
        );
    }

    #[test]
    fn fish_s_file_reads_with_its_times_and_escapes() {
        // As fish 4.0 writes it.
        let body = "- cmd: echo 你好\n  when: 1796303244\n\
                    - cmd: echo a\\\\\\\\b\n  when: 1796303245\n\
                    - cmd: begin\\necho x\\nend\n  when: 1796303246\n  paths:\n    - /etc/hosts\n\
                    - cmd: echo 你好\n  when: 1796303250\n";
        let output = output(
            "fish",
            ".local/share/fish/fish_history",
            body.len() as u64,
            body.as_bytes(),
        );
        let Parsed::History(reading) = parse(&output) else {
            panic!("no history");
        };
        assert_eq!(reading.shell, Shell::Fish);
        assert_eq!(reading.file, "~/.local/share/fish/fish_history");
        assert_eq!(
            listed(Parsed::History(reading)),
            [
                entry("echo 你好", Some(1796303250), 2),
                entry("begin\necho x\nend", Some(1796303246), 1),
                entry("echo a\\\\b", Some(1796303245), 1),
            ]
        );
    }

    #[test]
    fn a_file_read_from_its_middle_starts_at_a_whole_command() {
        let output =
            |shell: &str, body: &str| parse(&self::output(shell, "f", LIMIT + 10, body.as_bytes()));
        let Parsed::History(reading) = output("bash", "t -lh\nps aux\n") else {
            panic!("no history");
        };
        assert!(reading.history.truncated());
        assert_eq!(
            listed(output("bash", "t -lh\nps aux\n")),
            [entry("ps aux", None, 1)]
        );
        // The end of a command of several lines is not one of its own.
        assert_eq!(
            listed(output("zsh", "in *\\\ndo echo $f\\\ndone\n: 1:0;df\n")),
            [entry("df", Some(1), 1)]
        );
        assert_eq!(
            listed(output("fish", "d: ls\n  when: 5\n- cmd: df\n  when: 6\n")),
            [entry("df", Some(6), 1)]
        );
    }

    #[test]
    fn a_command_may_look_like_a_section() {
        let output = bash("echo @@size\n@@history\n");
        assert_eq!(
            listed(parse(&output)),
            [entry("@@history", None, 1), entry("echo @@size", None, 1)]
        );
    }

    #[test]
    fn the_file_is_shown_from_the_home_folder() {
        assert_eq!(
            shown_file("/root/.zsh_history", Some("/root")),
            "~/.zsh_history"
        );
        assert_eq!(
            shown_file("/home/me/.bash_history", Some("/home/me/")),
            "~/.bash_history"
        );
        // A login whose home is the root folder.
        assert_eq!(shown_file("//.bash_history", Some("/")), "~/.bash_history");
        assert_eq!(
            shown_file("/srv/zsh/.zsh_history", Some("/home/me")),
            "/srv/zsh/.zsh_history"
        );
        assert_eq!(
            shown_file("/rootfs/.zsh_history", Some("/root")),
            "/rootfs/.zsh_history"
        );
        assert_eq!(shown_file("/.bash_history", Some("")), "/.bash_history");
        assert_eq!(shown_file("/x/.histfile", None), "/x/.histfile");
    }

    #[test]
    fn the_files_found_are_listed_as_they_are_shown() {
        let output = b"@@found\n\
            bash /home/me/.bash_history\n\
            zsh /home/me/.zsh_history\n\
            zsh /home/me/.zhistory\n\
            fish /data/me/fish/fish_history\n\
            zsh /home/me/my files/.histfile\n\
            ksh /home/me/.sh_history\n\
            @@shell\nzsh\n@@home\n/home/me\n@@file\n/home/me/.zhistory\n@@size\n0\n@@history\n";
        let Parsed::History(reading) = parse(output) else {
            panic!("no history");
        };
        assert_eq!(reading.file, "~/.zhistory");
        // Only the ones that may be picked: a path with a space in it goes
        // into no command.
        assert_eq!(
            reading.found,
            [
                (Shell::Bash, "~/.bash_history".to_owned()),
                (Shell::Zsh, "~/.zsh_history".to_owned()),
                (Shell::Zsh, "~/.zhistory".to_owned()),
                (Shell::Fish, "/data/me/fish/fish_history".to_owned()),
            ]
        );
    }

    #[test]
    fn without_a_file_or_sh_it_says_so() {
        assert_eq!(parse(b"@@found\n@@missing\n"), Parsed::Missing);
        assert_eq!(parse(b"@@missing\n"), Parsed::Missing);
        assert_eq!(parse(b""), Parsed::Unsupported);
        assert_eq!(
            parse(b"'sh' is not recognized as an internal or external command\r\n"),
            Parsed::Unsupported
        );
        // An empty file is a history with nothing in it.
        assert_eq!(listed(parse(&bash(""))), []);
    }

    #[test]
    fn the_command_survives_any_login_shell() {
        for picked in [None, Some("~/.zhistory"), Some("/var/lib/me/.histfile")] {
            let command = command(picked);
            let script = crate::testing::script(&command);
            assert!(!script.contains('\''));
            assert!(!script.contains('!'));
            assert!(!script.contains('\n'));
            assert!(!script.contains('\\'));
            #[cfg(unix)]
            assert!(crate::testing::sh_accepts(script));
        }
        assert!(command(Some("~/.zhistory")).contains("w=\"$HOME/.zhistory\";"));
        // A file that would say something to the shell does not go in.
        for picked in [
            "~/$(reboot)",
            "~/a\"b",
            "~/a';reboot;'",
            "~/`id`",
            ".zsh_history",
        ] {
            assert_eq!(command(Some(picked)), command(None), "{picked}");
        }
    }

    /// The script, run by this machine's `sh` with a directory standing in
    /// for the home: it reads the file picked, or the login shell's, or the
    /// one changed last, lists them all, and gives what the parser reads; a
    /// file longer than `LIMIT` is read for its end.
    #[cfg(unix)]
    #[test]
    fn the_script_reads_the_login_shells_file() {
        use std::time::{Duration, UNIX_EPOCH};

        let home = tempfile::tempdir().expect("temp dir");
        let run_picked = |shell: &str, picked: Option<&str>| {
            let command = command(picked);
            let script = crate::testing::script(&command);
            let script = format!(
                "HOME={home}; SHELL={shell}; unset ZDOTDIR XDG_DATA_HOME; {script}",
                home = home.path().display(),
            );
            // The history may not be UTF-8: zsh's is metafied.
            let output = std::process::Command::new("sh")
                .args(["-c", &script])
                .output()
                .expect("sh runs");
            assert!(output.status.success(), "{output:?}");
            parse(&output.stdout)
        };
        let run = |shell: &str| run_picked(shell, None);
        let file = |name: &str| (home.path().join(name), format!("~/{name}"));
        let shown = |parsed: Parsed| match parsed {
            Parsed::History(reading) => (reading.shell, reading.file),
            other => panic!("no history: {other:?}"),
        };
        let age = |path: &std::path::Path, seconds: u64| {
            // Long before the files written and not aged, which are newer.
            let time = UNIX_EPOCH + Duration::from_secs(1_700_000_000 - seconds);
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(time)
                .unwrap();
        };
        assert_eq!(run("/bin/bash"), Parsed::Missing);

        let (bash, bash_shown) = file(".bash_history");
        std::fs::write(&bash, "#1727846400\nls -l\n#1727846460\ngit status\n").unwrap();
        age(&bash, 60);
        assert_eq!(
            listed(run("/bin/bash")),
            [
                entry("git status", Some(1727846460), 1),
                entry("ls -l", Some(1727846400), 1),
            ]
        );

        // zsh's, in the second of its places.
        let (zsh, zsh_shown) = file(".zhistory");
        std::fs::write(&zsh, metafy(": 1727846500:0;echo 你好\n")).unwrap();
        age(&zsh, 120);
        assert_eq!(
            listed(run("/usr/bin/zsh")),
            [entry("echo 你好", Some(1727846500), 1)]
        );
        assert_eq!(shown(run("/usr/bin/zsh")), (Shell::Zsh, zsh_shown.clone()));
        // The login's shell's file, though bash's changed later.
        assert_eq!(shown(run("/bin/bash")), (Shell::Bash, bash_shown.clone()));

        // A login shell with no file of its own: the file changed last.
        std::fs::create_dir_all(home.path().join(".local/share/fish")).unwrap();
        let (fish, fish_shown) = file(".local/share/fish/fish_history");
        std::fs::write(&fish, "- cmd: ls\n  when: 1727846600\n").unwrap();
        age(&fish, 30);
        assert_eq!(shown(run("/usr/local/bin/fish")), (Shell::Fish, fish_shown));
        std::fs::remove_file(&fish).unwrap();
        assert_eq!(shown(run("/bin/sh")), (Shell::Bash, bash_shown.clone()));
        age(&zsh, 10);
        assert_eq!(shown(run("/bin/sh")), (Shell::Zsh, zsh_shown.clone()));
        assert_eq!(shown(run("/bin/bash")), (Shell::Bash, bash_shown.clone()));

        // The one picked, whatever the login's shell; another zsh file
        // first in its places is listed too.
        let (newer_zsh, newer_zsh_shown) = file(".zsh_history");
        std::fs::write(&newer_zsh, ": 1727846700:0;uptime\n").unwrap();
        let Parsed::History(reading) = run("/bin/bash") else {
            panic!("no history");
        };
        assert_eq!(
            reading.found,
            [
                (Shell::Bash, bash_shown.clone()),
                (Shell::Zsh, newer_zsh_shown.clone()),
                (Shell::Zsh, zsh_shown.clone()),
            ]
        );
        assert_eq!(shown(run("/usr/bin/zsh")), (Shell::Zsh, newer_zsh_shown));
        let picked = run_picked("/bin/bash", Some(&zsh_shown));
        assert_eq!(listed(picked), [entry("echo 你好", Some(1727846500), 1)]);
        assert_eq!(
            shown(run_picked("/usr/bin/zsh", Some(&zsh_shown))),
            (Shell::Zsh, zsh_shown.clone())
        );
        // One no longer there: as if none were picked.
        assert_eq!(
            shown(run_picked("/bin/bash", Some("~/.histfile"))),
            (Shell::Bash, bash_shown.clone())
        );
        // Nor one of the files looked for: never read.
        std::fs::write(home.path().join("notes.txt"), "secret\n").unwrap();
        assert_eq!(
            shown(run_picked("/bin/bash", Some("~/notes.txt"))),
            (Shell::Bash, bash_shown)
        );
        std::fs::remove_file(&newer_zsh).unwrap();

        let old = "make\n".repeat(LIMIT as usize / 5 + 100);
        std::fs::write(&bash, format!("{old}cargo build --release\n")).unwrap();
        let Parsed::History(reading) = run("/bin/bash") else {
            panic!("no history");
        };
        assert!(reading.history.truncated());
        assert_eq!(
            reading.history.entries()[0].command,
            "cargo build --release"
        );
        assert_eq!(reading.history.entries()[1].command, "make");
    }

    fn history(commands: &[&str]) -> History {
        History::new(
            commands
                .iter()
                .map(|command| (command.to_string(), None))
                .collect(),
            false,
        )
    }

    #[test]
    fn a_command_run_again_moves_up_and_counts() {
        let history = history(&["ls", "top", "ls", "df -h", "ls"]);
        let listed: Vec<(&str, usize)> = history
            .entries()
            .iter()
            .map(|entry| (entry.command.as_str(), entry.runs))
            .collect();
        assert_eq!(listed, [("ls", 3), ("df -h", 1), ("top", 1)]);
    }

    #[test]
    fn the_search_wants_every_word_in_any_case() {
        let history = history(&[
            "docker run -d --name web nginx",
            "docker ps",
            "systemctl restart Nginx",
        ]);
        assert_eq!(history.matching(""), [0, 1, 2]);
        assert_eq!(history.matching("nginx"), [0, 2]);
        assert_eq!(history.matching("docker  NGINX"), [2]);
        assert_eq!(history.matching("kubectl"), Vec::<usize>::new());
    }

    #[test]
    fn a_history_file_says_nothing_to_a_shell() {
        for path in [
            "~/.bash_history",
            "~/.zsh_history",
            "~/.config/zsh/.zsh_history",
            "~/.local/share/fish/fish_history",
            "/var/lib/me/.histfile",
        ] {
            assert!(is_history_file(path), "{path}");
        }
        for path in [
            "",
            "~",
            "~/",
            "/",
            ".zsh_history",
            "~me/.zsh_history",
            "~/./.zsh_history",
            "~/a/../.zsh_history",
            "~//.zsh_history",
            "~/.zsh_history/",
            "~/a b",
            "~/a'b",
            "~/a\"b",
            "~/$HOME",
            "~/`id`",
            "~/a\\b",
            "~/a!b",
            "~/历史",
        ] {
            assert!(!is_history_file(path), "{path}");
        }
        assert!(is_history_file(&format!("~/{}", "a".repeat(253))));
        assert!(!is_history_file(&format!("~/{}", "a".repeat(254))));
    }
}
