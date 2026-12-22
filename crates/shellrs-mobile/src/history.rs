//! 历史命令: the commands the login's shell (bash, zsh or fish) kept in its
//! history file on a host, read with the desktop's own command over the
//! terminal's connection (`Connection::exec`), and the file the user picked
//! when the host has several, kept with the host and synced as the
//! desktop keeps it.
//!
//! The app runs [`history_command`] and hands what it printed to
//! [`parse_history`]; nothing here runs on its own.

use shellrs_hosts::HostId;
use shellrs_monitor::history::{self, Parsed, Shell};

use crate::store::{HostStore, StoreError};

/// The shell whose history file was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum HistoryShell {
    Bash,
    Zsh,
    Fish,
}

impl From<Shell> for HistoryShell {
    fn from(shell: Shell) -> Self {
        match shell {
            Shell::Bash => Self::Bash,
            Shell::Zsh => Self::Zsh,
            Shell::Fish => Self::Fish,
        }
    }
}

/// A history file the host has, written from the home folder as `~`:
/// 「~/.zsh_history」.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HistoryFile {
    pub shell: HistoryShell,
    pub file: String,
}

/// A command of the history, listed once however often it ran.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HistoryEntry {
    pub command: String,
    /// When it last ran, in seconds since 1970, when the shell kept the
    /// time (bash with `HISTTIMEFORMAT` set, zsh's extended history, fish).
    pub last_run: Option<i64>,
    /// How many times the history holds it.
    pub runs: u32,
}

/// What the command printed, as [`parse_history`] reads it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum HistoryReading {
    History {
        shell: HistoryShell,
        /// The file read, as `found` writes it.
        file: String,
        /// Every history file the host has, `file` among them: what the
        /// user may pick from when there is more than one.
        found: Vec<HistoryFile>,
        /// Each command once, the newest first.
        entries: Vec<HistoryEntry>,
        /// The file was longer than a reading takes
        /// ([`history_limit`]): older commands are left out.
        truncated: bool,
    },
    /// No history file, or not one the login can read.
    Missing,
    /// Not what the command prints: no `sh` there to run it.
    Unsupported,
}

/// What 历史命令 runs on the host: one line for `Connection::exec`. It reads
/// `picked` (the host's [`HostStore::history_file`]) when the host has it,
/// else the login shell's own, else the one changed last. A `picked` that
/// is no history file is left out, as if none were.
#[uniffi::export]
pub fn history_command(picked: Option<String>) -> String {
    history::command(picked.as_deref())
}

/// The command's output, as it came: zsh's file is not UTF-8 until it is
/// read.
#[uniffi::export]
pub fn parse_history(output: Vec<u8>) -> HistoryReading {
    match history::parse(&output) {
        Parsed::History(reading) => HistoryReading::History {
            shell: reading.shell.into(),
            file: reading.file,
            found: reading
                .found
                .into_iter()
                .map(|(shell, file)| HistoryFile {
                    shell: shell.into(),
                    file,
                })
                .collect(),
            truncated: reading.history.truncated(),
            entries: reading
                .history
                .entries()
                .iter()
                .map(|entry| HistoryEntry {
                    command: entry.command.clone(),
                    last_run: entry.last_run,
                    runs: u32::try_from(entry.runs).unwrap_or(u32::MAX),
                })
                .collect(),
        },
        Parsed::Missing => HistoryReading::Missing,
        Parsed::Unsupported => HistoryReading::Unsupported,
    }
}

/// The most of a history file a reading takes, in bytes, from its end.
#[uniffi::export]
pub fn history_limit() -> u64 {
    history::LIMIT
}

#[uniffi::export]
impl HostStore {
    /// The history file the user picked for the host's 历史命令; `None` for
    /// the one [`history_command`] finds, and for a host there is not.
    pub fn history_file(&self, host: u64) -> Option<String> {
        let data = self.shared.lock();
        data.saved_host(HostId(host))
            .and_then(|host| host.history_file.as_deref().map(str::to_owned))
    }

    /// Read `file` in the host's 历史命令 from now on, one of those the
    /// reading found; `None` for the one the app finds. Kept with the host
    /// and synced, as the desktop does. Only an SSH host has 历史命令.
    pub fn set_history_file(&self, host: u64, file: Option<String>) -> Result<(), StoreError> {
        self.shared.with_data(|data| {
            let id = HostId(host);
            let saved = data
                .saved_host(id)
                .filter(|host| !host.is_serial())
                .ok_or(StoreError::NotFound)?;
            if !saved.is_ssh() {
                return Err(StoreError::NotSsh);
            }
            if file
                .as_deref()
                .is_some_and(|file| !history::is_history_file(file))
            {
                return Err(StoreError::HistoryFile);
            }
            data.set_host_history_file(id, file.map(Into::into));
            Ok(())
        })?
    }
}
