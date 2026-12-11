//! 导入主机: the hosts OpenSSH already knows about, read from
//! `~/.ssh/config` or `~/.ssh/known_hosts`, or those another client keeps
//! (Tabby, Xshell, MobaXterm, SecureCRT, electerm), previewed in a dialog and added
//! to the store. Existing hosts are never changed: an import only adds.
//! The other clients' passwords are not read: most keep them encrypted or
//! in a keychain of their own; an electerm export's cleartext ones are
//! left out too.

mod dialog;
mod electerm;
mod known_hosts;
mod mobaxterm;
mod plan;
mod securecrt;
mod ssh_config;
mod tabby;
mod xshell;

use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

pub use dialog::{ImportHandler, ImportOutcome, open_import_dialog};
use plan::{ImportRow, RowAuth, apply_import, import_rows, plan_import};

use super::{DEFAULT_KEY_FILES, DEFAULT_USER, ProtocolKind, SSH_PORT};

/// Where an import reads its hosts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportSource {
    /// `~/.ssh/config`: the hosts it names, with their settings.
    SshConfig,
    /// `~/.ssh/known_hosts`: the hosts OpenSSH has connected to.
    KnownHosts,
    /// Tabby's `config.yaml`: its SSH and Telnet profiles, in their groups.
    Tabby,
    /// A folder of Xshell's sessions (`.xsh`), its folders the groups.
    Xshell,
    /// MobaXterm's `MobaXterm.ini`, or sessions it exported
    /// (`.mxtsessions`): the SSH and Telnet ones, in their folders.
    MobaXterm,
    /// A folder of SecureCRT's sessions (`.ini`), its folders the groups.
    SecureCrt,
    /// An electerm export JSON: its SSH and Telnet bookmarks, in their groups.
    Electerm,
}

impl ImportSource {
    /// Where the source keeps its hosts on this computer: a file, or for
    /// [`Self::is_folder`] a folder. `ssh_dir` is `~/.ssh`; the other
    /// clients' places are found from the home it is in, which tests put
    /// elsewhere.
    pub fn default_path(self, ssh_dir: &Path) -> PathBuf {
        let places = Places::around(ssh_dir);
        match self {
            ImportSource::SshConfig => ssh_dir.join("config"),
            ImportSource::KnownHosts => ssh_dir.join("known_hosts"),
            ImportSource::Tabby => places.config.join("tabby").join("config.yaml"),
            ImportSource::Xshell => xshell::default_folder(&places.documents),
            ImportSource::MobaXterm => places.config.join("MobaXterm").join("MobaXterm.ini"),
            ImportSource::SecureCrt => securecrt::default_folder(&places),
            ImportSource::Electerm => electerm::default_file(&places),
        }
    }

    /// Whether the source is a folder of session files, chosen as a folder.
    pub fn is_folder(self) -> bool {
        matches!(self, ImportSource::Xshell | ImportSource::SecureCrt)
    }
}

/// The folders other programs keep their settings in: the system's own,
/// or, for a home a test made, the same places under it.
struct Places {
    home: PathBuf,
    /// `~/Library/Application Support`, `%APPDATA%`, `~/.config`.
    config: PathBuf,
    documents: PathBuf,
    downloads: PathBuf,
    desktop: PathBuf,
}

impl Places {
    fn around(ssh_dir: &Path) -> Self {
        let home = home_of(ssh_dir);
        let real = dirs::home_dir().is_some_and(|real| real == home);
        let config = real
            .then(dirs::config_dir)
            .flatten()
            .unwrap_or_else(|| config_under(&home));
        let under = |system: fn() -> Option<PathBuf>, name: &str| {
            real.then(system)
                .flatten()
                .unwrap_or_else(|| home.join(name))
        };
        Self {
            documents: under(dirs::document_dir, "Documents"),
            downloads: under(dirs::download_dir, "Downloads"),
            desktop: under(dirs::desktop_dir, "Desktop"),
            home,
            config,
        }
    }
}

