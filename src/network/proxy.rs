//! The proxy in force, as the threads that make requests ask for it.

use std::sync::{Arc, Mutex, MutexGuard};

use reqwest::Proxy;
use url::Url;
use zeroize::Zeroizing;

use super::model::{NetworkSettings, ProxyMode, ProxyServer, is_local};
use super::password::{InMemoryProxyPassword, ProxyPasswordStore};
use crate::i18n::t;

/// The proxy ShellRS's own requests go through. A handle: the workspace
/// sets it as the settings change, and each client is made with what it
/// says then, on the thread that makes its requests.
#[derive(Clone)]
pub struct AppProxy(Arc<Inner>);

struct Inner {
    passwords: Arc<dyn ProxyPasswordStore>,
    state: Mutex<State>,
}

struct State {
    settings: NetworkSettings,
    password: Password,
    /// Goes up with every change, for a client kept between requests.
    version: u64,
}

/// The password of the proxy set by hand, read from the keychain once, when
/// a request first needs it.
#[derive(Clone)]
enum Password {
    Unread,
    Known(Option<Zeroizing<String>>),
}

/// How a client goes out.
enum Route {
    System,
    Direct,
    Through(Url),
}

impl AppProxy {
    pub fn new(passwords: Arc<dyn ProxyPasswordStore>, settings: NetworkSettings) -> Self {
        Self(Arc::new(Inner {
            passwords,
            state: Mutex::new(State {
                settings,
                password: Password::Unread,
                version: 0,
            }),
        }))
    }

    /// Through `server` with `password`, whatever the settings say: to try
    /// a server before it is saved.
    pub fn through(server: ProxyServer, password: Option<Zeroizing<String>>) -> Self {
        let proxy = Self::new(
            Arc::new(InMemoryProxyPassword::default()),
            NetworkSettings {
                proxy: ProxyMode::Manual,
                server: Some(server),
            },
        );
        proxy.state().password = Password::Known(password);
        proxy
    }

    /// No proxy: for the tests' loopback servers, which a developer's proxy
    /// would capture.
    pub fn off() -> Self {
        Self::new(
            Arc::new(InMemoryProxyPassword::default()),
            NetworkSettings {
                proxy: ProxyMode::Off,
                server: None,
            },
        )
    }

    /// The settings changed. Requests made from now on go by them.
    pub fn set(&self, settings: &NetworkSettings) {
        let mut state = self.state();
        if state.settings != *settings {
            state.settings = settings.clone();
            state.version += 1;
        }
    }

    /// Use `password` from now on. Saving it is [`Self::save_password`]'s,
    /// which blocks.
    pub fn use_password(&self, password: Option<Zeroizing<String>>) {
        let mut state = self.state();
        state.password = Password::Known(password);
        state.version += 1;
    }

    /// Write the password in use to the keychain. Blocks.
    pub fn save_password(&self) -> anyhow::Result<()> {
        let password = self.state().password.clone();
        match password {
            Password::Known(password) => self
                .0
                .passwords
                .write(password.as_ref().map(|password| password.as_str())),
            Password::Unread => Ok(()),
        }
    }

    /// The password of the proxy set by hand. Blocks the first time.
    pub fn password(&self) -> anyhow::Result<Option<Zeroizing<String>>> {
        if let Password::Known(password) = &self.state().password {
            return Ok(password.clone());
        }
        // Not while holding the lock: the keychain may wait for the user.
        let read = self.0.passwords.read()?;
        let mut state = self.state();
        if let Password::Known(password) = &state.password {
            return Ok(password.clone());
        }
        state.password = Password::Known(read.clone());
        Ok(read)
    }

    /// Which settings and password are in force, for a client kept between
    /// requests: another number, and it is to be made anew.
    pub fn version(&self) -> u64 {
        self.state().version
    }

    /// `builder` going out as the settings say. May block on the keychain.
    pub fn blocking(
        &self,
        builder: reqwest::blocking::ClientBuilder,
    ) -> Result<reqwest::blocking::ClientBuilder, String> {
        Ok(match self.route()? {
            Route::System => builder,
            Route::Direct => builder.no_proxy(),
            Route::Through(server) => builder.proxy(through(server)),
        })
    }

