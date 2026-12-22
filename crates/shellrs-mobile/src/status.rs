//! 状态: what a host is asked about how busy it is, and what its answers
//! say. The monitor core (`shellrs-monitor`) behind the interface, the same
//! reading the desktop's 系统监控 takes.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use shellrs_monitor as monitor;

/// What a reading asks for besides the load, which every reading does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct StatusParts {
    /// Host name, system, kernel, CPU model and page size: once per
    /// connection.
    pub system: bool,
    /// The mounted disks: every half minute.
    pub disks: bool,
    /// TCP, the users and the processes: while the details are shown.
    pub details: bool,
    /// systemd's failed units: every half minute while the details are
    /// shown.
    pub services: bool,
}

impl From<monitor::Parts> for StatusParts {
    fn from(parts: monitor::Parts) -> Self {
        Self {
            system: parts.system,
            disks: parts.disks,
            details: parts.details,
            services: parts.services,
        }
    }
}

impl From<StatusParts> for monitor::Parts {
    fn from(parts: StatusParts) -> Self {
        Self {
            system: parts.system,
            disks: parts.disks,
            details: parts.details,
            services: parts.services,
        }
    }
}

/// A reading to take: run `command` with [`Connection::exec`], and hand
/// what it printed to [`StatusReader::read`] with `parts`.
///
/// [`Connection::exec`]: crate::Connection::exec
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct StatusRequest {
    pub parts: StatusParts,
    pub command: String,
}

/// What a reading's output came to.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum StatusOutcome {
    /// Read: [`StatusReader::status`] has it.
    Read,
    /// Not a Linux host: `uname -s` when it has one, 「Darwin」. Asking
    /// again will not change it.
    Unsupported { system: Option<String> },
}

/// What the readings of a host so far say.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HostStatus {
    /// Read once per connection; kept across one, until read again.
    pub system: Option<HostSystem>,
    /// The last reading, with its rates.
    pub snapshot: Option<HostSnapshot>,
    /// Read every half minute.
    pub disks: Option<Vec<DiskUsage>>,
    /// Read with the details; `None` until then, and where there is no
    /// systemd.
    pub failed_units: Option<Vec<String>>,
    /// This connection's last three minutes, oldest first.
    pub history: Vec<StatusPoint>,
}

/// What does not change while connected.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HostSystem {
    pub host_name: String,
    pub arch: String,
    /// The distribution's own name: 「Debian GNU/Linux 12 (bookworm)」.
    pub os: String,
    pub kernel: String,
    pub cpu_model: String,
    /// Bytes per memory page, which a process's memory counts in.
    pub page_size: Option<u64>,
}

/// A reading, and how it moved since the one before.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HostSnapshot {
    /// Time since boot, in seconds.
    pub uptime_seconds: Option<u64>,
    pub load: Option<LoadAverage>,
    pub core_count: u32,
    /// `None` for a reading with nothing to compare with: the first of a
    /// connection, or one long after the last.
    pub cpu: Option<CpuLoad>,
    pub memory: MemoryUsage,
    /// Every interface, loopback and idle ones included.
    pub interfaces: Vec<InterfaceRate>,
    /// The host's main interface, one of `interfaces`: where the default
    /// route goes out, or else the busy one that carried the most.
    pub main_interface: Option<InterfaceRate>,
    /// The whole disks' rates; `None` until two readings had them.
    pub disk_io: Option<Vec<DiskRate>>,
    /// The busiest whole disk's share of the time with I/O under way.
    pub disk_busy: Option<f64>,
    /// With the details.
    pub tcp: Option<TcpCounts>,
    /// With the details: the busiest first, then the biggest.
    pub processes: Option<Vec<ProcessLoad>>,
    /// Whether the host has more processes than a reading lists:
    /// [`status_process_limit`].
    pub more_processes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct LoadAverage {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
    /// Running now, of all the tasks there are.
    pub running: Option<u64>,
    pub tasks: Option<u64>,
}

/// Percent busy since the reading before.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CpuLoad {
    pub total: f64,
    pub user: f64,
    pub system: f64,
    /// Idle while waiting on the disks.
    pub iowait: f64,
    /// Taken by the hypervisor for other machines.
    pub steal: f64,
    /// Each core's total.
    pub cores: Vec<f64>,
}

/// In bytes, and the shares as percent.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct MemoryUsage {
    pub total: u64,
    /// What programs could still have without swapping.
    pub available: u64,
    pub free: u64,
    pub buffers: u64,
    pub cached: u64,
    pub used: u64,
    pub percent: f64,
    pub swap_total: u64,
    pub swap_free: u64,
    pub swap_used: u64,
    pub swap_percent: f64,
}

/// Bytes per second through a network interface since the reading before;
/// `None` for the first.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct InterfaceRate {
    pub name: String,
    pub received: Option<f64>,
    pub transmitted: Option<f64>,
    /// Bytes both ways since the interface came up.
    pub bytes: u64,
    /// Loopback, or never carried a byte: not worth a row.
    pub idle: bool,
}

