//! In-process pool of SSH connections shared by the GUI's terminal tabs.
//!
//! Tabs to the same user@host:port share one SshHandle inside this process;
//! no socket file is created.
//!
//! Each pooled entry is a strict two-state machine (`Active(NonZeroUsize)` or
//! `Idle { token }`). Dead, failed, or expired entries are never kept in the
//! pool: they are removed immediately (let it crash) so the next acquire
//! establishes a fresh connection.
//!
//! Each terminal tab runs on a runtime of its own that ends with the tab, and
//! russh runs a connection's session task on the runtime that opened it. So
//! pooled connections are opened, and their idle timers run, on one runtime of
//! the pool's own, which lives as long as the process.

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::Result;
use tokio::sync::Mutex as AsyncMutex;

use super::SshHandle;
use crate::ssh::{SshConnectionConfig, SshConnector, SshPrompts, X11Forwarding};

/// How long an unused pooled connection is kept.
const IDLE: Duration = Duration::from_secs(30 * 60);
const GOODBYE: &str = "ShellRS closed the idle shared connection";

/// Valid lifecycle states of an entry present in the pool.
/// Dead or evicted entries are removed from the map rather than represented here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// One or more tabs currently hold a lease (`>= 1`).
    Active(NonZeroUsize),
    /// Zero tabs hold a lease; an idle timer for `token` is armed.
    Idle { token: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReleaseOutcome {
    StillActive,
    BecameIdle(u64),
    Dropped,
}

impl State {
    fn acquire(self) -> Self {
        match self {
            Self::Active(n) => Self::Active(n.checked_add(1).expect("active tab count overflow")),
            Self::Idle { .. } => Self::Active(NonZeroUsize::MIN),
        }
    }

    fn release(
        self,
        is_closed: bool,
        next_token: impl FnOnce() -> u64,
    ) -> (Option<Self>, ReleaseOutcome) {
        let Self::Active(n) = self else {
            unreachable!("releasing a lease while entry is not Active");
        };
        if let Some(remaining) = NonZeroUsize::new(n.get() - 1) {
            return (Some(Self::Active(remaining)), ReleaseOutcome::StillActive);
        }
        if is_closed {
            return (None, ReleaseOutcome::Dropped);
        }
        let token = next_token();
        (
            Some(Self::Idle { token }),
            ReleaseOutcome::BecameIdle(token),
        )
    }

    fn matches_idle(self, token: u64) -> bool {
        matches!(self, Self::Idle { token: current } if current == token)
    }
}

struct Entry {
    id: u64,
    handle: Arc<SshHandle>,
    fingerprint: String,
    x11: Option<Arc<X11Forwarding>>,
    state: State,
}

type Entries = Mutex<HashMap<String, Entry>>;

fn pool() -> &'static Entries {
    static POOL: OnceLock<Entries> = OnceLock::new();
    POOL.get_or_init(Default::default)
}

/// One lock per key, so two tabs opening the same host at once log in once.
fn key_lock(key: &str) -> Arc<AsyncMutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<AsyncMutex<()>>>>> = OnceLock::new();
    LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(key.to_owned())
        .or_default()
        .clone()
}

/// The pool's runtime, driven by a thread of its own.
fn pool_runtime() -> &'static tokio::runtime::Handle {
    static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("shellrs-ssh-pool".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                tx.send(runtime.handle().clone()).unwrap();
                runtime.block_on(std::future::pending::<()>());
            })
            .unwrap();
        rx.recv().unwrap()
    })
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

/// The pool key of a terminal's login, or None for a shell-only host.
pub(crate) fn pool_key(login: &crate::ssh::HostLogin) -> Option<String> {
    (!login.shell_only).then(|| format!("{}@{}:{}", login.user, login.host, login.port))
}

/// A tab's share of a pooled connection; dropping it gives the share back.
pub(crate) struct PoolLease {
    key: String,
    id: u64,
}

/// A pooled connection handed to a tab.
pub(crate) struct Pooled {
    pub handle: Arc<SshHandle>,
    pub fingerprint: String,
    pub x11: Option<Arc<X11Forwarding>>,
    pub lease: PoolLease,
}

fn pooled(key: &str, entry: &Entry) -> Pooled {
    Pooled {
        handle: entry.handle.clone(),
        fingerprint: entry.fingerprint.clone(),
        x11: entry.x11.clone(),
        lease: PoolLease {
            key: key.to_owned(),
            id: entry.id,
        },
    }
}

/// Take a share of the live pooled connection for key, if there is one.
fn take_live(key: &str) -> Option<Pooled> {
    let mut pool = pool().lock().unwrap();
    let entry = pool.get_mut(key)?;
    if entry.handle.is_closed() {
        pool.remove(key);
        return None;
    }
    entry.state = entry.state.acquire();
    Some(pooled(key, entry))
}

