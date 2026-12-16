//! Every request against a hand-rolled HTTP stub on this machine, and the
//! signature computed again the way the docs spell it.

use super::*;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::mpsc;
use std::thread::JoinHandle;

/// One request the stub received.
#[derive(Clone, Debug)]
struct Recorded {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Recorded {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(field, _)| field.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// A one-connection-at-a-time HTTP server that answers from `respond` and
/// keeps what it received.
struct Stub {
    url: String,
    requests: mpsc::Receiver<Recorded>,
    _handle: JoinHandle<()>,
}

/// What one request is answered with: its status, its headers, and its
/// body.
type Reply = (u16, Vec<(String, String)>, String);

impl Stub {
    fn start(respond: impl Fn(&Recorded) -> (u16, String) + Send + Sync + 'static) -> Self {
        Self::serve(Arc::new(move |recorded| {
            let (status, body) = respond(recorded);
            (status, Vec::new(), body)
        }))
    }

    /// As [`Stub::start`], for an answer with headers of its own.
    fn with_headers(
        respond: impl Fn(&Recorded) -> (u16, Vec<(&'static str, String)>, String)
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self::serve(Arc::new(move |recorded| {
            let (status, headers, body) = respond(recorded);
            let headers = headers
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect();
            (status, headers, body)
        }))
    }

    fn serve(respond: Arc<dyn Fn(&Recorded) -> Reply + Send + Sync>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, requests) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    break;
                };
                let Some(recorded) = read_request(&mut stream) else {
                    continue;
                };
                let (status, headers, body) = respond(&recorded);
                let _ = sender.send(recorded);
                write_response(&mut stream, status, &headers, &body);
            }
        });
        Self {
            url: format!("http://{address}"),
            requests,
            _handle: handle,
        }
    }

    fn received(&self) -> Recorded {
        self.requests
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the stub received a request")
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Recorded> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
            Err(_) => break,
        }
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let split = buffer.windows(4).position(|window| window == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buffer[..split]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(field, value)| (field.trim().to_string(), value.trim().to_string()))
        .collect();
    let content_length: usize = headers
        .iter()
        .find(|(field, _)| field.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body = buffer[split + 4..].to_vec();
    while body.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => body.extend_from_slice(&chunk[..read]),
            Err(_) => break,
        }
    }
    Some(Recorded {
        method,
        target,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

fn write_response(stream: &mut TcpStream, status: u16, headers: &[(String, String)], body: &str) {
    let mut response = format!(
        "HTTP/1.1 {status} status\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        response.push_str(name);
        response.push_str(": ");
        response.push_str(value);
        response.push_str("\r\n");
    }
    response.push_str("\r\n");
    response.push_str(body);
    let _ = stream.write_all(response.as_bytes());
}

fn key_client(url: &str) -> JumpServerClient {
    let mut client = JumpServerClient::new(url, "ShellRS test").unwrap();
    client.set_auth(Auth::AccessKey {
        id: "9d24b7e8-39d2-4f5a-8bd1-66e5a5c73f01".into(),
        secret: Zeroizing::new("the-secret".into()),
    });
    client
}

#[test]
fn a_bad_address_is_refused_before_any_request() {
    for url in ["", "not a url", "ftp://jms.example.com"] {
        assert!(
            matches!(
                JumpServerClient::new(url, "ShellRS test"),
                Err(Error::BadUrl(_))
            ),
            "{url:?}"
        );
    }
}

#[tokio::test]
async fn an_access_key_request_is_signed_the_way_the_docs_spell_it() {
    let stub = Stub::start(|_| (200, "{\"results\": [], \"count\": 0}".into()));
    let client = key_client(&stub.url);
    client.verify().await.unwrap();
    let recorded = stub.received();
    let authorization = recorded
        .header("authorization")
        .expect("signed")
        .to_string();
    assert!(authorization.starts_with("Signature keyId=\"9d24b7e8-39d2-4f5a-8bd1-66e5a5c73f01\","));
    assert!(authorization.contains("algorithm=\"hmac-sha256\""));
    assert!(authorization.contains("headers=\"(request-target) accept date\""));
    let signature = authorization
        .rsplit("signature=\"")
        .next()
        .unwrap()
        .trim_end_matches('"');
    // The signing string, spelled out again: the request target, the
    // accept header and the date, each `name: value`, joined by newlines.
    let date = recorded.header("date").expect("a date header").to_string();
    httpdate::parse_http_date(&date).expect("an RFC 7231 date");
    let signing = format!(
        "(request-target): get {}\naccept: application/json\ndate: {date}",
        recorded.target
    );
    let mut mac = Hmac::<Sha256>::new_from_slice(b"the-secret").unwrap();
    mac.update(signing.as_bytes());
    assert_eq!(signature, BASE64.encode(mac.finalize().into_bytes()));
    // The signature is not the only thing: the accept header the signature
    // covers is really sent.
    assert_eq!(recorded.header("accept"), Some("application/json"));
}

#[tokio::test]
async fn the_organization_header_rides_along_only_when_set() {
    let stub = Stub::start(|_| (200, "{\"results\": [], \"count\": 0}".into()));
    let mut client = key_client(&stub.url);
    client.set_org(Some("机房的组织 id".into()));
    client.verify().await.unwrap();
    assert_eq!(
        stub.received().header("x-jms-org"),
        Some("机房的组织 id"),
        "the header selects the organization"
    );

    let stub = Stub::start(|_| (200, "{\"results\": [], \"count\": 0}".into()));
    let client = key_client(&stub.url);
    client.verify().await.unwrap();
    assert_eq!(stub.received().header("x-jms-org"), None);
}

#[tokio::test]
async fn a_path_under_the_server_is_kept() {
    let stub = Stub::start(|_| (200, "{\"results\": [], \"count\": 0}".into()));
    let client = key_client(&format!("{}/jumpserver/", stub.url));
    client.verify().await.unwrap();
    assert_eq!(
        stub.received().target,
        "/jumpserver/api/v1/perms/users/self/assets/?limit=1&offset=0"
    );
}

#[tokio::test]
async fn lists_are_followed_through_their_pages() {
    // The shape a real server answers with: a platform whose id is a
    // number, category and type as objects, a null zone, connectivity.
    let assets = r#"[
        {"id": "a1", "name": "web", "address": "10.0.0.1",
         "platform": {"id": 1, "name": "Linux"}, "zone": null,
         "category": {"value": "host", "label": "Host"},
         "type": {"value": "linux", "label": "Linux"},
         "connectivity": {"value": "err", "label": "Error"},
         "nodes": [{"id": "n1", "name": "华东"}], "labels": []},
        {"id": "a2", "name": "db", "address": "10.0.0.2", "is_active": false}
    ]"#;
    let stub = Stub::start(move |recorded| {
        if recorded.target.contains("offset=0") {
            (
                200,
                format!(
                    r#"{{"count": 3, "next": "http://next/api/v1/perms/users/self/assets/?limit=200&offset=2", "results": {assets}}}"#
                ),
            )
        } else {
            (
                200,
                r#"{"count": 3, "next": null, "results": [{"id": "a3", "name": "cache", "address": "10.0.0.3"}]}"#.into(),
            )
        }
    });
    let client = key_client(&stub.url);
    let assets = client.assets().await.unwrap();
    assert_eq!(assets.len(), 3);
    assert_eq!(assets[2].id, "a3");
    assert!(!assets[1].is_active);
}

#[tokio::test]
async fn an_endpoint_that_answers_a_plain_array_is_read_as_one_page() {
    let stub = Stub::start(|_| {
        (
            200,
            r#"[{"id": "org-1", "name": "默认组织"}, {"id": "org-2", "name": "生产"}]"#.into(),
        )
    });
    let client = key_client(&stub.url);
    let orgs = client.orgs().await.unwrap();
    assert_eq!(orgs.len(), 2);
    assert_eq!(orgs[1].name, "生产");
}

/// The system organization is no place for people's assets, as the web UI
/// treats it.
#[tokio::test]
async fn the_system_organization_is_left_out() {
    // Both builtin organizations say `internal`, as JumpServer tells it;
    // only `SYSTEM` is no place for people's assets.
    let stub = Stub::start(|_| {
        (
            200,
            r#"[{"id": "org-1", "name": "DEFAULT", "internal": true, "is_default": true},
                {"id": "org-2", "name": "SYSTEM", "internal": true},
                {"id": "org-3", "name": "生产", "internal": false}]"#
                .into(),
        )
    });
    let client = key_client(&stub.url);
    let orgs = client.orgs().await.unwrap();
    let ids: Vec<&str> = orgs.iter().map(|org| org.id.as_str()).collect();
    assert_eq!(ids, ["org-1", "org-3"]);
}

