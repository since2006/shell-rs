//! SSH connection and authentication shared by terminals and SFTP.
use super::error::{
    AgentProblem, AgentUnreachable, AuthError, ConnectError, ForwardProblem, JumpServerProblem,
    KnownHostsError, MissingCredential, PasswordWanted, RouteFailure, WrapErr, find_cause, wrap,
};
use super::log::{AuthAnswer, AuthAttempt, HostKeyTrust, LogEntry, LogEvent, LogSink, safe_banner};
use super::login::{
    DEFAULT_KEY_FILES, HostLogin, JumpLogin, JumpServerAccess, JumpServerAuth, JumpServerLogin,
    LoginMethod, LoginRoute, ProxyCommandLogin, ProxyLogin, TotpLogin,
};
use super::prompt::{
    AuthenticationRequest, ConnectionPrompt, ConnectionPromptField, ConnectionPromptKind,
    ConnectionPromptReply, ConnectionSecret,
};
use super::session::ChannelStream;
use super::totp;
use anyhow::{Result, anyhow, bail};
use russh::keys::{
    HashAlg, PrivateKeyWithHashAlg, PublicKey,
    known_hosts::{known_host_keys_path, learn_known_hosts_path},
    load_secret_key, parse_public_key_base64,
};
use russh::{
    MethodKind, MethodSet,
    client::{self, AuthResult, KeyboardInteractiveAuthResponse},
};
use std::{
    collections::HashMap,
    future::Future,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot, watch};
use zeroize::Zeroizing;

use super::proxy::{ProxyAuth, handshake};
use super::secret::{RememberedSecrets, SecretRef, SharedSecretSource, read_secret};
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long the SSH handshake over a proxy command may take: such a
/// command may first have the user sign in in the browser (`cloudflared
/// access`, AWS SSM).
const PROXY_COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
/// How long a failed connection over a proxy command waits to see whether
/// the command ended, which then is what to tell.
const PROXY_COMMAND_END_WAIT: Duration = Duration::from_millis(300);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
/// Keepalives unanswered before a connection is given up: with the
/// interval, about two minutes without a word from the server.
const KEEPALIVE_MAX: usize = 3;
/// How long Windows goes on resending what the server has not acknowledged
/// before it gives the connection up, in seconds. Its own default, five
/// resends, is about 20 seconds: a VPN or Wi-Fi hiccup then ends a session
/// the keepalives would have kept (issue #140). Longer than they wait, so
/// they decide.
#[cfg(windows)]
const RESEND_TIMEOUT_SECONDS: u32 = 150;
const AUTH_RETRIES: usize = 3;
/// How long to wait for the agent to answer the door. A named pipe that
/// stays busy would otherwise be retried forever.
const AGENT_TIMEOUT: Duration = Duration::from_secs(5);
static NEXT_PROMPT_ID: AtomicU64 = AtomicU64::new(1);

/// What one connection logs in with: a host's login as the store resolved
/// it on the UI thread, credential and all.
#[derive(Clone)]
pub struct SshConnectionConfig {
    login: HostLogin,
}

impl From<&HostLogin> for SshConnectionConfig {
    fn from(login: &HostLogin) -> Self {
        Self {
            login: login.clone(),
        }
    }
}

impl SshConnectionConfig {
    /// See [`HostLogin::shell_only`].
    pub fn shell_only(&self) -> bool {
        self.login.shell_only
    }

    /// See [`HostLogin::exec_beside_the_shell`].
    pub fn exec_beside_the_shell(&self) -> bool {
        self.login.exec_beside_the_shell()
    }
}

/// Where the SSH agent listens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AgentLocation {
    /// The user's own agent: the socket `SSH_AUTH_SOCK` names on macOS and
    /// Linux, the OpenSSH agent service's pipe on Windows.
    #[default]
    System,
    /// An agent at this socket or pipe. Tests use it rather than change the
    /// process's environment under other tests.
    At(PathBuf),
    /// No agent at all, as on a phone: a login that is only the agent says
    /// it is not supported here.
    None,
}

/// Cloneable trust and credential service. Every connector of one trust
/// file shares its lock, whoever made it.
#[derive(Clone)]
pub struct SshConnector {
    known_hosts_path: PathBuf,
    known_hosts_lock: Arc<Mutex<()>>,
    secrets: SharedSecretSource,
    agent: AgentLocation,
    /// Where a login without a password looks for [`DEFAULT_KEY_FILES`].
    key_dir: Option<PathBuf>,
    /// See [`Self::with_nat64`].
    nat64: bool,
}
impl SshConnector {
    /// Trusts the host keys in the file at `path`, reads saved secrets from
    /// `secrets`, and uses the user's own agent and `~/.ssh`.
    pub fn new(path: impl Into<PathBuf>, secrets: SharedSecretSource) -> Self {
        let known_hosts_path = path.into();
        Self {
            known_hosts_lock: known_hosts_lock(&known_hosts_path),
            known_hosts_path,
            secrets,
            agent: AgentLocation::System,
            key_dir: dirs::home_dir().map(|home| home.join(".ssh")),
            nat64: false,
        }
    }

    /// Use the agent at `agent` instead of the user's own.
    pub fn with_agent(mut self, agent: AgentLocation) -> Self {
        self.agent = agent;
        self
    }

