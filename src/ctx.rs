use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::Serialize;
use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::http::{self, Client, Response};

pub const DEFAULT_API_URL: &str = "https://api.shadeform.ai/v1";
pub const DEFAULT_KEY_ENV: &str = "SHADEFORM_API_KEY";

/// Shared per-invocation context. The key never leaves this struct except as a header.
pub struct Ctx {
    pub client: Arc<Client>,
    pub base: String,
    pub human: bool,
    pub key_env: String,
    key: Option<Zeroizing<String>>,
}

impl std::fmt::Debug for Ctx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ctx")
            .field("base", &self.base)
            .field("key_env", &self.key_env)
            .field("key_set", &self.key.is_some())
            .finish()
    }
}

impl Ctx {
    pub fn new(client: Arc<Client>, base: String, human: bool, key_env: String) -> Self {
        let key = std::env::var(&key_env)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(Zeroizing::new);
        Self {
            client,
            base: base.trim_end_matches('/').to_string(),
            human,
            key_env,
            key,
        }
    }

    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }

    fn key(&self) -> Result<&str> {
        self.key.as_deref().map(String::as_str).ok_or_else(|| {
            Error::Auth(format!(
                "no API key: set {} (for example via agent-secrets-cli exec)",
                self.key_env
            ))
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    /// GET `path` (relative to the base, starting with '/'), checked, raw.
    pub fn get_raw(&self, path: &str) -> Result<Response> {
        let key = self.key()?;
        http::check(
            self.client
                .send("GET", &self.url(path), &[("X-API-KEY", key)], None)?,
        )
    }

    pub fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.get_raw(path)?.json()
    }

    /// POST a JSON body, checked, raw. Empty-bodied POSTs pass `&serde_json::json!({})`.
    pub fn post_raw<B: Serialize + ?Sized>(&self, path: &str, body: &B) -> Result<Response> {
        self.send_json("POST", path, body)
    }

    /// PUT a JSON body, checked, raw (templates update).
    pub fn put_raw<B: Serialize + ?Sized>(&self, path: &str, body: &B) -> Result<Response> {
        self.send_json("PUT", path, body)
    }

    fn send_json<B: Serialize + ?Sized>(
        &self,
        method: &str,
        path: &str,
        body: &B,
    ) -> Result<Response> {
        let key = self.key()?;
        let bytes = serde_json::to_vec(body)?;
        http::check(self.client.send(
            method,
            &self.url(path),
            &[("X-API-KEY", key)],
            Some(("application/json", &bytes)),
        )?)
    }

    pub fn post<B: Serialize + ?Sized, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        self.post_raw(path, body)?.json()
    }
}
