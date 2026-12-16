//! Which secret a connection needs, and where it reads the saved ones.
//! Each app keeps its secrets in its own platform's keychain; the
//! connection only ever asks for one by its [`SecretRef`].

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use zeroize::Zeroizing;

/// The identity of one secret.
///
/// A login password belongs to the user and endpoint it logs in to, not to
/// a saved host: renaming or copying a host keeps it, and hosts of the same
/// user and endpoint share it. A passphrase belongs to its key file, so one
/// key is asked about once. A password credential's password belongs to the
/// credential, shared by the hosts that use it. A proxy's password belongs
/// to the proxy's address and user, shared by the hosts behind it. A
/// one-time code's secret belongs to the saved host that fills its codes in,
/// whoever it logs in as, and so does what a login rule sends hidden.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SecretRef {
    /// The login password of an SSH endpoint.
    Password {
        user: String,
        host: String,
        port: u16,
    },
    /// The passphrase of a private key file.
    Passphrase { key_path: String },
    /// A password credential's password, by the credential's random
    /// `keychain_id` that is never reused.
    Credential { keychain_id: String },
    /// The password of an HTTP or SOCKS5 proxy.
    Proxy {
        user: String,
        host: String,
        port: u16,
    },
    /// The secret a saved host's one-time codes come from (TOTP), by the
    /// host's public id.
    Totp { host: String },
    /// What one of a saved Telnet host's login rules sends hidden (an
    /// `enable` password), by the host's public id and the rule's id.
    LoginRule { host: String, rule: String },
    /// The API key of a model service of the AI assistant, by the
    /// service's public id.
    AiKey { provider: String },
    /// A JumpServer source's secret (its login password, or an AccessKey
    /// secret), by the source's random `keychain_id` that is never reused.
    /// The hosts behind one source share it.
    JumpServer { keychain_id: String },
    /// The password of a connection that is not saved (an external or quick
    /// connection), by that temporary host's id. Only ever held in memory,
    /// never in a keychain.
    Temporary { host: u64 },
    /// The sync keyring (`shellrs_sync::Keyring`), one per device: with it,
    /// sync does not ask for the sync password each time.
    SyncKeyring,
    /// The login secret of the server sync goes through (a WebDAV password,
    /// an S3 secret key), one per device: a device syncs to one place at a
    /// time.
    SyncLogin,
}

impl SecretRef {
    pub fn password(user: impl Into<String>, host: impl Into<String>, port: u16) -> Self {
        Self::Password {
            user: user.into(),
            host: host.into(),
            port,
        }
    }

    pub fn passphrase(key_path: impl AsRef<Path>) -> Self {
        Self::Passphrase {
            key_path: key_path.as_ref().display().to_string(),
        }
    }

    pub fn credential(keychain_id: impl Into<String>) -> Self {
        Self::Credential {
            keychain_id: keychain_id.into(),
        }
    }

    pub fn proxy(user: impl Into<String>, host: impl Into<String>, port: u16) -> Self {
        Self::Proxy {
            user: user.into(),
            host: host.into(),
            port,
        }
    }

    pub fn totp(host: impl Into<String>) -> Self {
        Self::Totp { host: host.into() }
    }

    pub fn login_rule(host: impl Into<String>, rule: impl Into<String>) -> Self {
        Self::LoginRule {
            host: host.into(),
            rule: rule.into(),
        }
    }

    pub fn ai_key(provider: impl Into<String>) -> Self {
        Self::AiKey {
            provider: provider.into(),
        }
    }

    pub fn jumpserver(keychain_id: impl Into<String>) -> Self {
        Self::JumpServer {
            keychain_id: keychain_id.into(),
        }
    }

    pub fn temporary(host: u64) -> Self {
        Self::Temporary { host }
    }

    /// The keychain entry's account name. Its prefix says the kind, readable
    /// as it is in Keychain Access. Saved secrets are found by it, so it
    /// never changes.
    pub fn account(&self) -> String {
        match self {
            Self::Password { user, host, port } => format!("password:{user}@{host}:{port}"),
            Self::Passphrase { key_path } => format!("passphrase:{key_path}"),
            Self::Credential { keychain_id } => format!("credential:{keychain_id}"),
            Self::Proxy { user, host, port } => format!("proxy:{user}@{host}:{port}"),
            Self::Totp { host } => format!("totp:{host}"),
            Self::LoginRule { host, rule } => format!("login_rule:{host}:{rule}"),
            Self::AiKey { provider } => format!("ai_key:{provider}"),
            Self::JumpServer { keychain_id } => format!("jumpserver:{keychain_id}"),
            Self::Temporary { host } => format!("temporary:{host}"),
            Self::SyncKeyring => "sync:keyring".into(),
            Self::SyncLogin => "sync:login".into(),
        }
    }
}

