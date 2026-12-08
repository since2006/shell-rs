//! Where the password of the proxy set by hand is kept: the keychain, under
//! an account of its own. A host's proxy of the same address has another
//! (`SecretRef::Proxy`), which goes when the last host using it does.

use std::sync::Mutex;

use anyhow::Result;
use zeroize::Zeroizing;

use crate::secrets::KeychainSecretStore;

/// The keychain account. Released, so it never changes.
const ACCOUNT: &str = "app-proxy";

/// Blocks, and the keychain may ask the user: never on the UI thread.
pub trait ProxyPasswordStore: Send + Sync + 'static {
    fn read(&self) -> Result<Option<Zeroizing<String>>>;
    /// Keep `password`, or forget the one kept.
    fn write(&self, password: Option<&str>) -> Result<()>;
}

pub struct KeychainProxyPassword;

impl ProxyPasswordStore for KeychainProxyPassword {
    fn read(&self) -> Result<Option<Zeroizing<String>>> {
        KeychainSecretStore::read_account(ACCOUNT)
    }

    fn write(&self, password: Option<&str>) -> Result<()> {
        match password {
            Some(password) => KeychainSecretStore::write_account(ACCOUNT, password),
            None => KeychainSecretStore::delete_account(ACCOUNT),
        }
    }
}

/// For tests, and for a workspace without a network.
#[derive(Default)]
pub struct InMemoryProxyPassword(Mutex<Option<Zeroizing<String>>>);

impl ProxyPasswordStore for InMemoryProxyPassword {
    fn read(&self) -> Result<Option<Zeroizing<String>>> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn write(&self, password: Option<&str>) -> Result<()> {
        *self.0.lock().unwrap() = password.map(|password| Zeroizing::new(password.to_owned()));
        Ok(())
    }
}
