//! The algorithms ShellRS offers a server: OpenSSH's defaults, and for a
//! host that allows old ones ([`HostLogin::legacy_algorithms`], issue #4)
//! the ciphers and key exchanges OpenSSH has dropped from them, last.
//!
//! Offering an old algorithm last costs a server with a newer one nothing:
//! each side's list is part of the exchange hash the server signs, so a
//! connection agrees on the first of ShellRS's that the server has, and no
//! one in between can strike the newer ones. Only a server that has none of
//! them settles on an old one.
//!
//! [`HostLogin::legacy_algorithms`]: crate::HostLogin::legacy_algorithms

use std::borrow::Cow;

use russh::{AlgorithmKind, cipher, kex, mac};

use super::error::{RouteFailure, find_cause};

/// The key exchanges ShellRS offers, in OpenSSH's order: russh's own list
/// leaves out the NIST curves, which servers without curve25519 (Apache
/// SSHD, as many bastion hosts run) settle on with OpenSSH.
const KEX_ORDER: &[kex::Name] = &[
    kex::MLKEM768X25519_SHA256,
    kex::CURVE25519,
    kex::CURVE25519_PRE_RFC_8731,
    kex::ECDH_SHA2_NISTP256,
    kex::ECDH_SHA2_NISTP384,
    kex::ECDH_SHA2_NISTP521,
    kex::DH_GEX_SHA256,
    kex::DH_G16_SHA512,
    kex::DH_G18_SHA512,
    kex::DH_G17_SHA512,
    kex::DH_G15_SHA512,
    kex::DH_G14_SHA256,
];

/// What a client says in its key exchanges besides them: that it takes
/// extensions, and OpenSSH's strict key exchange (Terrapin's fix).
const KEX_EXTENSIONS: &[kex::Name] = &[
    kex::EXTENSION_SUPPORT_AS_CLIENT,
    kex::EXTENSION_SUPPORT_AS_SERVER,
    kex::EXTENSION_OPENSSH_STRICT_KEX_AS_CLIENT,
    kex::EXTENSION_OPENSSH_STRICT_KEX_AS_SERVER,
];

/// The MACs ShellRS offers: russh's, which leave out SHA-1, and SHA-1's
/// after them, as OpenSSH still offers it by default.
const MAC_ORDER: &[mac::Name] = &[
    mac::HMAC_SHA512_ETM,
    mac::HMAC_SHA256_ETM,
    mac::HMAC_SHA1_ETM,
    mac::HMAC_SHA512,
    mac::HMAC_SHA256,
    mac::HMAC_SHA1,
];

/// The key exchanges a host that allows old algorithms offers last: with
/// SHA-1, which OpenSSH no longer offers by default.
const LEGACY_KEX: &[kex::Name] = &[kex::DH_G14_SHA1, kex::DH_GEX_SHA1, kex::DH_G1_SHA1];

/// The ciphers a host that allows old algorithms offers last: AES in CBC
/// mode, which OpenSSH no longer offers by default. Not 3DES, which russh
/// builds only on request and servers with AES never need.
const LEGACY_CIPHERS: &[cipher::Name] = &[
    cipher::AES_128_CBC,
    cipher::AES_192_CBC,
    cipher::AES_256_CBC,
];

/// What ShellRS offers a server, with the old algorithms last when
/// `legacy`.
pub(crate) fn preferred(legacy: bool) -> russh::Preferred {
    let defaults = russh::Preferred::default();
    let old_kex: &[kex::Name] = if legacy { LEGACY_KEX } else { &[] };
    let old_ciphers: &[cipher::Name] = if legacy { LEGACY_CIPHERS } else { &[] };
    russh::Preferred {
        kex: [KEX_ORDER, old_kex, KEX_EXTENSIONS].concat().into(),
        cipher: [&defaults.cipher[..], old_ciphers].concat().into(),
        mac: Cow::Borrowed(MAC_ORDER),
        ..defaults
    }
}

