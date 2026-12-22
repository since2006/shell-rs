//! Fake terminal transports, local and remote.

use super::*;

type WritesByRun = Arc<Mutex<Vec<(usize, Vec<u8>)>>>;

#[derive(Clone, Copy, Default)]
pub enum FakeBehavior {
    #[default]
    Running,
    ExitFirst,
    FailFirst,
    ReportsOs(HostOs),
    ReportsLatency(Latency),
    /// Forwards X11 to this display, carrying this many programs, as a
    /// connection whose server took `x11-req` (PR #235).
    ReportsX11(&'static str, usize),
    /// Prints this after its prompt line, as a program would.
    Prints(&'static str),
    /// The same, bytes that need not be UTF-8: a server in another
    /// encoding.
    PrintsBytes(&'static [u8]),
    /// A local shell in this folder, as this computer tells.
    InFolder(&'static str),
    /// Tells its log it connected to 10.0.1.11:22, whose server sent this
    /// banner, and logged in, before the shell is up.
    Banner(&'static str),
    /// Answers what `exec --terminal` types the way a shell whose program
    /// is `exe` would: the probe, then the command line, which prints
    /// `ran` and ends with 0 when `ends`, and runs on otherwise.
    Shell {
        exe: &'static str,
        ends: bool,
    },
    /// Runs `rz` when a line of it is typed: says the header `rz` starts
    /// ZMODEM with, and nothing after.
    Rz,
    /// Ends as a shell does when a line of `exit` is typed, or when the
    /// server logs it out (`TMOUT`): exited with 0, its run over.
    Exits,
    /// Forwards X11 to `:0`, which two programs then find no X server at.
    X11Unreachable,
}

/// What lrzsz's `rz` prints first: its greeting, then ZRINIT.
pub const RZ_STARTS: &[u8] = b"rz waiting to receive.**\x18B0100000023be50\r\x8a\x11";

#[derive(Default)]
pub struct FakeTerminalFactory {
    pub starts: AtomicUsize,
    pub behavior: FakeBehavior,
    pub writes: Arc<Mutex<Vec<Vec<u8>>>>,
    pub writes_by_run: WritesByRun,
    pub resizes: Arc<Mutex<Vec<TerminalSize>>>,
    /// What the commands run beside the shell print, one after another; the
    /// last one repeats. With none the requests are dropped, the way a
    /// local PTY drops them.
    pub exec_outputs: Arc<Mutex<std::collections::VecDeque<String>>>,
    /// The commands run beside the shell, in order.
    pub exec_commands: Arc<Mutex<Vec<String>>>,
    /// How the commands the AI assistant starts beside the shell end, one
    /// after another; with none left, a sidebar tool's slow command prints
    /// the next of `exec_outputs`, and without those the requests are dropped.
    pub background_outcomes: Arc<Mutex<std::collections::VecDeque<Result<ExecOutcome, String>>>>,
    /// The commands started beside the shell out of the tools' line, by the
    /// AI assistant or a slow one of a tool's, in order.
    pub background_commands: Arc<Mutex<Vec<String>>>,
    /// The SFTP channels opened beside the shell, by the run (1 for the
    /// first connection, 2 after one reconnect…) that opened each.
    pub sftp_opens: Arc<Mutex<Vec<usize>>>,
    /// How many times the line was broken (发送 Break).
    pub breaks: Arc<AtomicUsize>,
    /// What a file transfer sent ([`TerminalTransportCommand::WriteData`]).
    pub data: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl FakeTerminalFactory {
    /// What file transfers sent, all of it.
    pub fn data(&self) -> Vec<u8> {
        self.data
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .concat()
    }

    pub fn rz() -> Self {
        Self {
            behavior: FakeBehavior::Rz,
            ..Self::default()
        }
    }

    pub fn breaks(&self) -> usize {
        self.breaks.load(Ordering::SeqCst)
    }

    pub fn answering(outputs: &[&str]) -> Self {
        Self {
            exec_outputs: Arc::new(Mutex::new(
                outputs.iter().map(|output| output.to_string()).collect(),
            )),
            ..Self::default()
        }
    }

    pub fn exec_commands(&self) -> Vec<String> {
        self.exec_commands
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn exec_count(&self) -> usize {
        self.exec_commands().len()
    }

    pub fn sftp_opens(&self) -> Vec<usize> {
        self.sftp_opens
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn exit_first() -> Self {
        Self {
            behavior: FakeBehavior::ExitFirst,
            ..Self::default()
        }
    }

    pub fn fail_first() -> Self {
        Self {
            behavior: FakeBehavior::FailFirst,
            ..Self::default()
        }
    }

    pub fn reports_os(os: HostOs) -> Self {
        Self {
            behavior: FakeBehavior::ReportsOs(os),
            ..Self::default()
        }
    }

    pub fn printing(text: &'static str) -> Self {
        Self {
            behavior: FakeBehavior::Prints(text),
            ..Self::default()
        }
    }

    pub fn printing_bytes(bytes: &'static [u8]) -> Self {
        Self {
            behavior: FakeBehavior::PrintsBytes(bytes),
            ..Self::default()
        }
    }

    /// Everything written to the transport, as it went.
    pub fn written_bytes(&self) -> Vec<u8> {
        self.writes
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .concat()
    }

    pub fn reports_x11(display: &'static str, programs: usize) -> Self {
        Self {
            behavior: FakeBehavior::ReportsX11(display, programs),
            ..Self::default()
        }
    }

    pub fn reports_latency(latency: Latency) -> Self {
        Self {
            behavior: FakeBehavior::ReportsLatency(latency),
            ..Self::default()
        }
    }

    pub fn written_text(&self) -> String {
        let bytes: Vec<_> = self
            .writes
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .flatten()
            .copied()
            .collect();
        String::from_utf8(bytes).expect("fake transport receives UTF-8 test input")
    }

    pub fn starts(&self) -> usize {
        self.starts.load(Ordering::SeqCst)
    }
}

impl TerminalTransportFactory for FakeTerminalFactory {
    fn create(&self) -> Box<dyn TerminalTransport> {
        let run = self.starts.fetch_add(1, Ordering::SeqCst) + 1;
        Box::new(FakeTerminalTransport {
            run,
            behavior: self.behavior,
            writes: self.writes.clone(),
            writes_by_run: self.writes_by_run.clone(),
            resizes: self.resizes.clone(),
            exec_outputs: self.exec_outputs.clone(),
            exec_commands: self.exec_commands.clone(),
            background_outcomes: self.background_outcomes.clone(),
            background_commands: self.background_commands.clone(),
            sftp_opens: self.sftp_opens.clone(),
            breaks: self.breaks.clone(),
            data: self.data.clone(),
        })
    }
}

pub struct FakeTerminalTransport {
    pub run: usize,
    pub behavior: FakeBehavior,
    pub writes: Arc<Mutex<Vec<Vec<u8>>>>,
    pub writes_by_run: WritesByRun,
    pub resizes: Arc<Mutex<Vec<TerminalSize>>>,
    pub exec_outputs: Arc<Mutex<std::collections::VecDeque<String>>>,
    pub exec_commands: Arc<Mutex<Vec<String>>>,
    pub background_outcomes: Arc<Mutex<std::collections::VecDeque<Result<ExecOutcome, String>>>>,
    pub background_commands: Arc<Mutex<Vec<String>>>,
    pub sftp_opens: Arc<Mutex<Vec<usize>>>,
    pub breaks: Arc<AtomicUsize>,
    pub data: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl FakeTerminalTransport {
    /// Notes a tool's `command`, and gives what it prints.
    fn next_output(&self, command: &str) -> Option<String> {
        self.exec_commands
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(command.to_owned());
        let mut outputs = self
            .exec_outputs
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if outputs.len() > 1 {
            outputs.pop_front()
        } else {
            outputs.front().cloned()
        }
    }
}

impl TerminalTransport for FakeTerminalTransport {
    fn run(
        self: Box<Self>,
        _: TerminalSize,
        commands: mpsc::Receiver<TerminalTransportCommand>,
        events: async_channel::Sender<TerminalTransportEvent>,
    ) -> anyhow::Result<()> {
        if matches!(self.behavior, FakeBehavior::FailFirst) && self.run == 1 {
            anyhow::bail!("测试启动失败");
        }
        if let FakeBehavior::Banner(banner) = self.behavior {
            use shellrs::connection::{LogEntry, LogEvent};
            for event in [
                LogEvent::Connecting {
                    host: "10.0.1.11".into(),
                    port: 22,
                },
                LogEvent::Banner(banner.into()),
                LogEvent::LoggedIn,
            ] {
                events.send_blocking(TerminalTransportEvent::Log(LogEntry {
                    at: std::time::SystemTime::now(),
                    jump_host: None,
                    event,
                }))?;
            }
        }
        events.send_blocking(TerminalTransportEvent::Started)?;
        if matches!(self.behavior, FakeBehavior::X11Unreachable) {
            use shellrs::connection::{LogEntry, LogEvent};
            let mut told = vec![LogEvent::X11Forwarding {
                display: ":0".into(),
            }];
            for port in [50001, 50002] {
                told.push(LogEvent::X11Channel {
                    from: format!("127.0.0.1:{port}"),
                });
                told.push(LogEvent::X11DisplayUnreachable {
                    display: ":0".into(),
                    error: "Connection refused".into(),
                });
            }
            for event in told {
                events.send_blocking(TerminalTransportEvent::Log(LogEntry {
                    at: std::time::SystemTime::now(),
                    jump_host: None,
                    event,
                }))?;
            }
        }
        if let FakeBehavior::ReportsOs(os) = self.behavior {
            events.send_blocking(TerminalTransportEvent::HostOsDetected(os))?;
        }
        if let FakeBehavior::ReportsX11(display, programs) = self.behavior {
            events.send_blocking(TerminalTransportEvent::X11(X11Status::new(
                display, programs,
            )))?;
        }
        if let FakeBehavior::ReportsLatency(latency) = self.behavior {
            events.send_blocking(TerminalTransportEvent::Latency(latency))?;
        }
        if let FakeBehavior::InFolder(folder) = self.behavior {
            events.send_blocking(TerminalTransportEvent::WorkingDirectory(folder.into()))?;
        }
        events.send_blocking(TerminalTransportEvent::Output(
            format!(
                "\x1b]0;测试终端 {}\x07run:{}$ alpha.txt 会议纪要.md\r\n",
                self.run, self.run
            )
            .into_bytes(),
        ))?;
        if let FakeBehavior::Prints(text) = self.behavior {
            events.send_blocking(TerminalTransportEvent::Output(text.as_bytes().to_vec()))?;
        }
        if let FakeBehavior::PrintsBytes(bytes) = self.behavior {
            events.send_blocking(TerminalTransportEvent::Output(bytes.to_vec()))?;
        }
        if matches!(self.behavior, FakeBehavior::ExitFirst) && self.run == 1 {
            events.send_blocking(TerminalTransportEvent::Exited {
                code: 9,
                signal: None,
            })?;
            return Ok(());
        }
        // What was typed since the last Enter, for `FakeBehavior::Rz`.
        let mut line = Vec::new();
        while let Ok(command) = commands.recv() {
            match command {
                TerminalTransportCommand::Write(bytes) => {
                    self.writes_by_run
                        .lock()
                        .unwrap()
                        .push((self.run, bytes.clone()));
                    self.writes
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .push(bytes.clone());
                    let mut answer = shell_answer(self.behavior, &bytes);
                    let mut exits = false;
                    if matches!(self.behavior, FakeBehavior::Rz | FakeBehavior::Exits) {
                        line.extend_from_slice(&bytes);
                        if line.ends_with(b"\r") {
                            if line == b"rz\r" && matches!(self.behavior, FakeBehavior::Rz) {
                                answer = Some(RZ_STARTS.to_vec());
                            }
                            exits = line.ends_with(b"exit\r")
                                && matches!(self.behavior, FakeBehavior::Exits);
                            line.clear();
                        }
                    }
                    events.send_blocking(TerminalTransportEvent::Output(bytes))?;
                    if let Some(answer) = answer {
                        events.send_blocking(TerminalTransportEvent::Output(answer))?;
                    }
                    if exits {
                        events.send_blocking(TerminalTransportEvent::Exited {
                            code: 0,
                            signal: None,
                        })?;
                        return Ok(());
                    }
                }
                // A transfer's bytes are not echoed: the other end takes them.
                TerminalTransportCommand::WriteData(bytes) => {
                    self.data
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .push(bytes);
                }
                TerminalTransportCommand::Resize(size) => {
                    self.resizes
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .push(size);
                }
                TerminalTransportCommand::Exec(request) => {
                    if let Some(output) = self.next_output(&request.command) {
                        let _ = request.reply.send(Ok(output.into_bytes()));
                    }
                }
                TerminalTransportCommand::OpenSftp(request) => {
                    self.sftp_opens
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .push(self.run);
                    // The fake SFTP worker never reads it.
                    let stream = tokio::io::join(tokio::io::empty(), tokio::io::sink());
                    let _ = request.reply.send(Ok(SftpChannel {
                        stream: Box::new(stream),
                        fingerprint: format!("SHA256:fake-{}", self.run),
                    }));
                }
                TerminalTransportCommand::OpenExec(request) => {
                    self.background_commands
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .push(request.command.clone());
                    let outcome = self
                        .background_outcomes
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .pop_front();
                    if let Some(outcome) = outcome {
                        let _ = request.reply.send(outcome.map(|outcome| {
                            BackgroundCommand::new(move |_, _| Box::pin(async move { Ok(outcome) }))
                        }));
                    } else if let Some(output) = self.next_output(&request.command) {
                        let _ = request.reply.send(Ok(BackgroundCommand::new(|limits, _| {
                            Box::pin(async move {
                                let mut stdout = KeptBytes::new(limits);
                                stdout.push(output.as_bytes());
                                Ok(ExecOutcome {
                                    stdout,
                                    stderr: KeptBytes::new(limits),
                                    end: ExecEnd::Exited(None),
                                })
                            })
                        })));
                    }
                }
                TerminalTransportCommand::SendBreak => {
                    self.breaks.fetch_add(1, Ordering::SeqCst);
                }
                TerminalTransportCommand::PromptReply { .. } => {}
                TerminalTransportCommand::Shutdown => break,
            }
        }
        Ok(())
    }
}

/// What a [`FakeBehavior::Shell`] prints for a line `exec --terminal`
/// typed (` sh -c '<script>' sh NONCE …`): the probe's marker, or the
/// command's, run in /root on web-01 as root.
fn shell_answer(behavior: FakeBehavior, typed: &[u8]) -> Option<Vec<u8>> {
    let FakeBehavior::Shell { exe, ends } = behavior else {
        return None;
    };
    let line = String::from_utf8_lossy(typed);
    let at = line.find("' sh ")?;
    let nonce = line.get(at + 5..at + 17)?;
    let answer = if line.contains("6973;P;") {
        format!("\x1b]6973;P;{nonce};{exe}\x07")
    } else if line.contains("6973;B;") {
        let context: String = "root\nweb-01\n/root\nbash"
            .bytes()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let begin = format!("\x1b]6973;B;{nonce};{context}\x07");
        if ends {
            format!("{begin}ran\r\n\x1b]6973;E;{nonce};0\x07")
        } else {
            begin
        }
    } else {
        return None;
    };
    Some(answer.into_bytes())
}

/// Local terminals that start, and never print anything.
pub fn fake_local_terminals() -> Arc<FixedLocalTerminalTransportProvider> {
    Arc::new(FixedLocalTerminalTransportProvider::new(Arc::new(
        FakeTerminalFactory::default(),
    )))
}

/// Telnet hosts' terminals that start, and never print anything.
pub fn fake_telnet_terminals() -> Arc<FixedTelnetTerminalTransportProvider> {
    Arc::new(FixedTelnetTerminalTransportProvider::new(Arc::new(
        FakeTerminalFactory::default(),
    )))
}

/// Serial hosts' terminals that start, and never print anything.
pub fn fake_serial_terminals() -> Arc<FixedSerialTerminalTransportProvider> {
    Arc::new(FixedSerialTerminalTransportProvider::new(Arc::new(
        FakeTerminalFactory::default(),
    )))
}

pub fn open_workspace_with_remote_factory(
    cx: &mut TestAppContext,
    store: HostStore,
    factory: Arc<dyn TerminalTransportFactory>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    open_workspace_with_terminals(cx, store, factory, fake_serial_terminals())
}

/// With `serial` asked for each serial host's terminal, and `factory`
/// giving every SSH host's.
pub fn open_workspace_with_terminals(
    cx: &mut TestAppContext,
    store: HostStore,
    factory: Arc<dyn TerminalTransportFactory>,
    serial: Arc<FixedSerialTerminalTransportProvider>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    open_workspace_with_protocols(cx, store, factory, fake_telnet_terminals(), serial)
}

/// With `telnet` and `serial` asked for each Telnet and serial host's
/// terminal, and `factory` giving every SSH host's.
pub fn open_workspace_with_protocols(
    cx: &mut TestAppContext,
    store: HostStore,
    factory: Arc<dyn TerminalTransportFactory>,
    telnet: Arc<FixedTelnetTerminalTransportProvider>,
    serial: Arc<FixedSerialTerminalTransportProvider>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    init_app(cx);
    // Dialogs still, as in every fixture: see `open_workspace_with_tester`.
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut workspace = None;
    let handle = cx.open_window(size(px(1280.), px(800.)), |window, cx| {
        let store = cx.new(|_| store);
        let remote = Arc::new(FixedRemoteTerminalTransportProvider::new(factory.clone()));
        let view = cx.new(|cx| {
            Workspace::new_with_services(
                store,
                cx.new(|_| settings_store()),
                remote,
                telnet.clone(),
                serial.clone(),
                fake_local_terminals(),
                Arc::new(FakeSftpProvider::default()),
                Arc::new(FakeLocalDirectory::default()),
                Arc::new(FakeConnectionTester::default()),
                Arc::new(FakeForwardProvider::default()),
                window,
                cx,
            )
        });
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    (handle, workspace.expect("workspace created"))
}

pub fn remote_lifecycle(
    workspace: &Entity<Workspace>,
    id: RemoteTerminalId,
    cx: &App,
) -> TerminalLifecycle {
    workspace
        .read(cx)
        .remote_terminal(id)
        .expect("terminal exists")
        .read(cx)
        .lifecycle(cx)
}

/// Hands every remote terminal the same fake, recording the login each one
/// was started with, and what its tab had typed and kept.
#[derive(Default)]
pub struct RecordingRemoteProvider {
    pub factory: Arc<FakeTerminalFactory>,
    pub logins: Mutex<Vec<HostLogin>>,
    pub remembered: Mutex<Vec<RememberedSecrets>>,
}

impl RecordingRemoteProvider {
    pub fn logins(&self) -> Vec<HostLogin> {
        self.logins
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// What each terminal started was given of its tab's typed secrets,
    /// in order.
    pub fn remembered(&self) -> Vec<RememberedSecrets> {
        self.remembered
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

impl RemoteTerminalTransportProvider for RecordingRemoteProvider {
    fn factory_for(
        &self,
        login: &HostLogin,
        remembered: &RememberedSecrets,
    ) -> SharedTerminalTransportFactory {
        self.logins
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(login.clone());
        self.remembered
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(remembered.clone());
        self.factory.clone()
    }
}
