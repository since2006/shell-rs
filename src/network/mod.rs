//! 应用 › 网络: how ShellRS's own requests reach the network (issue #204).
//! The update check and its downloads, sync's WebDAV and S3, the AI
//! assistant's model services, the usage statistics and the start page's
//! promotions all go through one [`AppProxy`]. Connections to hosts do not:
//! each host has its own 连接方式.

mod dialog;
mod model;
mod password;
mod proxy;

pub use dialog::{ProxyForm, ProxySaved, ProxyTester, open_proxy_dialog};
pub use model::{NetworkSettings, ProxyMode, ProxyProtocol, ProxyServer, ProxyServerError};
pub use password::{InMemoryProxyPassword, KeychainProxyPassword, ProxyPasswordStore};
pub use proxy::AppProxy;
