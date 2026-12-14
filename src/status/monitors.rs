//! 状态's connections: one to each host it shows, and what each said last.
//!
//! The connections are the page's own, apart from the host's tabs, and only
//! read while the page shows: every few seconds, with a host's details only
//! while they show. Hidden for a while, the page logs out of every host and
//! keeps what each said last, dimmed, until it shows again.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender, TryRecvError};
use gpui_kit::{Context, Entity, EventEmitter, SharedString, Subscription, Task};
use shellrs_monitor::containers::Containers;
use shellrs_monitor::gpu::GpuStatus;

use super::{HostReading, SharedStatusTransportProvider, StatusCommand, StatusEvent};
use crate::{
    connection::{ConnectionPrompt, ConnectionPromptReply, RememberedSecrets},
    host::{HostId, HostLogin, HostStore},
    i18n::t,
};

/// How often the workers' events are collected. Worker threads never wake a
/// foreground task themselves.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// How often the page looks for hosts due a reading.
const TICK: Duration = Duration::from_millis(500);
/// How often a host is read while the page shows.
pub const READ_INTERVAL: Duration = Duration::from_secs(3);
/// The second reading of a connection comes sooner: the first has no rates
/// to show, as they are worked out against the reading before.
const FIRST_RATES: Duration = Duration::from_secs(1);
/// How long the connections outlive the page going out of sight: switching
/// tabs for a moment does not log out of every host.
pub const LINGER: Duration = Duration::from_secs(5 * 60);
/// How many hosts log in at once; the rest wait their turn, so a page of
/// fifty hosts does not open fifty handshakes through one jump host.
pub const MAX_LOGINS: usize = 6;

/// Where a host's connection stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Not connected: the page has not shown yet, or was out of sight long
    /// enough to log out.
    Idle,
    /// Waits for others to finish logging in.
    Queued,
    Connecting,
    /// Logging in waits for an answer, which the card offers.
    Asking,
    /// Logged in, and read every few seconds.
    Connected,
    /// The connection dropped; attempt `attempt` to log in again comes.
    Reconnecting {
        attempt: usize,
        reason: SharedString,
    },
    /// Not a Linux host: what it calls itself, when it said.
    Unsupported(Option<SharedString>),
    /// A network device or restricted shell (`HostLogin::shell_only`), which
    /// runs no commands.
    ShellOnly,
    /// The user declined to answer logging in.
    Declined,
    /// Logging in or reading failed for good, and why.
    Failed(SharedString),
}

impl Phase {
    /// Whether the readings shown are current.
    pub fn is_live(&self) -> bool {
        matches!(self, Phase::Connected)
    }
}

/// What 状态 shows of a host.
#[derive(Clone, Debug)]
pub struct HostStatus {
    pub phase: Phase,
    /// What the host said last, kept while it cannot be read.
    pub reading: Option<Arc<HostReading>>,
    /// The last reading failed, and why; the next may not.
    pub problem: Option<SharedString>,
    /// The accelerators and the Docker containers, as last read: `None` on
    /// a host without them, or until read.
    pub gpu: Option<Arc<GpuStatus>>,
    pub containers: Option<Arc<Containers>>,
}

/// What the monitors tell the workspace, beyond plain change notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusMonitorsEvent {
    /// A host's connection started, stopped, or moved between the states in
    /// between: a question of a run that is over has nobody to answer to.
    PhaseChanged(HostId),
}

/// One run of a host's connection on its worker thread.
struct Run {
    /// Tells this run's question from those of an earlier one.
    generation: u64,
    commands: Sender<StatusCommand>,
    events: Receiver<StatusEvent>,
    /// Told to stop, and not finished yet.
    stopping: bool,
}

struct Monitor {
    status: HostStatus,
    /// What the run logs in with, to tell when the host was edited.
    login: Option<HostLogin>,
    /// What the user typed for this host and the server accepted: asked
    /// once, kept for the page's later logins and the tabs it opens.
    remembered: RememberedSecrets,
    run: Option<Run>,
    /// The question logging in waits on, until answered.
    prompt: Option<ConnectionPrompt>,
    /// When the host was last asked for a reading on this connection, and
    /// how many it gave.
    asked_at: Option<Instant>,
    waiting: bool,
    readings: usize,
}