    /// Look for the default keys in `dir` rather than `~/.ssh`; `None`
    /// tries none.
    pub fn with_default_key_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.key_dir = dir;
        self
    }

    /// Connect to IPv4 addresses as the system's resolver gives them, as
    /// iOS asks of apps: on an IPv6-only network with NAT64, that is the
    /// IPv6 address that reaches them, where the address as written does
    /// not. Only Apple's systems do this; elsewhere it changes nothing.
    pub fn with_nat64(mut self, nat64: bool) -> Self {
        self.nat64 = nat64;
        self
    }

    /// The same connector, reading what `remembered` keeps before its saved
    /// secrets and keeping there what the user types and is accepted: one
    /// tab's connections (issue #156).
    pub fn remembering(&self, remembered: &RememberedSecrets) -> Self {
        Self {
            secrets: remembered.over(self.secrets.clone()),
            ..self.clone()
        }
    }
    /// Must run on a worker: keychain and private-key reads are blocking.
    pub async fn connect(
        &self,
        config: &SshConnectionConfig,
        broker: Arc<SshPrompts>,
    ) -> Result<(client::Handle<SshClientHandler>, String)> {
        self.connect_with(config, broker, &self.secrets).await
    }

    /// Same as [`Self::connect`], for a connection that carries port
    /// forwards. The receiver yields every channel the server opens for a
    /// remote forward, and ends when the connection does: the handler that
    /// feeds it lives exactly as long as the connection, so this is how an
    /// idle forward learns that its connection is gone.
    pub async fn connect_forwarding(
        &self,
        config: &SshConnectionConfig,
        broker: Arc<SshPrompts>,
    ) -> Result<(SshHandle, String, mpsc::UnboundedReceiver<ForwardedTcpip>)> {
        let (sender, receiver) = mpsc::unbounded_channel();
        let (handle, fingerprint) = self
            .connect_inner(config, broker, &self.secrets, Some(sender), None)
            .await?;
        Ok((handle, fingerprint, receiver))
    }

    /// The keychain this connector reads saved secrets from.
    pub fn secrets(&self) -> &SharedSecretSource {
        &self.secrets
    }

    /// Same as [`Self::connect`], with saved secrets read from `secrets`.
    pub async fn connect_with(
        &self,
        config: &SshConnectionConfig,
        broker: Arc<SshPrompts>,
        secrets: &SharedSecretSource,
    ) -> Result<(client::Handle<SshClientHandler>, String)> {
        self.connect_inner(config, broker, secrets, None, None)
            .await
    }

    /// Same as [`Self::connect`], also reporting the directory a JumpServer
    /// bastion's SFTP server is rooted at on the asset (koko chroots an
    /// SFTP session to the platform's `sftp_home`), when the route goes
    /// through one.
    pub(crate) async fn connect_for_sftp(
        &self,
        config: &SshConnectionConfig,
        broker: Arc<SshPrompts>,
    ) -> Result<(client::Handle<SshClientHandler>, String, Option<String>)> {
        let mut sftp_home = None;
        let (handle, fingerprint) = self
            .connect_inner(config, broker, &self.secrets, None, Some(&mut sftp_home))
            .await?;
        Ok((handle, fingerprint, sftp_home))
    }

    async fn connect_inner(
        &self,
        config: &SshConnectionConfig,
        broker: Arc<SshPrompts>,
        secrets: &SharedSecretSource,
        forwarded: Option<mpsc::UnboundedSender<ForwardedTcpip>>,
        sftp_home: Option<&mut Option<String>>,
    ) -> Result<(client::Handle<SshClientHandler>, String)> {
        let login = &config.login;
        if let LoginRoute::ProxyCommand(proxy) = &login.route {
            return self
                .through_proxy_command(proxy, login, None, &broker, secrets, forwarded)
                .await;
        }
        if let LoginRoute::JumpServer(JumpServerAccess::Bastion(jump)) = &login.route {
            return self
                .through_jumpserver(jump, login, &broker, secrets, forwarded, sftp_home)
                .await;
        }
        let tunnel = self
            .open_route(&login.route, &login.host, login.port, &broker, secrets)
            .await?;
        let leg = Leg::Host {
            handshake: CONNECT_TIMEOUT,
        };
        self.log_in(tunnel, login, leg, &broker, secrets, forwarded)
            .await
    }

    /// Log in to `login`'s host over its proxy command. A failure the
    /// command ended with is told as the command's end and what it said.
    async fn through_proxy_command(
        &self,
        proxy: &ProxyCommandLogin,
        login: &HostLogin,
        jump_name: Option<&str>,
        broker: &Arc<SshPrompts>,
        secrets: &SharedSecretSource,
        forwarded: Option<mpsc::UnboundedSender<ForwardedTcpip>>,
    ) -> Result<(client::Handle<SshClientHandler>, String)> {
        let command =
            super::proxy_command::expand(&proxy.command, &login.host, login.port, &login.user)?;
        broker.log(
            jump_name,
            LogEvent::StartingProxyCommand {
                command: command.clone(),
            },
        );
        let (stream, watch) = super::proxy_command::spawn(&command)?;
        let leg = match jump_name {
            Some(name) => Leg::Jump {
                name,
                handshake: PROXY_COMMAND_TIMEOUT,
            },
            None => Leg::Host {
                handshake: PROXY_COMMAND_TIMEOUT,
            },
        };
        let logged_in = self
            .log_in(Box::new(stream), login, leg, broker, secrets, forwarded)
            .await;
        match logged_in {
            Ok(done) => Ok(done),
            Err(error) => Err(match watch.ended_within(PROXY_COMMAND_END_WAIT).await {
                Some(ended) => wrap(ended, error),
                None => error,
            }),
        }
    }

    /// Log in to a JumpServer asset through the bastion: mint a connection
    /// token from the bastion's API with the source's saved secret, then
    /// log in at the bastion's terminal port with it, as koko takes a token
    /// (v3.10 and v5 alike): the user name is `JMS-` and the token's id,
    /// and the password is the token's value. The asset's own credentials
    /// never leave the bastion, and every session is audited there.
    async fn through_jumpserver(
        &self,
        jump: &JumpServerLogin,
        login: &HostLogin,
        broker: &Arc<SshPrompts>,
        secrets: &SharedSecretSource,
        forwarded: Option<mpsc::UnboundedSender<ForwardedTcpip>>,
        sftp_home: Option<&mut Option<String>>,
    ) -> Result<(SshHandle, String)> {
        let want_sftp_home = sftp_home.is_some();
        let (token, home) = mint_jumpserver_token(jump, secrets, want_sftp_home).await?;
        if let (Some(slot), Some(home)) = (sftp_home, home) {
            *slot = Some(home);
        }
        let mut token_login = login.clone();
        token_login.host = jump.host.clone();
        token_login.port = jump.terminal_port;
        token_login.route = LoginRoute::Direct;
        // A token that named no value has only the way the first versions
        // tried: the id alone as the user name, by the server's `none`
        // method.
        let user = token.user();
        let password = (!token.value.is_empty()).then_some(token.value);
        match &password {
            Some(_) => {
                token_login.user = user;
                token_login.method = LoginMethod::Password;
            }
            None => {
                token_login.user = token.id;
                token_login.method = LoginMethod::None;
            }
        }
        let tunnel = self
            .open_route(
                &token_login.route,
                &token_login.host,
                token_login.port,
                broker,
                secrets,
            )
            .await?;
        let leg = Leg::Host {
            handshake: CONNECT_TIMEOUT,
        };
        self.log_in_with(
            tunnel,
            &token_login,
            leg,
            broker,
            secrets,
            forwarded,
            password.as_ref(),
        )
        .await
    }

    /// A stream to `host:port` by `route`: a socket, through the proxy, or a
    /// channel through the last jump host. Each leg is given up after
    /// `CONNECT_TIMEOUT`, not counting time spent answering, or when
    /// `broker` is shut down; the jump hosts log in with their own logins and
    /// ask through `broker`, naming the jump host. What an SSH login starts
    /// from, and all a Telnet connection is.
    pub async fn open_route(
        &self,
        route: &LoginRoute,
        host: &str,
        port: u16,
        broker: &Arc<SshPrompts>,
        secrets: &SharedSecretSource,
    ) -> Result<Tunnel> {
        Ok(match route {
            LoginRoute::Direct => Box::new(direct(broker, None, host, port, self.nat64).await?),
            LoginRoute::Proxy(proxy) => {
                Box::new(proxied(broker, None, proxy, (host, port), secrets, self.nat64).await?)
            }
            // Only SSH logins take one (`through_proxy_command`).
            LoginRoute::ProxyCommand(_) => bail!(RouteFailure::ProxyCommandUnsupported),
            // Minted in `connect_inner`, not opened as a stream from here:
            // a JumpServer route dials the bastion with a token of its own,
            // and one whose source is gone is no way at all.
            LoginRoute::JumpServer(JumpServerAccess::Bastion(_)) => {
                bail!(RouteFailure::JumpServerAsHop)
            }
            LoginRoute::JumpServer(JumpServerAccess::SourceGone) => {
                bail!(RouteFailure::JumpServerSourceGone)
            }
            LoginRoute::Jump(hops) => {
                self.through_jumps(hops, (host, port), broker, secrets)
                    .await?
            }
        })
    }

    /// Open the SSH connection to `login`'s host over `tunnel` and log in,
    /// as the `leg` it is.
    async fn log_in(
        &self,
        tunnel: Tunnel,
        login: &HostLogin,
        leg: Leg<'_>,
        broker: &Arc<SshPrompts>,
        secrets: &SharedSecretSource,
        forwarded: Option<mpsc::UnboundedSender<ForwardedTcpip>>,
    ) -> Result<(SshHandle, String)> {
        self.log_in_with(tunnel, login, leg, broker, secrets, forwarded, None)
            .await
    }

    /// [`Self::log_in`], logging in with a JumpServer connection token's
    /// value as the password when there is one: see [`token_login`].
    #[allow(clippy::too_many_arguments)]
    async fn log_in_with(
        &self,
        tunnel: Tunnel,
        login: &HostLogin,
        leg: Leg<'_>,
        broker: &Arc<SshPrompts>,
        secrets: &SharedSecretSource,
        forwarded: Option<mpsc::UnboundedSender<ForwardedTcpip>>,
        token: Option<&Zeroizing<String>>,
    ) -> Result<(SshHandle, String)> {
        let (jump_host, handshake) = match leg {
            Leg::Host { handshake } => (None, handshake),
            Leg::Jump { name, handshake } => (Some(name), handshake),
        };
        let fingerprint = Arc::new(Mutex::new(String::new()));
        let handler = SshClientHandler {
            host: login.host.clone(),
            port: login.port,
            jump_host: jump_host.map(str::to_string),
            known_hosts_path: self.known_hosts_path.clone(),
            known_hosts_lock: self.known_hosts_lock.clone(),
            broker: broker.clone(),
            fingerprint: fingerprint.clone(),
            forwarded,
            host_key: None,
            negotiated: false,
        };
        let connect = async {
            client::connect_stream(ssh_config(login.legacy_algorithms), tunnel, handler)
                .await
                .wrap_err(ConnectError::Handshake)
        };
        let mut handle = step_within(broker, handshake, connect).await?;
        let prompts = Asker {
            prompts: broker,
            jump_host,
        };
        let mut shutdown = broker.shutdown_receiver();
        tokio::select! {
            result = authenticate(&mut handle, login, secrets, self, prompts, token) => result?,
            _ = shutdown.changed() => bail!(ConnectError::Cancelled),
        }
        let fingerprint = lock(&fingerprint).clone();
        Ok((handle, fingerprint))
    }

    /// A stream to `target` through `hops`, each logged in to over the one
    /// before. A failure says which jump host it was at.
    async fn through_jumps(
        &self,
        hops: &[JumpLogin],
        target: (&str, u16),
        broker: &Arc<SshPrompts>,
        secrets: &SharedSecretSource,
    ) -> Result<Tunnel> {
        // Nothing is connected while the way is known to be broken.
        let hosts = hops
            .iter()
            .enumerate()
            .map(|(ix, hop)| match hop {
                JumpLogin::Host { name, login } => Ok((name.as_str(), &**login)),
                JumpLogin::Deleted => Err(anyhow!(RouteFailure::JumpDeleted { number: ix + 1 })),
            })
            .collect::<Result<Vec<_>>>()?;
        let mut tunnel = None;
        for (ix, (name, hop)) in hosts.iter().enumerate() {
            let (next_host, next_port) = hosts
                .get(ix + 1)
                .map_or(target, |(_, next)| (next.host.as_str(), next.port));
            let reached = self
                .jump(
                    tunnel.take(),
                    name,
                    hop,
                    (next_host, next_port),
                    broker,
                    secrets,
                )
                .await
                .map_err(|error| {
                    // It names the jump host already. The first one's own
                    // proxy or proxy command fails as a `RouteFailure` too,
                    // which does not.
                    if let Some(RouteFailure::JumpForward { .. }) =
                        find_cause::<RouteFailure>(&error)
                    {
                        return error;
                    }
                    wrap(
                        RouteFailure::Jump {
                            name: name.to_string(),
                        },
                        error,
                    )
                })?;
            tunnel = Some(reached);
        }
        tunnel.ok_or_else(|| anyhow!(ConnectError::NoJumpHosts))
    }

    /// Log in to the jump host `hop`, over `tunnel` or else directly, and
    /// open a channel through it to `next`.
    ///
    /// The jump host's connection lives as long as that channel does: its
    /// handle goes here, and the channel's stream keeps the connection's
    /// task running until the connection over it ends.
    async fn jump(
        &self,
        tunnel: Option<Tunnel>,
        name: &str,
        hop: &HostLogin,
        next: (&str, u16),
        broker: &Arc<SshPrompts>,
        secrets: &SharedSecretSource,
    ) -> Result<Tunnel> {
        let leg = Leg::Jump {
            name,
            handshake: CONNECT_TIMEOUT,
        };
        let (handle, _) = match tunnel {
            Some(tunnel) => self.log_in(tunnel, hop, leg, broker, secrets, None).await?,
            None => match &hop.route {
                LoginRoute::Proxy(proxy) => {
                    let target = (hop.host.as_str(), hop.port);
                    let tunnel: Tunnel = Box::new(
                        proxied(broker, Some(name), proxy, target, secrets, self.nat64).await?,
                    );
                    self.log_in(tunnel, hop, leg, broker, secrets, None).await?
                }
                LoginRoute::ProxyCommand(proxy) => {
                    self.through_proxy_command(proxy, hop, Some(name), broker, secrets, None)
                        .await?
                }
                LoginRoute::Direct | LoginRoute::Jump(_) => {
                    let socket = direct(broker, Some(name), &hop.host, hop.port, self.nat64);
                    let tunnel: Tunnel = Box::new(socket.await?);
                    self.log_in(tunnel, hop, leg, broker, secrets, None).await?
                }
                // The hop is entered through its bastion; whether a channel
                // onward is allowed there is the bastion's say. Boxed: the
                // way it opens goes by `open_route`, which comes back here.
                LoginRoute::JumpServer(JumpServerAccess::Bastion(jump)) => {
                    Box::pin(self.through_jumpserver(jump, hop, broker, secrets, None, None))
                        .await?
                }
                LoginRoute::JumpServer(JumpServerAccess::SourceGone) => {
                    bail!(RouteFailure::JumpServerSourceGone)
                }
            },
        };
        let (next_host, next_port) = next;
        broker.log(
            Some(name),
            LogEvent::OpeningThroughJumpHost {
                host: next_host.to_string(),
                port: next_port,
            },
        );
        let open = async {
            handle
                .channel_open_direct_tcpip(next_host, u32::from(next_port), "127.0.0.1", 0)
                .await
                .map_err(|error| {
                    let problem = match &error {
                        russh::Error::ChannelOpenFailure(
                            russh::ChannelOpenFailure::ConnectFailed,
                        ) => ForwardProblem::ConnectFailed,
                        russh::Error::ChannelOpenFailure(
                            russh::ChannelOpenFailure::AdministrativelyProhibited,
                        ) => ForwardProblem::Prohibited,
                        _ => ForwardProblem::ChannelFailed,
                    };
                    let failure = forward_failure(name, next, problem);
                    // Refused like a direct connection would be, so it is
                    // retried like one.
                    let error = if problem == ForwardProblem::ConnectFailed {
                        anyhow::Error::from(std::io::Error::new(
                            std::io::ErrorKind::ConnectionRefused,
                            failure.clone(),
                        ))
                    } else {
                        anyhow::Error::from(error)
                    };
                    wrap(failure, error)
                })
        };
        // Given up on while the jump host still tries to connect (a
        // firewall that drops what is sent its way): the jump host itself
        // answered, so say where it could not get to.
        let channel = step(broker, open).await.map_err(|error| {
            if !matches!(
                error.downcast_ref::<russh::Error>(),
                Some(russh::Error::ConnectionTimeout)
            ) {
                return error;
            }
            wrap(forward_failure(name, next, ForwardProblem::TimedOut), error)
        })?;
        Ok(Box::new(channel.into_stream()))
    }
}

/// That the jump host `name` could not open the way on to `next`.
fn forward_failure(name: &str, (host, port): (&str, u16), problem: ForwardProblem) -> RouteFailure {
    RouteFailure::JumpForward {
        name: name.to_string(),
        host: host.to_string(),
        port,
        problem,
    }
}

/// What carries a connection to the host: a socket, or a channel through a
/// jump host.
pub type Tunnel = Box<dyn ChannelStream>;

/// Which login of a connection [`SshConnector::log_in`] makes: the host's
/// own, whose handshake is given up after `handshake`, or the jump host
/// `name`'s, which its questions name.
enum Leg<'a> {
    Host { handshake: Duration },
    Jump { name: &'a str, handshake: Duration },
}

/// The smallest group a group exchange accepts, as OpenSSH's: russh asks
/// for 3072 bits, which Apache SSHD on an older Java cannot give (its
/// largest is 2048) and so ends the connection.
const MIN_DH_GROUP_BITS: usize = 2048;

/// Connects wherever OpenSSH with its default settings does, and with
/// `legacy` where it does told to offer the old algorithms too
/// ([`super::algorithms`]).
fn ssh_config(legacy: bool) -> Arc<client::Config> {
    let defaults = client::GexParams::default();
    Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        keepalive_max: KEEPALIVE_MAX,
        nodelay: true,
        preferred: super::algorithms::preferred(legacy),
        gex: client::GexParams::new(
            MIN_DH_GROUP_BITS,
            defaults.preferred_group_size(),
            defaults.max_group_size(),
        )
        .expect("2048 bits is the smallest group russh allows"),
        ..Default::default()
    })
}

/// One step on the way to a host: given up after `CONNECT_TIMEOUT`, not
/// counting time a person spends answering, or when the connection is
/// cancelled.
async fn step<T>(broker: &SshPrompts, future: impl Future<Output = Result<T>>) -> Result<T> {
    step_within(broker, CONNECT_TIMEOUT, future).await
}

/// [`step`], given up after `timeout`.
async fn step_within<T>(
    broker: &SshPrompts,
    timeout: Duration,
    future: impl Future<Output = Result<T>>,
) -> Result<T> {
    let mut shutdown = broker.shutdown_receiver();
    tokio::select! {
        result = timeout_excluding_prompts(future, broker.prompt_activity_receiver(), timeout) => result?,
        _ = shutdown.changed() => bail!(ConnectError::Cancelled),
    }
}

/// A socket to `host:port`, failing the way russh's own connect does: a
/// name that does not resolve then counts as the network failing.
async fn tcp(host: &str, port: u16, nat64: bool) -> Result<TcpStream> {
    let socket = connect_socket(host, port, nat64)
        .await
        .map_err(russh::Error::IO)
        .wrap_err(ConnectError::Unreachable {
            host: host.to_string(),
            port,
        })?;
    tune(&socket);
    Ok(socket)
}

