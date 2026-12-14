//! A host's Docker containers, as 状态 shows them: how many run and which
//! are in trouble on the cards, what each takes in the details.
//! [`ContainerReader`] decides when to read, as
//! [`GpuReader`](crate::gpu::GpuReader) does for the accelerators.
//!
//! The list is `docker ps -a`, which answers at once; what each takes is
//! `docker stats --no-stream`, which waits a second or two for the second
//! of the two samples it works out the CPU from, so it is asked for only
//! while the details show.

mod docker;
mod reader;

pub use docker::{DOCKER_TIMEOUT, command};
pub use reader::{ContainerReader, ContainerRequest, LIST_INTERVAL, STATS_INTERVAL};

use std::collections::HashMap;

/// What Docker says of a container's health check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerHealth {
    Healthy,
    Unhealthy,
    /// Within its start period, not yet checked.
    Starting,
}

/// What a container is doing, as `docker ps` says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContainerState {
    /// 「Up 2 hours」, with what its health check says if it has one.
    Running(Option<ContainerHealth>),
    Paused,
    /// Started over by its restart policy after exiting with this code.
    Restarting(Option<i32>),
    /// Exited with this code.
    Exited(i32),
    /// Made, never started.
    Created,
    /// Stopped and not removable: its file system could not be let go.
    Dead,
    Removing,
    /// Anything else the engine says, as it says it: Podman's 「Stopped」.
    Other(String),
}

/// Why a container wants looking at: a yellow mark on its card, never an
/// alarm, as a container's trouble is its own and not the host's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerTrouble {
    Unhealthy,
    Restarting,
    /// Exited with a code a container stopped on purpose does not: not
    /// 0, nor 130, 137 or 143, which a signal to stop it gives.
    Crashed(i32),
    Dead,
}

/// One container, from `docker ps`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    /// Docker's short ID: what `docker stats` goes by.
    pub id: String,
    pub name: String,
    pub state: ContainerState,
    /// The Compose project it belongs to, when it does.
    pub project: Option<String>,
}

impl Container {
    pub fn running(&self) -> bool {
        matches!(self.state, ContainerState::Running(_))
    }

    pub fn trouble(&self) -> Option<ContainerTrouble> {
        match self.state {
            ContainerState::Running(Some(ContainerHealth::Unhealthy)) => {
                Some(ContainerTrouble::Unhealthy)
            }
            ContainerState::Restarting(_) => Some(ContainerTrouble::Restarting),
            ContainerState::Exited(code) if !matches!(code, 0 | 130 | 137 | 143) => {
                Some(ContainerTrouble::Crashed(code))
            }
            ContainerState::Dead => Some(ContainerTrouble::Dead),
            _ => None,
        }
    }

    /// Whether it is one the details list: running, paused or in trouble.
    /// One stopped as asked, or never started, is only counted.
    pub fn listed(&self) -> bool {
        matches!(
            self.state,
            ContainerState::Running(_) | ContainerState::Paused
        ) || self.trouble().is_some()
    }
}

/// What a running container takes, from `docker stats`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContainerStats {
    /// Percent of one core, as Docker counts it: 250 is two and a half.
    pub cpu: Option<f64>,
    /// Bytes of memory in use, and the most it may use.
    pub memory: Option<u64>,
    pub memory_limit: Option<u64>,
    /// Bytes received and sent since it started, over all its networks.
    pub received: Option<u64>,
    pub sent: Option<u64>,
}

/// A host's containers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Containers {
    /// Every container, as `docker ps -a` lists them: newest first.
    pub list: Vec<Container>,
    /// What each running one takes, by ID, while the details show.
    pub stats: Option<HashMap<String, ContainerStats>>,
}

impl Containers {
    pub fn running(&self) -> usize {
        self.list.iter().filter(|c| c.running()).count()
    }

    /// The containers in trouble, in the list's order.
    pub fn troubled(&self) -> impl Iterator<Item = &Container> {
        self.list.iter().filter(|c| c.trouble().is_some())
    }

    /// How many are not listed: stopped as asked, or never started.
    pub fn stopped(&self) -> usize {
        self.list.iter().filter(|c| !c.listed()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(state: ContainerState) -> Container {
        Container {
            id: "4f0a1b2c3d4e".into(),
            name: "web".into(),
            state,
            project: None,
        }
    }

    #[test]
    fn only_a_container_failing_is_trouble() {
        use ContainerState::*;
        for (state, trouble, listed) in [
            (Running(None), None, true),
            (Running(Some(ContainerHealth::Healthy)), None, true),
            (Running(Some(ContainerHealth::Starting)), None, true),
            (
                Running(Some(ContainerHealth::Unhealthy)),
                Some(ContainerTrouble::Unhealthy),
                true,
            ),
            (Paused, None, true),
            (
                Restarting(Some(1)),
                Some(ContainerTrouble::Restarting),
                true,
            ),
            (Exited(0), None, false),
            // A signal to stop: docker stop, or Ctrl+C on docker run.
            (Exited(130), None, false),
            (Exited(137), None, false),
            (Exited(143), None, false),
            (Exited(1), Some(ContainerTrouble::Crashed(1)), true),
            (Exited(139), Some(ContainerTrouble::Crashed(139)), true),
            (Created, None, false),
            (Dead, Some(ContainerTrouble::Dead), true),
            (Removing, None, false),
            (Other("Stopped".into()), None, false),
        ] {
            let container = container(state.clone());
            assert_eq!(container.trouble(), trouble, "{state:?}");
            assert_eq!(container.listed(), listed, "{state:?}");
        }
    }

    #[test]
    fn the_counts_a_card_shows() {
        let containers = Containers {
            list: vec![
                container(ContainerState::Running(None)),
                container(ContainerState::Running(Some(ContainerHealth::Unhealthy))),
                container(ContainerState::Exited(0)),
                container(ContainerState::Exited(2)),
                container(ContainerState::Created),
            ],
            stats: None,
        };
        assert_eq!(containers.running(), 2);
        assert_eq!(containers.troubled().count(), 2);
        assert_eq!(containers.stopped(), 2);
    }
}
