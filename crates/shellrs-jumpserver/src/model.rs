//! What the JumpServer API answers with, read leniently: fields this
//! client does not know are ignored, and fields older or newer servers
//! spell differently have their aliases.

use serde::Deserialize;
use zeroize::Zeroizing;

/// An organization (组织): assets, nodes and accounts all live inside one,
/// chosen per request with the `X-JMS-ORG` header.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Org {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// A builtin organization — `Default`, `SYSTEM` — as opposed to one a
    /// person made. The builtin `Default` holds most people's assets, so
    /// this alone does not make an organization one to skip.
    #[serde(default)]
    pub internal: bool,
    /// The builtin `Default` organization: where an account lives unless
    /// it is put in another. Whatever `internal` says, it is a real one.
    #[serde(default)]
    pub is_default: bool,
    /// The root that stands for every organization at once, as a profile
    /// names it: no assets live in it directly.
    #[serde(default)]
    pub is_root: bool,
}

impl Org {
    /// The builtin `SYSTEM` organization, which holds service accounts
    /// rather than people's assets: the web UI does not offer it, and
    /// neither does the import. `Default` is internal too, hence the two
    /// flags rather than one.
    pub fn is_system(&self) -> bool {
        self.internal && !self.is_default
    }

    /// Whether the import offers this organization: everything but the
    /// builtin `SYSTEM` one and the root.
    pub fn is_offered(&self) -> bool {
        !self.is_system() && !self.is_root
    }
}

/// What the account's own profile says of it. Only what the import reads
/// is kept: the organizations the account may work in, which the web UI's
/// organization switcher offers. An account whose role may not list
/// organizations still has them here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub workbench_orgs: Vec<Org>,
}

/// One item of the tree the web UI reads: every node of the asset tree,
/// and under them every asset the account may use, in one flat list. A
/// node is a parent; an asset is a leaf whose `pId` is its node's key.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TreeItem {
    /// A node's key (`1:2:3`, or `favorite`), or an asset's id.
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "pId")]
    pub parent: String,
    #[serde(default)]
    pub is_parent: bool,
    #[serde(default)]
    pub meta: Option<TreeMeta>,
}

/// What a tree item is: a node of the asset tree, or an asset.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TreeMeta {
    Node {
        #[serde(default)]
        data: TreeNodeData,
    },
    Asset {
        #[serde(default)]
        data: TreeAssetData,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct TreeNodeData {
    /// The node's id at the bastion, a UUID; the item's own `id` is its key.
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub key: String,
    /// The node's own name, as the tree shows it (`华东`).
    #[serde(default)]
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TreeAssetData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    /// The platform's type (`linux`, `windows`), for the mark in the tree.
    #[serde(default)]
    pub platform_type: String,
    /// Whether the asset serves SFTP on the bastion.
    #[serde(default)]
    pub sftp: bool,
    /// Whether the asset is enabled. Some servers leave it out of the tree;
    /// [`AssetDetail`] always says it, and that is what the import goes by.
    #[serde(default = "default_true")]
    pub is_active: bool,
}

impl Default for TreeAssetData {
    /// An asset the tree says nothing more of is enabled: the key is
    /// absent on servers that keep it out of the tree.
    fn default() -> Self {
        Self {
            name: String::new(),
            address: String::new(),
            platform_type: String::new(),
            sftp: false,
            is_active: true,
        }
    }
}

/// A node of the asset tree, with the group path it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeNode {
    pub key: String,
    /// Its id at the bastion, a UUID; empty for a special node such as the
    /// favorites.
    pub id: String,
    /// `生产/华东`: the names from under the organization's own node down
    /// to this one. Empty for a node that is no group (the organization's
    /// own, the favorites).
    pub path: String,
}

/// An asset as the tree names it: where it sits and how to reach it. Its
/// port and accounts are not here; [`super::AssetDetail`] has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeAsset {
    pub id: String,
    pub name: String,
    pub address: String,
    /// The key of the node it sits in.
    pub parent: String,
    /// The platform's type at the bastion (`linux`, `windows`).
    pub platform_type: Option<String>,
    /// Whether the asset is enabled, as the tree says it (true when the
    /// server does not say).
    pub is_active: bool,
}

/// Everything the account may use in an organization, as one read of the
/// tree gives it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetTree {
    pub nodes: Vec<TreeNode>,
    pub assets: Vec<TreeAsset>,
}

