//! What to read when, and what the readings add up to.

use std::collections::HashMap;
use std::time::Duration;

use crate::status::{self, DiskUsage, Parsed, Parts, SystemInfo};
use crate::tracker::{Snapshot, Tracker};

/// How often the parts that change slowly are read: the disks, and the
/// failed units while the details are shown.
pub const SLOW_PARTS: Duration = Duration::from_secs(30);

/// How far back [`StatusReader::history`] goes.
pub const HISTORY: Duration = Duration::from_secs(180);

/// A reading to take: what it asks for, and the command that does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub parts: Parts,
    pub command: String,
}

/// What a reading's output came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Read,
    /// Not a Linux host: `uname -s` when it has one, 「Darwin」. Asking
    /// again will not change it.
    Unsupported(Option<String>),
}

/// A moment of the charts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub at: Duration,
    /// Percent busy; `None` for a reading with nothing to compare with.
    pub cpu: Option<f64>,
    /// Percent used.
    pub memory: f64,
    /// Bytes per second through the main interface.
    pub received: Option<f64>,
    pub transmitted: Option<f64>,
}

/// One host's readings, on one connection after another: what to ask for
/// next, and what the answers so far say.
///
/// The app runs [`request`](Self::request)'s command on a connection to
/// the host every few seconds and hands what it printed to
/// [`read`](Self::read). Times are the app's own: any steady clock, as
/// time since a moment it chose, the same for every call. What the host
/// says once per connection, its system, is read again after
/// [`reset`](Self::reset); the disks every [`SLOW_PARTS`]; the details
/// only while [`set_details`](Self::set_details) has them shown.
#[derive(Debug, Default)]
pub struct StatusReader {
    details: bool,
    tracker: Tracker,
    /// Whether this connection has read the system yet.
    system_read: bool,
    system: Option<SystemInfo>,
    /// The details' user names, for the processes' owners.
    users: HashMap<u32, String>,
    snapshot: Option<Snapshot>,
    disks: Option<Vec<DiskUsage>>,
    disks_read: Option<Duration>,
    failed_units: Option<Vec<String>>,
    services_read: Option<Duration>,
    history: Vec<Point>,
}