    /// The same for a client of async requests; making it may block on the
    /// keychain all the same.
    pub fn asynchronous(
        &self,
        builder: reqwest::ClientBuilder,
    ) -> Result<reqwest::ClientBuilder, String> {
        Ok(match self.route()? {
            Route::System => builder,
            Route::Direct => builder.no_proxy(),
            Route::Through(server) => builder.proxy(through(server)),
        })
    }

    /// A password that cannot be read is an error, not a try without it:
    /// the proxy's refusal would hide why.
    fn route(&self) -> Result<Route, String> {
        let settings = self.state().settings.clone();
        let Some(server) = settings.manual() else {
            return Ok(match settings.mode() {
                ProxyMode::Off => Route::Direct,
                ProxyMode::System | ProxyMode::Manual => Route::System,
            });
        };
        let password = match server.user {
            Some(_) => self.password().map_err(|error| {
                t!("network.proxy.password_unreadable", error = error).to_string()
            })?,
            None => None,
        };
        server
            .url(password.as_ref().map(|password| password.as_str()))
            .map(Route::Through)
            .map_err(|_| t!("network.proxy.bad_host").to_string())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }
}

/// Everything but this computer and its network goes through `server`.
fn through(server: Url) -> Proxy {
    Proxy::custom(move |target| (!is_local(target)).then(|| server.clone()))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use zeroize::Zeroizing;

    use super::AppProxy;
    use crate::network::{
        InMemoryProxyPassword, NetworkSettings, ProxyMode, ProxyPasswordStore, ProxyProtocol,
        ProxyServer,
    };

    const ANSWER: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok";

    /// Answer one connection with `serve`.
    fn listen<T: Send + 'static>(
        serve: impl FnOnce(TcpStream) -> T + Send + 'static,
    ) -> (u16, JoinHandle<T>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = thread::spawn(move || serve(listener.accept().unwrap().0));
        (port, served)
    }

    /// The lines of a request's head.
    fn head(stream: &TcpStream) -> Vec<String> {
        BufReader::new(stream.try_clone().unwrap())
            .lines()
            .map(Result::unwrap)
            .take_while(|line| !line.is_empty())
            .collect()
    }

    fn server(protocol: ProxyProtocol, port: u16, user: Option<&str>) -> ProxyServer {
        ProxyServer {
            protocol,
            host: "127.0.0.1".into(),
            port,
            user: user.map(str::to_owned),
        }
    }

    fn get(proxy: &AppProxy, url: &str) -> Result<String, String> {
        proxy
            .blocking(reqwest::blocking::Client::builder().timeout(Duration::from_secs(5)))?
            .build()
            .unwrap()
            .get(url)
            .send()
            .and_then(|response| response.text())
            .map_err(|error| error.to_string())
    }

    #[test]
    fn an_http_proxy_gets_the_request_and_its_login() {
        let (port, served) = listen(|mut stream| {
            let head = head(&stream);
            stream.write_all(ANSWER).unwrap();
            head
        });
        let proxy = AppProxy::through(
            server(ProxyProtocol::Http, port, Some("me")),
            Some(Zeroizing::new("p:@/ss %1".into())),
        );
        assert_eq!(
            get(&proxy, "http://updates.invalid/stable.json").as_deref(),
            Ok("ok")
        );
        let head = served.join().unwrap();
        assert_eq!(head[0], "GET http://updates.invalid/stable.json HTTP/1.1");
        // me:p:@/ss %1
        assert!(
            head.iter().any(
                |line| line.eq_ignore_ascii_case("proxy-authorization: Basic bWU6cDpAL3NzICUx")
            ),
            "{head:?}"
        );
    }

    /// The name goes to the proxy as it is: `.invalid` never resolves here.
    #[test]
    fn a_socks5_proxy_gets_the_name_and_its_login() {
        let (port, served) = listen(|stream| {
            let read = |length: usize| {
                let mut bytes = vec![0; length];
                (&stream).read_exact(&mut bytes).unwrap();
                bytes
            };
            let methods = usize::from(read(2)[1]);
            read(methods);
            (&stream).write_all(&[5, 2]).unwrap();
            let user = usize::from(read(2)[1]);
            let user = String::from_utf8(read(user)).unwrap();
            let password = usize::from(read(1)[0]);
            let password = String::from_utf8(read(password)).unwrap();
            (&stream).write_all(&[1, 0]).unwrap();
            let request = read(5);
            assert_eq!(request[..4], [5, 1, 0, 3], "connect to a name");
            let name = String::from_utf8(read(usize::from(request[4]))).unwrap();
            read(2);
            (&stream)
                .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])
                .unwrap();
            head(&stream);
            (&stream).write_all(ANSWER).unwrap();
            (user, password, name)
        });
        let proxy = AppProxy::through(
            server(ProxyProtocol::Socks5, port, Some("me")),
            Some(Zeroizing::new("p@ss".into())),
        );
        assert_eq!(get(&proxy, "http://updates.invalid/").as_deref(), Ok("ok"));
        assert_eq!(
            served.join().unwrap(),
            ("me".into(), "p@ss".into(), "updates.invalid".into())
        );
    }

    /// A NAS or a model on this computer, with a proxy that answers nothing.
    #[test]
    fn the_local_network_is_reached_directly() {
        let (port, served) = listen(|mut stream| {
            let head = head(&stream);
            stream.write_all(ANSWER).unwrap();
            head
        });
        let proxy = AppProxy::through(server(ProxyProtocol::Http, 1, None), None);
        let url = format!("http://127.0.0.1:{port}/dav");
        assert_eq!(get(&proxy, &url).as_deref(), Ok("ok"));
        assert_eq!(served.join().unwrap()[0], "GET /dav HTTP/1.1");
    }

    #[derive(Default)]
    struct Counting {
        password: InMemoryProxyPassword,
        reads: AtomicUsize,
        broken: bool,
    }

    impl ProxyPasswordStore for Counting {
        fn read(&self) -> anyhow::Result<Option<Zeroizing<String>>> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            anyhow::ensure!(!self.broken, "keychain locked");
            self.password.read()
        }

        fn write(&self, password: Option<&str>) -> anyhow::Result<()> {
            self.password.write(password)
        }
    }

    fn manual(user: Option<&str>) -> NetworkSettings {
        NetworkSettings {
            proxy: ProxyMode::Manual,
            server: Some(server(ProxyProtocol::Http, 8080, user)),
        }
    }

    #[test]
    fn the_keychain_is_read_once_and_only_for_a_login() {
        let store = Arc::new(Counting::default());
        store.write(Some("saved")).unwrap();
        let proxy = AppProxy::new(store.clone(), NetworkSettings::default());
        let client = || {
            proxy
                .blocking(reqwest::blocking::Client::builder())
                .map(drop)
        };
        client().unwrap();
        proxy.set(&manual(None));
        client().unwrap();
        assert_eq!(store.reads.load(Ordering::SeqCst), 0);
        proxy.set(&manual(Some("me")));
        client().unwrap();
        client().unwrap();
        assert_eq!(store.reads.load(Ordering::SeqCst), 1);

        // One typed anew is used at once, and saved when asked.
        let version = proxy.version();
        proxy.use_password(Some(Zeroizing::new("typed".into())));
        assert_ne!(proxy.version(), version);
        assert_eq!(proxy.password().unwrap().unwrap().as_str(), "typed");
        assert_eq!(store.password.read().unwrap().unwrap().as_str(), "saved");
        proxy.save_password().unwrap();
        assert_eq!(store.password.read().unwrap().unwrap().as_str(), "typed");
        proxy.set(&manual(Some("me")));
        assert_eq!(proxy.version(), version + 1, "nothing changed");
    }

    #[test]
    fn a_password_that_cannot_be_read_is_said() {
        let store = Arc::new(Counting {
            broken: true,
            ..Counting::default()
        });
        let proxy = AppProxy::new(store, manual(Some("me")));
        let error = get(&proxy, "http://updates.invalid/").unwrap_err();
        assert!(error.contains("keychain locked"), "{error}");
    }
}
