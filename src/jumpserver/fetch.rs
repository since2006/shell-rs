//! What the wizard reads from a bastion host: one fetcher interface, the
//! real one over the JumpServer API, and whatever a test hands the dialog
//! instead. The dialog never talks HTTP itself, and the secrets pass
//! through it in one piece, already resolved from the form or the
//! keychain.
//!
//! A read comes in two steps, as the web UI's own does. The tree is one
//! request, and it names every asset the account may use: the dialog
//! shows it at once. Each asset's port and accounts are one more request
//! each, on a JumpServer 3 an uncached permission check, told to the
//! dialog as they come. A slow bastion so shows its assets first and
//! fills the accounts in under them, instead of a loading page until the
//! last of them is read.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_channel::Sender;
use futures::future::{BoxFuture, FutureExt as _};
use shellrs_jumpserver::{Asset, AssetDetail, AssetTree, Org, Trace};
use zeroize::Zeroizing;

use super::describe::FetchError;

/// How many asset details are read at once. Each is a request of its own
/// to a bastion that may be far away or slow, so a few are kept in the
/// air; not so many that a small server is asked to do more than it can.
const DETAILS_AT_ONCE: usize = 8;

/// Run `future` on a runtime of its own, on the calling thread: the
/// wizard runs on the app's background executor, which is not Tokio, and
/// the JumpServer client's HTTP calls need one. It is the same shape as
/// the SSH core's workers, which block a worker thread on a runtime for
/// their whole job; a read blocks one background worker at a time, and
/// ends between two assets when the dialog says stop.
fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a tokio runtime")
        .block_on(future)
}

/// Who to call, and as whom. The secret is in here in one piece: the
/// dialog resolved it from what was typed or from the keychain before any
/// of this ran, and it is zeroized when these are dropped.
#[derive(Clone)]
pub struct Credentials {
    pub base_url: String,
    pub org: Option<String>,
    pub auth: Auth,
}

impl Credentials {
    /// The secret this login authenticated with, for saving into every
    /// source an import writes: a copy of it, zeroized when dropped.
    pub fn secret(&self) -> Zeroizing<String> {
        match &self.auth {
            Auth::Password { password, .. } => password.clone(),
            Auth::AccessKey { secret, .. } => secret.clone(),
        }
    }
}

/// Never the secrets themselves.
impl std::fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Credentials")
            .field("base_url", &self.base_url)
            .field("org", &self.org)
            .finish_non_exhaustive()
    }
}

/// How the API call authenticates.
#[derive(Clone)]
pub enum Auth {
    Password {
        username: String,
        password: Zeroizing<String>,
    },
    AccessKey {
        id: String,
        secret: Zeroizing<String>,
    },
}

/// How a read of the assets is asked for.
pub struct Read {
    pub credentials: Credentials,
    /// The ids of assets this source has hosts of already. Their details
    /// are read last, so importing again reaches the new ones at once.
    pub defer: Vec<String>,
    /// Set by the dialog when it is done with the read: no asset is asked
    /// for after the ones in the air.
    pub stop: Arc<AtomicBool>,
}

/// One organization the account belongs to, as the org step offers them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrgChoice {
    pub id: String,
    pub name: String,
}

impl From<&Org> for OrgChoice {
    fn from(org: &Org) -> Self {
        Self {
            id: org.id.clone(),
            name: if org.name.trim().is_empty() {
                org.id.clone()
            } else {
                org.name.clone()
            },
        }
    }
}

/// An asset the user may connect to. As the tree names it there are no
/// port and no accounts yet; a detail fills them in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetRow {
    pub asset_id: String,
    pub name: String,
    pub address: String,
    /// `None` until the asset's detail was read.
    pub ssh_port: Option<u16>,
    /// The platform at the bastion, for the mark in the host tree: its
    /// type as the tree says it (`linux`), or its name as the detail does
    /// (`CentOS 7.9`).
    pub platform: Option<String>,
    /// The ids of the nodes the asset sits in, for its group.
    pub nodes: Vec<String>,
    /// Whether the bastion has the asset enabled. A disabled one cannot be
    /// entered, so the import leaves it out.
    pub is_active: bool,
    /// Empty until the asset's detail was read.
    pub accounts: Vec<AccountRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountRow {
    /// The account's id at the bastion.
    pub id: String,
    /// What a connection token names it by: the bastion's alias for the
    /// account, which is its id on JumpServer 5 and its username on 3.
    /// The imported host keeps this, because it is what a connection
    /// sends.
    pub alias: String,
    pub username: String,
}