/// A socket to `host:port`, as [`step`] gives it up, logged at `jump_host`
/// (the host itself when `None`).
async fn direct(
    broker: &SshPrompts,
    jump_host: Option<&str>,
    host: &str,
    port: u16,
    nat64: bool,
) -> Result<TcpStream> {
    broker.log(
        jump_host,
        LogEvent::Connecting {
            host: host.to_string(),
            port,
        },
    );
    let socket = step(broker, tcp(host, port, nat64)).await?;
    broker.log(
        jump_host,
        LogEvent::Connected {
            address: socket.peer_addr().ok().map(|address| address.to_string()),
        },
    );
    Ok(socket)
}

/// A socket to `target` through `proxy`, as [`step`] gives it up, logged
/// at `jump_host` (the host itself when `None`).
async fn proxied(
    broker: &SshPrompts,
    jump_host: Option<&str>,
    proxy: &ProxyLogin,
    target: (&str, u16),
    secrets: &SharedSecretSource,
    nat64: bool,
) -> Result<TcpStream> {
    broker.log(
        jump_host,
        LogEvent::ConnectingThroughProxy {
            kind: proxy.kind,
            proxy_host: proxy.host.clone(),
            proxy_port: proxy.port,
            host: target.0.to_string(),
            port: target.1,
        },
    );
    let socket = step(broker, through_proxy(proxy, target, secrets, nat64)).await?;
    broker.log(jump_host, LogEvent::Connected { address: None });
    Ok(socket)
}

/// Set up a socket an SSH connection runs on, directly or through a proxy.
fn tune(socket: &TcpStream) {
    // As russh's own connect does: the terminal's keystrokes go out at once.
    let _ = socket.set_nodelay(true);
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket as _;
        use windows_sys::Win32::Networking::WinSock::{IPPROTO_TCP, TCP_MAXRT, setsockopt};
        let seconds = RESEND_TIMEOUT_SECONDS;
        // SAFETY: the socket is open for the call, and the option is a
        // DWORD, passed with its size. A failure leaves Windows' default.
        unsafe {
            setsockopt(
                socket.as_raw_socket() as usize,
                IPPROTO_TCP,
                TCP_MAXRT,
                (&raw const seconds).cast(),
                size_of::<u32>() as i32,
            );
        }
    }
}

/// A socket to `host:port`, which `nat64` resolves an IPv4 address for:
/// see [`SshConnector::with_nat64`].
async fn connect_socket(host: &str, port: u16, nat64: bool) -> std::io::Result<TcpStream> {
    #[cfg(target_vendor = "apple")]
    if nat64 && let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let addresses = super::nat64::addresses(ip, port).await;
        return TcpStream::connect(&addresses[..]).await;
    }
    #[cfg(not(target_vendor = "apple"))]
    let _ = nat64;
    TcpStream::connect((host, port)).await
}

/// A stream to `target` through `proxy`.
async fn through_proxy(
    proxy: &ProxyLogin,
    (host, port): (&str, u16),
    secrets: &SharedSecretSource,
    nat64: bool,
) -> Result<TcpStream> {
    let mut socket = connect_socket(&proxy.host, proxy.port, nat64)
        .await
        .map_err(|error| {
            wrap(
                RouteFailure::ProxyUnreachable {
                    host: proxy.host.clone(),
                    port: proxy.port,
                },
                russh::Error::IO(error),
            )
        })?;
    tune(&socket);
    let password = match proxy.password() {
        Some(secret) => read_secret(secrets, &secret).await,
        None => None,
    };
    let auth = proxy.user.as_deref().map(|user| ProxyAuth {
        user,
        password: password.as_deref().map_or("", String::as_str),
    });
    handshake(&mut socket, proxy.kind, host, port, auth)
        .await
        .wrap_err(RouteFailure::Proxy)?;
    Ok(socket)
}

/// The questions of one host on the way. A jump host's say which one: the
/// host the user opened is a different one.
#[derive(Clone, Copy)]
struct Asker<'a> {
    prompts: &'a SshPrompts,
    jump_host: Option<&'a str>,
}

impl Asker<'_> {
    /// Tell the log `event`, at this host.
    fn log(&self, event: LogEvent) {
        self.prompts.log(self.jump_host, event);
    }

    async fn ask_credential(
        &self,
        need: MissingCredential,
        kind: ConnectionPromptKind,
    ) -> Result<ConnectionPromptReply> {
        self.prompts
            .ask_credential(need, kind.at_jump_host(self.jump_host))
            .await
    }
}
impl SshConnectionConfig {
    pub fn endpoint(&self) -> String {
        self.login.endpoint()
    }
}

pub struct SshPrompts {
    pending: Mutex<HashMap<u64, oneshot::Sender<ConnectionPromptReply>>>,
    events: Arc<dyn Fn(ConnectionPrompt) -> bool + Send + Sync>,
    shutdown: watch::Receiver<bool>,
    prompt_activity: watch::Sender<bool>,
    /// Whether a password, passphrase or keyboard-interactive answer may be
    /// asked of the user. When not, such a need fails the connection with a
    /// [`MissingCredential`] instead.
    interactive: bool,
    /// Where what happens on the way is told, if anyone listens.
    log: Option<LogSink>,
}

impl SshPrompts {
    pub fn new(
        events: Arc<dyn Fn(ConnectionPrompt) -> bool + Send + Sync>,
        shutdown: watch::Receiver<bool>,
    ) -> Self {
        let (prompt_activity, _) = watch::channel(false);
        Self {
            pending: Mutex::new(HashMap::new()),
            events,
            shutdown,
            prompt_activity,
            interactive: true,
            log: None,
        }
    }

    /// Tell `sink` what happens on the way: the server's banner, the steps
    /// of the login (see [`LogEntry`]).
    pub fn logging(mut self, sink: LogSink) -> Self {
        self.log = Some(sink);
        self
    }

    /// Tell the log `event`, which happened at `jump_host` or, `None`, at
    /// the host itself.
    pub(crate) fn log(&self, jump_host: Option<&str>, event: LogEvent) {
        if let Some(sink) = &self.log {
            sink(LogEntry {
                at: SystemTime::now(),
                jump_host: jump_host.map(str::to_string),
                event,
            });
        }
    }

    /// Fail on a credential need instead of asking; see [`MissingCredential`].
    pub fn non_interactive(mut self) -> Self {
        self.interactive = false;
        self
    }

    pub fn shutdown_receiver(&self) -> watch::Receiver<bool> {
        self.shutdown.clone()
    }

    pub fn prompt_activity_receiver(&self) -> watch::Receiver<bool> {
        self.prompt_activity.subscribe()
    }

    async fn ask(&self, kind: ConnectionPromptKind) -> Result<ConnectionPromptReply> {
        let request_id = NEXT_PROMPT_ID.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        lock(&self.pending).insert(request_id, sender);
        let _ = self.prompt_activity.send(true);
        let result = async {
            if !(self.events)(ConnectionPrompt::new(request_id, kind)) {
                bail!(ConnectError::ViewClosed);
            }
            let mut shutdown = self.shutdown.clone();
            tokio::select! {
                reply = receiver => reply.map_err(|_| anyhow!(ConnectError::PromptCancelled)),
                _ = shutdown.changed() => bail!(ConnectError::Cancelled),
            }
        }
        .await;
        lock(&self.pending).remove(&request_id);
        let _ = self.prompt_activity.send(false);
        result
    }

    /// Ask for a credential, or fail with `need` when nobody may be asked.
    async fn ask_credential(
        &self,
        need: MissingCredential,
        kind: ConnectionPromptKind,
    ) -> Result<ConnectionPromptReply> {
        if !self.interactive {
            return Err(need.into());
        }
        self.ask(kind).await
    }

    /// Wait `duration` without it counting toward the connection's
    /// timeouts, as the time a person takes to answer does not: the server
    /// is not slow, the login waits for the next one-time code.
    async fn wait_untimed(&self, duration: Duration) -> Result<()> {
        let _ = self.prompt_activity.send(true);
        let mut shutdown = self.shutdown.clone();
        let result = tokio::select! {
            _ = tokio::time::sleep(duration) => Ok(()),
            _ = shutdown.changed() => Err(anyhow!(ConnectError::Cancelled)),
        };
        let _ = self.prompt_activity.send(false);
        result
    }

    pub fn respond(&self, request_id: u64, reply: ConnectionPromptReply) {
        if let Some(sender) = lock(&self.pending).remove(&request_id) {
            let _ = sender.send(reply);
        }
    }

    pub fn cancel_all(&self) {
        lock(&self.pending).clear();
    }
}

/// Apply the network handshake timeout without counting time spent waiting
/// for an explicit answer from the user to a host-trust prompt.
pub async fn timeout_excluding_prompts<F>(
    future: F,
    mut prompt_activity: watch::Receiver<bool>,
    timeout: Duration,
) -> Result<F::Output>
where
    F: Future,
{
    tokio::pin!(future);
    let mut remaining = timeout;
    loop {
        if *prompt_activity.borrow() {
            tokio::select! {
                result = &mut future => return Ok(result),
                changed = prompt_activity.changed() => {
                    if changed.is_err() {
                        bail!(ConnectError::Cancelled);
                    }
                }
            }
            continue;
        }

        let started = tokio::time::Instant::now();
        tokio::select! {
            result = &mut future => return Ok(result),
            _ = tokio::time::sleep(remaining) => return Err(russh::Error::ConnectionTimeout.into()),
            changed = prompt_activity.changed() => {
                if changed.is_err() {
                    bail!(ConnectError::Cancelled);
                }
                remaining = remaining.saturating_sub(started.elapsed());
                if remaining.is_zero() && !*prompt_activity.borrow() {
                    return Err(russh::Error::ConnectionTimeout.into());
                }
            }
        }
    }
}

pub type SshHandle = client::Handle<SshClientHandler>;

/// The lock of the trust file at `path`, the same for every connector of
/// it in the process: two connections that both save a key must not lose
/// one, whoever made their connectors.
fn known_hosts_lock(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: Mutex<Option<HashMap<PathBuf, Arc<Mutex<()>>>>> = Mutex::new(None);
    lock(&LOCKS)
        .get_or_insert_with(HashMap::new)
        .entry(path.to_path_buf())
        .or_default()
        .clone()
}

/// Lock a mutex that a panicking thread may have poisoned; the data it guards
/// here stays usable either way.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// A connection the server opened back to this client for a remote forward
/// (`ssh -R`): someone connected to the port the server listens on for us.
#[non_exhaustive]
pub struct ForwardedTcpip {
    pub channel: russh::Channel<client::Msg>,
    /// Accepts or refuses the channel. Dropping it refuses.
    pub reply: client::ChannelOpenHandle,
    /// The address and port on the server that was connected to.
    pub connected_address: String,
    pub connected_port: u32,
    pub originator_address: String,
    pub originator_port: u32,
}

pub struct SshClientHandler {
    host: String,
    port: u16,
    /// The jump host's name, when this connection is to one.
    jump_host: Option<String>,
    known_hosts_path: PathBuf,
    known_hosts_lock: Arc<Mutex<()>>,
    broker: Arc<SshPrompts>,
    fingerprint: Arc<Mutex<String>>,
    /// Where channels for a remote forward go. Only a forwarding connection
    /// has one; every other connection refuses such channels.
    forwarded: Option<mpsc::UnboundedSender<ForwardedTcpip>>,
    /// The server's key and how it compares, for the log once the key
    /// exchange is done: after the server's version and the algorithms, as
    /// `ssh -v` tells them. `None` once told, so a rekey tells nothing.
    host_key: Option<LogEvent>,
    /// The first key exchange is done and told.
    negotiated: bool,
}

/// The server's `key` for the log, `trust` as it compares.
fn host_key_seen(key: &PublicKey, trust: HostKeyTrust) -> Option<LogEvent> {
    Some(LogEvent::HostKey {
        algorithm: key.algorithm().to_string(),
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        trust,
    })
}

impl client::Handler for SshClientHandler {
    type Error = anyhow::Error;

    /// Shown where the connection is (issue #212): a notice, or the link
    /// the login waits on, as Tailscale's check sends it.
    async fn auth_banner(
        &mut self,
        banner: &str,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let banner = safe_banner(banner);
        if !banner.is_empty() {
            self.broker
                .log(self.jump_host.as_deref(), LogEvent::Banner(banner));
        }
        Ok(())
    }