/// A node's path is rooted at the organization's own node, which is no
/// group.
#[test]
fn a_nodes_path_drops_the_organizations_own_node() {
    let node = |full_value: &str| Node {
        id: "n".into(),
        full_value: full_value.into(),
        name: String::new(),
    };
    assert_eq!(node("/DEFAULT/生产/华东").path(), "生产/华东");
    assert_eq!(node("/DEFAULT/生产").path(), "生产");
    assert_eq!(node("/DEFAULT").path(), "");
    assert_eq!(node("/").path(), "");
    assert_eq!(node("").path(), "");
}

#[tokio::test]
async fn an_asset_detail_names_protocols_and_accounts() {
    let stub = Stub::start(|recorded| {
        assert!(recorded.target.contains("/assets/asset-1/"));
        (
            200,
            r#"{
                "id": "asset-1", "name": "web", "is_active": false,
                "permed_protocols": [{"name": "ssh", "port": 2222, "public": true,
                    "setting": {"sftp_home": "/tmp", "sftp_enabled": true}},
                    {"name": "sftp", "port": 22}],
                "permed_accounts": [
                    {"id": "acc-1", "name": "root", "username": "root", "secret_type": "password",
                     "alias": "", "actions": []},
                    {"id": "acc-2", "name": "deploy key", "secret_type": "ssh_key"}
                ]
            }"#
            .into(),
        )
    });
    let client = key_client(&stub.url);
    let detail = client.asset_detail("asset-1").await.unwrap();
    assert_eq!(detail.ssh_port(), Some(2222));
    assert_eq!(detail.accounts.len(), 2);
    assert_eq!(detail.accounts[1].username, "");
    assert!(!detail.is_active, "the disabled flag is read");
}

