//! When 状态 reads a host's accelerators, and what its readings say.

use std::time::Duration;

use super::{GpuReading, command, parse};

/// How often the accelerators are read while only the cards show: a card
/// shows how hot they run and whether they are well, which do not change
/// by the second.
pub const CARD_INTERVAL: Duration = Duration::from_secs(10);
/// How often while a host's details show them, from the end of one reading
/// to the start of the next: a slow tool slows the readings down rather
/// than piling them up.
pub const DETAILS_INTERVAL: Duration = Duration::from_secs(3);

/// A reading to take: whether it asks who computes on the devices too, and
/// the command that does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuRequest {
    pub processes: bool,
    pub command: String,
}

/// What a host's accelerators show on 状态.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuStatus {
    /// The last reading; `None` when the first one never came.
    pub reading: Option<GpuReading>,
    /// A tool did not answer in time and was stopped, or the reading as a
    /// whole did not come back: none is taken again on this connection, as
    /// each would leave one more tool stuck in the driver.
    pub stopped: bool,
    /// How many devices fewer the last reading had than the most this
    /// connection saw: a card fallen off the bus.
    pub missing: usize,
}

impl GpuStatus {
    /// Whether the accelerators want looking at: a device unwell or hot, a
    /// device gone, a tool that failed or hung. How busy they are, or how
    /// full their memory, never does: that is how they are meant to run.
    pub fn alerting(&self) -> bool {
        self.stopped
            || self.missing > 0
            || self.reading.as_ref().is_some_and(|reading| {
                !reading.errors.is_empty() || reading.devices.iter().any(|d| d.alerting())
            })
    }
}

/// A host's accelerators on one connection after another: when to read
/// them, and what the readings so far say. Used like
/// [`StatusReader`](crate::StatusReader), and beside it: a reading starts
/// the vendors' tools, which take a while, so it is a command of its own,
/// run when [`request`](Self::request) has one due.
#[derive(Debug, Default)]
pub struct GpuReader {
    details: bool,
    /// Whether this connection found the tools; `None` until it looked.
    present: Option<bool>,
    /// When the last reading came back, and whether it had the processes.
    last: Option<(Duration, bool)>,
    /// The most devices a reading on this connection had.
    most: usize,
    status: Option<GpuStatus>,
}

