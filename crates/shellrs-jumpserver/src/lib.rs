//! The JumpServer bastion host's REST API, as one client: sign in with a
//! password or an AccessKey, list the organizations, nodes, assets and
//! accounts the calling user may use, and mint the short-lived connection
//! tokens an SSH client logs in with on the bastion's terminal port. No
//! GPUI, no app, no user-facing text: errors are typed, and the app says
//! what they mean.
//!
//! The API is `/api/v1/`, the same on JumpServer 3 and 4: a password
//! exchanges for a Bearer token at `authentication/auth/`, an AccessKey
//! signs every request (`Signature keyId=…`, draft-cavage http-signatures,
//! HMAC-SHA256 over the request target, the accept header and the date),
//! and an organization rides along as the `X-JMS-ORG` header on every
//! request, since assets, nodes, accounts and tokens all live inside one.

pub mod error;
pub mod model;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use hmac::{Hmac, KeyInit, Mac};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::Sha256;
use std::collections::VecDeque;
use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use zeroize::Zeroizing;

pub use error::Error;
pub use model::{
    Account, Asset, AssetDetail, AssetTree, ConnectionToken, Node, NodeRef, Org, Platform, Profile,
    Protocol, ProtocolKind, TreeAsset, TreeItem, TreeNode,
};

/// How many items one page asks for. Servers cap it (`MAX_PAGE_SIZE`,
/// 1000 by default) and the client counts by what comes back, so a lower
/// cap only makes more round trips.
const PAGE_LIMIT: u64 = 200;

/// How many pages one list may take before the client gives up: a guard
/// against a pager that never ends, not a limit anyone should reach.
const MAX_PAGES: usize = 10_000;

/// The tree the web UI reads: every node, and under them every asset the
/// account may use, in one flat list.
const TREE_PATH: &str = "/api/v1/perms/users/self/nodes/all-with-assets/tree/";

/// How many requests a client keeps in its trace: what a read was doing
/// lately, not its whole history.
const TRACE_LIMIT: usize = 200;

/// One request as it went: what a read was doing when it took long or
/// failed. The client keeps the last few, for the app to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trace {
    pub method: &'static str,
    /// The path and query as they were asked for, without the server's own
    /// address and any path a reverse proxy puts in front of the API.
    pub target: String,
    /// The status that came back; 0 when none did.
    pub status: u16,
    pub elapsed: Duration,
}

/// The requests a client made lately, counted from its first.
#[derive(Default)]
struct TraceLog {
    total: usize,
    latest: VecDeque<Trace>,
}

impl TraceLog {
    fn push(&mut self, trace: Trace) {
        self.total += 1;
        self.latest.push_back(trace);
        while self.latest.len() > TRACE_LIMIT {
            self.latest.pop_front();
        }
    }
}

/// How a client authenticates. Secrets are zeroized on drop and never
/// shown by `Debug`.
#[derive(Clone)]
pub enum Auth {
    /// A user's password, exchanged for a Bearer token at the first call
    /// and again when the server has forgotten it. An account that wants
    /// a one-time code cannot work this way: [`Error::MfaRequired`] comes
    /// back, and the user should make an AccessKey instead.
    Password {
        username: String,
        password: Zeroizing<String>,
    },
    /// An AccessKey from the profile page: every request is signed.
    AccessKey {
        id: String,
        secret: Zeroizing<String>,
    },
}

impl fmt::Debug for Auth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Auth::Password { username, .. } => f
                .debug_struct("Password")
                .field("username", username)
                .finish_non_exhaustive(),
            Auth::AccessKey { id, .. } => f
                .debug_struct("AccessKey")
                .field("id", id)
                .finish_non_exhaustive(),
        }
    }
}

/// One JumpServer's API, pointing at one organization at a time.
pub struct JumpServerClient {
    http: reqwest::Client,
    /// The server's address, with any path a reverse proxy puts in front
    /// of the API kept.
    base: reqwest::Url,
    auth: Auth,
    org: Option<String>,
    /// The cached Bearer token of [`Auth::Password`], until the server
    /// calls it stale.
    bearer: Mutex<Option<Zeroizing<String>>>,
    /// The requests made so far, the last few kept.
    trace: Mutex<TraceLog>,
}

