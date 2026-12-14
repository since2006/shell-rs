//! A process as `/proc` has it, and the parts of a command that list them:
//! shared by 状态's detail page and 进程管理.

use std::collections::HashMap;

/// The most processes a reading lists: some 300 bytes of `/proc` each, and
/// a command's output is kept up to 1 MiB.
pub const PROCESS_LIMIT: usize = 2500;

/// `PF_KTHREAD` in `/proc/<pid>/stat`'s flags: a kernel thread, which has
/// no program to look at.
const KERNEL_THREAD: u64 = 0x0020_0000;

/// The host's user names, a line 「0 root」 each: shell built-ins only.
pub(crate) const USERS: &str = "echo @@users; while IFS=: read -r name x uid rest; do \
echo \"$uid $name\"; done < /etc/passwd; ";

/// Each process's `stat` line, with its owner's uid from `status` before
/// it: built-ins again. `@@more` when the host has more than a reading
/// lists.
pub(crate) fn processes_part() -> String {
    format!(
        "echo @@processes; n=0; for d in /proc/[0-9]*; do \
         n=$((n+1)); if test $n -gt {PROCESS_LIMIT}; then echo @@more; break; fi; \
         read -r stat < $d/stat || continue; uid=; \
         while read -r key value rest; do case $key in Uid:) uid=$value; break;; esac; done < $d/status; \
         echo \"$uid $stat\"; done 2>/dev/null; "
    )
}

/// What [`USERS`] printed: the first name of each uid, as `ps` would pick.
pub(crate) fn parse_users(lines: &[&str]) -> HashMap<u32, String> {
    let mut users = HashMap::new();
    for line in lines {
        let Some((uid, name)) = line.trim().split_once(' ') else {
            continue;
        };
        let (Ok(uid), name) = (uid.parse::<u32>(), name.trim()) else {
            continue;
        };
        if !name.is_empty() {
            users.entry(uid).or_insert_with(|| name.to_owned());
        }
    }
    users
}

/// A process at one moment, as its `/proc/<pid>/stat` line has it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessStat {
    pub pid: u32,
    /// Its owner; `None` when its `status` went before it could be read.
    pub uid: Option<u32>,
    /// The executable's name, cut to 15 bytes by the kernel.
    pub name: String,
    pub state: ProcessState,
    /// When it started, in the kernel's ticks since boot. With the PID it
    /// tells a process from a later one given the same PID.
    pub started: u64,
    /// CPU time used, user and system, in the kernel's ticks.
    pub ticks: u64,
    /// Resident memory, in pages.
    pub rss_pages: u64,
    pub info: ProcessInfo,
}

/// What a process's details say besides its times and memory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessInfo {
    /// The parent's PID; 0 for the first process.
    pub parent: u32,
    /// `ps`'s state letters: 「Sl」 asleep with threads, 「Ss+」 a session
    /// leader in the foreground of its terminal.
    pub letters: String,
    /// The controlling terminal: 「pts/0」, `None` without one.
    pub terminal: Option<String>,
    /// The kernel's priority, as `top` shows it: 20 at nice 0.
    pub priority: i64,
    pub nice: i64,
    pub threads: u64,
    /// Virtual memory, in bytes.
    pub virtual_memory: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessState {
    Running,
    Sleeping,
    /// Waiting on the disk or the like, and deaf to signals meanwhile.
    Uninterruptible,
    Stopped,
    Zombie,
    /// A kernel worker with nothing to do.
    Idle,
    Other,
}

impl ProcessState {
    /// The state's letter in `/proc/<pid>/stat`.
    pub fn from_letter(letter: &str) -> Self {
        match letter {
            "R" => ProcessState::Running,
            "S" => ProcessState::Sleeping,
            "D" => ProcessState::Uninterruptible,
            "T" | "t" => ProcessState::Stopped,
            "Z" => ProcessState::Zombie,
            "I" => ProcessState::Idle,
            _ => ProcessState::Other,
        }
    }
}

impl ProcessStat {
    /// 「0 1234 (java) S 1 …」: the owner's uid, then `/proc/<pid>/stat`,
    /// whose name is in parentheses and may hold spaces and parentheses
    /// itself, so the fields are counted from the last `)`. `None` for a
    /// kernel thread, and for a line that is not one.
    pub fn parse(line: &str) -> Option<Self> {
        let (uid, stat) = line.split_once(' ')?;
        let (pid, rest) = stat.split_once(" (")?;
        let (name, rest) = rest.rsplit_once(") ")?;
        // Fields 3 on: state, ppid, pgrp, session, tty, tpgid, flags, four
        // fault counts, utime, stime, …
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let field = |number: usize| -> Option<u64> { fields.get(number - 3)?.parse().ok() };
        let signed = |number: usize| -> Option<i64> { fields.get(number - 3)?.parse().ok() };
        if field(9)? & KERNEL_THREAD != 0 {
            return None;
        }
        let pid: u32 = pid.trim().parse().ok()?;
        let state = fields.first()?;
        let (group, session, terminal, foreground) =
            (signed(5)?, signed(6)?, signed(7)?, signed(8)?);
        let (nice, threads) = (signed(19)?, field(20)?);
        // `ps`'s letters after the state: priority, session leader,
        // threads, foreground.
        let mut letters = state.to_string();
        if nice < 0 {
            letters.push('<');
        } else if nice > 0 {
            letters.push('N');
        }
        if session == i64::from(pid) {
            letters.push('s');
        }
        if threads > 1 {
            letters.push('l');
        }
        if terminal != 0 && foreground == group {
            letters.push('+');
        }
        Some(ProcessStat {
            pid,
            uid: uid.parse().ok(),
            name: name.to_owned(),
            state: ProcessState::from_letter(state),
            started: field(22)?,
            ticks: field(14)? + field(15)?,
            rss_pages: field(24)?,
            info: ProcessInfo {
                parent: u32::try_from(field(4)?).ok()?,
                letters,
                terminal: terminal_name(terminal),
                priority: signed(18)?,
                nice,
                threads,
                virtual_memory: field(23)?,
            },
        })
    }
}