/// A mounted file system, in bytes.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DiskUsage {
    pub mount: String,
    pub total: u64,
    pub used: u64,
    pub available: u64,
    /// As `df` counts it: of the space ordinary users can have, which
    /// leaves out what is reserved for root.
    pub percent: f64,
}

/// A whole disk's bytes per second since the reading before.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DiskRate {
    pub name: String,
    pub read: f64,
    pub written: f64,
    /// Its share of the time with I/O under way, `iostat`'s %util.
    pub busy: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct TcpCounts {
    pub established: Option<u64>,
    pub time_wait: Option<u64>,
    /// Every TCP socket open, listening ones included.
    pub in_use: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ProcessLoad {
    pub pid: u32,
    pub name: String,
    /// The owner's name, or the uid where the host has no name for it;
    /// `None` when the process went before its owner could be read.
    pub user: Option<String>,
    pub state: ProcessState,
    /// Its share of one core since the reading before, as `top` counts it:
    /// busy on two cores is 200. `None` for the first reading of it.
    pub cpu: Option<f64>,
    /// Resident memory, in bytes.
    pub memory: u64,
    pub threads: u64,
}

/// A process's state, from the letter `ps` shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ProcessState {
    Running,
    Sleeping,
    /// Waiting on the disk or the like, deaf to signals meanwhile.
    Uninterruptible,
    Stopped,
    Zombie,
    /// A kernel worker with nothing to do.
    Idle,
    Other,
}

/// A moment of the charts.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct StatusPoint {
    /// When it was read, as the app said: [`StatusReader::read`]'s `now_ms`.
    pub at_ms: u64,
    /// Percent busy; `None` for a reading with nothing to compare with.
    pub cpu: Option<f64>,
    /// Percent used.
    pub memory: f64,
    /// Bytes per second through the main interface.
    pub received: Option<f64>,
    pub transmitted: Option<f64>,
}

/// How hard a resource is worked: what its colour says, the same in every
/// app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LoadLevel {
    Normal,
    /// From 70%.
    High,
    /// From 90%: shown with a warning sign too, not by colour alone.
    Critical,
}

/// The level of a share in percent.
#[uniffi::export]
pub fn load_level(percent: f64) -> LoadLevel {
    monitor::Level::of(percent).into()
}

impl From<monitor::Level> for LoadLevel {
    fn from(level: monitor::Level) -> Self {
        match level {
            monitor::Level::Normal => Self::Normal,
            monitor::Level::High => Self::High,
            monitor::Level::Critical => Self::Critical,
        }
    }
}

/// The most processes a reading lists; a host with more says so in
/// [`HostSnapshot::more_processes`].
#[uniffi::export]
pub fn status_process_limit() -> u32 {
    monitor::PROCESS_LIMIT as u32
}

/// One host's readings, on one connection after another: what to ask for
/// next, and what the answers so far say.
///
/// Every few seconds the app runs [`request`](Self::request)'s command on
/// a connection to the host and hands what it printed to
/// [`read`](Self::read), then shows [`status`](Self::status). Times are
/// the app's own, in milliseconds since any moment it chose, the same for
/// every call: the time since 1970 will do. On a new connection
/// [`reset`](Self::reset) it.
#[derive(uniffi::Object)]
pub struct StatusReader {
    reader: Mutex<monitor::StatusReader>,
}

impl StatusReader {
    fn lock(&self) -> MutexGuard<'_, monitor::StatusReader> {
        self.reader
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[uniffi::export]
impl StatusReader {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            reader: Mutex::new(monitor::StatusReader::new()),
        })
    }

    /// A new connection: the next reading asks for everything again, as
    /// the host may have changed meanwhile, or be another one at the
    /// address, and rates and the history start over. What was read stays
    /// in [`status`](Self::status) until read again.
    pub fn reset(&self) {
        self.lock().reset();
    }

    /// Whether the readings take the details too: TCP, the processes and
    /// the failed units. Turned on, the next reading asks for all of them.
    pub fn set_details(&self, shown: bool) {
        self.lock().set_details(shown);
    }

    /// The reading to take at `now_ms`.
    pub fn request(&self, now_ms: u64) -> StatusRequest {
        let request = self.lock().request(Duration::from_millis(now_ms));
        StatusRequest {
            parts: request.parts.into(),
            command: request.command,
        }
    }

    /// What the command of a request for `parts` printed, at `now_ms`.
    /// With the details it parses some hundreds of KB: call it off the main
    /// thread.
    pub fn read(&self, parts: StatusParts, output: Vec<u8>, now_ms: u64) -> StatusOutcome {
        let output = String::from_utf8_lossy(&output);
        match self
            .lock()
            .read(parts.into(), &output, Duration::from_millis(now_ms))
        {
            monitor::Outcome::Read => StatusOutcome::Read,
            monitor::Outcome::Unsupported(system) => StatusOutcome::Unsupported { system },
        }
    }

    /// What the readings so far say.
    pub fn status(&self) -> HostStatus {
        let reader = self.lock();
        HostStatus {
            system: reader.system().map(host_system),
            snapshot: reader.snapshot().map(host_snapshot),
            disks: reader
                .disks()
                .map(|disks| disks.iter().map(disk_usage).collect()),
            failed_units: reader.failed_units().map(<[String]>::to_vec),
            history: reader.history().iter().map(point).collect(),
        }
    }
}

