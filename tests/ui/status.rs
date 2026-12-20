//! 状态 (issue #220): the hosts put on it show as cards, read over
//! connections of the page's own; a host's question waits on its card; a
//! card opens the host's details; a host's GPUs and containers show under
//! its rings, and in its details.

use std::collections::HashMap;

use crate::support::*;
use shellrs::app::{
    AnswerStatusPrompt, ChooseStatusHosts, CloseStatus, FilterStatusHosts, FlipStatusRing,
    OpenStatus, OpenTerminalFromStatus, RemoveHostsFromStatus, SetStatusView, ShowHostsOnStatus,
    ShowStatusDetails, SortStatusContainers,
};
use shellrs::settings::{StatusGroupFilter, StatusView};
use shellrs::status::{
    ContainerOrder, HostReading, Phase, StatusCommand, StatusEvent, StatusRing, StatusTransport,
    StatusTransportProvider,
};
use shellrs_monitor::containers::{
    Container, ContainerHealth, ContainerState, ContainerStats, Containers,
};
use shellrs_monitor::gpu::{GpuStatus, parse as parse_gpu};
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
    /// Reads, with two GPUs, one in trouble, and Docker containers; its
    /// disk is not full, so only the GPU is an alert.
    Accelerated,
    /// Reads, with Docker containers and no GPU; its disk is not full.
    Docker,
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
                    let mut reading = reading(&self.address);
                    if matches!(self.script, Script::Accelerated | Script::Docker) {
                        let gib = 1 << 30;
                        reading.disks = Some(vec![DiskUsage {
                            mount: "/".into(),
                            total: 100 * gib,
                            used: 40 * gib,
                            available: 60 * gib,
                        }]);
                    }
                    let _ = events.send_blocking(StatusEvent::Reading(Arc::new(reading)));
                    if self.script == Script::Accelerated {
                        let _ = events.send_blocking(StatusEvent::Gpu(Some(Arc::new(gpu()))));
                    }
                    if matches!(self.script, Script::Accelerated | Script::Docker) {
                        let _ = events.send_blocking(StatusEvent::Containers(Some(Arc::new(
                            containers(details),
                        ))));
                    }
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

/// Two GPUs, the second with uncorrectable ECC errors.
fn gpu() -> GpuStatus {
    let output = "\
@@nvidia
0, GPU-2cce7924, NVIDIA H100 80GB HBM3, 00000000:18:00.0, 550.54.15, P0, 97, 62668, 81559, 71, 512.34, 700.00, [N/A], 0
1, GPU-5b2f0c1e, NVIDIA H100 80GB HBM3, 00000000:2A:00.0, 550.54.15, P8, 0, 1, 81559, 32, 69.10, 700.00, [N/A], 3
@@status 0
@@end
";
    GpuStatus {
        reading: parse_gpu(output),
        stopped: false,
        missing: 0,
    }
}