    async fn check_server_key(
        &mut self,
        server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let key = server_public_key.public_key();
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        *lock(&self.fingerprint) = fingerprint.clone();
        let algorithm = key.algorithm().to_string();
        let known = {
            let _guard = lock(&self.known_hosts_lock);
            read_known_keys(&self.host, self.port, &self.known_hosts_path)?
        };
        if known.iter().any(|(_, saved)| saved == &key) {
            self.host_key = host_key_seen(&key, HostKeyTrust::Known);
            return Ok(true);
        }
        // A key never seen, or one other than the saved: a reinstalled
        // server, or someone posing as it. The user decides, and saying yes
        // to a changed key replaces the saved ones.
        let question = if known.is_empty() {
            ConnectionPromptKind::unknown_host(&self.host, self.port, algorithm, fingerprint)
        } else {
            let old = known
                .iter()
                .map(|(_, saved)| saved.fingerprint(HashAlg::Sha256).to_string())
                .collect();
            ConnectionPromptKind::host_key_changed(
                &self.host,
                self.port,
                algorithm,
                old,
                fingerprint,
            )
        };
        let reply = self
            .broker
            .ask(question.at_jump_host(self.jump_host.as_deref()))
            .await?;
        if !matches!(reply, ConnectionPromptReply::TrustAndSave) {
            return Ok(false);
        }
        let _guard = lock(&self.known_hosts_lock);
        let now = read_known_keys(&self.host, self.port, &self.known_hosts_path)?;
        if now.iter().any(|(_, saved)| saved == &key) {
            self.host_key = host_key_seen(&key, HostKeyTrust::Trusted);
            return Ok(true);
        }
        // The answer was about the keys saved then; another connection
        // may have saved one since.
        if !now
            .iter()
            .map(|(_, saved)| saved)
            .eq(known.iter().map(|(_, saved)| saved))
        {
            bail!(KnownHostsError::ChangedWhileSaving);
        }
        let write_failed = || {
            anyhow!(KnownHostsError::WriteFailed {
                path: self.known_hosts_path.clone(),
            })
        };
        if !known.is_empty() {
            forget_known_host(&self.host, self.port, &self.known_hosts_path)
                .map_err(|_| write_failed())?;
        }
        learn_known_hosts_path(&self.host, self.port, &key, &self.known_hosts_path)
            .map_err(|_| write_failed())?;
        let trust = if known.is_empty() {
            HostKeyTrust::Trusted
        } else {
            HostKeyTrust::Replaced
        };
        self.host_key = host_key_seen(&key, trust);
        Ok(true)
    }

    /// The first exchange tells the log what was agreed on; a rekey,
    /// nothing.
    async fn kex_done(
        &mut self,
        _: Option<&[u8]>,
        names: &russh::Names,
        session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        if std::mem::replace(&mut self.negotiated, true) {
            return Ok(());
        }
        let at = self.jump_host.as_deref();
        let version = String::from_utf8_lossy(session.remote_sshid());
        self.broker
            .log(at, LogEvent::ServerVersion(safe_banner(&version)));
        let cipher = names.cipher.as_ref().to_string();
        // These authenticate themselves: the MAC agreed on goes unused.
        let aead = cipher.contains("gcm") || cipher.contains("poly1305");
        self.broker.log(
            at,
            LogEvent::Algorithms {
                kex: names.kex.as_ref().to_string(),
                host_key: names.key.to_string(),
                cipher,
                mac: (!aead).then(|| names.client_mac.as_ref().to_string()),
            },
        );
        if let Some(host_key) = self.host_key.take() {
            self.broker.log(at, host_key);
        }
        Ok(())
    }

    /// The server only opens these after a `tcpip-forward` request, which
    /// nothing but a forwarding connection sends. One that arrives anyway is
    /// refused rather than accepted and left dangling.
    #[allow(clippy::too_many_arguments)]
    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        connected_address: &str,
        connected_port: u32,
        originator_address: &str,
        originator_port: u32,
        reply: client::ChannelOpenHandle,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        match &self.forwarded {
            // The forward decides: it accepts once it has reached its target.
            // Should it be gone already, the undelivered `reply` is dropped
            // with the message, which refuses the channel.
            Some(forwarded) => {
                let _ = forwarded.send(ForwardedTcpip {
                    channel,
                    reply,
                    connected_address: connected_address.to_string(),
                    connected_port,
                    originator_address: originator_address.to_string(),
                    originator_port,
                });
            }
            None => {
                reply
                    .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                    .await
            }
        }
        Ok(())
    }
}

/// Whether an error means the network or the connection failed, as opposed
/// to the server refusing a login or the user declining a host key. Only the
/// first kind is worth retrying without anyone looking.
pub fn is_network_error(error: &anyhow::Error) -> bool {
    use std::io::ErrorKind;
    error.chain().any(|cause| {
        // A bare I/O error may also be a file that could not be read (the
        // trust file, a private key), so only the socket's kinds count.
        cause.downcast_ref::<std::io::Error>().is_some_and(|error| {
            matches!(
                error.kind(),
                ErrorKind::NotConnected
                    | ErrorKind::ConnectionRefused
                    | ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::TimedOut
                    | ErrorKind::UnexpectedEof
                    | ErrorKind::BrokenPipe
                    | ErrorKind::HostUnreachable
                    | ErrorKind::NetworkUnreachable
                    | ErrorKind::NetworkDown
            )
        }) || matches!(
            cause.downcast_ref::<russh::Error>(),
            Some(
                // russh wraps the socket's error instead of chaining it, and
                // a name that no longer resolves arrives the same way.
                russh::Error::IO(_)
                    | russh::Error::Disconnect
                    | russh::Error::HUP
                    | russh::Error::ConnectionTimeout
                    | russh::Error::KeepaliveTimeout
                    | russh::Error::InactivityTimeout
                    | russh::Error::SendError
            )
        )
    })
}

/// Drop every key saved for `host` at `port`, as `ssh-keygen -R` does: a
/// reinstalled server has new keys of every kind. A line naming it with a
/// hashed host name, which only a hand could have written there, stays.
fn forget_known_host(host: &str, port: u16, path: &Path) -> std::io::Result<()> {
    let name = if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    };
    let contents = std::fs::read_to_string(path)?;
    let kept: String = contents
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.starts_with('#')
                || !line
                    .split_whitespace()
                    .next()
                    .is_some_and(|hosts| hosts.split(',').any(|entry| entry == name))
        })
        .map(|line| format!("{line}\n"))
        .collect();
    // In one step, so a crash halfway cannot lose the other hosts' keys.
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, kept)?;
    std::fs::rename(&temporary, path)
}

fn read_known_keys(host: &str, port: u16, path: &Path) -> Result<Vec<(usize, PublicKey)>> {
    if path.exists() {
        let contents =
            std::fs::read_to_string(path).wrap_err_with(|| KnownHostsError::ReadFailed {
                path: path.to_path_buf(),
            })?;
        for line in contents.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split_whitespace();
            let valid = fields.next().is_some()
                && fields.next().is_some()
                && fields
                    .next()
                    .is_some_and(|encoded| parse_public_key_base64(encoded).is_ok());
            if !valid {
                bail!(KnownHostsError::Corrupt {
                    path: path.to_path_buf(),
                });
            }
        }
    }
    known_host_keys_path(host, port, path).map_err(|_| {
        anyhow!(KnownHostsError::Unreadable {
            path: path.to_path_buf(),
        })
    })
}

/// The user agent the JumpServer API is called with.
const JUMPSERVER_USER_AGENT: &str = "ShellRS";

/// Mint a connection token at `jump`'s bastion, to log in with at its
/// terminal port, authenticating the API with the source's saved secret.
/// The keychain read goes through [`read_secret`], and the HTTP client is
/// async: nothing here blocks a worker.
async fn mint_jumpserver_token(
    jump: &JumpServerLogin,
    secrets: &SharedSecretSource,
    with_sftp_home: bool,
) -> Result<(shellrs_jumpserver::ConnectionToken, Option<String>)> {
    let saved = read_secret(secrets, &jump.secret).await.ok_or_else(|| {
        anyhow!(RouteFailure::JumpServer {
            problem: JumpServerProblem::NoSecret,
        })
    })?;
    let mut client =
        shellrs_jumpserver::JumpServerClient::new(&jump.base_url, JUMPSERVER_USER_AGENT).map_err(
            |error| {
                anyhow!(RouteFailure::JumpServer {
                    problem: JumpServerProblem::of(error),
                })
            },
        )?;
    client.set_org(jump.org.clone());
    client.set_auth(match &jump.auth {
        JumpServerAuth::Password { username } => shellrs_jumpserver::Auth::Password {
            username: username.clone(),
            password: Zeroizing::new(saved.as_str().to_owned()),
        },
        JumpServerAuth::AccessKey { id } => shellrs_jumpserver::Auth::AccessKey {
            id: id.clone(),
            secret: Zeroizing::new(saved.as_str().to_owned()),
        },
    });
    let protocol = match jump.sftp {
        true => shellrs_jumpserver::ProtocolKind::Sftp,
        false => shellrs_jumpserver::ProtocolKind::Ssh,
    };
    let problem = |error| {
        anyhow!(RouteFailure::JumpServer {
            problem: JumpServerProblem::of(error),
        })
    };
    let mut sftp_home = None;
    let token = match client
        .create_connection_token(&jump.asset, &jump.account, protocol)
        .await
    {
        Ok(token) => token,
        Err(error @ shellrs_jumpserver::Error::AccountInvalid { .. }) => {
            // Bastions name an account differently in a connection token
            // (its username on 3, its id on 5), and a host saved before
            // this client knew that may hold the other name. The asset's
            // detail names both: one retry with the alias the server
            // itself uses.
            let detail = client.asset_detail(&jump.asset).await.ok();
            let alias = detail
                .as_ref()
                .and_then(|detail| {
                    detail
                        .accounts
                        .iter()
                        .find(|account| {
                            account.id == jump.account
                                || account.alias == jump.account
                                || account.username == jump.account
                        })
                        .map(|account| account.token_name().to_string())
                })
                .filter(|alias| alias != &jump.account);
            match alias {
                Some(alias) => {
                    if with_sftp_home && jump.sftp {
                        sftp_home = detail.as_ref().and_then(|detail| detail.sftp_home());
                    }
                    client
                        .create_connection_token(&jump.asset, &alias, protocol)
                        .await
                        .map_err(problem)?
                }
                None => return Err(problem(error)),
            }
        }
        Err(error) => return Err(problem(error)),
    };
    // koko chroots an SFTP session to the platform's sftp_home; the asset
    // detail names it. A failure to read it leaves the root unknown rather
    // than failing the connection.
    if with_sftp_home && jump.sftp && sftp_home.is_none() {
        sftp_home = client
            .asset_detail(&jump.asset)
            .await
            .ok()
            .and_then(|detail| detail.sftp_home());
    }
    Ok((token, sftp_home))
}

/// Log in as `login`. A password the user typed is told to `secrets` once
/// the login is in, for the next connection to take unasked
/// ([`crate::SecretSource::accepted`]).
async fn authenticate(
    handle: &mut SshHandle,
    login: &HostLogin,
    secrets: &SharedSecretSource,
    connector: &SshConnector,
    broker: Asker<'_>,
    token: Option<&Zeroizing<String>>,
) -> Result<()> {
    let mut typed = None;
    authenticate_steps(handle, login, secrets, connector, broker, token, &mut typed).await?;
    broker.log(LogEvent::LoggedIn);
    if let Some(password) = typed {
        secrets.accepted(&login.password, &password);
    }
    Ok(())
}

/// Log in with a JumpServer connection token. The bastion's terminal port
/// (koko) offers no `none` method, on v3.10 as on v5: a token is a password
/// login, the user name `JMS-<id>` and the value the password. One attempt,
/// and nobody is asked anything: a token not taken has expired or is no
/// longer allowed, and no answer would change that.
async fn token_login(handle: &mut SshHandle, user: &str, value: &str) -> Result<()> {
    let taken = handle
        .authenticate_password(user, value.to_string())
        .await
        .map_err(|_| anyhow!(AuthError::TokenRejected))?
        .success();
    if taken {
        return Ok(());
    }
    bail!(AuthError::TokenRejected)
}

