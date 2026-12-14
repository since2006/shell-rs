//! Reading a host for 状态 over an SSH connection of its own.
//!
//! One host is one thread with its own current-thread runtime, as a port
//! forward is: SSH handles are bound to the runtime that made them. The
//! connection is the card's alone, apart from any tab of the host, and
//! reads the host only when told to, which 状态 does every few seconds
//! while it shows. Parsing the answers, some hundreds of KB with the
//! processes, happens here too, off the UI thread.
//!
//! The accelerators and the Docker containers are read beside the load, a
//! command each when it is due, on channels of their own: their tools take
//! a second or more, and the load's rates are worked out from when its own
//! reading came back.

use std::{
    cell::Cell,
    sync::Arc,
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender};
use shellrs_monitor::containers::ContainerReader;
use shellrs_monitor::gpu::GpuReader;
use shellrs_monitor::{Outcome, StatusReader};
use tokio::sync::{mpsc, watch};

use super::{HostReading, StatusCommand, StatusEvent, StatusTransport, StatusTransportProvider};
use crate::{
    connection::{ConnectionPrompt, RememberedSecrets},
    host::HostLogin,
    i18n::t,
    ssh::{
        ChannelError, Latency, MissingCredential, SshConnectionConfig, SshConnector, SshHandle,
        SshPrompts, describe_error, describe_login_error, hang_up, is_network_error, round_trip,
        run_exec,
    },
};

/// How long to wait before each attempt to log in again after the network
/// failed; the last one again for every attempt after. A card stays on
/// screen while its host is down, and comes back once the host does.
const RETRY_DELAYS: [Duration; 4] = [
    Duration::from_secs(15),
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(120),
];
/// An attempt to log in again is unattended, so it cannot wait on anyone.
const RETRY_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a reading may take: a host that does not answer in this time
/// gets asked again at the next turn.
const READ_TIMEOUT: Duration = Duration::from_secs(15);
/// Readings stop at this much output: the processes take a few hundred KB
/// on a busy host, and the command lists at most `PROCESS_LIMIT` of them.
const OUTPUT_LIMIT: usize = 4 << 20;
/// How long logging out may take when the connection ends.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// How often the accelerators and the containers look whether a reading of
/// theirs is due: what is due is the monitor core's to say.
const EXTRAS_TICK: Duration = Duration::from_millis(500);
/// They are read only while the load is: while the page shows, which asks
/// every few seconds. A slow reading of the load can hold the next ask up.
const ASKED_LATELY: Duration = Duration::from_secs(10);
/// How long they wait after a command of theirs could not be run at all.
const EXTRAS_PAUSE: Duration = Duration::from_secs(15);

/// Reads hosts through the connector terminals and SFTP log in with, so
/// host trust and saved passwords are the same everywhere.
pub struct SshStatusTransportProvider {
    connector: SshConnector,
    retry_delays: Arc<[Duration]>,
}

impl SshStatusTransportProvider {
    pub fn new(connector: SshConnector) -> Self {
        Self {
            connector,
            retry_delays: Arc::new(RETRY_DELAYS),
        }
    }
}

impl StatusTransportProvider for SshStatusTransportProvider {
    fn create(
        &self,
        login: &HostLogin,
        remembered: &RememberedSecrets,
    ) -> Box<dyn StatusTransport> {
        Box::new(SshStatusTransport {
            connector: self.connector.remembering(remembered),
            config: SshConnectionConfig::from(login),
            retry_delays: self.retry_delays.clone(),
        })
    }
}

struct SshStatusTransport {
    connector: SshConnector,
    config: SshConnectionConfig,
    retry_delays: Arc<[Duration]>,
}

impl StatusTransport for SshStatusTransport {
    fn run(self: Box<Self>, commands: Receiver<StatusCommand>, events: Sender<StatusEvent>) {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                let _ = events.send_blocking(StatusEvent::Failed(
                    t!("status.error.start_failed", error = error).to_string(),
                ));
                return;
            }
        };
        runtime.block_on(self.run_async(commands, events));
    }
}

