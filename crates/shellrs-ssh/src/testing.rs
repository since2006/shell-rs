//! A real SSH server in the test's own process, for the tests of what is
//! built on this crate (the mobile bindings): a password login, a shell
//! that echoes what is typed, commands, and SFTP through this machine's
//! OpenSSH `sftp-server`. Only with the `testing` feature.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use russh::keys::{Algorithm, PrivateKey};
use russh::server::{self, Server as _};
use russh::{ChannelId, MethodKind, MethodSet, Sig};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::task::JoinHandle;

pub const TEST_USER: &str = "tester";
pub const TEST_PASSWORD: &str = "fixture-password";
/// The one-time code a [`PasswordBy::KeyboardAsksCode`] server takes.
pub const TEST_CODE: &str = "123456";

/// How the server takes the password.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasswordBy {
    /// By the password method only, as most servers.
    #[default]
    PasswordMethod,
    /// Both ways: keyboard-interactive asks `Password:` as its one hidden
    /// question, as OpenSSH with PAM.
    Either,
    /// Both offered, but only keyboard-interactive takes it: the password
    /// method refuses everything, the right password too, as NSFOCUS
    /// OSMS's bastion hosts do (issue #4).
    KeyboardOnly,
    /// Both offered: keyboard-interactive asks for a one-time code
    /// ([`TEST_CODE`]) instead, the password method takes the password.
    KeyboardAsksCode,
}

impl PasswordBy {
    fn methods(self) -> MethodSet {
        match self {
            PasswordBy::PasswordMethod => MethodSet::from(&[MethodKind::Password][..]),
            _ => MethodSet::from(&[MethodKind::Password, MethodKind::KeyboardInteractive][..]),
        }
    }
}

static FORKS: Mutex<()> = Mutex::new(());

/// Hold while starting a process, or while making a socket that must refuse
/// connections once it is closed: on macOS a process started in between
/// keeps a copy of the socket, and a closed listener still takes
/// connections. As the app's tests do.
pub fn no_forks() -> MutexGuard<'static, ()> {
    FORKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A port on 127.0.0.1 nothing listens on: connecting is refused.
pub fn closed_port() -> u16 {
    let _forks = no_forks();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("loopback");
    listener.local_addr().expect("bound").port()
}

/// The server, until dropped.
pub struct TestServer {
    pub port: u16,
    seen: Arc<Mutex<Seen>>,
    replies: Replies,
    banner: Banner,
    x11: X11,
    task: JoinHandle<()>,
}

/// What the server sends before the login, if anything.
type Banner = Arc<Mutex<Option<String>>>;

/// Whether the server refuses X11 forwarding, and the connection of the
/// last shell that asked for it, to open its X11 channels on.
#[derive(Clone, Default)]
struct X11 {
    refused: Arc<AtomicBool>,
    asked_on: Arc<Mutex<Option<server::Handle>>>,
}

/// How commands answer, when not by printing themselves.
type Replies = Arc<Mutex<HashMap<String, ExecReply>>>;

/// How a command answers instead of printing itself and succeeding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecReply {
    pub stdout: String,
    pub stderr: String,
    pub end: ReplyEnd,
}

/// How a command given an [`ExecReply`] ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplyEnd {
    /// It exits with this status.
    Status(u32),
    /// It prints, then runs until it is sent a signal, which ends it.
    Runs,
    /// The server refuses to run it.
    Refused,
}

/// What the server was told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// The terminal's size in cells: from the pty request, then from the
    /// last window change.
    pub size: Option<(u32, u32)>,
    pub commands: Vec<String>,
    /// The signals sent to commands, by name.
    pub signals: Vec<String>,
    /// The ways the client tried to sign in, in order: `password` and
    /// `keyboard-interactive`, each exchange of the latter once.
    pub sign_ins: Vec<&'static str>,
    /// What the last X11 request said: the authentication protocol, the
    /// cookie in hex and the screen.
    pub x11: Option<(String, String, u32)>,
}

