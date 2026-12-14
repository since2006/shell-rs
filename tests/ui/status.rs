//! 状态 (issue #220): the hosts put on it show as cards, read over
//! connections of the page's own; a host's question waits on its card; a
//! card opens the host's details.

use crate::support::*;
use shellrs::app::{
    AnswerStatusPrompt, ChooseStatusHosts, CloseStatus, FlipStatusRing, OpenStatus,
    OpenTerminalFromStatus, RemoveHostsFromStatus, ShowHostsOnStatus,
};
use shellrs::status::{
    HostReading, Phase, StatusCommand, StatusEvent, StatusRing, StatusTransport,
    StatusTransportProvider,
};
use shellrs_monitor::{
    CpuLoad, DiskRate, DiskUsage, InterfaceRate, LoadAverage, Memory, ProcessLoad, ProcessState,
    Snapshot, SystemInfo, TcpCounts,
};

/// What a fake host does once its card connects.
#[derive(Clone, Copy, Default, PartialEq)]
enum Script {
    /// Logs in and answers every reading.
    #[default]
    Reads,
    /// Asks whether to trust its key first.
    AsksTrust,
    /// Logs in, and turns out not to be Linux.
    NotLinux,
}

/// Stands in for the SSH reader: connects nowhere, logs each run, and
/// answers `Stop` with `Stopped` as the real one does.
#[derive(Default)]
struct FakeStatusProvider {
    /// By the host's address; the rest read.
    scripts: Mutex<Vec<(String, Script)>>,
    runs: Arc<Mutex<Vec<String>>>,
    reads: Arc<Mutex<Vec<(String, bool)>>>,
    stopped: Arc<AtomicUsize>,
}

impl FakeStatusProvider {
    fn with(scripts: &[(&str, Script)]) -> Arc<Self> {
        Arc::new(Self {
            scripts: Mutex::new(
                scripts
                    .iter()
                    .map(|(address, script)| (address.to_string(), *script))
                    .collect(),
            ),
            ..Self::default()
        })
    }

    fn runs(&self) -> Vec<String> {
        self.runs.lock().unwrap().clone()
    }
}

impl StatusTransportProvider for FakeStatusProvider {
    fn create(&self, login: &HostLogin, _: &RememberedSecrets) -> Box<dyn StatusTransport> {
        let script = self
            .scripts
            .lock()
            .unwrap()
            .iter()
            .find(|(address, _)| *address == login.host)
            .map_or(Script::Reads, |(_, script)| *script);
        Box::new(FakeStatusTransport {
            address: login.host.clone(),
            script,
            runs: self.runs.clone(),
            reads: self.reads.clone(),
            stopped: self.stopped.clone(),
        })
    }
}

struct FakeStatusTransport {
    address: String,
    script: Script,
    runs: Arc<Mutex<Vec<String>>>,
    reads: Arc<Mutex<Vec<(String, bool)>>>,
    stopped: Arc<AtomicUsize>,
}

impl StatusTransport for FakeStatusTransport {
    fn run(
        self: Box<Self>,
        commands: async_channel::Receiver<StatusCommand>,
        events: async_channel::Sender<StatusEvent>,
    ) {
        self.runs.lock().unwrap().push(self.address.clone());
        let _ = events.send_blocking(StatusEvent::Connecting);
        if self.script == Script::AsksTrust {
            let prompt = ConnectionPrompt::new(
                41,
                ConnectionPromptKind::unknown_host(
                    self.address.clone(),
                    22,
                    "ssh-ed25519",
                    "SHA256:status",
                ),
            );
            let _ = events.send_blocking(StatusEvent::Prompt(prompt));
            loop {
                match commands.recv_blocking() {
                    Ok(StatusCommand::PromptReply {
                        reply: ConnectionPromptReply::TrustAndSave,
                        ..
                    }) => break,
                    Ok(StatusCommand::Read { .. }) => continue,
                    _ => {
                        self.stopped.fetch_add(1, Ordering::SeqCst);
                        let _ = events.send_blocking(StatusEvent::Stopped);
                        return;
                    }
                }
            }
        }
        let _ = events.send_blocking(StatusEvent::Connected);
        while let Ok(command) = commands.recv_blocking() {
            match command {
                StatusCommand::Read { details } => {
                    self.reads
                        .lock()
                        .unwrap()
                        .push((self.address.clone(), details));
                    if self.script == Script::NotLinux {
                        let _ =
                            events.send_blocking(StatusEvent::Unsupported(Some("FreeBSD".into())));
                        return;
                    }
                    let _ = events
                        .send_blocking(StatusEvent::Reading(Arc::new(reading(&self.address))));
                }
                StatusCommand::PromptReply { .. } => {}
                StatusCommand::Stop => break,
            }
        }
        self.stopped.fetch_add(1, Ordering::SeqCst);
        let _ = events.send_blocking(StatusEvent::Stopped);
    }
}