/// How reading over one connection ended.
enum ReadEnd {
    Stopped,
    Unsupported(Option<String>),
    /// The connection dropped, and why.
    Lost(String),
}

impl SshStatusTransport {
    async fn run_async(&self, commands: Receiver<StatusCommand>, events: Sender<StatusEvent>) {
        let (shutdown_tx, shutdown) = watch::channel(false);
        // The first login may ask; logging in again after a drop may not,
        // so a card never raises a question on its own.
        let asking = {
            let events = events.clone();
            Arc::new(SshPrompts::new(
                Arc::new(move |prompt: ConnectionPrompt| {
                    events.try_send(StatusEvent::Prompt(prompt)).is_ok()
                }),
                shutdown.clone(),
            ))
        };
        let silent = Arc::new(
            SshPrompts::new(Arc::new(|_: ConnectionPrompt| false), shutdown.clone())
                .non_interactive(),
        );
        let (reads_tx, mut reads) = mpsc::unbounded_channel();
        let router = {
            let asking = asking.clone();
            tokio::spawn(async move {
                while let Ok(command) = commands.recv().await {
                    match command {
                        StatusCommand::Read { details } => {
                            let _ = reads_tx.send(details);
                        }
                        StatusCommand::PromptReply { request_id, reply } => {
                            asking.respond(request_id, reply)
                        }
                        StatusCommand::Stop => break,
                    }
                }
                // Told to stop, or 状态 is gone.
                shutdown_tx.send_replace(true);
                asking.cancel_all();
            })
        };
        let last = self
            .serve(&events, shutdown, asking, silent, &mut reads)
            .await;
        router.abort();
        let _ = events.send(last).await;
    }

    /// Log in and read until told to stop or the host cannot be read: the
    /// run's last event.
    async fn serve(
        &self,
        events: &Sender<StatusEvent>,
        mut shutdown: watch::Receiver<bool>,
        asking: Arc<SshPrompts>,
        silent: Arc<SshPrompts>,
        reads: &mut mpsc::UnboundedReceiver<bool>,
    ) -> StatusEvent {
        let mut logged_in = false;
        let mut attempt = 0;
        loop {
            let login = async {
                if logged_in || attempt > 0 {
                    tokio::time::timeout(
                        RETRY_TIMEOUT,
                        self.connector.connect(&self.config, silent.clone()),
                    )
                    .await
                    .unwrap_or_else(|_| Err(russh::Error::ConnectionTimeout.into()))
                } else {
                    let _ = events.send(StatusEvent::Connecting).await;
                    self.connector.connect(&self.config, asking.clone()).await
                }
            };
            let login = tokio::select! {
                login = login => login,
                _ = stopped(&mut shutdown) => return StatusEvent::Stopped,
            };
            let reason = match login {
                Ok((handle, _)) => {
                    logged_in = true;
                    attempt = 0;
                    let _ = events.send(StatusEvent::Connected).await;
                    let end = read_until_lost(&handle, events, &mut shutdown, reads).await;
                    let _ = tokio::time::timeout(CLOSE_TIMEOUT, hang_up(handle, "")).await;
                    match end {
                        ReadEnd::Stopped => return StatusEvent::Stopped,
                        ReadEnd::Unsupported(system) => return StatusEvent::Unsupported(system),
                        ReadEnd::Lost(reason) => reason,
                    }
                }
                Err(_) if *shutdown.borrow() => return StatusEvent::Stopped,
                // Only the network is worth waiting out; a password refused
                // or a key not trusted stays so until the user steps in.
                Err(error) if is_network_error(&error) => describe_login_error(&error),
                Err(error) => return StatusEvent::Failed(describe_login_failure(&error)),
            };
            let Some(delay) = retry_delay(attempt, &self.retry_delays) else {
                return StatusEvent::Failed(reason);
            };
            attempt += 1;
            let _ = events
                .send(StatusEvent::Reconnecting {
                    attempt,
                    delay,
                    reason,
                })
                .await;
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = stopped(&mut shutdown) => return StatusEvent::Stopped,
            }
            // Asked for meanwhile, of a connection that was not there.
            while reads.try_recv().is_ok() {}
        }
    }
}

