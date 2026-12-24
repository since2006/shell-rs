//! The interface as the apps use it, against an SSH server in this process.

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use shellrs_hosts as hosts;
use shellrs_mobile::{
    ConnectError, Connection, ConnectionEvent, ConnectionsReading, ContainerCommand, Core,
    CoreConfig, CoreError, CredentialDraft, CredentialKind, Dependents, DockerBody, DockerField,
    DockerLabel, DockerObject, DockerReading, DockerRefusal, DockerRow, DockerSection, DockerUsage,
    DockerValue, EntryKind, FailureLink, GpuError, GpuHealth, GroupDraft, HistoryEntry,
    HistoryFile, HistoryReading, HistoryShell, HostAuth, HostDraft, HostProblem, HostProtocol,
    HostRefusal, HostRoute, HostStore, IoKind, KeyAlgorithm, KeyChange, KeyProblem, Keychain,
    KeychainError, LoadLevel, Login, LoginMethod, ProcessReader, ProcessReading, ProcessState,
    PromptKind, PromptReply, Route, SavedSecret, SecretChange, SecretProblem, SecretRef,
    ServiceCommand, ServiceKind, ServiceReading, ServiceState, SftpEvent, SnippetCategoryDraft,
    SnippetDraft, SocketOwners, SocketRole, SocketState, SshError, StatusOutcome, StatusParts,
    StatusReader, StoreError, StoreEvent, StoreFailure, TerminalEvent, TerminalOptions,
    TmuxReading, TmuxSession, TmuxUser, TransferPhase, TreeDrop, TreeNode, account_for,
    check_private_key, command_line_command, connections_command, connections_limit,
    docker_command, docker_control_command, docker_inspect_command, docker_logs_command,
    docker_patience_seconds, docker_refusal, docker_remove_command, end_process_command,
    end_process_refusal, gpu_command, history_command, is_tmux_name, parse_command_line,
    parse_connections, parse_docker, parse_docker_details, parse_gpu, parse_history,
    parse_service_status, parse_services, parse_tmux, processes_command, service_control_command,
    service_log_command, service_refusal, service_status_command, services_command,
    tmux_attach_typed, tmux_command, tmux_detach_command, tmux_kill_command, tmux_new_command,
    tmux_new_typed, tmux_refusal, tmux_rename_command, tmux_switch_command,
};
use shellrs_ssh::testing::{TEST_PASSWORD, TEST_USER, TestServer, closed_port, has_sftp_server};
use shellrs_ssh::{PROBE_COMMAND, WINDOWS_PROBE_COMMAND};

/// What the app's keychain holds, by account.
#[derive(Default)]
struct TestKeychain(Mutex<HashMap<String, String>>);

impl TestKeychain {
    fn get(&self, secret: SecretRef) -> Option<String> {
        self.0.lock().unwrap().get(&account_for(secret)).cloned()
    }

    fn set(&self, secret: SecretRef, value: &str) {
        self.0
            .lock()
            .unwrap()
            .insert(account_for(secret), value.into());
    }
}

impl Keychain for TestKeychain {
    fn available(&self) -> bool {
        true
    }

    fn get(&self, account: String) -> Result<Option<String>, KeychainError> {
        Ok(self.0.lock().unwrap().get(&account).cloned())
    }

    fn set(&self, account: String, value: String) -> Result<(), KeychainError> {
        self.0.lock().unwrap().insert(account, value);
        Ok(())
    }

    fn delete(&self, account: String) -> Result<(), KeychainError> {
        self.0.lock().unwrap().remove(&account);
        Ok(())
    }
}

fn config(data: &Path) -> CoreConfig {
    CoreConfig {
        data_dir: data.display().to_string(),
        device_name: "Test phone".into(),
        platform: "ios".into(),
        app_version: "0.0.0".into(),
    }
}

fn password_ref(port: u16) -> SecretRef {
    SecretRef::Password {
        user: TEST_USER.into(),
        host: "127.0.0.1".into(),
        port,
    }
}

fn login(port: u16) -> Login {
    Login {
        host: "127.0.0.1".into(),
        port,
        user: TEST_USER.into(),
        method: LoginMethod::Password,
        key_path: None,
        password: password_ref(port),
        route: Route::Direct,
    }
}

/// A core on a data folder of its own, with `password` saved for the
/// server at `port`.
fn core(data: &Path, port: u16, password: Option<&str>) -> Arc<Core> {
    let keychain = TestKeychain::default();
    if let Some(password) = password {
        keychain.set(password_ref(port), password);
    }
    Core::new(config(data), Arc::new(keychain)).unwrap()
}

/// `future`, or a failed test rather than a hung one.
async fn soon<T>(future: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(20), future)
        .await
        .expect("in time")
}

/// The connection's next event other than a latency reading.
async fn next(connection: &Connection) -> ConnectionEvent {
    loop {
        match soon(connection.next_event()).await.expect("an event") {
            ConnectionEvent::Latency { .. } => {}
            event => return event,
        }
    }
}

