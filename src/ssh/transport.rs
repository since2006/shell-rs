use super::describe::{
    describe_channel_error, describe_error, describe_login_error, describe_lost,
};
use super::{
    ChannelError, ConnectError, HostOsProbe, LATENCY_INTERVAL, ProbeOutcome, PtySize,
    SshConnectionConfig, SshConnector, SshHandle, SshPrompts, hang_up,
    host_needs_legacy_algorithms, open_exec, open_probe, open_sftp_channel, open_shell, resize_pty,
    round_trip, run_exec, run_terminal_worker, why_lost, write_shell,
};
use crate::{
    connection::{Latency, RememberedSecrets},
    host::{HostLogin, HostOs},
    i18n::t,
    terminal::{
        BackgroundCommand, ExecChannelRequest, ExecRequest, RemoteTerminalTransportProvider,
        SftpChannel, SftpChannelRequest, SharedTerminalTransportFactory, TerminalSize,
        TerminalTransport, TerminalTransportCommand, TerminalTransportEvent,
        TerminalTransportFactory, X11Status,
    },
};
use anyhow::{Result, anyhow, bail};
use async_channel::Sender;
use russh::{Channel, ChannelMsg, client};
use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    sync::{Arc, mpsc},
    task::{Context, Poll},
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{mpsc as tokio_mpsc, watch};
use tokio::time::MissedTickBehavior;
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
/// What the server is told when ShellRS ends a terminal's connection; it
/// shows in the server's log.
const GOODBYE: &str = "ShellRS closed the terminal";
/// How long a command run beside the shell may take. Generous: a slow disk
/// can hold `df` up for seconds.
const EXEC_TIMEOUT: Duration = Duration::from_secs(10);

/// How long the host-operating-system probe's channel may take to open: a
/// host that has not answered by then is not asked.
const PROBE_PATIENCE: Duration = Duration::from_secs(10);
/// The most output kept from a command run beside the shell; the rest is
/// dropped.
const EXEC_OUTPUT_LIMIT: usize = 1 << 20;

/// Production remote-terminal adapter for the shared SSH connector.
pub struct SshTerminalTransportProvider {
    connector: SshConnector,
}
impl SshTerminalTransportProvider {
    pub fn with_connector(connector: SshConnector) -> Self {
        Self { connector }
    }
}
impl RemoteTerminalTransportProvider for SshTerminalTransportProvider {
    fn factory_for(
        &self,
        login: &HostLogin,
        remembered: &RememberedSecrets,
    ) -> SharedTerminalTransportFactory {
        Arc::new(SshTerminalTransport {
            config: SshConnectionConfig::from(login),
            pool_key: super::pool::pool_key(login),
            connector: self.connector.remembering(remembered),
        })
    }
}

/// One host's connection settings. It is its own factory: every launch
/// and restart runs a fresh copy.
#[derive(Clone)]
struct SshTerminalTransport {
    config: SshConnectionConfig,
    connector: SshConnector,
    /// Pool entry of this host, None for a shell-only host.
    pool_key: Option<String>,
}

impl TerminalTransportFactory for SshTerminalTransport {
    fn create(&self) -> Box<dyn TerminalTransport> {
        Box::new(self.clone())
    }
}

impl TerminalTransport for SshTerminalTransport {
    fn run(
        self: Box<Self>,
        initial_size: TerminalSize,
        commands: mpsc::Receiver<TerminalTransportCommand>,
        events: Sender<TerminalTransportEvent>,
    ) -> Result<()> {
        run_terminal_worker(commands, events.clone(), |broker, io_rx| {
            self.run_async(initial_size, broker, io_rx, events)
        })
    }
}

impl SshTerminalTransport {
    async fn run_async(
        &self,
        initial_size: TerminalSize,
        broker: Arc<SshPrompts>,
        mut io_rx: tokio_mpsc::UnboundedReceiver<TerminalTransportCommand>,
        events: Sender<TerminalTransportEvent>,
    ) -> Result<()> {
        // Said in the terminal: down to the cause, which says what to fix.
        let connected = match &self.pool_key {
            Some(key) => super::pool::acquire(key, &self.connector, &self.config, broker.clone())
                .await
                .map(|pooled| {
                    (
                        pooled.handle,
                        pooled.fingerprint,
                        pooled.x11,
                        Some(pooled.lease),
                    )
                }),
            None => self
                .connector
                .connect_terminal(&self.config, broker.clone())
                .await
                .map(|(handle, fingerprint, x11)| (Arc::new(handle), fingerprint, x11, None)),
        };
        let (mut handle, mut fingerprint, mut x11, mut lease) = match connected {
            Ok(connected) => connected,
            Err(error) => {
                // The fix is a click away.
                if host_needs_legacy_algorithms(&error) {
                    let _ = events
                        .send(TerminalTransportEvent::NeedsLegacyAlgorithms)
                        .await;
                }
                bail!(describe_login_error(&error));
            }
        };
        let mut shutdown = broker.shutdown_receiver();
        let size = pty_size(initial_size);
        let mut channel = tokio::select! {
            result = open_shell(&handle, "xterm-256color", size, x11.as_deref()) => {
                match (result, lease.take(), &self.pool_key) {
                    (Ok(channel), lease_back, _) => {
                        lease = lease_back;
                        channel
                    }
                    // A pooled connection that died or went half-open since it
                    // was pooled: drop it and log in afresh, once.
                    (Err(_), Some(old), Some(key)) => {
                        super::pool::evict(&old);
                        drop(old);
                        let pooled = super::pool::acquire(
                            key,
                            &self.connector,
                            &self.config,
                            broker.clone(),
                        )
                        .await
                        .map_err(|error| anyhow!(describe_login_error(&error)))?;
                        handle = pooled.handle;
                        fingerprint = pooled.fingerprint;
                        x11 = pooled.x11;
                        lease = Some(pooled.lease);
                        tokio::select! {
                            result = open_shell(&handle, "xterm-256color", size, x11.as_deref()) => {
                                result.map_err(|error| anyhow!(describe_error(&error)))?
                            }
                            _ = shutdown.changed() => bail!(describe_error(&ConnectError::Cancelled.into())),
                        }
                    }
                    (Err(error), _, _) => return Err(anyhow!(describe_error(&error))),
                }
            }
            _ = shutdown.changed() => {
                if let Some(old) = lease.take() {
                    super::pool::evict(&old);
                }
                bail!(describe_error(&ConnectError::Cancelled.into()));
            }
        };
        events
            .send(TerminalTransportEvent::Started)
            .await
            .map_err(|_| anyhow!(t!("ssh.terminal.tab_closed")))?;

        // 启用 X11 转发, for the status bar: once the server took it (asked
        // while the shell opened), and again as programs come and go.
        let x11_display = x11
            .as_ref()
            .and_then(|x11| x11.display().map(str::to_owned));
        let x11_status =
            |programs: Option<usize>| Some(X11Status::new(x11_display.clone()?, programs?));
        let mut carrying = x11.as_ref().map(|x11| x11.carrying());
        if let Some(status) = carrying
            .as_mut()
            .and_then(|carrying| x11_status(*carrying.borrow_and_update()))
        {
            let _ = events.send(TerminalTransportEvent::X11(status)).await;
        }

        // Ask what the host is running on a channel of its own, opened and
        // read by the loop below alongside the shell's output: a host that
        // never answers a second channel (an H3C switch out of lines, issue
        // #102) must not keep the shell from showing. A host that refuses or
        // ignores the probe simply keeps whatever mark the host already had.
        // Not on a terminal that carries only its shell: another channel
        // ends a bastion host's session, and a network device's may hang
        // (see `HostLogin::shell_only`).
        let shell_only = self.config.shell_only();
        let mut probe = HostOsProbe::new();
        type Opening<'a> = Pin<Box<dyn Future<Output = Option<Channel<client::Msg>>> + Send + 'a>>;
        let connection = &handle;
        let open = move |command| -> Opening<'_> {
            Box::pin(async move {
                tokio::time::timeout(PROBE_PATIENCE, open_probe(connection, command))
                    .await
                    .ok()
                    .flatten()
            })
        };
        let mut probe_opening = if shell_only {
            None
        } else {
            Some(open(probe.command()))
        };
        let mut probe_channel: Option<Channel<client::Msg>> = None;

        // Round trips are measured with `keepalive@openssh.com`, which every
        // server answers (a refusal is an answer too), so this is the SSH-level
        // delay a keystroke's echo sees. The ping queues behind output on the
        // same connection: during a flood of output the reading rises, which is
        // the responsiveness the user actually gets. It doubles as a keepalive.
        // The first tick fires at once, so a reading shows up right after
        // connecting; a new ping only goes out once the last one has settled.
        let mut latency_ticker = tokio::time::interval(LATENCY_INTERVAL);
        latency_ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut ping: Option<Pin<Box<dyn Future<Output = Latency> + Send + '_>>> = None;

        // Channels for the right sidebar, one at a time: its tools' commands
        // and 文件's SFTP. A tool asking again before its last answer came
        // back waits its turn rather than piling channels onto the server.
        // Each future starts when it is first polled, so a queued one has
        // done nothing yet.
        type Side<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
        let mut side_queue: VecDeque<Side<'_>> = VecDeque::new();
        let mut side: Option<Side<'_>> = None;
        // Each SFTP channel opened here holds one of these for as long as
        // its stream is there: what keeps the connection after the shell
        // (see `outlive_shell`).
        let (leases, _) = watch::channel(());

        // The exit status may come after the EOF, so the channel is read
        // until it closes, as a command beside the shell is.
        let mut exit_code = None;
        let mut exit_signal = None;
        let ending = loop {
            if side.is_none() {
                side = side_queue.pop_front();
            }
            tokio::select! {
                command = io_rx.recv() => match command {
                    Some(TerminalTransportCommand::Write(bytes) | TerminalTransportCommand::WriteData(bytes)) => {
                        // Only a channel whose connection is gone fails:
                        // that connection says why.
                        if write_shell(&channel, bytes).await.is_err() {
                            break Ending::Lost;
                        }
                    }
                    Some(TerminalTransportCommand::Resize(size)) => {
                        if resize_pty(&channel, pty_size(size)).await.is_err() {
                            break Ending::Lost;
                        }
                    }
                    Some(TerminalTransportCommand::Shutdown) | None => break Ending::Closed,
                    Some(TerminalTransportCommand::Exec(request)) if shell_only => {
                        // The answer for a terminal that carries nothing
                        // beside the shell.
                        let _ = request.reply.send(Err(describe_channel_error(&ChannelError::ShellOnly)));
                    }
                    Some(TerminalTransportCommand::Exec(request)) => {
                        side_queue.push_back(Box::pin(answer_exec(&handle, request)));
                    }
                    Some(TerminalTransportCommand::OpenSftp(request)) if shell_only => {
                        let _ = request.reply.send(Err(describe_channel_error(&ChannelError::ShellOnlySftp)));
                    }
                    Some(TerminalTransportCommand::OpenSftp(request)) => {
                        side_queue.push_back(Box::pin(answer_sftp(
                            &handle,
                            fingerprint.clone(),
                            leases.subscribe(),
                            request,
                        )));
                    }
                    Some(TerminalTransportCommand::OpenExec(request)) if shell_only => {
                        let _ = request.reply.send(Err(describe_channel_error(&ChannelError::ShellOnly)));
                    }
                    Some(TerminalTransportCommand::OpenExec(request)) => {
                        side_queue.push_back(Box::pin(answer_open_exec(&handle, request)));
                    }
                    Some(TerminalTransportCommand::PromptReply { .. })
                    | Some(TerminalTransportCommand::SendBreak) => {}
                },
                () = async { side.as_mut().expect("guarded").await }, if side.is_some() => {
                    side = None;
                },
                opened = async { probe_opening.as_mut().expect("guarded").await },
                    if probe_opening.is_some() =>
                {
                    probe_opening = None;
                    probe_channel = opened;
                },
                // Only armed while a probe channel is open, so a host that
                // never answers costs one idle channel and nothing else.
                message = async { probe_channel.as_mut().expect("guarded").wait().await },
                    if probe_channel.is_some() =>
                {
                    match message {
                        // stderr is skipped: on Windows it only holds the
                        // shell complaining that `uname` does not exist.
                        Some(ChannelMsg::Data { data }) => probe.push(&data),
                        Some(ChannelMsg::Eof | ChannelMsg::Close) | None => {
                            probe_channel = None;
                            match probe.finish() {
                                ProbeOutcome::Detected(key) => {
                                    if let Some(os) = HostOs::from_stored(key) {
                                        let _ = events
                                            .send(TerminalTransportEvent::HostOsDetected(os))
                                            .await;
                                    }
                                }
                                ProbeOutcome::AskWindows => {
                                    probe_opening = Some(open(probe.command()));
                                }
                                ProbeOutcome::GaveUp => {}
                            }
                        }
                        _ => {}
                    }
                },
                _ = latency_ticker.tick(), if ping.is_none() => {
                    ping = Some(Box::pin(round_trip(&handle)));
                },
                latency = async { ping.as_mut().expect("guarded").await }, if ping.is_some() => {
                    ping = None;
                    let _ = events.send(TerminalTransportEvent::Latency(latency)).await;
                },
                changed = async { carrying.as_mut().expect("guarded").changed().await },
                    if carrying.is_some() =>
                {
                    let now = match changed {
                        Ok(()) => carrying.as_mut().map(|carrying| *carrying.borrow_and_update()),
                        Err(_) => None,
                    };
                    match now {
                        Some(programs) => {
                            if let Some(status) = x11_status(programs) {
                                let _ = events.send(TerminalTransportEvent::X11(status)).await;
                            }
                        }
                        // The forwarding is gone with the connection.
                        None => carrying = None,
                    }
                },
                message = channel.wait() => match message {
                    Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                        // The view is gone: as good as closed.
                        if events.send(TerminalTransportEvent::Output(data.to_vec())).await.is_err() {
                            break Ending::Closed;
                        }
                    }
                    Some(ChannelMsg::ExitStatus { exit_status }) => exit_code = Some(exit_status),
                    Some(ChannelMsg::ExitSignal { signal_name, .. }) => {
                        exit_signal = Some(format!("{signal_name:?}"));
                    }
                    Some(ChannelMsg::Close) => break Ending::Exited,
                    // The connection ended under the channel: once the shell
                    // said it exited, that is how it ended; else the
                    // connection was lost (issue #140), not a shell that
                    // exited with 0.
                    None if exit_code.is_some() || exit_signal.is_some() => break Ending::Exited,
                    None => break Ending::Lost,
                    _ => {}
                }
            }
        };

        // What borrowed the connection goes before it is let go of.
        drop((ping, side, side_queue, probe_opening, probe_channel));
        match ending {
            Ending::Closed => {
                // The channel first, as OpenSSH closes it, then the
                // connection.
                let _ = tokio::time::timeout(SHUTDOWN_TIMEOUT, async {
                    let _ = channel.eof().await;
                    let _ = channel.close().await;
                    finish_connection(handle, lease).await;
                })
                .await;
            }
            Ending::Exited => {
                let _ = events
                    .send(TerminalTransportEvent::Exited {
                        code: exit_code.unwrap_or(0),
                        signal: exit_signal,
                    })
                    .await;
                outlive_shell(&leases, &mut io_rx).await;
                finish_connection(handle, lease).await;
            }
            Ending::Lost => {
                if let Some(old) = lease.take() {
                    super::pool::evict(&old);
                }
                let cause = match Arc::try_unwrap(handle) {
                    Ok(handle) => why_lost(handle).await,
                    // Still shared with another tab: the cause is not waited for.
                    Err(_) => None,
                };
                let _ = events
                    .send(TerminalTransportEvent::Lost(describe_lost(cause.as_ref())))
                    .await;
            }
        }
        Ok(())
    }
}