/// A Linux host at 42% CPU, its root disk 95% full.
fn reading(host_name: &str) -> HostReading {
    let gib = 1 << 30;
    HostReading {
        system: Some(SystemInfo {
            host_name: host_name.into(),
            arch: "x86_64".into(),
            os: "Debian GNU/Linux 12".into(),
            kernel: "6.1.0".into(),
            cpu_model: "Intel Xeon".into(),
            page_size: Some(4096),
        }),
        snapshot: Some(Snapshot {
            uptime: Some(Duration::from_secs(3 * 86_400 + 2 * 3600)),
            load: Some(LoadAverage {
                one: 0.52,
                five: 0.4,
                fifteen: 0.3,
                running: Some(2),
                tasks: Some(180),
            }),
            core_count: 4,
            cpu: Some(CpuLoad {
                total: 42.,
                user: 30.,
                system: 10.,
                iowait: 2.,
                steal: 0.,
                cores: vec![40., 44., 41., 43.],
            }),
            memory: Memory {
                total: 8 * gib,
                available: 6 * gib,
                free: 4 * gib,
                buffers: 0,
                cached: gib,
                swap_total: 2 * gib,
                swap_free: gib,
            },
            interfaces: vec![InterfaceRate {
                name: "eth0".into(),
                received: Some(1024. * 1024.),
                transmitted: Some(2048.),
                bytes: 1 << 20,
                idle: false,
            }],
            default_route: Some("eth0".into()),
            disk_io: Some(vec![DiskRate {
                name: "sda".into(),
                read: 1024.,
                written: 4096.,
                busy: Some(12.),
            }]),
            tcp: Some(TcpCounts {
                established: Some(12),
                time_wait: Some(3),
                in_use: Some(20),
            }),
            processes: Some(vec![
                ProcessLoad {
                    pid: 812,
                    name: "nginx".into(),
                    user: Some("www-data".into()),
                    state: ProcessState::Running,
                    cpu: Some(30.),
                    memory: 50 << 20,
                    threads: 4,
                },
                ProcessLoad {
                    pid: 1,
                    name: "systemd".into(),
                    user: Some("root".into()),
                    state: ProcessState::Sleeping,
                    cpu: Some(0.1),
                    memory: 900 << 20,
                    threads: 1,
                },
            ]),
            more_processes: false,
        }),
        disks: Some(vec![DiskUsage {
            mount: "/".into(),
            total: 100 * gib,
            used: 95 * gib,
            available: 5 * gib,
        }]),
        failed_units: Some(vec!["backup.service".into()]),
        history: Vec::new(),
        latency: Some(Duration::from_millis(23)),
    }
}

fn open_status_workspace(
    cx: &mut TestAppContext,
    settings: SettingsStore,
    provider: Arc<FakeStatusProvider>,
) -> (WindowHandle<Root>, Entity<Workspace>) {
    let (handle, workspace) = open_workspace_with_settings_and_tester(
        cx,
        HostStore::seed(),
        settings,
        Arc::new(FakeConnectionTester::default()),
    );
    workspace.update(cx, |workspace, cx| {
        workspace.set_status_provider(provider, cx)
    });
    cx.run_until_parked();
    (handle, workspace)
}

/// Let the fake hosts answer and their answers be collected.
fn settle(cx: &mut TestAppContext) {
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(5));
        cx.executor().advance_clock(Duration::from_millis(60));
        cx.run_until_parked();
    }
}

