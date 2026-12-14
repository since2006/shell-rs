//! The seam between 状态 and whatever reads its hosts, so the UI tests can
//! show cards without a server.

use std::{sync::Arc, time::Duration};

use async_channel::{Receiver, Sender};
use shellrs_monitor::containers::Containers;
use shellrs_monitor::gpu::GpuStatus;
use shellrs_monitor::{DiskUsage, Point, Snapshot, SystemInfo};

use crate::{
    connection::{ConnectionPrompt, ConnectionPromptReply, RememberedSecrets},
    host::HostLogin,
};

/// What 状态 tells a host's connection.
pub enum StatusCommand {
    /// Read the host now, with the details (its processes, TCP and failed
    /// services) while a page shows them. Asked again before an answer,
    /// once is enough.
    Read { details: bool },
    /// The answer to a [`StatusEvent::Prompt`].
    PromptReply {
        request_id: u64,
        reply: ConnectionPromptReply,
    },
    /// Log out and end.
    Stop,
}

/// What a host's connection tells 状态. `Unsupported`, `Failed` and
/// `Stopped` are the last event of a run; nothing follows any of them.
#[derive(Clone, Debug)]
pub enum StatusEvent {
    /// Logging in to the host.
    Connecting,
    /// Logging in needs an answer: a host key to trust, a password. Only
    /// the first login asks; logging in again after a drop does not.
    Prompt(ConnectionPrompt),
    /// Logged in: readings can be asked for.
    Connected,
    /// What the host said, its rates worked out against its last reading
    /// on this connection.
    Reading(Arc<HostReading>),
    /// One reading failed, and why; the connection is still up.
    ReadFailed(String),
    /// What the accelerators came to after a reading of them: `None` for a
    /// host without `nvidia-smi` or `npu-smi`.
    Gpu(Option<Arc<GpuStatus>>),
    /// What the Docker containers came to after a reading of them: `None`
    /// for a host without Docker, or one that turns the user away.
    Containers(Option<Arc<Containers>>),
    /// The connection dropped, or logging in again found no network, and
    /// why: attempt `attempt` to log in again starts after `delay`.
    Reconnecting {
        attempt: usize,
        delay: Duration,
        reason: String,
    },
    /// Not a Linux host: what `uname -s` said, when it said anything.
    Unsupported(Option<String>),
    /// The connection ended on its own, and why.
    Failed(String),
    /// The connection ended because it was told to.
    Stopped,
}

/// Everything 状态 shows of a host after a reading: what the monitor core
/// keeps of its readings on this connection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostReading {
    /// Read once a connection.
    pub system: Option<SystemInfo>,
    /// The last reading, `None` until the first.
    pub snapshot: Option<Snapshot>,
    /// Read every half minute.
    pub disks: Option<Vec<DiskUsage>>,
    /// The failed systemd units, while the details show; `None` where there
    /// is no systemd, or until read.
    pub failed_units: Option<Vec<String>>,
    /// The last three minutes, oldest first.
    pub history: Vec<Point>,
    /// How long the server took to answer a ping after the reading.
    pub latency: Option<Duration>,
}

/// One run of a host's connection, from logging in to logging out.
pub trait StatusTransport: Send + 'static {
    /// Log in and read the host as told until told to stop or it cannot go
    /// on. Blocks, so it is called on a thread of its own.
    fn run(self: Box<Self>, commands: Receiver<StatusCommand>, events: Sender<StatusEvent>);
}

pub trait StatusTransportProvider: Send + Sync + 'static {
    /// A transport logging in to a host with `login`, with what is in
    /// `remembered` read before the keychain and what the user types and the
    /// server accepts kept there.
    fn create(&self, login: &HostLogin, remembered: &RememberedSecrets)
    -> Box<dyn StatusTransport>;
}

pub type SharedStatusTransportProvider = Arc<dyn StatusTransportProvider>;