/// End this tab's use of its connection: a pooled one gives its share back
/// to the pool, which keeps it for 30 idle minutes; one of the tab's own is
/// hung up.
async fn finish_connection(handle: Arc<SshHandle>, lease: Option<super::pool::PoolLease>) {
    if lease.is_none()
        && let Ok(handle) = Arc::try_unwrap(handle)
    {
        hang_up(handle, GOODBYE).await;
    }
}

/// How a terminal's shell came to an end.
enum Ending {
    /// The tab closed it, or went away.
    Closed,
    /// The server closed the shell's channel: the shell exited.
    Exited,
    /// The connection went away under the shell.
    Lost,
}

fn pty_size(size: TerminalSize) -> PtySize {
    PtySize {
        columns: dimension(size.columns()),
        rows: dimension(size.rows()),
        width: pixel_dimension(size.columns(), size.cell_width()),
        height: pixel_dimension(size.rows(), size.cell_height()),
    }
}

fn dimension(value: usize) -> u32 {
    value.min(u32::MAX as usize) as u32
}

fn pixel_dimension(cells: usize, cell_size: u16) -> u32 {
    cells
        .saturating_mul(usize::from(cell_size))
        .min(u32::MAX as usize) as u32
}

/// Run one command beside the shell and answer its request: what it printed
/// on standard output, or why it did not run.
async fn answer_exec(handle: &SshHandle, request: ExecRequest) {
    let ExecRequest { command, reply } = request;
    let result = run_exec(handle, &command, EXEC_OUTPUT_LIMIT, EXEC_TIMEOUT)
        .await
        .map_err(|error| describe_error(&error));
    // The asker may have stopped waiting.
    let _ = reply.send(result);
}

/// Open an SFTP channel beside the shell and answer its request with the
/// channel's stream, which holds `lease` for as long as it is there. The
/// stream goes on to the SFTP worker's own runtime; the connection's
/// session task stays here, on the terminal's.
async fn answer_sftp(
    handle: &SshHandle,
    fingerprint: String,
    lease: watch::Receiver<()>,
    request: SftpChannelRequest,
) {
    let result = open_sftp_channel(handle, EXEC_TIMEOUT)
        .await
        .map(|stream| SftpChannel {
            stream: Box::new(Leased {
                stream,
                _lease: lease,
            }),
            fingerprint,
        })
        .map_err(|error| describe_error(&error));
    // The asker may have stopped waiting.
    let _ = request.reply.send(result);
}

/// Once the server has ended the shell, keep the connection for the SFTP
/// channels still open on it, until the last one goes: the shell's end is
/// not theirs, as ssh waits for its forwarded connections once the shell
/// exits. A shell that logs itself out after a while without input
/// (`TMOUT`) would otherwise cut off 文件's transfer (issue #209); 文件
/// lets its channel go once its queue is done.
///
/// Nothing new opens on the connection meanwhile: asked for a channel, the
/// asker hears there is no connection. Nor does the terminal stop it: a
/// reconnect starts a new connection beside this one, and a closed tab
/// closes its 文件, which closes the channel.
async fn outlive_shell(
    leases: &watch::Sender<()>,
    commands: &mut tokio_mpsc::UnboundedReceiver<TerminalTransportCommand>,
) {
    let closed = leases.closed();
    tokio::pin!(closed);
    loop {
        tokio::select! {
            () = &mut closed => return,
            // Requests are dropped, which closes their answers.
            command = commands.recv() => {
                if command.is_none() {
                    break;
                }
            }
        }
    }
    closed.await;
}

/// An SFTP channel's stream, holding its lease on the connection (see
/// [`outlive_shell`]) until the SFTP session lets the stream go.
struct Leased {
    stream: Box<dyn super::ChannelStream>,
    _lease: watch::Receiver<()>,
}

impl AsyncRead for Leased {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Leased {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(cx, buf)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }
}

