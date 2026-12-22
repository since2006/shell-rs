//! 进程管理's reading: every process a Linux host runs, with what `ps`
//! would say of each, and their shares of the CPU and of memory.
//!
//! Its CPU shares go by the host's uptime and clock tick, which a reading
//! asks for, rather than by `/proc/stat` as [`crate::StatusReader`]'s do.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::process::{ProcessInfo, ProcessStat, ProcessState, USERS, processes_part};
use crate::refusal::{Refusal, answer};
use crate::sections::Sections;

/// What runs on the host for a reading: the uptime and the memory, the
/// clock tick and page size, the host's user names, and each process's
/// `stat` line with its owner's uid from `status`. Each part under an `@@`
/// line of its own.
///
/// Shell built-ins only (`read`, `case`, `echo`, `for`) besides `getconf`,
/// so a reading starts two short processes on the host, and the `sh`
/// running it. One line, in single quotes for `sh -c`, so that whatever the
/// login shell is (bash, zsh, fish, csh) it hands the script to `sh`
/// untouched: the script has no single quote, and no `!` for csh to
/// expand.
pub fn command() -> String {
    format!(
        "sh -c 'export LC_ALL=C; if test -r /proc/self/stat; then \
         echo @@uptime; read -r line < /proc/uptime; echo \"$line\"; \
         echo @@memory; while read -r key value rest; do case $key in MemTotal:) echo \"$value\"; break;; esac; done < /proc/meminfo; \
         echo @@clock; getconf CLK_TCK 2>/dev/null; \
         echo @@page; getconf PAGESIZE 2>/dev/null; \
         {USERS}{processes}else echo @@unsupported; uname -s; fi'",
        processes = processes_part(),
    )
}

/// What the command's output said.
#[derive(Debug, PartialEq)]
pub enum Parsed {
    Reading(Box<Reading>),
    /// Not a Linux host. Holds `uname -s` when the host has one: 「Darwin」.
    Unsupported(Option<String>),
}

/// One look at a host's processes.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// Time since boot, the clock the CPU times are read against.
    pub uptime: Duration,
    /// Physical memory, in bytes.
    pub memory_total: u64,
    /// Clock ticks a second, which CPU times and start times count in.
    pub ticks_per_second: u64,
    /// What resident memory counts in.
    pub page_size: u64,
    pub users: HashMap<u32, String>,
    pub processes: Vec<ProcessStat>,
    /// Whether the host has more processes than the reading lists.
    pub truncated: bool,
}

pub fn parse(output: &str) -> Parsed {
    let sections = Sections::new(output);
    let number = |name: &str| {
        sections
            .first(name)
            .and_then(|line| line.split_whitespace().next()?.parse::<f64>().ok())
    };
    let Some(uptime) =
        number("uptime").and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
    else {
        // A shell other than sh's (cmd.exe) prints nothing we know.
        return Parsed::Unsupported(sections.first("unsupported").map(str::to_owned));
    };
    Parsed::Reading(Box::new(Reading {
        uptime,
        memory_total: number("memory").map_or(0, |kib| kib as u64 * 1024),
        ticks_per_second: number("clock").map_or(100, |hz| hz as u64),
        page_size: number("page").map_or(4096, |page| page as u64),
        users: crate::process::parse_users(sections.lines("users")),
        processes: sections
            .lines("processes")
            .iter()
            .filter_map(|line| ProcessStat::parse(line))
            .collect(),
        truncated: sections.has("more"),
    }))
}

/// A process as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    pub state: ProcessState,
    /// The owner's name, or the uid when the host has no name for it;
    /// `None` when the process went before its owner could be read.
    pub user: Option<String>,
    /// When it started, as seconds since the Unix epoch.
    pub started: i64,
    /// Resident memory, in bytes.
    pub memory: u64,
    pub memory_percent: f64,
    /// Its share of one core since the last reading, the way `top` counts
    /// it: a process busy on two cores is at 200%. `None` on the first
    /// reading of it.
    pub cpu: Option<f64>,
    /// CPU time used since it started.
    pub cpu_time: Duration,
    /// How long it has been running.
    pub running: Duration,
    pub info: ProcessInfo,
}