/// One asset-tree node the read found: its id at the bastion and the
/// group path it stands for, `生产/华东`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrgNode {
    pub id: String,
    pub path: String,
}

/// One organization's tree as the wizard shows it before any detail is
/// read: its nodes, for the groups, and its assets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fetched {
    pub nodes: Vec<OrgNode>,
    pub assets: Vec<AssetRow>,
}

/// What a read tells the dialog as it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    /// Every asset the account may use in one organization, as the tree
    /// names them, with the requests it took. Told once per organization,
    /// as soon as it is read. `org` is the organization's id at the
    /// bastion, `None` for the session's own.
    Tree {
        org: Option<String>,
        fetched: Fetched,
        requests: Vec<Trace>,
    },
    /// One asset's port and accounts; `Err` when they could not be read.
    Detail {
        org: Option<String>,
        id: String,
        detail: Result<AssetRow, FetchError>,
        requests: Vec<Trace>,
    },
    /// The requests made since the last telling: the read is ending, or
    /// something went wrong, and what it was doing is worth showing.
    Requests(Vec<Trace>),
    /// One organization could not be read at all: its tree failed, or the
    /// credentials could not be resolved. The other organizations of a
    /// multi-organization read carry on.
    Failed {
        org: Option<String>,
        error: FetchError,
    },
}

/// Reads what a bastion host offers. One per wizard run; the dialog drops
/// it with the dialog, so a cancelled read goes with it. Boxed futures:
/// the dialog holds it as `Arc<dyn JumpServerFetch>`, behind the seam.
pub trait JumpServerFetch: Send + Sync + 'static {
    /// The organizations the account belongs to. A failed verification is
    /// a failed call: the first thing every fetch does is verify.
    fn orgs(
        &self,
        credentials: Credentials,
    ) -> BoxFuture<'static, Result<Vec<OrgChoice>, FetchError>>;

    /// The assets of the credentials' organization, told to `progress` as
    /// they are read: the tree first, then each asset's detail. The
    /// channel closing never fails the read.
    fn fetch(
        &self,
        read: Read,
        progress: Sender<Reading>,
    ) -> BoxFuture<'static, Result<(), FetchError>>;
}

/// The real fetcher: the JumpServer API, with the app's name on it.
pub struct ApiFetch;

impl JumpServerFetch for ApiFetch {
    fn orgs(
        &self,
        credentials: Credentials,
    ) -> BoxFuture<'static, Result<Vec<OrgChoice>, FetchError>> {
        async move {
            let client = client(&credentials)?;
            let orgs = block_on(async {
                match client.orgs().await {
                    Ok(orgs) => Ok(orgs),
                    // Listing organizations takes an RBAC permission the
                    // account may lack. Its own profile still names the
                    // ones it may work in, as the web UI's switcher shows
                    // them: an account is asked which one to read rather
                    // than left on whatever organization the server picks.
                    Err(shellrs_jumpserver::Error::PermissionDenied { .. }) => {
                        client.workbench_orgs().await
                    }
                    Err(error) => Err(error),
                }
            });
            match orgs {
                Ok(orgs) => Ok(orgs.iter().map(OrgChoice::from).collect()),
                // A server that says nothing of the account's organizations
                // there either: the session's own serves, as before.
                Err(shellrs_jumpserver::Error::PermissionDenied { .. })
                | Err(shellrs_jumpserver::Error::NotFound) => Ok(Vec::new()),
                Err(error) => Err(super::describe::api_error(error)),
            }
        }
        .boxed()
    }

    fn fetch(
        &self,
        read: Read,
        progress: Sender<Reading>,
    ) -> BoxFuture<'static, Result<(), FetchError>> {
        async move {
            let client = client(&read.credentials)?;
            let org = read.credentials.org.clone();
            block_on(async move {
                use futures::StreamExt as _;

                let mut cursor = 0usize;
                // The tree the web UI reads, one request. A server without
                // it (a `404`) has the nodes and the list instead.
                let tree = match client.tree().await {
                    Ok(tree) => tree,
                    Err(shellrs_jumpserver::Error::NotFound) => listed(&client).await?,
                    Err(error) => {
                        let (_, requests) = client.traces_since(cursor);
                        let _ = progress.try_send(Reading::Requests(requests));
                        return Err(super::describe::api_error(error));
                    }
                };
                let fetched = fetched_of(tree);
                let (_, requests) = client.traces_since(cursor);
                cursor += requests.len();
                let _ = progress.try_send(Reading::Tree {
                    org: org.clone(),
                    fetched: fetched.clone(),
                    requests,
                });

                // The assets already imported go last.
                let defer: HashSet<String> = read.defer.iter().cloned().collect();
                let mut order: Vec<usize> = (0..fetched.assets.len()).collect();
                order.sort_by_key(|ix| defer.contains(&fetched.assets[*ix].asset_id));

                let cursor = Mutex::new(cursor);
                let assets = &fetched.assets;
                futures::stream::iter(order.into_iter().map(|ix| {
                    let client = &client;
                    let progress = &progress;
                    let cursor = &cursor;
                    let stop = &read.stop;
                    let org = &org;
                    async move {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        let asset = &assets[ix];
                        let detail = client
                            .asset_detail(&asset.asset_id)
                            .await
                            .map(|detail| detailed(asset, &detail))
                            .map_err(super::describe::api_error);
                        let (_, requests) = client.traces_since(*cursor.lock().unwrap());
                        *cursor.lock().unwrap() += requests.len();
                        let _ = progress.try_send(Reading::Detail {
                            org: org.clone(),
                            id: asset.asset_id.clone(),
                            detail,
                            requests,
                        });
                    }
                }))
                .buffer_unordered(DETAILS_AT_ONCE)
                .count()
                .await;
                let (_, requests) = client.traces_since(*cursor.lock().unwrap());
                let _ = progress.try_send(Reading::Requests(requests));
                Ok(())
            })
        }
        .boxed()
    }
}

