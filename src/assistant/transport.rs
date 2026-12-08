//! How the assistant's requests go out: reqwest through the proxy of 应用 ›
//! 网络, kept between requests and made anew once that changes.

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use shellrs_assistant::{HttpRequest, HttpResponse, ReqwestTransport, Transport, TransportError};

use crate::network::AppProxy;

pub(super) struct ProxiedTransport(Arc<Inner>);

struct Inner {
    user_agent: String,
    proxy: AppProxy,
    /// The transport in use, and the proxy's version it was made with.
    made: Mutex<Option<(u64, Arc<ReqwestTransport>)>>,
}

impl ProxiedTransport {
    pub fn new(user_agent: String, proxy: AppProxy) -> Self {
        Self(Arc::new(Inner {
            user_agent,
            proxy,
            made: Mutex::new(None),
        }))
    }

    fn send(
        &self,
        send: impl FnOnce(&ReqwestTransport) -> BoxFuture<'static, Result<HttpResponse, TransportError>>
        + Send
        + 'static,
    ) -> BoxFuture<'static, Result<HttpResponse, TransportError>> {
        let inner = self.0.clone();
        Box::pin(async move {
            // The proxy's password may have to come from the keychain,
            // which blocks.
            let transport = tokio::task::spawn_blocking(move || inner.transport())
                .await
                .map_err(|error| TransportError::Network(error.to_string()))?
                .map_err(TransportError::Network)?;
            send(&transport).await
        })
    }
}

impl Inner {
    fn transport(&self) -> Result<Arc<ReqwestTransport>, String> {
        // Asked for before the proxy is: changed in between, the transport
        // is made again next time.
        let version = self.proxy.version();
        let made = |inner: &Self| {
            inner
                .made
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
                .filter(|(made_with, _)| *made_with == version)
        };
        if let Some((_, transport)) = made(self) {
            return Ok(transport);
        }
        let client = self.proxy.asynchronous(reqwest::Client::builder())?;
        let transport = Arc::new(ReqwestTransport::with_client(&self.user_agent, client)?);
        *self.made.lock().unwrap_or_else(|error| error.into_inner()) =
            Some((version, transport.clone()));
        Ok(transport)
    }
}

impl Transport for ProxiedTransport {
    fn post(
        &self,
        request: HttpRequest,
    ) -> BoxFuture<'static, Result<HttpResponse, TransportError>> {
        self.send(move |transport| transport.post(request))
    }

    fn get(
        &self,
        request: HttpRequest,
    ) -> BoxFuture<'static, Result<HttpResponse, TransportError>> {
        self.send(move |transport| transport.get(request))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::ProxiedTransport;
    use crate::network::{AppProxy, NetworkSettings, ProxyMode};

    #[test]
    fn the_transport_is_kept_until_the_proxy_changes() {
        let proxy = AppProxy::off();
        let transport = ProxiedTransport::new("ShellRS/test".into(), proxy.clone());
        let first = transport.0.transport().unwrap();
        assert!(Arc::ptr_eq(&first, &transport.0.transport().unwrap()));
        proxy.set(&NetworkSettings {
            proxy: ProxyMode::System,
            server: None,
        });
        assert!(!Arc::ptr_eq(&first, &transport.0.transport().unwrap()));
    }
}
