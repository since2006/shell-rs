//! 网络连接: a Linux host's TCP and UDP sockets, read with the desktop's own
//! command over the terminal's connection (`Connection::exec`).

use shellrs_monitor::connections::{self, Parsed};

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SocketProtocol {
    Tcp,
    Udp,
}

impl From<connections::Protocol> for SocketProtocol {
    fn from(protocol: connections::Protocol) -> Self {
        match protocol {
            connections::Protocol::Tcp => Self::Tcp,
            connections::Protocol::Udp => Self::Udp,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SocketState {
    /// A TCP socket taking connections, or a UDP socket with no peer.
    Listen,
    Established,
    SynSent,
    SynReceived,
    FinWait1,
    FinWait2,
    TimeWait,
    Close,
    CloseWait,
    LastAck,
    Closing,
}

impl From<connections::SocketState> for SocketState {
    fn from(state: connections::SocketState) -> Self {
        match state {
            connections::SocketState::Listen => Self::Listen,
            connections::SocketState::Established => Self::Established,
            connections::SocketState::SynSent => Self::SynSent,
            connections::SocketState::SynReceived => Self::SynReceived,
            connections::SocketState::FinWait1 => Self::FinWait1,
            connections::SocketState::FinWait2 => Self::FinWait2,
            connections::SocketState::TimeWait => Self::TimeWait,
            connections::SocketState::Close => Self::Close,
            connections::SocketState::CloseWait => Self::CloseWait,
            connections::SocketState::LastAck => Self::LastAck,
            connections::SocketState::Closing => Self::Closing,
        }
    }
}

/// What a socket is for the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SocketRole {
    /// Takes what comes to its port.
    Listening,
    /// Came in to a port something on the host listens on.
    Inbound,
    /// Went out from the host.
    Outbound,
}

impl From<connections::Role> for SocketRole {
    fn from(role: connections::Role) -> Self {
        match role {
            connections::Role::Listening => Self::Listening,
            connections::Role::Inbound => Self::Inbound,
            connections::Role::Outbound => Self::Outbound,
        }
    }
}

/// Whose processes a reading names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SocketOwners {
    /// Every socket's: the login is root.
    All,
    /// Only the login's own sockets'.
    Own,
    /// None: the host has no `ss`, and `/proc/net` names no processes.
    None,
}

impl From<connections::Processes> for SocketOwners {
    fn from(processes: connections::Processes) -> Self {
        match processes {
            connections::Processes::All => Self::All,
            connections::Processes::Own => Self::Own,
            connections::Processes::None => Self::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SocketProcess {
    pub name: String,
    pub pid: u32,
}

/// A socket, or the sockets sharing one address: a server's workers
/// listening on the same port.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HostSocket {
    pub protocol: SocketProtocol,
    pub state: SocketState,
    /// netstat's name for the state: 「TIME_WAIT」.
    pub state_name: String,
    pub role: SocketRole,
    /// 「0.0.0.0:22」「[::1]:631」.
    pub local: String,
    /// 「203.0.113.7:51234」, or 「0.0.0.0:*」 with no peer.
    pub peer: String,
    /// Empty when the login cannot see them, or no process holds it.
    pub processes: Vec<SocketProcess>,
    /// The owner's name, or the uid where the host has no name for it.
    pub user: Option<String>,
    /// What a search looks in, in lower case: the protocol, the state's
    /// name, the addresses, the processes with their PIDs and the owner.
    pub search: String,
}

impl From<&connections::Socket> for HostSocket {
    fn from(socket: &connections::Socket) -> Self {
        Self {
            protocol: socket.protocol.into(),
            state: socket.state.into(),
            state_name: socket.state.name().to_owned(),
            role: socket.role.into(),
            local: socket.local.clone(),
            peer: socket.peer.clone(),
            processes: socket
                .processes
                .iter()
                .map(|process| SocketProcess {
                    name: process.name.clone(),
                    pid: process.pid,
                })
                .collect(),
            user: socket.user.clone(),
            search: socket.haystack(),
        }
    }
}

/// What the command printed, as [`parse_connections`] reads it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ConnectionsReading {
    Sockets {
        /// What listens first, then the live connections, TIME_WAIT last.
        sockets: Vec<HostSocket>,
        total: u32,
        listening: u32,
        connected: u32,
        /// The host has more than a reading lists ([`connections_limit`]);
        /// the counts are of them all.
        truncated: bool,
        owners: SocketOwners,
    },
    /// Not a Linux host: `uname -s` when it has one, 「Darwin」.
    Unsupported { system: Option<String> },
}

/// What 网络连接 runs on the host for the list.
#[uniffi::export]
pub fn connections_command() -> String {
    connections::command()
}

/// The most sockets a reading lists.
#[uniffi::export]
pub fn connections_limit() -> u32 {
    connections::LIMIT as u32
}

/// What [`connections_command`] printed: up to some thousands of sockets,
/// so call it off the main thread.
#[uniffi::export]
pub fn parse_connections(output: Vec<u8>) -> ConnectionsReading {
    let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    match connections::parse(&String::from_utf8_lossy(&output)) {
        Parsed::Table(table) => {
            let counts = table.counts();
            ConnectionsReading::Sockets {
                sockets: table.sockets().iter().map(Into::into).collect(),
                total: count(counts.total),
                listening: count(counts.listening),
                connected: count(counts.connected),
                truncated: table.truncated(),
                owners: table.processes().into(),
            }
        }
        Parsed::Unsupported(system) => ConnectionsReading::Unsupported { system },
    }
}