fn phase(cx: &mut TestAppContext, workspace: &Entity<Workspace>, host: u64) -> Option<Phase> {
    workspace.read_with(cx, |workspace, cx| {
        workspace
            .status_monitors()
            .read(cx)
            .status(HostId(host))
            .map(|status| status.phase.clone())
    })
}

async fn wait_for_line(cx: &mut TestAppContext, handle: WindowHandle<Root>, host: u64, text: &str) {
    for _ in 0..40 {
        settle(cx);
        let line = in_frame(cx, handle, |window, _| {
            window
                .try_find(("status-card-line", host))
                .and_then(|line| line.label().map(str::to_string))
        });
        if line.as_deref() == Some(text) {
            return;
        }
    }
    let line = in_frame(cx, handle, |window, _| {
        window
            .try_find(("status-card-line", host))
            .and_then(|line| line.label().map(str::to_string))
    });
    panic!("card {host} says {line:?}, not {text:?}");
}

#[gpui_kit::test]
async fn hosts_put_on_status_show_as_cards_read_over_their_own_connections(
    cx: &mut TestAppContext,
) {
    let provider = FakeStatusProvider::with(&[]);
    let (handle, workspace) = open_status_workspace(cx, settings_store(), provider.clone());

    // The title bar's button opens the page, empty until hosts are chosen.
    in_frame(cx, handle, |window, cx| window.click("open-status", cx));
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-empty").is_some());
    });
    assert!(provider.runs().is_empty());

    // 在状态页显示 from the host list.
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(DB_01)]),
    );
    wait_for_line(cx, handle, WEB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(cx, handle, DB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    let mut runs = provider.runs();
    runs.sort();
    assert_eq!(runs, ["10.0.1.12", "10.0.2.5"]);
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find(("status-ring-cpu", WEB_01)).label(),
            Some("CPU 42.0%")
        );
        assert_eq!(
            window.find(("status-ring-memory", WEB_01)).label(),
            Some("内存 25.0%")
        );
        assert_eq!(
            window.find(("status-ring-disk", WEB_01)).label(),
            Some("磁盘 / 95.0%")
        );
        assert_eq!(
            window.find(("status-card-network", WEB_01)).label(),
            Some("接收 1.00 MB/s，发送 2.00 KB/s")
        );
        // A full disk counts as an alert in the summary.
        assert_eq!(window.find("status-summary-online").label(), Some("在线 2"));
        assert_eq!(
            window.find("status-summary-alerting").label(),
            Some("告警 2")
        );
    });
    // The page stays open for the next launch; the host tree is untouched.
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.settings().read(cx).settings().status.open);
        assert!(workspace.status_tab().is_some());
    });

    // Taken off the page, a host's connection ends.
    dispatch_from_workspace(cx, handle, RemoveHostsFromStatus(vec![HostId(DB_01)]));
    settle(cx);
    assert_eq!(phase(cx, &workspace, DB_01), None);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(("status-card", DB_01)).is_none());
        assert!(window.try_find(("status-card", WEB_01)).is_some());
    });
    assert_eq!(provider.stopped.load(Ordering::SeqCst), 1);

    // Closing the page logs out of the rest, and the next launch leaves it
    // closed.
    dispatch_from_workspace(cx, handle, CloseStatus);
    settle(cx);
    assert_eq!(provider.stopped.load(Ordering::SeqCst), 2);
    workspace.read_with(cx, |workspace, cx| {
        assert!(!workspace.settings().read(cx).settings().status.open);
        assert!(workspace.status_tab().is_none());
    });
}

