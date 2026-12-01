//! Blocking HTTPS client over the nagoya reactor and nago-http. No threads, no tokio.

use std::sync::Arc;
use std::time::Duration;

use crate::error::{Error, Result};

const TIMEOUT_SECS: u64 = 30;
const USER_AGENT: &str = concat!("shadeform-cli-rs/", env!("CARGO_PKG_VERSION"));

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        Ok(serde_json::from_slice(&self.body)?)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub struct Client {
    client: nago_http::Client,
    // Kept alive for the life of the client; nago-http drives IO on it.
    _reactor: nagoya::reactor::Reactor,
}

impl Client {
    pub fn new() -> Result<Arc<Self>> {
        if nago_rustls::rustls::crypto::CryptoProvider::get_default().is_none() {
            let _ = ps_rustcrypto::provider_with_rsa_pss().install_default();
        }
        let tls = nago_rustls::default_client_config();
        let client = nago_http::Client::with_tls_config(tls)
            .map_err(|e| Error::Net(e.to_string()))?
            .with_timeout(Duration::from_secs(TIMEOUT_SECS));
        let reactor = nagoya::reactor::Reactor::start()
            .map_err(|e| Error::Net(format!("reactor start failed: {e:?}")))?;
        Ok(Arc::new(Self {
            client,
            _reactor: reactor,
        }))
    }

    /// Sends a request and returns the raw response for any status.
    pub fn send(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<(&str, &[u8])>,
    ) -> Result<Response> {
        let mut all: Vec<(&str, &str)> = Vec::with_capacity(headers.len() + 2);
        all.extend_from_slice(headers);
        all.push(("User-Agent", USER_AGENT));
        all.push(("Accept", "application/json"));
        let resp = nagoya::block_on(self.client.send(method, url, &all, body))
            .map_err(|e| Error::Net(e.to_string()))?;
        Ok(Response {
            status: resp.status,
            body: resp.body,
        })
    }
}

/// Maps non-2xx statuses to `Error`, leaving 2xx untouched.
pub fn check(resp: Response) -> Result<Response> {
    match resp.status {
        200..=299 => Ok(resp),
        401 | 403 => Err(Error::Http {
            status: resp.status,
            body: resp.text(),
        }),
        404 => Err(Error::Http {
            status: 404,
            body: resp.text(),
        }),
        s => Err(Error::Http {
            status: s,
            body: resp.text(),
        }),
    }
}

/// Percent-encodes one query or form component.
pub fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
