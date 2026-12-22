//! Why a command run on a host to change something did not do it: tmux's,
//! systemd's and `kill`'s. The app puts it into words.

/// Why a command did not do what it was for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The output does not end as the command makes it: cut short, or no
    /// `sh` there to run it.
    NoAnswer,
    /// It needs root, which the login is not, and `sudo` asks for a
    /// password.
    NeedsRoot,
    /// It needs root, and there is no `sudo`.
    NeedsRootNoSudo,
    /// The process is another user's, and the login is not root.
    NotPermitted,
    /// The process has exited already.
    Gone,
    /// What the program said, in its own words.
    Said(String),
    /// The program said nothing: the status it exited with.
    Status(String),
}

impl Refusal {
    /// The first line of what the program said, or its status when it said
    /// nothing.
    pub(crate) fn first_line(said: &str, status: &str) -> Self {
        match said.lines().map(str::trim).find(|line| !line.is_empty()) {
            Some(line) => Self::Said(line.to_owned()),
            None => Self::Status(status.to_owned()),
        }
    }
}

/// What a command that ends with `echo @@status $?` printed: what the
/// program said, and its status.
pub(crate) fn answer(output: &str) -> Result<(&str, &str), Refusal> {
    let (said, status) = output.rsplit_once("@@status").ok_or(Refusal::NoAnswer)?;
    Ok((said.trim(), status.trim()))
}