impl AssetTree {
    /// The tree of the items one response holds. An asset that sits in two
    /// nodes comes twice, once under each: it is kept once, under the first.
    pub fn of(items: &[TreeItem]) -> Self {
        use std::collections::{HashMap, HashSet};

        /// How far up a path may go: a tree is a few levels deep, and a
        /// node whose parent is itself must not be walked for good.
        const DEPTH: usize = 64;
        let parents: HashMap<&str, (&str, &str)> = items
            .iter()
            .filter_map(|item| match &item.meta {
                Some(TreeMeta::Node { data }) => Some((
                    data.key.as_str(),
                    (item.parent.as_str(), data.value.as_str()),
                )),
                _ => None,
            })
            .collect();
        // The names from a node up to the top: the last one is the
        // organization's own node or a special one, and neither is a group.
        let path_of = |key: &str| -> String {
            let mut names = Vec::new();
            let mut current = key;
            while let Some(&(parent, value)) = parents.get(current) {
                if names.len() >= DEPTH || parent.is_empty() {
                    break;
                }
                names.push(value);
                current = parent;
            }
            names.reverse();
            names
                .iter()
                .filter(|name| !name.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join("/")
        };
        let nodes = items
            .iter()
            .filter_map(|item| match &item.meta {
                Some(TreeMeta::Node { data }) => Some(TreeNode {
                    key: data.key.clone(),
                    id: data.id.clone(),
                    path: path_of(data.key.as_str()),
                }),
                _ => None,
            })
            .collect();
        let mut seen = HashSet::new();
        let assets = items
            .iter()
            .filter_map(|item| match &item.meta {
                Some(TreeMeta::Asset { data }) => Some((item, data)),
                _ => None,
            })
            .filter(|(item, _)| seen.insert(item.id.as_str()))
            .map(|(item, data)| {
                let name = match item.name.trim().is_empty() {
                    true => data.name.trim(),
                    false => item.name.trim(),
                };
                TreeAsset {
                    id: item.id.clone(),
                    name: match name.is_empty() {
                        true => data.address.clone(),
                        false => name.to_string(),
                    },
                    address: data.address.clone(),
                    parent: item.parent.clone(),
                    platform_type: Some(data.platform_type.clone()).filter(|kind| !kind.is_empty()),
                    is_active: data.is_active,
                }
            })
            .collect();
        Self { nodes, assets }
    }
}

/// A node (资产树节点). The tree the API returns is flat; a node's place is
/// its `full_value`, the names above it joined by `/`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(default)]
    pub full_value: String,
    /// When `full_value` is missing (older servers), the node's own name.
    #[serde(default)]
    pub name: String,
}

impl Node {
    /// The group path this node stands for: `生产/华东`. A `full_value` is
    /// rooted at the organization's own node — `/DEFAULT/生产/华东` for an
    /// organization called DEFAULT — and that first part is no group: a
    /// node directly under it is no group at all.
    pub fn path(&self) -> String {
        let full_value = self.full_value.trim();
        if full_value.is_empty() {
            return String::new();
        }
        let parts: Vec<&str> = full_value
            .split('/')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        parts.iter().skip(1).copied().collect::<Vec<_>>().join("/")
    }
}

/// The platform an asset runs: its name is what the web UI shows, such as
/// `Linux`, `CentOS`, `Windows`. The server's `id` is a number, and the
/// client never needs it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Platform {
    #[serde(default)]
    pub name: String,
}

/// A node an asset sits in, as the assets list names it: an object with an
/// id, or on older servers just the id.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum NodeRef {
    Object { id: String },
    Id(String),
}

impl NodeRef {
    pub fn id(&self) -> &str {
        match self {
            NodeRef::Object { id } => id,
            NodeRef::Id(id) => id,
        }
    }
}

/// An asset the current user may connect to, as the list names it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub platform: Option<Platform>,
    #[serde(default)]
    pub nodes: Vec<NodeRef>,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

fn default_true() -> bool {
    true
}

/// A protocol an asset serves, with its port and settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Protocol {
    pub name: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub setting: ProtocolSetting,
}

/// The settings of one protocol on the asset's platform.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ProtocolSetting {
    /// Where the platform roots an SFTP session; koko reads this as its
    /// chroot, defaulting to `/tmp` when the platform lists no `sftp`
    /// protocol.
    #[serde(default)]
    pub sftp_home: String,
}

fn default_port() -> u16 {
    22
}

/// An account an asset may be entered with, as the asset's detail names
/// the ones this user may use. `username` is what the asset's login shows;
/// `secret_type` says how it logs in (`password`, `ssh_key`, …).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub username: String,
    /// What the bastion calls the account when it hands out a connection
    /// token: its id on JumpServer 5, its username on 3. A virtual account
    /// (`@USER`) is its own alias everywhere.
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub secret_type: Option<String>,
}