impl Monitor {
    fn new(login: Option<HostLogin>) -> Self {
        Self {
            status: HostStatus {
                phase: Phase::Idle,
                reading: None,
                problem: None,
                gpu: None,
                containers: None,
            },
            login,
            remembered: RememberedSecrets::default(),
            run: None,
            prompt: None,
            asked_at: None,
            waiting: false,
            readings: 0,
        }
    }
}

/// Owns the page's connections. Which hosts it shows lives in the host
/// store (`Host::status_shown`); this holds what showing them adds.
pub struct StatusMonitors {
    store: Entity<HostStore>,
    provider: Option<SharedStatusTransportProvider>,
    monitors: HashMap<HostId, Monitor>,
    /// The hosts shown, in the page's order: who logs in first.
    order: Vec<HostId>,
    /// The page shows: its hosts are read.
    visible: bool,
    /// The host whose details show, read with them.
    details: Option<HostId>,
    next_generation: u64,
    polling: bool,
    ticking: Option<Task<()>>,
    /// Logs out of every host once the page has been out of sight a while.
    linger: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<StatusMonitorsEvent> for StatusMonitors {}

impl StatusMonitors {
    /// Without `provider` nothing connects: the cards say what they would
    /// show, which is all the UI tests that do not read hosts need.
    pub fn new(
        store: Entity<HostStore>,
        provider: Option<SharedStatusTransportProvider>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![cx.observe(&store, |this, _, cx| this.follow_store(cx))];
        let mut this = Self {
            store,
            provider,
            monitors: HashMap::new(),
            order: Vec::new(),
            visible: false,
            details: None,
            next_generation: 0,
            polling: false,
            ticking: None,
            linger: None,
            _subscriptions: subscriptions,
        };
        this.follow_store(cx);
        this
    }

    pub fn set_provider(
        &mut self,
        provider: SharedStatusTransportProvider,
        cx: &mut Context<Self>,
    ) {
        self.provider = Some(provider);
        self.pump(cx);
    }

    /// The hosts shown, in the page's order.
    pub fn hosts(&self) -> &[HostId] {
        &self.order
    }

    pub fn status(&self, host: HostId) -> Option<&HostStatus> {
        self.monitors.get(&host).map(|monitor| &monitor.status)
    }

    /// The question logging in to `host` waits on, and the run it belongs
    /// to.
    pub fn prompt(&self, host: HostId) -> Option<(u64, ConnectionPrompt)> {
        let monitor = self.monitors.get(&host)?;
        let run = monitor.run.as_ref().filter(|run| !run.stopping)?;
        Some((run.generation, monitor.prompt.clone()?))
    }

    /// The run of `host` that is going on, if one is.
    pub fn generation(&self, host: HostId) -> Option<u64> {
        let run = self.monitors.get(&host)?.run.as_ref()?;
        (!run.stopping).then_some(run.generation)
    }

    /// What the user typed for `host` on this page, for a tab opened from
    /// its card to log in with.
    pub fn remembered(&self, host: HostId) -> RememberedSecrets {
        self.monitors
            .get(&host)
            .map(|monitor| monitor.remembered.clone())
            .unwrap_or_default()
    }

    pub fn reply_to_prompt(
        &mut self,
        host: HostId,
        generation: u64,
        request_id: u64,
        reply: ConnectionPromptReply,
        cx: &mut Context<Self>,
    ) {
        let Some(monitor) = self.monitors.get_mut(&host) else {
            return;
        };
        let Some(run) = monitor.run.as_ref() else {
            return;
        };
        if run.generation != generation || run.stopping {
            return;
        }
        let declined = matches!(reply, ConnectionPromptReply::Cancel);
        let _ = run
            .commands
            .try_send(StatusCommand::PromptReply { request_id, reply });
        if monitor
            .prompt
            .as_ref()
            .is_some_and(|prompt| prompt.request_id() == request_id)
        {
            monitor.prompt = None;
        }
        if declined {
            // Declining the question is declining the connection: it ends
            // as declined, not as failed, and the card offers to try again.
            self.stop_run(host, Phase::Declined, cx);
        } else {
            self.set_phase(host, Phase::Connecting, cx);
        }
    }

