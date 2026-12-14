//! 状态 (issue #220): a card for each host chosen to be watched, with its
//! CPU, memory, disk and network, read over a connection of the page's own;
//! a host's details in place of the cards on a click. The reading itself is
//! `shellrs-monitor`'s, as on the phones.

mod card;
mod details;
mod monitors;
mod picker;
mod status_panel;
mod transport;
mod worker;

pub use monitors::{
    HostStatus, LINGER, MAX_LOGINS, Phase, READ_INTERVAL, StatusMonitors, StatusMonitorsEvent,
};
pub use picker::open_status_host_picker;
pub use status_panel::{StatusPanel, StatusPanelEvent};
pub use transport::{
    HostReading, SharedStatusTransportProvider, StatusCommand, StatusEvent, StatusTransport,
    StatusTransportProvider,
};
pub use worker::SshStatusTransportProvider;

/// A ring of the cards, turned by clicking it to show its other side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusRing {
    /// The CPU, or the load average.
    Cpu,
    /// The memory, or the swap space.
    Memory,
    /// The main disk's space, or how busy the busiest disk is.
    Disk,
}

/// What the process list on a host's details is sorted by, the most first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProcessOrder {
    #[default]
    Cpu,
    Memory,
}