/// Whether the server of `error` had nothing ShellRS offers by default of
/// some kind but has an old one ShellRS offers a host that allows them: so
/// allowed, the connection gets past it.
pub fn legacy_algorithms_would_help(error: &russh::Error) -> bool {
    let russh::Error::NoCommonAlgo { kind, theirs, .. } = error else {
        return false;
    };
    let old: Vec<&str> = match kind {
        AlgorithmKind::Kex => LEGACY_KEX.iter().map(AsRef::as_ref).collect(),
        AlgorithmKind::Cipher => LEGACY_CIPHERS.iter().map(AsRef::as_ref).collect(),
        _ => return false,
    };
    theirs.iter().any(|name| old.contains(&name.as_str()))
}

/// [`legacy_algorithms_would_help`] for the host's own server, not a jump
/// host's on the way, which has a login of its own.
pub fn host_needs_legacy_algorithms(error: &anyhow::Error) -> bool {
    find_cause::<RouteFailure>(error).is_none()
        && find_cause::<russh::Error>(error).is_some_and(legacy_algorithms_would_help)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Weak};
    use std::time::Duration;

    use anyhow::Result;
    use tokio::sync::watch;
    use zeroize::Zeroizing;

    use super::*;
    use crate::testing::{TEST_PASSWORD, TEST_USER, TestServer};
    use crate::{
        ConnectionPromptReply, HostLogin, LoginMethod, SecretRef, SecretSource,
        SshConnectionConfig, SshConnector, SshPrompts,
    };

    struct Saved;

    impl SecretSource for Saved {
        fn secret(&self, _: &SecretRef) -> Result<Option<Zeroizing<String>>> {
            Ok(Some(Zeroizing::new(TEST_PASSWORD.into())))
        }
    }

    /// Log in as `login` says, trusting the server's key.
    async fn log_in(data: &std::path::Path, login: &HostLogin) -> Result<()> {
        let connector = SshConnector::new(data.join("known_hosts"), Arc::new(Saved));
        let (_shutdown, shutdown) = watch::channel(false);
        let broker = Arc::new_cyclic(|broker: &Weak<SshPrompts>| {
            let broker = broker.clone();
            SshPrompts::new(
                Arc::new(move |prompt| {
                    if let Some(broker) = broker.upgrade() {
                        broker.respond(prompt.request_id(), ConnectionPromptReply::TrustAndSave);
                    }
                    true
                }),
                shutdown,
            )
        });
        let (handle, _) = tokio::time::timeout(
            Duration::from_secs(20),
            connector.connect(&SshConnectionConfig::from(login), broker),
        )
        .await
        .expect("in time")?;
        crate::hang_up(handle, "test finished").await;
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_server_with_only_old_algorithms_is_reached_once_they_are_allowed() {
        let data = tempfile::tempdir().unwrap();
        // As old bastion hosts are (issue #4): CBC, SHA-1's MAC and key
        // exchange.
        let old = russh::Preferred {
            kex: Cow::Borrowed(&[kex::DH_G14_SHA1, kex::EXTENSION_SUPPORT_AS_SERVER]),
            cipher: Cow::Borrowed(&[cipher::AES_128_CBC]),
            mac: Cow::Borrowed(&[mac::HMAC_SHA1]),
            ..russh::Preferred::default()
        };
        let server = TestServer::start_offering(data.path().into(), old)
            .await
            .unwrap();
        let mut login = HostLogin::new("127.0.0.1", server.port, TEST_USER, LoginMethod::Password);

        let refused = log_in(data.path(), &login).await.unwrap_err();
        assert!(host_needs_legacy_algorithms(&refused), "{refused:#}");

        login.legacy_algorithms = true;
        log_in(data.path(), &login).await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_server_with_newer_algorithms_agrees_on_them_either_way() {
        let data = tempfile::tempdir().unwrap();
        // Only SHA-1's MAC beside CTR: OpenSSH's defaults reach it, so
        // ShellRS's do too.
        let sha1 = russh::Preferred {
            cipher: Cow::Borrowed(&[cipher::AES_128_CTR, cipher::AES_128_CBC]),
            mac: Cow::Borrowed(&[mac::HMAC_SHA1]),
            ..russh::Preferred::default()
        };
        let server = TestServer::start_offering(data.path().into(), sha1)
            .await
            .unwrap();
        let mut login = HostLogin::new("127.0.0.1", server.port, TEST_USER, LoginMethod::Password);
        log_in(data.path(), &login).await.unwrap();
        login.legacy_algorithms = true;
        log_in(data.path(), &login).await.unwrap();
    }

    /// Issue #183: Huawei VRP pads both scalars of its P-521 signature with
    /// a zero byte, which OpenSSH takes and a strict decoder refuses.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_server_padding_its_p521_signature_is_reached() {
        let data = tempfile::tempdir().unwrap();
        let p521 = russh::keys::Algorithm::Ecdsa {
            curve: russh::keys::EcdsaCurve::NistP521,
        };
        let server = TestServer::start_keyed(data.path().into(), p521)
            .await
            .unwrap();
        let port = padding_signatures(server.port).await;
        let login = HostLogin::new("127.0.0.1", port, TEST_USER, LoginMethod::Password);
        log_in(data.path(), &login).await.unwrap();
    }

    /// A proxy in front of the server on `server_port` that pads the
    /// scalars of the signature in the first key exchange's reply, as
    /// Huawei VRP does: that packet is sent before encryption, and the
    /// exchange hash the signature signs leaves the signature out.
    async fn padding_signatures(server_port: u16) -> u16 {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        use tokio::net::{TcpListener, TcpStream};

        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let server = TcpStream::connect(("127.0.0.1", server_port)).await?;
                    let (mut from_client, mut to_client) = client.into_split();
                    let (from_server, mut to_server) = server.into_split();
                    tokio::spawn(
                        async move { tokio::io::copy(&mut from_client, &mut to_server).await },
                    );
                    let mut from_server = BufReader::new(from_server);
                    let mut version = Vec::new();
                    from_server.read_until(b'\n', &mut version).await?;
                    to_client.write_all(&version).await?;
                    loop {
                        let length = from_server.read_u32().await?;
                        let mut packet = vec![0; length as usize];
                        from_server.read_exact(&mut packet).await?;
                        let payload = &packet[1..packet.len() - usize::from(packet[0])];
                        // SSH_MSG_KEX_ECDH_REPLY
                        if payload[0] != 31 {
                            to_client.write_all(&length.to_be_bytes()).await?;
                            to_client.write_all(&packet).await?;
                            continue;
                        }
                        to_client.write_all(&framed(&padded(payload))).await?;
                        break;
                    }
                    tokio::io::copy(&mut from_server, &mut to_client).await?;
                    anyhow::Ok(())
                });
            }
        });
        port
    }

    /// The key exchange reply `payload` with a zero byte before each of
    /// its signature's scalars.
    fn padded(payload: &[u8]) -> Vec<u8> {
        fn take<'a>(data: &mut &'a [u8]) -> &'a [u8] {
            let length = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
            let (taken, rest) = data[4..].split_at(length);
            *data = rest;
            taken
        }
        fn put(out: &mut Vec<u8>, field: &[u8]) {
            out.extend((field.len() as u32).to_be_bytes());
            out.extend(field);
        }
        let mut rest = &payload[1..];
        let host_key = take(&mut rest);
        let ephemeral = take(&mut rest);
        let mut signature = take(&mut rest);
        let algorithm = take(&mut signature);
        assert_eq!(algorithm, b"ecdsa-sha2-nistp521");
        let mut scalars = take(&mut signature);
        let mut padded_scalars = Vec::new();
        for _ in 0..2 {
            put(&mut padded_scalars, &[&[0], take(&mut scalars)].concat());
        }
        let mut padded_signature = Vec::new();
        put(&mut padded_signature, algorithm);
        put(&mut padded_signature, &padded_scalars);
        let mut out = vec![payload[0]];
        put(&mut out, host_key);
        put(&mut out, ephemeral);
        put(&mut out, &padded_signature);
        out
    }

    /// `payload` as an unencrypted packet: padded to a multiple of 8 bytes,
    /// with at least 4 bytes of padding.
    fn framed(payload: &[u8]) -> Vec<u8> {
        let mut padding = 8 - (5 + payload.len()) % 8;
        if padding < 4 {
            padding += 8;
        }
        let length = (1 + payload.len() + padding) as u32;
        let mut out = length.to_be_bytes().to_vec();
        out.push(padding as u8);
        out.extend(payload);
        out.extend(std::iter::repeat_n(0, padding));
        out
    }

    fn names<T: AsRef<str>>(list: &[T]) -> Vec<&str> {
        list.iter().map(AsRef::as_ref).collect()
    }

    #[test]
    fn the_old_algorithms_come_last_and_only_when_allowed() {
        let usual = preferred(false);
        let allowing = preferred(true);
        for old in names(LEGACY_KEX) {
            assert!(!names(&usual.kex).contains(&old), "{old}");
        }
        for old in names(LEGACY_CIPHERS) {
            assert!(!names(&usual.cipher).contains(&old), "{old}");
        }
        // After every newer one, and before what a client only says.
        let kex = names(&allowing.kex);
        assert_eq!(
            kex[..KEX_ORDER.len() + LEGACY_KEX.len()],
            [names(KEX_ORDER), names(LEGACY_KEX)].concat()
        );
        assert_eq!(
            kex[kex.len() - KEX_EXTENSIONS.len()..],
            names(KEX_EXTENSIONS)
        );
        let ciphers = names(&allowing.cipher);
        assert_eq!(
            ciphers,
            [names(&usual.cipher), names(LEGACY_CIPHERS)].concat()
        );
        // The rest is the same either way; SHA-1's MACs as OpenSSH's.
        assert_eq!(usual.mac, allowing.mac);
        assert_eq!(usual.key, allowing.key);
        assert!(names(&usual.mac).ends_with(&["hmac-sha1"]));
        assert!(names(&usual.mac).contains(&"hmac-sha1-etm@openssh.com"));
    }

    #[test]
    fn only_a_server_with_an_old_algorithm_of_the_kind_needs_them() {
        let refused = |kind, theirs: &[&str]| russh::Error::NoCommonAlgo {
            kind,
            ours: Vec::new(),
            theirs: theirs.iter().map(|name| name.to_string()).collect(),
        };
        // Issue #4: a bastion host's ciphers.
        assert!(legacy_algorithms_would_help(&refused(
            AlgorithmKind::Cipher,
            &["aes128-cbc"]
        )));
        assert!(legacy_algorithms_would_help(&refused(
            AlgorithmKind::Kex,
            &["diffie-hellman-group1-sha1"]
        )));
        // Nothing ShellRS has, old or not.
        assert!(!legacy_algorithms_would_help(&refused(
            AlgorithmKind::Cipher,
            &["arcfour", "blowfish-cbc"]
        )));
        // An old name of another kind.
        assert!(!legacy_algorithms_would_help(&refused(
            AlgorithmKind::Mac,
            &["aes128-cbc"]
        )));
        assert!(!legacy_algorithms_would_help(&russh::Error::Disconnect));

        // The host's own server, not a jump host's.
        let error = || anyhow::Error::from(refused(AlgorithmKind::Cipher, &["aes128-cbc"]));
        assert!(host_needs_legacy_algorithms(&error().context("handshake")));
        let at_jump = crate::wrap(
            RouteFailure::Jump {
                name: "jump".into(),
            },
            error(),
        );
        assert!(!host_needs_legacy_algorithms(&at_jump));
    }
}