impl JumpServerClient {
    /// A client for the server at `base_url`, saying `user_agent` to it.
    pub fn new(base_url: &str, user_agent: &str) -> Result<Self, Error> {
        let base = reqwest::Url::parse(base_url.trim())
            .map_err(|error| Error::BadUrl(error.to_string()))?;
        match base.scheme() {
            "http" | "https" => {}
            scheme => return Err(Error::BadUrl(format!("unsupported scheme {scheme}"))),
        }
        // No request may hang forever: a bastion that stops answering (a
        // proxy black hole, a wedged worker) would otherwise leave a read
        // spinning for good. A detail of a big asset can take a while, so
        // the whole-request budget is generous.
        let http = reqwest::Client::builder()
            .user_agent(user_agent)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|error| Error::Network(error.to_string()))?;
        Ok(Self {
            http,
            base,
            auth: Auth::AccessKey {
                id: String::new(),
                secret: Zeroizing::new(String::new()),
            },
            org: None,
            bearer: Mutex::new(None),
            trace: Mutex::new(TraceLog::default()),
        })
    }

    /// How this client authenticates.
    pub fn auth(&self) -> &Auth {
        &self.auth
    }

    /// The requests made since the `seen`-th, oldest first, and how many
    /// were made in all: pass that count back to read only what is new.
    /// The last [`TRACE_LIMIT`] are kept, so an old one may be gone.
    pub fn traces_since(&self, seen: usize) -> (usize, Vec<Trace>) {
        let trace = self.trace.lock().unwrap();
        let skipped = trace.total.saturating_sub(trace.latest.len());
        let fresh = trace
            .latest
            .iter()
            .skip(seen.saturating_sub(skipped))
            .cloned()
            .collect();
        (trace.total, fresh)
    }

    /// Authenticate as `auth`, forgetting the token of a previous one.
    pub fn set_auth(&mut self, auth: Auth) {
        *self.bearer.lock().unwrap() = None;
        self.auth = auth;
    }

    /// The organization requests name, when one is set.
    pub fn org(&self) -> Option<&str> {
        self.org.as_deref()
    }

    /// Name the organization every following request works in.
    pub fn set_org(&mut self, org: Option<String>) {
        self.org = org;
    }

    /// Whether the credentials work at all: the assets endpoint answers
    /// the calling user, so a success says both.
    pub async fn verify(&self) -> Result<(), Error> {
        self.checked(
            Method::Get,
            "/api/v1/perms/users/self/assets/",
            &[("limit".into(), "1".into()), ("offset".into(), "0".into())],
            None,
        )
        .await?;
        Ok(())
    }

    /// The organizations the account belongs to, as the org step offers
    /// them: the builtin `SYSTEM` one is left out, since it holds service
    /// accounts; the builtin `Default` one stays, since it holds people's.
    /// A role without the permission to list organizations gets
    /// [`Error::PermissionDenied`]; [`Self::workbench_orgs`] answers then.
    pub async fn orgs(&self) -> Result<Vec<Org>, Error> {
        let orgs: Vec<Org> = self.paged("/api/v1/orgs/orgs/", &[]).await?;
        Ok(orgs.into_iter().filter(Org::is_offered).collect())
    }

    /// The organizations the account may work in, as its own profile names
    /// them: what the web UI's organization switcher offers. An account
    /// whose role may not list organizations has them here all the same.
    /// Servers that say nothing of them in a profile answer none.
    pub async fn workbench_orgs(&self) -> Result<Vec<Org>, Error> {
        let profile: Profile = self
            .checked(Method::Get, "/api/v1/users/profile/", &[], None)
            .await?
            .json()
            .await
            .map_err(|error| Error::BadResponse {
                message: error.to_string(),
            })?;
        Ok(profile
            .workbench_orgs
            .into_iter()
            .filter(Org::is_offered)
            .collect())
    }

    /// Everything the account may use in the organization, as one read of
    /// the tree the web UI shows: its nodes, for the groups, and under
    /// them the assets. The tree names no ports and no accounts: read
    /// those from [`Self::asset_detail`], an asset at a time.
    ///
    /// A server pages a big tree: a response carries the offset the next
    /// starts at in `X-JMS-TREE-OFFSET`, counted in assets, and the read
    /// follows it until a page comes back empty. That costs one request
    /// more than the tree takes, which is nothing next to a list read.
    pub async fn tree(&self) -> Result<AssetTree, Error> {
        let mut items = Vec::new();
        let mut offset = 0usize;
        loop {
            let query = [("offset".to_string(), offset.to_string())];
            let response = self.checked(Method::Get, TREE_PATH, &query, None).await?;
            let next = response
                .headers()
                .get("X-JMS-TREE-OFFSET")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<usize>().ok());
            let page: Vec<Value> = response.json().await.map_err(|error| Error::BadResponse {
                message: error.to_string(),
            })?;
            // An item this build does not know is passed over, not fatal:
            // the tree is the web UI's, and a newer server may put more in
            // it.
            items.extend(
                page.into_iter()
                    .filter_map(|value| serde_json::from_value::<TreeItem>(value).ok()),
            );
            match next {
                Some(next) if next > offset => offset = next,
                _ => break,
            }
        }
        Ok(AssetTree::of(&items))
    }

    /// The asset-tree nodes this user sees in the organization.
    pub async fn nodes(&self) -> Result<Vec<Node>, Error> {
        self.paged("/api/v1/perms/users/self/nodes/", &[]).await
    }

    /// The assets this user may connect to in the organization. The list
    /// names no ports and no accounts: read those from
    /// [`Self::asset_detail`].
    pub async fn assets(&self) -> Result<Vec<Asset>, Error> {
        self.paged("/api/v1/perms/users/self/assets/", &[]).await
    }

    /// One asset's protocols and the accounts this user may enter it with.
    pub async fn asset_detail(&self, asset: &str) -> Result<AssetDetail, Error> {
        let response = self
            .checked(
                Method::Get,
                &format!("/api/v1/perms/users/self/assets/{asset}/"),
                &[],
                None,
            )
            .await?;
        response.json().await.map_err(|error| Error::BadResponse {
            message: error.to_string(),
        })
    }

    /// Mint a short-lived connection token, for one login at the bastion's
    /// terminal port: see [`ConnectionToken`] for how that port takes it.
    pub async fn create_connection_token(
        &self,
        asset: &str,
        account: &str,
        protocol: ProtocolKind,
    ) -> Result<ConnectionToken, Error> {
        let response = self
            .checked(
                Method::Post,
                "/api/v1/authentication/connection-token/",
                &[],
                Some(&json!({
                    "asset": asset,
                    "account": account,
                    "protocol": protocol.as_str(),
                    "connect_method": protocol.connect_method(),
                })),
            )
            .await?;
        response.json().await.map_err(|error| Error::BadResponse {
            message: error.to_string(),
        })
    }

    /// One request with its status checked, so the caller can read the
    /// body of a success.
    async fn checked(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<reqwest::Response, Error> {
        let response = self.request(method, path, query, body, true).await?;
        self.check_status(response).await
    }

    /// Turn a status into the error it means, keeping the server's words.
    async fn check_status(&self, response: reqwest::Response) -> Result<reqwest::Response, Error> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let text = response.text().await.unwrap_or_default();
        let value = serde_json::from_str::<Value>(&text).ok();
        let message = match &value {
            Some(value) => server_message_of_value(value),
            None => text.trim().chars().take(200).collect(),
        };
        Err(match status.as_u16() {
            401 => Error::AuthFailed { message },
            403 => Error::PermissionDenied { message },
            404 => Error::NotFound,
            // A connection token naming an account this user may not use:
            // its own code, since a newer name for an account is worth
            // retrying with.
            400 if value
                .as_ref()
                .and_then(|value| value.get("code"))
                .and_then(Value::as_str)
                == Some("perm_account_invalid") =>
            {
                Error::AccountInvalid { message }
            }
            429 => Error::RateLimited,
            _ => Error::BadResponse {
                message: format!("HTTP {status}: {message}"),
            },
        })
    }

    /// Every list comes back page by page, or as a plain array when the
    /// endpoint does not paginate.
    async fn paged<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> Result<Vec<T>, Error> {
        let mut all = Vec::new();
        let mut offset: u64 = 0;
        // A server that answers the same page for every offset (a broken
        // pager, or one that ignores `offset`) would keep this loop going
        // for good; two alike pages in a row and the read stops instead of
        // spinning behind a loading page.
        let mut previous: Option<String> = None;
        let mut pages = 0usize;
        loop {
            if pages >= MAX_PAGES {
                return Err(Error::BadResponse {
                    message: "the server keeps paging".into(),
                });
            }
            pages += 1;
            let mut page_query = query.to_vec();
            page_query.push(("limit".into(), PAGE_LIMIT.to_string()));
            page_query.push(("offset".into(), offset.to_string()));
            let value: Value = self
                .checked(Method::Get, path, &page_query, None)
                .await?
                .json()
                .await
                .map_err(|error| Error::BadResponse {
                    message: error.to_string(),
                })?;
            let items: Vec<T> = match value.get("results") {
                Some(results) => {
                    serde_json::from_value(results.clone()).map_err(|error| Error::BadResponse {
                        message: error.to_string(),
                    })?
                }
                None => {
                    serde_json::from_value(value.clone()).map_err(|error| Error::BadResponse {
                        message: error.to_string(),
                    })?
                }
            };
            let page = Some(value.to_string());
            if !items.is_empty() && page == previous {
                return Err(Error::BadResponse {
                    message: "the server answered with the same page twice".into(),
                });
            }
            previous = page;
            let returned = items.len() as u64;
            all.extend(items);
            // What ends a list is the page itself: a full page is followed,
            // and so is one a `next` link names. `count` ends nothing: a
            // JumpServer 3 keeps it in a cache and it can be stale — a list
            // of 200 has been seen to say `1`, with no `next`, while 200
            // more were waiting.
            let full = returned == PAGE_LIMIT;
            let linked = value
                .get("next")
                .and_then(Value::as_str)
                .is_some_and(|next| !next.is_empty());
            if returned == 0 || (!full && !linked) {
                break;
            }
            offset += returned;
        }
        Ok(all)
    }

    /// One request, with the authentication headers of `authenticate`. An
    /// expired Bearer token logs in once more before giving up.
    async fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
        refreshable: bool,
    ) -> Result<reqwest::Response, Error> {
        let url = self.url(path, query)?;
        let start = Instant::now();
        let mut request = match method {
            Method::Get => self.http.get(url.clone()),
            Method::Post => self.http.post(url.clone()),
        };
        request = request.header(reqwest::header::ACCEPT, "application/json");
        if let Some(org) = &self.org {
            request = request.header("X-JMS-ORG", org);
        }
        match &self.auth {
            Auth::AccessKey { id, secret } => {
                // draft-cavage http-signatures: HMAC-SHA256 over the request
                // target, the accept header and the date, base64-encoded.
                let date = httpdate::fmt_http_date(SystemTime::now());
                let signature = signature(
                    secret.as_str(),
                    method.as_str(),
                    &request_target(&url),
                    &date,
                );
                request = request.header(reqwest::header::DATE, date).header(
                    reqwest::header::AUTHORIZATION,
                    format!(
                        "Signature keyId=\"{id}\",algorithm=\"hmac-sha256\",\
                             headers=\"(request-target) accept date\",signature=\"{signature}\""
                    ),
                );
            }
            Auth::Password { .. } => {
                let token = self.bearer_token().await?;
                request = request.header(
                    reqwest::header::AUTHORIZATION,
                    format!("Bearer {}", token.as_str()),
                );
            }
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let sent = request.send().await;
        self.traced(method, &url, start, &sent);
        let response = sent?;
        if refreshable
            && response.status().as_u16() == 401
            && matches!(self.auth, Auth::Password { .. })
        {
            *self.bearer.lock().unwrap() = None;
            return Box::pin(self.request(method, path, query, body, false)).await;
        }
        Ok(response)
    }

    /// Keep how a request went: the app shows the last few when a read is
    /// slow or fails, since nothing else says what it was doing.
    fn traced(
        &self,
        method: Method,
        url: &reqwest::Url,
        start: Instant,
        sent: &Result<reqwest::Response, reqwest::Error>,
    ) {
        let mut target = url.path().to_string();
        if let Some(query) = url.query() {
            target.push('?');
            target.push_str(query);
        }
        self.trace.lock().unwrap().push(Trace {
            method: match method {
                Method::Get => "GET",
                Method::Post => "POST",
            },
            target,
            status: sent
                .as_ref()
                .ok()
                .map_or(0, |response| response.status().as_u16()),
            elapsed: start.elapsed(),
        });
    }

    /// One request with no authentication headers of its own: what the
    /// login itself goes by, so it cannot come round to the token it is
    /// meant to fetch.
    async fn request_unauthenticated(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<reqwest::Response, Error> {
        let url = self.url(path, &[])?;
        let start = Instant::now();
        let mut request = match method {
            Method::Get => self.http.get(url.clone()),
            Method::Post => self.http.post(url.clone()),
        };
        request = request.header(reqwest::header::ACCEPT, "application/json");
        if let Some(org) = &self.org {
            request = request.header("X-JMS-ORG", org);
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let sent = request.send().await;
        self.traced(method, &url, start, &sent);
        sent.map_err(Error::from)
    }

    /// The URL of `path` under this server, with `query` appended.
    fn url(&self, path: &str, query: &[(String, String)]) -> Result<reqwest::Url, Error> {
        let mut url = self.base.clone();
        let base_path = url.path().trim_end_matches('/');
        url.set_path(&format!("{base_path}{path}"));
        if !query.is_empty() {
            {
                let mut pairs = url.query_pairs_mut();
                for (name, value) in query {
                    pairs.append_pair(name, value);
                }
            }
        }
        Ok(url)
    }

    /// The cached Bearer token, logging in when there is none.
    async fn bearer_token(&self) -> Result<Zeroizing<String>, Error> {
        if let Some(token) = self.bearer.lock().unwrap().clone() {
            return Ok(token);
        }
        let token = self.login().await?;
        *self.bearer.lock().unwrap() = Some(token.clone());
        Ok(token)
    }

    /// Exchange the password for a Bearer token. A refusal comes back as
    /// HTTP 200 carrying an `error` field, or as a status with one.
    async fn login(&self) -> Result<Zeroizing<String>, Error> {
        let Auth::Password { username, password } = &self.auth else {
            return Err(Error::BadResponse {
                message: "no password to log in with".into(),
            });
        };
        let response = self
            .request_unauthenticated(
                Method::Post,
                "/api/v1/authentication/auth/",
                Some(&json!({
                    "username": username,
                    "password": password.as_str(),
                })),
            )
            .await?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let value: Value = serde_json::from_str(&text).map_err(|_| Error::BadResponse {
            message: format!("HTTP {status}"),
        })?;
        if let Some(error) = value.get("error").and_then(Value::as_str) {
            return Err(match error {
                // The account wants a one-time code, which a saved password
                // cannot answer.
                "mfa_required" | "mfa_code_required" => Error::MfaRequired,
                _ => Error::AuthFailed {
                    message: server_message_of_value(&value),
                },
            });
        }
        if status.is_success() {
            return match value.get("token").and_then(Value::as_str) {
                Some(token) if !token.is_empty() => Ok(Zeroizing::new(token.to_string())),
                _ => Err(Error::BadResponse {
                    message: "the answer has no token".into(),
                }),
            };
        }
        Err(Error::AuthFailed {
            message: server_message_of_value(&value),
        })
    }
}

#[derive(Clone, Copy)]
enum Method {
    Get,
    Post,
}

impl Method {
    fn as_str(self) -> &'static str {
        match self {
            Method::Get => "get",
            Method::Post => "post",
        }
    }
}

/// The signing string's request line: the path with its query, as the
/// request itself carries it.
fn request_target(url: &reqwest::Url) -> String {
    match url.query() {
        Some(query) => format!("{}?{}", url.path(), query),
        None => url.path().to_string(),
    }
}

/// `Signature`'s base64 of the HMAC-SHA256 over the headers it names.
fn signature(secret: &str, method: &str, target: &str, date: &str) -> String {
    let signing =
        format!("(request-target): {method} {target}\naccept: application/json\ndate: {date}");
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key length works");
    mac.update(signing.as_bytes());
    BASE64.encode(mac.finalize().into_bytes())
}

/// The server's words in an error body, when it wrote any: its `msg` or
/// `detail` field.
fn server_message_of_value(value: &Value) -> String {
    ["msg", "detail"]
        .into_iter()
        .find_map(|field| value.get(field).and_then(Value::as_str))
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests;