/// A Compose project's web and database, the database unhealthy; a cache;
/// a migration that crashed; an old container stopped as asked. What the
/// running ones take, while the details show.
fn containers(details: bool) -> Containers {
    let container = |id: &str, name: &str, state: ContainerState| Container {
        id: id.into(),
        name: name.into(),
        state,
        project: name.starts_with("shop").then(|| "shop".into()),
    };
    let mib = 1 << 20;
    let taken = |cpu: f64, memory: u64| ContainerStats {
        cpu: Some(cpu),
        memory: Some(memory),
        memory_limit: None,
        received: Some(1_200_000),
        sent: Some(64_000),
    };
    Containers {
        list: vec![
            container(
                "aaaaaaaaaaaa",
                "shop-web-1",
                ContainerState::Running(Some(ContainerHealth::Healthy)),
            ),
            container(
                "bbbbbbbbbbbb",
                "shop-db-1",
                ContainerState::Running(Some(ContainerHealth::Unhealthy)),
            ),
            container("cccccccccccc", "cache", ContainerState::Running(None)),
            container("dddddddddddd", "migrate", ContainerState::Exited(1)),
            container("eeeeeeeeeeee", "old", ContainerState::Exited(0)),
        ],
        stats: details.then(|| {
            HashMap::from([
                ("aaaaaaaaaaaa".to_owned(), taken(150., 512 * mib)),
                ("bbbbbbbbbbbb".to_owned(), taken(0.5, 1536 * mib)),
                ("cccccccccccc".to_owned(), taken(1., 2048 * mib)),
            ])
        }),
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

#[gpui_kit::test]
async fn a_hosts_gpus_and_containers_show_on_its_card_and_open_its_details_there(
    cx: &mut TestAppContext,
) {
    let provider = FakeStatusProvider::with(&[("10.0.1.12", Script::Accelerated)]);
    let (handle, _) = open_status_workspace(cx, settings_store(), provider.clone());
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(WEB_02)]),
    );
    wait_for_line(cx, handle, WEB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(cx, handle, WEB_02, "在线 · 23 ms · 运行 3 天 2 小时").await;
    settle(cx);
    in_frame(cx, handle, |window, _| {
        // A bar a GPU, the memory over both, the hottest; and what is wrong.
        assert_eq!(
            window.find(("status-card-gpu", WEB_01)).label(),
            Some("GPU ×2 · 显存 38% · 71 °C · GPU 1：3 个 ECC 不可纠正错误")
        );
        assert!(window.try_find(("status-card-gpu-bars", WEB_01)).is_some());
        // How many run, how many more are stopped, which are in trouble.
        assert_eq!(
            window.find(("status-card-containers", WEB_01)).label(),
            Some("容器 3 · 另有 1 个已停止 · shop-db-1：不健康 · migrate：退出码 1")
        );
        // A host without either has no such row.
        assert!(window.try_find(("status-card-gpu", WEB_02)).is_none());
        assert!(
            window
                .try_find(("status-card-containers", WEB_02))
                .is_none()
        );
        // The GPU in trouble is an alert; the containers' trouble is not,
        // nor is web-02's full disk counted twice.
        assert_eq!(
            window.find("status-summary-alerting").label(),
            Some("告警 2")
        );
    });

    // The GPUs part opens the details at the GPUs, scrolled there once
    // they are laid out.
    in_frame(cx, handle, |window, cx| {
        window.click(("status-card-gpu", WEB_01), cx)
    });
    settle(cx);
    in_frame(cx, handle, |_, _| {});
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-details").is_some());
        assert_eq!(
            window.find("status-gpu-about").label(),
            Some("NVIDIA H100 80GB HBM3 · 驱动 550.54.15")
        );
        assert_eq!(
            window.find(("status-gpu-device", 0u64)).label(),
            Some("GPU 0 · 97% · 61.2 / 80 GB · 71 °C")
        );
        assert_eq!(
            window.find(("status-gpu-problem", 0u64)).label(),
            Some("GPU 1：3 个 ECC 不可纠正错误")
        );
        let top = window.find("status-details").bounds().top();
        let section = window.find("status-gpu-section").bounds().top();
        assert!(
            (section - top).abs() < px(1.),
            "scrolled to the GPUs: {section:?} against {top:?}"
        );
    });

    // Back, and the containers part opens them, with what each takes.
    cx.simulate_keystrokes(handle.into(), "escape");
    settle(cx);
    in_frame(cx, handle, |window, cx| {
        window.click(("status-card-containers", WEB_01), cx)
    });
    settle(cx);
    let top = |window: &mut gpui_kit::Window, name: &str| {
        window
            .find(gpui_kit::SharedString::from(format!(
                "status-container:{name}"
            )))
            .bounds()
            .top()
    };
    in_frame(cx, handle, |window, _| {
        assert_eq!(
            window.find("status-containers-meta").label(),
            Some("运行 3 个 · 另有 1 个已停止")
        );
        // Stopped as asked: counted, not listed.
        assert!(window.try_find("status-container:old").is_none());
        assert_eq!(
            window.find("status-container:migrate").label(),
            Some("migrate：退出码 1")
        );
        // In trouble first, then the busiest.
        let order = ["shop-db-1", "migrate", "shop-web-1", "cache"].map(|name| top(window, name));
        assert!(order.is_sorted(), "{order:?}");
    });
    dispatch_from_workspace(cx, handle, SortStatusContainers(ContainerOrder::Memory));
    in_frame(cx, handle, |window, _| {
        let order = ["shop-db-1", "migrate", "cache", "shop-web-1"].map(|name| top(window, name));
        assert!(order.is_sorted(), "{order:?}");
    });
}