impl StatusReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new connection: the next reading asks for everything again, as the
    /// host may have changed meanwhile, or be another one at the address,
    /// and rates and the history start over. What was read stays to be
    /// shown until read again.
    pub fn reset(&mut self) {
        self.tracker.reset();
        self.system_read = false;
        self.disks_read = None;
        self.services_read = None;
        self.history.clear();
    }

    /// Whether the readings take the details too: TCP, the processes and
    /// the failed units. Turned on, the next reading asks for all of them.
    pub fn set_details(&mut self, shown: bool) {
        self.details = shown;
    }

    pub fn details(&self) -> bool {
        self.details
    }

    /// The reading to take at `now`.
    pub fn request(&self, now: Duration) -> Request {
        let due =
            |read: Option<Duration>| read.is_none_or(|at| now.saturating_sub(at) >= SLOW_PARTS);
        let parts = Parts {
            system: !self.system_read,
            disks: due(self.disks_read),
            details: self.details,
            services: self.details && due(self.services_read),
        };
        Request {
            parts,
            command: status::command(parts),
        }
    }

    /// What the command of a request for `asked` printed, at `now`.
    pub fn read(&mut self, asked: Parts, output: &str, now: Duration) -> Outcome {
        let mut reading = match status::parse(output) {
            Parsed::Reading(reading) => reading,
            Parsed::Unsupported(system) => return Outcome::Unsupported(system),
        };
        if let Some(system) = reading.system.take() {
            self.system = Some(system);
            self.system_read = true;
        }
        if let Some(users) = reading.users.take() {
            self.users = users;
        }
        if let Some(disks) = reading.disks.take() {
            self.disks = Some(disks);
            self.disks_read = Some(now);
        }
        if asked.services {
            // No part at all where there is no systemd: none, which is not
            // 「no failed units」.
            self.failed_units = reading.failed_units.take();
            self.services_read = Some(now);
        }
        let page_size = self
            .system
            .as_ref()
            .and_then(|system| system.page_size)
            .unwrap_or(4096);
        let snapshot = self.tracker.update(&reading, now, page_size, &self.users);
        let main = snapshot.main_interface();
        self.history.push(Point {
            at: now,
            cpu: snapshot.cpu.as_ref().map(|cpu| cpu.total),
            memory: snapshot.memory.percent(),
            received: main.and_then(|interface| interface.received),
            transmitted: main.and_then(|interface| interface.transmitted),
        });
        self.history
            .retain(|point| now.saturating_sub(point.at) < HISTORY);
        self.snapshot = Some(snapshot);
        Outcome::Read
    }

    /// Host name, system, kernel and CPU: read once per connection.
    pub fn system(&self) -> Option<&SystemInfo> {
        self.system.as_ref()
    }

    /// The last reading's load, with its rates.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }

    /// The mounted disks: read every [`SLOW_PARTS`].
    pub fn disks(&self) -> Option<&[DiskUsage]> {
        self.disks.as_deref()
    }

    /// systemd's failed units, read with the details; `None` until then,
    /// and where there is no systemd.
    pub fn failed_units(&self) -> Option<&[String]> {
        self.failed_units.as_deref()
    }

    /// The last [`HISTORY`] of this connection's readings, oldest first.
    pub fn history(&self) -> &[Point] {
        &self.history
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::tests::DEBIAN;

    const SECOND: Duration = Duration::from_secs(1);

    /// What the host printed for `parts`: [`DEBIAN`] without the parts not
    /// asked for, and its counters moved on by `step` busy and idle ticks.
    fn output(parts: Parts, step: u64) -> String {
        let mut asked = vec![
            "uptime",
            "loadavg",
            "stat",
            "memory",
            "net",
            "route",
            "diskstats",
        ];
        if parts.system {
            asked.extend(["host", "arch", "os", "kernel", "cpu", "page"]);
        }
        if parts.disks {
            asked.push("df");
        }
        if parts.details {
            asked.extend(["snmp", "sockstat", "users", "processes"]);
        }
        if parts.services {
            asked.push("failed");
        }
        let mut output = String::new();
        let mut keep = false;
        for line in DEBIAN.lines() {
            if let Some(name) = line.strip_prefix("@@") {
                keep = asked.contains(&name);
            }
            if keep {
                let line = if line.starts_with("cpu") {
                    let mut fields: Vec<String> =
                        line.split_whitespace().map(str::to_owned).collect();
                    for (index, by) in [(1, step), (4, 3 * step)] {
                        fields[index] = (fields[index].parse::<u64>().unwrap() + by).to_string();
                    }
                    fields.join(" ")
                } else {
                    line.to_owned()
                };
                output.push_str(&line);
                output.push('\n');
            }
        }
        output
    }

    /// Take the reading due at `now`, the host answering as [`output`].
    fn take(reader: &mut StatusReader, now: Duration, step: u64) -> Parts {
        let request = reader.request(now);
        assert_eq!(request.command, status::command(request.parts));
        let outcome = reader.read(request.parts, &output(request.parts, step), now);
        assert_eq!(outcome, Outcome::Read);
        request.parts
    }

    #[test]
    fn the_first_reading_asks_for_all_but_the_details_and_the_next_for_the_load() {
        let mut reader = StatusReader::new();
        let first = take(&mut reader, SECOND, 0);
        assert_eq!(
            first,
            Parts {
                system: true,
                disks: true,
                details: false,
                services: false,
            }
        );
        assert_eq!(
            reader.system().map(|s| s.kernel.as_str()),
            Some("6.1.0-18-amd64")
        );
        assert_eq!(reader.disks().map(<[_]>::len), Some(3));
        assert_eq!(reader.snapshot().and_then(|s| s.cpu.as_ref()), None);

        let second = take(&mut reader, 4 * SECOND, 25);
        assert_eq!(second, Parts::default());
        let cpu = reader
            .snapshot()
            .and_then(|s| s.cpu.clone())
            .expect("two readings");
        assert_eq!(cpu.total, 25.);
        // What was read less often stays.
        assert!(reader.system().is_some());
        assert_eq!(reader.disks().map(<[_]>::len), Some(3));

        // Half a minute after the disks, again.
        assert!(!reader.request(30 * SECOND).parts.disks);
        assert!(reader.request(31 * SECOND).parts.disks);
    }

    #[test]
    fn the_details_are_read_while_shown_and_the_failed_units_every_half_minute() {
        let mut reader = StatusReader::new();
        take(&mut reader, SECOND, 0);
        assert_eq!(reader.snapshot().and_then(|s| s.processes.as_ref()), None);
        assert_eq!(reader.failed_units(), None);

        reader.set_details(true);
        let parts = take(&mut reader, 4 * SECOND, 25);
        assert!(parts.details && parts.services);
        let processes = reader
            .snapshot()
            .and_then(|s| s.processes.clone())
            .expect("shown");
        assert_eq!(processes[0].user.as_deref(), Some("www-data"));
        // The page size the system said.
        assert_eq!(processes[0].memory, 5000 * 4096);
        assert_eq!(
            reader.failed_units(),
            Some(["nginx.service".to_owned(), "cron.service".to_owned()].as_slice())
        );

        let parts = take(&mut reader, 7 * SECOND, 50);
        assert!(parts.details && !parts.services);
        assert!(reader.failed_units().is_some(), "kept between reads");
        assert!(reader.request(34 * SECOND).parts.services);

        reader.set_details(false);
        let parts = take(&mut reader, 10 * SECOND, 75);
        assert!(!parts.details && !parts.services);
        assert_eq!(reader.snapshot().and_then(|s| s.processes.as_ref()), None);
    }

    #[test]
    fn a_host_without_systemd_has_no_failed_units_to_show() {
        let mut reader = StatusReader::new();
        reader.set_details(true);
        let request = reader.request(SECOND);
        assert!(request.parts.services);
        let mut parts = request.parts;
        // Asked, but no systemd answered.
        parts.services = false;
        let printed = output(parts, 0);
        assert_eq!(reader.read(request.parts, &printed, SECOND), Outcome::Read);
        assert_eq!(reader.failed_units(), None);
        // Not asked again for half a minute all the same.
        assert!(!reader.request(4 * SECOND).parts.services);
    }

    #[test]
    fn a_new_connection_reads_the_system_again_and_starts_over() {
        let mut reader = StatusReader::new();
        take(&mut reader, SECOND, 0);
        take(&mut reader, 4 * SECOND, 25);
        assert_eq!(reader.history().len(), 2);

        reader.reset();
        let request = reader.request(5 * SECOND);
        assert!(request.parts.system && request.parts.disks);
        assert!(reader.history().is_empty());
        // Shown until read again.
        assert!(reader.system().is_some());
        assert!(reader.snapshot().is_some());
        take(&mut reader, 5 * SECOND, 50);
        assert_eq!(reader.snapshot().and_then(|s| s.cpu.as_ref()), None);
    }

    #[test]
    fn the_history_keeps_the_last_three_minutes() {
        let mut reader = StatusReader::new();
        for reading in 0..70u64 {
            take(
                &mut reader,
                Duration::from_secs(1 + 3 * reading),
                25 * reading,
            );
        }
        let history = reader.history();
        assert_eq!(history.len(), 60);
        assert_eq!(history.last().map(|point| point.at), Some(208 * SECOND));
        assert_eq!(history[0].at, 31 * SECOND);
        assert_eq!(history.last().and_then(|point| point.cpu), Some(25.));
        assert!((history[0].memory - 43.26).abs() < 0.01);
    }

    #[test]
    fn a_host_that_is_not_linux_says_what_it_is() {
        let mut reader = StatusReader::new();
        let request = reader.request(SECOND);
        assert_eq!(
            reader.read(request.parts, "@@unsupported\nDarwin\n", SECOND),
            Outcome::Unsupported(Some("Darwin".into()))
        );
        assert!(reader.snapshot().is_none());
    }
}