/// Where the system keeps programs' settings under `home`.
fn config_under(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else if cfg!(windows) {
        home.join("AppData").join("Roaming")
    } else {
        home.join(".config")
    }
}

/// A host a source names, as the source gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportCandidate {
    pub name: String,
    /// The group the source has it in, as a path such as `生产/华东`;
    /// empty for none.
    pub group: String,
    /// SSH, or Telnet from the other clients. Never serial.
    pub protocol: ProtocolKind,
    pub address: String,
    pub port: u16,
    pub user: String,
    /// A private key the host logs in with that a host without one would
    /// not try anyway: the file is there, is no public key and is not one
    /// of the default keys.
    pub identity: Option<PathBuf>,
    /// A `ProxyCommand`, with its `%h`/`%p`/`%r` tokens still to be
    /// expanded for the host when it connects.
    pub proxy_command: Option<String>,
}

/// What reading a source found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportScan {
    pub candidates: Vec<ImportCandidate>,
    /// known_hosts entries whose names are hashed, so cannot be read back.
    pub hashed: usize,
}

/// The outcome of reading a source's file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportLoad {
    Loaded(ImportScan),
    Missing,
    Failed(String),
}

/// The most of a file an import reads: far more than any real
/// configuration, little enough that a wrong pick cannot stall the app.
const MAX_FILE_SIZE: u64 = 16 * 1024 * 1024;

/// Read `path` as `source`. Blocking: it reads files and checks that the
/// key files named exist, so it runs on the background executor.
/// `ssh_dir` is where relative includes resolve and what `~` is under.
pub fn read_source(source: ImportSource, path: &Path, ssh_dir: &Path) -> ImportLoad {
    if source.is_folder() {
        return read_folder(source, path, ssh_dir);
    }
    let bytes = match read_capped(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return ImportLoad::Missing,
        Err(error) => return ImportLoad::Failed(error.to_string()),
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let home = home_of(ssh_dir);
    let mut scan = match source {
        ImportSource::SshConfig => {
            let config = ssh_config::SshConfig::parse_with_includes(&text, ssh_dir, &home);
            let local_user = local_user_name();
            let candidates = config
                .hosts(&home, &local_user)
                .into_iter()
                .map(|mut candidate| {
                    candidate.identity = candidate
                        .identity
                        .filter(|path| usable_identity(path, ssh_dir));
                    candidate
                })
                .collect();
            ImportScan {
                candidates,
                hashed: 0,
            }
        }
        ImportSource::KnownHosts => known_hosts::parse(&text),
        ImportSource::Tabby => match tabby::parse(&text, ssh_dir) {
            Ok(candidates) => found(candidates),
            Err(error) => return ImportLoad::Failed(error),
        },
        ImportSource::MobaXterm => found(mobaxterm::parse(
            &super::xshell_session::decode(&bytes),
            ssh_dir,
        )),
        ImportSource::Electerm => match electerm::parse(&text) {
            Ok(candidates) => found(candidates),
            Err(error) => return ImportLoad::Failed(error),
        },
        ImportSource::Xshell | ImportSource::SecureCrt => unreachable!("read as a folder"),
    };
    scan.candidates.retain(|candidate| !is_git_host(candidate));
    ImportLoad::Loaded(scan)
}

/// A folder of session files, each in the group of the folder it is in
/// under `path`. A single file is read as a folder of one.
fn read_folder(source: ImportSource, path: &Path, ssh_dir: &Path) -> ImportLoad {
    let files = match std::fs::metadata(path) {
        Ok(meta) if meta.is_dir() => match session_files(path, folder_extension(source)) {
            Ok(files) => files,
            Err(error) => return ImportLoad::Failed(error.to_string()),
        },
        Ok(_) => vec![(path.to_path_buf(), String::new())],
        Err(error) if error.kind() == io::ErrorKind::NotFound => return ImportLoad::Missing,
        Err(error) => return ImportLoad::Failed(error.to_string()),
    };
    let candidates = files
        .into_iter()
        .filter_map(|(file, group)| {
            let bytes = read_capped(&file).ok()?;
            let text = super::xshell_session::decode(&bytes);
            let name = file.file_stem()?.to_string_lossy().into_owned();
            match source {
                ImportSource::Xshell => xshell::parse(&text, name, group),
                ImportSource::SecureCrt => securecrt::parse(&text, name, group, ssh_dir),
                _ => None,
            }
        })
        .filter(|candidate| !is_git_host(candidate))
        .collect();
    ImportLoad::Loaded(found(candidates))
}

fn folder_extension(source: ImportSource) -> &'static str {
    match source {
        ImportSource::SecureCrt => "ini",
        _ => "xsh",
    }
}

