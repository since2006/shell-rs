//! 进程管理: every process a Linux host runs, read with the desktop's own
//! command over the terminal's connection (`Connection::exec`), its command
//! line, and ending it.

use std::sync::{Arc, Mutex, MutexGuard};

use shellrs_monitor::processes::{self, Parsed, Process, Tracker};

use crate::refusal::{HostRefusal, refusal};
use crate::status::ProcessState;

/// A process as the list shows it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HostProcess {
    pub pid: u32,
    pub name: String,
    pub state: ProcessState,
    /// The owner's name, or the uid where the host has no name for it;
    /// `None` when the process went before its owner could be read.
    pub user: Option<String>,
    /// Resident memory, in bytes.
    pub memory: u64,
    /// Percent of the host's.
    pub memory_percent: f64,
    /// Its share of one core since the reading before, as `top` counts it:
    /// busy on two cores is 200. `None` for the first reading of it.
    pub cpu: Option<f64>,
}

impl From<&Process> for HostProcess {
    fn from(process: &Process) -> Self {
        Self {
            pid: process.pid,
            name: process.name.clone(),
            state: process.state.into(),
            user: process.user.clone(),
            memory: process.memory,
            memory_percent: process.memory_percent,
            cpu: process.cpu,
        }
    }
}

/// What a process's details say besides its line in the list.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ProcessDetails {
    pub process: HostProcess,
    /// The parent's PID, and its name when the list has it; `None` for the
    /// first process, which has none.
    pub parent: Option<u32>,
    pub parent_name: Option<String>,
    /// The processes it started, and with those they started and so on.
    pub children: u32,
    pub descendants: u32,
    /// `ps`'s state letters: 「Ssl」.
    pub letters: String,
    /// When it started, in seconds since 1970.
    pub started: i64,
    pub running_seconds: u64,
    /// CPU time used since it started, in seconds.
    pub cpu_seconds: u64,
    /// The controlling terminal: 「pts/0」.
    pub terminal: Option<String>,
    pub priority: i64,
    pub nice: i64,
    pub threads: u64,
    /// In bytes.
    pub virtual_memory: u64,
}

/// What a reading's output came to.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum ProcessReading {
    Processes {
        processes: Vec<HostProcess>,
        /// The host has more than a reading lists
        /// ([`status_process_limit`](crate::status_process_limit)).
        truncated: bool,
    },
    /// Not a Linux host: `uname -s` when it has one, 「Darwin」.
    Unsupported { system: Option<String> },
}

/// What 进程管理 runs on the host for a reading.
#[uniffi::export]
pub fn processes_command() -> String {
    processes::command()
}

/// One host's processes, reading after reading: a share of the CPU needs
/// the reading before. One for each connection, as another may be another
/// machine.
#[derive(uniffi::Object)]
pub struct ProcessReader {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    tracker: Tracker,
    processes: Vec<Process>,
}

impl ProcessReader {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[uniffi::export]
impl ProcessReader {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::default(),
        })
    }

    /// What [`processes_command`] printed, at `now`, seconds since 1970.
    /// Some hundreds of KB: call it off the main thread.
    pub fn read(&self, output: Vec<u8>, now: i64) -> ProcessReading {
        match processes::parse(&String::from_utf8_lossy(&output)) {
            Parsed::Reading(reading) => {
                let mut state = self.lock();
                state.processes = state.tracker.update(&reading, now);
                ProcessReading::Processes {
                    processes: state.processes.iter().map(Into::into).collect(),
                    truncated: reading.truncated,
                }
            }
            Parsed::Unsupported(system) => ProcessReading::Unsupported { system },
        }
    }

    /// The details of a process of the last reading; `None` once it is
    /// gone.
    pub fn details(&self, pid: u32) -> Option<ProcessDetails> {
        let state = self.lock();
        let family = processes::family(&state.processes, pid)?;
        let process = state.processes.iter().find(|each| each.pid == pid)?;
        let (parent, parent_name) = match family.parent {
            Some((parent, name)) => (Some(parent), name),
            None => (None, None),
        };
        let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        Some(ProcessDetails {
            process: process.into(),
            parent,
            parent_name,
            children: count(family.children),
            descendants: count(family.descendants),
            letters: process.info.letters.clone(),
            started: process.started,
            running_seconds: process.running.as_secs(),
            cpu_seconds: process.cpu_time.as_secs(),
            terminal: process.info.terminal.clone(),
            priority: process.info.priority,
            nice: process.info.nice,
            threads: process.info.threads,
            virtual_memory: process.info.virtual_memory,
        })
    }
}

/// What reads a process's whole command line, for [`parse_command_line`].
#[uniffi::export]
pub fn command_line_command(pid: u32) -> String {
    processes::command_line_command(pid)
}

/// The command line as `ps` shows it; `None` for a process without one (a
/// zombie), or gone.
#[uniffi::export]
pub fn parse_command_line(output: Vec<u8>) -> Option<String> {
    processes::command_line(&String::from_utf8_lossy(&output))
}

/// What ends `pid`: SIGTERM, which lets it clean up, or with `force`
/// SIGKILL, which it cannot refuse. What it prints goes to
/// [`end_process_refusal`].
#[uniffi::export]
pub fn end_process_command(pid: u32, force: bool) -> String {
    processes::end_command(pid, force)
}

/// Why [`end_process_command`] did not do it, from what it printed; `None`
/// when it did.
#[uniffi::export]
pub fn end_process_refusal(output: Vec<u8>) -> Option<HostRefusal> {
    refusal(processes::ended(&String::from_utf8_lossy(&output)))
}
