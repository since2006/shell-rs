//! Why a command that changes something on a host did not do it: tmux's,
//! systemd's and `kill`'s, for the tools beside a terminal.

use shellrs_monitor::Refusal;

/// Why a command did not do what it was for; the app words it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum HostRefusal {
    /// The output does not end as the command makes it: cut short, or no
    /// `sh` there to run it.
    NoAnswer,
    /// It needs root: the login is not, and `sudo` asks for a password.
    NeedsRoot,
    /// It needs root, and the host has no `sudo`.
    NeedsRootNoSudo,
    /// The process is another user's, and the login is not root.
    NotPermitted,
    /// The process has exited already.
    Gone,
    /// What the program said, in its own words.
    Said { words: String },
    /// The program said nothing: the status it exited with.
    Status { status: String },
}

impl From<Refusal> for HostRefusal {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::NoAnswer => Self::NoAnswer,
            Refusal::NeedsRoot => Self::NeedsRoot,
            Refusal::NeedsRootNoSudo => Self::NeedsRootNoSudo,
            Refusal::NotPermitted => Self::NotPermitted,
            Refusal::Gone => Self::Gone,
            Refusal::Said(words) => Self::Said { words },
            Refusal::Status(status) => Self::Status { status },
        }
    }
}

/// `None` when the command did what it was for.
pub(crate) fn refusal(outcome: Result<(), Refusal>) -> Option<HostRefusal> {
    outcome.err().map(Into::into)
}