#[tokio::test]
async fn an_asset_detail_falls_back_to_the_plain_field_names() {
    let stub = Stub::start(|_| {
        (
            200,
            r#"{
                "id": "asset-1",
                "protocols": [{"name": "SSH"}],
                "accounts": [{"id": "acc-1", "username": "root"}]
            }"#
            .into(),
        )
    });
    let client = key_client(&stub.url);
    let detail = client.asset_detail("asset-1").await.unwrap();
    assert_eq!(detail.ssh_port(), Some(22), "a protocol without a port");
    assert_eq!(detail.accounts[0].id, "acc-1");
    assert!(
        detail.is_active,
        "a server that does not say is taken as enabled"
    );
}

#[tokio::test]
async fn a_connection_token_is_minted_with_its_protocol() {
    for (protocol, spelling) in [(ProtocolKind::Ssh, "ssh"), (ProtocolKind::Sftp, "sftp")] {
        let spelling = spelling.to_string();
        let served = spelling.clone();
        let stub = Stub::start(move |recorded| {
            assert_eq!(recorded.method, "POST");
            assert!(
                recorded
                    .target
                    .ends_with("/api/v1/authentication/connection-token/")
            );
            (
                200,
                format!(
                    r#"{{"id": "token-{served}", "value": "secret-{served}", "asset": "a1", "account": "acc-1", "protocol": "{served}"}}"#,
                ),
            )
        });
        let client = key_client(&stub.url);
        let token = client
            .create_connection_token("a1", "acc-1", protocol)
            .await
            .unwrap();
        assert_eq!(token.id, format!("token-{spelling}"));
        assert_eq!(token.value.as_str(), format!("secret-{spelling}"));
        // How the bastion's terminal port takes it: the id in the user
        // name, the value as the password.
        assert_eq!(token.user(), format!("JMS-token-{spelling}"));
        let shown = format!("{token:?}");
        assert!(shown.contains(&token.id), "{shown}");
        assert!(!shown.contains(token.value.as_str()), "{shown}");
        let body: Value = serde_json::from_str(&stub.received().body).unwrap();
        assert_eq!(body["asset"], "a1");
        assert_eq!(body["account"], "acc-1");
        assert_eq!(body["protocol"], spelling.as_str());
        // Newer servers require the method to be named; koko's clients.
        assert_eq!(
            body["connect_method"],
            match protocol {
                ProtocolKind::Ssh => "ssh_client",
                ProtocolKind::Sftp => "sftp_client",
            }
        );
    }
}

