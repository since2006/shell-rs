//! X11 forwarding against OpenSSH in a container of Debian's packages, set
//! up as a server that forwards X11 usually is (`X11Forwarding yes`, with
//! `xauth`): a real X program on the server reaches an X server here with
//! this computer's own cookie, and a program that brings another cookie is
//! answered as an X server would and never reaches it. The second program
//! is PR #235's (sdhanru): a setup packet made by hand, sent through the
//! display socket sshd opened for the shell.
//!
//! Needs Docker; run with `cargo test -p shellrs-ssh x11 -- --include-ignored`
//! (CI: `ssh.yml`).

use std::collections::HashMap;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use russh::ChannelMsg;
use zeroize::Zeroizing;

use super::{COOKIE_PROTOCOL, FAMILY_LOCAL, Setup, X11Location, hostname};
use crate::{
    AgentLocation, HostLogin, LogEntry, LogEvent, LoginMethod, PtySize, SecretRef, SecretSource,
    SshConnectionConfig, SshConnector, SshPrompts, open_shell, write_shell,
};

/// The password the `x11` user signs in with.
const PASSWORD: &str = "x11-password";
/// The port sshd listens on in the container.
const PORT: u16 = 2222;
/// The cookie this computer's X server keeps.
const X_COOKIE: &[u8] = b"the X server's16";

/// A little-endian setup packet with a cookie nobody gave out: the header
/// (byte order `'l'`, major 11, an 18-byte name, a 16-byte data), the name
/// `MIT-MAGIC-COOKIE-1` padded, and the bytes 0 to 15.
const STRANGER_B64: &str = "bAALAAAAEgAQAAAATUlULU1BR0lDLUNPT0tJRS0xAAAAAQIDBAUGBwgJCgsMDQ4P";

/// What the container runs: sshd forwarding X11, `xdpyinfo` for a real X
/// program, and one user, `x11`, whose password is [`PASSWORD`].
const SETUP: &str = r#"set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq >/dev/null
apt-get install -y -qq openssh-server xauth x11-utils >/dev/null
mkdir -p /run/sshd
useradd -m -s /bin/bash x11
echo "x11:x11-password" | chpasswd
printf 'X11Forwarding yes\nX11UseLocalhost yes\nPasswordAuthentication yes\nKbdInteractiveAuthentication no\nUsePAM no\n' > /etc/ssh/sshd_config.d/x11test.conf
/usr/sbin/sshd -t
echo READY
exec /usr/sbin/sshd -D -e -p 2222
"#;

/// A container, removed when dropped.
struct Container(String);

impl Drop for Container {
    fn drop(&mut self) {
        let _ = Command::new("docker").args(["rm", "-f", &self.0]).output();
    }
}

