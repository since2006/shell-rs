//! Rates and shares: how a reading moved since the one before.

use std::collections::HashMap;
use std::time::Duration;

use crate::process::ProcessState;
use crate::status::{
    CpuTimes, DiskCounters, InterfaceCounters, LoadAverage, Memory, Reading, TcpCounts,
};

/// Readings further apart than this are no base for rates: what they would
/// show is an average over minutes, not what the host is doing.
pub const STALE: Duration = Duration::from_secs(15);

/// How busy a host is: a reading, and how it moved since the one before.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub uptime: Option<Duration>,
    pub load: Option<LoadAverage>,
    pub core_count: usize,
    /// Percent busy since the reading before; `None` for the first.
    pub cpu: Option<CpuLoad>,
    pub memory: Memory,
    pub interfaces: Vec<InterfaceRate>,
    /// The interface the default route goes out of.
    pub default_route: Option<String>,
    /// `None` when the reading had none.
    pub disk_io: Option<Vec<DiskRate>>,
    pub tcp: Option<TcpCounts>,
    /// Busiest first; `None` when the reading had none.
    pub processes: Option<Vec<ProcessLoad>>,
    /// The host has more processes than a reading lists.
    pub more_processes: bool,
}

impl Snapshot {
    /// The interfaces worth a row: not loopback, and not one that never
    /// carried a byte.
    pub fn busy_interfaces(&self) -> Vec<&InterfaceRate> {
        self.interfaces
            .iter()
            .filter(|interface| !interface.idle)
            .collect()
    }

    /// The host's main interface: where the default route goes out, or
    /// else the one that carried the most.
    pub fn main_interface(&self) -> Option<&InterfaceRate> {
        let busy = self.busy_interfaces();
        busy.iter()
            .find(|interface| Some(&interface.name) == self.default_route.as_ref())
            .or_else(|| busy.iter().max_by_key(|interface| interface.bytes))
            .copied()
    }

    /// How busy the busiest disk was, `iostat`'s %util: a disk near 100% is
    /// the bottleneck, however little it moves.
    pub fn disk_busy(&self) -> Option<f64> {
        self.disk_io
            .as_ref()?
            .iter()
            .filter_map(|disk| disk.busy)
            .reduce(f64::max)
    }
}

/// Percent of the CPU time since the reading before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CpuLoad {
    pub total: f64,
    pub user: f64,
    pub system: f64,
    /// Waiting on disks: high when they are the bottleneck.
    pub iowait: f64,
    /// Taken by the hypervisor for other guests: high on an oversold VPS.
    pub steal: f64,
    /// Each core's total; empty when the cores are not the ones of the
    /// reading before.
    pub cores: Vec<f64>,
}