/// Turns readings into processes: a CPU share needs the CPU time of the
/// reading before.
#[derive(Debug, Default)]
pub struct Tracker {
    last: Option<LastReading>,
}

#[derive(Debug)]
struct LastReading {
    uptime: f64,
    /// Each process's CPU time, by PID and start time: a PID taken again
    /// by a new process is another process.
    ticks: HashMap<(u32, u64), u64>,
}

impl Tracker {
    /// The processes of `reading`, taken at `now`: seconds since the Unix
    /// epoch, which date the processes' starts.
    pub fn update(&mut self, reading: &Reading, now: i64) -> Vec<Process> {
        let hz = reading.ticks_per_second.max(1) as f64;
        let uptime = reading.uptime.as_secs_f64();
        // Seconds of the host's own clock since the last reading; none
        // when it went back (another machine, or one rebooted).
        let elapsed = self
            .last
            .as_ref()
            .map(|last| uptime - last.uptime)
            .filter(|elapsed| *elapsed > 0.);
        let boot = now as f64 - uptime;
        let seconds =
            |seconds: f64| Duration::try_from_secs_f64(seconds.max(0.)).unwrap_or_default();
        let processes = reading
            .processes
            .iter()
            .map(|process| {
                let memory = process.rss_pages.saturating_mul(reading.page_size);
                let started = process.started as f64 / hz;
                Process {
                    pid: process.pid,
                    name: process.name.clone(),
                    state: process.state,
                    user: process.uid.map(|uid| {
                        reading
                            .users
                            .get(&uid)
                            .cloned()
                            .unwrap_or_else(|| uid.to_string())
                    }),
                    started: (boot + started).round() as i64,
                    memory,
                    memory_percent: if reading.memory_total == 0 {
                        0.
                    } else {
                        memory as f64 * 100. / reading.memory_total as f64
                    },
                    cpu: elapsed.and_then(|elapsed| {
                        let last = self.last.as_ref()?;
                        let before = last.ticks.get(&(process.pid, process.started))?;
                        let used = process.ticks.checked_sub(*before)? as f64 / hz;
                        Some(used / elapsed * 100.)
                    }),
                    cpu_time: seconds(process.ticks as f64 / hz),
                    running: seconds(uptime - started),
                    info: process.info.clone(),
                }
            })
            .collect();
        self.last = Some(LastReading {
            uptime,
            ticks: reading
                .processes
                .iter()
                .map(|process| ((process.pid, process.started), process.ticks))
                .collect(),
        });
        processes
    }
}

/// A process's parent, and the processes it started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    /// The parent's PID, and its name when the list has it; `None` for the
    /// first process, which has none.
    pub parent: Option<(u32, Option<String>)>,
    /// The processes it started.
    pub children: usize,
    /// Those, the processes they started, and so on down.
    pub descendants: usize,
}

/// The family of the process `pid` among `processes`; `None` when it is
/// not there.
pub fn family(processes: &[Process], pid: u32) -> Option<Family> {
    let find = |pid: u32| processes.iter().find(|process| process.pid == pid);
    let parent = match find(pid)?.info.parent {
        0 => None,
        parent => Some((parent, find(parent).map(|found| found.name.clone()))),
    };
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for each in processes {
        children.entry(each.info.parent).or_default().push(each.pid);
    }
    let direct = children.get(&pid).map_or(0, Vec::len);
    // Down the tree; a PID seen twice (a list read mid-change) counts once.
    let mut seen = HashSet::from([pid]);
    let mut next = vec![pid];
    while let Some(parent) = next.pop() {
        for &child in children.get(&parent).into_iter().flatten() {
            if seen.insert(child) {
                next.push(child);
            }
        }
    }
    Some(Family {
        parent,
        children: direct,
        descendants: seen.len() - 1,
    })
}

