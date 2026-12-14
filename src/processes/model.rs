//! How 进程管理 sorts and searches the list, and what a process's details
//! say of its family. What the host is asked and what its answers say is
//! the monitor core's (`shellrs_monitor::processes`).

use std::collections::{HashMap, HashSet};

use gpui_kit::SharedString;
pub use shellrs_monitor::ProcessState;
pub use shellrs_monitor::processes::Process;

use crate::i18n::t;

/// A process state's name, as the list and the details show it.
pub trait StateLabel {
    fn label(self) -> SharedString;
}

impl StateLabel for ProcessState {
    fn label(self) -> SharedString {
        match self {
            ProcessState::Running => t!("processes.state.running"),
            ProcessState::Sleeping => t!("processes.state.sleeping"),
            ProcessState::Uninterruptible => t!("processes.state.uninterruptible"),
            ProcessState::Stopped => t!("processes.state.stopped"),
            ProcessState::Zombie => t!("processes.state.zombie"),
            ProcessState::Idle => t!("processes.state.idle"),
            ProcessState::Other => t!("processes.state.misc"),
        }
    }
}

/// A process with what its details say about its family.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessDetails {
    pub process: Process,
    /// The parent: 「systemd (1)」, or 「PID 1」 when the list does not have
    /// it; `None` for the first process, which has none.
    pub parent: Option<String>,
    /// The processes it started.
    pub children: usize,
    /// Those, the processes they started, and so on down.
    pub descendants: usize,
}

/// What the search looks in, lowercased.
fn haystack(process: &Process) -> String {
    format!(
        "{} {} {}",
        process.name,
        process.pid,
        process.user.as_deref().unwrap_or_default()
    )
    .to_lowercase()
}

/// The host's processes at one reading, with what changed since the last.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    processes: Vec<Process>,
    /// Lowercased, beside each process.
    haystacks: Vec<String>,
    truncated: bool,
}

impl Snapshot {
    /// The processes of a reading, and whether the host had more than it
    /// listed.
    pub fn new(processes: Vec<Process>, truncated: bool) -> Self {
        Self {
            haystacks: processes.iter().map(haystack).collect(),
            processes,
            truncated,
        }
    }

    pub fn processes(&self) -> &[Process] {
        &self.processes
    }

    pub fn process(&self, pid: u32) -> Option<&Process> {
        self.processes.iter().find(|process| process.pid == pid)
    }

    /// A process with its parent named and its children counted, from
    /// the list.
    pub fn details(&self, pid: u32) -> Option<ProcessDetails> {
        let process = self.process(pid)?.clone();
        let parent = match process.info.parent {
            0 => None,
            parent => Some(match self.process(parent) {
                Some(found) => format!("{} ({parent})", found.name),
                None => format!("PID {parent}"),
            }),
        };
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for each in &self.processes {
            children.entry(each.info.parent).or_default().push(each.pid);
        }
        let direct = children.get(&pid).map_or(0, Vec::len);
        // Down the tree; a PID seen twice (a list read mid-change) counts
        // once.
        let mut seen = HashSet::from([pid]);
        let mut next = vec![pid];
        while let Some(parent) = next.pop() {
            for &child in children.get(&parent).into_iter().flatten() {
                if seen.insert(child) {
                    next.push(child);
                }
            }
        }
        Some(ProcessDetails {
            process,
            parent,
            children: direct,
            descendants: seen.len() - 1,
        })
    }

    /// Whether the host has more processes than the reading listed.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The processes `query` finds in their name, PID or user, ignoring
    /// case, in `order`: by their place in `processes()`.
    pub fn listed(&self, query: &str, order: Order) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let mut listed: Vec<usize> = self
            .haystacks
            .iter()
            .enumerate()
            .filter(|(_, haystack)| query.is_empty() || haystack.contains(&query))
            .map(|(index, _)| index)
            .collect();
        listed.sort_by(|&a, &b| order.compare(&self.processes[a], &self.processes[b]));
        listed
    }
}

/// What the list is sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProcessSort {
    #[default]
    Memory,
    Cpu,
}

/// What the list is sorted by, and which way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub by: ProcessSort,
    /// The most first.
    pub descending: bool,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            by: ProcessSort::Memory,
            descending: true,
        }
    }
}