impl TestServer {
    /// Start on the current runtime, serving SFTP in `directory`.
    pub async fn start(directory: PathBuf) -> std::io::Result<Self> {
        Self::start_with(
            directory,
            russh::Preferred::default(),
            PasswordBy::default(),
            Algorithm::Ed25519,
        )
        .await
    }

    /// [`Self::start`], taking the password as `by` says.
    pub async fn start_taking(directory: PathBuf, by: PasswordBy) -> std::io::Result<Self> {
        Self::start_with(
            directory,
            russh::Preferred::default(),
            by,
            Algorithm::Ed25519,
        )
        .await
    }

    /// [`Self::start`], agreeing only on the algorithms `preferred` lists:
    /// an old server's.
    pub async fn start_offering(
        directory: PathBuf,
        preferred: russh::Preferred,
    ) -> std::io::Result<Self> {
        Self::start_with(
            directory,
            preferred,
            PasswordBy::default(),
            Algorithm::Ed25519,
        )
        .await
    }

    /// [`Self::start`], with a host key of type `host_key`.
    pub async fn start_keyed(directory: PathBuf, host_key: Algorithm) -> std::io::Result<Self> {
        Self::start_with(
            directory,
            russh::Preferred::default(),
            PasswordBy::default(),
            host_key,
        )
        .await
    }

    async fn start_with(
        directory: PathBuf,
        preferred: russh::Preferred,
        by: PasswordBy,
        host_key: Algorithm,
    ) -> std::io::Result<Self> {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let key = PrivateKey::random(&mut russh::keys::key::safe_rng(), host_key)
            .map_err(std::io::Error::other)?;
        let config = Arc::new(server::Config {
            methods: by.methods(),
            keys: vec![key],
            auth_rejection_time: Duration::ZERO,
            auth_rejection_time_initial: Some(Duration::ZERO),
            preferred,
            ..Default::default()
        });
        let replies = Replies::default();
        let banner = Banner::default();
        let x11 = X11::default();
        let mut server = Listener {
            by,
            directory,
            seen: seen.clone(),
            replies: replies.clone(),
            banner: banner.clone(),
            x11: x11.clone(),
        };
        let task = tokio::spawn(async move {
            let _ = server.run_on_socket(config, &listener).await;
        });
        Ok(Self {
            port,
            seen,
            replies,
            banner,
            x11,
            task,
        })
    }

    pub fn seen(&self) -> Seen {
        lock(&self.seen).clone()
    }

    /// From now on `command` prints `output` rather than itself.
    pub fn reply(&self, command: &str, output: &str) {
        self.reply_with(
            command,
            ExecReply {
                stdout: output.into(),
                stderr: String::new(),
                end: ReplyEnd::Status(0),
            },
        );
    }

    /// From now on `command` answers as `reply` says.
    pub fn reply_with(&self, command: &str, reply: ExecReply) {
        lock(&self.replies).insert(command.into(), reply);
    }

    /// From now on the login starts with `banner`.
    pub fn banner(&self, banner: &str) {
        *lock(&self.banner) = Some(banner.into());
    }

    /// From now on X11 forwarding is refused, as by `X11Forwarding no`.
    pub fn refuse_x11(&self) {
        self.x11.refused.store(true, Ordering::Relaxed);
    }

