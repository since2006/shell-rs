//! When 状态 reads a host's containers, and what its readings say.

use std::time::Duration;

use super::Containers;
use super::docker::{Parsed, command, parse};

/// How often the list is read: a card counts the containers, which change
/// when someone deploys.
pub const LIST_INTERVAL: Duration = Duration::from_secs(30);
/// How often what each takes is read while a host's details show them,
/// from the end of one reading to the start of the next: `docker stats`
/// itself takes a second or two.
pub const STATS_INTERVAL: Duration = Duration::from_secs(10);

/// A reading to take: whether it asks what each container takes, and the
/// command that does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerRequest {
    pub stats: bool,
    pub command: String,
}

/// A host's containers on one connection after another: when to read them,
/// and what the readings so far say. Used like
/// [`GpuReader`](crate::gpu::GpuReader).
#[derive(Debug, Default)]
pub struct ContainerReader {
    details: bool,
    /// Whether this connection could read the containers; `None` until it
    /// tried. A host without Docker, or whose Docker turns the user away,
    /// is not asked again until the next connection.
    present: Option<bool>,
    listed: Option<Duration>,
    stats_read: Option<Duration>,
    containers: Option<Containers>,
}

impl ContainerReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new connection: Docker is looked for again. What was read stays
    /// to be shown until read again.
    pub fn reset(&mut self) {
        self.present = None;
        self.listed = None;
        self.stats_read = None;
    }

    /// Whether a host's details show the containers, with what each takes.
    /// Hidden, what they took is let go: by the next time it would be old.
    pub fn set_details(&mut self, shown: bool) {
        self.details = shown;
        if !shown {
            self.stats_read = None;
            if let Some(containers) = &mut self.containers {
                containers.stats = None;
            }
        }
    }

    /// The reading due at `now`, if any.
    pub fn request(&self, now: Duration) -> Option<ContainerRequest> {
        if self.present == Some(false) {
            return None;
        }
        let due = |at: Option<Duration>, every: Duration| {
            at.is_none_or(|at| now.saturating_sub(at) >= every)
        };
        let stats = self.details && due(self.stats_read, STATS_INTERVAL);
        (stats || due(self.listed, LIST_INTERVAL)).then(|| ContainerRequest {
            stats,
            command: command(stats),
        })
    }

    /// What the command of a request asking for `stats` printed, at `now`,
    /// when it came back.
    pub fn read(&mut self, stats: bool, output: &str, now: Duration) {
        self.listed = Some(now);
        match parse(output) {
            Parsed::Read(mut containers) => {
                self.present = Some(true);
                if stats {
                    self.stats_read = Some(now);
                } else {
                    // What was read with the list before.
                    containers.stats = self
                        .containers
                        .take()
                        .and_then(|containers| containers.stats);
                }
                if !self.details {
                    containers.stats = None;
                }
                self.containers = Some(containers);
            }
            // Nothing to show either way. Looking once is enough on a
            // connection that never could; one that could is asked on, as a
            // daemon starting over comes back.
            Parsed::Missing | Parsed::Failed => {
                self.present.get_or_insert(false);
                self.containers = None;
            }
            Parsed::TimedOut => self.no_answer(),
        }
    }

    /// The reading taken did not come back in time: the daemon hangs, and
    /// each reading would leave one more `docker` waiting on it. Nothing to
    /// show, and no more readings on this connection.
    pub fn no_answer(&mut self) {
        self.present = Some(false);
        self.containers = None;
    }

    /// What the readings so far say; `None` for a host without Docker, or
    /// one that turns the user away, or until the first reading.
    pub fn containers(&self) -> Option<&Containers> {
        self.containers.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::containers::docker::tests::HOST;

    const SECOND: Duration = Duration::from_secs(1);

    fn list() -> &'static str {
        HOST.split("@@stats").next().unwrap()
    }

    #[test]
    fn the_list_is_read_every_half_minute_and_the_stats_while_the_details_show() {
        let mut reader = ContainerReader::new();
        let first = reader.request(SECOND).expect("looks first thing");
        assert!(!first.stats);
        reader.read(false, list(), SECOND);
        let containers = reader.containers().expect("read");
        assert_eq!(containers.running(), 2);
        assert_eq!(containers.stats, None);
        assert_eq!(reader.request(30 * SECOND), None);
        assert!(reader.request(31 * SECOND).is_some());

        reader.set_details(true);
        let details = reader.request(2 * SECOND).expect("at once");
        assert!(details.stats);
        reader.read(true, HOST, 4 * SECOND);
        assert_eq!(
            reader
                .containers()
                .and_then(|c| c.stats.as_ref())
                .map(|s| s.len()),
            Some(2)
        );
        assert_eq!(reader.request(13 * SECOND), None);
        assert!(reader.request(14 * SECOND).is_some_and(|r| r.stats));

        // The list alone, due before the stats, keeps them.
        reader.read(false, list(), 5 * SECOND);
        assert!(reader.containers().and_then(|c| c.stats.as_ref()).is_some());

        reader.set_details(false);
        assert_eq!(reader.containers().and_then(|c| c.stats.as_ref()), None);
        assert_eq!(reader.request(14 * SECOND), None);
        assert!(reader.request(35 * SECOND).is_some_and(|r| !r.stats));
        // Back: what they take, at once.
        reader.set_details(true);
        assert!(reader.request(15 * SECOND).is_some_and(|r| r.stats));
    }

    #[test]
    fn a_host_without_docker_is_not_asked_again_until_a_new_connection() {
        for output in [
            "@@missing\n",
            "@@ps\nsudo: a password is required\n@@status 1\n",
        ] {
            let mut reader = ContainerReader::new();
            reader.read(false, output, SECOND);
            assert_eq!(reader.containers(), None);
            assert_eq!(reader.request(60 * SECOND), None);
            reader.set_details(true);
            assert_eq!(reader.request(60 * SECOND), None);
            reader.reset();
            assert!(reader.request(61 * SECOND).is_some());
        }
    }

    #[test]
    fn a_docker_gone_quiet_since_is_asked_on() {
        let mut reader = ContainerReader::new();
        reader.read(false, list(), SECOND);
        reader.read(
            false,
            "@@ps\nCannot connect to the Docker daemon\n@@status 1\n",
            31 * SECOND,
        );
        assert_eq!(reader.containers(), None);
        assert!(reader.request(61 * SECOND).is_some());
    }

    #[test]
    fn a_docker_that_hangs_is_not_asked_again_until_a_new_connection() {
        let mut reader = ContainerReader::new();
        reader.read(false, list(), SECOND);
        reader.read(false, "@@ps\n@@status 124\n", 31 * SECOND);
        assert_eq!(reader.containers(), None);
        assert_eq!(reader.request(120 * SECOND), None);
        reader.reset();
        assert!(reader.request(121 * SECOND).is_some());

        reader.no_answer();
        assert_eq!(reader.request(200 * SECOND), None);
    }

    #[test]
    fn a_new_connection_keeps_what_was_read_until_read_again() {
        let mut reader = ContainerReader::new();
        reader.read(false, list(), SECOND);
        reader.reset();
        assert!(reader.containers().is_some());
        assert!(reader.request(2 * SECOND).is_some());
    }
}