#[gpui_kit::test]
async fn a_hosts_question_waits_on_its_card_until_clicked(cx: &mut TestAppContext) {
    let provider = FakeStatusProvider::with(&[("10.0.1.12", Script::AsksTrust)]);
    let (handle, workspace) = open_status_workspace(cx, settings_store(), provider.clone());
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(WEB_02)]),
    );
    wait_for_line(cx, handle, WEB_01, "首次连接，点击确认主机密钥").await;
    wait_for_line(cx, handle, WEB_02, "在线 · 23 ms · 运行 3 天 2 小时").await;
    // No dialog of its own accord.
    in_frame(cx, handle, |window, cx| {
        assert!(!window.has_active_dialog(cx));
    });

    // A click on the card asks, saying who is asking.
    in_frame(cx, handle, |window, cx| {
        window.click(("status-card", WEB_01), cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("ok").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("ok", cx));
    wait_for_line(cx, handle, WEB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;

    // Asking twice puts one question.
    workspace.update(cx, |workspace, cx| {
        workspace
            .status_monitors()
            .update(cx, |monitors, cx| monitors.reconnect(HostId(WEB_01), cx))
    });
    wait_for_line(cx, handle, WEB_01, "首次连接，点击确认主机密钥").await;
    dispatch_from_workspace(cx, handle, AnswerStatusPrompt(HostId(WEB_01)));
    dispatch_from_workspace(cx, handle, AnswerStatusPrompt(HostId(WEB_01)));
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("cancel").is_some()
    })
    .await;
    // Declining ends the card's connection; a click tries again.
    in_frame(cx, handle, |window, cx| window.click("cancel", cx));
    wait_for_line(cx, handle, WEB_01, "已取消登录，点击重新连接").await;
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, cx| {
        !window.has_active_dialog(cx)
    })
    .await;
    settle(cx);
    in_frame(cx, handle, |window, cx| {
        assert!(!window.has_active_dialog(cx), "one question, not two");
        window.click(("status-card", WEB_01), cx)
    });
    wait_for_line(cx, handle, WEB_01, "首次连接，点击确认主机密钥").await;
    assert_eq!(
        provider
            .runs()
            .iter()
            .filter(|run| *run == "10.0.1.12")
            .count(),
        3
    );
}

#[gpui_kit::test]
async fn a_card_opens_its_hosts_details_and_escape_goes_back(cx: &mut TestAppContext) {
    let provider = FakeStatusProvider::with(&[("10.0.2.5", Script::NotLinux)]);
    let (handle, workspace) = open_status_workspace(cx, settings_store(), provider.clone());
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(DB_01)]),
    );
    wait_for_line(cx, handle, WEB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(
        cx,
        handle,
        DB_01,
        "暂不支持 FreeBSD 的监控，目前只支持 Linux 主机。",
    )
    .await;

    in_frame(cx, handle, |window, cx| {
        window.click(("status-card", WEB_01), cx)
    });
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-details").is_some());
        assert!(window.try_find("status-cards").is_none());
        // The busiest process first.
        assert!(window.try_find(("status-process", 812u64)).is_some());
        assert!(window.try_find("status-unit:backup.service").is_some());
        assert_eq!(window.find("status-kernel").label(), Some("6.1.0"));
    });
    // The details are read with the host whose details show.
    let read_details = || {
        provider
            .reads
            .lock()
            .unwrap()
            .iter()
            .any(|(address, details)| address == "10.0.1.12" && *details)
    };
    assert!(read_details());
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.status_tab().unwrap().read(cx).details(),
            Some(HostId(WEB_01))
        );
    });

    // Escape goes back to the cards.
    cx.simulate_keystrokes(handle.into(), "escape");
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-cards").is_some());
        assert!(window.try_find("status-details").is_none());
    });
    // A host that is not Linux has nothing to show, and no details.
    in_frame(cx, handle, |window, cx| {
        window.click(("status-card", DB_01), cx)
    });
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-cards").is_some());
    });
}

#[gpui_kit::test]
async fn a_ring_turns_over_on_every_card_and_stays_turned(cx: &mut TestAppContext) {
    let provider = FakeStatusProvider::with(&[]);
    let (handle, workspace) = open_status_workspace(cx, settings_store(), provider);
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(WEB_02)]),
    );
    wait_for_line(cx, handle, WEB_02, "在线 · 23 ms · 运行 3 天 2 小时").await;

    // A click on a ring turns it, not the card into its details.
    in_frame(cx, handle, |window, cx| {
        window.click(("status-ring-cpu", WEB_01), cx)
    });
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-cards").is_some());
        assert_eq!(
            window.find(("status-ring-load", WEB_01)).label(),
            Some("负载 13.0%")
        );
        assert!(window.try_find(("status-ring-load", WEB_02)).is_some());
        assert!(window.try_find(("status-ring-cpu", WEB_02)).is_none());
    });
    dispatch_from_workspace(cx, handle, FlipStatusRing(StatusRing::Memory));
    dispatch_from_workspace(cx, handle, FlipStatusRing(StatusRing::Disk));
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find(("status-ring-swap", WEB_01)).label(),
            Some("交换 50.0%")
        );
        assert_eq!(
            window.find(("status-ring-disk-busy", WEB_01)).label(),
            Some("I/O 12.0%")
        );
    });
    workspace.read_with(cx, |workspace, cx| {
        let rings = workspace.settings().read(cx).settings().status.rings;
        assert!(rings.load && rings.swap && rings.disk_busy);
    });
}