/// The tree of a server that has no tree endpoint: the nodes and the list,
/// each paged.
async fn listed(client: &shellrs_jumpserver::JumpServerClient) -> Result<AssetTree, FetchError> {
    let nodes = client.nodes().await.map_err(super::describe::api_error)?;
    let assets = client.assets().await.map_err(super::describe::api_error)?;
    let nodes = nodes
        .into_iter()
        .map(|node| {
            let path = node.path();
            shellrs_jumpserver::TreeNode {
                key: node.id.clone(),
                id: node.id,
                path,
            }
        })
        .collect();
    let assets = assets
        .into_iter()
        .map(|asset: Asset| {
            let parent = asset
                .nodes
                .first()
                .map(|node| node.id().to_string())
                .unwrap_or_default();
            shellrs_jumpserver::TreeAsset {
                id: asset.id,
                name: asset.name,
                address: asset.address,
                parent,
                platform_type: asset.platform.map(|platform| platform.name),
                is_active: asset.is_active,
            }
        })
        .collect();
    Ok(AssetTree { nodes, assets })
}

/// The tree as the dialog shows it before any detail is read.
fn fetched_of(tree: AssetTree) -> Fetched {
    Fetched {
        nodes: tree
            .nodes
            .iter()
            .map(|node| OrgNode {
                id: node.key.clone(),
                path: node.path.clone(),
            })
            .collect(),
        assets: tree
            .assets
            .iter()
            .map(|asset| AssetRow {
                asset_id: asset.id.clone(),
                name: asset.name.clone(),
                address: asset.address.clone(),
                ssh_port: None,
                platform: asset.platform_type.clone(),
                nodes: vec![asset.parent.clone()],
                is_active: asset.is_active,
                accounts: Vec::new(),
            })
            .collect(),
    }
}

fn client(credentials: &Credentials) -> Result<shellrs_jumpserver::JumpServerClient, FetchError> {
    let mut client = shellrs_jumpserver::JumpServerClient::new(&credentials.base_url, "ShellRS")
        .map_err(|_| FetchError::BadAddress)?;
    client.set_org(credentials.org.clone());
    client.set_auth(match &credentials.auth {
        Auth::Password { username, password } => shellrs_jumpserver::Auth::Password {
            username: username.clone(),
            password: password.clone(),
        },
        Auth::AccessKey { id, secret } => shellrs_jumpserver::Auth::AccessKey {
            id: id.clone(),
            secret: secret.clone(),
        },
    });
    Ok(client)
}

