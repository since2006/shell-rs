//! tmux: a host's sessions, read and changed with the desktop's own
//! commands over the terminal's connection (`Connection::exec`).
//!
//! A terminal not in tmux ([`TmuxReading::Sessions`]'s `client` is `None`)
//! is attached by typing [`tmux_attach_typed`] or [`tmux_new_typed`] into
//! it; one in tmux has its keys go to the program in the pane, so its
//! client is told with [`tmux_switch_command`] or [`tmux_new_command`]
//! beside the shell instead. What those print goes to [`tmux_refusal`].

use shellrs_monitor::tmux::{self, Parsed};

use crate::refusal::{HostRefusal, refusal};

/// A tmux session of the host.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct TmuxSession {
    /// tmux's own id for it, 「$3」: what the commands name it by.
    pub id: String,
    pub name: String,
    /// How many terminals are attached to it.
    pub attached: u32,
    pub windows: u32,
    /// The folder it started in; empty from a tmux too old to say.
    pub path: String,
}

/// What the command printed, as [`parse_tmux`] reads it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum TmuxReading {
    Sessions {
        /// 「tmux 3.2a」.
        version: String,
        /// In tmux's order, by name; empty when no session runs.
        sessions: Vec<TmuxSession>,
        /// The session the SSH terminal is in, by id.
        current: Option<String>,
        /// The SSH terminal's tmux client while it is in a session, for
        /// the commands that take one.
        client: Option<String>,
    },
    /// No `tmux` on the host.
    Missing,
    /// tmux would not list its sessions.
    Failed { refusal: HostRefusal },
    /// Not what the command prints: no `sh` there to run it.
    Unsupported,
}

/// What tmux's tool runs on the host for a reading.
#[uniffi::export]
pub fn tmux_command() -> String {
    tmux::command()
}

/// What [`tmux_command`] printed.
#[uniffi::export]
pub fn parse_tmux(output: Vec<u8>) -> TmuxReading {
    match tmux::parse(&String::from_utf8_lossy(&output)) {
        Parsed::Table(table) => TmuxReading::Sessions {
            client: table.client().map(str::to_owned),
            version: table.version,
            sessions: table
                .sessions
                .into_iter()
                .map(|session| TmuxSession {
                    id: session.id,
                    name: session.name,
                    attached: session.attached,
                    windows: session.windows,
                    path: session.path,
                })
                .collect(),
            current: table.current,
        },
        Parsed::Missing => TmuxReading::Missing,
        Parsed::Failed(why) => TmuxReading::Failed {
            refusal: why.into(),
        },
        Parsed::Unsupported => TmuxReading::Unsupported,
    }
}

/// Whether a session can be called `name`: letters, digits, `-` and `_`,
/// not first a `-`, 64 at most.
#[uniffi::export]
pub fn is_tmux_name(name: String) -> bool {
    tmux::valid_name(&name)
}

/// What is typed into a terminal not in tmux to attach it to `session`.
#[uniffi::export]
pub fn tmux_attach_typed(session: TmuxSession) -> String {
    tmux::attach_typed(&tmux::TmuxSession {
        id: session.id,
        name: session.name,
        attached: session.attached,
        windows: session.windows,
        path: session.path,
    })
}

/// What is typed into a terminal not in tmux to start a session called
/// `name`, or numbered by tmux, there. `None` for a name that is not one.
#[uniffi::export]
pub fn tmux_new_typed(name: Option<String>) -> Option<String> {
    name.as_deref()
        .is_none_or(tmux::valid_name)
        .then(|| tmux::new_typed(name.as_deref()))
}

/// What moves the terminal's `client` over to the session `id`. `None`, as
/// from the commands below, for what is no client, id or name.
#[uniffi::export]
pub fn tmux_switch_command(client: String, id: String) -> Option<String> {
    tmux::switch_command(&client, &id)
}

/// What starts a session called `name`, or numbered by tmux, and moves the
/// terminal's `client` over to it.
#[uniffi::export]
pub fn tmux_new_command(name: Option<String>, client: String) -> Option<String> {
    tmux::new_command(name.as_deref(), &client)
}

/// What detaches the terminal's `client`, leaving its session running.
#[uniffi::export]
pub fn tmux_detach_command(client: String) -> Option<String> {
    tmux::detach_command(&client)
}

/// What gives the session `id` the name `name`.
#[uniffi::export]
pub fn tmux_rename_command(id: String, name: String) -> Option<String> {
    tmux::rename_command(&id, &name)
}

/// What ends the session `id` and every program in it.
#[uniffi::export]
pub fn tmux_kill_command(id: String) -> Option<String> {
    tmux::kill_command(&id)
}

/// Why one of the commands above did not do it, from what it printed;
/// `None` when it did.
#[uniffi::export]
pub fn tmux_refusal(output: Vec<u8>) -> Option<HostRefusal> {
    refusal(tmux::done(&String::from_utf8_lossy(&output)))
}