#[tokio::test]
async fn a_password_logs_in_and_rides_as_a_bearer() {
    let stub = Stub::start(|recorded| {
        if recorded.target.ends_with("/authentication/auth/") {
            assert_eq!(recorded.method, "POST");
            let body: Value = serde_json::from_str(&recorded.body).unwrap();
            assert_eq!(body["username"], "admin");
            assert_eq!(body["password"], "the-password");
            (
                200,
                r#"{"token": "bearer-token-1", "keyword": "Bearer", "date_expired": "2026-12-09 14:00:00 +0800"}"#.into(),
            )
        } else {
            assert_eq!(
                recorded.header("authorization"),
                Some("Bearer bearer-token-1")
            );
            (200, "{\"results\": [], \"count\": 0}".into())
        }
    });
    let mut client = JumpServerClient::new(&stub.url, "ShellRS test").unwrap();
    client.set_auth(Auth::Password {
        username: "admin".into(),
        password: Zeroizing::new("the-password".into()),
    });
    client.verify().await.unwrap();
    client.verify().await.unwrap();
}

#[tokio::test]
async fn an_expired_bearer_logs_in_once_more() {
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
    let logins = Arc::new(AtomicUsize::new(0));
    let gets = Arc::new(AtomicUsize::new(0));
    let stub = Stub::start(move |recorded| {
        if recorded.target.ends_with("/authentication/auth/") {
            let login = logins.fetch_add(1, AtomicOrdering::SeqCst) + 1;
            (
                200,
                format!(r#"{{"token": "bearer-{login}", "keyword": "Bearer"}}"#),
            )
        } else {
            let get = gets.fetch_add(1, AtomicOrdering::SeqCst);
            if get == 0 {
                // The token the client just cached is already stale.
                (401, "{\"detail\": \"token expired\"}".into())
            } else {
                assert_eq!(recorded.header("authorization"), Some("Bearer bearer-2"));
                (200, "{\"results\": [], \"count\": 0}".into())
            }
        }
    });
    let mut client = JumpServerClient::new(&stub.url, "ShellRS test").unwrap();
    client.set_auth(Auth::Password {
        username: "admin".into(),
        password: Zeroizing::new("the-password".into()),
    });
    client.verify().await.unwrap();
}

#[tokio::test]
async fn a_refused_password_says_what_the_server_said() {
    let stub = Stub::start(|_| {
        (
            400,
            r#"{"error": "passwd_invalid", "msg": "用户名或密码不正确"}"#.into(),
        )
    });
    let mut client = JumpServerClient::new(&stub.url, "ShellRS test").unwrap();
    client.set_auth(Auth::Password {
        username: "admin".into(),
        password: Zeroizing::new("wrong".into()),
    });
    let error = client.verify().await.unwrap_err();
    assert!(
        matches!(error, Error::AuthFailed { ref message } if message == "用户名或密码不正确"),
        "{error:?}"
    );
}

#[tokio::test]
async fn an_account_with_mfa_is_told_apart_from_a_bad_password() {
    let stub = Stub::start(|_| {
        (
            200,
            r#"{"error": "mfa_required", "msg": "请输入 MFA 验证码", "data": {"choices": ["Google Authenticator (OTP)"]}}"#.into(),
        )
    });
    let mut client = JumpServerClient::new(&stub.url, "ShellRS test").unwrap();
    client.set_auth(Auth::Password {
        username: "admin".into(),
        password: Zeroizing::new("right-but-mfa".into()),
    });
    assert!(matches!(client.verify().await, Err(Error::MfaRequired)));
}

#[tokio::test]
async fn statuses_become_the_errors_they_mean() {
    for (status, expected) in [
        (403, "permission"),
        (404, "not found"),
        (429, "rate limited"),
        (500, "bad response"),
    ] {
        let expected = expected.to_string();
        let stub = Stub::start(move |_| (status, "{\"detail\": \"no\"}".into()));
        let client = key_client(&stub.url);
        let error = client.verify().await.unwrap_err().to_string();
        assert!(error.contains(&expected), "{status}: {error}");
    }
}

#[tokio::test]
async fn a_permission_denied_keeps_the_servers_words() {
    let stub = Stub::start(|_| {
        (
            403,
            r#"{"detail": "该资产不存在", "msg": "no asset"}"#.into(),
        )
    });
    let client = key_client(&stub.url);
    let error = client.asset_detail("gone").await.unwrap_err();
    assert!(
        matches!(error, Error::PermissionDenied { ref message } if message.contains("no asset")),
        "{error:?}"
    );
}

#[test]
fn a_token_names_an_account_by_the_alias_the_server_gave_it() {
    let account = |id: &str, alias: &str, username: &str| Account {
        id: id.into(),
        name: String::new(),
        username: username.into(),
        alias: alias.into(),
        secret_type: None,
    };
    // JumpServer 5 aliases a real account by its id, 3 by its username;
    // both take the alias the detail named.
    assert_eq!(account("66cc", "66cc", "root").token_name(), "66cc");
    assert_eq!(account("55ff", "root", "root").token_name(), "root");
    // A server that names no alias still takes the id it always had.
    assert_eq!(account("acc-1", "", "root").token_name(), "acc-1");
}

#[tokio::test]
async fn an_account_the_bastion_does_not_take_is_its_own_error() {
    let stub = Stub::start(|_| {
        (
            400,
            r#"{"code":"perm_account_invalid","detail":"Account not found"}"#.into(),
        )
    });
    let client = key_client(&stub.url);
    let error = client
        .create_connection_token("asset-1", "acc-1", ProtocolKind::Ssh)
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AccountInvalid { .. }), "{error:?}");
}

