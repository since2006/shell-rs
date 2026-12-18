//! 从 JumpServer 导入: the wizard that reads a JumpServer bastion host's
//! assets and accounts and adds them as hosts entered through it. The
//! connection itself is a [`crate::host::Route::JumpServer`] one: it
//! mints a short-lived connection token at the bastion and logs in at its
//! terminal port as the token, so the asset's own credentials never leave
//! the bastion, and every session is audited there.
//!
//! The wizard asks for the bastion and how to call its API (a password or
//! an AccessKey), ticks the organizations when the account has several
//! (any number of them are read together), lists what the account may
//! connect to, and imports the chosen rows — one source per bastion, each
//! host carrying its organization.
//! The sources and their secrets stay on this computer; the assets' own
//! logins are never read.

mod describe;
mod dialog;
mod fetch;
mod hub;
mod sync;

pub use describe::FetchError;
pub use dialog::{ImportHandler, ImportOutcome};
pub use fetch::{
    AccountRow, ApiFetch, AssetRow, Auth, Credentials, Fetched, JumpServerFetch, OrgChoice,
    OrgNode, Read, Reading,
};
pub use hub::{JumpServerTab, open_jumpserver_dialog};
pub use sync::{SyncHandler, SyncOutcome};