/// Start a command beside the shell and answer its request with the
/// command, to be read on the asker's runtime: only the start waits in the
/// sidebar's line, a round trip, however long the command runs.
async fn answer_open_exec(handle: &SshHandle, request: ExecChannelRequest) {
    let ExecChannelRequest { command, reply } = request;
    let result = open_exec(handle, &command, EXEC_TIMEOUT)
        .await
        .map(|channel| {
            BackgroundCommand::new(move |limits, stop| {
                Box::pin(async move {
                    channel
                        .finish(limits, stop)
                        .await
                        .map_err(|error| describe_error(&error))
                })
            })
        })
        .map_err(|error| describe_error(&error));
    // The asker may have stopped waiting.
    let _ = reply.send(result);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::{
        InMemorySecretStore, NoSecretStore, SecretRef, SecretStore as _, SharedSecretSource,
    };
    use crate::ssh::{HOST_OS_KEYS, PROBE_COMMAND, WINDOWS_PROBE_COMMAND};
    use crate::{
        connection::{ConnectionPromptKind, ConnectionPromptReply, ConnectionSecret},
        host::{AuthKind, Host, HostLoginExt},
    };
    use russh::keys::{PublicKey, known_hosts::learn_known_hosts_path};
    use russh::server::{self, Server as _};
    use russh::{MethodKind, MethodSet};
    use std::borrow::Cow;
    use std::thread;
    use std::{path::Path, sync::Mutex};

    const TEST_PASSWORD: &str = "test-password";
    /// What the external CLI's `exec` runs in these tests: output on both
    /// streams, then an exit status that arrives after the EOF.
    const CLI_COMMAND: &str = "printf out; printf err >&2; exit 3";

    #[derive(Default)]
    struct ServerState {
        pty: Option<(String, u32, u32, u32, u32)>,
        resize: Option<(u32, u32, u32, u32)>,
        input: Vec<u8>,
        /// Every command run through an exec channel, in order.
        execs: Vec<String>,
        /// How each connection ended, in order: `Ok` for a client that said
        /// goodbye, the server's error for one that went without a word.
        endings: Vec<Result<(), String>>,
        /// What the server sends before the login, if anything.
        banner: Option<String>,
    }

    #[derive(Clone)]
    struct TestServer {
        state: Arc<Mutex<ServerState>>,
        auth: TestAuth,
        /// What an exec channel writes back for a given command.
        probe_reply: fn(&str) -> Option<&'static str>,
        /// This connection answered [`TestAuth::KeyboardPassword`]'s
        /// password question correctly.
        password_answered: bool,
        /// How far this connection got through [`TestAuth::Totp`]'s rounds.
        totp_stage: u8,
        /// Answers only the first session channel of a connection, and
        /// leaves the others waiting for good, as an H3C switch out of
        /// lines does (issue #102).
        answers_one_channel: bool,
        /// Session channels this connection was asked to open.
        channels: usize,
        /// The ones left unanswered, held so they stay so.
        unanswered: Arc<Mutex<Vec<server::ChannelOpenHandle>>>,
    }

    #[derive(Clone)]
    enum TestAuth {
        Password,
        PublicKey(PublicKey),
        KeyboardInteractive,
        /// The password, through keyboard-interactive only, as ESXi takes it.
        KeyboardPassword,
        /// A one-time code of [`TOTP_SECRET`], asked as the shape says.
        Totp(TotpShape),
    }

    /// The secret of [`TestAuth::Totp`]'s codes.
    const TOTP_SECRET: &str = "JBSWY3DPEHPK3PXP";
    /// What the server in the user's screenshot asks.
    const SCREENSHOT_QUESTION: &str = "Please enter the mobile app OTP verification code: ";

    /// How a server that wants a one-time code puts its questions.
    #[derive(Clone, Copy)]
    enum TotpShape {
        /// The password, then the code with this question, a round each.
        PasswordThenCode(&'static str),
        /// The password and the code with this question, in one round.
        Together(&'static str),
        /// Only `Code: `, under these instructions.
        Explained(&'static str),
        /// The code alone, with this question.
        CodeOnly(&'static str),
    }

    /// The codes a server takes now: this one and the ones either side.
    fn current_codes() -> Vec<String> {
        use crate::ssh::totp;
        let secret = totp::parse_secret(TOTP_SECRET).unwrap();
        let step = totp::current_step();
        [step - 1, step, step + 1]
            .map(|step| totp::code(&secret, step).to_string())
            .into()
    }

    impl TestAuth {
        fn methods(&self) -> MethodSet {
            let method = match self {
                Self::Password => MethodKind::Password,
                Self::PublicKey(_) => MethodKind::PublicKey,
                Self::KeyboardInteractive | Self::KeyboardPassword | Self::Totp(_) => {
                    MethodKind::KeyboardInteractive
                }
            };
            MethodSet::from(&[method][..])
        }
    }

    impl TestServer {
        /// One round of ESXi's exchange: the password as a single hidden
        /// question, then, as OpenSSH's PAM can, a round with nothing to
        /// answer.
        fn password_question(&mut self, response: Option<server::Response<'_>>) -> server::Auth {
            let Some(response) = response else {
                self.password_answered = false;
                return server::Auth::Partial {
                    name: Cow::Borrowed(""),
                    instructions: Cow::Borrowed(""),
                    prompts: Cow::Owned(vec![(Cow::Borrowed("Password: "), false)]),
                };
            };
            let answers: Vec<_> = response.collect();
            match answers.as_slice() {
                [answer] if answer.as_ref() == TEST_PASSWORD.as_bytes() => {
                    self.password_answered = true;
                    server::Auth::Partial {
                        name: Cow::Borrowed(""),
                        instructions: Cow::Borrowed("Password expires in 7 days"),
                        prompts: Cow::Owned(Vec::new()),
                    }
                }
                [] if self.password_answered => server::Auth::Accept,
                // Refused, with keyboard-interactive still on offer, as
                // OpenSSH does.
                _ => server::Auth::Reject {
                    proceed_with_methods: Some(MethodSet::from(
                        &[MethodKind::KeyboardInteractive][..],
                    )),
                    partial_success: false,
                },
            }
        }
    }

    impl TestServer {
        /// One round of [`TestAuth::Totp`].
        fn totp_question(
            &mut self,
            shape: TotpShape,
            response: Option<server::Response<'_>>,
        ) -> server::Auth {
            let ask =
                |instructions: &'static str, questions: &[&'static str]| server::Auth::Partial {
                    name: Cow::Borrowed(""),
                    instructions: Cow::Borrowed(instructions),
                    prompts: Cow::Owned(
                        questions
                            .iter()
                            .map(|question| (Cow::Borrowed(*question), false))
                            .collect(),
                    ),
                };
            let Some(response) = response else {
                self.totp_stage = 0;
                return match shape {
                    TotpShape::PasswordThenCode(_) => ask("", &["Password: "]),
                    TotpShape::Together(question) => ask("", &["Password: ", question]),
                    TotpShape::Explained(instructions) => ask(instructions, &["Code: "]),
                    TotpShape::CodeOnly(question) => ask("", &[question]),
                };
            };
            let answers: Vec<Vec<u8>> = response.map(|answer| answer.as_ref().to_vec()).collect();
            let password = |answer: &[u8]| answer == TEST_PASSWORD.as_bytes();
            let code = |answer: &[u8]| current_codes().iter().any(|code| code.as_bytes() == answer);
            match (shape, self.totp_stage, answers.as_slice()) {
                (TotpShape::PasswordThenCode(question), 0, [answer]) if password(answer) => {
                    self.totp_stage = 1;
                    ask("", &[question])
                }
                (TotpShape::PasswordThenCode(_), 1, [answer]) if code(answer) => {
                    server::Auth::Accept
                }
                (TotpShape::Together(_), 0, [first, second]) if password(first) && code(second) => {
                    server::Auth::Accept
                }
                (TotpShape::Explained(_) | TotpShape::CodeOnly(_), 0, [answer]) if code(answer) => {
                    server::Auth::Accept
                }
                _ => server::Auth::Reject {
                    proceed_with_methods: Some(MethodSet::from(
                        &[MethodKind::KeyboardInteractive][..],
                    )),
                    partial_success: false,
                },
            }
        }
    }

    impl server::Server for TestServer {
        type Handler = Self;

        fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self::Handler {
            self.clone()
        }
    }

    impl server::Handler for TestServer {
        type Error = russh::Error;

        async fn authentication_banner(&mut self) -> Result<Option<String>, Self::Error> {
            Ok(self
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .banner
                .clone())
        }

        async fn auth_password(
            &mut self,
            _: &str,
            password: &str,
        ) -> Result<server::Auth, Self::Error> {
            if !matches!(self.auth, TestAuth::Password) {
                return Ok(server::Auth::UnsupportedMethod);
            }
            Ok(if password == TEST_PASSWORD {
                server::Auth::Accept
            } else {
                // Like OpenSSH: a wrong password is refused but password auth
                // stays on the table, so the client can ask again. russh's
                // default rejection would drop the method instead.
                server::Auth::Reject {
                    proceed_with_methods: Some(MethodSet::from(&[MethodKind::Password][..])),
                    partial_success: false,
                }
            })
        }

        async fn auth_publickey(
            &mut self,
            _: &str,
            key: server::VerifiedPublicKey<'_>,
        ) -> Result<server::Auth, Self::Error> {
            Ok(match &self.auth {
                TestAuth::PublicKey(expected) if expected == key.public_key => server::Auth::Accept,
                TestAuth::PublicKey(_) => server::Auth::reject(),
                _ => server::Auth::UnsupportedMethod,
            })
        }

        async fn auth_keyboard_interactive<'a>(
            &'a mut self,
            _: &str,
            _: &str,
            response: Option<server::Response<'a>>,
        ) -> Result<server::Auth, Self::Error> {
            match self.auth {
                TestAuth::KeyboardInteractive => {}
                TestAuth::KeyboardPassword => return Ok(self.password_question(response)),
                TestAuth::Totp(shape) => return Ok(self.totp_question(shape, response)),
                _ => return Ok(server::Auth::UnsupportedMethod),
            }
            let Some(mut response) = response else {
                return Ok(server::Auth::Partial {
                    name: Cow::Borrowed("双字段验证"),
                    instructions: Cow::Borrowed("输入别名和一次性验证码"),
                    prompts: Cow::Owned(vec![
                        (Cow::Borrowed("别名"), true),
                        (Cow::Borrowed("验证码"), false),
                    ]),
                });
            };
            let alias_ok = response
                .next()
                .is_some_and(|answer| answer.as_ref() == b"tester");
            let otp_ok = response
                .next()
                .is_some_and(|answer| answer.as_ref() == b"123456");
            Ok(if alias_ok && otp_ok {
                server::Auth::Accept
            } else {
                server::Auth::reject()
            })
        }

        async fn channel_open_session(
            &mut self,
            _: russh::Channel<server::Msg>,
            reply: server::ChannelOpenHandle,
            _: &mut server::Session,
        ) -> Result<(), Self::Error> {
            self.channels += 1;
            if self.answers_one_channel && self.channels > 1 {
                self.unanswered
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .push(reply);
            } else {
                reply.accept().await;
            }
            Ok(())
        }

        async fn pty_request(
            &mut self,
            channel: russh::ChannelId,
            term: &str,
            columns: u32,
            rows: u32,
            pixel_width: u32,
            pixel_height: u32,
            _: &[(russh::Pty, u32)],
            session: &mut server::Session,
        ) -> Result<(), Self::Error> {
            self.state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .pty = Some((term.to_string(), columns, rows, pixel_width, pixel_height));
            session.channel_success(channel)?;
            Ok(())
        }

        async fn shell_request(
            &mut self,
            channel: russh::ChannelId,
            session: &mut server::Session,
        ) -> Result<(), Self::Error> {
            session.channel_success(channel)?;
            session.data(channel, &b"ready\r\n"[..])?;
            Ok(())
        }

        /// Answers the host-operating-system probe. `probe_reply` of `None`
        /// stands for a host where the command produces nothing, which is
        /// what a Windows shell does with `uname`.
        async fn exec_request(
            &mut self,
            channel: russh::ChannelId,
            command: &[u8],
            session: &mut server::Session,
        ) -> Result<(), Self::Error> {
            self.state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .execs
                .push(String::from_utf8_lossy(command).into_owned());
            session.channel_success(channel)?;
            if command == CLI_COMMAND.as_bytes() {
                session.data(channel, b"out".to_vec())?;
                session.extended_data(channel, 1, b"err".to_vec())?;
                // After the EOF, which servers are free to do.
                session.eof(channel)?;
                session.exit_status_request(channel, 3)?;
                session.close(channel)?;
                return Ok(());
            }
            if let Some(reply) = (self.probe_reply)(&String::from_utf8_lossy(command)) {
                session.data(channel, reply.as_bytes().to_vec())?;
            }
            session.eof(channel)?;
            session.close(channel)?;
            Ok(())
        }

        /// Starts SFTP, as far as opening a channel for 文件 goes: what is
        /// sent on it comes back, as on the shell's.
        async fn subsystem_request(
            &mut self,
            channel: russh::ChannelId,
            name: &str,
            session: &mut server::Session,
        ) -> Result<(), Self::Error> {
            if name == "sftp" {
                session.channel_success(channel)?;
            } else {
                session.channel_failure(channel)?;
            }
            Ok(())
        }

        async fn window_change_request(
            &mut self,
            _: russh::ChannelId,
            columns: u32,
            rows: u32,
            pixel_width: u32,
            pixel_height: u32,
            _: &mut server::Session,
        ) -> Result<(), Self::Error> {
            self.state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .resize = Some((columns, rows, pixel_width, pixel_height));
            Ok(())
        }

        async fn data(
            &mut self,
            channel: russh::ChannelId,
            data: &[u8],
            session: &mut server::Session,
        ) -> Result<(), Self::Error> {
            self.state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .input
                .extend_from_slice(data);
            if data == b"exit\n" {
                session.exit_status_request(channel, 7)?;
                session.eof(channel)?;
                session.close(channel)?;
            } else if data == b"exit late\n" {
                // The status after the EOF, which servers are free to do.
                session.eof(channel)?;
                session.exit_status_request(channel, 5)?;
                session.close(channel)?;
            } else if data == b"drop\n" {
                // The connection ends there, with nothing said.
                return Err(russh::Error::Disconnect);
            } else {
                session.data(channel, data.to_vec())?;
            }
            Ok(())
        }
    }

    struct RunningTestServer {
        port: u16,
        state: Arc<Mutex<ServerState>>,
        stop: Option<tokio::sync::oneshot::Sender<()>>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl RunningTestServer {
        /// How the connections ended, once `count` have.
        fn endings(&self, count: usize) -> Vec<Result<(), String>> {
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            loop {
                let endings = self
                    .state
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .endings
                    .clone();
                if endings.len() >= count || std::time::Instant::now() > deadline {
                    return endings;
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
    }

    impl Drop for RunningTestServer {
        fn drop(&mut self) {
            if let Some(stop) = self.stop.take() {
                let _ = stop.send(());
            }
            if let Some(thread) = self.thread.take() {
                thread.join().unwrap();
            }
        }
    }

    fn no_probe_reply(_: &str) -> Option<&'static str> {
        None
    }

    /// A host that answers the POSIX probe like an Alpine box.
    fn alpine_probe_reply(command: &str) -> Option<&'static str> {
        (command == PROBE_COMMAND).then_some("Linux\nID=alpine\nID_LIKE=\n")
    }

    /// A host whose shell knows nothing about `uname`, then answers `ver`.
    fn windows_probe_reply(command: &str) -> Option<&'static str> {
        (command == WINDOWS_PROBE_COMMAND)
            .then_some("\r\nMicrosoft Windows [Version 10.0.19045.4291]\r\n")
    }

    fn start_server(auth: TestAuth) -> Option<RunningTestServer> {
        start_server_replying(auth, no_probe_reply)
    }

    fn start_server_replying(
        auth: TestAuth,
        probe_reply: fn(&str) -> Option<&'static str>,
    ) -> Option<RunningTestServer> {
        start_server_with(auth, probe_reply, false)
    }

    fn start_server_with(
        auth: TestAuth,
        probe_reply: fn(&str) -> Option<&'static str>,
        answers_one_channel: bool,
    ) -> Option<RunningTestServer> {
        let state = Arc::new(Mutex::new(ServerState::default()));
        let server_state = state.clone();
        let methods = auth.methods();
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let listener = match tokio::net::TcpListener::bind(("127.0.0.1", 0)).await {
                    Ok(listener) => listener,
                    Err(error) => {
                        ready_tx.send(Err(error)).unwrap();
                        return;
                    }
                };
                let port = listener.local_addr().unwrap().port();
                let mut rng = russh::keys::key::safe_rng();
                let key =
                    russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
                        .unwrap();
                let config = Arc::new(server::Config {
                    methods,
                    auth_rejection_time: Duration::ZERO,
                    auth_rejection_time_initial: Some(Duration::ZERO),
                    keys: vec![key],
                    ..server::Config::default()
                });
                let mut server = TestServer {
                    state: server_state.clone(),
                    auth,
                    probe_reply,
                    password_answered: false,
                    totp_stage: 0,
                    answers_one_channel,
                    channels: 0,
                    unanswered: Arc::default(),
                };
                let (stop, mut stopped) = tokio::sync::oneshot::channel();
                ready_tx.send(Ok((port, stop))).unwrap();
                // Each connection on its own, so how it ended is seen.
                loop {
                    let socket = tokio::select! {
                        _ = &mut stopped => break,
                        accepted = listener.accept() => match accepted {
                            Ok((socket, _)) => socket,
                            Err(_) => break,
                        },
                    };
                    let handler = server.new_client(None);
                    let config = config.clone();
                    let state = server_state.clone();
                    tokio::spawn(async move {
                        let ended = match server::run_stream(config, socket, handler).await {
                            Ok(session) => session.await,
                            Err(error) => Err(error),
                        };
                        state
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .endings
                            .push(ended.map_err(|error| error.to_string()));
                    });
                }
            });
        });
        let (port, stop) = match ready_rx.recv_timeout(Duration::from_secs(3)).unwrap() {
            Ok(server) => server,
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                thread.join().unwrap();
                return None;
            }
            Err(error) => panic!("failed to bind test server: {error}"),
        };
        Some(RunningTestServer {
            port,
            state,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    fn connect_then_shutdown(
        host: Host,
        known_hosts: &Path,
        answer: impl FnMut(&ConnectionPromptKind) -> ConnectionPromptReply,
    ) {
        connect(
            HostLogin::of(&host, None),
            known_hosts,
            Arc::new(NoSecretStore),
            false,
            &[],
            answer,
        );
    }

    fn connect_with_secrets(
        host: Host,
        known_hosts: &Path,
        secrets: SharedSecretSource,
        answer: impl FnMut(&ConnectionPromptKind) -> ConnectionPromptReply,
    ) -> ConnectionReport {
        connect(
            HostLogin::of(&host, None),
            known_hosts,
            secrets,
            false,
            &[],
            answer,
        )
    }

    /// Same, but waits for the host-operating-system probe and the first
    /// round-trip measurement to report before shutting the connection down.
    fn connect_and_probe(
        host: Host,
        known_hosts: &Path,
        answer: impl FnMut(&ConnectionPromptKind) -> ConnectionPromptReply,
    ) -> ConnectionReport {
        connect(
            HostLogin::of(&host, None),
            known_hosts,
            Arc::new(NoSecretStore),
            true,
            &[],
            answer,
        )
    }

    /// What one connection told the UI about itself.
    #[derive(Default)]
    struct ConnectionReport {
        prompts: Vec<ConnectionPromptKind>,
        host_os: Option<HostOs>,
        latency: Option<Latency>,
        /// The answers to the commands run beside the shell, in order.
        execs: Vec<crate::terminal::ExecResult>,
        /// How the commands started beside the shell for the AI assistant
        /// ended, in order.
        background: Vec<Result<crate::terminal::ExecOutcome, String>>,
        /// What the connection told its log until the shell was up.
        log: Vec<crate::connection::LogEntry>,
    }

    /// Connect, answer whatever is asked, then shut down. The report says what
    /// was raised along the way, so a test can assert that nothing was.
    fn connect(
        login: HostLogin,
        known_hosts: &Path,
        secrets: SharedSecretSource,
        wait_for_host_os: bool,
        execs: &[&str],
        answer: impl FnMut(&ConnectionPromptKind) -> ConnectionPromptReply,
    ) -> ConnectionReport {
        connect_running(
            login,
            known_hosts,
            secrets,
            wait_for_host_os,
            execs,
            &[],
            answer,
        )
    }

    /// As [`connect`], also starting `background` commands beside the
    /// shell and reading each on a runtime of the test's own, as the AI
    /// assistant reads them.
    fn connect_running(
        login: HostLogin,
        known_hosts: &Path,
        secrets: SharedSecretSource,
        wait_for_host_os: bool,
        execs: &[&str],
        background: &[&str],
        mut answer: impl FnMut(&ConnectionPromptKind) -> ConnectionPromptReply,
    ) -> ConnectionReport {
        let mut report = ConnectionReport::default();
        let provider =
            SshTerminalTransportProvider::with_connector(SshConnector::new(known_hosts, secrets));
        let factory = provider.factory_for(&login, &RememberedSecrets::default());
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = async_channel::unbounded();
        let (done_tx, done_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            done_tx
                .send(
                    factory
                        .create()
                        .run(TerminalSize::DEFAULT, command_rx, event_tx),
                )
                .unwrap();
        });
        loop {
            match event_rx.recv_blocking().unwrap() {
                TerminalTransportEvent::Log(entry) => report.log.push(entry),
                TerminalTransportEvent::Prompt(prompt) => {
                    report.prompts.push(prompt.kind().clone());
                    command_tx
                        .send(TerminalTransportCommand::PromptReply {
                            request_id: prompt.request_id(),
                            reply: answer(prompt.kind()),
                        })
                        .unwrap()
                }
                TerminalTransportEvent::Started => break,
                TerminalTransportEvent::Failed(error) => panic!("SSH failed: {error}"),
                TerminalTransportEvent::Lost(reason) => panic!("connection lost: {reason}"),
                TerminalTransportEvent::Exited { .. } => panic!("unexpected early exit"),
                TerminalTransportEvent::NeedsLegacyAlgorithms => panic!("old algorithms only"),
                TerminalTransportEvent::HostOsDetected(_)
                | TerminalTransportEvent::Latency(_)
                | TerminalTransportEvent::X11(_)
                | TerminalTransportEvent::WorkingDirectory(_)
                | TerminalTransportEvent::Replay(_)
                | TerminalTransportEvent::Output(_) => {}
            }
        }
        // The probe and the first ping start after the shell is up, so their
        // answers land after `Started`. Only the tests that care pay the wait.
        if wait_for_host_os {
            // Loopback answers in single-digit milliseconds; this only runs
            // out for a host that never answers at all.
            let deadline = std::time::Instant::now() + Duration::from_secs(1);
            while (report.host_os.is_none() || report.latency.is_none())
                && std::time::Instant::now() < deadline
            {
                match event_rx.try_recv() {
                    Ok(TerminalTransportEvent::HostOsDetected(os)) => report.host_os = Some(os),
                    Ok(TerminalTransportEvent::Latency(latency)) => {
                        report.latency.get_or_insert(latency);
                    }
                    Ok(_) => {}
                    Err(async_channel::TryRecvError::Empty) => {
                        thread::sleep(Duration::from_millis(5))
                    }
                    Err(async_channel::TryRecvError::Closed) => break,
                }
            }
        }
        // All sent at once: the transport runs them one after another.
        let replies: Vec<_> = execs
            .iter()
            .map(|command| {
                let (reply, receiver) = mpsc::channel();
                command_tx
                    .send(TerminalTransportCommand::Exec(ExecRequest {
                        command: command.to_string(),
                        reply,
                    }))
                    .unwrap();
                receiver
            })
            .collect();
        for receiver in replies {
            report.execs.push(
                receiver
                    .recv_timeout(EXEC_TIMEOUT)
                    .expect("a command beside the shell was never answered")
                    .map(|output| String::from_utf8_lossy(&output).into_owned()),
            );
        }
        let reader = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for command in background {
            let (reply, answer) = tokio::sync::oneshot::channel();
            command_tx
                .send(TerminalTransportCommand::OpenExec(ExecChannelRequest {
                    command: command.to_string(),
                    reply,
                }))
                .unwrap();
            let limits = crate::terminal::ExecLimits {
                head: 1024,
                tail: 1024,
            };
            report.background.push(reader.block_on(async {
                let started = tokio::time::timeout(EXEC_TIMEOUT, answer)
                    .await
                    .expect("a command for the assistant was never started")
                    .expect("answered");
                match started {
                    Ok(command) => command.finish(limits, std::future::pending()).await,
                    Err(error) => Err(error),
                }
            }));
        }
        command_tx.send(TerminalTransportCommand::Shutdown).unwrap();
        done_rx
            .recv_timeout(SHUTDOWN_TIMEOUT + Duration::from_secs(1))
            .expect("SSH worker did not stop in time")
            .unwrap();
        worker.join().unwrap();
        report
    }

    #[test]
    fn every_system_a_probe_finds_has_a_mark() {
        for key in HOST_OS_KEYS {
            assert!(HostOs::from_stored(key).is_some(), "{key}");
        }
    }

    #[test]
    fn real_russh_server_covers_trust_password_pty_io_resize_and_exit() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let host = password_host(server.port);
        let provider = SshTerminalTransportProvider::with_connector(SshConnector::new(
            &known_hosts,
            Arc::new(NoSecretStore),
        ));
        let factory =
            provider.factory_for(&HostLogin::of(&host, None), &RememberedSecrets::default());
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = async_channel::unbounded();
        let worker = thread::spawn(move || {
            factory
                .create()
                .run(TerminalSize::new(90, 30, 9, 18), command_rx, event_tx)
                .unwrap();
        });

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut started = false;
        let mut ready = false;
        while std::time::Instant::now() < deadline && !(started && ready) {
            match event_rx.recv_blocking().unwrap() {
                TerminalTransportEvent::Log(_) => {}
                TerminalTransportEvent::Prompt(prompt) => match prompt.kind() {
                    ConnectionPromptKind::UnknownHost(_) => command_tx
                        .send(TerminalTransportCommand::PromptReply {
                            request_id: prompt.request_id(),
                            reply: ConnectionPromptReply::TrustAndSave,
                        })
                        .unwrap(),
                    ConnectionPromptKind::Authentication(_) => command_tx
                        .send(TerminalTransportCommand::PromptReply {
                            request_id: prompt.request_id(),
                            reply: ConnectionPromptReply::Answers(vec![ConnectionSecret::new(
                                TEST_PASSWORD,
                            )]),
                        })
                        .unwrap(),
                    ConnectionPromptKind::HostKeyChanged(_) => panic!("unexpected changed key"),
                },
                TerminalTransportEvent::Started => started = true,
                TerminalTransportEvent::HostOsDetected(_)
                | TerminalTransportEvent::Latency(_)
                | TerminalTransportEvent::X11(_)
                | TerminalTransportEvent::WorkingDirectory(_)
                | TerminalTransportEvent::Replay(_) => {}
                TerminalTransportEvent::Output(bytes) => {
                    ready |= String::from_utf8_lossy(&bytes).contains("ready")
                }
                TerminalTransportEvent::Failed(error) => panic!("SSH failed: {error}"),
                TerminalTransportEvent::Lost(reason) => panic!("connection lost: {reason}"),
                TerminalTransportEvent::Exited { .. } => panic!("unexpected early exit"),
                TerminalTransportEvent::NeedsLegacyAlgorithms => panic!("old algorithms only"),
            }
        }
        assert!(started && ready);
        assert!(known_hosts.exists());

        command_tx
            .send(TerminalTransportCommand::Resize(TerminalSize::new(
                120, 40, 10, 20,
            )))
            .unwrap();
        command_tx
            .send(TerminalTransportCommand::Write(b"hello\n".to_vec()))
            .unwrap();
        let echoed = loop {
            if let TerminalTransportEvent::Output(bytes) = event_rx.recv_blocking().unwrap() {
                break bytes;
            }
        };
        assert_eq!(echoed, b"hello\n");
        command_tx
            .send(TerminalTransportCommand::Write(b"exit\n".to_vec()))
            .unwrap();
        let exit = loop {
            if let TerminalTransportEvent::Exited { code, signal } =
                event_rx.recv_blocking().unwrap()
            {
                break (code, signal);
            }
        };
        assert_eq!(exit, (7, None));
        worker.join().unwrap();

        // A second connection must trust the saved key without prompting and
        // an active close must return the worker within the shutdown bound.
        let factory =
            provider.factory_for(&HostLogin::of(&host, None), &RememberedSecrets::default());
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = async_channel::unbounded();
        let (done_tx, done_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let result =
                factory
                    .create()
                    .run(TerminalSize::new(90, 30, 9, 18), command_rx, event_tx);
            done_tx.send(result).unwrap();
        });
        loop {
            match event_rx.recv_blocking().unwrap() {
                TerminalTransportEvent::Prompt(prompt) => match prompt.kind() {
                    ConnectionPromptKind::UnknownHost(_) => {
                        panic!("saved host key prompted again")
                    }
                    ConnectionPromptKind::Authentication(_) => command_tx
                        .send(TerminalTransportCommand::PromptReply {
                            request_id: prompt.request_id(),
                            reply: ConnectionPromptReply::Answers(vec![ConnectionSecret::new(
                                "test-password",
                            )]),
                        })
                        .unwrap(),
                    ConnectionPromptKind::HostKeyChanged(_) => panic!("unexpected changed key"),
                },
                TerminalTransportEvent::Started => break,
                TerminalTransportEvent::Failed(error) => panic!("SSH failed: {error}"),
                _ => {}
            }
        }
        command_tx.send(TerminalTransportCommand::Shutdown).unwrap();
        done_rx
            .recv_timeout(SHUTDOWN_TIMEOUT + Duration::from_secs(1))
            .expect("SSH worker did not stop in time")
            .unwrap();
        worker.join().unwrap();

        let state = server
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        assert_eq!(state.pty, Some(("xterm-256color".into(), 90, 30, 810, 540)));
        assert_eq!(state.resize, Some((120, 40, 1200, 800)));
        assert_eq!(state.input, b"hello\nexit\n");
    }

    /// A terminal logged in to `server`, its shell up: what it is sent,
    /// what it tells, and the thread it runs on.
    struct OpenTerminal {
        commands: mpsc::Sender<TerminalTransportCommand>,
        events: async_channel::Receiver<TerminalTransportEvent>,
        worker: thread::JoinHandle<Result<()>>,
        _directory: tempfile::TempDir,
    }

    fn open_terminal(server: &RunningTestServer) -> OpenTerminal {
        let directory = tempfile::tempdir().unwrap();
        let provider = SshTerminalTransportProvider::with_connector(SshConnector::new(
            directory.path().join("known_hosts"),
            Arc::new(NoSecretStore),
        ));
        let factory = provider.factory_for(
            &HostLogin::of(&password_host(server.port), None),
            &RememberedSecrets::default(),
        );
        let (commands, command_rx) = mpsc::channel();
        let (event_tx, events) = async_channel::unbounded();
        let worker = thread::spawn(move || {
            factory
                .create()
                .run(TerminalSize::DEFAULT, command_rx, event_tx)
        });
        loop {
            match events.recv_blocking().unwrap() {
                TerminalTransportEvent::Prompt(prompt) => commands
                    .send(TerminalTransportCommand::PromptReply {
                        request_id: prompt.request_id(),
                        reply: trust_and_type_password(prompt.kind()),
                    })
                    .unwrap(),
                TerminalTransportEvent::Started => break,
                TerminalTransportEvent::Failed(error) => panic!("SSH failed: {error}"),
                _ => {}
            }
        }
        OpenTerminal {
            commands,
            events,
            worker,
            _directory: directory,
        }
    }

    impl OpenTerminal {
        /// Type `line`, then wait for how the shell ends.
        fn end_with(self, line: &[u8]) -> TerminalTransportEvent {
            self.commands
                .send(TerminalTransportCommand::Write(line.to_vec()))
                .unwrap();
            let end = loop {
                if let end @ (TerminalTransportEvent::Exited { .. }
                | TerminalTransportEvent::Lost(_)
                | TerminalTransportEvent::Failed(_)) = self.events.recv_blocking().unwrap()
                {
                    break end;
                }
            };
            self.worker.join().unwrap().unwrap();
            end
        }
    }

    /// A connection that drops under the shell says why, rather than
    /// passing for a shell that exited with 0 (issue #140).
    #[test]
    fn a_connection_lost_under_the_shell_says_why() {
        let Some(server) = start_server(TestAuth::Password) else {
            return;
        };
        let end = open_terminal(&server).end_with(b"drop\n");
        // Closed or reset, as the systems' sockets go.
        assert!(
            matches!(&end, TerminalTransportEvent::Lost(reason) if !reason.is_empty()),
            "{end:?}"
        );
    }

    #[test]
    fn an_exit_status_after_the_eof_still_counts() {
        let Some(server) = start_server(TestAuth::Password) else {
            return;
        };
        let end = open_terminal(&server).end_with(b"exit late\n");
        assert!(
            matches!(
                end,
                TerminalTransportEvent::Exited {
                    code: 5,
                    signal: None
                }
            ),
            "{end:?}"
        );
        // And the connection then says goodbye.
        assert_eq!(server.endings(1), [Ok(())]);
    }

    /// The server ending the shell (an idle `TMOUT`, `exit`) leaves the
    /// connection to the SFTP channel 文件 has on it, until that goes
    /// (issue #209).
    #[test]
    fn an_sftp_channel_keeps_the_connection_after_the_shell_exits() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let Some(server) = start_server(TestAuth::Password) else {
            return;
        };
        let terminal = open_terminal(&server);
        let open_sftp = || {
            let (reply, answer) = tokio::sync::oneshot::channel();
            terminal
                .commands
                .send(TerminalTransportCommand::OpenSftp(SftpChannelRequest {
                    reply,
                }))
                .unwrap();
            answer
        };
        let mut channel = open_sftp()
            .blocking_recv()
            .expect("answered")
            .expect("opened");

        terminal
            .commands
            .send(TerminalTransportCommand::Write(b"exit\n".to_vec()))
            .unwrap();
        loop {
            match terminal.events.recv_blocking().unwrap() {
                TerminalTransportEvent::Exited { code: 7, .. } => break,
                end @ (TerminalTransportEvent::Exited { .. }
                | TerminalTransportEvent::Lost(_)
                | TerminalTransportEvent::Failed(_)) => panic!("{end:?}"),
                _ => {}
            }
        }

        // The channel still carries what it is sent, and the server echoes.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let echoed = runtime.block_on(async {
            channel.stream.write_all(b"still here").await.unwrap();
            let mut echoed = [0; 10];
            tokio::time::timeout(
                Duration::from_secs(3),
                channel.stream.read_exact(&mut echoed),
            )
            .await
            .expect("echoed in time")
            .unwrap();
            echoed
        });
        assert_eq!(&echoed, b"still here");
        // Nothing new opens on it: the asker hears so at once.
        let refused = runtime
            .block_on(async { tokio::time::timeout(Duration::from_secs(3), open_sftp()).await });
        assert!(refused.expect("answered in time").is_err());
        // Nor does the terminal's going on to a new connection end it.
        terminal
            .commands
            .send(TerminalTransportCommand::Shutdown)
            .unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(!terminal.worker.is_finished());
        assert_eq!(server.endings(0), []);

        // Once the channel goes, so does the connection, with a goodbye.
        // (russh closes a channel's stream from a task.)
        runtime.block_on(async { drop(channel) });
        terminal.worker.join().unwrap().unwrap();
        assert_eq!(server.endings(1), [Ok(())]);
    }

    /// The shell exiting with no SFTP channel open ends the connection at
    /// once, as before.
    #[test]
    fn a_shell_exiting_alone_ends_the_connection() {
        let Some(server) = start_server(TestAuth::Password) else {
            return;
        };
        let terminal = open_terminal(&server);
        // One opened and let go again holds nothing.
        let (reply, answer) = tokio::sync::oneshot::channel();
        terminal
            .commands
            .send(TerminalTransportCommand::OpenSftp(SftpChannelRequest {
                reply,
            }))
            .unwrap();
        let channel = answer.blocking_recv().expect("answered").expect("opened");
        // russh closes a channel's stream from a task.
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async { drop(channel) });
        let end = terminal.end_with(b"exit\n");
        assert!(
            matches!(end, TerminalTransportEvent::Exited { code: 7, .. }),
            "{end:?}"
        );
        assert_eq!(server.endings(1), [Ok(())]);
    }

    /// Closing the tab tells the server, which a runtime ending at once
    /// would not let it (issue #140).
    #[test]
    fn closing_a_terminal_says_goodbye_to_the_server() {
        let Some(server) = start_server(TestAuth::Password) else {
            return;
        };
        let terminal = open_terminal(&server);
        terminal
            .commands
            .send(TerminalTransportCommand::Shutdown)
            .unwrap();
        terminal.worker.join().unwrap().unwrap();
        assert_eq!(server.endings(1), [Ok(())]);
    }

    /// Trust the host on first sight and answer the password prompt.
    fn trust_and_type_password(kind: &ConnectionPromptKind) -> ConnectionPromptReply {
        match kind {
            ConnectionPromptKind::UnknownHost(_) => ConnectionPromptReply::TrustAndSave,
            ConnectionPromptKind::Authentication(_) => {
                ConnectionPromptReply::Answers(vec![ConnectionSecret::new(TEST_PASSWORD)])
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }

    fn password_host(port: u16) -> Host {
        Host::new(
            crate::host::HostId(1),
            crate::host::HostDraft::new(
                "test",
                "127.0.0.1",
                port,
                "tester",
                AuthKind::Password,
                None,
            ),
        )
    }

    /// Run a connection test the way the host form does, recording
    /// whether (and about what) it asked to trust the host.
    fn test_login(
        request: crate::connection::LoginTest,
        known_hosts: &Path,
        keychain: Arc<InMemorySecretStore>,
        trust: bool,
    ) -> (Result<(), String>, Vec<String>) {
        use crate::connection::ConnectionTester as _;
        let asked = Arc::new(Mutex::new(Vec::new()));
        let tester = crate::ssh::SshConnectionTester::new(SshConnector::new(known_hosts, keychain));
        let result = tester.test(request, {
            let asked = asked.clone();
            Box::new(move |prompt| {
                asked.lock().unwrap().push(prompt.fingerprint().to_string());
                trust
            })
        });
        let asked = asked.lock().unwrap().clone();
        (result, asked)
    }

    fn login_request(port: u16) -> crate::connection::LoginTest {
        crate::connection::LoginTest::typed(HostLogin::manual(
            "127.0.0.1",
            port,
            "tester",
            AuthKind::Password,
        ))
    }

    /// The CLI's `exec` against the test server, on a thread of its own so
    /// a login that waits instead of failing shows up as a timeout.
    fn run_cli_command(
        host: &Host,
        known_hosts: &Path,
        keychain: Arc<InMemorySecretStore>,
    ) -> (
        Result<crate::ssh::ExecExit, crate::ssh::ExecError>,
        Vec<u8>,
        Vec<u8>,
    ) {
        let connector = SshConnector::new(known_hosts, keychain);
        let config = SshConnectionConfig::from(&HostLogin::of(host, None));
        let (done_tx, done_rx) = mpsc::channel();
        thread::spawn(move || {
            let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
            let result =
                crate::ssh::run_command(&connector, &config, CLI_COMMAND, &mut |stream, bytes| {
                    match stream {
                        crate::ssh::ExecStream::Stdout => stdout.extend_from_slice(bytes),
                        crate::ssh::ExecStream::Stderr => stderr.extend_from_slice(bytes),
                    }
                    Ok(())
                });
            let _ = done_tx.send((result, stdout, stderr));
        });
        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("exec waited instead of finishing")
    }

    /// Trust the test server's key the way a first connection in the app
    /// does.
    fn trust_server(port: u16, known_hosts: &Path) {
        let (result, _) = test_login(
            login_request(port).with_password(TEST_PASSWORD),
            known_hosts,
            Arc::new(InMemorySecretStore::default()),
            true,
        );
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn exec_passes_on_both_outputs_and_the_exit_code_after_eof() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        trust_server(server.port, &known_hosts);
        let host = password_host(server.port);
        let keychain = Arc::new(InMemorySecretStore::default());
        keychain
            .set(&host.password_secret(), TEST_PASSWORD)
            .unwrap();

        let (result, stdout, stderr) = run_cli_command(&host, &known_hosts, keychain);
        assert_eq!(result.unwrap(), crate::ssh::ExecExit::Code(3));
        assert_eq!(stdout, b"out");
        assert_eq!(stderr, b"err");
        assert!(
            server
                .state
                .lock()
                .unwrap()
                .execs
                .contains(&CLI_COMMAND.to_string())
        );
    }

    #[test]
    fn exec_fails_at_once_on_a_host_not_trusted_yet() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let host = password_host(server.port);
        let keychain = Arc::new(InMemorySecretStore::default());
        keychain
            .set(&host.password_secret(), TEST_PASSWORD)
            .unwrap();

        let (result, stdout, _) = run_cli_command(&host, &known_hosts, keychain);
        let error = result.unwrap_err();
        assert_eq!(error.kind, crate::ssh::ExecErrorKind::HostKeyUnknown);
        assert!(crate::ssh::describe_exec_error(&error).contains("请先在 ShellRS 中连接一次"));
        assert!(stdout.is_empty());
        // Nothing was trusted on the user's behalf.
        assert!(!known_hosts.exists());
    }

    /// A connection test through `connector`, trusting the host it meets.
    fn test_through(
        connector: SshConnector,
        request: crate::connection::LoginTest,
    ) -> Result<(), String> {
        use crate::connection::ConnectionTester as _;
        crate::ssh::SshConnectionTester::new(connector).test(request, Box::new(|_| true))
    }

    fn credential(kind: crate::host::CredentialKind) -> crate::host::Credential {
        crate::host::Credential::new(
            crate::host::CredentialId(1),
            crate::host::CredentialDraft::new("运维", kind, "tester"),
        )
    }

    #[test]
    fn a_password_credential_logs_in_with_its_own_keychain_entry() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let credential = credential(crate::host::CredentialKind::Password);
        let keychain = Arc::new(InMemorySecretStore::default());
        keychain
            .set(&credential.password_secret(), TEST_PASSWORD)
            .unwrap();
        // The endpoint's own entry is wrong: it must not be the one read.
        keychain
            .set(
                &SecretRef::password("tester", "127.0.0.1", server.port),
                "wrong",
            )
            .unwrap();
        let login = HostLogin::with_credential(
            "127.0.0.1",
            server.port,
            credential.user.as_ref(),
            &credential,
        );

        let connector = SshConnector::new(directory.path().join("known_hosts"), keychain);
        assert_eq!(
            test_through(connector, crate::connection::LoginTest::saved(login)),
            Ok(())
        );
    }

    /// An SSH agent on a socket of its own holding `keys`, for as long as
    /// the value lives.
    #[cfg(unix)]
    struct TestAgent {
        path: std::path::PathBuf,
        _directory: tempfile::TempDir,
        _runtime: tokio::runtime::Runtime,
    }

    #[cfg(unix)]
    fn start_agent(keys: &[russh::keys::PrivateKey]) -> TestAgent {
        use russh::keys::agent::client::AgentClient;

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("agent.sock");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime
            .block_on(async { tokio::net::UnixListener::bind(&path) })
            .unwrap();
        runtime.spawn(async move {
            let incoming = futures::stream::poll_fn(move |cx| {
                listener
                    .poll_accept(cx)
                    .map(|accepted| Some(accepted.map(|(stream, _)| stream)))
            });
            let _ = russh::keys::agent::server::serve(incoming, ()).await;
        });
        runtime.block_on(async {
            let mut client = AgentClient::connect_uds(&path).await.unwrap();
            for key in keys {
                client.add_identity(key, &[]).await.unwrap();
            }
        });
        TestAgent {
            path,
            _directory: directory,
            _runtime: runtime,
        }
    }

    #[cfg(unix)]
    fn random_key() -> russh::keys::PrivateKey {
        let mut rng = russh::keys::key::safe_rng();
        russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).unwrap()
    }

    /// Log in to `server` as an agent credential would, with the agent at
    /// `agent`.
    #[cfg(unix)]
    fn agent_login(port: u16, agent: std::path::PathBuf, known_hosts: &Path) -> Result<(), String> {
        let saved = credential(crate::host::CredentialKind::Agent);
        let login = HostLogin::with_credential("127.0.0.1", port, saved.user.as_ref(), &saved);
        let connector = SshConnector::new(known_hosts, Arc::new(NoSecretStore))
            .with_agent(crate::ssh::AgentLocation::At(agent));
        test_through(connector, crate::connection::LoginTest::saved(login))
    }

    #[cfg(unix)]
    #[test]
    fn an_agent_credential_logs_in_with_the_agents_key() {
        let key = random_key();
        let Some(server) = start_server(TestAuth::PublicKey(key.public_key().clone())) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        // Another key first: the agent's keys are offered until one fits.
        let agent = start_agent(&[random_key(), key]);
        assert_eq!(
            agent_login(
                server.port,
                agent.path.clone(),
                &directory.path().join("known_hosts")
            ),
            Ok(())
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_login_without_a_password_tries_the_same_agent() {
        let key = random_key();
        let Some(server) = start_server(TestAuth::PublicKey(key.public_key().clone())) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let agent = start_agent(&[key]);
        let login = HostLogin::manual("127.0.0.1", server.port, "tester", AuthKind::NoPassword);
        let connector = SshConnector::new(
            directory.path().join("known_hosts"),
            Arc::new(NoSecretStore),
        )
        .with_agent(crate::ssh::AgentLocation::At(agent.path.clone()));
        assert_eq!(
            test_through(connector, crate::connection::LoginTest::typed(login)),
            Ok(())
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_agent_credential_says_what_stood_in_the_way() {
        let key = random_key();
        let Some(server) = start_server(TestAuth::PublicKey(key.public_key().clone())) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");

        let missing = directory.path().join("no-agent.sock");
        let error = agent_login(server.port, missing.clone(), &known_hosts).unwrap_err();
        assert_eq!(
            error,
            format!("无法连接 SSH Agent：{} 不存在", missing.display())
        );

        let empty = start_agent(&[]);
        assert_eq!(
            agent_login(server.port, empty.path.clone(), &known_hosts),
            Err("SSH Agent 中没有密钥，请先用 ssh-add 添加".to_string())
        );

        let stranger = start_agent(&[random_key()]);
        assert_eq!(
            agent_login(server.port, stranger.path.clone(), &known_hosts),
            Err("服务器未接受 SSH Agent 中的密钥".to_string())
        );

        let Some(password_server) = start_server(TestAuth::Password) else {
            panic!("loopback became unavailable during the agent test")
        };
        let agent = start_agent(&[key]);
        assert_eq!(
            agent_login(password_server.port, agent.path.clone(), &known_hosts),
            Err("服务器不接受公钥登录，无法使用 SSH Agent".to_string())
        );
    }

    /// 测试连接 with the password left empty goes without one, as 「无密码」
    /// does: the agent gets its turn, and a server that wants a password
    /// hears that none was typed.
    #[cfg(unix)]
    #[test]
    fn a_test_with_the_password_left_empty_goes_without_one() {
        let key = random_key();
        let Some(server) = start_server(TestAuth::PublicKey(key.public_key().clone())) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let Some(password_server) = start_server(TestAuth::Password) else {
            panic!("loopback became unavailable during the test")
        };
        let directory = tempfile::tempdir().unwrap();
        let agent = start_agent(&[key]);
        let connector = || {
            SshConnector::new(
                directory.path().join("known_hosts"),
                Arc::new(NoSecretStore),
            )
            .with_agent(crate::ssh::AgentLocation::At(agent.path.clone()))
        };
        let by_password = |port| HostLogin::manual("127.0.0.1", port, "tester", AuthKind::Password);
        assert_eq!(
            test_through(
                connector(),
                crate::connection::LoginTest::typed(by_password(server.port))
            ),
            Ok(())
        );
        assert_eq!(
            test_through(
                connector(),
                crate::connection::LoginTest::typed(by_password(password_server.port))
            ),
            Err("未填写密码".to_string())
        );
    }

    #[test]
    fn a_login_without_a_password_refuses_a_server_that_wants_one() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let connector = SshConnector::new(
            directory.path().join("known_hosts"),
            Arc::new(NoSecretStore),
        );
        let login = HostLogin::manual("127.0.0.1", server.port, "tester", AuthKind::NoPassword);
        // Refused outright: the connection test cannot ask, and would say a
        // password was missing if this login tried to.
        assert_eq!(
            test_through(connector, crate::connection::LoginTest::typed(login)),
            Err("服务器要求密码，「无密码」不会询问；请改用「密码」或「使用凭据」".to_string())
        );
    }

    #[test]
    fn exec_without_a_saved_password_says_what_is_missing() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        trust_server(server.port, &known_hosts);
        let host = password_host(server.port);

        let (result, _, _) = run_cli_command(
            &host,
            &known_hosts,
            Arc::new(InMemorySecretStore::default()),
        );
        let error = result.unwrap_err();
        assert_eq!(error.kind, crate::ssh::ExecErrorKind::MissingCredential);
        assert!(crate::ssh::describe_exec_error(&error).contains("没有保存密码"));
    }

    #[test]
    fn a_connection_test_logs_in_with_the_form_password_and_trusts_on_request() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let keychain = Arc::new(InMemorySecretStore::default());

        let (result, asked) = test_login(
            login_request(server.port).with_password(TEST_PASSWORD),
            &known_hosts,
            keychain.clone(),
            true,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(asked.len(), 1, "陌生主机应当问一次是否信任");
        assert!(
            std::fs::read_to_string(&known_hosts)
                .unwrap()
                .contains("127.0.0.1"),
            "信任之后应当写进信任文件"
        );
        assert!(keychain.is_empty(), "测试连接不该写钥匙串");

        // Trusted now: the second test asks nothing.
        let (result, asked) = test_login(
            login_request(server.port).with_password(TEST_PASSWORD),
            &known_hosts,
            keychain,
            false,
        );
        assert_eq!(result, Ok(()));
        assert!(asked.is_empty());
    }

    #[test]
    fn a_wrong_form_password_fails_even_with_the_right_one_saved() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        // What the user reported: the keychain holds the working password,
        // the form has been edited to a wrong one.
        let keychain = Arc::new(InMemorySecretStore::default());
        let saved = SecretRef::password("tester", "127.0.0.1", server.port);
        keychain.set(&saved, TEST_PASSWORD).unwrap();

        let (result, _) = test_login(
            login_request(server.port).with_password("wrong-password"),
            &known_hosts,
            keychain.clone(),
            true,
        );
        assert_eq!(result, Err("用户名或密码错误".to_string()));

        let (result, _) = test_login(
            login_request(server.port),
            &known_hosts,
            keychain.clone(),
            true,
        );
        assert_eq!(result, Err("未填写密码".to_string()));
        assert_eq!(
            keychain.get(&saved).unwrap().as_deref().map(String::as_str),
            Some(TEST_PASSWORD),
            "保存的密码原样不动"
        );
        assert_eq!(keychain.len(), 1);
    }

    #[test]
    fn declining_to_trust_fails_the_test_and_saves_nothing() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");

        let (result, asked) = test_login(
            login_request(server.port).with_password(TEST_PASSWORD),
            &known_hosts,
            Arc::new(InMemorySecretStore::default()),
            false,
        );
        assert_eq!(result, Err("未信任该主机的密钥".to_string()));
        assert_eq!(asked.len(), 1);
        assert!(
            !known_hosts.exists()
                || !std::fs::read_to_string(&known_hosts)
                    .unwrap()
                    .contains("127.0.0.1")
        );
    }

    #[test]
    fn a_changed_host_key_fails_the_test_without_asking() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let mut rng = russh::keys::key::safe_rng();
        let stale_key =
            russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).unwrap();
        learn_known_hosts_path(
            "127.0.0.1",
            server.port,
            stale_key.public_key(),
            &known_hosts,
        )
        .unwrap();

        let (result, asked) = test_login(
            login_request(server.port).with_password(TEST_PASSWORD),
            &known_hosts,
            Arc::new(InMemorySecretStore::default()),
            true,
        );
        assert!(
            result
                .as_ref()
                .is_err_and(|reason| reason.starts_with("主机密钥与已保存的不一致")),
            "{result:?}"
        );
        assert!(asked.is_empty(), "密钥变了不该再问要不要信任");
    }

    #[test]
    fn a_closed_port_fails_the_test_with_the_reason() {
        let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", 0)) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let directory = tempfile::tempdir().unwrap();
        let (result, asked) = test_login(
            login_request(port).with_password(TEST_PASSWORD),
            &directory.path().join("known_hosts"),
            Arc::new(InMemorySecretStore::default()),
            true,
        );
        assert_eq!(
            result,
            Err("连接被拒绝，该端口上没有服务在监听".to_string())
        );
        assert!(asked.is_empty());
    }

    #[test]
    fn a_saved_password_connects_without_asking() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let host = password_host(server.port);
        let secrets = Arc::new(InMemorySecretStore::default());
        secrets.set(&host.password_secret(), TEST_PASSWORD).unwrap();

        let report = connect_with_secrets(host, &known_hosts, secrets, |kind| match kind {
            ConnectionPromptKind::UnknownHost(_) => ConnectionPromptReply::TrustAndSave,
            other => panic!("unexpected prompt: {other:?}"),
        });

        assert!(
            !report
                .prompts
                .iter()
                .any(|kind| matches!(kind, ConnectionPromptKind::Authentication(_))),
            "已保存的密码不该再弹认证框"
        );
    }

    #[test]
    fn a_rejected_saved_password_asks_again_and_is_kept() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let host = password_host(server.port);
        let endpoint = host.password_secret();
        let secrets = Arc::new(InMemorySecretStore::default());
        secrets.set(&endpoint, "stale-password").unwrap();

        let report =
            connect_with_secrets(host, &known_hosts, secrets.clone(), trust_and_type_password);

        let instructions = report
            .prompts
            .iter()
            .find_map(|kind| match kind {
                ConnectionPromptKind::Authentication(prompt) => {
                    Some(crate::ssh::authentication_instructions(prompt))
                }
                _ => None,
            })
            .expect("被拒绝的密码应当退回认证弹框");
        assert!(
            instructions.contains("已保存的密码被服务器拒绝"),
            "弹框要说明为什么又问了一次：{instructions}"
        );
        assert_eq!(
            secrets
                .get(&endpoint)
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("stale-password"),
            "主机对话框里填的条目不该被静默删除"
        );
    }

    #[test]
    fn the_host_operating_system_is_detected_after_connecting() {
        let Some(server) = start_server_replying(TestAuth::Password, alpine_probe_reply) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");

        let report = connect_and_probe(
            password_host(server.port),
            &known_hosts,
            trust_and_type_password,
        );

        assert_eq!(report.host_os, Some(HostOs::Alpine));
        let execs = server
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .execs
            .clone();
        assert_eq!(
            execs,
            vec![PROBE_COMMAND.to_string()],
            "认出来了就不该再问第二遍"
        );
        // The server answered the keepalive ping, so there is a real reading.
        assert!(
            matches!(report.latency, Some(Latency::Measured(_))),
            "连上之后应当马上测到一次往返延迟：{:?}",
            report.latency
        );
    }

    /// A host whose shell answers the right sidebar's commands.
    fn tool_reply(command: &str) -> Option<&'static str> {
        match command {
            "echo one" => Some("one\n"),
            "echo two" => Some("two\n"),
            _ => None,
        }
    }

    /// Issue #212: the server's banner comes to the terminal, as Tailscale's
    /// check sends its sign-in link.
    #[test]
    fn the_servers_banner_comes_to_the_terminal() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        server
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .banner = Some("Visit: https://login.tailscale.com/a/1\r\n".into());
        let directory = tempfile::tempdir().unwrap();
        let report = connect(
            HostLogin::of(&password_host(server.port), None),
            &directory.path().join("known_hosts"),
            Arc::new(NoSecretStore),
            false,
            &[],
            trust_and_type_password,
        );
        let banners: Vec<_> = report
            .log
            .iter()
            .filter_map(|entry| match &entry.event {
                crate::connection::LogEvent::Banner(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(banners, ["Visit: https://login.tailscale.com/a/1"]);
    }

    #[test]
    fn commands_beside_the_shell_run_on_the_terminals_own_connection() {
        let Some(server) = start_server_replying(TestAuth::Password, tool_reply) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");

        let report = connect(
            HostLogin::of(&password_host(server.port), None),
            &known_hosts,
            Arc::new(NoSecretStore),
            false,
            &["echo one", "echo two"],
            trust_and_type_password,
        );

        // Answered in order, each with its own output, and with no second
        // login: the password was asked for once.
        assert_eq!(
            report.execs,
            vec![Ok("one\n".to_string()), Ok("two\n".to_string())]
        );
        let authentications = report
            .prompts
            .iter()
            .filter(|kind| matches!(kind, ConnectionPromptKind::Authentication(_)))
            .count();
        assert_eq!(authentications, 1);
        // The operating-system probe runs alongside; these two came in order.
        let execs: Vec<String> = server
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .execs
            .iter()
            .filter(|command| command.starts_with("echo"))
            .cloned()
            .collect();
        assert_eq!(execs, ["echo one", "echo two"]);
    }

    #[test]
    fn a_terminal_a_bastion_host_opened_carries_nothing_beside_it() {
        let Some(server) = start_server_replying(TestAuth::Password, tool_reply) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let mut login = HostLogin::of(&password_host(server.port), None);
        login.shell_only = true;

        let report = connect(
            login,
            &known_hosts,
            Arc::new(NoSecretStore),
            true,
            &["echo one"],
            trust_and_type_password,
        );

        // No probe, and a tool's command answered here without asking the
        // server; the round trip is still measured.
        assert_eq!(
            report.execs,
            vec![Err(
                "这个终端只能使用终端本身（堡垒机拉起的外部连接，或设了「网络设备 / 受限 Shell」的主机），不能另外执行命令".to_string()
            )]
        );
        assert_eq!(report.host_os, None);
        assert!(report.latency.is_some());
        let execs = server
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .execs
            .clone();
        assert!(execs.is_empty(), "{execs:?}");
    }

    #[test]
    fn a_command_for_the_assistant_is_read_apart_with_its_status() {
        let Some(server) = start_server_replying(TestAuth::Password, tool_reply) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");

        let report = connect_running(
            HostLogin::of(&password_host(server.port), None),
            &known_hosts,
            Arc::new(NoSecretStore),
            false,
            &[],
            &[CLI_COMMAND],
            trust_and_type_password,
        );

        // Both outputs apart, and the status the server sent after the EOF.
        let outcome = report.background[0].as_ref().unwrap();
        assert_eq!(outcome.stdout.head(), b"out");
        assert_eq!(outcome.stderr.head(), b"err");
        assert_eq!(
            outcome.end,
            crate::terminal::ExecEnd::Exited(Some(crate::ssh::ExecExit::Code(3)))
        );
    }

    #[test]
    fn a_bastion_terminal_starts_no_command_for_the_assistant() {
        let Some(server) = start_server_replying(TestAuth::Password, tool_reply) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let mut login = HostLogin::of(&password_host(server.port), None);
        login.shell_only = true;

        let report = connect_running(
            login,
            &known_hosts,
            Arc::new(NoSecretStore),
            false,
            &[],
            &["uptime"],
            trust_and_type_password,
        );

        assert_eq!(
            report.background,
            vec![Err(
                "这个终端只能使用终端本身（堡垒机拉起的外部连接，或设了「网络设备 / 受限 Shell」的主机），不能另外执行命令".to_string()
            )]
        );
        let execs = server
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .execs
            .clone();
        assert!(execs.is_empty(), "{execs:?}");
    }

    /// A host that never answers a channel beside the shell (an H3C switch
    /// out of lines, issue #102) shows its shell at once all the same: the
    /// probe waits beside it. It used to be waited for first, leaving the
    /// terminal blank but for its cursor.
    #[test]
    fn a_host_that_never_answers_the_probe_still_shows_its_shell() {
        let Some(server) = start_server_with(TestAuth::Password, alpine_probe_reply, true) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let provider = SshTerminalTransportProvider::with_connector(SshConnector::new(
            directory.path().join("known_hosts"),
            Arc::new(NoSecretStore),
        ));
        let factory = provider.factory_for(
            &HostLogin::of(&password_host(server.port), None),
            &RememberedSecrets::default(),
        );
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = async_channel::unbounded();
        let worker = thread::spawn(move || {
            factory
                .create()
                .run(TerminalSize::DEFAULT, command_rx, event_tx)
        });
        let deadline = std::time::Instant::now() + PROBE_PATIENCE / 2;
        let mut output = Vec::new();
        while !output.ends_with(b"ready\r\n") {
            assert!(
                std::time::Instant::now() < deadline,
                "the shell never showed: {:?}",
                String::from_utf8_lossy(&output)
            );
            match event_rx.try_recv() {
                Ok(TerminalTransportEvent::Prompt(prompt)) => command_tx
                    .send(TerminalTransportCommand::PromptReply {
                        request_id: prompt.request_id(),
                        reply: trust_and_type_password(prompt.kind()),
                    })
                    .unwrap(),
                Ok(TerminalTransportEvent::Output(bytes)) => output.extend(bytes),
                Ok(TerminalTransportEvent::Failed(error)) => panic!("SSH failed: {error}"),
                Ok(_) => {}
                Err(_) => thread::sleep(Duration::from_millis(5)),
            }
        }
        // And it takes what is typed.
        command_tx
            .send(TerminalTransportCommand::Write(b"hi\n".to_vec()))
            .unwrap();
        let echoed = std::time::Instant::now() + Duration::from_secs(2);
        while !output.ends_with(b"hi\n") && std::time::Instant::now() < echoed {
            match event_rx.try_recv() {
                Ok(TerminalTransportEvent::Output(bytes)) => output.extend(bytes),
                Ok(_) => {}
                Err(_) => thread::sleep(Duration::from_millis(5)),
            }
        }
        assert!(
            output.ends_with(b"hi\n"),
            "{:?}",
            String::from_utf8_lossy(&output)
        );
        // The probe never ran.
        assert!(server.state.lock().unwrap().execs.is_empty());
        drop(command_tx);
        let _ = worker.join();
    }

    #[test]
    fn a_host_that_has_no_uname_is_asked_again_the_windows_way() {
        let Some(server) = start_server_replying(TestAuth::Password, windows_probe_reply) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");

        let report = connect_and_probe(
            password_host(server.port),
            &known_hosts,
            trust_and_type_password,
        );

        assert_eq!(report.host_os, Some(HostOs::Windows));
        let execs = server
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .execs
            .clone();
        assert_eq!(
            execs,
            vec![PROBE_COMMAND.to_string(), WINDOWS_PROBE_COMMAND.to_string()]
        );
    }

    #[test]
    fn a_host_that_answers_nothing_leaves_the_host_unmarked() {
        let Some(server) = start_server(TestAuth::Password) else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");

        let report = connect_and_probe(
            password_host(server.port),
            &known_hosts,
            trust_and_type_password,
        );

        assert_eq!(report.host_os, None);
    }

    #[test]
    fn secret_debug_never_contains_plaintext() {
        let reply = ConnectionPromptReply::Answers(vec![ConnectionSecret::new("super-secret")]);
        let debug = format!("{reply:?}");
        assert!(!debug.contains("super-secret"));
        assert!(debug.contains("redacted"));
    }

    #[test]
    fn explicit_private_key_and_keyboard_interactive_authenticate() {
        let directory = tempfile::tempdir().unwrap();
        let mut rng = russh::keys::key::safe_rng();
        let client_key =
            russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).unwrap();
        let Some(key_server) = start_server(TestAuth::PublicKey(client_key.public_key().clone()))
        else {
            eprintln!(
                "loopback sockets are unavailable in this sandbox; skipping integration body"
            );
            return;
        };
        let key_path = directory.path().join("id_ed25519");
        client_key
            .write_openssh_file(&key_path, russh::keys::ssh_key::LineEnding::LF)
            .unwrap();
        let key_credential = crate::host::Credential::new(
            crate::host::CredentialId(1),
            crate::host::CredentialDraft::new(
                "key-test",
                crate::host::CredentialKind::Key,
                "tester",
            )
            .with_key_path(key_path.to_string_lossy().into_owned()),
        );
        connect(
            HostLogin::with_credential(
                "127.0.0.1",
                key_server.port,
                key_credential.user.as_ref(),
                &key_credential,
            ),
            &directory.path().join("key-known-hosts"),
            Arc::new(NoSecretStore),
            false,
            &[],
            |prompt| match prompt {
                ConnectionPromptKind::UnknownHost(_) => ConnectionPromptReply::TrustAndSave,
                other => panic!("unexpected key-auth prompt: {other:?}"),
            },
        );
        drop(key_server);

        let Some(interactive_server) = start_server(TestAuth::KeyboardInteractive) else {
            panic!("loopback became unavailable during keyboard-interactive test")
        };
        let interactive_host = Host::new(
            crate::host::HostId(2),
            crate::host::HostDraft::new(
                "interactive-test",
                "127.0.0.1",
                interactive_server.port,
                "tester",
                AuthKind::Password,
                None,
            ),
        );
        let mut saw_challenge = false;
        connect_then_shutdown(
            interactive_host,
            &directory.path().join("interactive-known-hosts"),
            |prompt| match prompt {
                ConnectionPromptKind::UnknownHost(_) => ConnectionPromptReply::TrustAndSave,
                ConnectionPromptKind::Authentication(authentication) => {
                    saw_challenge = true;
                    let fields = crate::ssh::authentication_fields(authentication);
                    assert_eq!(
                        crate::ssh::authentication_title(authentication),
                        "双字段验证"
                    );
                    assert_eq!(fields.len(), 2);
                    assert!(fields[0].echo());
                    assert!(!fields[1].echo());
                    ConnectionPromptReply::Answers(vec![
                        ConnectionSecret::new("tester"),
                        ConnectionSecret::new("123456"),
                    ])
                }
                other => panic!("unexpected interactive prompt: {other:?}"),
            },
        );
        assert!(saw_challenge);
    }

    #[test]
    fn a_connection_test_answers_a_keyboard_interactive_password_question() {
        let Some(server) = start_server(TestAuth::KeyboardPassword) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let test = |request| {
            test_login(
                request,
                &known_hosts,
                Arc::new(InMemorySecretStore::default()),
                true,
            )
            .0
        };

        assert_eq!(
            test(login_request(server.port).with_password(TEST_PASSWORD)),
            Ok(())
        );
        assert_eq!(
            test(login_request(server.port).with_password("wrong")),
            Err("用户名或密码错误".to_string())
        );
        assert_eq!(
            test(login_request(server.port)),
            Err("未填写密码".to_string())
        );
    }

    #[test]
    fn exec_answers_a_keyboard_interactive_password_question_with_the_saved_password() {
        let Some(server) = start_server(TestAuth::KeyboardPassword) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        trust_server(server.port, &known_hosts);
        let host = password_host(server.port);
        let saved = |password: Option<&str>| {
            let keychain = Arc::new(InMemorySecretStore::default());
            if let Some(password) = password {
                keychain.set(&host.password_secret(), password).unwrap();
            }
            keychain
        };

        let (result, stdout, _) = run_cli_command(&host, &known_hosts, saved(Some(TEST_PASSWORD)));
        assert_eq!(result.unwrap(), crate::ssh::ExecExit::Code(3));
        assert_eq!(stdout, b"out");

        for (password, message) in [
            (None, "没有保存密码"),
            (Some("wrong"), "保存的密码被服务器拒绝"),
        ] {
            let (result, _, _) = run_cli_command(&host, &known_hosts, saved(password));
            let error = result.unwrap_err();
            assert_eq!(error.kind, crate::ssh::ExecErrorKind::MissingCredential);
            let text = crate::ssh::describe_exec_error(&error);
            assert!(text.contains(message), "{text}");
        }
    }

    #[test]
    fn a_rejected_saved_password_asks_the_keyboard_interactive_question_again() {
        let Some(server) = start_server(TestAuth::KeyboardPassword) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let host = password_host(server.port);
        let keychain = Arc::new(InMemorySecretStore::default());
        keychain.set(&host.password_secret(), "wrong").unwrap();

        let report = connect_with_secrets(
            host,
            &directory.path().join("known_hosts"),
            keychain,
            |prompt| match prompt {
                ConnectionPromptKind::UnknownHost(_) => ConnectionPromptReply::TrustAndSave,
                ConnectionPromptKind::Authentication(authentication) => {
                    assert_eq!(
                        crate::ssh::authentication_instructions(authentication),
                        "已保存的密码被服务器拒绝，请重新输入"
                    );
                    let fields = crate::ssh::authentication_fields(authentication);
                    assert_eq!(fields.len(), 1);
                    assert_eq!(fields[0].label(), "Password: ");
                    assert!(!fields[0].echo());
                    ConnectionPromptReply::Answers(vec![ConnectionSecret::new(TEST_PASSWORD)])
                }
                other => panic!("unexpected prompt: {other:?}"),
            },
        );
        // Asked once, for the password; the round with nothing to answer
        // after it is answered without asking.
        let asked = report
            .prompts
            .iter()
            .filter(|prompt| matches!(prompt, ConnectionPromptKind::Authentication(_)))
            .count();
        assert_eq!(asked, 1);
    }

    /// A host that fills in one-time codes asked as `wording` says, `None`
    /// for the usual wordings, logging in as `auth`.
    fn coded_host(port: u16, auth: AuthKind, wording: Option<&str>) -> Host {
        Host::new(
            crate::host::HostId(1),
            crate::host::HostDraft::new("coded", "127.0.0.1", port, "tester", auth, None)
                .with_totp(Some(crate::host::TotpSettings {
                    prompt: wording.map(Into::into),
                })),
        )
    }

    /// A keychain with the code's secret of `host`, and its password.
    fn coded_keychain(host: &Host, password: bool) -> Arc<InMemorySecretStore> {
        let keychain = Arc::new(InMemorySecretStore::default());
        keychain.set(&host.totp_secret(), TOTP_SECRET).unwrap();
        if password {
            keychain
                .set(&host.password_secret(), TEST_PASSWORD)
                .unwrap();
        }
        keychain
    }

    /// Trust the host and nothing else: a question for a code fails the test.
    fn trust_only(kind: &ConnectionPromptKind) -> ConnectionPromptReply {
        match kind {
            ConnectionPromptKind::UnknownHost(_) => ConnectionPromptReply::TrustAndSave,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }

    #[test]
    fn a_host_fills_in_the_one_time_code_its_server_asks_for() {
        let shapes = [
            // The screenshot's server, matched by the host's wording.
            (
                TotpShape::PasswordThenCode(SCREENSHOT_QUESTION),
                Some("Please enter the mobile app OTP verification code"),
            ),
            // The same, by the usual wordings.
            (TotpShape::PasswordThenCode(SCREENSHOT_QUESTION), None),
            (TotpShape::Together("Verification code: "), None),
            (
                TotpShape::Explained("Please enter the mobile app OTP verification code."),
                Some("OTP verification code"),
            ),
        ];
        for (shape, wording) in shapes {
            let Some(server) = start_server(TestAuth::Totp(shape)) else {
                eprintln!("loopback sockets are unavailable in this sandbox; skipping");
                return;
            };
            let directory = tempfile::tempdir().unwrap();
            let host = coded_host(server.port, AuthKind::Password, wording);
            let keychain = coded_keychain(&host, true);
            connect_with_secrets(
                host,
                &directory.path().join("known_hosts"),
                keychain,
                trust_only,
            );
        }
    }

    #[test]
    fn a_connection_nobody_can_answer_for_logs_in_with_the_code() {
        let Some(server) = start_server(TestAuth::Totp(TotpShape::PasswordThenCode(
            SCREENSHOT_QUESTION,
        ))) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        trust_server_with_code(server.port, &known_hosts);

        // The CLI's `exec`, with what the keychain has.
        let host = coded_host(server.port, AuthKind::Password, None);
        let (result, stdout, _) = run_cli_command(&host, &known_hosts, coded_keychain(&host, true));
        assert_eq!(result.unwrap(), crate::ssh::ExecExit::Code(3));
        assert_eq!(stdout, b"out");
        // Without the secret, the code is a question nobody can answer.
        let keychain = Arc::new(InMemorySecretStore::default());
        keychain
            .set(&host.password_secret(), TEST_PASSWORD)
            .unwrap();
        let (result, _, _) = run_cli_command(&host, &known_hosts, keychain);
        assert_eq!(
            result.unwrap_err().kind,
            crate::ssh::ExecErrorKind::MissingCredential
        );

        // 测试连接, with what the form has typed.
        let typed = |secret: &str| {
            let mut login =
                HostLogin::manual("127.0.0.1", server.port, "tester", AuthKind::Password);
            login.totp = Some(Box::new(crate::host::TotpLogin {
                prompt: None,
                secret: SecretRef::totp(""),
            }));
            crate::connection::LoginTest::typed(login)
                .with_password(TEST_PASSWORD)
                .with_totp_secret(secret)
        };
        let test = |request| {
            test_login(
                request,
                &known_hosts,
                Arc::new(InMemorySecretStore::default()),
                false,
            )
            .0
        };
        assert_eq!(test(typed(TOTP_SECRET)), Ok(()));
        assert!(test(typed("")).is_err());
    }

    /// Trust the TOTP test server's key, logging in as the host form's
    /// 测试连接 would.
    fn trust_server_with_code(port: u16, known_hosts: &Path) {
        let mut login = HostLogin::manual("127.0.0.1", port, "tester", AuthKind::Password);
        login.totp = Some(Box::new(crate::host::TotpLogin {
            prompt: None,
            secret: SecretRef::totp(""),
        }));
        let (result, _) = test_login(
            crate::connection::LoginTest::typed(login)
                .with_password(TEST_PASSWORD)
                .with_totp_secret(TOTP_SECRET),
            known_hosts,
            Arc::new(InMemorySecretStore::default()),
            true,
        );
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn a_code_without_its_secret_is_asked_alone() {
        let Some(server) = start_server(TestAuth::Totp(TotpShape::PasswordThenCode(
            SCREENSHOT_QUESTION,
        ))) else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let host = coded_host(server.port, AuthKind::Password, None);
        // The password is saved; the code's secret is not.
        let keychain = Arc::new(InMemorySecretStore::default());
        keychain
            .set(&host.password_secret(), TEST_PASSWORD)
            .unwrap();
        let report = connect_with_secrets(
            host,
            &directory.path().join("known_hosts"),
            keychain,
            |prompt| match prompt {
                ConnectionPromptKind::UnknownHost(_) => ConnectionPromptReply::TrustAndSave,
                ConnectionPromptKind::Authentication(authentication) => {
                    let fields = crate::ssh::authentication_fields(authentication);
                    assert_eq!(fields.len(), 1);
                    assert_eq!(fields[0].label(), SCREENSHOT_QUESTION);
                    ConnectionPromptReply::Answers(vec![ConnectionSecret::new(
                        current_codes()[1].clone(),
                    )])
                }
                other => panic!("unexpected prompt: {other:?}"),
            },
        );
        let asked = report
            .prompts
            .iter()
            .filter(|prompt| matches!(prompt, ConnectionPromptKind::Authentication(_)))
            .count();
        assert_eq!(asked, 1);
    }

    #[test]
    fn a_login_without_a_password_answers_only_the_code() {
        let Some(server) = start_server(TestAuth::Totp(TotpShape::CodeOnly("Verification code: ")))
        else {
            eprintln!("loopback sockets are unavailable in this sandbox; skipping");
            return;
        };
        let directory = tempfile::tempdir().unwrap();
        let host = coded_host(server.port, AuthKind::NoPassword, None);
        let keychain = coded_keychain(&host, false);
        connect_with_secrets(
            host,
            &directory.path().join("known_hosts"),
            keychain,
            trust_only,
        );

        // A password the server asks for first is still not asked.
        let Some(server) = start_server(TestAuth::Totp(TotpShape::PasswordThenCode(
            "Verification code: ",
        ))) else {
            panic!("loopback became unavailable");
        };
        let mut login = HostLogin::manual("127.0.0.1", server.port, "tester", AuthKind::NoPassword);
        login.totp = Some(Box::new(crate::host::TotpLogin {
            prompt: None,
            secret: SecretRef::totp(""),
        }));
        let (result, _) = test_login(
            crate::connection::LoginTest::typed(login).with_totp_secret(TOTP_SECRET),
            &directory.path().join("known_hosts"),
            Arc::new(InMemorySecretStore::default()),
            true,
        );
        assert!(result.is_err());
    }

    /// A terminal connecting to a server whose key is not the one saved for
    /// it, stopped at the question about the key.
    struct ChangedKey {
        server: RunningTestServer,
        known_hosts: std::path::PathBuf,
        stale: String,
        prompt: crate::connection::ConnectionPrompt,
        commands: mpsc::Sender<TerminalTransportCommand>,
        events: async_channel::Receiver<TerminalTransportEvent>,
        done: mpsc::Receiver<anyhow::Result<()>>,
        worker: thread::JoinHandle<()>,
        _directory: tempfile::TempDir,
    }

    impl ChangedKey {
        fn connect() -> Option<Self> {
            let Some(server) = start_server(TestAuth::Password) else {
                eprintln!(
                    "loopback sockets are unavailable in this sandbox; skipping integration body"
                );
                return None;
            };
            let directory = tempfile::tempdir().unwrap();
            let known_hosts = directory.path().join("known_hosts");
            let mut rng = russh::keys::key::safe_rng();
            let stale_key =
                russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).unwrap();
            learn_known_hosts_path(
                "127.0.0.1",
                server.port,
                stale_key.public_key(),
                &known_hosts,
            )
            .unwrap();
            let stale = stale_key
                .public_key()
                .fingerprint(russh::keys::HashAlg::Sha256)
                .to_string();
            let host = password_host(server.port);
            let provider = SshTerminalTransportProvider::with_connector(SshConnector::new(
                &known_hosts,
                Arc::new(NoSecretStore),
            ));
            let factory =
                provider.factory_for(&HostLogin::of(&host, None), &RememberedSecrets::default());
            let (commands, command_rx) = mpsc::channel();
            let (event_tx, events) = async_channel::unbounded();
            let (done_tx, done) = mpsc::channel();
            let worker = thread::spawn(move || {
                done_tx
                    .send(
                        factory
                            .create()
                            .run(TerminalSize::DEFAULT, command_rx, event_tx),
                    )
                    .unwrap();
            });
            // What the log is told comes first: connecting, the server.
            let prompt = loop {
                match events.recv_blocking().unwrap() {
                    TerminalTransportEvent::Prompt(prompt) => break prompt,
                    TerminalTransportEvent::Log(_) => {}
                    event => panic!("unexpected event: {event:?}"),
                }
            };
            Some(Self {
                server,
                known_hosts,
                stale,
                prompt,
                commands,
                events,
                done,
                worker,
                _directory: directory,
            })
        }

        fn answer(&self, reply: ConnectionPromptReply) {
            self.commands
                .send(TerminalTransportCommand::PromptReply {
                    request_id: self.prompt.request_id(),
                    reply,
                })
                .unwrap();
        }

        /// The keys saved for the server now, by fingerprint.
        fn saved(&self) -> Vec<String> {
            russh::keys::known_hosts::known_host_keys_path(
                "127.0.0.1",
                self.server.port,
                &self.known_hosts,
            )
            .unwrap()
            .into_iter()
            .map(|(_, key)| key.fingerprint(russh::keys::HashAlg::Sha256).to_string())
            .collect()
        }
    }

    #[test]
    fn a_changed_host_key_is_asked_about_and_declining_blocks_it() {
        let Some(changed) = ChangedKey::connect() else {
            return;
        };
        let ConnectionPromptKind::HostKeyChanged(question) = changed.prompt.kind().clone() else {
            panic!("unexpected prompt: {:?}", changed.prompt.kind());
        };
        assert_eq!(question.host(), "127.0.0.1");
        assert_eq!(question.port(), changed.server.port);
        assert_eq!(
            question.old_fingerprints(),
            std::slice::from_ref(&changed.stale)
        );
        assert_ne!(question.fingerprint(), changed.stale);

        changed.answer(ConnectionPromptReply::Cancel);
        assert!(
            changed
                .done
                .recv_timeout(Duration::from_secs(3))
                .expect("mismatched host connection did not stop")
                .is_err()
        );
        assert_eq!(changed.saved(), std::slice::from_ref(&changed.stale));
        changed.worker.join().unwrap();
    }

    #[test]
    fn updating_a_changed_host_key_replaces_the_saved_one_and_logs_in() {
        let Some(changed) = ChangedKey::connect() else {
            return;
        };
        let ConnectionPromptKind::HostKeyChanged(question) = changed.prompt.kind().clone() else {
            panic!("unexpected prompt: {:?}", changed.prompt.kind());
        };
        changed.answer(ConnectionPromptReply::TrustAndSave);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            assert!(
                std::time::Instant::now() < deadline,
                "the login did not go on"
            );
            match changed.events.recv_blocking().unwrap() {
                TerminalTransportEvent::Prompt(prompt) => match prompt.kind() {
                    ConnectionPromptKind::Authentication(_) => changed
                        .commands
                        .send(TerminalTransportCommand::PromptReply {
                            request_id: prompt.request_id(),
                            reply: ConnectionPromptReply::Answers(vec![ConnectionSecret::new(
                                TEST_PASSWORD,
                            )]),
                        })
                        .unwrap(),
                    other => panic!("unexpected prompt: {other:?}"),
                },
                TerminalTransportEvent::Started => break,
                TerminalTransportEvent::Failed(error) => panic!("SSH failed: {error}"),
                _ => {}
            }
        }
        // The stale key is gone, the server's is saved in its place.
        assert_eq!(changed.saved(), [question.fingerprint().to_string()]);
        changed
            .commands
            .send(TerminalTransportCommand::Shutdown)
            .unwrap();
        changed
            .done
            .recv_timeout(Duration::from_secs(3))
            .expect("the terminal did not stop")
            .unwrap();
        changed.worker.join().unwrap();
    }
}