/// [`authenticate`], `typed` set to the password the user typed that the
/// server took, if any. A connection token's value, when there is one, is
/// the whole login: see [`token_login`].
async fn authenticate_steps(
    handle: &mut SshHandle,
    login: &HostLogin,
    secrets: &SharedSecretSource,
    connector: &SshConnector,
    broker: Asker<'_>,
    token: Option<&Zeroizing<String>>,
    typed: &mut Option<Zeroizing<String>>,
) -> Result<()> {
    let user = login.user.as_str();
    let method = login.method;
    if let Some(value) = token {
        return token_login(handle, user, value).await;
    }
    let first = handle
        .authenticate_none(user)
        .await
        .map_err(|_| anyhow!(AuthError::MethodsUnknown))?;
    if first.success() {
        return Ok(());
    }
    if method == LoginMethod::None {
        // A connection token that named no value is tried by the server's
        // own `none` method alone: if the server wants anything else, the
        // token no longer opens what it was minted for.
        bail!(AuthError::TokenRejected);
    }
    let mut methods = remaining_methods(first);
    broker.log(LogEvent::AuthMethods {
        user: user.to_string(),
        methods: method_names(&methods),
    });
    let mut partial = false;

    // A login without a password tries the agent quietly and moves on; a
    // login that is only the agent says what went wrong with it.
    if matches!(method, LoginMethod::NoPassword | LoginMethod::Agent) {
        if methods.contains(&MethodKind::PublicKey) {
            match try_agent(handle, user, &connector.agent, broker).await? {
                Ok(result) => {
                    if result.success() {
                        return Ok(());
                    }
                    partial = is_partial(&result);
                    methods = remaining_methods(result);
                }
                Err(problem) if method == LoginMethod::Agent => bail!(problem),
                Err(_) => {}
            }
            if method == LoginMethod::Agent && !partial {
                bail!(AuthError::AgentRejected);
            }
        } else if method == LoginMethod::Agent {
            bail!(AuthError::AgentNoPublicKey);
        }
    }

    if matches!(method, LoginMethod::NoPassword | LoginMethod::Key)
        && methods.contains(&MethodKind::PublicKey)
    {
        let paths = key_paths(login, connector.key_dir.as_deref())?;
        for path in paths {
            let Some(key) = load_private_key(&path, secrets, broker).await? else {
                continue;
            };
            let hash = handle
                .best_supported_rsa_hash()
                .await
                .map_err(|_| anyhow!(AuthError::RsaHash))?
                .flatten();
            broker.log(LogEvent::Trying(AuthAttempt::KeyFile {
                path: path.clone(),
            }));
            let result = handle
                .authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
                .await
                .map_err(|_| anyhow!(AuthError::KeyFailed))?;
            if result.success() {
                return Ok(());
            }
            tell_answer(broker, &result);
            partial = is_partial(&result);
            methods = remaining_methods(result);
            if partial {
                break;
            }
        }
        if method == LoginMethod::Key && !partial {
            bail!(AuthError::KeyRejected);
        }
    }

    // Nothing typed is all a login without a password has. A server that
    // wants more is told no here, not answered with a question; a code it
    // asks for after a key is still asked, below. A host that fills in its
    // one-time codes goes on to answer those, and nothing else.
    let codes_only = method == LoginMethod::NoPassword
        && !partial
        && login.totp.is_some()
        && methods.contains(&MethodKind::KeyboardInteractive);
    if method == LoginMethod::NoPassword && !partial && !codes_only {
        if methods.contains(&MethodKind::Password)
            || methods.contains(&MethodKind::KeyboardInteractive)
        {
            return Err(PasswordWanted.into());
        }
        bail!(AuthError::NoKeyAccepted);
    }

    let wants_password = method == LoginMethod::Password || partial;
    // The saved password goes to the server once by each method that
    // asks for it.
    let mut saved_offered = false;
    let mut saved_rejected = false;
    let mut codes = login
        .totp
        .as_ref()
        .map(|totp| OneTimeCodes::new(totp, codes_only));

    // A server that takes a password both ways is asked by
    // keyboard-interactive first, as OpenSSH and PuTTY ask: some bastion
    // hosts (NSFOCUS OSMS, issue #4's) take the password only this way and
    // refuse it, the right one too, by the password method. The saved
    // password answers its one hidden question. With nobody to ask what
    // else it asks (the external CLI, a forward), the password method
    // still gets its turn, as it always had.
    let keyboard_first = method == LoginMethod::Password
        && !partial
        && methods.contains(&MethodKind::KeyboardInteractive)
        && methods.contains(&MethodKind::Password);
    if keyboard_first {
        let mut password = KeyboardPassword {
            saved: read_secret(secrets, &login.password).await,
            sent: None,
            rejected: false,
            typed: None,
        };
        for _ in 0..AUTH_RETRIES {
            let end = keyboard_interactive(
                handle,
                user,
                broker,
                secrets,
                Some(&mut password),
                codes.as_mut(),
            )
            .await;
            match end {
                Ok(KeyboardEnd::Success) => {
                    *typed = password.typed.take();
                    return Ok(());
                }
                Ok(KeyboardEnd::Failure {
                    methods: remaining,
                    partial: partway,
                }) => {
                    methods = remaining;
                    partial = partway;
                    if partial {
                        *typed = password.typed.take();
                    }
                    if partial || !methods.contains(&MethodKind::KeyboardInteractive) {
                        break;
                    }
                }
                Err(error) if find_cause::<MissingCredential>(&error).is_some() => break,
                Err(error) => return Err(error),
            }
        }
        saved_rejected = password.rejected;
    }

    if wants_password && methods.contains(&MethodKind::Password) {
        // Try what the host has saved before bothering anyone.
        if let Some(saved) = read_secret(secrets, &login.password).await {
            saved_offered = true;
            broker.log(LogEvent::Trying(AuthAttempt::Password { saved: true }));
            let result = handle
                .authenticate_password(user, saved.to_string())
                .await
                .map_err(|_| anyhow!(AuthError::PasswordFailed))?;
            if result.success() {
                return Ok(());
            }
            tell_answer(broker, &result);
            // The entry stays: the user typed it into the host dialog,
            // and deleting it behind their back would be baffling. This
            // connection just falls back to asking, and says why.
            saved_rejected = true;
            partial = is_partial(&result);
            methods = remaining_methods(result);
        }
        if !partial && methods.contains(&MethodKind::Password) {
            for _ in 0..AUTH_RETRIES {
                let answer = ask_one_secret(
                    broker,
                    MissingCredential::Password {
                        rejected: saved_rejected,
                    },
                    AuthenticationRequest::Password { saved_rejected },
                )
                .await?;
                let answer = Zeroizing::new(answer.into_inner());
                broker.log(LogEvent::Trying(AuthAttempt::Password { saved: false }));
                let result = handle
                    .authenticate_password(user, answer.to_string())
                    .await
                    .map_err(|_| anyhow!(AuthError::PasswordFailed))?;
                if result.success() {
                    *typed = Some(answer);
                    return Ok(());
                }
                tell_answer(broker, &result);
                partial = is_partial(&result);
                if partial {
                    *typed = Some(answer);
                }
                methods = remaining_methods(result);
                if partial || !methods.contains(&MethodKind::Password) {
                    break;
                }
            }
        }
    }
    // Unless asked first, above, and not partway since.
    if (wants_password || codes_only)
        && methods.contains(&MethodKind::KeyboardInteractive)
        && (!keyboard_first || partial)
    {
        // A password login whose server takes passwords only this way
        // (ESXi) is asked for it as a single hidden question. After a
        // password that got partway, the question is a second factor.
        let mut password = if method == LoginMethod::Password && !partial {
            Some(KeyboardPassword {
                saved: if saved_offered {
                    None
                } else {
                    read_secret(secrets, &login.password).await
                },
                sent: None,
                rejected: saved_rejected,
                typed: None,
            })
        } else {
            None
        };
        for _ in 0..AUTH_RETRIES {
            let end = keyboard_interactive(
                handle,
                user,
                broker,
                secrets,
                password.as_mut(),
                codes.as_mut(),
            )
            .await?;
            if end == KeyboardEnd::Success {
                if let Some(password) = password.as_mut().and_then(|password| password.typed.take())
                {
                    *typed = Some(password);
                }
                return Ok(());
            }
        }
    }
    bail!(AuthError::Failed)
}

/// How one keyboard-interactive exchange ended.
#[derive(Debug, PartialEq, Eq)]
enum KeyboardEnd {
    Success,
    /// Refused: what the server takes now, and whether what was answered
    /// got partway.
    Failure {
        methods: MethodSet,
        partial: bool,
    },
}

/// What a password login brings to keyboard-interactive authentication.
struct KeyboardPassword {
    /// The saved password, until it is sent.
    saved: Option<Zeroizing<String>>,
    /// The saved password once it is sent, to send again when the server
    /// may have refused the one-time code beside it rather than it.
    sent: Option<Zeroizing<String>>,
    /// The server refused the saved password.
    rejected: bool,
    /// What the user typed for the password in this exchange, for
    /// [`crate::SecretSource::accepted`] once the login is in. Not when the
    /// question reads as one for a one-time code: the password question is
    /// only the first lone hidden one, and a code kept would be sent as the
    /// password next time.
    typed: Option<Zeroizing<String>>,
}

/// The one-time codes of a host that fills them in ([`TotpLogin`]).
struct OneTimeCodes<'a> {
    login: &'a TotpLogin,
    /// A login without a password: the codes are all it answers.
    only: bool,
    /// The secret, once a question has asked for a code: `None` inside when
    /// none is saved or what is saved is not base32, and then the question
    /// is asked as any other.
    secret: Option<Option<Zeroizing<Vec<u8>>>>,
    /// The step of the code sent last.
    sent: Option<u64>,
    /// How many exchanges with a code in them the server has refused.
    refused: u32,
}

impl<'a> OneTimeCodes<'a> {
    fn new(login: &'a TotpLogin, only: bool) -> Self {
        Self {
            login,
            only,
            secret: None,
            sent: None,
            refused: 0,
        }
    }

    /// The code to send now. After a refusal it is a later one than the
    /// code refused, waited for if need be: a server may take each code
    /// once only (pam_google_authenticator's `DISALLOW_REUSE`), and another
    /// connection of the same host may have just sent it.
    async fn next(
        &mut self,
        secrets: &SharedSecretSource,
        broker: Asker<'_>,
    ) -> Result<Option<Zeroizing<String>>> {
        if self.secret.is_none() {
            let saved = read_secret(secrets, &self.login.secret).await;
            self.secret = Some(saved.and_then(|saved| totp::parse_secret(&saved).ok()));
        }
        let Some(Some(secret)) = &self.secret else {
            return Ok(None);
        };
        let mut step = totp::current_step();
        if self.refused > 0
            && let Some(sent) = self.sent
            && step <= sent
        {
            step = sent + 1;
            broker.prompts.wait_untimed(totp::until_step(step)).await?;
        }
        self.sent = Some(step);
        Ok(Some(totp::code(secret, step)))
    }
}

type Agent = russh::keys::agent::client::AgentClient<
    Box<dyn russh::keys::agent::client::AgentStream + Send + Unpin>,
>;

/// Offer the agent's keys one after another. The result is the server's
/// answer to the last key offered: a success, or the refusal that says what
/// the server will take next.
async fn try_agent(
    handle: &mut SshHandle,
    user: &str,
    location: &AgentLocation,
    broker: Asker<'_>,
) -> Result<Result<AuthResult, AgentProblem>> {
    let mut agent = match connect_agent(location).await {
        Ok(agent) => agent,
        Err(problem) => return Ok(Err(problem)),
    };
    let identities = match agent.request_identities().await {
        Ok(identities) if identities.is_empty() => return Ok(Err(AgentProblem::Empty)),
        Ok(identities) => identities,
        Err(error) => {
            return Ok(Err(AgentProblem::Unreachable(AgentUnreachable::Other(
                error.to_string(),
            ))));
        }
    };
    let hash = handle
        .best_supported_rsa_hash()
        .await
        .map_err(|_| anyhow!(AuthError::AgentHash))?
        .flatten();
    let mut last = None;
    for identity in identities {
        let key = identity.public_key().into_owned();
        let name = match identity.comment() {
            "" => key.fingerprint(HashAlg::Sha256).to_string(),
            comment => comment.to_string(),
        };
        broker.log(LogEvent::Trying(AuthAttempt::AgentKey { key: name }));
        match handle
            .authenticate_publickey_with(user, key, hash, &mut agent)
            .await
        {
            Ok(result) if result.success() => return Ok(Ok(result)),
            Ok(result) => {
                tell_answer(broker, &result);
                last = Some(result);
            }
            Err(_) => continue,
        }
    }
    Ok(last.ok_or(AgentProblem::Unsigned))
}