/// Bytes per second through a network interface since the reading before;
/// `None` for the first.
#[derive(Clone, Debug, PartialEq)]
pub struct InterfaceRate {
    pub name: String,
    pub received: Option<f64>,
    pub transmitted: Option<f64>,
    /// Bytes both ways since the interface came up.
    pub bytes: u64,
    /// Loopback, or never carried a byte: not worth a row.
    pub idle: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiskRate {
    pub name: String,
    /// Bytes per second.
    pub read: f64,
    pub written: f64,
    /// Percent of the time with I/O under way.
    pub busy: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProcessLoad {
    pub pid: u32,
    pub name: String,
    /// The owner's name, or the uid when the host has no name for it;
    /// `None` when the process went before its owner could be read.
    pub user: Option<String>,
    pub state: ProcessState,
    /// Percent of one core since the reading before, as `top` counts it:
    /// 200 is two cores' worth. `None` on the first reading of it.
    pub cpu: Option<f64>,
    /// Resident memory, in bytes.
    pub memory: u64,
    pub threads: u64,
}

/// Turns readings into snapshots. Rates need the reading before, of which
/// this keeps the counters.
#[derive(Debug, Default)]
pub(crate) struct Tracker {
    last: Option<Counters>,
}

#[derive(Debug)]
struct Counters {
    at: Duration,
    cpu: CpuTimes,
    cores: Vec<CpuTimes>,
    interfaces: Vec<InterfaceCounters>,
    disk_io: Option<Vec<DiskCounters>>,
    /// Each process's CPU ticks, by PID and start: a PID taken again by a
    /// new process is another process.
    processes: Option<HashMap<(u32, u64), u64>>,
}

impl Counters {
    fn of(reading: &Reading, at: Duration) -> Self {
        Self {
            at,
            cpu: reading.cpu,
            cores: reading.cores.clone(),
            interfaces: reading.interfaces.clone(),
            disk_io: reading.disk_io.clone(),
            processes: reading.processes.as_ref().map(|processes| {
                processes
                    .iter()
                    .map(|process| ((process.pid, process.started), process.ticks))
                    .collect()
            }),
        }
    }
}

impl Tracker {
    /// Start over: the next reading has nothing to be compared with.
    pub(crate) fn reset(&mut self) {
        self.last = None;
    }

    /// The reading taken at `at`. Its processes' memory counts in
    /// `page_size`, and their owners are named from `users`: what the
    /// readings so far said.
    pub(crate) fn update(
        &mut self,
        reading: &Reading,
        at: Duration,
        page_size: u64,
        users: &HashMap<u32, String>,
    ) -> Snapshot {
        let before = self.last.take().and_then(|last| {
            let elapsed = at.checked_sub(last.at)?;
            (!elapsed.is_zero() && elapsed <= STALE).then_some((last, elapsed.as_secs_f64()))
        });
        let snapshot = snapshot(
            reading,
            before.as_ref().map(|(last, seconds)| (last, *seconds)),
            page_size,
            users,
        );
        self.last = Some(Counters::of(reading, at));
        snapshot
    }
}

fn snapshot(
    reading: &Reading,
    before: Option<(&Counters, f64)>,
    page_size: u64,
    users: &HashMap<u32, String>,
) -> Snapshot {
    let cpu = before.and_then(|(before, _)| {
        let mut load = cpu_load(reading.cpu, before.cpu)?;
        // Per core only when the cores are the same ones as before.
        if reading.cores.len() == before.cores.len() {
            load.cores = reading
                .cores
                .iter()
                .zip(&before.cores)
                .map(|(now, then)| cpu_load(*now, *then).map_or(0., |load| load.total))
                .collect();
        }
        Some(load)
    });
    let interfaces = reading
        .interfaces
        .iter()
        .map(|interface| {
            let then = before.and_then(|(before, seconds)| {
                let then = before
                    .interfaces
                    .iter()
                    .find(|then| then.name == interface.name)?;
                Some((then, seconds))
            });
            InterfaceRate {
                name: interface.name.clone(),
                received: then
                    .and_then(|(then, seconds)| rate(interface.received, then.received, seconds)),
                transmitted: then.and_then(|(then, seconds)| {
                    rate(interface.transmitted, then.transmitted, seconds)
                }),
                bytes: interface.received.saturating_add(interface.transmitted),
                idle: interface.name == "lo"
                    || (interface.received == 0 && interface.transmitted == 0),
            }
        })
        .collect();
    let disk_io = reading.disk_io.as_ref().map(|disks| {
        disks
            .iter()
            .filter_map(|disk| {
                let (before, seconds) = before?;
                let then = before
                    .disk_io
                    .as_ref()?
                    .iter()
                    .find(|then| then.name == disk.name)?;
                // Milliseconds a second: a tenth of it is the percent.
                let busy = disk
                    .busy
                    .zip(then.busy)
                    .and_then(|(now, then)| rate(now, then, seconds))
                    .map(|milliseconds| (milliseconds / 10.).min(100.));
                Some(DiskRate {
                    name: disk.name.clone(),
                    read: rate(disk.read, then.read, seconds)?,
                    written: rate(disk.written, then.written, seconds)?,
                    busy,
                })
            })
            .collect()
    });
    let processes = reading.processes.as_ref().map(|processes| {
        let cores = reading.cores.len().max(1) as f64;
        // Every core's ticks since the reading before: a tick of each goes
        // by for each of one core's.
        let elapsed = before.and_then(|(before, _)| {
            let then = before.processes.as_ref()?;
            let ticks = reading.cpu.total().checked_sub(before.cpu.total())?;
            (ticks > 0).then_some((ticks as f64, then))
        });
        let mut loads: Vec<ProcessLoad> = processes
            .iter()
            .map(|process| ProcessLoad {
                pid: process.pid,
                name: process.name.clone(),
                user: process
                    .uid
                    .map(|uid| users.get(&uid).cloned().unwrap_or_else(|| uid.to_string())),
                state: process.state,
                cpu: elapsed.and_then(|(ticks, then)| {
                    let used = process
                        .ticks
                        .checked_sub(*then.get(&(process.pid, process.started))?)?;
                    Some(used as f64 * 100. * cores / ticks)
                }),
                memory: process.rss_pages.saturating_mul(page_size),
                threads: process.info.threads,
            })
            .collect();
        // Busiest first, then the biggest.
        loads.sort_by(|a, b| {
            b.cpu
                .unwrap_or(0.)
                .total_cmp(&a.cpu.unwrap_or(0.))
                .then(b.memory.cmp(&a.memory))
        });
        loads
    });
    Snapshot {
        uptime: reading.uptime,
        load: reading.load,
        core_count: reading.cores.len(),
        cpu,
        memory: reading.memory,
        interfaces,
        default_route: reading.default_route.clone(),
        disk_io,
        tcp: reading.tcp,
        processes,
        more_processes: reading.more_processes,
    }
}

/// A counter that went down was reset: the interface came up again, or the
/// host rebooted.
fn rate(now: u64, then: u64, seconds: f64) -> Option<f64> {
    now.checked_sub(then).map(|amount| amount as f64 / seconds)
}

/// `None` when the counters went down, which they only do across a reboot.
fn cpu_load(now: CpuTimes, then: CpuTimes) -> Option<CpuLoad> {
    let busy = now.busy().checked_sub(then.busy())?;
    let waiting = now.waiting().checked_sub(then.waiting())?;
    let total = (busy + waiting) as f64;
    if total == 0. {
        return None;
    }
    // One part may go back a little while the sums do not: the kernel's
    // iowait does, on a core gone idle.
    let part = |now: u64, then: u64| now.saturating_sub(then) as f64 * 100. / total;
    Some(CpuLoad {
        total: busy as f64 * 100. / total,
        user: part(now.user + now.nice, then.user + then.nice),
        system: part(now.system, then.system),
        iowait: part(now.iowait, then.iowait),
        steal: part(now.steal, then.steal),
        cores: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::tests::{DEBIAN, reading};

    const SECOND: Duration = Duration::from_secs(1);

    fn users() -> HashMap<u32, String> {
        HashMap::from([(0, "root".into()), (33, "www-data".into())])
    }

    #[test]
    fn rates_come_from_the_reading_before() {
        let mut tracker = Tracker::default();
        let first = reading(DEBIAN);
        let snapshot = tracker.update(&first, SECOND, 4096, &users());
        assert_eq!(snapshot.cpu, None);
        assert_eq!(
            snapshot.main_interface().map(|i| i.name.as_str()),
            Some("eth0")
        );
        assert_eq!(snapshot.main_interface().and_then(|i| i.received), None);
        assert_eq!(snapshot.disk_io, Some(Vec::new()));
        let processes = snapshot.processes.expect("listed");
        assert!(processes.iter().all(|process| process.cpu.is_none()));

        // 25 busy ticks of 100 in 2 seconds, of which 5 stolen; 5 more
        // waiting on disks; 4 KB in; 2 MB written, the disk busy 700 ms;
        // php-fpm took 50 of the core's 100 ticks.
        let mut second = first.clone();
        second.cpu.user += 20;
        second.cpu.idle += 70;
        second.cpu.iowait += 5;
        second.cpu.steal += 5;
        second.cores = vec![second.cpu];
        second.interfaces[1].received += 4096;
        let disk = &mut second.disk_io.as_mut().unwrap()[0];
        disk.written += 2 * 1024 * 1024;
        disk.busy = disk.busy.map(|busy| busy + 700);
        second.processes.as_mut().unwrap()[1].ticks += 50;
        let snapshot = tracker.update(&second, 3 * SECOND, 4096, &users());
        let cpu = snapshot.cpu.clone().expect("against the first reading");
        assert_eq!(
            cpu,
            CpuLoad {
                total: 25.,
                user: 20.,
                system: 0.,
                iowait: 5.,
                steal: 5.,
                cores: vec![25.],
            }
        );
        let main = snapshot.main_interface().expect("eth0");
        assert_eq!((main.received, main.transmitted), (Some(2048.), Some(0.)));
        assert_eq!(
            snapshot.disk_io.as_ref().and_then(|disks| disks.first()),
            Some(&DiskRate {
                name: "vda".into(),
                read: 0.,
                written: 1024. * 1024.,
                busy: Some(35.),
            })
        );
        assert_eq!(snapshot.disk_busy(), Some(35.));
        let busiest = &snapshot.processes.expect("listed")[0];
        assert_eq!(
            busiest,
            &ProcessLoad {
                pid: 4242,
                name: "php-fpm: pool (www)".into(),
                user: Some("www-data".into()),
                state: ProcessState::Running,
                cpu: Some(50.),
                memory: 5000 * 4096,
                threads: 4,
            }
        );

        // Across a reboot, or long after: no rates.
        let mut rebooted = first.clone();
        rebooted.cpu.user = 1;
        let snapshot = tracker.update(&rebooted, 4 * SECOND, 4096, &users());
        assert_eq!(snapshot.cpu, None);
        assert_eq!(
            tracker.update(&second, 60 * SECOND, 4096, &users()).cpu,
            None
        );
    }

    #[test]
    fn a_pid_taken_again_is_another_process() {
        let mut tracker = Tracker::default();
        let first = reading(DEBIAN);
        tracker.update(&first, SECOND, 4096, &users());
        let mut second = first.clone();
        second.cpu.user += 100;
        let php = &mut second.processes.as_mut().unwrap()[1];
        php.started += 1;
        php.ticks += 50;
        let snapshot = tracker.update(&second, 3 * SECOND, 4096, &users());
        let processes = snapshot.processes.expect("listed");
        let php = processes.iter().find(|p| p.pid == 4242).expect("php-fpm");
        assert_eq!(php.cpu, None);
    }

    #[test]
    fn a_core_gone_idle_may_take_back_some_iowait() {
        let then = CpuTimes {
            user: 100,
            idle: 1000,
            iowait: 50,
            ..CpuTimes::default()
        };
        let now = CpuTimes {
            user: 110,
            idle: 1100,
            iowait: 48,
            ..CpuTimes::default()
        };
        let load = cpu_load(now, then).expect("the sums went up");
        assert_eq!(load.iowait, 0.);
        assert!((load.total - 10. / 108. * 100.).abs() < 1e-9);
    }

    #[test]
    fn the_main_interface_is_the_default_routes_or_else_the_busiest() {
        let interface = |name: &str, bytes: u64| InterfaceRate {
            name: name.into(),
            received: None,
            transmitted: None,
            bytes,
            idle: name == "lo" || bytes == 0,
        };
        let mut snapshot = Snapshot {
            uptime: None,
            load: None,
            core_count: 1,
            cpu: None,
            memory: Memory::default(),
            interfaces: vec![
                interface("lo", 900),
                interface("docker0", 5000),
                interface("eth0", 3000),
                interface("wg0", 0),
            ],
            default_route: Some("eth0".into()),
            disk_io: None,
            tcp: None,
            processes: None,
            more_processes: false,
        };
        let names = |snapshot: &Snapshot| {
            snapshot
                .busy_interfaces()
                .iter()
                .map(|interface| interface.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&snapshot), ["docker0", "eth0"]);
        assert_eq!(snapshot.main_interface().unwrap().name, "eth0");
        // No default route, or one through an interface not worth a row.
        snapshot.default_route = Some("wg0".into());
        assert_eq!(snapshot.main_interface().unwrap().name, "docker0");
        snapshot.default_route = None;
        assert_eq!(snapshot.main_interface().unwrap().name, "docker0");
        assert_eq!(snapshot.disk_busy(), None);
    }

    #[test]
    fn a_process_list_is_busiest_first_then_biggest() {
        let mut tracker = Tracker::default();
        let reading = reading(DEBIAN);
        let snapshot = tracker.update(&reading, SECOND, 4096, &HashMap::new());
        let processes = snapshot.processes.expect("listed");
        // No shares yet: php-fpm's 5000 pages before systemd's 3000.
        let pids: Vec<_> = processes.iter().map(|process| process.pid).collect();
        assert_eq!(pids, [4242, 1]);
        // A uid the host has no name for stays a number.
        assert_eq!(processes[0].user.as_deref(), Some("33"));
    }
}