impl Account {
    /// The name a connection token must use for this account. Servers
    /// differ — 5 matches the alias against the account id, 3 against the
    /// account's own alias (its username) — so the alias the detail gives
    /// is the one value both take; a server that does not say falls back
    /// to the id it always had.
    pub fn token_name(&self) -> &str {
        match self.alias.trim() {
            "" => self.id.trim(),
            alias => alias,
        }
    }
}

/// One asset with everything an import needs: the protocols it serves and
/// the accounts this user may enter it with.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AssetDetail {
    /// `permed_protocols` on current servers, `protocols` as the fallback.
    #[serde(default, rename = "permed_protocols", alias = "protocols")]
    pub protocols: Vec<Protocol>,
    /// `permed_accounts` on current servers, `accounts` as the fallback.
    #[serde(default, rename = "permed_accounts", alias = "accounts")]
    pub accounts: Vec<Account>,
    /// The asset's platform, by name: the surest spelling of it for the
    /// mark in the host tree.
    #[serde(default)]
    pub platform: Option<Platform>,
    /// Whether the asset is enabled. A disabled asset stays in the
    /// permission lists but cannot be entered, so the import leaves it out.
    /// Servers that do not say are taken as enabled.
    #[serde(default = "default_true")]
    pub is_active: bool,
}

impl AssetDetail {
    /// The port the asset's SSH serves, when it names one.
    pub fn ssh_port(&self) -> Option<u16> {
        self.protocols
            .iter()
            .find(|protocol| protocol.name.eq_ignore_ascii_case("ssh"))
            .map(|protocol| protocol.port)
    }

    /// The directory koko roots an SFTP session at on the asset (the
    /// platform's `sftp_home`), as an absolute path. `None` when koko uses
    /// the login's home directory, whose path the API does not name, or
    /// when the setting expands a variable this client cannot fill in. A
    /// platform that lists no `sftp` protocol gets koko's own default,
    /// `/tmp`.
    pub fn sftp_home(&self) -> Option<String> {
        let raw = match self
            .protocols
            .iter()
            .find(|protocol| protocol.name.eq_ignore_ascii_case("sftp"))
        {
            Some(protocol) => protocol.setting.sftp_home.trim(),
            None => "/tmp",
        };
        if raw.is_empty() || raw.eq_ignore_ascii_case("home") || raw == "~" || raw.contains("${") {
            return None;
        }
        let rooted = match raw.starts_with('/') {
            true => raw.to_string(),
            false => format!("/{raw}"),
        };
        let trimmed = rooted.trim_end_matches('/');
        Some(match trimmed {
            "" => "/".to_string(),
            path => path.to_string(),
        })
    }
}

/// The protocol a connection token is minted for: a terminal's SSH, or an
/// SFTP client's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolKind {
    Ssh,
    Sftp,
}

impl ProtocolKind {
    /// The API's spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            ProtocolKind::Ssh => "ssh",
            ProtocolKind::Sftp => "sftp",
        }
    }

    /// How the client connects, as newer servers require it to be named:
    /// koko's SSH client, or its SFTP client. Older servers take it as an
    /// extra field and ignore it.
    pub fn connect_method(self) -> &'static str {
        match self {
            ProtocolKind::Ssh => "ssh_client",
            ProtocolKind::Sftp => "sftp_client",
        }
    }
}

/// A minted connection token. The bastion's terminal (koko) takes it as a
/// password login: the user name is `JMS-` and the id, and the password is
/// the value. It offers no `none` method, so the id alone opens nothing.
#[derive(Clone, PartialEq, Eq)]
pub struct ConnectionToken {
    pub id: String,
    /// The password the token logs in with: wiped when dropped, and never
    /// shown by `Debug`.
    pub value: Zeroizing<String>,
}

impl ConnectionToken {
    /// The user name the terminal port logs the token in as.
    pub fn user(&self) -> String {
        format!("JMS-{}", self.id)
    }
}

impl<'de> serde::Deserialize<'de> for ConnectionToken {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Plain {
            id: String,
            #[serde(default)]
            value: String,
        }
        let plain = Plain::deserialize(deserializer)?;
        Ok(Self {
            id: plain.id,
            value: Zeroizing::new(plain.value),
        })
    }
}

/// Never the value: it is the token's password.
impl std::fmt::Debug for ConnectionToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionToken")
            .field("id", &self.id)
            .field("value", &"<hidden>")
            .finish()
    }
}