/// Where a connection reads the secrets saved for it.
///
/// It may block (a keychain may ask the user for access), so a connection
/// reads only what the server asks for, and never on an async worker: see
/// [`read_secret`].
pub trait SecretSource: Send + Sync + 'static {
    /// The saved secret, or `Ok(None)` when none is saved.
    fn secret(&self, secret: &SecretRef) -> Result<Option<Zeroizing<String>>>;

    /// The user typed `value` for `secret` and it was right: the server
    /// let the login in with the password (or got partway with it), the
    /// passphrase unlocked the key. A source that keeps such answers for
    /// the next connection ([`RememberedSecrets`]) keeps it; a keychain never
    /// does, nothing typed is saved unasked. It must not block: it is called
    /// on the async workers.
    fn accepted(&self, secret: &SecretRef, value: &str) {
        let _ = (secret, value);
    }
}

pub type SharedSecretSource = Arc<dyn SecretSource>;

/// What the user typed for one tab's connections and the server accepted,
/// kept in memory only, as long as the tab: its reconnections, and the tabs
/// opened from it (复制会话, 打开 SFTP), log in without asking again, as
/// Xshell's do (issue #156). A host that saves no password is asked once
/// per tab rather than once per connection.
///
/// A handle: clones share one memory, as a tab and its connections do.
/// A tab opened from another takes [`Self::copy`], a memory of its own.
#[derive(Clone, Default)]
pub struct RememberedSecrets(Arc<Mutex<HashMap<SecretRef, Zeroizing<String>>>>);

impl RememberedSecrets {
    /// A memory of its own with the same secrets in it.
    pub fn copy(&self) -> Self {
        Self(Arc::new(Mutex::new(self.secrets().clone())))
    }

    /// `inner` with what this memory keeps read first, and what the user
    /// types and is accepted kept here.
    pub fn over(&self, inner: SharedSecretSource) -> SharedSecretSource {
        Arc::new(Remembering {
            remembered: self.clone(),
            inner,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.secrets().is_empty()
    }

    fn secrets(&self) -> std::sync::MutexGuard<'_, HashMap<SecretRef, Zeroizing<String>>> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }
}

/// Never the secrets themselves.
impl std::fmt::Debug for RememberedSecrets {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "RememberedSecrets({} kept)",
            self.secrets().len()
        )
    }
}

/// See [`RememberedSecrets::over`].
struct Remembering {
    remembered: RememberedSecrets,
    inner: SharedSecretSource,
}

impl SecretSource for Remembering {
    fn secret(&self, secret: &SecretRef) -> Result<Option<Zeroizing<String>>> {
        if let Some(kept) = self.remembered.secrets().get(secret) {
            return Ok(Some(kept.clone()));
        }
        self.inner.secret(secret)
    }

    fn accepted(&self, secret: &SecretRef, value: &str) {
        self.remembered
            .secrets()
            .insert(secret.clone(), Zeroizing::new(value.to_string()));
    }
}