fn host_system(system: &monitor::SystemInfo) -> HostSystem {
    HostSystem {
        host_name: system.host_name.clone(),
        arch: system.arch.clone(),
        os: system.os.clone(),
        kernel: system.kernel.clone(),
        cpu_model: system.cpu_model.clone(),
        page_size: system.page_size,
    }
}

fn host_snapshot(snapshot: &monitor::Snapshot) -> HostSnapshot {
    let memory = &snapshot.memory;
    HostSnapshot {
        uptime_seconds: snapshot.uptime.map(|uptime| uptime.as_secs()),
        load: snapshot.load.map(|load| LoadAverage {
            one: load.one,
            five: load.five,
            fifteen: load.fifteen,
            running: load.running,
            tasks: load.tasks,
        }),
        core_count: u32::try_from(snapshot.core_count).unwrap_or(u32::MAX),
        cpu: snapshot.cpu.as_ref().map(|cpu| CpuLoad {
            total: cpu.total,
            user: cpu.user,
            system: cpu.system,
            iowait: cpu.iowait,
            steal: cpu.steal,
            cores: cpu.cores.clone(),
        }),
        memory: MemoryUsage {
            total: memory.total,
            available: memory.available,
            free: memory.free,
            buffers: memory.buffers,
            cached: memory.cached,
            used: memory.used(),
            percent: memory.percent(),
            swap_total: memory.swap_total,
            swap_free: memory.swap_free,
            swap_used: memory.swap_used(),
            swap_percent: memory.swap_percent(),
        },
        interfaces: snapshot.interfaces.iter().map(interface_rate).collect(),
        main_interface: snapshot.main_interface().map(interface_rate),
        disk_io: snapshot.disk_io.as_ref().map(|disks| {
            disks
                .iter()
                .map(|disk| DiskRate {
                    name: disk.name.clone(),
                    read: disk.read,
                    written: disk.written,
                    busy: disk.busy,
                })
                .collect()
        }),
        disk_busy: snapshot.disk_busy(),
        tcp: snapshot.tcp.map(|tcp| TcpCounts {
            established: tcp.established,
            time_wait: tcp.time_wait,
            in_use: tcp.in_use,
        }),
        processes: snapshot.processes.as_ref().map(|processes| {
            processes
                .iter()
                .map(|process| ProcessLoad {
                    pid: process.pid,
                    name: process.name.clone(),
                    user: process.user.clone(),
                    state: process.state.into(),
                    cpu: process.cpu,
                    memory: process.memory,
                    threads: process.threads,
                })
                .collect()
        }),
        more_processes: snapshot.more_processes,
    }
}

impl From<monitor::ProcessState> for ProcessState {
    fn from(state: monitor::ProcessState) -> Self {
        match state {
            monitor::ProcessState::Running => ProcessState::Running,
            monitor::ProcessState::Sleeping => ProcessState::Sleeping,
            monitor::ProcessState::Uninterruptible => ProcessState::Uninterruptible,
            monitor::ProcessState::Stopped => ProcessState::Stopped,
            monitor::ProcessState::Zombie => ProcessState::Zombie,
            monitor::ProcessState::Idle => ProcessState::Idle,
            monitor::ProcessState::Other => ProcessState::Other,
        }
    }
}

fn interface_rate(interface: &monitor::InterfaceRate) -> InterfaceRate {
    InterfaceRate {
        name: interface.name.clone(),
        received: interface.received,
        transmitted: interface.transmitted,
        bytes: interface.bytes,
        idle: interface.idle,
    }
}

fn disk_usage(disk: &monitor::DiskUsage) -> DiskUsage {
    DiskUsage {
        mount: disk.mount.clone(),
        total: disk.total,
        used: disk.used,
        available: disk.available,
        percent: disk.percent(),
    }
}

fn point(point: &monitor::Point) -> StatusPoint {
    StatusPoint {
        at_ms: u64::try_from(point.at.as_millis()).unwrap_or(u64::MAX),
        cpu: point.cpu,
        memory: point.memory,
        received: point.received,
        transmitted: point.transmitted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_the_cores() {
        assert_eq!(load_level(69.9), LoadLevel::Normal);
        assert_eq!(load_level(70.), LoadLevel::High);
        assert_eq!(load_level(90.), LoadLevel::Critical);
        assert_eq!(status_process_limit(), 2500);
    }

    #[test]
    fn parts_go_both_ways() {
        let parts = StatusParts {
            system: true,
            disks: false,
            details: true,
            services: false,
        };
        assert_eq!(StatusParts::from(monitor::Parts::from(parts)), parts);
    }
}