#[gpui_kit::test]
async fn a_hosts_containers_take_no_room_of_their_own_on_its_card(cx: &mut TestAppContext) {
    let provider = FakeStatusProvider::with(&[("10.0.1.12", Script::Docker)]);
    let (handle, _) = open_status_workspace(cx, settings_store(), provider);
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(WEB_02)]),
    );
    wait_for_line(cx, handle, WEB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(cx, handle, WEB_02, "在线 · 23 ms · 运行 3 天 2 小时").await;
    settle(cx);
    in_frame(cx, handle, |window, _| {
        // Under the load, beside the rings, and no taller than they are:
        // the card is as tall as a card without containers.
        let chip = window.find(("status-card-containers", WEB_01)).bounds();
        let ring = window.find(("status-ring-cpu", WEB_01)).bounds();
        let network = window.find(("status-card-network", WEB_01)).bounds();
        assert!(chip.top() >= network.top() && chip.bottom() <= network.bottom());
        assert!(
            network.size.height <= ring.size.height,
            "{network:?} against {ring:?}"
        );
        assert_eq!(
            window.find(("status-card", WEB_01)).bounds().size.height,
            window.find(("status-card", WEB_02)).bounds().size.height
        );
        assert!(window.try_find(("status-card-gpu-row", WEB_01)).is_none());
    });
}

#[gpui_kit::test]
async fn the_cards_run_on_under_tabs_of_their_groups(cx: &mut TestAppContext) {
    // web-01 in 生产, its disk full; staging-api in 测试, fine.
    let provider = FakeStatusProvider::with(&[("10.0.9.20", Script::Docker)]);
    let (handle, workspace) = open_status_workspace(cx, settings_store(), provider);
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(STAGING_API)]),
    );
    wait_for_line(cx, handle, WEB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(cx, handle, STAGING_API, "在线 · 23 ms · 运行 3 天 2 小时").await;
    let tab = |window: &mut gpui_kit::Window, index: usize| {
        window
            .within("status-group-tabs")
            .find(index)
            .label()
            .map(str::to_string)
    };
    in_frame(cx, handle, |window, _| {
        // 全部 first; a group's alerts told on its tab.
        assert_eq!(tab(window, 0).as_deref(), Some("全部，2 台 · 告警 1"));
        assert_eq!(tab(window, 1).as_deref(), Some("生产，1 台 · 告警 1"));
        assert_eq!(tab(window, 2).as_deref(), Some("测试，1 台"));
        // One grid, each card saying its group.
        assert_eq!(
            window.find(("status-card-group", WEB_01)).label(),
            Some("生产")
        );
        assert_eq!(
            window.find(("status-card-group", STAGING_API)).label(),
            Some("测试")
        );
        let (web, staging) = (
            window.find(("status-card", WEB_01)).bounds(),
            window.find(("status-card", STAGING_API)).bounds(),
        );
        assert_eq!(web.top(), staging.top(), "side by side, not a row a group");
    });

    // 测试 alone: its card, and the summary of it.
    in_frame(cx, handle, |window, cx| {
        window.within("status-group-tabs").click(2usize, cx)
    });
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(("status-card", WEB_01)).is_none());
        assert!(window.try_find(("status-card", STAGING_API)).is_some());
        assert!(
            window
                .try_find(("status-card-group", STAGING_API))
                .is_none()
        );
        assert_eq!(window.find("status-summary-online").label(), Some("在线 1"));
        assert!(window.try_find("status-summary-alerting").is_none());
    });
    let chosen = workspace.read_with(cx, |workspace, cx| {
        workspace
            .settings()
            .read(cx)
            .settings()
            .status
            .group
            .clone()
    });
    assert!(matches!(chosen, StatusGroupFilter::Group(_)));

    // Taken off the page, the group's tab goes, and all show again.
    dispatch_from_workspace(cx, handle, RemoveHostsFromStatus(vec![HostId(STAGING_API)]));
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-group-tabs").is_none());
        assert!(window.try_find(("status-card", WEB_01)).is_some());
        assert!(window.try_find(("status-card-group", WEB_01)).is_none());
    });
    dispatch_from_workspace(cx, handle, FilterStatusHosts(StatusGroupFilter::All));
}