impl GpuReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new connection: the tools are looked for again, and one stopped
    /// before is given another go. What was read stays to be shown until
    /// read again.
    pub fn reset(&mut self) {
        self.present = None;
        self.last = None;
        self.most = 0;
        if let Some(status) = &mut self.status {
            status.stopped = false;
            status.missing = 0;
        }
    }

    /// Whether a host's details show the accelerators: read more often,
    /// with who computes on them.
    pub fn set_details(&mut self, shown: bool) {
        self.details = shown;
    }

    /// The reading due at `now`, if any.
    pub fn request(&self, now: Duration) -> Option<GpuRequest> {
        if self.present == Some(false) || self.status.as_ref().is_some_and(|s| s.stopped) {
            return None;
        }
        let interval = if self.details {
            DETAILS_INTERVAL
        } else {
            CARD_INTERVAL
        };
        let due = match self.last {
            None => true,
            // The details want the processes at once.
            Some((_, processes)) if self.details && !processes => true,
            Some((at, _)) => now.saturating_sub(at) >= interval,
        };
        due.then(|| GpuRequest {
            processes: self.details,
            command: command(self.details),
        })
    }

    /// What the command of a request asking for `processes` printed, at
    /// `now`, when it came back.
    pub fn read(&mut self, processes: bool, output: &str, now: Duration) {
        self.last = Some((now, processes));
        let Some(reading) = parse(output) else {
            // No tool: nothing to show, and nothing to ask again on this
            // connection.
            self.present = Some(false);
            self.status = None;
            return;
        };
        self.present = Some(true);
        self.most = self.most.max(reading.devices.len());
        self.status = Some(GpuStatus {
            missing: self.most - reading.devices.len(),
            stopped: reading.timed_out,
            reading: Some(reading),
        });
    }

    /// The reading taken did not come back in time, at `now`: stop, as
    /// with a tool stopped.
    pub fn no_answer(&mut self, now: Duration) {
        self.last = Some((now, self.details));
        let status = self.status.get_or_insert_with(GpuStatus::default);
        status.stopped = true;
    }

    /// What the readings so far say; `None` for a host without the tools,
    /// or until the first reading.
    pub fn status(&self) -> Option<&GpuStatus> {
        self.status.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::smi::tests::NVIDIA;
    use crate::gpu::{GpuError, GpuTool};

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn the_cards_read_every_ten_seconds_and_the_details_every_three() {
        let mut reader = GpuReader::new();
        let first = reader.request(SECOND).expect("looks first thing");
        assert!(!first.processes);
        assert_eq!(first.command, command(false));
        reader.read(false, NVIDIA, 2 * SECOND);
        assert_eq!(
            reader
                .status()
                .and_then(|s| s.reading.as_ref())
                .map(|r| r.devices.len()),
            Some(2)
        );
        assert!(!reader.status().unwrap().alerting());

        // Ten seconds from the end of the last.
        assert_eq!(reader.request(11 * SECOND), None);
        assert!(reader.request(12 * SECOND).is_some());

        // The details want who computes at once, then every three seconds.
        reader.set_details(true);
        let details = reader.request(3 * SECOND).expect("at once");
        assert!(details.processes);
        reader.read(true, NVIDIA, 4 * SECOND);
        assert_eq!(reader.request(6 * SECOND), None);
        assert!(reader.request(7 * SECOND).is_some_and(|r| r.processes));

        reader.set_details(false);
        assert_eq!(reader.request(7 * SECOND), None);
        assert!(reader.request(14 * SECOND).is_some_and(|r| !r.processes));
    }

    #[test]
    fn a_host_without_the_tools_is_not_asked_again_until_a_new_connection() {
        let mut reader = GpuReader::new();
        reader.read(false, "@@uptime\n12.5\n@@end\n", SECOND);
        assert_eq!(reader.status(), None);
        assert_eq!(reader.request(60 * SECOND), None);
        reader.set_details(true);
        assert_eq!(reader.request(60 * SECOND), None);
        reader.reset();
        assert!(reader.request(61 * SECOND).is_some());
    }

    #[test]
    fn a_tool_stopped_stops_the_readings_until_a_new_connection() {
        let mut reader = GpuReader::new();
        reader.read(false, NVIDIA, SECOND);
        reader.read(false, "@@nvidia\n\n@@status 137\n@@end\n", 12 * SECOND);
        let status = reader.status().unwrap();
        assert!(status.stopped && status.alerting());
        assert_eq!(
            status.reading.as_ref().unwrap().errors,
            [GpuError::TimedOut {
                tool: GpuTool::NvidiaSmi
            }]
        );
        assert_eq!(reader.request(60 * SECOND), None);

        reader.reset();
        assert!(!reader.status().unwrap().stopped, "another go");
        assert!(reader.request(61 * SECOND).is_some());

        // A reading that never came back stops them too.
        reader.no_answer(80 * SECOND);
        assert!(reader.status().unwrap().stopped);
        assert_eq!(reader.request(120 * SECOND), None);
        let mut fresh = GpuReader::new();
        fresh.no_answer(SECOND);
        assert!(
            fresh
                .status()
                .is_some_and(|s| s.stopped && s.reading.is_none())
        );
    }

    #[test]
    fn a_device_gone_since_is_trouble_until_a_new_connection() {
        let mut reader = GpuReader::new();
        reader.read(false, NVIDIA, SECOND);
        let one = NVIDIA
            .lines()
            .filter(|line| !line.starts_with("1, "))
            .collect::<Vec<_>>()
            .join("\n");
        reader.read(false, &one, 12 * SECOND);
        let status = reader.status().unwrap();
        assert_eq!(status.missing, 1);
        assert!(status.alerting());
        reader.read(false, NVIDIA, 23 * SECOND);
        assert_eq!(reader.status().unwrap().missing, 0);

        reader.read(false, &one, 34 * SECOND);
        reader.reset();
        assert_eq!(reader.status().unwrap().missing, 0);
        reader.read(false, &one, 40 * SECOND);
        assert_eq!(
            reader.status().unwrap().missing,
            0,
            "all this connection saw"
        );
    }

    #[test]
    fn a_tool_complaining_is_trouble() {
        let mut reader = GpuReader::new();
        reader.read(false, "@@nvidia\nGPU is lost\n@@status 15\n@@end\n", SECOND);
        let status = reader.status().unwrap();
        assert!(!status.stopped);
        assert!(status.alerting());
        assert!(reader.request(12 * SECOND).is_some(), "read on");
    }
}
