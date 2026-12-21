//! X11 forwarding against a real OpenSSH server, in a container with
//! `X11Forwarding yes`: a shell whose `x11-req` made the server open a
//! display socket there gets a channel for every program that touches it,
//! and the tunnel yields each channel with the program's setup packet
//! untouched — the packet the local bridge rewrites with the machine's own
//! cookie. Here the packet's name and data are whatever the test wrote, so
//! the header is asked exactly what a display server would be told.
//!
//! Needs Docker; run with `cargo test -p shellrs-ssh -- --ignored x11`
//! (CI: `ssh.yml`).

use std::collections::HashMap;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use tokio::io::AsyncReadExt;
use zeroize::Zeroizing;

use crate::{
    AgentLocation, HostLogin, LoginMethod, PtySize, SecretRef, SecretSource, SshConnectionConfig,
    SshConnector, SshPrompts, open_shell_x11, write_shell,
};

/// The password the `x11` user signs in with.
const PASSWORD: &str = "x11-password";
/// The port sshd listens on in the container.
const PORT: u16 = 2222;

/// A 48-byte little-endian setup packet: the header (byte order `'l'`,
/// major 11, an 18-byte name, a 16-byte data), the name
/// `MIT-MAGIC-COOKIE-1` padded, and a made-up cookie the program believes
/// it was given. OpenSSH forwards it blindly — exactly what the bridge
/// rewrites on the way to the local server.
const SETUP_B64: &str = "bAALAAAAEgAQAAAATUlULU1BR0lDLUNPT0tJRS0xAAAAAQIDBAUGBwgJCgsMDQ4P";

/// What the container runs: sshd with X11 forwarding on, and one user,
/// `x11`, whose password is [`PASSWORD`].
const SETUP: &str = r#"set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq >/dev/null
apt-get install -y -qq openssh-server xauth >/dev/null
mkdir -p /run/sshd
useradd -m -s /bin/bash x11
echo "x11:x11-password" | chpasswd
printf 'X11Forwarding yes\nX11UseLocalhost yes\nPermitRootLogin yes\nPasswordAuthentication yes\nKbdInteractiveAuthentication no\nUsePAM no\n' > /etc/ssh/sshd_config.d/x11test.conf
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

/// A connector that trusts the server's key and knows the user's
/// password. The folder is never read, but it must outlive
/// the test: it holds the `known_hosts` the connector read when it was made.
struct Client {
    connector: SshConnector,
    _folder: tempfile::TempDir,
}

fn client_of(server: &Server) -> Client {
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
    let connector = SshConnector::new(known_hosts, Arc::new(secrets))
        .with_agent(AgentLocation::None)
        .with_default_key_dir(None);
    Client {
        connector,
        _folder: folder,
    }
}

/// A shell that asked for X11: a program of its connects to the display
/// socket the server opened and sends its setup packet; the server opens
/// the channel the tunnel yields, and the packet comes through untouched.
#[test]
#[ignore = "needs Docker"]
fn the_server_opens_an_x11_channel_with_the_setup_packet() {
    let server = start();
    let client = client_of(&server);
    let mut login = HostLogin::new("127.0.0.1", server.port, "x11", LoginMethod::Password);
    login.x11_forwarding = true;
    let config = SshConnectionConfig::from(&login);
    // The shutdown this test never sends; `SshPrompts` watches its receiver.
    let (_shutdown, shutdown) = tokio::sync::watch::channel(false);
    let broker = Arc::new(SshPrompts::new(Arc::new(|_| false), shutdown).non_interactive());
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let (handle, _fingerprint, mut tunnel) = client
            .connector
            .connect_x11(&config, broker)
            .await
            .expect("the connection opens");
        let shell = open_shell_x11(
            &handle,
            "xterm-256color",
            PtySize::default(),
            tunnel.cookie(),
        )
        .await
        .expect("a shell whose x11-req is taken");

        // The program: decode the setup packet, then send it through the
        // socket sshd listens on (`X11UseLocalhost yes`, display :10).
        let command = format!(
            "printf '{}' | base64 -d >/tmp/setup.bin && \
             bash -c 'exec 3<>/dev/tcp/127.0.0.1/6010; cat /tmp/setup.bin >&3; sleep 5'",
            SETUP_B64
        );
        write_shell(&shell, format!("{command}\n").into_bytes())
            .await
            .expect("the program is started");

        // The server's channel arrives with the setup packet untouched.
        let channel = tokio::time::timeout(Duration::from_secs(10), tunnel.next())
            .await
            .expect("an X11 channel opens in time")
            .expect("the connection outlives the program");
        let mut stream = channel.into_stream();
        let mut packet = vec![0; 48];
        stream
            .read_exact(&mut packet)
            .await
            .expect("the setup packet comes through");
        assert_eq!(packet[0], b'l', "little endian");
        assert_eq!(
            u16::from_le_bytes([packet[2], packet[3]]),
            11,
            "major version"
        );
        assert_eq!(
            u16::from_le_bytes([packet[6], packet[7]]),
            18,
            "the name's length"
        );
        assert_eq!(
            u16::from_le_bytes([packet[8], packet[9]]),
            16,
            "the data's length"
        );
        assert_eq!(&packet[12..30], b"MIT-MAGIC-COOKIE-1");
        assert_eq!(
            &packet[32..48],
            b"\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f"
        );
    });
}