#[cfg(unix)]
async fn connect_agent(location: &AgentLocation) -> Result<Agent, AgentProblem> {
    use russh::keys::agent::client::AgentClient;

    let path = match location {
        AgentLocation::At(path) => path.clone(),
        AgentLocation::System => match std::env::var_os("SSH_AUTH_SOCK") {
            Some(path) if !path.is_empty() => PathBuf::from(path),
            _ => return Err(AgentProblem::Unreachable(AgentUnreachable::NoSocket)),
        },
        AgentLocation::None => {
            return Err(AgentProblem::Unreachable(AgentUnreachable::Unsupported));
        }
    };
    match tokio::time::timeout(AGENT_TIMEOUT, AgentClient::connect_uds(&path)).await {
        Ok(Ok(agent)) => Ok(agent.dynamic()),
        Ok(Err(russh::keys::Error::IO(error))) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(AgentProblem::Unreachable(AgentUnreachable::MissingSocket {
                path,
            }))
        }
        Ok(Err(error)) => Err(AgentProblem::Unreachable(AgentUnreachable::Other(
            error.to_string(),
        ))),
        Err(_) => Err(AgentProblem::Unreachable(AgentUnreachable::NoResponse)),
    }
}

#[cfg(windows)]
async fn connect_agent(location: &AgentLocation) -> Result<Agent, AgentProblem> {
    use russh::keys::agent::client::AgentClient;

    /// Where the OpenSSH Authentication Agent service listens.
    const SYSTEM_PIPE: &str = r"\\.\pipe\openssh-ssh-agent";
    let pipe = match location {
        AgentLocation::At(path) => path.as_os_str().to_owned(),
        AgentLocation::System => SYSTEM_PIPE.into(),
        AgentLocation::None => {
            return Err(AgentProblem::Unreachable(AgentUnreachable::Unsupported));
        }
    };
    match tokio::time::timeout(AGENT_TIMEOUT, AgentClient::connect_named_pipe(&pipe)).await {
        Ok(Ok(agent)) => Ok(agent.dynamic()),
        Ok(Err(russh::keys::Error::IO(error))) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(AgentProblem::Unreachable(
                AgentUnreachable::ServiceNotRunning,
            ))
        }
        Ok(Err(error)) => Err(AgentProblem::Unreachable(AgentUnreachable::Other(
            error.to_string(),
        ))),
        Err(_) => Err(AgentProblem::Unreachable(AgentUnreachable::NoResponse)),
    }
}

#[cfg(not(any(unix, windows)))]
async fn connect_agent(location: &AgentLocation) -> Result<Agent, AgentProblem> {
    let _ = location;
    Err(AgentProblem::Unreachable(AgentUnreachable::Unsupported))
}

fn key_paths(login: &HostLogin, key_dir: Option<&Path>) -> Result<Vec<PathBuf>> {
    if login.method == LoginMethod::Key {
        return login
            .key_path
            .clone()
            .map(|path| vec![path])
            .ok_or_else(|| anyhow!(AuthError::KeyNotChosen));
    }
    let Some(dir) = key_dir else {
        return Ok(Vec::new());
    };
    Ok(DEFAULT_KEY_FILES
        .into_iter()
        .map(|name| dir.join(name))
        .collect())
}

async fn load_private_key(
    path: &Path,
    secrets: &SharedSecretSource,
    broker: Asker<'_>,
) -> Result<Option<russh::keys::PrivateKey>> {
    if !path.exists() {
        return Ok(None);
    }
    match load_secret_key(path, None) {
        Ok(key) => return Ok(Some(key)),
        Err(russh::keys::Error::KeyIsEncrypted) => {}
        Err(_) => bail!(AuthError::KeyUnreadable {
            path: path.to_path_buf(),
        }),
    }
    // Passphrases are saved per key file, so one saved answer unlocks the same
    // key for every host that uses it.
    let mut saved_rejected = false;
    let secret = SecretRef::passphrase(path);
    if let Some(saved) = read_secret(secrets, &secret).await {
        if let Ok(key) = load_secret_key(path, Some(saved.as_str())) {
            return Ok(Some(key));
        }
        saved_rejected = true;
    }
    for _ in 0..AUTH_RETRIES {
        let answer = ask_one_secret(
            broker,
            MissingCredential::Passphrase {
                rejected: saved_rejected,
            },
            AuthenticationRequest::Passphrase {
                key_path: path.to_path_buf(),
                saved_rejected,
            },
        )
        .await?;
        if let Ok(key) = load_secret_key(path, Some(answer.expose())) {
            secrets.accepted(&secret, answer.expose());
            return Ok(Some(key));
        }
    }
    bail!(AuthError::KeyTooManyAttempts)
}

async fn ask_one_secret(
    broker: Asker<'_>,
    need: MissingCredential,
    request: AuthenticationRequest,
) -> Result<ConnectionSecret> {
    let reply = broker
        .ask_credential(need, ConnectionPromptKind::authentication(request))
        .await?;
    match reply {
        ConnectionPromptReply::Answers(mut answers) if answers.len() == 1 => Ok(answers.remove(0)),
        ConnectionPromptReply::Cancel => bail!(AuthError::Cancelled),
        _ => bail!(AuthError::InvalidReply),
    }
}

/// One keyboard-interactive exchange, `false` when the server refuses it.
///
/// A host that fills in its one-time codes answers the questions that ask
/// for one with the current code. For a password login, the exchange's
/// first single hidden question left asks for the password: the saved one
/// answers it unasked, as WinSCP's does, and a connection that cannot ask
/// says the password is what it lacks. The rest are asked of the user.
async fn keyboard_interactive(
    handle: &mut SshHandle,
    user: &str,
    broker: Asker<'_>,
    secrets: &SharedSecretSource,
    mut password: Option<&mut KeyboardPassword>,
    mut codes: Option<&mut OneTimeCodes<'_>>,
) -> Result<KeyboardEnd> {
    broker.log(LogEvent::Trying(AuthAttempt::KeyboardInteractive));
    let mut response = handle
        .authenticate_keyboard_interactive_start(user, None)
        .await
        .map_err(|_| anyhow!(AuthError::KeyboardStartFailed))?;
    // What was typed in an exchange before this one was refused with it.
    if let Some(password) = password.as_deref_mut() {
        password.typed = None;
    }
    let mut password_asked = false;
    let mut saved_sent = false;
    let mut code_sent = false;
    loop {
        match response {
            KeyboardInteractiveAuthResponse::Success => return Ok(KeyboardEnd::Success),
            KeyboardInteractiveAuthResponse::Failure {
                remaining_methods,
                partial_success,
            } => {
                // The first time a code is refused, the code may be all
                // that was wrong: the next exchange sends a later one, and
                // the saved password beside it again.
                let code_refused = code_sent
                    && codes.as_deref_mut().is_some_and(|codes| {
                        codes.refused += 1;
                        codes.refused == 1
                    });
                if saved_sent && let Some(password) = password.as_deref_mut() {
                    if code_refused {
                        password.saved = password.sent.take();
                    } else {
                        password.rejected = true;
                    }
                }
                broker.log(LogEvent::Answer(answer(
                    &remaining_methods,
                    partial_success,
                )));
                return Ok(KeyboardEnd::Failure {
                    methods: remaining_methods,
                    partial: partial_success,
                });
            }
            KeyboardInteractiveAuthResponse::InfoRequest {
                name,
                instructions,
                prompts,
            } => {
                // What it says and asks, never what is answered.
                broker.log(LogEvent::KeyboardQuestions {
                    instructions: safe_banner(&instructions),
                    prompts: prompts
                        .iter()
                        .map(|prompt| safe_banner(&prompt.prompt))
                        .collect(),
                });
                let mut answers: Vec<Option<String>> = vec![None; prompts.len()];
                if let Some(codes) = codes.as_deref_mut() {
                    let questions: Vec<&str> = prompts
                        .iter()
                        .map(|prompt| prompt.prompt.as_str())
                        .collect();
                    let asked = totp::asked_for_code(
                        codes.login.prompt.as_deref(),
                        &name,
                        &instructions,
                        &questions,
                    );
                    if asked.contains(&true)
                        && let Some(code) = codes.next(secrets, broker).await?
                    {
                        code_sent = true;
                        for (answer, asked) in answers.iter_mut().zip(asked) {
                            if asked {
                                *answer = Some(code.to_string());
                            }
                        }
                    }
                }
                // What is left to answer, by its place in the exchange. An
                // exchange of no questions is only something to read, which
                // OpenSSH passes on from PAM this way; the server waits for
                // the empty reply.
                let rest: Vec<(usize, russh::client::Prompt)> = prompts
                    .into_iter()
                    .enumerate()
                    .filter(|(ix, _)| answers[*ix].is_none())
                    .collect();
                if !rest.is_empty() {
                    if codes.as_deref().is_some_and(|codes| codes.only) {
                        return Err(PasswordWanted.into());
                    }
                    let asks_password = password.is_some()
                        && !password_asked
                        && matches!(rest.as_slice(), [(_, prompt)] if !prompt.echo);
                    password_asked |= asks_password;
                    let saved = password
                        .as_deref_mut()
                        .filter(|_| asks_password)
                        .and_then(|password| password.saved.take());
                    let filled: Vec<String> = if let Some(saved) = saved {
                        saved_sent = true;
                        let answer = saved.to_string();
                        if let Some(password) = password.as_deref_mut() {
                            password.sent = Some(saved);
                            password.typed = None;
                        }
                        vec![answer]
                    } else {
                        let rejected = password
                            .as_deref()
                            .is_some_and(|password| password.rejected);
                        let need = if asks_password {
                            MissingCredential::Password { rejected }
                        } else {
                            MissingCredential::KeyboardInteractive
                        };
                        let fields = rest
                            .iter()
                            .map(|(_, prompt)| {
                                ConnectionPromptField::new(prompt.prompt.clone(), prompt.echo)
                            })
                            .collect();
                        let request = AuthenticationRequest::KeyboardInteractive {
                            name,
                            instructions,
                            fields,
                            saved_password_rejected: asks_password && rejected,
                        };
                        let reply = match broker
                            .ask_credential(need, ConnectionPromptKind::authentication(request))
                            .await
                        {
                            Ok(reply) => reply,
                            Err(error) => {
                                if find_cause::<MissingCredential>(&error).is_some() {
                                    close_unanswered(handle, answers).await;
                                }
                                return Err(error);
                            }
                        };
                        let ConnectionPromptReply::Answers(answers) = reply else {
                            bail!(AuthError::KeyboardCancelled)
                        };
                        let filled: Vec<String> = answers
                            .into_iter()
                            .map(|answer| answer.into_inner())
                            .collect();
                        if asks_password && let Some(password) = password.as_deref_mut() {
                            let code = rest.first().is_some_and(|(_, prompt)| {
                                totp::prompt_matches(None, &prompt.prompt)
                            });
                            password.typed = filled
                                .first()
                                .filter(|_| !code)
                                .map(|answer| Zeroizing::new(answer.clone()));
                        }
                        filled
                    };
                    for ((ix, _), answer) in rest.iter().zip(filled) {
                        answers[*ix] = Some(answer);
                    }
                }
                response = handle
                    .authenticate_keyboard_interactive_respond(
                        answers.into_iter().map(Option::unwrap_or_default).collect(),
                    )
                    .await
                    .map_err(|_| anyhow!(AuthError::KeyboardFailed))?;
            }
        }
    }
}

/// End a keyboard-interactive exchange nobody may answer, `answers` sent
/// with what is not answered left empty: a server waits for an answer,
/// and asked to sign in another way meanwhile, may never reply. Refused
/// as it then is, the connection can go on another way.
async fn close_unanswered(handle: &mut SshHandle, answers: Vec<Option<String>>) {
    let mut answers: Vec<String> = answers.into_iter().map(Option::unwrap_or_default).collect();
    for _ in 0..AUTH_RETRIES {
        match handle
            .authenticate_keyboard_interactive_respond(answers)
            .await
        {
            Ok(KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. }) => {
                answers = vec![String::new(); prompts.len()];
            }
            _ => return,
        }
    }
}

/// The names of `methods`, as the protocol has them.
fn method_names(methods: &MethodSet) -> Vec<String> {
    methods
        .iter()
        .map(|method| <&str>::from(method).to_string())
        .collect()
}