    /// The page came into sight or went out of it.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            self.linger = None;
            for host in self.order.clone() {
                if let Some(monitor) = self.monitors.get_mut(&host)
                    && monitor.status.phase == Phase::Idle
                {
                    monitor.status.phase = Phase::Queued;
                }
            }
            self.pump(cx);
            self.tick_while_visible(cx);
        } else {
            self.ticking = None;
            self.linger = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LINGER).await;
                this.update(cx, |this, cx| this.log_out(cx)).ok();
            }));
        }
        cx.notify();
    }

    /// The details of `host` show, or no host's: they are read with it.
    pub fn set_details(&mut self, host: Option<HostId>, cx: &mut Context<Self>) {
        if self.details == host {
            return;
        }
        self.details = host;
        // At once rather than at the next turn: the page waits on them.
        if let Some(host) = host
            && let Some(monitor) = self.monitors.get_mut(&host)
        {
            monitor.asked_at = None;
        }
        self.tick(cx);
    }

    /// Log out of every host: the page closed, or the app quits. What each
    /// said last stays, for when it opens again.
    pub fn log_out(&mut self, cx: &mut Context<Self>) {
        self.linger = None;
        self.ticking = None;
        for host in self.order.clone() {
            self.stop_run(host, Phase::Idle, cx);
        }
    }

    /// Log in to `host` again, as it stands now: after it failed, a
    /// question was put away, or the user asks for it.
    pub fn reconnect(&mut self, host: HostId, cx: &mut Context<Self>) {
        let Some(monitor) = self.monitors.get_mut(&host) else {
            return;
        };
        monitor.login = self.store.read(cx).login(host);
        self.stop_run(host, Phase::Queued, cx);
        self.pump(cx);
    }

    /// Follow the hosts the store says to show, and their logins.
    fn follow_store(&mut self, cx: &mut Context<Self>) {
        let store = self.store.read(cx);
        let order: Vec<HostId> = store.status_hosts().iter().map(|host| host.id).collect();
        let logins: HashMap<HostId, Option<HostLogin>> =
            order.iter().map(|id| (*id, store.login(*id))).collect();
        let gone: Vec<HostId> = self
            .monitors
            .keys()
            .filter(|id| !logins.contains_key(id))
            .copied()
            .collect();
        for host in gone {
            self.stop_run(host, Phase::Idle, cx);
            self.monitors.remove(&host);
            if self.details == Some(host) {
                self.details = None;
            }
        }
        let mut edited = Vec::new();
        for (host, login) in logins {
            match self.monitors.get_mut(&host) {
                None => {
                    let mut monitor = Monitor::new(login);
                    if self.visible {
                        monitor.status.phase = Phase::Queued;
                    }
                    self.monitors.insert(host, monitor);
                }
                // Connected or connecting to where the host no longer is.
                Some(monitor) if monitor.login != login => {
                    monitor.login = login;
                    if monitor.run.is_some() || self.visible {
                        edited.push(host);
                    }
                }
                Some(_) => {}
            }
        }
        let reordered = self.order != order;
        self.order = order;
        for host in edited {
            self.stop_run(host, Phase::Queued, cx);
        }
        self.pump(cx);
        if reordered {
            cx.notify();
        }
    }

    /// Start the hosts waiting their turn, in the page's order, while fewer
    /// than `MAX_LOGINS` are logging in.
    fn pump(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let Some(provider) = self.provider.clone() else {
            return;
        };
        let mut logging_in = self
            .monitors
            .values()
            .filter(|monitor| monitor.status.phase == Phase::Connecting)
            .count();
        for host in self.order.clone() {
            if logging_in >= MAX_LOGINS {
                break;
            }
            let Some(monitor) = self.monitors.get_mut(&host) else {
                continue;
            };
            // One run at a time: an edited host's old run winds down first.
            if monitor.status.phase != Phase::Queued || monitor.run.is_some() {
                continue;
            }
            let Some(login) = monitor.login.clone() else {
                continue;
            };
            if login.shell_only {
                self.set_phase(host, Phase::ShellOnly, cx);
                continue;
            }
            let transport = provider.create(&login, &monitor.remembered);
            let (commands, command_receiver) = async_channel::unbounded();
            let (event_sender, events) = async_channel::unbounded();
            if let Err(error) = std::thread::Builder::new()
                .name("shellrs-status".into())
                .spawn(move || transport.run(command_receiver, event_sender))
            {
                let reason = t!("status.error.start_failed", error = error);
                self.set_phase(host, Phase::Failed(reason), cx);
                continue;
            }
            monitor.run = Some(Run {
                generation: self.next_generation,
                commands,
                events,
                stopping: false,
            });
            monitor.prompt = None;
            monitor.status.problem = None;
            self.next_generation += 1;
            logging_in += 1;
            self.set_phase(host, Phase::Connecting, cx);
        }
        self.poll_while_running(cx);
    }

    /// Tell `host`'s run to end; `phase` is where it stands meanwhile and
    /// after.
    fn stop_run(&mut self, host: HostId, phase: Phase, cx: &mut Context<Self>) {
        let Some(monitor) = self.monitors.get_mut(&host) else {
            return;
        };
        if let Some(run) = monitor.run.as_mut()
            && !run.stopping
        {
            let _ = run.commands.try_send(StatusCommand::Stop);
            run.stopping = true;
        }
        monitor.prompt = None;
        monitor.waiting = false;
        self.set_phase(host, phase, cx);
    }

    fn set_phase(&mut self, host: HostId, phase: Phase, cx: &mut Context<Self>) {
        let Some(monitor) = self.monitors.get_mut(&host) else {
            return;
        };
        if monitor.status.phase != phase {
            monitor.status.phase = phase;
            cx.emit(StatusMonitorsEvent::PhaseChanged(host));
            cx.notify();
        }
    }

    /// Ask the hosts due a reading for one, on a timer while the page shows.
    fn tick_while_visible(&mut self, cx: &mut Context<Self>) {
        self.tick(cx);
        self.ticking = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        }));
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let now = cx.background_executor().now();
        for (host, monitor) in &mut self.monitors {
            if monitor.status.phase != Phase::Connected || monitor.waiting {
                continue;
            }
            let Some(run) = monitor.run.as_ref().filter(|run| !run.stopping) else {
                continue;
            };
            let interval = if monitor.readings == 1 {
                FIRST_RATES
            } else {
                READ_INTERVAL
            };
            if monitor
                .asked_at
                .is_some_and(|asked| now.saturating_duration_since(asked) < interval)
            {
                continue;
            }
            let details = self.details == Some(*host);
            if run
                .commands
                .try_send(StatusCommand::Read { details })
                .is_ok()
            {
                monitor.asked_at = Some(now);
                monitor.waiting = true;
            }
        }
    }

    /// Collect the workers' events on a timer for as long as one runs.
    fn poll_while_running(&mut self, cx: &mut Context<Self>) {
        if self.polling || self.monitors.values().all(|monitor| monitor.run.is_none()) {
            return;
        }
        self.polling = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                let running = this.update(cx, |this, cx| {
                    this.collect_events(cx);
                    this.polling = this.monitors.values().any(|monitor| monitor.run.is_some());
                    this.polling
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn collect_events(&mut self, cx: &mut Context<Self>) {
        let hosts: Vec<HostId> = self.monitors.keys().copied().collect();
        for host in hosts {
            while let Some(run) = self.monitors.get(&host).and_then(|m| m.run.as_ref()) {
                match run.events.try_recv() {
                    Ok(event) => self.on_event(host, event, cx),
                    Err(TryRecvError::Empty) => break,
                    // The worker is gone without a last word.
                    Err(TryRecvError::Closed) => {
                        self.finish(host, Some(t!("status.error.ended")), cx);
                        break;
                    }
                }
            }
        }
    }

    fn on_event(&mut self, host: HostId, event: StatusEvent, cx: &mut Context<Self>) {
        let Some(monitor) = self.monitors.get_mut(&host) else {
            return;
        };
        let Some(run) = monitor.run.as_ref() else {
            return;
        };
        // A run that was told to stop only has its end left to report.
        if run.stopping {
            if matches!(
                event,
                StatusEvent::Stopped | StatusEvent::Failed(_) | StatusEvent::Unsupported(_)
            ) {
                self.finish(host, None, cx);
            }
            return;
        }
        let phase = match event {
            StatusEvent::Connecting => Phase::Connecting,
            StatusEvent::Prompt(prompt) => {
                monitor.prompt = Some(prompt);
                Phase::Asking
            }
            StatusEvent::Connected => {
                monitor.prompt = None;
                monitor.asked_at = None;
                monitor.waiting = false;
                monitor.readings = 0;
                Phase::Connected
            }
            StatusEvent::Reading(reading) => {
                monitor.waiting = false;
                monitor.readings += 1;
                monitor.status.reading = Some(reading);
                monitor.status.problem = None;
                cx.notify();
                return;
            }
            StatusEvent::ReadFailed(reason) => {
                monitor.waiting = false;
                monitor.status.problem = Some(reason.into());
                cx.notify();
                return;
            }
            StatusEvent::Gpu(gpu) => {
                monitor.status.gpu = gpu;
                cx.notify();
                return;
            }
            StatusEvent::Containers(containers) => {
                monitor.status.containers = containers;
                cx.notify();
                return;
            }
            StatusEvent::Reconnecting {
                attempt, reason, ..
            } => {
                monitor.waiting = false;
                Phase::Reconnecting {
                    attempt,
                    reason: reason.into(),
                }
            }
            StatusEvent::Unsupported(system) => {
                let phase = Phase::Unsupported(system.map(SharedString::from));
                self.end_run(host, phase, cx);
                return;
            }
            StatusEvent::Failed(reason) => {
                self.finish(host, Some(reason.into()), cx);
                return;
            }
            StatusEvent::Stopped => {
                self.finish(host, None, cx);
                return;
            }
        };
        self.set_phase(host, phase, cx);
        // A host done logging in makes room for the next.
        self.pump(cx);
        self.tick(cx);
    }

    /// A run ended: on its own with `failure`, or because it was told to.
    fn finish(&mut self, host: HostId, failure: Option<SharedString>, cx: &mut Context<Self>) {
        let Some(monitor) = self.monitors.get(&host) else {
            return;
        };
        let told = monitor.run.as_ref().is_some_and(|run| run.stopping);
        let phase = match failure {
            // Told to stop: where it stands was set when it was told.
            _ if told => monitor.status.phase.clone(),
            Some(reason) => Phase::Failed(reason),
            None => Phase::Idle,
        };
        self.end_run(host, phase, cx);
    }

    fn end_run(&mut self, host: HostId, phase: Phase, cx: &mut Context<Self>) {
        let Some(monitor) = self.monitors.get_mut(&host) else {
            return;
        };
        monitor.run = None;
        monitor.prompt = None;
        monitor.waiting = false;
        self.set_phase(host, phase, cx);
        // An edited host starts again once its old run has gone.
        self.pump(cx);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use gpui_kit::{AppContext as _, TestAppContext};

    use super::*;
    use crate::{
        connection::ConnectionPromptKind,
        status::{StatusTransport, StatusTransportProvider},
    };

    /// A transport that tells what it is scripted to and records what it
    /// is asked.
    #[derive(Clone, Default)]
    struct Script {
        started: Arc<Mutex<Vec<String>>>,
        asked: Arc<Mutex<Vec<(String, bool)>>>,
        /// Ask for a host key on logging in to these hosts.
        asking: Vec<String>,
        /// Never finish logging in, until told to stop.
        hanging: bool,
    }

    struct ScriptedTransport {
        address: String,
        script: Script,
    }

    impl StatusTransportProvider for Script {
        fn create(&self, login: &HostLogin, _: &RememberedSecrets) -> Box<dyn StatusTransport> {
            Box::new(ScriptedTransport {
                address: login.host.clone(),
                script: self.clone(),
            })
        }
    }

    impl StatusTransport for ScriptedTransport {
        fn run(self: Box<Self>, commands: Receiver<StatusCommand>, events: Sender<StatusEvent>) {
            self.script
                .started
                .lock()
                .unwrap()
                .push(self.address.clone());
            let _ = events.send_blocking(StatusEvent::Connecting);
            if self.script.hanging {
                while let Ok(command) = commands.recv_blocking() {
                    if matches!(command, StatusCommand::Stop) {
                        break;
                    }
                }
                let _ = events.send_blocking(StatusEvent::Stopped);
                return;
            }
            if self.script.asking.contains(&self.address) {
                let prompt = ConnectionPrompt::new(
                    7,
                    ConnectionPromptKind::unknown_host(
                        self.address.clone(),
                        22,
                        "ssh-ed25519",
                        "SHA256:x",
                    ),
                );
                let _ = events.send_blocking(StatusEvent::Prompt(prompt));
                match commands.recv_blocking() {
                    Ok(StatusCommand::PromptReply {
                        reply: ConnectionPromptReply::TrustAndSave,
                        ..
                    }) => {}
                    _ => {
                        let _ = events.send_blocking(StatusEvent::Stopped);
                        return;
                    }
                }
            }
            let _ = events.send_blocking(StatusEvent::Connected);
            while let Ok(command) = commands.recv_blocking() {
                match command {
                    StatusCommand::Read { details } => {
                        self.script
                            .asked
                            .lock()
                            .unwrap()
                            .push((self.address.clone(), details));
                        let _ = events
                            .send_blocking(StatusEvent::Reading(Arc::new(HostReading::default())));
                    }
                    StatusCommand::PromptReply { .. } => {}
                    StatusCommand::Stop => break,
                }
            }
            let _ = events.send_blocking(StatusEvent::Stopped);
        }
    }

    fn monitors(
        script: &Script,
        hosts: usize,
        cx: &mut TestAppContext,
    ) -> (Entity<HostStore>, Entity<StatusMonitors>, Vec<HostId>) {
        let store = cx.new(|_| HostStore::seed());
        let ids: Vec<HostId> = store.update(cx, |store, cx| {
            let ids: Vec<HostId> = store
                .hosts()
                .iter()
                .filter(|host| host.is_ssh() && !host.shell_only)
                .take(hosts)
                .map(|host| host.id)
                .collect();
            store.set_hosts_status_shown(ids.clone(), true, cx);
            ids
        });
        let provider: SharedStatusTransportProvider = Arc::new(script.clone());
        let monitors = cx.new(|cx| StatusMonitors::new(store.clone(), Some(provider), cx));
        (store, monitors, ids)
    }

    /// Let the workers run and their events be collected.
    fn settle(cx: &mut TestAppContext) {
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(5));
            cx.executor().advance_clock(POLL_INTERVAL);
            cx.run_until_parked();
        }
    }

    #[gpui_kit::test]
    fn nothing_connects_until_the_page_shows(cx: &mut TestAppContext) {
        let script = Script::default();
        let (_, monitors, ids) = monitors(&script, 2, cx);
        settle(cx);
        assert!(script.started.lock().unwrap().is_empty());
        monitors.read_with(cx, |monitors, _| {
            assert_eq!(monitors.hosts(), ids.as_slice());
            assert_eq!(monitors.status(ids[0]).unwrap().phase, Phase::Idle);
        });

        monitors.update(cx, |monitors, cx| monitors.set_visible(true, cx));
        settle(cx);
        assert_eq!(script.started.lock().unwrap().len(), 2);
        monitors.read_with(cx, |monitors, _| {
            for id in &ids {
                let status = monitors.status(*id).unwrap();
                assert_eq!(status.phase, Phase::Connected);
                assert!(status.reading.is_some(), "read as soon as logged in");
            }
        });
    }

    #[gpui_kit::test]
    fn only_a_few_log_in_at_once(cx: &mut TestAppContext) {
        let script = Script {
            hanging: true,
            ..Script::default()
        };
        let store = cx.new(|_| HostStore::seed());
        let ids: Vec<HostId> = store.update(cx, |store, cx| {
            let ids: Vec<HostId> = (0..MAX_LOGINS + 2)
                .map(|n| {
                    let draft = crate::host::HostDraft::new(
                        format!("node-{n}"),
                        format!("10.9.0.{n}"),
                        22,
                        "root",
                        crate::host::AuthKind::Password,
                        None,
                    );
                    store.insert(draft, cx)
                })
                .collect();
            store.set_hosts_status_shown(ids.clone(), true, cx);
            ids
        });
        let provider: SharedStatusTransportProvider = Arc::new(script.clone());
        let monitors = cx.new(|cx| StatusMonitors::new(store.clone(), Some(provider), cx));
        monitors.update(cx, |monitors, cx| monitors.set_visible(true, cx));
        settle(cx);
        let started = || script.started.lock().unwrap().clone();
        assert_eq!(started().len(), MAX_LOGINS);
        let phase = |cx: &mut TestAppContext, id: HostId| {
            monitors.read_with(cx, |monitors, _| monitors.status(id).unwrap().phase.clone())
        };
        assert_eq!(phase(cx, ids[MAX_LOGINS]), Phase::Queued);

        // One giving up makes room for the next in line.
        monitors.update(cx, |monitors, cx| {
            monitors.stop_run(ids[0], Phase::Declined, cx)
        });
        settle(cx);
        assert_eq!(started().len(), MAX_LOGINS + 1);
        assert_eq!(started().last().unwrap(), &format!("10.9.0.{MAX_LOGINS}"));
        assert_eq!(phase(cx, ids[MAX_LOGINS + 1]), Phase::Queued);
    }

    #[gpui_kit::test]
    fn a_question_waits_on_the_card(cx: &mut TestAppContext) {
        let mut script = Script::default();
        // Every host asks, so none finishes logging in on its own.
        let store = cx.new(|_| HostStore::seed());
        let ssh: Vec<_> = store.read_with(cx, |store, _| {
            store
                .hosts()
                .iter()
                .filter(|host| host.is_ssh() && !host.shell_only)
                .map(|host| host.address.to_string())
                .collect()
        });
        assert!(ssh.len() > 1, "the seed has SSH hosts");
        script.asking = ssh;
        let (_, monitors, ids) = monitors(&script, usize::MAX, cx);
        monitors.update(cx, |monitors, cx| monitors.set_visible(true, cx));
        settle(cx);
        // Waiting on an answer is not logging in: the rest start too.
        assert_eq!(script.started.lock().unwrap().len(), ids.len());
        monitors.read_with(cx, |monitors, _| {
            for id in &ids {
                assert_eq!(monitors.status(*id).unwrap().phase, Phase::Asking);
                assert!(monitors.prompt(*id).is_some());
            }
        });

        // Answering lets the host through.
        let (generation, prompt) = monitors.read_with(cx, |m, _| m.prompt(ids[0]).unwrap());
        monitors.update(cx, |monitors, cx| {
            monitors.reply_to_prompt(
                ids[0],
                generation,
                prompt.request_id(),
                ConnectionPromptReply::TrustAndSave,
                cx,
            )
        });
        settle(cx);
        monitors.read_with(cx, |monitors, _| {
            assert_eq!(monitors.status(ids[0]).unwrap().phase, Phase::Connected);
            assert!(monitors.prompt(ids[0]).is_none());
        });

        // Declining ends the connection, and the card offers to try again.
        let (generation, prompt) = monitors.read_with(cx, |m, _| m.prompt(ids[1]).unwrap());
        monitors.update(cx, |monitors, cx| {
            monitors.reply_to_prompt(
                ids[1],
                generation,
                prompt.request_id(),
                ConnectionPromptReply::Cancel,
                cx,
            )
        });
        settle(cx);
        monitors.read_with(cx, |monitors, _| {
            assert_eq!(monitors.status(ids[1]).unwrap().phase, Phase::Declined);
            assert_eq!(monitors.generation(ids[1]), None);
        });
    }

    #[gpui_kit::test]
    fn hosts_are_read_while_the_page_shows_and_logged_out_after(cx: &mut TestAppContext) {
        let script = Script::default();
        let (store, monitors, ids) = monitors(&script, 1, cx);
        monitors.update(cx, |monitors, cx| monitors.set_visible(true, cx));
        settle(cx);
        let asked = || script.asked.lock().unwrap().len();
        assert_eq!(asked(), 1);
        // The second reading comes sooner, for the rates.
        cx.executor().advance_clock(FIRST_RATES);
        settle(cx);
        assert_eq!(asked(), 2);
        cx.executor().advance_clock(READ_INTERVAL);
        settle(cx);
        assert_eq!(asked(), 3);

        // The details are read with the host whose details show, at once.
        monitors.update(cx, |monitors, cx| monitors.set_details(Some(ids[0]), cx));
        settle(cx);
        assert!(script.asked.lock().unwrap().last().unwrap().1);

        // Out of sight, nothing is read, and after a while the page logs out
        // and keeps what the host said.
        monitors.update(cx, |monitors, cx| monitors.set_visible(false, cx));
        let before = asked();
        cx.executor().advance_clock(READ_INTERVAL * 2);
        settle(cx);
        assert_eq!(asked(), before);
        monitors.read_with(cx, |m, _| {
            assert_eq!(m.status(ids[0]).unwrap().phase, Phase::Connected)
        });
        cx.executor().advance_clock(LINGER);
        settle(cx);
        monitors.read_with(cx, |monitors, _| {
            let status = monitors.status(ids[0]).unwrap();
            assert_eq!(status.phase, Phase::Idle);
            assert!(status.reading.is_some());
        });

        // Back in sight, it logs in again.
        monitors.update(cx, |monitors, cx| monitors.set_visible(true, cx));
        settle(cx);
        assert_eq!(script.started.lock().unwrap().len(), 2);

        // Taken off the page, its connection ends.
        store.update(cx, |store, cx| {
            store.set_hosts_status_shown(ids.clone(), false, cx)
        });
        settle(cx);
        monitors.read_with(cx, |monitors, _| {
            assert!(monitors.hosts().is_empty());
            assert!(monitors.status(ids[0]).is_none());
        });
    }
}