#[tokio::test]
async fn a_pager_that_answers_the_same_page_twice_is_stopped() {
    // A broken pager that keeps `next` set and ignores `offset` would
    // otherwise keep this read going for good.
    let page = r#"{"count":500,"next":"http://jms/api/?offset=200","results":[{"id":"a1","name":"web-01","address":"10.0.0.9","nodes":[],"platform":{"name":"Linux"}}]}"#;
    let stub = Stub::start(move |_| (200, page.to_string()));
    let client = key_client(&stub.url);
    let error = client.assets().await.unwrap_err();
    assert!(matches!(error, Error::BadResponse { .. }), "{error:?}");
}

/// A page of `count` assets, numbered from `first`, with a `count` of the
/// envelope that says whatever `says` does.
fn page_of(count: usize, first: usize, says: usize) -> String {
    let items = (first..first + count)
        .map(|i| {
            format!(r#"{{"id": "a{i}", "name": "web-{i}", "address": "10.0.0.{i}", "nodes": []}}"#)
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"{{"count": {says}, "next": null, "results": [{items}]}}"#)
}

#[tokio::test]
async fn a_stale_count_does_not_end_a_list_early() {
    // A JumpServer 3 keeps `count` in a cache: a list of 201 has been seen
    // to answer `count: 1` and no `next` over a full page of 200. The page
    // is what is followed.
    let stub = Stub::start(move |recorded| {
        if recorded.target.contains("offset=0") {
            (200, page_of(200, 1, 1))
        } else {
            (200, page_of(1, 201, 1))
        }
    });
    let client = key_client(&stub.url);
    let assets = client.assets().await.unwrap();
    assert_eq!(assets.len(), 201);
    assert_eq!(assets[200].id, "a201");
}

/// The tree the web UI reads, as JumpServer 3 and 5 answer it.
const TREE: &str = r#"[
 {"id": "1", "name": "Default (2)", "title": "Default (2)", "pId": "",
  "isParent": true, "open": true,
  "meta": {"type": "node", "data": {"id": "6209ed9d-4beb-4efc-aff5-76e51f41e191", "key": "1", "value": "Default"}}},
 {"id": "1:0", "name": "生产 (2)", "title": "生产 (2)", "pId": "1",
  "isParent": true, "open": false,
  "meta": {"type": "node", "data": {"id": "4b9e170c-2d06-4fae-9883-50d27831be7f", "key": "1:0", "value": "生产"}}},
 {"id": "1:0:0", "name": "华东 (2)", "title": "华东 (2)", "pId": "1:0",
  "isParent": true, "open": false,
  "meta": {"type": "node", "data": {"id": "f5871dd7-a857-454c-ba97-fa515dfb6e9d", "key": "1:0:0", "value": "华东"}}},
 {"id": "favorite", "name": "收藏夹 (1)", "title": "收藏夹 (1)", "pId": "",
  "isParent": true, "open": true,
  "meta": {"type": "node", "data": {"id": "favorite", "key": "favorite", "value": "收藏夹"}}},
 {"id": "a1", "name": "web-01", "title": "10.0.0.9", "pId": "1:0:0",
  "isParent": false, "open": false, "iconSkin": "linux", "chkDisabled": false,
  "meta": {"type": "asset", "data": {"platform_type": "linux", "org_name": "Default", "sftp": true, "name": "web-01", "address": "10.0.0.9"}}},
 {"id": "a2", "name": "db-01", "title": "10.0.1.2", "pId": "1:0",
  "isParent": false, "open": false,
  "meta": {"type": "asset", "data": {"platform_type": "windows", "org_name": "Default", "sftp": false, "name": "db-01", "address": "10.0.1.2"}}},
 {"id": "a1", "name": "web-01", "title": "10.0.0.9", "pId": "favorite",
  "isParent": false, "open": false,
  "meta": {"type": "asset", "data": {"platform_type": "linux", "org_name": "Default", "sftp": true, "name": "web-01", "address": "10.0.0.9"}}},
 {"id": "x9", "name": "something new", "pId": "1", "isParent": false,
  "meta": {"type": "zone", "data": {}}}
]"#;

#[tokio::test]
async fn a_tree_is_read_with_its_nodes_and_its_assets() {
    let stub = Stub::with_headers(move |recorded| {
        let next = vec![("X-JMS-TREE-OFFSET", "2".to_string())];
        match recorded.target.contains("offset=0") {
            true => (200, next, TREE.to_string()),
            false => (200, next, "[]".to_string()),
        }
    });
    let client = key_client(&stub.url);
    let tree = client.tree().await.unwrap();
    // The organization's own node and the favorites are no group.
    let paths: Vec<&str> = tree.nodes.iter().map(|node| node.path.as_str()).collect();
    assert_eq!(paths, ["", "生产", "生产/华东", ""]);
    // An asset in two places is kept once, where it came first.
    let ids: Vec<&str> = tree.assets.iter().map(|asset| asset.id.as_str()).collect();
    assert_eq!(ids, ["a1", "a2"]);
    assert_eq!(tree.assets[0].parent, "1:0:0");
    assert_eq!(tree.assets[0].address, "10.0.0.9");
    assert_eq!(tree.assets[0].platform_type.as_deref(), Some("linux"));
    assert_eq!(tree.assets[1].platform_type.as_deref(), Some("windows"));
    assert!(
        tree.assets.iter().all(|asset| asset.is_active),
        "a tree that does not say keeps its assets enabled"
    );
    // The offset the server named is sent back, until a page is empty.
    let first = stub.received();
    let second = stub.received();
    assert!(
        first
            .target
            .ends_with("/nodes/all-with-assets/tree/?offset=0")
    );
    assert!(
        second
            .target
            .ends_with("/nodes/all-with-assets/tree/?offset=2")
    );
}

#[tokio::test]
async fn a_tree_that_says_an_asset_is_disabled_says_so() {
    let stub = Stub::start(move |_| {
        (
            200,
            r#"[{"id": "a1", "name": "off", "pId": "1", "isParent": false,
                "meta": {"type": "asset", "data": {"name": "off", "address": "10.0.0.1", "is_active": false}}}]"#
                .into(),
        )
    });
    let client = key_client(&stub.url);
    let tree = client.tree().await.unwrap();
    assert!(!tree.assets[0].is_active);
}