impl Container {
    fn exec(&self, command: &str) -> String {
        let output = Command::new("docker")
            .args(["exec", &self.0, "sh", "-c", command])
            .output()
            .expect("docker exec");
        assert!(
            output.status.success(),
            "{command}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }
}

/// sshd in a container, on a port of this computer.
struct Server {
    container: Container,
    port: u16,
}

fn start() -> Server {
    let name = format!("shellrs-x11-{:08x}", std::process::id() ^ rand_suffix());
    let started = Command::new("docker")
        .args([
            "run",
            "-d",
            "--rm",
            "--name",
            &name,
            "-p",
            &format!("127.0.0.1::{PORT}"),
            "debian:stable-slim",
            "sh",
            "-c",
            SETUP,
        ])
        .output()
        .expect("docker run");
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let container = Container(name);
    let since = Instant::now();
    loop {
        assert!(since.elapsed() < Duration::from_secs(300), "sshd starts");
        let logs = Command::new("docker")
            .args(["logs", &container.0])
            .output()
            .expect("docker logs");
        // sshd logs to standard error.
        let (out, err) = (
            String::from_utf8_lossy(&logs.stdout),
            String::from_utf8_lossy(&logs.stderr),
        );
        if out.contains("READY") && err.contains("Server listening") {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let port = Command::new("docker")
        .args(["port", &container.0, &PORT.to_string()])
        .output()
        .expect("docker port");
    let port = String::from_utf8(port.stdout)
        .unwrap()
        .lines()
        .next()
        .and_then(|line| line.rsplit(':').next()?.trim().parse().ok())
        .expect("the mapped port");
    Server { container, port }
}

/// Some bits that differ between the containers of tests run at once.
fn rand_suffix() -> u32 {
    static STARTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let started = STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    nanos.wrapping_add(started).wrapping_mul(2_654_435_761)
}

/// Secrets in memory, as the keychain would hold them.
#[derive(Default)]
struct Secrets(HashMap<SecretRef, String>);

impl SecretSource for Secrets {
    fn secret(&self, secret: &SecretRef) -> Result<Option<Zeroizing<String>>> {
        Ok(self.0.get(secret).cloned().map(Zeroizing::new))
    }
}

/// An Xauthority file with this computer's entry for display 0.
fn authority() -> Vec<u8> {
    let mut file = FAMILY_LOCAL.to_be_bytes().to_vec();
    for field in [
        hostname().as_bytes(),
        b"0",
        COOKIE_PROTOCOL.as_bytes(),
        X_COOKIE,
    ] {
        file.extend((field.len() as u16).to_be_bytes());
        file.extend(field);
    }
    file
}

/// What the shell printed until `marker` came.
async fn read_until(shell: &mut russh::Channel<russh::client::Msg>, marker: &str) -> String {
    let mut out = Vec::new();
    let reading = async {
        while let Some(message) = shell.wait().await {
            if let ChannelMsg::Data { data } = message {
                out.extend_from_slice(&data);
                if String::from_utf8_lossy(&out).contains(marker) {
                    return;
                }
            }
        }
    };
    let ended = tokio::time::timeout(Duration::from_secs(30), reading).await;
    let out = String::from_utf8_lossy(&out).into_owned();
    assert!(ended.is_ok(), "no {marker} in: {out}");
    out
}

#[test]
#[ignore = "needs Docker"]
fn x11_programs_on_openssh_reach_this_x_server_with_its_own_cookie() {
    let server = start();
    let folder = tempfile::tempdir().unwrap();
    let host_key = server
        .container
        .exec("cat /etc/ssh/ssh_host_ed25519_key.pub");
    let mut key = host_key.split_whitespace();
    let known_hosts = folder.path().join("known_hosts");
    std::fs::write(
        &known_hosts,
        format!(
            "[127.0.0.1]:{} {} {}\n",
            server.port,
            key.next().unwrap(),
            key.next().unwrap()
        ),
    )
    .unwrap();
    let mut secrets = Secrets::default();
    secrets.0.insert(
        SecretRef::password("x11", "127.0.0.1", server.port),
        PASSWORD.to_string(),
    );
    // XQuartz's way: the display is a socket at a path.
    let socket = folder.path().join("x:0");
    let display = socket.display().to_string();
    let authority_file = folder.path().join("Xauthority");
    std::fs::write(&authority_file, authority()).unwrap();
    let connector = SshConnector::new(known_hosts, Arc::new(secrets))
        .with_agent(AgentLocation::None)
        .with_default_key_dir(None)
        .with_x11(X11Location::At {
            display: display.clone(),
            authority: Some(authority_file),
        });
    let mut login = HostLogin::new("127.0.0.1", server.port, "x11", LoginMethod::Password);
    login.x11_forwarding = true;
    let config = SshConnectionConfig::from(&login);

    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        // The X server: every setup that reaches it is kept and refused,
        // so the program ends.
        let x_server = tokio::net::UnixListener::bind(&socket).unwrap();
        let (reached, mut setups) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut program, _)) = x_server.accept().await {
                let reached = reached.clone();
                tokio::spawn(async move {
                    use tokio::io::AsyncWriteExt as _;
                    if let Ok(setup) = Setup::read(&mut program).await {
                        let _ = reached.send((setup.name.clone(), setup.data.to_vec()));
                        let _ = program.write_all(&setup.refusal("test")).await;
                    }
                });
            }
        });

        let log = Arc::new(Mutex::new(Vec::new()));
        let told = log.clone();
        // The shutdown this test never sends; `SshPrompts` watches its receiver.
        let (_shutdown, shutdown) = tokio::sync::watch::channel(false);
        let broker = Arc::new(
            SshPrompts::new(Arc::new(|_| false), shutdown)
                .non_interactive()
                .logging(Arc::new(move |entry: LogEntry| {
                    told.lock().unwrap().push(entry.event);
                })),
        );
        let (handle, _, x11) = connector
            .connect_terminal(&config, broker)
            .await
            .expect("the connection opens");
        let mut shell = open_shell(&handle, "xterm", PtySize::default(), x11.as_deref())
            .await
            .expect("the shell starts");
        assert_eq!(*x11.unwrap().carrying().borrow(), Some(0), "sshd forwards");

        // A real program, with the cookie sshd gave it from ours.
        write_shell(
            &shell,
            b"xdpyinfo >/dev/null 2>&1; echo XDPYINFO=$?\n".to_vec(),
        )
        .await
        .unwrap();
        let out = read_until(&mut shell, "XDPYINFO=1").await;
        let (name, cookie) = setups.try_recv().expect("xdpyinfo reached the X server");
        assert_eq!(name, COOKIE_PROTOCOL.as_bytes(), "{out}");
        assert_eq!(cookie, X_COOKIE);

        // A program with a cookie of its own, through sshd's display socket.
        let stranger = format!(
            "bash -c 'n=${{DISPLAY#*:}}; n=${{n%%.*}}; exec 3<>/dev/tcp/127.0.0.1/$((6000 + n)); \
             printf %s {STRANGER_B64} | base64 -d >&3; \
             printf \"REPLY=%s\\n\" \"$(head -c 1 <&3 | od -An -tu1 | tr -d \" \")\"'\n"
        );
        write_shell(&shell, stranger.into_bytes()).await.unwrap();
        // 0: what an X server answers a setup it refuses with.
        read_until(&mut shell, "REPLY=0").await;
        assert!(setups.try_recv().is_err(), "the stranger stayed out");
        let events = log.lock().unwrap().clone();
        assert!(events.contains(&LogEvent::X11WrongCookie), "{events:?}");
        assert!(
            events.contains(&LogEvent::X11Forwarding { display }),
            "{events:?}"
        );
        crate::hang_up(handle, "test finished").await;
    });
}