/// The server's answer to a way in that did not get in: partway, with
/// `methods` still to go, or refused.
fn answer(methods: &MethodSet, partial: bool) -> AuthAnswer {
    let methods = method_names(methods);
    if partial {
        AuthAnswer::Partial { methods }
    } else {
        AuthAnswer::Rejected { methods }
    }
}

/// Tell the log how the server answered `result`, when it is not in.
fn tell_answer(broker: Asker<'_>, result: &AuthResult) {
    if let AuthResult::Failure {
        remaining_methods,
        partial_success,
    } = result
    {
        broker.log(LogEvent::Answer(answer(
            remaining_methods,
            *partial_success,
        )));
    }
}

fn remaining_methods(result: AuthResult) -> MethodSet {
    match result {
        AuthResult::Success => MethodSet::empty(),
        AuthResult::Failure {
            remaining_methods, ..
        } => remaining_methods,
    }
}

fn is_partial(result: &AuthResult) -> bool {
    matches!(
        result,
        AuthResult::Failure {
            partial_success: true,
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use super::{KnownHostsError, read_known_keys};
    #[test]
    fn malformed_known_hosts_is_blocked() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("known_hosts");
        std::fs::write(&path, "this is not a key\n").unwrap();
        let error = read_known_keys("example.test", 22, &path).unwrap_err();
        assert_eq!(
            error.downcast_ref::<KnownHostsError>(),
            Some(&KnownHostsError::Corrupt { path })
        );
    }

    #[test]
    fn forgetting_a_host_drops_its_keys_and_keeps_the_rest() {
        use super::forget_known_host;

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("known_hosts");
        let key = "AAAAC3NzaC1lZDI1NTE5AAAAIKjlGLd6uUkTpO5kSb3hPwdVvVGrN1J0yW3sKa3BpB2c";
        std::fs::write(
            &path,
            format!(
                "# kept as it is\n\
                 192.168.7.1 ssh-ed25519 {key}\n\
                 [192.168.7.1]:2222 ssh-ed25519 {key}\n\
                 192.168.7.10 ssh-ed25519 {key}\n\
                 192.168.7.1 ssh-rsa {key}\n\
                 alias,192.168.7.1 ssh-ed25519 {key}\n"
            ),
        )
        .unwrap();
        forget_known_host("192.168.7.1", 22, &path).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!(
                "# kept as it is\n\
                 [192.168.7.1]:2222 ssh-ed25519 {key}\n\
                 192.168.7.10 ssh-ed25519 {key}\n"
            )
        );
        forget_known_host("192.168.7.1", 2222, &path).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("# kept as it is\n192.168.7.10 ssh-ed25519 {key}\n")
        );
    }

    #[test]
    fn only_a_failing_network_counts_as_a_network_error() {
        use super::{MissingCredential, is_network_error};
        use std::io::{Error, ErrorKind};

        // What a refused or unresolvable connect looks like coming out of
        // russh: the socket's error wrapped, under the connector's context.
        let refused = crate::wrap(
            crate::ConnectError::Handshake,
            russh::Error::IO(Error::from(ErrorKind::ConnectionRefused)),
        );
        assert!(is_network_error(&refused));
        let unresolved = anyhow::Error::from(russh::Error::IO(Error::other("no such host")));
        assert!(is_network_error(&unresolved));
        assert!(is_network_error(&russh::Error::KeepaliveTimeout.into()));
        assert!(is_network_error(&russh::Error::Disconnect.into()));
        assert!(is_network_error(
            &Error::from(ErrorKind::ConnectionReset).into()
        ));

        // A login the server refuses, a key the user does not trust and a
        // file that cannot be read all need a person.
        assert!(!is_network_error(
            &MissingCredential::Password { rejected: true }.into()
        ));
        assert!(!is_network_error(&russh::Error::UnknownKey.into()));
        assert!(!is_network_error(
            &Error::from(ErrorKind::PermissionDenied).into()
        ));
        assert!(!is_network_error(&super::AuthError::Failed.into()));
    }

    #[test]
    fn connectors_of_one_trust_file_share_its_lock() {
        use super::{SecretRef, SshConnector};
        use crate::SecretSource;
        use std::sync::Arc;
        use zeroize::Zeroizing;

        struct NoSecrets;
        impl SecretSource for NoSecrets {
            fn secret(&self, _: &SecretRef) -> anyhow::Result<Option<Zeroizing<String>>> {
                Ok(None)
            }
        }

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("known_hosts");
        let connector = |path| SshConnector::new(path, Arc::new(NoSecrets));
        let (one, other) = (connector(path.clone()), connector(path));
        assert!(Arc::ptr_eq(&one.known_hosts_lock, &other.known_hosts_lock));
        let elsewhere = connector(directory.path().join("other"));
        assert!(!Arc::ptr_eq(
            &one.known_hosts_lock,
            &elsewhere.known_hosts_lock
        ));
    }

    #[test]
    fn default_keys_are_looked_for_only_where_told() {
        use super::{DEFAULT_KEY_FILES, HostLogin, LoginMethod, key_paths};
        use std::path::Path;

        let login = HostLogin::new("10.0.0.1", 22, "root", LoginMethod::NoPassword);
        assert!(key_paths(&login, None).unwrap().is_empty());
        let paths = key_paths(&login, Some(Path::new("/keys"))).unwrap();
        assert_eq!(paths.len(), DEFAULT_KEY_FILES.len());
        assert_eq!(paths[0], Path::new("/keys/id_ed25519"));
    }

    /// Windows gives a connection up only after the keepalives would
    /// (issue #140).
    #[cfg(windows)]
    #[tokio::test]
    async fn windows_resends_as_long_as_the_keepalives_wait() {
        use std::os::windows::io::AsRawSocket as _;
        use windows_sys::Win32::Networking::WinSock::{IPPROTO_TCP, TCP_MAXRT, getsockopt};

        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let socket = super::tcp("127.0.0.1", port, false).await.unwrap();
        let mut seconds = 0u32;
        let mut length = size_of::<u32>() as i32;
        // SAFETY: the socket is open, and the buffer is a DWORD of that size.
        let result = unsafe {
            getsockopt(
                socket.as_raw_socket() as usize,
                IPPROTO_TCP,
                TCP_MAXRT,
                (&raw mut seconds).cast(),
                &mut length,
            )
        };
        assert_eq!(result, 0);
        assert_eq!(seconds, super::RESEND_TIMEOUT_SECONDS);
        let keepalives = super::KEEPALIVE_INTERVAL * (super::KEEPALIVE_MAX as u32 + 1);
        assert!(u64::from(seconds) > keepalives.as_secs());
        assert!(socket.nodelay().unwrap());
    }
}

/// Which way a password login signs in, against servers that take it in
/// different ways.
#[cfg(test)]
#[path = "jumpserver_tests.rs"]
mod jumpserver_tests;

#[cfg(test)]
mod sign_in_tests {
    use std::sync::{Arc, Mutex, Weak};
    use std::time::Duration;

    use anyhow::Result;
    use tokio::sync::watch;
    use zeroize::Zeroizing;

    use crate::testing::{PasswordBy, TEST_PASSWORD, TEST_USER, TestServer};
    use crate::{
        AuthenticationRequest, ConnectionPromptKind, ConnectionPromptReply, ConnectionSecret,
        HostLogin, LogEntry, LogEvent, LoginMethod, MissingCredential, RememberedSecrets,
        SecretRef, SecretSource, SshConnectionConfig, SshConnector, SshPrompts, find_cause,
    };