#[tokio::test]
async fn a_tree_with_no_assets_is_one_request() {
    let stub = Stub::start(move |_| {
        (200, r#"[{"id": "1", "name": "Default (0)", "pId": "", "isParent": true, "meta": {"type": "node", "data": {"id": "o1", "key": "1", "value": "Default"}}}]"#.into())
    });
    let client = key_client(&stub.url);
    let tree = client.tree().await.unwrap();
    assert!(tree.assets.is_empty());
    assert_eq!(tree.nodes.len(), 1);
}

#[tokio::test]
async fn a_big_tree_is_followed_to_its_end() {
    let stub = Stub::with_headers(|recorded| {
        let offset = recorded
            .target
            .rsplit("offset=")
            .next()
            .and_then(|offset| offset.parse::<usize>().ok())
            .unwrap_or(0);
        let next = match offset {
            0 => 10_000,
            10_000 => 10_500,
            _ => 10_500,
        };
        let body = match offset {
            0 => TREE.to_string(),
            10_000 => TREE.to_string(),
            _ => "[]".to_string(),
        };
        (200, vec![("X-JMS-TREE-OFFSET", next.to_string())], body)
    });
    let client = key_client(&stub.url);
    let tree = client.tree().await.unwrap();
    // A page answered twice with the same items is still two pages: the
    // tree keeps what came, once.
    assert_eq!(tree.assets.len(), 2);
    for expected in ["offset=0", "offset=10000", "offset=10500"] {
        assert!(stub.received().target.contains(expected));
    }
}

#[tokio::test]
async fn the_profile_names_the_organizations_of_an_account_that_may_not_list_them() {
    // What a JumpServer 3 says in a profile: the root over every
    // organization, which holds no assets, and the organization itself.
    let stub = Stub::start(move |_| {
        (
            200,
            r#"{"username": "ops", "workbench_orgs": [
                {"id": "00000000-0000-0000-0000-000000000000", "name": "所有组织", "is_root": true},
                {"id": "00000000-0000-0000-0000-000000000002", "name": "Default", "is_default": true},
                {"id": "00000000-0000-0000-0000-000000000004", "name": "SYSTEM", "internal": true}
            ]}"#
                .into(),
        )
    });
    let client = key_client(&stub.url);
    let orgs = client.workbench_orgs().await.unwrap();
    let ids: Vec<&str> = orgs.iter().map(|org| org.id.as_str()).collect();
    assert_eq!(ids, ["00000000-0000-0000-0000-000000000002"]);
}