fn found(candidates: Vec<ImportCandidate>) -> ImportScan {
    ImportScan {
        candidates,
        hashed: 0,
    }
}

/// Far more session files than anyone keeps, and folders deeper than any
/// client makes: a wrong pick (the whole disk) stops there.
const MAX_SESSION_FILES: usize = 20_000;
const MAX_FOLDER_DEPTH: usize = 16;

/// The files ending in `.<extension>` under `root`, each with the folders
/// between it and `root` as a group path (`生产/华东`), in name order,
/// folder by folder. Links are not followed.
fn session_files(root: &Path, extension: &str) -> io::Result<Vec<(PathBuf, String)>> {
    let mut found = Vec::new();
    let mut folders = vec![(root.to_path_buf(), Vec::<String>::new())];
    while let Some((folder, groups)) = folders.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&folder)?.filter_map(Result::ok).collect();
        entries.sort_by_key(|entry| entry.file_name());
        let mut subfolders = Vec::new();
        for entry in entries {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir() && groups.len() < MAX_FOLDER_DEPTH {
                let mut inside = groups.clone();
                inside.push(name);
                subfolders.push((entry.path(), inside));
            } else if kind.is_file()
                && Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
            {
                found.push((entry.path(), groups.join("/")));
                if found.len() >= MAX_SESSION_FILES {
                    return Ok(found);
                }
            }
        }
        // Popped from the end: the first subfolder comes next.
        folders.extend(subfolders.into_iter().rev());
    }
    Ok(found)
}

/// Git hosting services' SSH addresses: they push and pull, no shell.
const GIT_HOSTS: &[&str] = &[
    "github.com",
    "ssh.github.com",
    "gitlab.com",
    "altssh.gitlab.com",
    "bitbucket.org",
    "altssh.bitbucket.org",
    "ssh.dev.azure.com",
    "vs-ssh.visualstudio.com",
    "codeberg.org",
    "git.sr.ht",
    "gitee.com",
    "gitcode.com",
    "jihulab.com",
    "e.coding.net",
    "codeup.aliyun.com",
];

/// Whether a host is for Git, not for logging in: it logs in as `git`, or
/// is a Git hosting service.
fn is_git_host(candidate: &ImportCandidate) -> bool {
    candidate.user == "git"
        || GIT_HOSTS
            .iter()
            .any(|host| candidate.address.eq_ignore_ascii_case(host))
}

/// A file's bytes, up to [`MAX_FILE_SIZE`].
fn read_capped(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE_SIZE)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The home directory an SSH directory sits in, for `~` and `%d`.
fn home_of(ssh_dir: &Path) -> PathBuf {
    ssh_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| ssh_dir.to_path_buf())
}

/// Whether a key file is worth a credential of its own: it is there, it is
/// no public key, and it is not one of the default keys a host without a
/// password tries anyway.
fn usable_identity(path: &Path, ssh_dir: &Path) -> bool {
    let public = path.extension().is_some_and(|extension| extension == "pub");
    let default = DEFAULT_KEY_FILES
        .iter()
        .any(|name| path == ssh_dir.join(name));
    !public && !default && path.is_file()
}

/// The name of the user running ShellRS: whom OpenSSH logs in as when
/// nothing names a user.
fn local_user_name() -> String {
    ["USER", "USERNAME"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .map(|name| name.trim().to_string())
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_USER.to_string())
}

