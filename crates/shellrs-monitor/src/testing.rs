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

/// A folder of programs standing in for the host's, and the only one on the
/// `PATH` a script runs with: the machine's own must not answer for
/// themselves, or a machine with an NVIDIA card or Docker of its own would
/// say the tool is there when the test means it is not.
#[cfg(unix)]
pub(crate) struct Tools {
    folder: tempfile::TempDir,
}

#[cfg(unix)]
impl Tools {
    pub(crate) fn new() -> Self {
        Self {
            folder: tempfile::tempdir().expect("temporary folder"),
        }
    }

    /// A program `name` that runs `body` with `sh`.
    pub(crate) fn tool(&self, name: &str, body: &str) {
        use std::os::unix::fs::PermissionsExt;

        let path = self.folder.path().join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}")).expect("written");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("executable");
    }

    /// This machine's own `names`, which the script uses as they are.
    pub(crate) fn borrow(&self, names: &[&str]) {
        for name in names {
            let real = std::env::var_os("PATH")
                .as_deref()
                .map(std::env::split_paths)
                .into_iter()
                .flatten()
                .map(|folder| folder.join(name))
                .find(|path| path.is_file())
                .unwrap_or_else(|| std::path::PathBuf::from("/bin").join(name));
            std::os::unix::fs::symlink(real, self.folder.path().join(name)).expect("linked");
        }
    }

    pub(crate) fn remove(&self, name: &str) {
        std::fs::remove_file(self.folder.path().join(name)).expect("removed");
    }

    /// A file of the test's own beside the programs, by its path.
    pub(crate) fn file(&self, name: &str, text: &str) -> String {
        let path = self.folder.path().join(name);
        std::fs::write(&path, text).expect("written");
        path.display().to_string()
    }

    /// The folder, for a `PATH`.
    pub(crate) fn path(&self) -> String {
        self.folder.path().display().to_string()
    }

    /// What `script` prints run by this machine's `sh` with only the
    /// folder on the `PATH`.
    pub(crate) fn sh(&self, script: &str) -> String {
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", script])
            .env("PATH", self.path())
            .output()
            .expect("sh runs");
        String::from_utf8(output.stdout).expect("text")
    }
}