/// An asset with what its detail adds: the port its SSH serves, and the
/// accounts to enter it by. An asset with no account is still entered with
/// the bastion's own `@USER`.
fn detailed(asset: &AssetRow, detail: &AssetDetail) -> AssetRow {
    let mut accounts: Vec<AccountRow> = detail
        .accounts
        .iter()
        .map(|account| AccountRow {
            id: account.id.clone(),
            alias: account.token_name().to_string(),
            username: if account.username.trim().is_empty() {
                account.name.clone()
            } else {
                account.username.clone()
            },
        })
        .collect();
    if accounts.is_empty() {
        accounts.push(AccountRow {
            id: "@USER".into(),
            alias: "@USER".into(),
            username: String::new(),
        });
    }
    AssetRow {
        asset_id: asset.asset_id.clone(),
        name: asset.name.clone(),
        address: asset.address.clone(),
        // An asset that serves no SSH has no port, and is nothing to import
        // as a terminal host: the wizard leaves it out.
        ssh_port: detail.ssh_port().filter(|port| *port != 0),
        platform: detail
            .platform
            .as_ref()
            .map(|platform| platform.name.clone())
            .filter(|name| !name.trim().is_empty())
            .or(asset.platform.clone()),
        nodes: asset.nodes.clone(),
        // The detail is the surest word: the tree may not carry the flag at
        // all, and a disabled asset is nothing to import.
        is_active: asset.is_active && detail.is_active,
        accounts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset() -> AssetRow {
        AssetRow {
            asset_id: "a1".into(),
            name: String::new(),
            address: "10.0.0.9".into(),
            ssh_port: None,
            platform: Some("linux".into()),
            nodes: Vec::new(),
            is_active: true,
            accounts: Vec::new(),
        }
    }

    #[test]
    fn an_asset_without_accounts_is_entered_with_the_bastions_own() {
        let detail = AssetDetail {
            protocols: Vec::new(),
            accounts: Vec::new(),
            platform: None,
            is_active: true,
        };
        let row = detailed(&asset(), &detail);
        assert_eq!(row.accounts.len(), 1);
        assert_eq!(row.accounts[0].alias, "@USER");
        assert_eq!(row.name, "", "the tree's name is kept as it is");
        assert_eq!(
            row.ssh_port, None,
            "no SSH protocol: nothing to import as a host"
        );
        assert_eq!(
            row.platform.as_deref(),
            Some("linux"),
            "the tree's platform"
        );
    }

    #[test]
    fn an_account_keeps_the_name_a_connection_token_takes() {
        // JumpServer 3 aliases an account by its username, 5 by its id:
        // the row keeps both, and the alias is what a token names.
        let detail = AssetDetail {
            protocols: Vec::new(),
            accounts: vec![shellrs_jumpserver::Account {
                id: "acc-1".into(),
                name: "root".into(),
                username: "root".into(),
                alias: "root".into(),
                secret_type: None,
            }],
            platform: Some(shellrs_jumpserver::Platform {
                name: "CentOS 7.9".into(),
            }),
            is_active: true,
        };
        let row = detailed(&asset(), &detail);
        assert_eq!(row.accounts[0].id, "acc-1");
        assert_eq!(row.accounts[0].alias, "root");
        assert_eq!(row.accounts[0].username, "root");
        assert_eq!(
            row.platform.as_deref(),
            Some("CentOS 7.9"),
            "the detail's platform wins"
        );
    }

    #[test]
    fn a_disabled_asset_is_marked_not_to_import() {
        // JumpServer 3 leaves the flag out of the tree and says it in the
        // detail; the detail wins either way.
        let detail = AssetDetail {
            protocols: Vec::new(),
            accounts: Vec::new(),
            platform: None,
            is_active: false,
        };
        assert!(!detailed(&asset(), &detail).is_active);
        let enabled = AssetDetail {
            is_active: true,
            ..detail
        };
        assert!(detailed(&asset(), &enabled).is_active);
    }

    #[test]
    fn the_tree_becomes_the_rows_before_any_detail() {
        let tree = AssetTree {
            nodes: vec![shellrs_jumpserver::TreeNode {
                key: "1:0".into(),
                id: "n1".into(),
                path: "生产".into(),
            }],
            assets: vec![shellrs_jumpserver::TreeAsset {
                id: "a1".into(),
                name: "web-01".into(),
                address: "10.0.0.9".into(),
                parent: "1:0".into(),
                platform_type: Some("linux".into()),
                is_active: true,
            }],
        };
        let fetched = fetched_of(tree);
        assert_eq!(fetched.nodes[0].id, "1:0");
        let row = &fetched.assets[0];
        assert_eq!(row.asset_id, "a1");
        assert_eq!(row.nodes, ["1:0"], "the node's key, as the nodes are keyed");
        assert!(row.accounts.is_empty());
        assert_eq!(row.ssh_port, None);
    }
}