#[gpui_kit::test]
async fn the_details_step_from_host_to_host_of_the_tab_chosen(cx: &mut TestAppContext) {
    // 生产: web-01, web-02, and db-01, which is not Linux; 测试: staging-api.
    let provider = FakeStatusProvider::with(&[("10.0.2.5", Script::NotLinux)]);
    let (handle, workspace) = open_status_workspace(cx, settings_store(), provider);
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![
            HostId(WEB_01),
            HostId(WEB_02),
            HostId(DB_01),
            HostId(STAGING_API),
        ]),
    );
    wait_for_line(cx, handle, WEB_02, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(cx, handle, STAGING_API, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(
        cx,
        handle,
        DB_01,
        "暂不支持 FreeBSD 的监控，目前只支持 Linux 主机。",
    )
    .await;
    // 生产 chosen, then web-01's details.
    in_frame(cx, handle, |window, cx| {
        window.within("status-group-tabs").click(1usize, cx)
    });
    in_frame(cx, handle, |window, cx| {
        window.click(("status-card", WEB_01), cx)
    });
    settle(cx);
    let details = |cx: &mut TestAppContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.status_tab().unwrap().read(cx).details()
        })
    };
    let position = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            window
                .find("status-details-position")
                .label()
                .map(str::to_string)
        })
    };
    assert_eq!(details(cx), Some(HostId(WEB_01)));
    assert_eq!(position(cx).as_deref(), Some("第 1 台，共 2 台"));

    // → to web-02; past it, db-01 has no details and staging-api is
    // under another tab, so → stays.
    cx.simulate_keystrokes(handle.into(), "right");
    settle(cx);
    assert_eq!(details(cx), Some(HostId(WEB_02)));
    assert_eq!(position(cx).as_deref(), Some("第 2 台，共 2 台"));
    cx.simulate_keystrokes(handle.into(), "right");
    settle(cx);
    assert_eq!(details(cx), Some(HostId(WEB_02)));
    in_frame(cx, handle, |window, _| {
        assert_eq!(window.find("status-details-title").label(), Some("web-02"));
    });

    // ← back; the title's menu goes straight to a host.
    cx.simulate_keystrokes(handle.into(), "left");
    settle(cx);
    assert_eq!(details(cx), Some(HostId(WEB_01)));
    dispatch_from_workspace(cx, handle, ShowStatusDetails(HostId(WEB_02)));
    settle(cx);
    assert_eq!(details(cx), Some(HostId(WEB_02)));
}

/// Where the row of each of these hosts is in the table, from the top.
fn rows_by_height(cx: &mut TestAppContext, handle: WindowHandle<Root>, hosts: &[u64]) -> Vec<u64> {
    in_frame(cx, handle, |window, _| {
        let mut rows: Vec<_> = hosts
            .iter()
            .map(|host| (window.find(("status-row", *host)).bounds().top(), *host))
            .collect();
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        rows.into_iter().map(|(_, host)| host).collect()
    })
}