/// Read a saved secret off the async workers. A source that errors, is
/// locked, or holds an empty value counts as nothing saved: the connection
/// then falls back to asking, which is always better than refusing to
/// connect.
pub async fn read_secret(
    secrets: &SharedSecretSource,
    secret: &SecretRef,
) -> Option<Zeroizing<String>> {
    let (secrets, secret) = (secrets.clone(), secret.clone());
    tokio::task::spawn_blocking(move || secrets.secret(&secret))
        .await
        .ok()?
        .ok()
        .flatten()
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use anyhow::Result;
    use zeroize::Zeroizing;

    use super::{RememberedSecrets, SecretRef, SecretSource};

    /// A keychain with one password saved.
    struct Keychain;

    impl SecretSource for Keychain {
        fn secret(&self, secret: &SecretRef) -> Result<Option<Zeroizing<String>>> {
            Ok((*secret == SecretRef::password("root", "saved", 22))
                .then(|| Zeroizing::new("from the keychain".into())))
        }
    }

    fn read(source: &dyn SecretSource, secret: &SecretRef) -> Option<String> {
        source
            .secret(secret)
            .unwrap()
            .map(|value| value.to_string())
    }

    #[test]
    fn remembered_secrets_are_read_first_and_kept_by_tab() {
        let typed = RememberedSecrets::default();
        let source = typed.over(Arc::new(Keychain));
        let (saved, asked) = (
            SecretRef::password("root", "saved", 22),
            SecretRef::password("root", "asked", 22),
        );
        assert_eq!(read(&*source, &saved).as_deref(), Some("from the keychain"));
        assert_eq!(read(&*source, &asked), None);

        source.accepted(&asked, "typed");
        source.accepted(&saved, "typed again");
        assert_eq!(read(&*source, &asked).as_deref(), Some("typed"));
        assert_eq!(read(&*source, &saved).as_deref(), Some("typed again"));
        // Another connection of the tab shares them.
        let again = typed.over(Arc::new(Keychain));
        assert_eq!(read(&*again, &asked).as_deref(), Some("typed"));

        // A tab opened from it has them, and keeps its own from then on.
        let copy = typed.copy();
        let opened = copy.over(Arc::new(Keychain));
        assert_eq!(read(&*opened, &asked).as_deref(), Some("typed"));
        opened.accepted(&asked, "changed");
        assert_eq!(read(&*source, &asked).as_deref(), Some("typed"));

        // A keychain keeps nothing it is told.
        Keychain.accepted(&asked, "typed");
        assert_eq!(read(&Keychain, &asked), None);
    }

    #[test]
    fn remembered_secrets_never_print() {
        let typed = RememberedSecrets::default();
        typed
            .over(Arc::new(Keychain))
            .accepted(&SecretRef::password("root", "h", 22), "hunter2");
        let printed = format!("{typed:?}");
        assert!(!printed.contains("hunter2"), "{printed}");
        assert_eq!(printed, "RememberedSecrets(1 kept)");
    }

    #[test]
    fn password_accounts_name_the_endpoint() {
        let secret = SecretRef::password("root", "10.0.1.12", 22);
        assert_eq!(secret.account(), "password:root@10.0.1.12:22");
    }

    #[test]
    fn passphrase_accounts_name_the_key_file() {
        let secret = SecretRef::passphrase("/Users/me/.ssh/id_ed25519");
        assert_eq!(secret.account(), "passphrase:/Users/me/.ssh/id_ed25519");
    }

    #[test]
    fn credential_accounts_name_the_keychain_id() {
        let secret = SecretRef::credential("Jwg5rHvXCxw89paM");
        assert_eq!(secret.account(), "credential:Jwg5rHvXCxw89paM");
    }

    #[test]
    fn proxy_accounts_name_the_proxy_and_its_user() {
        let secret = SecretRef::proxy("me", "127.0.0.1", 7890);
        assert_eq!(secret.account(), "proxy:me@127.0.0.1:7890");
    }

    #[test]
    fn one_time_code_accounts_name_the_host() {
        let secret = SecretRef::totp("Jwg5rHvXCxw89paM");
        assert_eq!(secret.account(), "totp:Jwg5rHvXCxw89paM");
    }

    #[test]
    fn login_rule_accounts_name_the_host_and_the_rule() {
        let secret = SecretRef::login_rule("Jwg5rHvXCxw89paM", "k3P9xQ2m");
        assert_eq!(secret.account(), "login_rule:Jwg5rHvXCxw89paM:k3P9xQ2m");
    }

    #[test]
    fn model_service_accounts_name_the_service() {
        let secret = SecretRef::ai_key("Jwg5rHvXCxw89paM");
        assert_eq!(secret.account(), "ai_key:Jwg5rHvXCxw89paM");
    }

    #[test]
    fn jumpserver_accounts_name_the_source() {
        let secret = SecretRef::jumpserver("Jwg5rHvXCxw89paM");
        assert_eq!(secret.account(), "jumpserver:Jwg5rHvXCxw89paM");
    }

    #[test]
    fn other_accounts_are_fixed() {
        assert_eq!(SecretRef::temporary(7).account(), "temporary:7");
        assert_eq!(SecretRef::SyncKeyring.account(), "sync:keyring");
        assert_eq!(SecretRef::SyncLogin.account(), "sync:login");
    }

    #[test]
    fn accounts_of_different_kinds_never_collide() {
        let accounts = [
            SecretRef::password("root", "10.0.1.12", 22),
            SecretRef::passphrase("root@10.0.1.12:22"),
            SecretRef::credential("root@10.0.1.12:22"),
            SecretRef::proxy("root", "10.0.1.12", 22),
            SecretRef::totp("root@10.0.1.12:22"),
            SecretRef::login_rule("root@10.0.1.12", "22"),
            SecretRef::ai_key("root@10.0.1.12:22"),
            SecretRef::jumpserver("root@10.0.1.12:22"),
            SecretRef::temporary(22),
            SecretRef::SyncKeyring,
            SecretRef::SyncLogin,
        ]
        .map(|secret| secret.account());
        for (ix, account) in accounts.iter().enumerate() {
            assert!(!accounts[ix + 1..].contains(account), "{account}");
        }
    }
}