/// Get a connection for a tab: the pooled one for key when it is alive,
/// otherwise a new login, which is then pooled.
pub(crate) async fn acquire(
    key: &str,
    connector: &SshConnector,
    config: &SshConnectionConfig,
    broker: Arc<SshPrompts>,
) -> Result<Pooled> {
    let lock = key_lock(key);
    let _guard = lock.lock().await;
    if let Some(pooled) = take_live(key) {
        return Ok(pooled);
    }
    // Logged in on the pool's runtime, so the connection outlives this tab.
    let (connector, config) = (connector.clone(), config.clone());
    let (handle, fingerprint, x11) = pool_runtime()
        .spawn(async move { connector.connect_terminal(&config, broker).await })
        .await??;
    let entry = Entry {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        handle: Arc::new(handle),
        fingerprint,
        x11,
        state: State::Active(NonZeroUsize::MIN),
    };
    let pooled = pooled(key, &entry);
    pool().lock().unwrap().insert(key.to_owned(), entry);
    Ok(pooled)
}

/// Drop the pooled connection this share belongs to, when the connection fails,
/// is lost, or is cancelled while opening.
pub(crate) fn evict(lease: &PoolLease) {
    let mut pool = pool().lock().unwrap();
    if pool
        .get(&lease.key)
        .is_some_and(|entry| entry.id == lease.id)
    {
        pool.remove(&lease.key);
    }
}

impl Drop for PoolLease {
    fn drop(&mut self) {
        let idle_token = {
            let mut pool = pool().lock().unwrap();
            let Some(entry) = pool.get_mut(&self.key) else {
                return;
            };
            if entry.id != self.id {
                return;
            }
            let (next_state, outcome) = entry.state.release(entry.handle.is_closed(), || {
                NEXT_TOKEN.fetch_add(1, Ordering::Relaxed)
            });
            match next_state {
                Some(state) => entry.state = state,
                None => {
                    pool.remove(&self.key);
                }
            }
            match outcome {
                ReleaseOutcome::BecameIdle(token) => token,
                ReleaseOutcome::StillActive | ReleaseOutcome::Dropped => return,
            }
        };
        let (key, id) = (self.key.clone(), self.id);
        pool_runtime().spawn(async move {
            tokio::time::sleep(IDLE).await;
            let expired = {
                let mut pool = pool().lock().unwrap();
                match pool.get(&key) {
                    Some(entry) if entry.id == id && entry.state.matches_idle(idle_token) => {
                        pool.remove(&key)
                    }
                    _ => None,
                }
            };
            if let Some(entry) = expired {
                let _ = entry
                    .handle
                    .disconnect(russh::Disconnect::ByApplication, GOODBYE, "en")
                    .await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ssh::{HostLogin, LoginMethod};

    #[test]
    fn tabs_are_pooled_by_user_host_and_port_unless_shell_only() {
        let mut login = HostLogin::new("192.168.0.102", 22, "ztl", LoginMethod::Password);
        assert_eq!(pool_key(&login).as_deref(), Some("ztl@192.168.0.102:22"));
        login.shell_only = true;
        assert_eq!(pool_key(&login), None);
    }

    #[test]
    fn fsm_transitions_active_idle_and_stale_timer_cancellation() {
        let s = State::Active(NonZeroUsize::MIN);
        let s = s.acquire();
        assert_eq!(s, State::Active(NonZeroUsize::new(2).unwrap()));

        let (s, out) = s.release(false, || 1);
        assert_eq!(out, ReleaseOutcome::StillActive);
        let s = s.unwrap();
        assert_eq!(s, State::Active(NonZeroUsize::MIN));

        let (s, out) = s.release(false, || 1);
        assert_eq!(out, ReleaseOutcome::BecameIdle(1));
        let s = s.unwrap();
        assert!(s.matches_idle(1));

        // Re-acquiring from Idle invalidates the earlier timer token.
        let s = s.acquire();
        assert_eq!(s, State::Active(NonZeroUsize::MIN));
        assert!(!s.matches_idle(1));

        let (s, out) = s.release(false, || 2);
        assert_eq!(out, ReleaseOutcome::BecameIdle(2));
        let s = s.unwrap();
        assert!(!s.matches_idle(1));
        assert!(s.matches_idle(2));
    }

    #[test]
    fn fsm_drops_closed_connection_instead_of_going_idle() {
        let s = State::Active(NonZeroUsize::MIN);
        let (next, out) = s.release(true, || 99);
        assert_eq!(next, None);
        assert_eq!(out, ReleaseOutcome::Dropped);
    }
}