#[gpui_kit::test]
async fn the_page_shows_its_hosts_in_sections_of_their_groups(cx: &mut TestAppContext) {
    // web-01 and db-01 in 生产, their disks full; staging-api in 测试, fine.
    let provider = FakeStatusProvider::with(&[("10.0.9.20", Script::Docker)]);
    let (handle, workspace) = open_status_workspace(cx, settings_store(), provider);
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(DB_01), HostId(STAGING_API)]),
    );
    wait_for_line(cx, handle, DB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(cx, handle, STAGING_API, "在线 · 23 ms · 运行 3 天 2 小时").await;
    // 测试 chosen on the tabs, which the grouped view has no use for.
    in_frame(cx, handle, |window, cx| {
        window.within("status-group-tabs").click(2usize, cx)
    });
    in_frame(cx, handle, |window, cx| {
        assert!(window.try_find(("status-section", 0usize)).is_none());
        // Icons alone, which still have their names.
        for (index, name) in ["紧凑", "分组", "表格"].into_iter().enumerate() {
            assert_eq!(window.within("status-view").find(index).label(), Some(name));
        }
        window.within("status-view").click(1usize, cx)
    });
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-group-tabs").is_none());
        let first = window.find(("status-section", 0usize));
        let second = window.find(("status-section", 1usize));
        assert_eq!(first.label(), Some("生产，2 台 · 告警 2"));
        assert_eq!(second.label(), Some("测试，1 台"));
        assert!(window.try_find(("status-section", 2usize)).is_none());
        // Each group's cards under its own heading, which says the group.
        let top = |host: u64| window.find(("status-card", host)).bounds().top();
        assert!(first.bounds().bottom() <= top(WEB_01));
        assert_eq!(top(WEB_01), top(DB_01));
        assert!(top(DB_01) < second.bounds().top());
        assert!(second.bounds().bottom() <= top(STAGING_API));
        assert!(window.try_find(("status-card-group", WEB_01)).is_none());
        // Everyone is counted.
        assert_eq!(window.find("status-summary-online").label(), Some("在线 3"));
    });

    // The details step through them all, section after section.
    dispatch_from_workspace(cx, handle, ShowStatusDetails(HostId(DB_01)));
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-view").is_none());
        assert_eq!(
            window.find("status-details-position").label(),
            Some("第 2 台，共 3 台")
        );
    });
    cx.simulate_keystrokes(handle.into(), "right");
    settle(cx);
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.status_tab().unwrap().read(cx).details(),
            Some(HostId(STAGING_API))
        );
        // Kept for the next launch.
        assert_eq!(
            workspace.settings().read(cx).settings().status.view,
            StatusView::Group
        );
    });

    // Back to the first view, the tab chosen there is as it was.
    cx.simulate_keystrokes(handle.into(), "escape");
    dispatch_from_workspace(cx, handle, SetStatusView(StatusView::Compact));
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(("status-section", 0usize)).is_none());
        assert!(window.try_find(("status-card", STAGING_API)).is_some());
        assert!(window.try_find(("status-card", WEB_01)).is_none());
    });
}