/// What the page last asked of a connection, for the readings beside the
/// load: when, and whether the host's details show.
#[derive(Default)]
struct Asked {
    last: Cell<Option<(Instant, bool)>>,
    /// The host read as Linux: the others have something to read.
    linux: Cell<bool>,
}

impl Asked {
    /// Whether the details show, while the page asks for readings; `None`
    /// once it stopped.
    fn details(&self) -> Option<bool> {
        let (at, details) = self.last.get()?;
        (self.linux.get() && at.elapsed() < ASKED_LATELY).then_some(details)
    }
}

/// Read the host each time asked, until stopped or the connection drops;
/// the accelerators and the containers beside it, while it is asked.
async fn read_until_lost(
    handle: &SshHandle,
    events: &Sender<StatusEvent>,
    shutdown: &mut watch::Receiver<bool>,
    reads: &mut mpsc::UnboundedReceiver<bool>,
) -> ReadEnd {
    // Their rates and what they found are this connection's: a new one
    // starts over.
    let origin = Instant::now();
    let asked = Asked::default();
    tokio::select! {
        end = read_load(handle, events, shutdown, reads, origin, &asked) => end,
        never = read_gpu(handle, events, origin, &asked) => never,
        never = read_containers(handle, events, origin, &asked) => never,
    }
}

/// The load, each time asked.
async fn read_load(
    handle: &SshHandle,
    events: &Sender<StatusEvent>,
    shutdown: &mut watch::Receiver<bool>,
    reads: &mut mpsc::UnboundedReceiver<bool>,
    origin: Instant,
    asked: &Asked,
) -> ReadEnd {
    let mut reader = StatusReader::new();
    loop {
        let details = tokio::select! {
            details = reads.recv() => match details {
                Some(details) => details,
                None => return ReadEnd::Stopped,
            },
            _ = stopped(shutdown) => return ReadEnd::Stopped,
        };
        // Asked again meanwhile: one reading answers all, and the last
        // says whether the details show.
        let mut details = details;
        while let Ok(next) = reads.try_recv() {
            details = next;
        }
        if handle.is_closed() {
            return ReadEnd::Lost(t!("status.error.connection_lost").to_string());
        }
        asked.last.set(Some((Instant::now(), details)));
        reader.set_details(details);
        let request = reader.request(origin.elapsed());
        let output = tokio::select! {
            output = run_exec(handle, &request.command, OUTPUT_LIMIT, READ_TIMEOUT) => output,
            _ = stopped(shutdown) => return ReadEnd::Stopped,
        };
        let output = match output {
            Ok(output) => output,
            Err(error) if handle.is_closed() || is_network_error(&error) => {
                return ReadEnd::Lost(describe_error(&error));
            }
            Err(error) => {
                let _ = events
                    .send(StatusEvent::ReadFailed(describe_error(&error)))
                    .await;
                continue;
            }
        };
        let text = String::from_utf8_lossy(&output);
        match reader.read(request.parts, &text, origin.elapsed()) {
            Outcome::Read => asked.linux.set(true),
            Outcome::Unsupported(system) => return ReadEnd::Unsupported(system),
        }
        let latency = match round_trip(handle).await {
            Latency::Measured(latency) => Some(latency),
            Latency::TimedOut => None,
        };
        let reading = HostReading {
            system: reader.system().cloned(),
            snapshot: reader.snapshot().cloned(),
            disks: reader.disks().map(<[_]>::to_vec),
            failed_units: reader.failed_units().map(<[_]>::to_vec),
            history: reader.history().to_vec(),
            latency,
        };
        let _ = events.send(StatusEvent::Reading(Arc::new(reading))).await;
    }
}