#[tokio::test]
async fn every_request_is_kept_in_the_trace() {
    // A full page, then a page the server does not have.
    let stub = Stub::start(move |recorded| match recorded.target.contains("offset=0") {
        true => (200, page_of(200, 1, 400)),
        false => (404, r#"{"detail": "no page"}"#.into()),
    });
    let client = key_client(&stub.url);
    let (first, fresh) = client.traces_since(0);
    assert_eq!(first, 0);
    assert!(fresh.is_empty(), "nothing was asked yet");
    let error = client.assets().await.unwrap_err();
    assert!(matches!(error, Error::NotFound), "{error:?}");
    let (total, fresh) = client.traces_since(first);
    assert_eq!(total, 2);
    assert_eq!(fresh.len(), 2);
    assert_eq!(fresh[0].method, "GET");
    assert!(
        fresh[0]
            .target
            .ends_with("/perms/users/self/assets/?limit=200&offset=0")
    );
    assert_eq!(fresh[0].status, 200);
    assert_eq!(fresh[1].status, 404);
    // Asked again from where the last reading stopped: nothing new.
    let (again, fresh) = client.traces_since(total);
    assert_eq!(again, total);
    assert!(fresh.is_empty());
}

/// The client against a real JumpServer, when one is given in
/// `SHELLRS_TEST_JMS_URL` / `_USER` / `_PASSWORD` (an account that may
/// connect to at least one asset); skipped otherwise, as the sync cores'
/// live tests. Run with `-- --include-ignored`.
#[tokio::test]
#[ignore = "needs SHELLRS_TEST_JMS_URL, SHELLRS_TEST_JMS_USER and SHELLRS_TEST_JMS_PASSWORD"]
async fn a_real_bastion_gives_orgs_assets_and_a_token() {
    let Ok(url) = std::env::var("SHELLRS_TEST_JMS_URL") else {
        return;
    };
    let user = std::env::var("SHELLRS_TEST_JMS_USER").unwrap_or_else(|_| "admin".into());
    let password = std::env::var("SHELLRS_TEST_JMS_PASSWORD").unwrap_or_else(|_| "ChangeMe".into());
    let mut client = JumpServerClient::new(&url, "ShellRS test").unwrap();
    client.set_auth(Auth::Password {
        username: user,
        password: Zeroizing::new(password),
    });
    eprintln!("[live] verify…");
    client.verify().await.unwrap();
    // A normal account may not list organizations (403): then the
    // account's own current organization serves and no header is sent.
    eprintln!("[live] orgs…");
    match client.orgs().await {
        Ok(orgs) => {
            eprintln!("[live] orgs = {}", orgs.len());
            if let Some(org) = orgs.first() {
                client.set_org(Some(org.id.clone()));
            }
        }
        Err(Error::PermissionDenied { .. }) => eprintln!("[live] orgs refused; own organization"),
        Err(error) => panic!("listing organizations: {error:?}"),
    }
    eprintln!("[live] nodes…");
    let _nodes = client.nodes().await.unwrap();
    eprintln!("[live] tree…");
    let tree = client.tree().await.unwrap();
    eprintln!(
        "[live] tree = {} node(s), {} asset(s)",
        tree.nodes.len(),
        tree.assets.len()
    );
    assert!(!tree.assets.is_empty(), "the tree names no asset");
    eprintln!("[live] assets…");
    let assets = client.assets().await.unwrap();
    eprintln!("[live] assets = {}", assets.len());
    assert!(!assets.is_empty(), "the account may use no asset");
    // A bastion may hold assets with no account or without SSH; the
    // first one that has both is the one to try.
    let mut picked = None;
    for asset in &assets {
        eprintln!("[live] detail of {}…", asset.id);
        let detail = client.asset_detail(&asset.id).await.unwrap();
        if detail.accounts.is_empty() || detail.ssh_port().is_none() {
            continue;
        }
        picked = Some((asset, detail));
        break;
    }
    let Some((asset, detail)) = picked else {
        panic!("no asset has an SSH protocol and an account to use it");
    };
    eprintln!("[live] detail: {} account(s)", detail.accounts.len());
    assert!(
        !detail.accounts[0].token_name().is_empty(),
        "the account has no name a token could take"
    );
    let Some(port) = detail.ssh_port() else {
        panic!("the asset has no SSH protocol: {detail:?}");
    };
    assert_ne!(port, 0);
    for protocol in [ProtocolKind::Ssh, ProtocolKind::Sftp] {
        let token = client
            .create_connection_token(&asset.id, detail.accounts[0].token_name(), protocol)
            .await
            .unwrap();
        assert!(!token.id.is_empty(), "an empty connection token");
        // Without its value there is no way in: the terminal port takes the
        // token as a password login.
        assert!(!token.value.is_empty(), "the connection token has no value");
    }
}

#[tokio::test]
async fn debug_never_shows_a_secret() {
    let auth = Auth::Password {
        username: "admin".into(),
        password: Zeroizing::new("hunter2".into()),
    };
    let shown = format!("{auth:?}");
    assert!(!shown.contains("hunter2"), "{shown}");
    let auth = Auth::AccessKey {
        id: "key-id".into(),
        secret: Zeroizing::new("hunter3".into()),
    };
    let shown = format!("{auth:?}");
    assert!(!shown.contains("hunter3"), "{shown}");
}

#[test]
fn the_sftp_home_is_read_from_the_asset_platform() {
    let home = |protocols: serde_json::Value| -> Option<String> {
        let detail: crate::model::AssetDetail = serde_json::from_value(serde_json::json!({
            "permed_protocols": protocols,
            "permed_accounts": [],
        }))
        .unwrap();
        detail.sftp_home()
    };
    assert_eq!(
        home(serde_json::json!([
            {"name": "sftp", "port": 22, "setting": {"sftp_home": "/tmp"}}
        ])),
        Some("/tmp".into())
    );
    assert_eq!(
        home(serde_json::json!([
            {"name": "sftp", "port": 22, "setting": {"sftp_home": "/data/"}}
        ])),
        Some("/data".into())
    );
    assert_eq!(
        home(serde_json::json!([
            {"name": "sftp", "port": 22, "setting": {"sftp_home": "/"}}
        ])),
        Some("/".into())
    );
    // Koko roots at /tmp when the platform lists no sftp protocol.
    assert_eq!(
        home(serde_json::json!([{"name": "ssh", "port": 22}])),
        Some("/tmp".into())
    );
    // Home-directory and variable settings are not named by the API.
    for value in ["", "home", "~", "${HOME}", "/srv/${USER}"] {
        assert_eq!(
            home(serde_json::json!([
                {"name": "sftp", "port": 22, "setting": {"sftp_home": value}}
            ])),
            None,
            "{value:?}"
        );
    }
}