/// What reads a process's whole command line: its arguments, each ended
/// by a NUL.
pub fn command_line_command(pid: u32) -> String {
    format!("sh -c 'cat /proc/{pid}/cmdline'")
}

/// The command line as `ps` shows it, the arguments joined by spaces;
/// `None` for a process without one (a zombie), or gone.
pub fn command_line(output: &str) -> Option<String> {
    let line = output
        .split('\0')
        .filter(|argument| !argument.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!line.trim().is_empty()).then_some(line)
}

/// What ends `pid`: SIGTERM, which lets it clean up, or with `force`
/// SIGKILL, which it cannot refuse. Says how `kill` went in an `@@status`
/// line, with its complaint before it.
pub fn end_command(pid: u32, force: bool) -> String {
    let signal = if force { "KILL" } else { "TERM" };
    format!("sh -c 'kill -{signal} {pid} 2>&1; echo @@status $?'")
}

/// How ending a process went, from what [`end_command`] printed: why not,
/// when it did not.
pub fn ended(output: &str) -> Result<(), Refusal> {
    let (said, status) = answer(output)?;
    if status == "0" {
        return Ok(());
    }
    Err(if said.contains("not permitted") {
        Refusal::NotPermitted
    } else if said.contains("No such process") {
        Refusal::Gone
    } else if said.is_empty() {
        Refusal::Status(status.to_owned())
    } else {
        Refusal::Said(said.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = "\
@@uptime
1000.50 3800.00
@@memory
2000000
@@clock
100
@@page
4096
@@users
0 root
1000 ecs-user
@@processes
0 1 (systemd) S 0 1 1 0 -1 4194560 100 0 0 0 150 80 0 0 20 0 1 0 5 172000000 3000 18446744073709551615 1 1 0 0 0 0
0 2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 0 0 0 20 0 1 0 5 0 0 18446744073709551615 0 0 0 0 0 0
1000 1479 (node) R 1 1479 1479 0 -1 4194560 100 0 0 0 4000 500 0 0 20 0 11 0 9000 900000000 30000 18446744073709551615
33 2202 (Web Content) S 1 2202 2202 0 -1 4194560 0 0 0 0 10 10 0 0 20 0 1 0 9500 1000 10 0
1001 3000 (a) b) Z 1 0 0 0 -1 4194564 0 0 0 0 0 0 0 0 20 0 1 0 9600 0 0 0
 4000 (gone) S 1 0 0 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 1 0 9700 1000 1 0
";

    fn reading(output: &str) -> Reading {
        match parse(output) {
            Parsed::Reading(reading) => *reading,
            other => panic!("not a reading: {other:?}"),
        }
    }

    #[test]
    fn stat_lines_give_the_processes_but_not_the_kernels_threads() {
        let reading = reading(OUTPUT);
        assert_eq!(reading.uptime, Duration::from_secs_f64(1000.5));
        assert_eq!(reading.memory_total, 2_048_000_000);
        assert_eq!(reading.ticks_per_second, 100);
        assert_eq!(reading.page_size, 4096);
        assert!(!reading.truncated);
        let processes = Tracker::default().update(&reading, 1_800_000_000);
        let listed: Vec<(u32, &str, ProcessState, Option<&str>)> = processes
            .iter()
            .map(|process| {
                (
                    process.pid,
                    process.name.as_str(),
                    process.state,
                    process.user.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                (1, "systemd", ProcessState::Sleeping, Some("root")),
                (1479, "node", ProcessState::Running, Some("ecs-user")),
                // A uid with no name stays a number; a name may hold spaces
                // and parentheses.
                (2202, "Web Content", ProcessState::Sleeping, Some("33")),
                (3000, "a) b", ProcessState::Zombie, Some("1001")),
                // Its status went before it could be read.
                (4000, "gone", ProcessState::Sleeping, None),
            ]
        );
        let node = &processes[1];
        assert_eq!(node.cpu_time, Duration::from_secs(45));
        assert_eq!(node.memory, 30000 * 4096);
        // Booted 1000.5 s before now, started 90 s after that.
        assert_eq!(node.started, 1_800_000_000 - 1000 + 90);
        assert_eq!(node.running, Duration::from_secs_f64(910.5));
        assert_eq!(node.info.letters, "Rsl");
    }

    #[test]
    fn a_host_with_more_processes_than_a_reading_lists_says_so() {
        let reading = reading(&format!("{OUTPUT}@@more\n"));
        assert!(reading.truncated);
        assert_eq!(reading.processes.len(), 5);
    }

    #[test]
    fn a_host_that_is_not_linux_says_what_it_is() {
        assert_eq!(
            parse("@@unsupported\nDarwin\n"),
            Parsed::Unsupported(Some("Darwin".into()))
        );
        assert_eq!(parse(""), Parsed::Unsupported(None));
    }

    fn stat(pid: u32, started: u64, ticks: u64, rss_pages: u64) -> ProcessStat {
        ProcessStat {
            pid,
            uid: Some(0),
            name: format!("p{pid}"),
            state: ProcessState::Sleeping,
            started,
            ticks,
            rss_pages,
            info: ProcessInfo::default(),
        }
    }

    fn at(uptime: f64, processes: Vec<ProcessStat>) -> Reading {
        Reading {
            uptime: Duration::from_secs_f64(uptime),
            memory_total: 1000,
            ticks_per_second: 100,
            page_size: 1,
            users: HashMap::from([(0, "root".into())]),
            processes,
            truncated: false,
        }
    }

    #[test]
    fn cpu_shares_come_from_two_readings_of_the_same_process() {
        let mut tracker = Tracker::default();
        let first = tracker.update(
            &at(
                1000.,
                vec![stat(10, 500, 1_000, 280), stat(20, 600, 50, 70)],
            ),
            1_800_000_000,
        );
        assert!(first.iter().all(|process| process.cpu.is_none()));
        assert!((first[0].memory_percent - 28.).abs() < 0.01);
        // Booted 1000 s before now, started 5 s after that.
        assert_eq!(first[0].started, 1_800_000_000 - 1000 + 5);

        // 15 s later: the first used 3 s of CPU, a fifth of a core; the
        // second is another process under the same PID.
        let second = tracker.update(
            &at(
                1015.,
                vec![stat(10, 500, 1_300, 280), stat(20, 99_000, 60, 70)],
            ),
            1_800_000_015,
        );
        assert_eq!(second[0].cpu, Some(20.));
        assert_eq!(second[1].cpu, None);

        // A clock gone back is another machine: no shares.
        let third = tracker.update(&at(5., vec![stat(10, 500, 1_400, 280)]), 1_800_000_030);
        assert_eq!(third[0].cpu, None);
    }

    #[test]
    fn the_command_survives_any_login_shell() {
        let command = command();
        let script = crate::testing::script(&command);
        assert!(!script.contains('\''));
        assert!(!script.contains('!'));
        assert!(!script.contains('\n'));
        // fish reads 「\\」 in single quotes as one backslash.
        assert!(!script.contains("\\\\"));
    }

    #[cfg(unix)]
    #[test]
    fn the_command_is_valid_sh() {
        assert!(crate::testing::sh_accepts(crate::testing::script(
            &command()
        )));
    }

    /// The script, run by this machine's `sh` against a `/proc` and an
    /// `/etc/passwd` stood in for, gives what the parser reads.
    #[cfg(unix)]
    #[test]
    fn the_script_reads_proc_with_shell_built_ins() {
        let root = crate::testing::FakeRoot::new();
        root.write("etc/passwd", "root:x:0:0:root:/root:/bin/bash\n");
        root.write("proc/uptime", "1000.50 3800.00\n");
        root.write(
            "proc/meminfo",
            "MemTotal:        2000000 kB\nMemFree: 1 kB\n",
        );
        root.write("proc/self/stat", "1 (sh) S 0\n");
        root.write(
            "proc/1/stat",
            "1 (systemd) S 0 1 1 0 -1 4194560 100 0 0 0 150 80 0 0 20 0 1 0 5 172000000 3000 0\n",
        );
        root.write(
            "proc/1/status",
            "Name:\tsystemd\nState:\tS (sleeping)\nUid:\t0\t0\t0\t0\nGid:\t0\t0\t0\t0\n",
        );
        root.write(
            "proc/2/stat",
            "2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 0 0 0 20 0 1 0 5 0 0 0\n",
        );
        root.write("proc/2/status", "Name:\tkthreadd\nUid:\t0\t0\t0\t0\n");
        root.write(
            "proc/77/stat",
            "77 (Web Content) R 1 1 1 0 -1 4194560 0 0 0 0 40 2 0 0 20 0 1 0 900 1000 25 0\n",
        );
        root.write(
            "proc/77/status",
            "Name:\tWeb Content\nUid:\t1000\t1000\t1000\t1000\n",
        );
        // A process that went between the listing and the reading.
        root.folder("proc/88");

        let script = root
            .script(&command())
            .replace("getconf CLK_TCK", "echo 100")
            .replace("getconf PAGESIZE", "echo 4096");
        let reading = reading(&crate::testing::sh(&script));
        assert_eq!(reading.memory_total, 2_048_000_000);
        let processes = Tracker::default().update(&reading, 0);
        let listed: Vec<(u32, &str, Option<&str>, Duration, u64)> = processes
            .iter()
            .map(|process| {
                (
                    process.pid,
                    process.name.as_str(),
                    process.user.as_deref(),
                    process.cpu_time,
                    process.memory,
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                (
                    1,
                    "systemd",
                    Some("root"),
                    Duration::from_secs_f64(2.3),
                    3000 * 4096
                ),
                (
                    77,
                    "Web Content",
                    Some("1000"),
                    Duration::from_secs_f64(0.42),
                    25 * 4096
                ),
            ]
        );
    }

    #[test]
    fn a_command_line_is_its_arguments_joined_by_spaces() {
        assert_eq!(command_line_command(2202), "sh -c 'cat /proc/2202/cmdline'");
        assert_eq!(
            command_line("/usr/bin/java\0-Xmx256m\0-jar\0app.jar\0").as_deref(),
            Some("/usr/bin/java -Xmx256m -jar app.jar")
        );
        // A zombie's is empty, and so is a gone process's.
        assert_eq!(command_line(""), None);
    }

    #[test]
    fn ending_a_process_says_why_it_did_not_end() {
        assert_eq!(
            end_command(2202, false),
            "sh -c 'kill -TERM 2202 2>&1; echo @@status $?'"
        );
        assert_eq!(
            end_command(2202, true),
            "sh -c 'kill -KILL 2202 2>&1; echo @@status $?'"
        );
        assert_eq!(ended("@@status 0\n"), Ok(()));
        assert_eq!(
            ended("sh: 1: kill: Operation not permitted\n@@status 2\n"),
            Err(Refusal::NotPermitted)
        );
        assert_eq!(
            ended("sh: kill: (2202) - No such process\n@@status 1\n"),
            Err(Refusal::Gone)
        );
        assert_eq!(ended("@@status 1\n"), Err(Refusal::Status("1".into())));
        assert_eq!(ended(""), Err(Refusal::NoAnswer));
    }

    #[test]
    fn ending_and_the_command_line_survive_any_login_shell() {
        for command in [end_command(1, false), command_line_command(1)] {
            let script = crate::testing::script(&command);
            assert!(!script.contains('\''));
            assert!(!script.contains('!'));
            assert!(!script.contains('\n'));
            // fish reads 「\\」 in single quotes as one backslash.
            assert!(!script.contains("\\\\"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn ending_and_the_command_line_are_valid_sh() {
        for command in [end_command(1, true), command_line_command(1)] {
            let script = crate::testing::script(&command);
            assert!(crate::testing::sh_accepts(script));
        }
    }
}