impl Order {
    /// Sort by `by`, the most first; by the same again, the other way.
    pub fn toggle(self, by: ProcessSort) -> Self {
        Self {
            by,
            descending: self.by != by || !self.descending,
        }
    }

    fn compare(self, a: &Process, b: &Process) -> std::cmp::Ordering {
        // A CPU share not known yet goes below every known one.
        let cpu = |process: &Process| process.cpu.unwrap_or(-1.);
        let ordering = match self.by {
            ProcessSort::Memory => a.memory.cmp(&b.memory).then(cpu(a).total_cmp(&cpu(b))),
            ProcessSort::Cpu => cpu(a).total_cmp(&cpu(b)).then(a.memory.cmp(&b.memory)),
        };
        let ordering = if self.descending {
            ordering.reverse()
        } else {
            ordering
        };
        ordering.then(a.pid.cmp(&b.pid))
    }
}

/// 「2026-09-15 17:53:54」, in this computer's time zone.
pub fn format_started(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use shellrs_monitor::ProcessInfo;

    use super::*;

    fn process(pid: u32, name: &str, cpu: Option<f64>, memory: u64) -> Process {
        Process {
            pid,
            name: name.into(),
            state: ProcessState::Sleeping,
            user: Some("root".into()),
            started: 0,
            memory,
            memory_percent: 0.,
            cpu,
            cpu_time: Duration::ZERO,
            running: Duration::ZERO,
            info: ProcessInfo::default(),
        }
    }

    #[test]
    fn the_list_sorts_by_memory_or_cpu_either_way_and_searches() {
        let snapshot = Snapshot::new(
            vec![
                process(1, "systemd", Some(0.), 100),
                process(10, "java", Some(1.), 500),
                process(20, "node", Some(50.), 200),
                // New: its share is not known yet.
                process(30, "sshd", None, 300),
            ],
            false,
        );
        let names = |listed: Vec<usize>| -> Vec<&str> {
            listed
                .into_iter()
                .map(|index| snapshot.processes()[index].name.as_str())
                .collect()
        };
        let memory = Order::default();
        assert_eq!(
            names(snapshot.listed("", memory)),
            ["java", "sshd", "node", "systemd"]
        );
        let cpu = memory.toggle(ProcessSort::Cpu);
        assert_eq!(
            cpu,
            Order {
                by: ProcessSort::Cpu,
                descending: true
            }
        );
        // sshd's share is not known yet, so it goes last.
        assert_eq!(
            names(snapshot.listed("", cpu)),
            ["node", "java", "systemd", "sshd"]
        );
        let least = cpu.toggle(ProcessSort::Cpu);
        assert!(!least.descending);
        assert_eq!(
            names(snapshot.listed("", least)),
            ["sshd", "systemd", "java", "node"]
        );
        assert!(least.toggle(ProcessSort::Memory).descending);

        assert_eq!(names(snapshot.listed(" JAVA ", memory)), ["java"]);
        assert_eq!(names(snapshot.listed("20", memory)), ["node"]);
        assert_eq!(snapshot.listed("root", memory).len(), 4);
        assert!(snapshot.listed("nginx", memory).is_empty());
    }

    #[test]
    fn details_name_the_parent_and_count_the_children_and_theirs() {
        let child = |pid: u32, name: &str, parent: u32| {
            let mut process = process(pid, name, None, 10);
            process.info.parent = parent;
            process
        };
        let snapshot = Snapshot::new(
            vec![
                child(1, "systemd", 0),
                child(500, "sshd", 1),
                child(600, "sshd", 500),
                child(601, "bash", 600),
                child(602, "vim", 601),
                // Its parent is a kernel thread, which the list leaves out.
                child(700, "kworker-ish", 2),
            ],
            false,
        );
        let details = snapshot.details(500).expect("sshd");
        assert_eq!(details.parent.as_deref(), Some("systemd (1)"));
        assert_eq!((details.children, details.descendants), (1, 3));
        assert_eq!(snapshot.details(1).expect("systemd").parent, None);
        assert_eq!(
            snapshot.details(700).expect("700").parent.as_deref(),
            Some("PID 2")
        );
        assert_eq!(snapshot.details(1).expect("systemd").descendants, 4);
        assert_eq!(snapshot.details(42), None);
    }
}