#[gpui_kit::test]
async fn status_opens_again_on_the_next_launch_and_reads_only_while_shown(cx: &mut TestAppContext) {
    let mut settings = settings_store();
    settings.update_unnotified(|settings| settings.status.open = true);
    let mut store = HostStore::seed();
    store.set_hosts_status_shown_unnotified(&[HostId(WEB_01)], true);
    let provider = FakeStatusProvider::with(&[]);
    let (handle, workspace) = open_workspace_with_settings_and_tester(
        cx,
        store,
        settings,
        Arc::new(FakeConnectionTester::default()),
    );
    workspace.update(cx, |workspace, cx| {
        workspace.set_status_provider(provider.clone(), cx)
    });
    settle(cx);
    // Behind the tabs that were in front: nothing is read until it shows.
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.status_tab().is_some());
    });
    assert!(provider.runs().is_empty());
    assert_eq!(phase(cx, &workspace, WEB_01), Some(Phase::Idle));

    dispatch_from_workspace(cx, handle, OpenStatus);
    wait_for_line(cx, handle, WEB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    assert_eq!(provider.runs(), ["10.0.1.12"]);

    // Another tab in front: the readings stop, the connection stays a while.
    let reads = provider.reads.lock().unwrap().len();
    dispatch_from_workspace(cx, handle, NewLocalTerminal);
    settle(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    settle(cx);
    assert_eq!(provider.reads.lock().unwrap().len(), reads);
    assert_eq!(phase(cx, &workspace, WEB_01), Some(Phase::Connected));
    assert_eq!(provider.stopped.load(Ordering::SeqCst), 0);
}

#[gpui_kit::test]
async fn hosts_are_chosen_for_status_in_its_picker(cx: &mut TestAppContext) {
    let mut store = HostStore::seed();
    let switch = store.insert_unnotified(HostDraft::telnet("交换机", "10.0.9.1", 23, None));
    let router = store.insert_unnotified(
        HostDraft::new(
            "路由器",
            "10.0.9.2",
            22,
            "admin",
            AuthKind::NoPassword,
            None,
        )
        .with_shell_only(true),
    );
    let provider = FakeStatusProvider::with(&[]);
    let (handle, workspace) = open_workspace_with_settings_and_tester(
        cx,
        store,
        settings_store(),
        Arc::new(FakeConnectionTester::default()),
    );
    workspace.update(cx, |workspace, cx| {
        workspace.set_status_provider(provider, cx)
    });
    dispatch_from_workspace(cx, handle, OpenStatus);
    dispatch_from_workspace(cx, handle, ChooseStatusHosts);
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("status-host-picker").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| {
        // Telnet and serial hosts, and network devices, are not offered.
        assert!(window.try_find(("status-pick", WEB_02)).is_some());
        assert!(window.try_find(("status-pick", switch.0)).is_none());
        assert!(window.try_find(("status-pick", router.0)).is_none());
        window.click(("status-pick", WEB_02), cx);
    });
    in_frame(cx, handle, |window, cx| {
        window.click("status-pick-commit", cx)
    });
    wait_for_line(cx, handle, WEB_02, "在线 · 23 ms · 运行 3 天 2 小时").await;
    workspace.read_with(cx, |workspace, cx| {
        let store = workspace.store().read(cx);
        let shown: Vec<_> = store.status_hosts().iter().map(|host| host.id).collect();
        assert_eq!(shown, [HostId(WEB_02)]);
    });

    // A terminal opened from a card is the host's like any other.
    dispatch_from_workspace(cx, handle, OpenTerminalFromStatus(HostId(WEB_02)));
    settle(cx);
    workspace.read_with(cx, |workspace, _| {
        assert!(matches!(
            workspace.active_tab(),
            Some(CenterTab::Terminal(_))
        ));
    });
}
