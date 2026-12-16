//! A JumpServer asset as the app opens it: a connection token minted at
//! the bastion's API, then the login at the bastion's terminal port. The
//! API stands behind a stub and the terminal port behind the test SSH
//! server taking a connection token as koko takes it, so what is checked
//! is the whole way in, and that it is koko's way: v3.10 and v5 alike
//! offer no `none` method, and take the token as `JMS-<id>` with its value
//! as the password.

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::watch;

use super::*;
use crate::secret::SecretSource;
use crate::session::{
    ChannelStream, ExecLimits, PtySize, open_exec, open_sftp_channel, open_shell, write_shell,
};
use crate::testing::{TestServer, TokenLogin};
use shellrs_jumpserver::ProtocolKind;

const LIMITS: ExecLimits = ExecLimits {
    head: 1024,
    tail: 1024,
};

/// The bastion's API, standing still: a password is a Bearer token, and a
/// connection token is minted as the one it was made with. Every request
/// is kept, as text.
struct Bastion {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
    _handle: JoinHandle<()>,
}

impl Bastion {
    fn minting(token: TokenLogin) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let handle = {
            let requests = requests.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else {
                        break;
                    };
                    let Some(request) = read_request(&mut stream) else {
                        continue;
                    };
                    lock(&requests).push(request.clone());
                    let (status, body) = match request.split_once(' ') {
                        Some(("POST", path))
                            if path.starts_with("/api/v1/authentication/auth/") =>
                        {
                            ("200 OK", r#"{"token": "bearer-1"}"#.to_string())
                        }
                        Some(("POST", path))
                            if path.starts_with("/api/v1/authentication/connection-token/") =>
                        {
                            (
                                "200 OK",
                                format!(r#"{{"id": "{}", "value": "{}"}}"#, token.id, token.value),
                            )
                        }
                        _ => ("404 Not Found", r#"{"detail": "not found"}"#.to_string()),
                    };
                    let answer = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(answer.as_bytes());
                }
            })
        };
        Self {
            url,
            requests,
            _handle: handle,
        }
    }

    fn requests(&self) -> Vec<String> {
        lock(&self.requests).clone()
    }
}