#[gpui_kit::test]
async fn the_page_shows_its_hosts_as_a_table_sorted_by_a_column(cx: &mut TestAppContext) {
    // web-02's disk is not full, and it has containers; db-01 has no
    // figures.
    let provider = FakeStatusProvider::with(&[
        ("10.0.1.13", Script::Docker),
        ("10.0.2.5", Script::NotLinux),
    ]);
    let (handle, workspace) = open_status_workspace(cx, settings_store(), provider.clone());
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![
            HostId(WEB_01),
            HostId(WEB_02),
            HostId(DB_01),
            HostId(STAGING_API),
        ]),
    );
    wait_for_line(cx, handle, WEB_01, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(cx, handle, WEB_02, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(cx, handle, STAGING_API, "在线 · 23 ms · 运行 3 天 2 小时").await;
    wait_for_line(
        cx,
        handle,
        DB_01,
        "暂不支持 FreeBSD 的监控，目前只支持 Linux 主机。",
    )
    .await;
    in_frame(cx, handle, |window, cx| {
        window.within("status-view").click(2usize, cx)
    });
    settle(cx);
    let all = [WEB_01, WEB_02, DB_01, STAGING_API];
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-cards").is_none());
        // The tabs stay.
        assert!(window.try_find("status-group-tabs").is_some());
        let row = window.find(("status-row", WEB_01));
        assert_eq!(
            row.label(),
            Some(
                "web-01, 生产, 在线, 23 ms, 42.0%, 0.52, 25.0%, 95.0%, 1.00 MB/s, 2.00 KB/s, \
                 3 天 2 小时"
            )
        );
        assert_eq!(
            window.find(("status-row", WEB_02)).label(),
            Some(
                "web-02, 生产, 在线, 23 ms, 42.0%, 0.52, 25.0%, 40.0%, 1.00 MB/s, 2.00 KB/s, \
                 容器 3, 3 天 2 小时"
            )
        );
        assert_eq!(
            window.find(("status-row", DB_01)).label(),
            Some("db-01, 生产, 暂不支持 FreeBSD 的监控，目前只支持 Linux 主机。")
        );
    });
    // As the host list has them, then by the disk: the fullest first, then
    // the emptiest; a host without figures last, either way round.
    assert_eq!(rows_by_height(cx, handle, &all), all);
    let sort = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, cx| {
            window.click("status-column:disk", cx)
        });
        settle(cx);
        rows_by_height(cx, handle, &all)
    };
    assert_eq!(sort(cx), [WEB_01, STAGING_API, WEB_02, DB_01]);
    assert_eq!(sort(cx), [WEB_02, WEB_01, STAGING_API, DB_01]);

    // A row opens its host's details, and ← → go through the rows as they
    // stand. The page has the keyboard.
    in_frame(cx, handle, |window, cx| {
        window.click(("status-row", WEB_02), cx)
    });
    settle(cx);
    let details = |cx: &mut TestAppContext| {
        workspace.read_with(cx, |workspace, cx| {
            workspace.status_tab().unwrap().read(cx).details()
        })
    };
    assert_eq!(details(cx), Some(HostId(WEB_02)));
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find("status-table").is_none());
        assert_eq!(
            window.find("status-details-position").label(),
            Some("第 1 台，共 3 台")
        );
    });
    cx.simulate_keystrokes(handle.into(), "right");
    settle(cx);
    assert_eq!(details(cx), Some(HostId(WEB_01)));
    cx.simulate_keystrokes(handle.into(), "escape");
    settle(cx);
    assert_eq!(details(cx), None);
    assert_eq!(
        rows_by_height(cx, handle, &all),
        [WEB_02, WEB_01, STAGING_API, DB_01]
    );
    // A host that is not Linux has no details here either.
    in_frame(cx, handle, |window, cx| {
        window.click(("status-row", DB_01), cx)
    });
    settle(cx);
    assert_eq!(details(cx), None);

    // A third click on the title is back to the host list's order; a tab
    // shows its hosts alone.
    assert_eq!(sort(cx), all);
    in_frame(cx, handle, |window, cx| {
        window.within("status-group-tabs").click(2usize, cx)
    });
    settle(cx);
    in_frame(cx, handle, |window, _| {
        assert!(window.try_find(("status-row", WEB_01)).is_none());
        assert_eq!(
            window.find(("status-row", STAGING_API)).label(),
            Some(
                "staging-api, 在线, 23 ms, 42.0%, 0.52, 25.0%, 95.0%, 1.00 MB/s, 2.00 KB/s, \
                 3 天 2 小时"
            )
        );
        // The tab says the group.
        assert!(window.try_find("status-column:group").is_none());
    });
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.settings().read(cx).settings().status.view,
            StatusView::Table
        );
    });
}

#[gpui_kit::test]
async fn a_row_of_the_table_asks_a_hosts_question(cx: &mut TestAppContext) {
    let provider = FakeStatusProvider::with(&[("10.0.1.12", Script::AsksTrust)]);
    let mut settings = settings_store();
    settings.update_unnotified(|settings| settings.status.view = StatusView::Table);
    let (handle, workspace) = open_status_workspace(cx, settings, provider);
    dispatch_from_workspace(
        cx,
        handle,
        ShowHostsOnStatus(vec![HostId(WEB_01), HostId(WEB_02)]),
    );
    let state = |cx: &mut TestAppContext| {
        in_frame(cx, handle, |window, _| {
            window
                .find(("status-row-state", WEB_01))
                .label()
                .map(str::to_string)
        })
    };
    for _ in 0..40 {
        settle(cx);
        if phase(cx, &workspace, WEB_01) == Some(Phase::Asking) {
            break;
        }
    }
    assert_eq!(state(cx).as_deref(), Some("首次连接，点击确认主机密钥"));
    in_frame(cx, handle, |window, cx| {
        window.click(("status-row", WEB_01), cx)
    });
    cx.wait_for(handle.into(), Duration::from_secs(2), |window, _| {
        window.try_find("ok").is_some()
    })
    .await;
    in_frame(cx, handle, |window, cx| window.click("ok", cx));
    for _ in 0..40 {
        settle(cx);
        if phase(cx, &workspace, WEB_01) == Some(Phase::Connected) {
            break;
        }
    }
    settle(cx);
    assert_eq!(state(cx).as_deref(), Some("在线"));
}