/// A terminal's device number as `stat` has it, by name: 「pts/0」「tty1」.
fn terminal_name(device: i64) -> Option<String> {
    if device == 0 {
        return None;
    }
    let device = device as u32;
    let major = (device >> 8) & 0xfff;
    let minor = (device & 0xff) | ((device >> 12) & 0xfff00);
    Some(match major {
        136..=143 => format!("pts/{}", minor + (major - 136) * 256),
        4 if minor < 64 => format!("tty{minor}"),
        4 => format!("ttyS{}", minor - 64),
        _ => format!("{major}:{minor}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stat_line_reads_like_ps() {
        let node = ProcessStat::parse(
            "1000 1479 (node) R 1 1479 1479 0 -1 4194560 100 0 0 0 4000 500 0 0 20 0 11 0 9000 \
             900000000 30000 18446744073709551615",
        )
        .expect("node");
        assert_eq!(
            node,
            ProcessStat {
                pid: 1479,
                uid: Some(1000),
                name: "node".into(),
                state: ProcessState::Running,
                started: 9000,
                ticks: 4500,
                rss_pages: 30000,
                info: ProcessInfo {
                    parent: 1,
                    // A session leader with threads.
                    letters: "Rsl".into(),
                    terminal: None,
                    priority: 20,
                    nice: 0,
                    threads: 11,
                    virtual_memory: 900_000_000,
                },
            }
        );
    }

    #[test]
    fn a_name_may_hold_spaces_and_parentheses() {
        let line = "33 4242 (php-fpm: pool (www)) R 1 4242 4242 0 -1 4194624 500 0 0 0 300 100 \
                    0 0 20 0 4 0 900 300000000 5000 18446744073709551615";
        let php = ProcessStat::parse(line).expect("php-fpm");
        assert_eq!(php.name, "php-fpm: pool (www)");
        assert_eq!((php.ticks, php.info.threads, php.rss_pages), (400, 4, 5000));
        let zombie = "1001 3000 (a) b) Z 1 0 0 0 -1 4194564 0 0 0 0 0 0 0 0 20 0 1 0 9600 0 0 0";
        assert_eq!(ProcessStat::parse(zombie).expect("a) b").name, "a) b");
    }

    #[test]
    fn kernel_threads_and_other_lines_are_no_processes() {
        let kthreadd = "0 2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 0 0 0 20 0 1 0 5 0 0 0";
        assert_eq!(ProcessStat::parse(kthreadd), None);
        assert_eq!(ProcessStat::parse(""), None);
        assert_eq!(ProcessStat::parse("0 1 (cut) S 0 1"), None);
    }

    #[test]
    fn a_process_whose_status_went_has_no_owner() {
        let gone = " 4000 (gone) S 1 0 0 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 9700 1000 1 0";
        let process = ProcessStat::parse(gone).expect("listed all the same");
        assert_eq!((process.pid, process.uid), (4000, None));
    }

    #[test]
    fn a_process_on_a_terminal_in_front_of_it_reads_like_ps() {
        // vim on pts/1 (136 << 8 | 1), in the terminal's foreground group,
        // niced down.
        let line =
            "0 900 (vim) S 800 900 800 34817 900 4194304 0 0 0 0 5 1 0 0 25 5 1 0 100 1000 10 0";
        let process = ProcessStat::parse(line).expect("vim");
        assert_eq!(process.info.letters, "SN+");
        assert_eq!(process.info.terminal.as_deref(), Some("pts/1"));
        assert_eq!((process.info.priority, process.info.nice), (25, 5));
        assert_eq!(terminal_name((4 << 8) | 1).as_deref(), Some("tty1"));
        assert_eq!(terminal_name((4 << 8) | 64).as_deref(), Some("ttyS0"));
    }

    #[test]
    fn the_first_name_of_a_uid_is_its_name() {
        let users = parse_users(&["0 root", "0 toor", " 33 www-data", "x nobody", "5 ", ""]);
        assert_eq!(users.len(), 2);
        assert_eq!(users[&0], "root");
        assert_eq!(users[&33], "www-data");
    }
}