    /// Open an X11 channel to the client, as for a program at
    /// `127.0.0.1:from` opening a window, on the connection of the last
    /// shell that asked for X11 forwarding, refused or not; `None` when
    /// none has, or the client refuses the channel.
    pub async fn open_x11(&self, from: u32) -> Option<russh::ChannelStream<server::Msg>> {
        let handle = lock(&self.x11.asked_on).clone()?;
        let channel = handle.channel_open_x11("127.0.0.1", from).await.ok()?;
        Some(channel.into_stream())
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Listener {
    by: PasswordBy,
    directory: PathBuf,
    seen: Arc<Mutex<Seen>>,
    replies: Replies,
    banner: Banner,
    x11: X11,
}

impl server::Server for Listener {
    type Handler = Handler;

    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Handler {
        Handler {
            by: self.by,
            directory: self.directory.clone(),
            seen: self.seen.clone(),
            replies: self.replies.clone(),
            banner: self.banner.clone(),
            x11: self.x11.clone(),
            channels: HashMap::new(),
            shells: HashSet::new(),
            running: HashSet::new(),
        }
    }
}

struct Handler {
    by: PasswordBy,
    directory: PathBuf,
    seen: Arc<Mutex<Seen>>,
    replies: Replies,
    banner: Banner,
    x11: X11,
    channels: HashMap<ChannelId, russh::Channel<server::Msg>>,
    /// The channels running the shell: russh hands every channel's data to
    /// `data`, SFTP's too.
    shells: HashSet<ChannelId>,
    /// The channels of commands that run until signalled.
    running: HashSet<ChannelId>,
}

impl server::Handler for Handler {
    type Error = anyhow::Error;

    async fn authentication_banner(&mut self) -> anyhow::Result<Option<String>> {
        Ok(lock(&self.banner).clone())
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> anyhow::Result<server::Auth> {
        lock(&self.seen).sign_ins.push("password");
        Ok(
            if user == TEST_USER && password == TEST_PASSWORD && self.by != PasswordBy::KeyboardOnly
            {
                server::Auth::Accept
            } else {
                // As OpenSSH: asked again, not dropped.
                server::Auth::Reject {
                    proceed_with_methods: Some(self.by.methods()),
                    partial_success: false,
                }
            },
        )
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<server::Response<'a>>,
    ) -> anyhow::Result<server::Auth> {
        let (question, expected) = match self.by {
            PasswordBy::PasswordMethod => return Ok(server::Auth::reject()),
            PasswordBy::Either | PasswordBy::KeyboardOnly => ("Password: ", TEST_PASSWORD),
            PasswordBy::KeyboardAsksCode => ("Verification code: ", TEST_CODE),
        };
        let Some(mut answers) = response else {
            lock(&self.seen).sign_ins.push("keyboard-interactive");
            return Ok(server::Auth::Partial {
                name: "".into(),
                instructions: "".into(),
                prompts: vec![(question.into(), false)].into(),
            });
        };
        let answer = answers.next();
        Ok(
            if user == TEST_USER && answer.as_deref() == Some(expected.as_bytes()) {
                server::Auth::Accept
            } else {
                server::Auth::Reject {
                    proceed_with_methods: Some(self.by.methods()),
                    partial_success: false,
                }
            },
        )
    }

    async fn channel_open_session(
        &mut self,
        channel: russh::Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> anyhow::Result<()> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _: &str,
        columns: u32,
        rows: u32,
        _: u32,
        _: u32,
        _: &[(russh::Pty, u32)],
        session: &mut server::Session,
    ) -> anyhow::Result<()> {
        lock(&self.seen).size = Some((columns, rows));
        session.channel_success(channel)?;
        Ok(())
    }

    async fn x11_request(
        &mut self,
        channel: ChannelId,
        _: bool,
        protocol: &str,
        cookie: &str,
        screen: u32,
        session: &mut server::Session,
    ) -> anyhow::Result<()> {
        lock(&self.seen).x11 = Some((protocol.into(), cookie.into(), screen));
        // Kept either way: a client must refuse channels it did not get.
        *lock(&self.x11.asked_on) = Some(session.handle());
        if self.x11.refused.load(Ordering::Relaxed) {
            session.channel_failure(channel)?;
        } else {
            session.channel_success(channel)?;
        }
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut server::Session,
    ) -> anyhow::Result<()> {
        self.shells.insert(channel);
        session.channel_success(channel)?;
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        _: ChannelId,
        columns: u32,
        rows: u32,
        _: u32,
        _: u32,
        _: &mut server::Session,
    ) -> anyhow::Result<()> {
        lock(&self.seen).size = Some((columns, rows));
        Ok(())
    }

    /// The shell echoes what is typed; `exit` and a newline end it with
    /// status 3.
    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> anyhow::Result<()> {
        if !self.shells.contains(&channel) {
            return Ok(());
        }
        if data == b"exit\n" {
            session.exit_status_request(channel, 3)?;
            session.eof(channel)?;
            session.close(channel)?;
        } else {
            session.data(channel, data.to_vec())?;
        }
        Ok(())
    }

    /// A command prints itself and succeeds, or answers as its reply says.
    async fn exec_request(
        &mut self,
        channel: ChannelId,
        command: &[u8],
        session: &mut server::Session,
    ) -> anyhow::Result<()> {
        let command = String::from_utf8_lossy(command).into_owned();
        lock(&self.seen).commands.push(command.clone());
        let reply = lock(&self.replies)
            .get(&command)
            .cloned()
            .unwrap_or_else(|| ExecReply {
                stdout: format!("{command}\n"),
                stderr: String::new(),
                end: ReplyEnd::Status(0),
            });
        if reply.end == ReplyEnd::Refused {
            session.channel_failure(channel)?;
            return Ok(());
        }
        session.channel_success(channel)?;
        if !reply.stdout.is_empty() {
            session.data(channel, reply.stdout.into_bytes())?;
        }
        if !reply.stderr.is_empty() {
            session.extended_data(channel, 1, reply.stderr.into_bytes())?;
        }
        match reply.end {
            ReplyEnd::Status(status) => {
                session.exit_status_request(channel, status)?;
                session.eof(channel)?;
                session.close(channel)?;
            }
            ReplyEnd::Runs => {
                self.running.insert(channel);
            }
            ReplyEnd::Refused => unreachable!("answered above"),
        }
        Ok(())
    }

    /// A signal ends a command that runs until signalled, as killed by it.
    async fn signal(
        &mut self,
        channel: ChannelId,
        signal: Sig,
        session: &mut server::Session,
    ) -> anyhow::Result<()> {
        lock(&self.seen).signals.push(format!("{signal:?}"));
        if self.running.remove(&channel) {
            session.exit_signal_request(channel, signal, false, "", "")?;
            session.eof(channel)?;
            session.close(channel)?;
        }
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut server::Session,
    ) -> anyhow::Result<()> {
        let Some(stream) = self.channels.remove(&channel).filter(|_| name == "sftp") else {
            session.channel_failure(channel)?;
            return Ok(());
        };
        let Some(executable) = sftp_server() else {
            session.channel_failure(channel)?;
            return Ok(());
        };
        session.channel_success(channel)?;
        let mut child = {
            let _forks = no_forks();
            tokio::process::Command::new(executable)
                .current_dir(&self.directory)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn()?
        };
        let (mut input, mut output) = (
            child.stdin.take().expect("piped"),
            child.stdout.take().expect("piped"),
        );
        let (mut reader, mut writer) = tokio::io::split(stream.into_stream());
        tokio::spawn(async move {
            tokio::select! {
                _ = async {
                    tokio::io::copy(&mut reader, &mut input).await?;
                    input.shutdown().await
                } => {}
                _ = tokio::io::copy(&mut output, &mut writer) => {}
            }
            let _ = writer.shutdown().await;
            let _ = child.kill().await;
            let mut rest = Vec::new();
            let _ = output.read_to_end(&mut rest).await;
        });
        Ok(())
    }
}

/// Whether this machine has OpenSSH's `sftp-server` to serve SFTP with.
pub fn has_sftp_server() -> bool {
    sftp_server().is_some()
}

/// This machine's OpenSSH `sftp-server`, if it has one.
fn sftp_server() -> Option<&'static str> {
    [
        "/usr/libexec/sftp-server",
        "/usr/lib/openssh/sftp-server",
        "/usr/lib/ssh/sftp-server",
    ]
    .into_iter()
    .find(|path| std::path::Path::new(path).exists())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