/// Log in, trusting the server's key when asked.
async fn connected(core: &Core, port: u16) -> Arc<Connection> {
    let connection = core.connect(login(port));
    loop {
        match next(&connection).await {
            ConnectionEvent::Prompt { prompt } => {
                assert!(matches!(prompt.kind, PromptKind::UnknownHost { .. }));
                connection.answer(prompt.id, PromptReply::TrustAndSave);
            }
            ConnectionEvent::Connected { .. } => return connection,
            event => panic!("{event:?}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_login_asks_about_the_key_and_reads_the_saved_password() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));

    let connection = core.connect(login(server.port));
    let ConnectionEvent::Prompt { prompt } = next(&connection).await else {
        panic!("asked about the key first");
    };
    let PromptKind::UnknownHost {
        host,
        port,
        fingerprint,
        ..
    } = &prompt.kind
    else {
        panic!("{prompt:?}");
    };
    assert_eq!((host.as_str(), *port), ("127.0.0.1", server.port));
    assert_eq!(prompt.jump_host, None);
    let trusted = fingerprint.clone();
    connection.answer(prompt.id, PromptReply::TrustAndSave);
    assert_eq!(
        next(&connection).await,
        ConnectionEvent::Connected {
            fingerprint: trusted.clone()
        }
    );
    assert!(data.path().join("known_hosts").exists());

    // Trusted now: straight in.
    let again = core.connect(login(server.port));
    assert_eq!(
        next(&again).await,
        ConnectionEvent::Connected {
            fingerprint: trusted
        }
    );

    connection.disconnect();
    assert_eq!(
        next(&connection).await,
        ConnectionEvent::Closed { failure: None }
    );
    assert_eq!(soon(connection.next_event()).await, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rejected_password_is_asked_for() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some("wrong"));

    let connection = core.connect(login(server.port));
    let mut asked = false;
    loop {
        match next(&connection).await {
            ConnectionEvent::Prompt { prompt } => match prompt.kind {
                PromptKind::UnknownHost { .. } => {
                    connection.answer(prompt.id, PromptReply::TrustAndSave)
                }
                PromptKind::Password { saved_rejected } => {
                    assert!(saved_rejected);
                    asked = true;
                    connection.answer(
                        prompt.id,
                        PromptReply::Answers {
                            answers: vec![TEST_PASSWORD.into()],
                        },
                    );
                }
                kind => panic!("{kind:?}"),
            },
            ConnectionEvent::Connected { .. } => break,
            event => panic!("{event:?}"),
        }
    }
    assert!(asked);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_closed_port_fails_typed_as_the_network() {
    let data = tempfile::tempdir().unwrap();
    let port = closed_port();
    let core = core(data.path(), port, None);

    let connection = core.connect(login(port));
    let ConnectionEvent::Closed {
        failure: Some(failure),
    } = next(&connection).await
    else {
        panic!("closed with a failure");
    };
    assert!(failure.network);
    assert_eq!(
        failure.links[0],
        FailureLink::Connect {
            error: ConnectError::Unreachable {
                host: "127.0.0.1".into(),
                port,
            }
        }
    );
    assert!(failure.links.iter().any(|link| matches!(
        link,
        FailureLink::Io {
            kind: IoKind::ConnectionRefused,
            ..
        }
    )));
    assert!(matches!(
        soon(connection.open_terminal(options())).await,
        Err(SshError::NotConnected)
    ));
}

fn options() -> TerminalOptions {
    TerminalOptions {
        term: "xterm-256color".into(),
        columns: 80,
        rows: 24,
        width: 0,
        height: 0,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_terminal_echoes_resizes_and_ends_with_its_shell() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));
    let connection = connected(&core, server.port).await;

    let terminal = soon(connection.open_terminal(options())).await.unwrap();
    terminal.write(b"hello ".to_vec()).unwrap();
    terminal.write("世界".as_bytes().to_vec()).unwrap();
    let mut echoed = Vec::new();
    while !echoed.ends_with("世界".as_bytes()) {
        match soon(terminal.next_event()).await {
            Some(TerminalEvent::Output { bytes }) => echoed.extend(bytes),
            event => panic!("{event:?}"),
        }
    }
    assert_eq!(echoed, "hello 世界".as_bytes());
    // The shell started on a terminal of the size asked for.
    assert_eq!(server.seen().size, Some((80, 24)));

    terminal.resize(120, 40, 0, 0).unwrap();
    soon(async {
        while server.seen().size != Some((120, 40)) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;

    terminal.write(b"exit\n".to_vec()).unwrap();
    assert_eq!(
        soon(terminal.next_event()).await,
        Some(TerminalEvent::Exited {
            code: Some(3),
            signal: None
        })
    );
    assert_eq!(soon(terminal.next_event()).await, None);
    assert!(matches!(
        terminal.write(b"late".to_vec()),
        Err(SshError::Closed)
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_the_connection_ends_its_terminals_quietly() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));
    let connection = connected(&core, server.port).await;
    let terminal = soon(connection.open_terminal(options())).await.unwrap();

    connection.disconnect();
    assert_eq!(soon(terminal.next_event()).await, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ending_a_terminal_leaves_its_connection() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));
    let connection = connected(&core, server.port).await;
    let terminal = soon(connection.open_terminal(options())).await.unwrap();

    // A call waiting on it holds it, as one from Swift or Kotlin does:
    // ending it gets through all the same.
    let waiting = tokio::spawn({
        let terminal = terminal.clone();
        async move { terminal.next_event().await }
    });
    terminal.end();
    assert_eq!(soon(waiting).await.unwrap(), None);

    let output = soon(connection.exec("uptime".into())).await.unwrap();
    assert_eq!(output.stdout, b"uptime\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn commands_run_beside_and_the_connection_answers_a_check() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));
    let connection = connected(&core, server.port).await;

    let output = soon(connection.exec("uptime".into())).await.unwrap();
    assert_eq!(output.stdout, b"uptime\n");
    let slow = soon(connection.exec_within("docker stop web".into(), 120)).await;
    assert_eq!(slow.unwrap().stdout, b"docker stop web\n");
    assert_eq!(server.seen().commands, ["uptime", "docker stop web"]);
    soon(connection.check_alive()).await.unwrap();

    connection.disconnect();
    assert_eq!(
        next(&connection).await,
        ConnectionEvent::Closed { failure: None }
    );
    assert!(matches!(
        soon(connection.check_alive()).await,
        Err(SshError::NotConnected)
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_data_folder_has_one_core() {
    let data = tempfile::tempdir().unwrap();
    let first = core(data.path(), 22, None);
    assert!(matches!(
        Core::new(config(data.path()), Arc::new(TestKeychain::default())),
        Err(CoreError::DataFolderInUse)
    ));
    drop(first);
    Core::new(config(data.path()), Arc::new(TestKeychain::default())).unwrap();
}

/// The session's events until the transfer is over.
async fn transferred(session: &shellrs_mobile::SftpSession) -> Vec<SftpEvent> {
    let mut events = Vec::new();
    loop {
        let event = soon(session.next_event()).await.expect("an event");
        let idle = event == SftpEvent::Idle;
        events.push(event);
        if idle {
            return events;
        }
    }
}

fn completed(events: &[SftpEvent]) -> bool {
    events.iter().any(|event| {
        matches!(event, SftpEvent::Progress { progress }
            if progress.phase == TransferPhase::Completed && progress.failed == 0)
    })
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sftp_lists_changes_and_transfers_on_the_same_connection() {
    if !has_sftp_server() {
        eprintln!("skipped: no OpenSSH sftp-server on this machine");
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let remote = data.path().join("remote");
    let local = data.path().join("local");
    std::fs::create_dir_all(&remote).unwrap();
    std::fs::create_dir_all(&local).unwrap();
    let server = TestServer::start(remote.clone()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));
    let connection = connected(&core, server.port).await;

    let session = soon(connection.open_sftp()).await.unwrap();
    let home = session.home();
    assert_eq!(
        Path::new(&home).canonicalize().unwrap(),
        remote.canonicalize().unwrap()
    );

    let source = local.join("文件.txt");
    std::fs::write(&source, b"contents").unwrap();
    session
        .upload(vec![source.display().to_string()], home.clone())
        .unwrap();
    assert!(completed(&transferred(&session).await));
    assert_eq!(std::fs::read(remote.join("文件.txt")).unwrap(), b"contents");

    soon(session.create_directory(format!("{home}/目录")))
        .await
        .unwrap();
    soon(session.rename(format!("{home}/文件.txt"), format!("{home}/目录/改名.txt")))
        .await
        .unwrap();
    let listing = soon(session.list(format!("{home}/目录"))).await.unwrap();
    let names: Vec<_> = listing
        .entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.kind, entry.size))
        .collect();
    assert_eq!(names, [("改名.txt", EntryKind::File, 8)]);

    let back = local.join("back");
    std::fs::create_dir(&back).unwrap();
    session
        .download(
            vec![format!("{home}/目录/改名.txt")],
            back.display().to_string(),
        )
        .unwrap();
    assert!(completed(&transferred(&session).await));
    assert_eq!(std::fs::read(back.join("改名.txt")).unwrap(), b"contents");

    soon(session.delete(vec![format!("{home}/目录")]))
        .await
        .unwrap();
    assert!(!remote.join("目录").exists());
    let Err(SshError::Failed { failure }) = soon(session.list(format!("{home}/目录"))).await
    else {
        panic!("listing a deleted folder fails");
    };
    assert!(!failure.network);

    // The terminal shares the connection the session is on.
    soon(connection.open_terminal(options())).await.unwrap();
    session.end();
    assert_eq!(soon(session.next_event()).await, None);
}

/// `check` holding, or a failed test rather than a hung one.
async fn until(mut check: impl FnMut() -> bool) {
    soon(async {
        while !check() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
}

fn host(name: &str, address: &str) -> HostDraft {
    HostDraft {
        name: name.into(),
        protocol: HostProtocol::Ssh,
        address: address.into(),
        port: 22,
        user: "root".into(),
        auth: HostAuth::Password,
        route: HostRoute::Direct,
        group: None,
        notes: String::new(),
    }
}

fn password_of(address: &str) -> SecretRef {
    SecretRef::Password {
        user: "root".into(),
        host: address.into(),
        port: 22,
    }
}

fn set(value: &str) -> SecretChange {
    SecretChange::Set {
        value: value.into(),
    }
}

/// A core with `keychain`, on `data`.
fn core_with(data: &Path, keychain: &Arc<TestKeychain>) -> Arc<Core> {
    Core::new(config(data), keychain.clone()).unwrap()
}

/// The store's events until `wanted` comes.
async fn event(store: &HostStore, wanted: impl Fn(&StoreEvent) -> bool) -> StoreEvent {
    loop {
        let event = soon(store.next_event()).await.expect("an event");
        if wanted(&event) {
            return event;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hosts_and_their_passwords_are_kept_as_the_desktop_keeps_them() {
    let data = tempfile::tempdir().unwrap();
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();

    let group = store
        .add_group(GroupDraft {
            name: " 生产 ".into(),
            parent: None,
        })
        .unwrap();
    let draft = HostDraft {
        group: Some(group),
        ..host("", "10.0.0.1")
    };
    let id = soon(store.add_host(draft, set("hunter2"), SecretChange::Keep))
        .await
        .unwrap();
    // In the keychain by the time it returns, under the desktop's account.
    assert_eq!(
        keychain.get(password_of("10.0.0.1")).as_deref(),
        Some("hunter2")
    );
    assert_eq!(soon(store.next_event()).await, Some(StoreEvent::Changed));
    let saved = store.host(id).unwrap();
    assert_eq!(
        (saved.name.as_str(), saved.group, saved.auth),
        ("10.0.0.1", Some(group), HostAuth::Password)
    );
    assert_eq!(store.groups()[0].name, "生产");
    assert_eq!(
        soon(store.saved_secret(SavedSecret::HostPassword { host: id }))
            .await
            .unwrap()
            .as_deref(),
        Some("hunter2")
    );

    // Moved to another address, its password left as it is goes along.
    let moved = HostDraft {
        group: Some(group),
        ..host("web", "10.0.0.2")
    };
    soon(store.update_host(id, moved, SecretChange::Keep, SecretChange::Keep))
        .await
        .unwrap();
    assert_eq!(
        keychain.get(password_of("10.0.0.2")).as_deref(),
        Some("hunter2")
    );
    assert_eq!(keychain.get(password_of("10.0.0.1")), None);

    let copy = store.duplicate_host(id, "web copy".into()).unwrap();
    assert!(store.move_node(TreeNode::Host { id: copy }, TreeDrop::Top));
    assert_eq!(store.host(copy).unwrap().group, None);

    // All of it there when the app starts again.
    drop(store);
    drop(core);
    let core = core_with(data.path(), &keychain);
    let store = core.store();
    let names: Vec<_> = store
        .hosts()
        .into_iter()
        .map(|host| (host.name, host.address, host.group, host.public_id))
        .collect();
    assert_eq!(
        names,
        [
            (
                "web".into(),
                "10.0.0.2".into(),
                Some(group),
                saved.public_id.clone()
            ),
            (
                "web copy".into(),
                "10.0.0.2".into(),
                None,
                store.host(copy).unwrap().public_id
            ),
        ]
    );
    assert_ne!(names[1].3, saved.public_id);

    // Deleting the group deletes the host in it, and its password with it
    // once no host uses it.
    store.delete_host(copy).unwrap();
    assert_eq!(store.delete_group(group).unwrap(), [id]);
    assert!(store.hosts().is_empty());
    until(|| keychain.get(password_of("10.0.0.2")).is_none()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_store_says_what_is_wrong_and_changes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();
    let keep = || SecretChange::Keep;
    let add = |draft: HostDraft| store.add_host(draft, keep(), keep());

    assert!(matches!(
        soon(add(host("web", " "))).await,
        Err(StoreError::Host {
            problem: HostProblem::Address
        })
    ));
    assert!(matches!(
        soon(add(HostDraft {
            group: Some(99),
            ..host("web", "10.0.0.1")
        }))
        .await,
        Err(StoreError::GroupNotFound)
    ));
    assert!(matches!(
        soon(add(HostDraft {
            auth: HostAuth::Credential { id: 99 },
            ..host("web", "10.0.0.1")
        }))
        .await,
        Err(StoreError::CredentialNotFound)
    ));
    assert!(matches!(
        soon(add(HostDraft {
            route: HostRoute::Jump {
                hosts: vec![Some(99)]
            },
            ..host("web", "10.0.0.1")
        }))
        .await,
        Err(StoreError::JumpHostNotFound)
    ));
    assert!(store.hosts().is_empty());

    let bastion = soon(add(host("bastion", "10.0.0.1"))).await.unwrap();
    let behind = HostDraft {
        route: HostRoute::Jump {
            hosts: vec![Some(bastion)],
        },
        ..host("db", "10.0.0.2")
    };
    let db = soon(add(behind.clone())).await.unwrap();
    assert!(matches!(
        soon(store.update_host(
            db,
            HostDraft {
                route: HostRoute::Jump {
                    hosts: vec![Some(db)]
                },
                ..behind
            },
            keep(),
            keep()
        ))
        .await,
        Err(StoreError::JumpThroughItself)
    ));
    // Another host goes through it: it stays an SSH host.
    let telnet = HostDraft {
        protocol: HostProtocol::Telnet {
            user_prompt: String::new(),
            password_prompt: String::new(),
        },
        port: 23,
        ..host("bastion", "10.0.0.1")
    };
    assert!(matches!(
        soon(store.update_host(bastion, telnet, keep(), keep())).await,
        Err(StoreError::HasDependents)
    ));
    assert_eq!(store.host(bastion).unwrap().protocol, HostProtocol::Ssh);

    let top = store
        .add_group(GroupDraft {
            name: "top".into(),
            parent: None,
        })
        .unwrap();
    let inner = store
        .add_group(GroupDraft {
            name: "inner".into(),
            parent: Some(top),
        })
        .unwrap();
    assert!(matches!(
        store.add_group(GroupDraft {
            name: " ".into(),
            parent: None
        }),
        Err(StoreError::GroupName)
    ));
    assert!(matches!(
        store.update_group(
            top,
            GroupDraft {
                name: "top".into(),
                parent: Some(inner)
            }
        ),
        Err(StoreError::GroupIntoItself)
    ));
    assert!(matches!(store.delete_host(99), Err(StoreError::NotFound)));
    assert!(matches!(core.connect_host(99), Err(StoreError::NotFound)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn key_credentials_keep_their_keys_in_the_data_folder() {
    let data = tempfile::tempdir().unwrap();
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();

    let key = soon(store.generate_key(KeyAlgorithm::Ed25519))
        .await
        .unwrap();
    let public = key.public_key("phone".into());
    assert!(public.starts_with("ssh-ed25519 "), "{public}");
    let draft = CredentialDraft {
        name: "phone".into(),
        kind: CredentialKind::Key,
        user: "deploy".into(),
    };
    let id = soon(store.add_credential(
        draft.clone(),
        KeyChange::Generated {
            key,
            passphrase: Some("open sesame".into()),
        },
        SecretChange::Keep,
    ))
    .await
    .unwrap();

    let kept: Vec<_> = std::fs::read_dir(data.path().join("keys"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    let [path] = kept.as_slice() else {
        panic!("one key file: {kept:?}");
    };
    let passphrase = SecretRef::Passphrase {
        key_path: path.display().to_string(),
    };
    assert_eq!(
        keychain.get(passphrase.clone()).as_deref(),
        Some("open sesame")
    );
    let text = std::fs::read_to_string(path).unwrap();
    assert!(check_private_key(text.clone()).unwrap().encrypted);
    let shown = soon(store.public_key(id)).await.unwrap();
    assert_eq!(
        shown.split(' ').take(2).collect::<Vec<_>>(),
        public.split(' ').take(2).collect::<Vec<_>>()
    );

    // A pasted key: a public one is no use.
    assert!(matches!(
        check_private_key(public.clone()),
        Err(KeyProblem::PublicKey)
    ));
    assert!(matches!(
        soon(store.update_credential(
            id,
            draft.clone(),
            KeyChange::Text {
                text: public,
                passphrase: None
            },
            SecretChange::Keep
        ))
        .await,
        Err(StoreError::Key {
            problem: KeyProblem::PublicKey
        })
    ));

    // A host using it logs in as its user.
    let using = HostDraft {
        auth: HostAuth::Credential { id },
        user: String::new(),
        ..host("app", "10.0.0.3")
    };
    let app = soon(store.add_host(using, SecretChange::Keep, SecretChange::Keep))
        .await
        .unwrap();
    assert_eq!(store.host(app).unwrap().user, "deploy");
    assert_eq!(store.hosts_using(id), [app]);

    // Deleted, its hosts log in on their own; its key file and the
    // passphrase go.
    assert_eq!(store.delete_credential(id).unwrap(), [app]);
    assert_eq!(store.host(app).unwrap().auth, HostAuth::NoPassword);
    assert!(!path.exists());
    until(|| keychain.get(passphrase.clone()).is_none()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_saved_host_connects_and_goes_to_the_front_of_the_recent_ones() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();
    let draft = HostDraft {
        port: server.port,
        user: TEST_USER.into(),
        ..host("test", "127.0.0.1")
    };
    let id = soon(store.add_host(draft, set(TEST_PASSWORD), SecretChange::Keep))
        .await
        .unwrap();
    assert!(store.recent_hosts().is_empty());

    let connection = core.connect_host(id).unwrap();
    loop {
        match next(&connection).await {
            ConnectionEvent::Prompt { prompt } => {
                assert!(matches!(prompt.kind, PromptKind::UnknownHost { .. }));
                connection.answer(prompt.id, PromptReply::TrustAndSave);
            }
            ConnectionEvent::Connected { .. } => break,
            event => panic!("{event:?}"),
        }
    }
    until(|| store.recent_hosts().first().map(|host| host.id) == Some(id)).await;
    // The server answers neither step of the probe as a system would: the
    // host keeps the mark it had.
    until(|| server.seen().commands == [PROBE_COMMAND, WINDOWS_PROBE_COMMAND]).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(store.host(id).unwrap().os, None);

    let telnet = HostDraft {
        protocol: HostProtocol::Telnet {
            user_prompt: String::new(),
            password_prompt: String::new(),
        },
        port: 23,
        ..host("switch", "10.0.0.9")
    };
    let telnet = soon(store.add_host(telnet, SecretChange::Keep, SecretChange::Keep))
        .await
        .unwrap();
    assert!(matches!(core.connect_host(telnet), Err(StoreError::NotSsh)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_saved_host_is_asked_what_system_it_runs_on() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    server.reply(
        PROBE_COMMAND,
        "Linux\nNAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n",
    );
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();
    let draft = HostDraft {
        port: server.port,
        user: TEST_USER.into(),
        ..host("test", "127.0.0.1")
    };
    let id = soon(store.add_host(draft, set(TEST_PASSWORD), SecretChange::Keep))
        .await
        .unwrap();
    assert_eq!(store.host(id).unwrap().os, None);

    let connection = core.connect_host(id).unwrap();
    loop {
        match next(&connection).await {
            ConnectionEvent::Prompt { prompt } => {
                connection.answer(prompt.id, PromptReply::TrustAndSave);
            }
            ConnectionEvent::Connected { .. } => break,
            event => panic!("{event:?}"),
        }
    }
    until(|| store.host(id).unwrap().os.is_some()).await;
    let os = store.host(id).unwrap().os.unwrap();
    assert_eq!((os.key.as_str(), os.name.as_str()), ("ubuntu", "Ubuntu"));
    assert_eq!(server.seen().commands, [PROBE_COMMAND]);
}

/// A keychain that is locked.
struct Locked;

impl Keychain for Locked {
    fn available(&self) -> bool {
        false
    }

    fn get(&self, _: String) -> Result<Option<String>, KeychainError> {
        Err(KeychainError::Unavailable)
    }

    fn set(&self, _: String, _: String) -> Result<(), KeychainError> {
        Err(KeychainError::Unavailable)
    }

    fn delete(&self, _: String) -> Result<(), KeychainError> {
        Err(KeychainError::Unavailable)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_password_the_keychain_did_not_take_is_said_and_the_host_kept() {
    let data = tempfile::tempdir().unwrap();
    let core = Core::new(config(data.path()), Arc::new(Locked)).unwrap();
    let store = core.store();
    let id = soon(store.add_host(host("web", "10.0.0.1"), set("hunter2"), SecretChange::Keep))
        .await
        .unwrap();
    assert!(store.host(id).is_some());
    let failed = event(&store, |event| matches!(event, StoreEvent::Failed { .. })).await;
    assert_eq!(
        failed,
        StoreEvent::Failed {
            failure: StoreFailure::Secret {
                secret: password_of("10.0.0.1"),
                writing: true,
                problem: SecretProblem::Unavailable,
            }
        }
    );
    assert!(matches!(
        soon(store.saved_secret(SavedSecret::HostPassword { host: id })).await,
        Err(StoreError::Secret {
            problem: SecretProblem::Unavailable
        })
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_says_what_goes_with_a_host_or_a_group() {
    let data = tempfile::tempdir().unwrap();
    // What only the desktop makes: a port forward, and a serial host the
    // app never lists.
    {
        let database = hosts::HostDatabase::open(&data.path().join("shellrs.db")).unwrap();
        let mut saved = hosts::HostData::load(database).unwrap();
        let group = saved.insert_group(hosts::GroupDraft::new("生产", None));
        let inner = saved.insert_group(hosts::GroupDraft::new("数据库", Some(group)));
        let web = saved.insert(hosts::HostDraft::new(
            "web",
            "10.0.0.1",
            22,
            "root",
            hosts::AuthKind::Password,
            Some(group),
        ));
        saved.insert(hosts::HostDraft::serial(
            "console",
            "/dev/ttyUSB0",
            hosts::SerialSettings::default(),
            Some(inner),
        ));
        let endpoint = |port| hosts::ForwardEndpoint::new("127.0.0.1", port);
        saved
            .insert_forward(hosts::ForwardDraft::new(
                hosts::ForwardKind::Local,
                web,
                endpoint(8080),
                Some(endpoint(80)),
            ))
            .unwrap();
    }
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();
    let web = store.hosts()[0].id;
    let group = store.groups()[0].id;
    // A host outside the group that jumps through the one in it.
    let jumping = HostDraft {
        route: HostRoute::Jump {
            hosts: vec![Some(web)],
        },
        ..host("app", "10.0.0.2")
    };
    soon(store.add_host(jumping, SecretChange::Keep, SecretChange::Keep))
        .await
        .unwrap();

    let both = Dependents {
        forwards: 1,
        jump_users: 1,
        ..Dependents::default()
    };
    assert_eq!(store.dependents(TreeNode::Host { id: web }), both);
    assert_eq!(
        store.dependents(TreeNode::Group { id: group }),
        Dependents {
            hosts: 2,
            subgroups: 1,
            ..both
        }
    );
    assert_eq!(
        store.dependents(TreeNode::Host { id: 999 }),
        Dependents::default()
    );
}

/// Log in on `connection`, trusting the server's key and typing
/// `password` when asked; whether a password was asked for.
async fn logged_in(connection: &Connection, password: &str) -> bool {
    let mut asked = false;
    loop {
        match next(connection).await {
            ConnectionEvent::Prompt { prompt } => match prompt.kind {
                PromptKind::UnknownHost { .. } => {
                    connection.answer(prompt.id, PromptReply::TrustAndSave)
                }
                PromptKind::Password { .. } => {
                    asked = true;
                    connection.answer(
                        prompt.id,
                        PromptReply::Answers {
                            answers: vec![password.into()],
                        },
                    );
                }
                kind => panic!("{kind:?}"),
            },
            ConnectionEvent::Connected { .. } => return asked,
            event => panic!("{event:?}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_form_is_tried_without_saving_anything() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();
    let draft = HostDraft {
        port: server.port,
        user: TEST_USER.into(),
        ..host("test", "127.0.0.1")
    };

    // The password typed in the form, in memory only.
    let connection = core
        .test_host(None, draft.clone(), Some(TEST_PASSWORD.into()))
        .unwrap();
    assert!(!logged_in(&connection, "never asked").await);
    connection.disconnect();
    assert_eq!(
        next(&connection).await,
        ConnectionEvent::Closed { failure: None }
    );
    assert!(store.hosts().is_empty());
    assert!(store.recent_hosts().is_empty());
    assert!(keychain.0.lock().unwrap().is_empty());
    assert!(server.seen().commands.is_empty(), "no mark asked for");

    // None typed: asked for, as a host with no saved password is.
    let connection = core.test_host(None, draft.clone(), None).unwrap();
    assert!(logged_in(&connection, TEST_PASSWORD).await);
    connection.disconnect();

    // A saved host's form, changed or not, leaves the host as it was.
    let id = soon(store.add_host(draft.clone(), SecretChange::Keep, SecretChange::Keep))
        .await
        .unwrap();
    let saved = store.host(id).unwrap();
    let renamed = HostDraft {
        name: "renamed".into(),
        ..draft.clone()
    };
    let connection = core
        .test_host(Some(id), renamed, Some(TEST_PASSWORD.into()))
        .unwrap();
    assert!(!logged_in(&connection, "never asked").await);
    connection.disconnect();
    assert_eq!(store.host(id).unwrap(), saved);
    assert!(store.recent_hosts().is_empty());
    assert!(keychain.0.lock().unwrap().is_empty());

    // Checked as saving would check it.
    assert!(matches!(
        core.test_host(None, host("web", " "), None),
        Err(StoreError::Host {
            problem: HostProblem::Address
        })
    ));
    assert!(matches!(
        core.test_host(Some(999), draft.clone(), None),
        Err(StoreError::NotFound)
    ));
    let telnet = HostDraft {
        protocol: HostProtocol::Telnet {
            user_prompt: String::new(),
            password_prompt: String::new(),
        },
        port: 23,
        ..host("switch", "10.0.0.9")
    };
    assert!(matches!(
        core.test_host(None, telnet, None),
        Err(StoreError::NotSsh)
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watching_a_saved_host_leaves_the_recent_ones_and_its_mark() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();
    let draft = HostDraft {
        port: server.port,
        user: TEST_USER.into(),
        ..host("test", "127.0.0.1")
    };
    let id = soon(store.add_host(draft, set(TEST_PASSWORD), SecretChange::Keep))
        .await
        .unwrap();

    let connection = core.watch_host(id).unwrap();
    assert!(!logged_in(&connection, "never asked").await);
    // The test server prints the command it was given.
    let output = soon(connection.exec("uptime".into())).await.unwrap();
    assert_eq!(output.stdout, b"uptime\n");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(store.recent_hosts().is_empty());
    assert_eq!(server.seen().commands, ["uptime"], "no mark asked for");
    assert!(matches!(core.watch_host(999), Err(StoreError::NotFound)));
}

/// What a one-core Debian host answers 状态's readings, its CPU counters
/// and php-fpm's CPU time set by each: `{busy}` and `{idle}` ticks.
const STATUS: &str = "\
@@host
web-01
@@arch
x86_64
@@os
Debian GNU/Linux 12 (bookworm)
@@kernel
6.1.0-18-amd64
@@cpu
model name\t: AMD EPYC-Milan Processor
@@page
4096
@@uptime
5359162.33 5293480.12
@@loadavg
0.15 0.10 0.05 2/180 4242
@@stat
cpu  {busy} 0 0 {idle} 0 0 0 0 0 0
cpu0 {busy} 0 0 {idle} 0 0 0 0 0 0
@@memory
MemTotal:         996608 kB
MemFree:          120000 kB
MemAvailable:     565480 kB
Buffers:           40000 kB
Cached:           400000 kB
SwapTotal:             0 kB
SwapFree:              0 kB
@@net
    lo: 10 1 0 0 0 0 0 0 10 1 0 0 0 0 0 0
  eth0: 987654321 1000 0 0 0 0 0 0 123456789 900 0 0 0 0 0 0
@@route
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000
@@diskstats
@@df
Filesystem     1024-blocks    Used Available Capacity Mounted on
/dev/vda1          9656904 3240180   5994708      36% /
tmpfs                99664     560     99104       1% /run
@@users
33 www-data
@@processes
33 4242 (php-fpm) R 1 4242 4242 0 -1 4194560 0 0 0 0 {busy} 0 0 0 20 0 3 0 900 1000 5000 0
";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn status_reads_a_host_over_its_connection() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));
    let connection = connected(&core, server.port).await;
    let reader = StatusReader::new();
    reader.set_details(true);

    // Runs what the reader asks for, and hands it what that printed.
    let read = async |now_ms: u64, busy: u64, idle: u64| {
        let request = reader.request(now_ms);
        let output = STATUS
            .replace("{busy}", &busy.to_string())
            .replace("{idle}", &idle.to_string());
        server.reply(&request.command, &output);
        let output = soon(connection.exec(request.command)).await.unwrap();
        assert_eq!(
            reader.read(request.parts, output.stdout, now_ms),
            StatusOutcome::Read
        );
        request.parts
    };
    let first = read(1_000, 100, 900).await;
    assert_eq!(
        first,
        StatusParts {
            system: true,
            disks: true,
            details: true,
            services: true,
        }
    );
    let status = reader.status();
    let system = status.system.expect("asked for");
    assert_eq!(
        (system.host_name.as_str(), system.kernel.as_str()),
        ("web-01", "6.1.0-18-amd64")
    );
    let disks = status.disks.expect("asked for");
    assert_eq!(disks.len(), 1, "tmpfs is no disk");
    assert!((disks[0].percent - 35.09).abs() < 0.01);
    // Rates need a reading before; there is none, and no systemd either.
    assert_eq!(status.snapshot.expect("read").cpu, None);
    assert_eq!(status.failed_units, None);

    // Three seconds on: the load and the details only.
    let second = read(4_000, 125, 975).await;
    assert!(!second.system && !second.disks && second.details);
    let status = reader.status();
    let snapshot = status.snapshot.expect("read");
    assert_eq!(snapshot.cpu.map(|cpu| cpu.total), Some(25.));
    assert_eq!(snapshot.memory.used, (996608 - 565480) * 1024);
    let main = snapshot.main_interface.expect("eth0 has the default route");
    assert_eq!(main.name, "eth0");
    // 987654321 bytes in, both readings.
    assert_eq!(main.received, Some(0.));
    assert_eq!(snapshot.load.map(|load| load.tasks), Some(Some(180)));
    let process = &snapshot.processes.expect("with the details")[0];
    assert_eq!(
        (process.pid, process.user.as_deref(), process.state),
        (4242, Some("www-data"), ProcessState::Running)
    );
    // 25 of the 100 ticks the machine counted, on its one core.
    assert_eq!(process.cpu, Some(25.));
    assert_eq!(process.memory, 5000 * 4096);
    let history: Vec<u64> = status.history.iter().map(|point| point.at_ms).collect();
    assert_eq!(history, [1_000, 4_000]);

    // A new connection reads the system again; what was read stays.
    reader.reset();
    assert!(reader.request(5_000).parts.system);
    assert!(reader.status().system.is_some());
    assert!(reader.status().history.is_empty());
}

#[test]
fn status_says_when_a_host_is_not_linux() {
    let reader = StatusReader::new();
    let request = reader.request(0);
    assert_eq!(
        reader.read(request.parts, b"@@unsupported\nDarwin\n".to_vec(), 0),
        StatusOutcome::Unsupported {
            system: Some("Darwin".into())
        }
    );
    assert_eq!(reader.status().snapshot, None);
}

fn snippet(name: &str, command: &str, category: Option<u64>) -> SnippetDraft {
    SnippetDraft {
        name: name.into(),
        command: command.into(),
        category,
        run_on_click: false,
    }
}

fn category(name: &str, parent: Option<u64>) -> SnippetCategoryDraft {
    SnippetCategoryDraft {
        name: name.into(),
        parent,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn snippets_are_kept_and_checked_as_the_desktop_keeps_them() {
    let data = tempfile::tempdir().unwrap();
    let keychain = Arc::new(TestKeychain::default());
    let core = core_with(data.path(), &keychain);
    let store = core.store();

    let ops = store
        .add_snippet_category(category(" 运维 ", None))
        .unwrap();
    let docker = store
        .add_snippet_category(category("Docker", Some(ops)))
        .unwrap();
    let web = store.add_snippet_category(category("Web", None)).unwrap();
    assert_eq!(
        event(&store, |event| matches!(event, StoreEvent::Changed)).await,
        StoreEvent::Changed
    );
    // The tree's order: each category followed by those in it, a new one
    // last beside the others.
    let tree: Vec<_> = store
        .snippet_categories()
        .into_iter()
        .map(|category| (category.name, category.parent))
        .collect();
    assert_eq!(
        tree,
        [
            ("运维".into(), None),
            ("Docker".into(), Some(ops)),
            ("Web".into(), None),
        ]
    );

    let ps = store
        .add_snippet(SnippetDraft {
            run_on_click: true,
            ..snippet(" 容器 ", "\n\ndocker ps -a  \n", Some(docker))
        })
        .unwrap();
    let logs = store
        .add_snippet(snippet("日志", "for f in *.log\ndo tail -1 $f\ndone", None))
        .unwrap();
    let saved = store.snippet(ps).unwrap();
    // Tidied as the desktop's form tidies it.
    assert_eq!(
        (
            saved.name.as_str(),
            saved.command.as_str(),
            saved.run_on_click
        ),
        ("容器", "docker ps -a", true)
    );
    assert_eq!(
        store.snippet(logs).unwrap().command,
        "for f in *.log\ndo tail -1 $f\ndone"
    );
    let listed: Vec<_> = store.snippets().into_iter().map(|s| s.id).collect();
    assert_eq!(listed, [logs, ps], "the top's first");

    // What the forms are told, nothing changed.
    let wrong = [
        (snippet(" ", "ls", None), StoreError::SnippetName),
        (snippet("ls", " \n ", None), StoreError::SnippetCommand),
        (
            snippet("ls", "ls", Some(99)),
            StoreError::SnippetCategoryNotFound,
        ),
    ];
    for (draft, error) in wrong {
        assert_eq!(store.add_snippet(draft.clone()).unwrap_err(), error);
        assert_eq!(store.update_snippet(logs, draft).unwrap_err(), error);
    }
    assert_eq!(
        store.update_snippet(99, snippet("ls", "ls", None)),
        Err(StoreError::NotFound)
    );
    assert_eq!(
        store.add_snippet_category(category("", None)),
        Err(StoreError::SnippetCategoryName)
    );
    assert_eq!(
        store.add_snippet_category(category("Docker", Some(ops))),
        Err(StoreError::SnippetCategoryNameTaken)
    );
    assert_eq!(
        store.update_snippet_category(web, category("运维", None)),
        Err(StoreError::SnippetCategoryNameTaken)
    );
    assert_eq!(
        store.update_snippet_category(ops, category("运维", Some(docker))),
        Err(StoreError::SnippetCategoryIntoItself)
    );
    assert_eq!(
        store.add_snippet_category(category("x", Some(99))),
        Err(StoreError::SnippetCategoryNotFound)
    );
    assert_eq!(store.snippets().len(), 2);
    assert_eq!(store.snippet_categories().len(), 3);

    // Moved to another category; the same name in another is fine.
    store
        .update_snippet(ps, snippet("容器", "docker ps", Some(web)))
        .unwrap();
    store
        .add_snippet_category(category("Docker", Some(web)))
        .unwrap();
    assert_eq!(store.snippet(ps).unwrap().category, Some(web));
    assert!(!store.snippet(ps).unwrap().run_on_click);

    // All of it there when the app starts again: the desktop's database.
    drop(store);
    drop(core);
    let core = core_with(data.path(), &keychain);
    let store = core.store();
    assert_eq!(store.snippet(ps).unwrap().command, "docker ps");
    assert_eq!(store.snippet_categories().len(), 4);

    // Deleting a category takes the categories and snippets in it along.
    assert_eq!(store.snippets_in_category(web), 1);
    assert_eq!(store.snippets_in_category(ops), 0);
    store.delete_snippet_category(web).unwrap();
    assert_eq!(store.snippet(ps), None);
    assert_eq!(store.snippet_categories().len(), 2);
    store.delete_snippet(logs).unwrap();
    assert_eq!(store.delete_snippet(logs), Err(StoreError::NotFound));
    assert!(store.snippets().is_empty());
}

/// What the history command prints for a bash history with times.
const HISTORY: &str = "@@found\nbash /root/.bash_history\nzsh /root/.zsh_history\n\
    @@shell\nbash\n@@home\n/root\n@@file\n/root/.bash_history\n@@size\n64\n@@history\n\
    #1727846400\nls -l\n#1727846460\ngit status\n#1727846520\nls -l\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn history_reads_a_host_over_its_connection_and_keeps_the_file_picked() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));
    let connection = connected(&core, server.port).await;

    let command = history_command(None);
    server.reply(&command, HISTORY);
    let output = soon(connection.exec(command)).await.unwrap();
    assert_eq!(
        parse_history(output.stdout),
        HistoryReading::History {
            shell: HistoryShell::Bash,
            file: "~/.bash_history".into(),
            found: vec![
                HistoryFile {
                    shell: HistoryShell::Bash,
                    file: "~/.bash_history".into(),
                },
                HistoryFile {
                    shell: HistoryShell::Zsh,
                    file: "~/.zsh_history".into(),
                },
            ],
            entries: vec![
                HistoryEntry {
                    command: "ls -l".into(),
                    last_run: Some(1727846520),
                    runs: 2,
                },
                HistoryEntry {
                    command: "git status".into(),
                    last_run: Some(1727846460),
                    runs: 1,
                },
            ],
            truncated: false,
        }
    );
    assert_eq!(
        parse_history(b"@@found\n@@missing\n".to_vec()),
        HistoryReading::Missing
    );
    assert_eq!(parse_history(Vec::new()), HistoryReading::Unsupported);
    // A file that would say something to the shell does not go in.
    assert_eq!(
        history_command(Some("~/`id`".into())),
        history_command(None)
    );
    assert!(history_command(Some("~/.zsh_history".into())).contains("$HOME/.zsh_history"));

    let store = core.store();
    let id = soon(store.add_host(
        host("web", "10.0.0.9"),
        SecretChange::Keep,
        SecretChange::Keep,
    ))
    .await
    .unwrap();
    assert_eq!(store.history_file(id), None);
    store
        .set_history_file(id, Some("~/.zsh_history".into()))
        .unwrap();
    assert_eq!(store.history_file(id).as_deref(), Some("~/.zsh_history"));
    assert_eq!(
        store.set_history_file(id, Some("~/a;reboot".into())),
        Err(StoreError::HistoryFile)
    );
    assert_eq!(store.set_history_file(99, None), Err(StoreError::NotFound));
    let telnet = soon(store.add_host(
        HostDraft {
            protocol: HostProtocol::Telnet {
                user_prompt: String::new(),
                password_prompt: String::new(),
            },
            ..host("switch", "10.0.0.10")
        },
        SecretChange::Keep,
        SecretChange::Keep,
    ))
    .await
    .unwrap();
    assert_eq!(
        store.set_history_file(telnet, Some("~/.bash_history".into())),
        Err(StoreError::NotSsh)
    );
    // Back to the one the app finds.
    store.set_history_file(id, None).unwrap();
    assert_eq!(store.history_file(id), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tmux_reads_a_host_over_its_connection_and_says_why_it_did_not() {
    let data = tempfile::tempdir().unwrap();
    let server = TestServer::start(data.path().into()).await.unwrap();
    let core = core(data.path(), server.port, Some(TEST_PASSWORD));
    let connection = connected(&core, server.port).await;

    server.reply(
        &tmux_command(),
        "@@version\ntmux 3.4\n@@tty\npts/3\n@@clients\n/dev/pts/3 $1\n@@sessions\n\
         $1:1:2:train:/root\n$2:0:1:my job:/srv\n@@status 0\n",
    );
    let output = soon(connection.exec(tmux_command())).await.unwrap();
    let TmuxReading::Sessions {
        version,
        sessions,
        current,
        client,
        user,
    } = parse_tmux(output.stdout)
    else {
        panic!("no sessions");
    };
    assert_eq!(version, "tmux 3.4");
    assert_eq!(user, None);
    assert_eq!(current.as_deref(), Some("$1"));
    assert_eq!(client.as_deref(), Some("/dev/pts/3"));
    assert_eq!(
        sessions[0],
        TmuxSession {
            id: "$1".into(),
            name: "train".into(),
            attached: 1,
            windows: 2,
            path: "/root".into(),
        }
    );
    assert_eq!(
        tmux_attach_typed(sessions[0].clone()),
        "tmux attach -t train"
    );
    assert_eq!(
        tmux_attach_typed(sessions[1].clone()),
        "tmux attach -t '$2'"
    );

    let client = client.unwrap();
    for command in [
        tmux_switch_command(client.clone(), "$2".into(), None),
        tmux_new_command(None, client.clone(), None),
        tmux_new_command(Some("build".into()), client.clone(), None),
        tmux_detach_command(client, None),
        tmux_rename_command("$2".into(), "job".into(), None),
        tmux_kill_command("$2".into(), Some(0)),
    ] {
        assert!(command.unwrap().contains("echo @@status $?"));
    }
    // What would say something to the shell goes into no command.
    assert_eq!(
        tmux_rename_command("$2".into(), "a;reboot".into(), None),
        None
    );
    assert_eq!(tmux_new_typed(Some("a;reboot".into())), None);
    assert_eq!(tmux_new_typed(None).as_deref(), Some("tmux new"));
    assert!(is_tmux_name("训练-1".into()));
    assert!(!is_tmux_name("a b".into()));

    assert_eq!(tmux_refusal(b"@@status 0\n".to_vec()), None);
    assert_eq!(
        tmux_refusal(b"can't find session: $9\n@@status 1\n".to_vec()),
        Some(HostRefusal::Said {
            words: "can't find session: $9".into()
        })
    );
    // After `sudo -i` in the terminal, which the login may not follow.
    assert_eq!(
        parse_tmux(b"@@user\n0 root\n@@denied\n".to_vec()),
        TmuxReading::Denied {
            user: TmuxUser {
                uid: 0,
                name: "root".into(),
            }
        }
    );
    assert_eq!(parse_tmux(b"@@missing\n".to_vec()), TmuxReading::Missing);
    assert_eq!(parse_tmux(Vec::new()), TmuxReading::Unsupported);
}

#[test]
fn services_say_what_they_allow_and_how_they_are_now() {
    let ServiceReading::Services {
        version,
        state,
        services,
    } = parse_services(
        b"@@version\nsystemd 249 (249.11)\n@@state\ndegraded\n@@units\n\
          Id=nginx.service\nDescription=Web\nActiveState=active\nUnitFileState=enabled\n\
          FragmentPath=/etc/systemd/system/nginx.service\nLoadState=loaded\n"
            .to_vec(),
    )
    else {
        panic!("no services");
    };
    assert_eq!(version.as_deref(), Some("systemd 249"));
    assert_eq!(state.as_deref(), Some("degraded"));
    let nginx = &services[0];
    assert!(nginx.custom);
    assert_eq!(nginx.kind, ServiceKind::Running);
    assert_eq!(
        nginx.commands,
        [ServiceCommand::Stop, ServiceCommand::Restart]
    );
    assert_eq!(nginx.boot_command, Some(ServiceCommand::Disable));

    // It failed since the list was read.
    let status = parse_service_status(
        nginx.clone(),
        b"Id=nginx.service\nLoadState=loaded\nActiveState=failed\nSubState=failed\n\
          UnitFileState=disabled\nMainPID=0\nExecMainStatus=1\n"
            .to_vec(),
    )
    .unwrap();
    assert_eq!(status.service.state, ServiceState::Failed);
    assert_eq!(status.service.commands, [ServiceCommand::Start]);
    assert_eq!(status.service.boot_command, Some(ServiceCommand::Enable));
    assert_eq!(status.service.description, "Web");
    assert!(status.service.custom);
    assert_eq!((status.main_pid, status.exit_status), (None, Some(1)));

    assert_eq!(
        parse_services(b"@@unsupported\nLinux\n".to_vec()),
        ServiceReading::Unsupported {
            system: Some("Linux".into())
        }
    );
    assert!(services_command().contains("systemctl show"));
    for command in [
        service_control_command("nginx.service".into(), ServiceCommand::Restart),
        service_status_command("nginx.service".into()),
        service_log_command("nginx.service".into()),
    ] {
        assert!(command.unwrap().contains("nginx.service"));
    }
    assert_eq!(service_log_command("$(reboot).service".into()), None);
    assert_eq!(
        service_refusal(b"sudo: a password is required\n@@status 1\n".to_vec()),
        Some(HostRefusal::NeedsRoot)
    );
}

#[test]
fn processes_have_shares_of_the_cpu_from_the_second_reading_and_details() {
    let reading = |uptime: &str, ticks: u32| {
        format!(
            "@@uptime\n{uptime} 1.0\n@@memory\n2000000\n@@clock\n100\n@@page\n4096\n\
             @@users\n0 root\n@@processes\n\
             0 1 (systemd) S 0 1 1 0 -1 4194560 0 0 0 0 150 80 0 0 20 0 1 0 5 1000 3000 0\n\
             0 70 (node) R 1 70 70 0 -1 4194560 0 0 0 0 {ticks} 0 0 0 20 0 11 0 9000 1000 25 0\n"
        )
        .into_bytes()
    };
    let reader = ProcessReader::new();
    let ProcessReading::Processes { processes, .. } = reader.read(reading("1000.0", 100), 5_000)
    else {
        panic!("no processes");
    };
    assert_eq!(processes[1].cpu, None);
    let ProcessReading::Processes {
        processes,
        truncated,
    } = reader.read(reading("1010.0", 600), 5_010)
    else {
        panic!("no processes");
    };
    assert!(!truncated);
    assert_eq!(processes[1].cpu, Some(50.));
    assert_eq!(processes[1].state, ProcessState::Running);

    let node = reader.details(70).unwrap();
    assert_eq!(node.process, processes[1]);
    assert_eq!(
        (node.parent, node.parent_name.as_deref()),
        (Some(1), Some("systemd"))
    );
    assert_eq!((node.threads, node.cpu_seconds), (11, 6));
    assert_eq!((node.started, node.running_seconds), (4_090, 920));
    let first = reader.details(1).unwrap();
    assert_eq!(
        (first.parent, first.children, first.descendants),
        (None, 1, 1)
    );
    assert_eq!(reader.details(99), None);

    assert_eq!(
        reader.read(b"@@unsupported\nDarwin\n".to_vec(), 0),
        ProcessReading::Unsupported {
            system: Some("Darwin".into())
        }
    );
    assert!(processes_command().contains("/proc/uptime"));
    assert!(command_line_command(70).contains("/proc/70/cmdline"));
    assert_eq!(
        parse_command_line(b"node\0app.js\0".to_vec()).as_deref(),
        Some("node app.js")
    );
    assert!(end_process_command(70, true).contains("kill -KILL 70"));
    assert_eq!(
        end_process_refusal(b"kill: Operation not permitted\n@@status 1\n".to_vec()),
        Some(HostRefusal::NotPermitted)
    );
}

#[test]
fn docker_lists_what_a_host_has_and_what_can_go() {
    let DockerReading::Engine {
        version,
        projects,
        standalone,
        volumes,
        images,
        networks,
        ..
    } = parse_docker(
        br#"@@version
26.0.0
@@compose
@@containers
{"ID":"aaa111","Image":"php:5.6-fpm","Labels":"com.docker.compose.project=php-56","Mounts":"www","Names":"php56","Networks":"php-56_default","Ports":"0.0.0.0:56000->9000/tcp","State":"running"}
{"ID":"bbb222","Image":"hello-world","Labels":"","Names":"tesla","Networks":"bridge","State":"exited"}
@@volumes
{"Driver":"local","Mountpoint":"/var/lib/docker/volumes/www/_data","Name":"www"}
@@images
{"ID":"0f0f0f0f0f0f","Repository":"<none>","Size":"187MB","Tag":"<none>"}
@@networks
{"Driver":"bridge","ID":"n1","Name":"bridge","Scope":"local"}
{"Driver":"bridge","ID":"n2","Name":"php-56_default","Scope":"local"}
"#
        .to_vec(),
    )
    else {
        panic!("no engine");
    };
    assert_eq!(version.as_deref(), Some("26.0.0"));
    assert_eq!(
        (projects[0].name.as_str(), projects[0].running),
        ("php-56", 1)
    );
    assert!(projects[0].unfolded_at_first && projects[0].containers[0].up);
    assert_eq!(projects[0].containers[0].ports, "56000→9000/tcp");
    assert_eq!(standalone[0].name, "tesla");
    assert!(!standalone[0].up);
    assert_eq!(volumes[0].usage, DockerUsage::InUse);
    assert_eq!(volumes[0].used_by, ["php56"]);
    assert_eq!(
        (&images[0].name, images[0].usage),
        (&None, DockerUsage::Unused)
    );
    assert_eq!(networks[0].usage, DockerUsage::Builtin);
    assert_eq!(networks[1].usage, DockerUsage::Containers { count: 1 });

    let details = parse_docker_details(
        DockerObject::Volume,
        br#"[{"Name":"www","Driver":"local"}]"#.to_vec(),
        volumes[0].used_by.clone(),
    )
    .unwrap();
    assert_eq!(details[0].section, DockerSection::Basics);
    let DockerBody::Rows { rows } = &details[0].body else {
        panic!("no rows");
    };
    assert_eq!(
        rows[0],
        DockerRow {
            label: DockerLabel::Field {
                field: DockerField::Name
            },
            value: DockerValue::Text { text: "www".into() },
        }
    );
    assert_eq!(
        details[1].body,
        DockerBody::Names {
            names: vec!["php56".into()]
        }
    );
    assert_eq!(
        parse_docker_details(DockerObject::Volume, b"[]".to_vec(), Vec::new()),
        None
    );

    assert_eq!(
        parse_docker(b"@@version\nsudo: a password is required\n".to_vec()),
        DockerReading::Unreachable {
            why: DockerRefusal::NoPermission
        }
    );
    assert_eq!(
        parse_docker(b"@@missing\nLinux\n".to_vec()),
        DockerReading::Missing
    );
    assert_eq!(parse_docker(Vec::new()), DockerReading::Unsupported);
    assert!(docker_command().contains("docker"));
    for command in [
        docker_control_command(vec!["aaa111".into()], ContainerCommand::Stop),
        docker_remove_command(DockerObject::Container, "aaa111".into()),
        docker_inspect_command(DockerObject::Container, "aaa111".into()),
        docker_logs_command("aaa111".into()),
    ] {
        assert!(command.unwrap().contains("\"aaa111\""));
    }
    assert_eq!(
        (docker_patience_seconds(0), docker_patience_seconds(3)),
        (30, 60)
    );
    assert_eq!(docker_logs_command("$(reboot)".into()), None);
    assert_eq!(docker_refusal(b"aaa111\n@@status 0\n".to_vec()), None);
    assert_eq!(
        docker_refusal(b"Error response from daemon: volume is in use\n@@status 1\n".to_vec()),
        Some(DockerRefusal::Said {
            words: "volume is in use".into()
        })
    );
}

#[test]
fn connections_say_who_holds_them() {
    let ConnectionsReading::Sockets {
        sockets,
        total,
        listening,
        connected,
        truncated,
        owners,
    } = parse_connections(
        b"@@uid\n1000\n@@users\n0 root\n@@ss\n\
          tcp ESTAB 0 0 10.0.0.5:22 203.0.113.7:51234 ino:5 sk:9 <->\n\
          tcp LISTEN 0 4096 0.0.0.0:22 0.0.0.0:* users:((\"sshd\",pid=891,fd=3)) ino:4 sk:5 <->\n\
          @@counts\n1 tcp LISTEN\n1 tcp ESTAB\n"
            .to_vec(),
    )
    else {
        panic!("no sockets");
    };
    assert_eq!((total, listening, connected, truncated), (2, 1, 1, false));
    assert_eq!(owners, SocketOwners::Own);
    let sshd = &sockets[0];
    assert_eq!(sshd.state, SocketState::Listen);
    assert_eq!(
        (sshd.processes[0].name.as_str(), sshd.processes[0].pid),
        ("sshd", 891)
    );
    assert_eq!(sshd.search, "tcp listen 0.0.0.0:22 0.0.0.0:* sshd 891 root");
    assert_eq!(sockets[1].role, SocketRole::Inbound);
    assert_eq!(sockets[1].state_name, "ESTABLISHED");
    assert_eq!(
        parse_connections(b"@@unsupported\nDarwin\n".to_vec()),
        ConnectionsReading::Unsupported {
            system: Some("Darwin".into())
        }
    );
    assert!(connections_command().contains("ss -tuanpe"));
    assert_eq!(connections_limit(), 3000);
}

#[test]
fn gpus_come_with_what_computes_on_them() {
    let reading = parse_gpu(
        b"@@uptime\n3600.5\n@@nvidia\n\
          0, GPU-aaa, NVIDIA H100, 00000000:1B:00.0, 550.54, P0, 97, 62668, 81559, 91, 512.3, 700.00, [N/A], 0\n\
          @@status 0\n@@nvidia-apps\nGPU-aaa, 4242, 60000, /usr/bin/python3\n@@status 0\n"
            .to_vec(),
    )
    .expect("a GPU");
    assert_eq!(reading.uptime_seconds, Some(3600));
    assert_eq!(reading.model.as_deref(), Some("NVIDIA H100"));
    let gpu = &reading.devices[0];
    assert_eq!((gpu.label.as_str(), gpu.utilization), ("GPU 0", Some(97.)));
    // Hot is worrying, busy is not.
    assert_eq!(gpu.heat, LoadLevel::Critical);
    assert_eq!(gpu.health, GpuHealth::Ok);
    assert!(gpu.shows_health);
    assert_eq!(reading.summary.memory_total, Some(81_559 << 20));
    let process = &reading.processes[0];
    assert_eq!(process.device.as_deref(), Some("GPU 0"));
    assert_eq!((process.pid, process.program.as_str()), (4242, "python3"));
    assert!(!reading.timed_out);

    // Stuck in the driver, and stopped.
    let stuck = parse_gpu(b"@@nvidia\n\n@@status 124\n".to_vec()).expect("a tool");
    assert!(stuck.timed_out);
    assert_eq!(
        stuck.errors,
        [GpuError::TimedOut {
            tool: "nvidia-smi".into(),
            seconds: 3
        }]
    );
    assert_eq!(parse_gpu(b"@@uptime\n3600.5\n".to_vec()), None);
    assert!(gpu_command().contains("nvidia-smi"));
}