    /// The password the host has saved, or none.
    struct Saved(Option<&'static str>);

    impl SecretSource for Saved {
        fn secret(&self, _: &SecretRef) -> Result<Option<Zeroizing<String>>> {
            Ok(self.0.map(|saved| Zeroizing::new(saved.into())))
        }
    }

    /// Who answers what the login asks: the server's key is trusted either
    /// way; a person types `typed` into each question, or nobody may be
    /// asked.
    #[derive(Clone, Copy)]
    enum Asked {
        Typing(&'static str),
        Nobody,
    }

    /// Sign in to a server taking the password as `by` says, with `saved`
    /// saved; what was asked of the person, and the ways the server saw.
    async fn sign_in(
        by: PasswordBy,
        saved: Option<&'static str>,
        asked: Asked,
    ) -> (Result<()>, Vec<AuthenticationRequest>, Vec<&'static str>) {
        let bench = Bench::start(by).await;
        let (result, questions) = bench.sign_in(Arc::new(Saved(saved)), asked).await;
        (result, questions, bench.server.seen().sign_ins)
    }

    /// A server taking the password as `by` says, to sign in to again and
    /// again.
    struct Bench {
        data: tempfile::TempDir,
        server: TestServer,
    }

    impl Bench {
        async fn start(by: PasswordBy) -> Self {
            let data = tempfile::tempdir().unwrap();
            let server = TestServer::start_taking(data.path().into(), by)
                .await
                .unwrap();
            Self { data, server }
        }

        /// Sign in once, reading saved secrets from `secrets`; what was
        /// asked of the person.
        async fn sign_in(
            &self,
            secrets: crate::SharedSecretSource,
            asked: Asked,
        ) -> (Result<()>, Vec<AuthenticationRequest>) {
            sign_in_at(self.data.path(), self.server.port, secrets, asked).await
        }
    }

    async fn sign_in_at(
        data: &std::path::Path,
        port: u16,
        secrets: crate::SharedSecretSource,
        asked: Asked,
    ) -> (Result<()>, Vec<AuthenticationRequest>) {
        let connector = SshConnector::new(data.join("known_hosts"), secrets);
        let login = HostLogin::new("127.0.0.1", port, TEST_USER, LoginMethod::Password);
        let questions = Arc::new(Mutex::new(Vec::new()));
        let (_shutdown, shutdown) = watch::channel(false);
        let broker = Arc::new_cyclic(|broker: &Weak<SshPrompts>| {
            let (broker, questions) = (broker.clone(), questions.clone());
            let prompts = SshPrompts::new(
                Arc::new(move |prompt| {
                    let Some(broker) = broker.upgrade() else {
                        return false;
                    };
                    let reply = match prompt.kind() {
                        ConnectionPromptKind::Authentication(question) => {
                            questions.lock().unwrap().push(question.request().clone());
                            let Asked::Typing(typed) = asked else {
                                return false;
                            };
                            ConnectionPromptReply::Answers(vec![ConnectionSecret::new(typed)])
                        }
                        _ => ConnectionPromptReply::TrustAndSave,
                    };
                    broker.respond(prompt.request_id(), reply);
                    true
                }),
                shutdown,
            );
            match asked {
                Asked::Typing(_) => prompts,
                Asked::Nobody => prompts.non_interactive(),
            }
        });
        let result = tokio::time::timeout(
            Duration::from_secs(20),
            connector.connect(&SshConnectionConfig::from(&login), broker),
        )
        .await
        .expect("in time");
        let result = match result {
            Ok((handle, _)) => {
                crate::hang_up(handle, "test finished").await;
                Ok(())
            }
            Err(error) => Err(error),
        };
        let questions = questions.lock().unwrap().clone();
        (result, questions)
    }

    /// Sign in to `bench`'s server with its password saved, trusting its
    /// key; what the connection told its log.
    async fn logged_sign_in(bench: &Bench) -> (Result<()>, Vec<LogEntry>) {
        let connector = SshConnector::new(
            bench.data.path().join("known_hosts"),
            Arc::new(Saved(Some(TEST_PASSWORD))),
        );
        let login = HostLogin::new(
            "127.0.0.1",
            bench.server.port,
            TEST_USER,
            LoginMethod::Password,
        );
        let entries = Arc::new(Mutex::new(Vec::new()));
        let (_shutdown, shutdown) = watch::channel(false);
        let broker = Arc::new_cyclic(|broker: &Weak<SshPrompts>| {
            let broker = broker.clone();
            let entries = entries.clone();
            SshPrompts::new(
                Arc::new(move |prompt| {
                    let Some(broker) = broker.upgrade() else {
                        return false;
                    };
                    broker.respond(prompt.request_id(), ConnectionPromptReply::TrustAndSave);
                    true
                }),
                shutdown,
            )
            .logging(Arc::new(move |entry| entries.lock().unwrap().push(entry)))
        });
        let result = tokio::time::timeout(
            Duration::from_secs(20),
            connector.connect(&SshConnectionConfig::from(&login), broker),
        )
        .await
        .expect("in time");
        let result = match result {
            Ok((handle, _)) => {
                crate::hang_up(handle, "test finished").await;
                Ok(())
            }
            Err(error) => Err(error),
        };
        let entries = entries.lock().unwrap().clone();
        (result, entries)
    }

    /// Issue #212: the server's banner, Tailscale's sign-in link, reaches
    /// the log made safe to show.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_servers_banner_is_told_safe_to_show() {
        let bench = Bench::start(PasswordBy::PasswordMethod).await;
        bench.server.banner(
            "\u{1b}[1m# Tailscale SSH requires an additional check.\u{1b}[0m\r\n\
             # To authenticate, visit: https://login.tailscale.com/a/la01d736289d2a\r\n",
        );
        let (result, entries) = logged_sign_in(&bench).await;
        result.unwrap();
        let banners: Vec<_> = entries
            .iter()
            .filter_map(|entry| match &entry.event {
                LogEvent::Banner(text) => Some((entry.jump_host.clone(), text.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(
            banners,
            [(
                None,
                "# Tailscale SSH requires an additional check.\n\
                 # To authenticate, visit: https://login.tailscale.com/a/la01d736289d2a"
            )]
        );
    }

    /// Issue #212: the log tells each step of a login, as `ssh -v` does,
    /// and nothing secret.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_log_tells_each_step_of_the_login() {
        let bench = Bench::start(PasswordBy::PasswordMethod).await;
        let (result, entries) = logged_sign_in(&bench).await;
        result.unwrap();
        let port = bench.server.port;
        let steps: Vec<String> = entries
            .iter()
            .map(|entry| {
                assert_eq!(entry.jump_host, None);
                match &entry.event {
                    LogEvent::Connecting { host, port } => format!("connecting {host}:{port}"),
                    LogEvent::Connected { address } => format!("connected {address:?}"),
                    LogEvent::ServerVersion(version) => {
                        assert!(version.starts_with("SSH-2.0-"), "{version}");
                        "version".into()
                    }
                    LogEvent::Algorithms { kex, cipher, .. } => {
                        assert!(!kex.is_empty() && !cipher.is_empty());
                        "algorithms".into()
                    }
                    LogEvent::HostKey {
                        algorithm,
                        fingerprint,
                        trust,
                    } => {
                        assert!(fingerprint.starts_with("SHA256:"), "{fingerprint}");
                        format!("key {algorithm} {trust:?}")
                    }
                    LogEvent::AuthMethods { user, methods } => {
                        format!("as {user}: {}", methods.join(","))
                    }
                    LogEvent::Trying(attempt) => format!("trying {attempt:?}"),
                    LogEvent::Answer(answer) => format!("answer {answer:?}"),
                    LogEvent::LoggedIn => "logged in".into(),
                    other => format!("{other:?}"),
                }
            })
            .collect();
        assert_eq!(
            steps,
            [
                format!("connecting 127.0.0.1:{port}"),
                format!("connected Some(\"127.0.0.1:{port}\")"),
                "version".into(),
                "algorithms".into(),
                "key ssh-ed25519 Trusted".into(),
                format!("as {TEST_USER}: password"),
                "trying Password { saved: true }".into(),
                "logged in".into(),
            ]
        );
        // The second time, the key is the one trusted.
        let (result, entries) = logged_sign_in(&bench).await;
        result.unwrap();
        assert!(entries.iter().any(|entry| matches!(
            entry.event,
            LogEvent::HostKey {
                trust: crate::HostKeyTrust::Known,
                ..
            }
        )));
        let told = format!("{entries:?}");
        assert!(!told.contains(TEST_PASSWORD), "{told}");
    }

    /// A server without a banner logs none.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_server_without_a_banner_tells_none() {
        let bench = Bench::start(PasswordBy::PasswordMethod).await;
        let (result, entries) = logged_sign_in(&bench).await;
        result.unwrap();
        assert!(
            !entries
                .iter()
                .any(|entry| matches!(entry.event, LogEvent::Banner(_))),
            "{entries:?}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_typed_password_the_server_takes_is_kept_for_the_next_connection() {
        // Issue #156: a host that saves no password, whose terminal was
        // asked; SFTP opened from it, and its reconnections, are not. By
        // either method the server asks it.
        for by in [
            PasswordBy::PasswordMethod,
            PasswordBy::Either,
            PasswordBy::KeyboardOnly,
        ] {
            let bench = Bench::start(by).await;
            let typed = RememberedSecrets::default();
            let secrets = typed.over(Arc::new(Saved(None)));
            let (result, asked) = bench
                .sign_in(secrets.clone(), Asked::Typing(TEST_PASSWORD))
                .await;
            result.unwrap();
            assert_eq!(asked.len(), 1, "{by:?}");
            let (result, asked) = bench.sign_in(secrets, Asked::Nobody).await;
            result.unwrap();
            assert!(asked.is_empty(), "{by:?}");
            // A copy, as a tab opened from this one takes, signs in alike.
            let secrets = typed.copy().over(Arc::new(Saved(None)));
            let (result, _) = bench.sign_in(secrets, Asked::Nobody).await;
            result.unwrap();
            // Nothing else was: a connection without the memory is asked.
            let (result, _) = bench.sign_in(Arc::new(Saved(None)), Asked::Nobody).await;
            assert!(result.is_err(), "{by:?}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_typed_password_kept_wins_over_a_saved_one_refused() {
        // The saved password is out of date; the one typed is used next.
        let bench = Bench::start(PasswordBy::PasswordMethod).await;
        let typed = RememberedSecrets::default();
        let secrets = typed.over(Arc::new(Saved(Some("wrong"))));
        let (result, asked) = bench
            .sign_in(secrets.clone(), Asked::Typing(TEST_PASSWORD))
            .await;
        result.unwrap();
        assert_eq!(
            asked,
            [AuthenticationRequest::Password {
                saved_rejected: true
            }]
        );
        let (result, asked) = bench.sign_in(secrets, Asked::Nobody).await;
        result.unwrap();
        assert!(asked.is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn what_the_server_refuses_or_a_code_is_not_kept() {
        for by in [PasswordBy::PasswordMethod, PasswordBy::KeyboardOnly] {
            let bench = Bench::start(by).await;
            let typed = RememberedSecrets::default();
            let secrets = typed.over(Arc::new(Saved(None)));
            let (result, _) = bench.sign_in(secrets, Asked::Typing("wrong")).await;
            assert!(result.is_err(), "{by:?}");
            assert!(typed.is_empty(), "{by:?}");
        }
        // The lone hidden question asks for a one-time code: what is typed
        // signs in, and is no password to send next time.
        let bench = Bench::start(PasswordBy::KeyboardAsksCode).await;
        let typed = RememberedSecrets::default();
        let secrets = typed.over(Arc::new(Saved(None)));
        let (result, asked) = bench
            .sign_in(secrets, Asked::Typing(crate::testing::TEST_CODE))
            .await;
        result.unwrap();
        assert_eq!(asked.len(), 1);
        assert!(typed.is_empty());
    }

    /// Load the private key at `path` as a login does, the person typing
    /// `answers` in turn when asked for its passphrase (nobody may be asked
    /// when there are none); whether it loaded, and how many times they
    /// were asked.
    async fn load_key(
        path: &std::path::Path,
        secrets: &crate::SharedSecretSource,
        answers: &'static [&'static str],
    ) -> (bool, usize) {
        let count = Arc::new(Mutex::new(0));
        let (_shutdown, shutdown) = watch::channel(false);
        let broker = Arc::new_cyclic(|broker: &Weak<SshPrompts>| {
            let (broker, count) = (broker.clone(), count.clone());
            let prompts = SshPrompts::new(
                Arc::new(move |prompt| {
                    let Some(broker) = broker.upgrade() else {
                        return false;
                    };
                    let mut count = count.lock().unwrap();
                    let Some(answer) = answers.get(*count) else {
                        return false;
                    };
                    *count += 1;
                    let reply =
                        ConnectionPromptReply::Answers(vec![ConnectionSecret::new(*answer)]);
                    broker.respond(prompt.request_id(), reply);
                    true
                }),
                shutdown,
            );
            if answers.is_empty() {
                prompts.non_interactive()
            } else {
                prompts
            }
        });
        let asker = super::Asker {
            prompts: &broker,
            jump_host: None,
        };
        let loaded = super::load_private_key(path, secrets, asker).await;
        let asked = *count.lock().unwrap();
        (matches!(loaded, Ok(Some(_))), asked)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_typed_passphrase_that_unlocks_the_key_is_kept() {
        let data = tempfile::tempdir().unwrap();
        let path = data.path().join("id_ed25519");
        let mut rng = russh::keys::key::safe_rng();
        let key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
            .unwrap()
            .encrypt(&mut rng, "right")
            .unwrap();
        let text = key
            .to_openssh(russh::keys::ssh_key::LineEnding::LF)
            .unwrap();
        std::fs::write(&path, text.as_bytes()).unwrap();

        let typed = RememberedSecrets::default();
        let secrets = typed.over(Arc::new(Saved(None)));
        assert_eq!(
            load_key(&path, &secrets, &["wrong", "right"]).await,
            (true, 2)
        );
        assert_eq!(load_key(&path, &secrets, &[]).await, (true, 0));
        // Nothing kept, nothing to unlock it with.
        let nothing: crate::SharedSecretSource = Arc::new(Saved(None));
        assert_eq!(load_key(&path, &nothing, &[]).await, (false, 0));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_bastion_taking_the_password_only_by_keyboard_takes_the_saved_one() {
        // Issue #4: NSFOCUS OSMS refuses the password method outright.
        let (result, asked, ways) =
            sign_in(PasswordBy::KeyboardOnly, Some(TEST_PASSWORD), Asked::Nobody).await;
        result.unwrap();
        assert!(asked.is_empty());
        assert_eq!(ways, ["keyboard-interactive"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_bastion_taking_the_password_only_by_keyboard_takes_a_typed_one() {
        // A wrong one saved: the right one typed reaches it too, asked by
        // the server's own question.
        let (result, asked, ways) = sign_in(
            PasswordBy::KeyboardOnly,
            Some("wrong"),
            Asked::Typing(TEST_PASSWORD),
        )
        .await;
        result.unwrap();
        assert!(matches!(
            &asked[..],
            [AuthenticationRequest::KeyboardInteractive {
                saved_password_rejected: true,
                ..
            }]
        ));
        assert_eq!(ways, ["keyboard-interactive", "keyboard-interactive"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_server_taking_the_password_either_way_is_asked_by_keyboard_first() {
        let (result, asked, ways) =
            sign_in(PasswordBy::Either, Some(TEST_PASSWORD), Asked::Nobody).await;
        result.unwrap();
        assert!(asked.is_empty());
        assert_eq!(ways, ["keyboard-interactive"]);
        // Nothing saved: the person is asked the server's question.
        let (result, asked, _) =
            sign_in(PasswordBy::Either, None, Asked::Typing(TEST_PASSWORD)).await;
        result.unwrap();
        assert!(matches!(
            &asked[..],
            [AuthenticationRequest::KeyboardInteractive {
                saved_password_rejected: false,
                ..
            }]
        ));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_server_of_the_password_method_only_is_signed_in_to_as_always() {
        let (result, asked, ways) = sign_in(
            PasswordBy::PasswordMethod,
            Some(TEST_PASSWORD),
            Asked::Nobody,
        )
        .await;
        result.unwrap();
        assert!(asked.is_empty());
        assert_eq!(ways, ["password"]);
        let (result, asked, _) = sign_in(
            PasswordBy::PasswordMethod,
            Some("wrong"),
            Asked::Typing(TEST_PASSWORD),
        )
        .await;
        result.unwrap();
        assert_eq!(
            asked,
            [AuthenticationRequest::Password {
                saved_rejected: true
            }]
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_nobody_to_ask_what_the_keyboard_asks_the_password_method_still_signs_in() {
        // Its keyboard-interactive asks for a one-time code, which the
        // saved password does not answer; the external CLI, which asks
        // nobody, signs in by the password method as it always did.
        let (result, asked, ways) = sign_in(
            PasswordBy::KeyboardAsksCode,
            Some(TEST_PASSWORD),
            Asked::Nobody,
        )
        .await;
        result.unwrap();
        assert!(asked.is_empty());
        assert_eq!(ways.last(), Some(&"password"));
        assert_eq!(ways[0], "keyboard-interactive");

        // Nothing saved and nobody to ask: the password is what is missing.
        let (result, _, _) = sign_in(PasswordBy::Either, None, Asked::Nobody).await;
        let error = result.unwrap_err();
        assert!(
            matches!(
                find_cause::<MissingCredential>(&error),
                Some(MissingCredential::Password { .. })
            ),
            "{error:#}"
        );
    }
}
