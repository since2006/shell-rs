//! What the tests share: the script inside a command, and this machine's
//! `sh` to run it with.

/// The script of a command, `sh -c '<script>'`.
pub(crate) fn script(command: &str) -> &str {
    command
        .strip_prefix("sh -c '")
        .and_then(|rest| rest.strip_suffix('\''))
        .expect("one script in single quotes for sh -c")
}

/// What `script` prints when this machine's `sh` runs it.
#[cfg(unix)]
pub(crate) fn sh(script: &str) -> String {
    let output = std::process::Command::new("sh")
        .args(["-c", script])
        .output()
        .expect("sh runs");
    String::from_utf8(output.stdout).expect("text")
}

/// Whether this machine's `sh` reads `script` without a syntax error.
#[cfg(unix)]
pub(crate) fn sh_accepts(script: &str) -> bool {
    std::process::Command::new("sh")
        .args(["-n", "-c", script])
        .status()
        .expect("sh runs")
        .success()
}

/// A `/proc` and an `/etc` of the test's own, for a command to read in
/// place of this machine's.
#[cfg(unix)]
pub(crate) struct FakeRoot {
    root: tempfile::TempDir,
}

#[cfg(unix)]
impl FakeRoot {
    pub(crate) fn new() -> Self {
        Self {
            root: tempfile::tempdir().expect("temporary folder"),
        }
    }

    /// Write `text` to `path`, `proc/stat` say, under the root.
    pub(crate) fn write(&self, path: &str, text: &str) {
        let path = self.root.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        std::fs::write(path, text).expect("written");
    }

    pub(crate) fn folder(&self, path: &str) {
        std::fs::create_dir_all(self.root.path().join(path)).expect("folder");
    }

    /// `command`'s script, reading `/proc` and `/etc` under the root.
    pub(crate) fn script(&self, command: &str) -> String {
        let root = self.root.path().display();
        script(command)
            .replace("/proc/", &format!("{root}/proc/"))
            .replace("/etc/", &format!("{root}/etc/"))
    }
}