/// One request as text: the head, then the body it says it has.
fn read_request(stream: &mut std::net::TcpStream) -> Option<String> {
    let mut text = Vec::new();
    let mut chunk = [0u8; 4096];
    let body_at = loop {
        let read = stream.read(&mut chunk).ok()?;
        text.extend_from_slice(&chunk[..read]);
        if let Some(at) = text.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let head = String::from_utf8_lossy(&text[..body_at]).into_owned();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    while text.len() < body_at + length {
        let read = stream.read(&mut chunk).ok()?;
        text.extend_from_slice(&chunk[..read]);
    }
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// The bastion's secret, as a keychain would give it.
struct Saved;

impl SecretSource for Saved {
    fn secret(&self, _: &SecretRef) -> Result<Option<Zeroizing<String>>> {
        Ok(Some(Zeroizing::new("ops-password".into())))
    }
}

/// A connector for the test, with a place to keep the keys it trusts and
/// no agent and no default keys to get in the way.
fn connector(data: &Path) -> SshConnector {
    SshConnector::new(data.join("known_hosts"), Arc::new(Saved))
        .with_agent(AgentLocation::None)
        .with_default_key_dir(None)
}

/// The broker of a connection: the terminal port's key is trusted, and a
/// credential is asked for only when `interactive`; else the login fails
/// with what it needed, as the token login must.
fn prompts(interactive: bool) -> (Arc<SshPrompts>, watch::Sender<bool>) {
    let (shutdown, receiver) = watch::channel(false);
    let broker = Arc::new_cyclic(|broker: &std::sync::Weak<SshPrompts>| {
        let broker = broker.clone();
        let prompts = SshPrompts::new(
            Arc::new(move |prompt| {
                if let Some(broker) = broker.upgrade() {
                    broker.respond(prompt.request_id(), ConnectionPromptReply::TrustAndSave);
                }
                true
            }),
            receiver,
        );
        match interactive {
            true => prompts,
            false => prompts.non_interactive(),
        }
    });
    (broker, shutdown)
}

/// The login of an asset entered through the bastion: its own address and
/// account are for show, the bastion's terminal port is what is dialed.
fn entered(bastion: &Bastion, koko: u16, sftp: bool) -> HostLogin {
    let jump = JumpServerLogin {
        base_url: bastion.url.clone(),
        host: "127.0.0.1".into(),
        terminal_port: koko,
        org: None,
        asset: "asset-1".into(),
        account: "root".into(),
        sftp,
        auth: JumpServerAuth::Password {
            username: "ops".into(),
        },
        secret: SecretRef::jumpserver("source-1"),
    };
    HostLogin::new("10.0.0.9", 22, "root", LoginMethod::NoPassword).with_route(
        LoginRoute::JumpServer(JumpServerAccess::Bastion(Box::new(jump))),
    )
}

/// `login` connected through the bastion, in its time or not at all.
async fn connect(login: &HostLogin, data: &Path) -> Result<SshHandle> {
    let (prompts, _shutdown) = prompts(false);
    let (handle, _) = tokio::time::timeout(
        Duration::from_secs(20),
        connector(data).connect(&SshConnectionConfig::from(login), prompts),
    )
    .await
    .expect("in time")?;
    Ok(handle)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_logs_in_the_way_koko_takes_it() {
    let data = tempfile::tempdir().unwrap();
    let token = TokenLogin {
        id: "tok-1".into(),
        value: "sixteen-char-val".into(),
    };
    let bastion = Bastion::minting(token.clone());
    let koko = TestServer::start_as_koko(data.path().into(), token)
        .await
        .unwrap();

    let handle = connect(&entered(&bastion, koko.port, false), data.path())
        .await
        .unwrap();
    // The asset is on the other side: a command runs there.
    let outcome = open_exec(&handle, "uname -s", Duration::from_secs(5))
        .await
        .unwrap()
        .finish(LIMITS, std::future::pending())
        .await
        .unwrap();
    assert_eq!(outcome.stdout.head(), b"uname -s\n");
    assert_eq!(koko.seen().commands, ["uname -s"]);

    // The terminal port: one password login, and nothing else tried.
    assert_eq!(koko.seen().sign_ins, ["password"]);
    // The API: the password for a Bearer token, then the token for the
    // asset and the account.
    let requests = bastion.requests();
    assert!(
        requests[0].starts_with("POST /api/v1/authentication/auth/"),
        "{requests:?}"
    );
    assert!(
        requests[1].starts_with("POST /api/v1/authentication/connection-token/"),
        "{requests:?}"
    );
    assert!(requests[1].contains(r#""asset":"asset-1""#), "{requests:?}");
    assert!(requests[1].contains(r#""account":"root""#), "{requests:?}");
    assert!(requests[1].contains(r#""protocol":"ssh""#), "{requests:?}");
    crate::hang_up(handle, "test finished").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_koko_does_not_take_ends_the_login_unasked() {
    let data = tempfile::tempdir().unwrap();
    // The API minted one token, the terminal port takes another: what an
    // expired or withdrawn token is to the bastion.
    let bastion = Bastion::minting(TokenLogin {
        id: "tok-1".into(),
        value: "minted-value-00".into(),
    });
    let koko = TestServer::start_as_koko(
        data.path().into(),
        TokenLogin {
            id: "tok-1".into(),
            value: "another-value-0".into(),
        },
    )
    .await
    .unwrap();

    let error = match connect(&entered(&bastion, koko.port, false), data.path()).await {
        Err(error) => error,
        Ok(_) => panic!("a token koko does not have is taken all the same"),
    };
    assert!(
        find_cause::<AuthError>(&error) == Some(&AuthError::TokenRejected),
        "{error:#}"
    );
    // The value once, and nobody asked for another.
    assert_eq!(koko.seen().sign_ins, ["password"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_sftp_login_asks_for_an_sftp_token() {
    let data = tempfile::tempdir().unwrap();
    let token = TokenLogin {
        id: "tok-1".into(),
        value: "sixteen-char-val".into(),
    };
    let bastion = Bastion::minting(token.clone());
    let koko = TestServer::start_as_koko(data.path().into(), token)
        .await
        .unwrap();

    let handle = connect(&entered(&bastion, koko.port, true), data.path())
        .await
        .unwrap();
    let requests = bastion.requests();
    assert!(requests[1].contains(r#""protocol":"sftp""#), "{requests:?}");
    assert!(
        requests[1].contains(r#""connect_method":"sftp_client""#),
        "{requests:?}"
    );
    crate::hang_up(handle, "test finished").await;
}

/// A real JumpServer with its koko, when the environment names one. The
/// `SHELLRS_TEST_JMS_URL` / `_USER` / `_PASSWORD` of the client's live
/// test; `SHELLRS_TEST_JMS_KOKO` as `host:port`, where its terminal port
/// answers this machine; and, to reach an asset and not only to be let in,
/// `SHELLRS_TEST_JMS_HOST` as the address of an SSH server koko can reach
/// and `SHELLRS_TEST_JMS_ACCOUNT` as the name of an account on it that the
/// bastion holds. Skipped unless the URL is set; run with
/// `-- --include-ignored`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs SHELLRS_TEST_JMS_URL, _USER, _PASSWORD, _KOKO, _HOST and _ACCOUNT"]
async fn a_real_bastion_lets_the_token_in_and_reaches_the_asset() {
    let Ok(base_url) = std::env::var("SHELLRS_TEST_JMS_URL") else {
        return;
    };
    let user = std::env::var("SHELLRS_TEST_JMS_USER").unwrap();
    let password = std::env::var("SHELLRS_TEST_JMS_PASSWORD").unwrap();
    let koko = std::env::var("SHELLRS_TEST_JMS_KOKO").unwrap();
    let (koko_host, koko_port) = koko.rsplit_once(':').expect("host:port");
    let target = std::env::var("SHELLRS_TEST_JMS_HOST").unwrap();
    let account = std::env::var("SHELLRS_TEST_JMS_ACCOUNT").unwrap();

    // The asset at the bastion: the one at `target` with `account`, named
    // as a connection token takes it (its id on 5, its username on 3).
    let mut client = shellrs_jumpserver::JumpServerClient::new(&base_url, "ShellRS test").unwrap();
    client.set_auth(shellrs_jumpserver::Auth::Password {
        username: user.clone(),
        password: Zeroizing::new(password.clone()),
    });
    let assets = client.assets().await.unwrap();
    let mut picked = None;
    for asset in &assets {
        let Ok(detail) = client.asset_detail(&asset.id).await else {
            continue;
        };
        if asset.address != target || detail.ssh_port().is_none() {
            continue;
        }
        let found = detail.accounts.iter().find(|one| {
            one.username == account || one.name == account || one.token_name() == account
        });
        if let Some(found) = found {
            picked = Some((asset.id.clone(), found.token_name().to_string()));
            break;
        }
    }
    let (asset, account) =
        picked.unwrap_or_else(|| panic!("no asset at {target} with an account {account}"));

    struct Live(String);
    impl SecretSource for Live {
        fn secret(&self, _: &SecretRef) -> Result<Option<Zeroizing<String>>> {
            Ok(Some(Zeroizing::new(self.0.clone())))
        }
    }
    let data = tempfile::tempdir().unwrap();
    let jump = JumpServerLogin {
        base_url,
        host: koko_host.into(),
        terminal_port: koko_port.parse().unwrap(),
        org: None,
        asset: asset.clone(),
        account: account.clone(),
        sftp: false,
        auth: JumpServerAuth::Password {
            username: user.clone(),
        },
        secret: SecretRef::jumpserver("live"),
    };
    let login = HostLogin::new(&target, 22, &account, LoginMethod::NoPassword).with_route(
        LoginRoute::JumpServer(JumpServerAccess::Bastion(Box::new(jump))),
    );
    let connector = SshConnector::new(data.path().join("known_hosts"), Arc::new(Live(password)))
        .with_agent(AgentLocation::None)
        .with_default_key_dir(None);

    // What the first versions tried: the token's id alone as the user name,
    // by the server's own `none` method. koko has none (v3.10 as v5), so a
    // token is never taken that way, whatever its state.
    let minted = client
        .create_connection_token(&asset, &account, ProtocolKind::Ssh)
        .await
        .unwrap();
    assert!(!minted.value.is_empty(), "the token names no value");
    let mut bare = login.clone();
    bare.host = koko_host.into();
    bare.port = koko_port.parse().unwrap();
    bare.user = minted.id.clone();
    bare.method = LoginMethod::None;
    bare.route = LoginRoute::Direct;
    let (bare_prompts, _bare_shutdown) = prompts(false);
    let refused = match tokio::time::timeout(
        Duration::from_secs(30),
        connector.connect(&SshConnectionConfig::from(&bare), bare_prompts),
    )
    .await
    .expect("in time")
    {
        Err(error) => error,
        Ok(_) => panic!("koko took the id alone, by its none method"),
    };
    assert!(
        find_cause::<AuthError>(&refused) == Some(&AuthError::TokenRejected),
        "{refused:#}"
    );

    // The token as koko takes it: the login is let in, and the asset is
    // reached through it.
    let (prompts, _shutdown) = prompts(false);
    let (handle, _) = tokio::time::timeout(
        Duration::from_secs(30),
        connector.connect(&SshConnectionConfig::from(&login), prompts.clone()),
    )
    .await
    .expect("in time")
    .unwrap();
    let run = open_exec(&handle, "echo shellrs-$((6*7))", Duration::from_secs(20))
        .await
        .unwrap()
        .finish(LIMITS, tokio::time::sleep(Duration::from_secs(20)))
        .await
        .unwrap();
    assert_eq!(run.stdout.head(), b"shellrs-42\n");
    crate::hang_up(handle, "test finished").await;

    // The terminal itself, as a double-click opens it: a shell on a
    // pseudo-terminal, typed into and answered through the bastion.
    let (handle, _) = tokio::time::timeout(
        Duration::from_secs(30),
        connector.connect(&SshConnectionConfig::from(&login), prompts.clone()),
    )
    .await
    .expect("in time")
    .unwrap();
    let mut shell = open_shell(
        &handle,
        "xterm-256color",
        PtySize {
            columns: 120,
            rows: 30,
            width: 960,
            height: 600,
        },
    )
    .await
    .unwrap();
    write_shell(&shell, b"echo pty-$((6*7))\r".to_vec())
        .await
        .unwrap();
    // The line typed is echoed as it was typed, so only its answer has
    // the sum worked out.
    let said = tokio::time::timeout(Duration::from_secs(30), async {
        let mut said = Vec::new();
        while !contains(&said, b"pty-42") {
            match shell.wait().await {
                Some(russh::ChannelMsg::Data { data }) => said.extend_from_slice(&data),
                Some(russh::ChannelMsg::Eof | russh::ChannelMsg::Close) | None => break,
                _ => {}
            }
        }
        said
    })
    .await
    .unwrap_or_default();
    assert!(
        contains(&said, b"pty-42"),
        "{}",
        String::from_utf8_lossy(&said)
    );
    crate::hang_up(handle, "test finished").await;

    // An SFTP client's token opens the subsystem as well: the protocol's
    // first exchange goes through the bastion to the asset.
    let (handle, _) = tokio::time::timeout(
        Duration::from_secs(30),
        connector.connect(&SshConnectionConfig::from(&login.as_sftp()), prompts),
    )
    .await
    .expect("in time")
    .unwrap();
    let mut stream = open_sftp_channel(&handle, Duration::from_secs(20))
        .await
        .unwrap();
    assert_eq!(sftp_version(&mut *stream).await.unwrap(), 3);
    crate::hang_up(handle, "test finished").await;
}

/// A command beside the shell, on the same connection: whether koko lets a
/// second session channel through while the terminal's shell is open. That
/// is what probing the asset's operating system on such a host needs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs SHELLRS_TEST_JMS_URL, _USER, _PASSWORD, _KOKO, _HOST and _ACCOUNT"]
async fn a_real_bastion_takes_a_command_beside_the_shell() {
    let Ok(base_url) = std::env::var("SHELLRS_TEST_JMS_URL") else {
        return;
    };
    let user = std::env::var("SHELLRS_TEST_JMS_USER").unwrap();
    let password = std::env::var("SHELLRS_TEST_JMS_PASSWORD").unwrap();
    let koko = std::env::var("SHELLRS_TEST_JMS_KOKO").unwrap();
    let (koko_host, koko_port) = koko.rsplit_once(':').expect("host:port");
    let target = std::env::var("SHELLRS_TEST_JMS_HOST").unwrap();
    let account = std::env::var("SHELLRS_TEST_JMS_ACCOUNT").unwrap();

    let mut client = shellrs_jumpserver::JumpServerClient::new(&base_url, "ShellRS test").unwrap();
    client.set_auth(shellrs_jumpserver::Auth::Password {
        username: user.clone(),
        password: Zeroizing::new(password.clone()),
    });
    let assets = client.assets().await.unwrap();
    let mut picked = None;
    for asset in &assets {
        let Ok(detail) = client.asset_detail(&asset.id).await else {
            continue;
        };
        if asset.address != target || detail.ssh_port().is_none() {
            continue;
        }
        if let Some(found) = detail.accounts.iter().find(|one| {
            one.username == account || one.name == account || one.token_name() == account
        }) {
            picked = Some((asset.id.clone(), found.token_name().to_string()));
            break;
        }
    }
    let (asset, account) =
        picked.unwrap_or_else(|| panic!("no asset at {target} with an account {account}"));

    struct Live(String);
    impl SecretSource for Live {
        fn secret(&self, _: &SecretRef) -> Result<Option<Zeroizing<String>>> {
            Ok(Some(Zeroizing::new(self.0.clone())))
        }
    }
    let data = tempfile::tempdir().unwrap();
    let jump = JumpServerLogin {
        base_url,
        host: koko_host.into(),
        terminal_port: koko_port.parse().unwrap(),
        org: None,
        asset,
        account: account.clone(),
        sftp: false,
        auth: JumpServerAuth::Password {
            username: user.clone(),
        },
        secret: SecretRef::jumpserver("live"),
    };
    let login = HostLogin::new(&target, 22, &account, LoginMethod::NoPassword).with_route(
        LoginRoute::JumpServer(JumpServerAccess::Bastion(Box::new(jump))),
    );
    let connector = SshConnector::new(data.path().join("known_hosts"), Arc::new(Live(password)))
        .with_agent(AgentLocation::None)
        .with_default_key_dir(None);
    let (prompts, _shutdown) = prompts(false);
    let (handle, _) = tokio::time::timeout(
        Duration::from_secs(30),
        connector.connect(&SshConnectionConfig::from(&login), prompts),
    )
    .await
    .expect("in time")
    .unwrap();

    // The terminal's shell first, as a double-click opens it.
    let mut shell = open_shell(
        &handle,
        "xterm-256color",
        PtySize {
            columns: 120,
            rows: 30,
            width: 960,
            height: 600,
        },
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Then a command on a channel of its own, while the shell is open.
    let probe = tokio::time::timeout(
        Duration::from_secs(30),
        open_exec(
            &handle,
            "uname -s; cat /etc/os-release",
            Duration::from_secs(10),
        ),
    )
    .await
    .expect("the channel opened in time")
    .expect("the bastion took a command beside the shell");
    let outcome = probe
        .finish(LIMITS, tokio::time::sleep(Duration::from_secs(20)))
        .await
        .expect("the command finished");
    eprintln!(
        "probe stdout: {:?} stderr: {:?}",
        String::from_utf8_lossy(outcome.stdout.head()),
        String::from_utf8_lossy(outcome.stderr.head())
    );

    // And the shell still answers after it.
    write_shell(&shell, b"echo beside-$((6*7))\r".to_vec())
        .await
        .unwrap();
    let said = tokio::time::timeout(Duration::from_secs(20), async {
        let mut said = Vec::new();
        while !contains(&said, b"beside-42") {
            match shell.wait().await {
                Some(russh::ChannelMsg::Data { data }) => said.extend_from_slice(&data),
                Some(russh::ChannelMsg::Eof | russh::ChannelMsg::Close) | None => break,
                _ => {}
            }
        }
        said
    })
    .await
    .unwrap_or_default();
    assert!(
        contains(&said, b"beside-42"),
        "the shell stopped answering: {}",
        String::from_utf8_lossy(&said)
    );
    crate::hang_up(handle, "test finished").await;
}

/// Whether `bytes` has `part` somewhere in it.
fn contains(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

/// The protocol's first exchange on an SFTP channel: `SSH_FXP_INIT` with
/// version 3, answered by the server's `SSH_FXP_VERSION`.
async fn sftp_version(stream: &mut (dyn ChannelStream + '_)) -> Result<u32> {
    stream.write_all(&5u32.to_be_bytes()).await?;
    stream.write_all(&[1]).await?;
    stream.write_all(&3u32.to_be_bytes()).await?;
    let mut head = [0u8; 5];
    stream.read_exact(&mut head).await?;
    let length = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
    assert_eq!(head[4], 2, "SSH_FXP_VERSION");
    let mut rest = vec![0; length.saturating_sub(1)];
    stream.read_exact(&mut rest).await?;
    Ok(u32::from_be_bytes(rest[..4].try_into().unwrap()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs SHELLRS_TEST_JMS_URL, _USER, _PASSWORD, _KOKO, _HOST and _ACCOUNT"]
async fn a_real_bastion_sftp_round_trips_asset_paths() {
    let Ok(base_url) = std::env::var("SHELLRS_TEST_JMS_URL") else {
        return;
    };
    let user = std::env::var("SHELLRS_TEST_JMS_USER").unwrap();
    let password = std::env::var("SHELLRS_TEST_JMS_PASSWORD").unwrap();
    let koko = std::env::var("SHELLRS_TEST_JMS_KOKO").unwrap();
    let (koko_host, koko_port) = koko.rsplit_once(':').expect("host:port");
    let target = std::env::var("SHELLRS_TEST_JMS_HOST").unwrap();
    let account = std::env::var("SHELLRS_TEST_JMS_ACCOUNT").unwrap();
    let mut client = shellrs_jumpserver::JumpServerClient::new(&base_url, "ShellRS test").unwrap();
    client.set_auth(shellrs_jumpserver::Auth::Password {
        username: user.clone(),
        password: Zeroizing::new(password.clone()),
    });
    let assets = client.assets().await.unwrap();
    let mut picked = None;
    for asset in &assets {
        let Ok(detail) = client.asset_detail(&asset.id).await else {
            continue;
        };
        if asset.address != target || detail.ssh_port().is_none() {
            continue;
        }
        if let Some(found) = detail.accounts.iter().find(|one| {
            one.username == account || one.name == account || one.token_name() == account
        }) {
            picked = Some((asset.id.clone(), found.token_name().to_string()));
            break;
        }
    }
    let (asset, account) = picked.expect("asset at target");
    struct Live(String);
    impl SecretSource for Live {
        fn secret(&self, _: &SecretRef) -> Result<Option<Zeroizing<String>>> {
            Ok(Some(Zeroizing::new(self.0.clone())))
        }
    }
    let data = tempfile::tempdir().unwrap();
    let jump = JumpServerLogin {
        base_url,
        host: koko_host.into(),
        terminal_port: koko_port.parse().unwrap(),
        org: None,
        asset,
        account: account.clone(),
        sftp: false,
        auth: JumpServerAuth::Password {
            username: user.clone(),
        },
        secret: SecretRef::jumpserver("live"),
    };
    let login = HostLogin::new(&target, 22, &account, LoginMethod::NoPassword).with_route(
        LoginRoute::JumpServer(JumpServerAccess::Bastion(Box::new(jump))),
    );
    let connector = SshConnector::new(data.path().join("known_hosts"), Arc::new(Live(password)))
        .with_agent(AgentLocation::None)
        .with_default_key_dir(None);

    let worker = crate::sftp::SftpWorker::new(
        connector,
        crate::sftp::SftpRoute::Login(login.as_sftp()),
        data.path().join("upload-resume"),
        data.path().join("download-resume"),
    );
    let (commands, command_rx) = async_channel::unbounded();
    let (event_tx, events) = async_channel::unbounded();
    let run = tokio::task::spawn_blocking(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(worker.run(command_rx, crate::sftp::EventSink::channel(event_tx)))
    });
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            match events.recv().await.unwrap() {
                crate::sftp::EngineEvent::Connected { .. } => break,
                crate::sftp::EngineEvent::Disconnected(why) => {
                    panic!("SFTP login failed: {why:?}")
                }
                crate::sftp::EngineEvent::Prompt(prompt) => {
                    let _ = commands.try_send(crate::sftp::SftpCommand::PromptReply {
                        request_id: prompt.request_id(),
                        reply: crate::ConnectionPromptReply::TrustAndSave,
                    });
                }
                crate::sftp::EngineEvent::Notice(why) => eprintln!("[live] notice: {why}"),
                _ => {}
            }
        }
    })
    .await
    .expect("connected in time");

    let name = format!("shellrs-live-{}.txt", uuid::Uuid::new_v4());
    let remote = crate::sftp::RemotePath::new(format!("/tmp/{name}")).unwrap();
    let content = b"shellrs through jumpserver sftp";
    let local_file = data.path().join("upload.txt");
    tokio::fs::write(&local_file, content).await.unwrap();
    commands
        .send(crate::sftp::SftpCommand::Upload(
            crate::sftp::UploadRequest::scp(local_file, remote.clone()),
        ))
        .await
        .unwrap();
    let progress = live_transfer(&commands, &events).await;
    eprintln!(
        "[live] upload phase {:?} succeeded {} failed {} details {:?}",
        progress.phase(),
        progress.succeeded(),
        progress.failed(),
        progress.details()
    );
    assert_eq!(
        progress.phase(),
        crate::sftp::TransferPhase::Completed,
        "{:?}",
        progress.details()
    );
    assert_eq!(progress.succeeded(), 1);

    let downloads = data.path().join("downloads");
    tokio::fs::create_dir_all(&downloads).await.unwrap();
    let target = downloads.join("roundtrip.txt");
    commands
        .send(crate::sftp::SftpCommand::Download(
            crate::sftp::DownloadRequest::scp(remote, target.clone()).unwrap(),
        ))
        .await
        .unwrap();
    let progress = live_transfer(&commands, &events).await;
    assert_eq!(
        progress.phase(),
        crate::sftp::TransferPhase::Completed,
        "{:?}",
        progress.details()
    );
    assert_eq!(tokio::fs::read(&target).await.unwrap(), content);

    // A path outside the bastion's SFTP root is named for what it is.
    let outside = crate::sftp::RemotePath::new("/etc/hosts").unwrap();
    commands
        .send(crate::sftp::SftpCommand::Download(
            crate::sftp::DownloadRequest::scp(outside, downloads.join("hosts")).unwrap(),
        ))
        .await
        .unwrap();
    let progress = live_transfer(&commands, &events).await;
    assert_eq!(progress.phase(), crate::sftp::TransferPhase::Stopped);
    let reason = progress.details()[0].reason().expect("the reason");
    assert!(
        matches!(
            reason.error().downcast_ref::<crate::sftp::SftpError>(),
            Some(crate::sftp::SftpError::JumpServerSftpOutsideRoot { root, path })
                if root == "/tmp" && path == "/etc/hosts"
        ),
        "{reason:#}"
    );

    let _ = commands.try_send(crate::sftp::SftpCommand::Shutdown);
    let _ = run.await;
}

/// Wait for a CLI transfer on the live worker to finish, answering no
/// questions and reporting what it ended with.
async fn live_transfer(
    commands: &async_channel::Sender<crate::sftp::SftpCommand>,
    events: &async_channel::Receiver<crate::sftp::EngineEvent>,
) -> crate::sftp::TransferProgress {
    loop {
        match events.recv().await.unwrap() {
            crate::sftp::EngineEvent::Progress(progress)
                if matches!(
                    progress.phase(),
                    crate::sftp::TransferPhase::Completed | crate::sftp::TransferPhase::Stopped
                ) =>
            {
                loop {
                    match events.recv().await.unwrap() {
                        crate::sftp::EngineEvent::Idle => break,
                        crate::sftp::EngineEvent::Notice(why) => eprintln!("[live] notice: {why}"),
                        _ => {}
                    }
                }
                return progress;
            }
            crate::sftp::EngineEvent::Question(question) => {
                let _ = commands.try_send(crate::sftp::SftpCommand::Answer {
                    request_id: question.id(),
                    answer: crate::sftp::TransferAnswer::new(
                        crate::sftp::TransferChoice::Overwrite,
                        false,
                    ),
                });
            }
            crate::sftp::EngineEvent::Prompt(prompt) => {
                let _ = commands.try_send(crate::sftp::SftpCommand::PromptReply {
                    request_id: prompt.request_id(),
                    reply: crate::ConnectionPromptReply::TrustAndSave,
                });
            }
            crate::sftp::EngineEvent::Notice(why) => eprintln!("[live] notice: {why}"),
            crate::sftp::EngineEvent::Disconnected(why) => panic!("disconnected: {why:?}"),
            _ => {}
        }
    }
}