/// The accelerators, when due while the page asks. Never ends by itself:
/// the load's reading notices a connection gone.
async fn read_gpu(
    handle: &SshHandle,
    events: &Sender<StatusEvent>,
    origin: Instant,
    asked: &Asked,
) -> ReadEnd {
    let mut reader = GpuReader::new();
    loop {
        tokio::time::sleep(EXTRAS_TICK).await;
        let Some(details) = asked.details() else {
            continue;
        };
        reader.set_details(details);
        let Some(request) = reader.request(origin.elapsed()) else {
            continue;
        };
        match run_exec(handle, &request.command, OUTPUT_LIMIT, READ_TIMEOUT).await {
            Ok(output) => reader.read(
                request.processes,
                &String::from_utf8_lossy(&output),
                origin.elapsed(),
            ),
            Err(error) if is_exec_timeout(&error) => reader.no_answer(origin.elapsed()),
            // The connection's trouble, which the load's reading tells, or
            // a channel refused: try again later, not every tick.
            Err(_) => {
                tokio::time::sleep(EXTRAS_PAUSE).await;
                continue;
            }
        }
        let status = reader.status().cloned().map(Arc::new);
        let _ = events.send(StatusEvent::Gpu(status)).await;
    }
}

/// The Docker containers, when due while the page asks, as the
/// accelerators.
async fn read_containers(
    handle: &SshHandle,
    events: &Sender<StatusEvent>,
    origin: Instant,
    asked: &Asked,
) -> ReadEnd {
    let mut reader = ContainerReader::new();
    loop {
        tokio::time::sleep(EXTRAS_TICK).await;
        let Some(details) = asked.details() else {
            continue;
        };
        reader.set_details(details);
        let Some(request) = reader.request(origin.elapsed()) else {
            continue;
        };
        match run_exec(handle, &request.command, OUTPUT_LIMIT, READ_TIMEOUT).await {
            Ok(output) => reader.read(
                request.stats,
                &String::from_utf8_lossy(&output),
                origin.elapsed(),
            ),
            Err(error) if is_exec_timeout(&error) => reader.no_answer(),
            Err(_) => {
                tokio::time::sleep(EXTRAS_PAUSE).await;
                continue;
            }
        }
        let containers = reader.containers().cloned().map(Arc::new);
        let _ = events.send(StatusEvent::Containers(containers)).await;
    }
}

/// The command did not finish in time: the connection is up, the host's
/// tool is stuck.
fn is_exec_timeout(error: &anyhow::Error) -> bool {
    error
        .chain()
        .any(|cause| matches!(cause.downcast_ref(), Some(ChannelError::ExecTimeout)))
}

/// Resolves once told to stop; at once if it already was.
async fn stopped(shutdown: &mut watch::Receiver<bool>) {
    let _ = shutdown.wait_for(|stop| *stop).await;
}

/// Why logging in failed for good, in the words the card shows.
fn describe_login_failure(error: &anyhow::Error) -> String {
    // Only an unattended login fails this way; an attended one asks.
    if let Some(need) = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<MissingCredential>())
    {
        return match need {
            MissingCredential::Password { .. } => t!("status.error.needs_password"),
            MissingCredential::Passphrase { .. } => t!("status.error.needs_passphrase"),
            MissingCredential::KeyboardInteractive => t!("status.error.needs_interactive"),
        }
        .to_string();
    }
    describe_login_error(error)
}

/// The wait before attempt `attempt` (from 0) to log in again: the last of
/// `delays` once they run out, none at all when there are none.
fn retry_delay(attempt: usize, delays: &[Duration]) -> Option<Duration> {
    delays.get(attempt).or(delays.last()).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_slow_down_and_then_keep_going() {
        let waits: Vec<u64> = (0..6)
            .map(|attempt| retry_delay(attempt, &RETRY_DELAYS).unwrap().as_secs())
            .collect();
        assert_eq!(waits, [15, 30, 60, 120, 120, 120]);
        assert_eq!(retry_delay(0, &[]), None);
    }
}