/// Whether `text` matches `pattern`, where `*` stands for any run of
/// characters and `?` for any one, as in OpenSSH's patterns and glob(3).
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    // Where the last `*` was, and where in the text it started matching.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some('?') => {
                p += 1;
                t += 1;
            }
            Some(c) if *c == text[t] => {
                p += 1;
                t += 1;
            }
            _ => match star {
                Some((star_p, star_t)) => {
                    p = star_p + 1;
                    t = star_t + 1;
                    star = Some((star_p, star_t + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

fn has_wildcard(text: &str) -> bool {
    text.contains(['*', '?'])
}

/// The port a source gives, when it is one: OpenSSH refuses 0 too.
fn parse_port(text: &str) -> Option<u16> {
    text.parse::<u16>().ok().filter(|port| *port != 0)
}

/// The port when a source names none.
const DEFAULT_PORT: u16 = SSH_PORT;

/// Telnet's port, for a Telnet session that names none.
const TELNET_PORT: u16 = 23;

/// The port a protocol has when the source names none.
fn default_port(protocol: ProtocolKind) -> u16 {
    match protocol {
        ProtocolKind::Telnet => TELNET_PORT,
        _ => DEFAULT_PORT,
    }
}

/// A group path from a client's folders, however it separates them
/// (`\`, `/`): their names joined by `/`, blank ones dropped.
fn group_path(text: &str) -> String {
    text.split(['\\', '/'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards_match_like_openssh_patterns() {
        assert!(wildcard_match("*", ""));
        assert!(wildcard_match("web-*", "web-01"));
        assert!(wildcard_match("*.example.com", "a.b.example.com"));
        assert!(wildcard_match("db-??", "db-01"));
        assert!(!wildcard_match("db-??", "db-1"));
        assert!(wildcard_match("a*b*c", "aXXbYYc"));
        assert!(!wildcard_match("a*b*c", "aXXbYY"));
        assert!(wildcard_match("config.d", "config.d"));
        assert!(!wildcard_match("config", "configs"));
    }

    #[test]
    fn a_key_file_needs_a_credential_only_when_nothing_else_tries_it() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        for name in ["id_ed25519", "deploy", "deploy.pub"] {
            std::fs::write(ssh.join(name), "key").unwrap();
        }
        assert!(usable_identity(&ssh.join("deploy"), &ssh));
        assert!(!usable_identity(&ssh.join("deploy.pub"), &ssh));
        assert!(!usable_identity(&ssh.join("id_ed25519"), &ssh));
        assert!(!usable_identity(&ssh.join("missing"), &ssh));
        assert!(!usable_identity(&ssh, &ssh));
    }

    #[test]
    fn git_hosts_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        std::fs::write(
            ssh.join("config"),
            "Host github.com\n  User git\nHost gitea\n  User git\n\
             Host gl\n  HostName GitLab.com\nHost web\n  User deploy\n",
        )
        .unwrap();
        std::fs::write(
            ssh.join("known_hosts"),
            "github.com,140.82.112.3 ssh-ed25519 AAAA\n\
             [ssh.github.com]:443 ssh-ed25519 AAAA\n\
             10.0.0.1 ssh-ed25519 AAAA\n",
        )
        .unwrap();
        let names = |source| match read_source(source, &source.default_path(&ssh), &ssh) {
            ImportLoad::Loaded(scan) => scan
                .candidates
                .into_iter()
                .map(|host| host.name)
                .collect::<Vec<_>>(),
            load => panic!("{load:?}"),
        };
        assert_eq!(names(ImportSource::SshConfig), ["web"]);
        assert_eq!(names(ImportSource::KnownHosts), ["10.0.0.1"]);
    }

    /// `text` as Xshell writes it: UTF-16 with a byte order mark.
    fn utf16(text: &str) -> Vec<u8> {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        bytes
    }

    fn hosts(load: ImportLoad) -> Vec<(String, String, ProtocolKind, String)> {
        match load {
            ImportLoad::Loaded(scan) => scan
                .candidates
                .into_iter()
                .map(|host| (host.name, host.group, host.protocol, host.address))
                .collect(),
            load => panic!("{load:?}"),
        }
    }

    #[test]
    fn a_folder_of_xshell_sessions_is_read_with_its_subfolders_as_groups() {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        let sessions = home.path().join("Sessions");
        let session = |protocol: &str, host: &str| {
            utf16(&format!(
                "[CONNECTION]\r\nHost={host}\r\nProtocol={protocol}\r\nPort=22\r\n"
            ))
        };
        std::fs::create_dir_all(sessions.join("生产").join("华东")).unwrap();
        std::fs::write(sessions.join("跳板.xsh"), session("SSH", "10.0.0.1")).unwrap();
        std::fs::write(
            sessions.join("生产").join("华东").join("web.xsh"),
            session("SSH", "10.0.1.1"),
        )
        .unwrap();
        std::fs::write(
            sessions.join("生产").join("sw.xsh"),
            session("TELNET", "10.0.2.1"),
        )
        .unwrap();
        std::fs::write(
            sessions.join("生产").join("rdp.xsh"),
            session("RLOGIN", "10.0.3.1"),
        )
        .unwrap();
        std::fs::write(sessions.join("gitee.xsh"), session("SSH", "gitee.com")).unwrap();
        std::fs::write(sessions.join("notes.txt"), session("SSH", "10.0.4.1")).unwrap();
        assert_eq!(
            hosts(read_source(ImportSource::Xshell, &sessions, &ssh)),
            [
                (
                    "跳板".into(),
                    "".into(),
                    ProtocolKind::Ssh,
                    "10.0.0.1".into()
                ),
                (
                    "sw".into(),
                    "生产".into(),
                    ProtocolKind::Telnet,
                    "10.0.2.1".into()
                ),
                (
                    "web".into(),
                    "生产/华东".into(),
                    ProtocolKind::Ssh,
                    "10.0.1.1".into()
                ),
            ]
        );
        // One file chosen is a folder of one; a folder not there is missing.
        assert_eq!(
            hosts(read_source(
                ImportSource::Xshell,
                &sessions.join("跳板.xsh"),
                &ssh
            ))
            .len(),
            1
        );
        assert_eq!(
            read_source(ImportSource::Xshell, &home.path().join("none"), &ssh),
            ImportLoad::Missing
        );
    }

    #[test]
    fn a_folder_of_securecrt_sessions_leaves_out_folder_settings_and_defaults() {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        let sessions = home.path().join("Sessions");
        let session = |host: &str| {
            format!(
                "\u{feff}S:\"Protocol Name\"=SSH2\r\nS:\"Hostname\"={host}\r\nD:\"[SSH2] Port\"=00000016\r\n"
            )
        };
        std::fs::create_dir_all(sessions.join("生产")).unwrap();
        std::fs::write(sessions.join("Default.ini"), session("template")).unwrap();
        std::fs::write(
            sessions.join("__FolderData__.ini"),
            "S:\"Folder List\"=生产\r\n",
        )
        .unwrap();
        std::fs::write(sessions.join("生产").join("__FolderData__.ini"), "").unwrap();
        std::fs::write(sessions.join("生产").join("db.ini"), session("10.0.5.1")).unwrap();
        assert_eq!(
            hosts(read_source(ImportSource::SecureCrt, &sessions, &ssh)),
            [(
                "db".into(),
                "生产".into(),
                ProtocolKind::Ssh,
                "10.0.5.1".into()
            )]
        );
    }

    #[test]
    fn group_paths_take_either_separator() {
        assert_eq!(group_path("生产\\华东"), "生产/华东");
        assert_eq!(group_path(" /生产// 华东 /"), "生产/华东");
        assert_eq!(group_path(""), "");
    }

    #[test]
    fn a_missing_file_is_told_apart_from_one_that_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let ssh = dir.path().join(".ssh");
        assert_eq!(
            read_source(ImportSource::SshConfig, &ssh.join("config"), &ssh),
            ImportLoad::Missing
        );
        assert!(matches!(
            read_source(ImportSource::KnownHosts, dir.path(), &ssh),
            ImportLoad::Failed(_)
        ));
    }
}
