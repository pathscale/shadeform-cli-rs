//! `auth`: browser sign-in (OAuth device flow) that mints an API key, plus key checks.
//!
//! Secrets (the Auth0 access token and the minted API key) live only in
//! `Zeroizing<String>`, are never logged, never put in errors, and never written
//! to disk. The minted key goes to stdout, and only when stdout is not a terminal.

use std::process::{Command as Proc, Stdio};
use std::time::{Duration, Instant};

use clap::{ArgMatches, Command};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::cli::{flag, get_str, opt};
use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::http::{self, Response};
use crate::out;

const DEFAULT_DOMAIN: &str = "auth.shadeform.ai";
const DEFAULT_AUDIENCE: &str = "https://api.shadeform.ai";
const DEFAULT_CLIENT_ID: &str = "TI0huqTByjfE3iQ5CWqaC4Uqh5X4Vhkz";
const SCOPE: &str = "openid email";
const GRANT_DEVICE: &str = "urn:ietf:params:oauth:grant-type:device_code";
const FORM: &str = "application/x-www-form-urlencoded";
const DEFAULT_INTERVAL: u64 = 5;
const SLOW_DOWN_STEP: u64 = 5;
const DEFAULT_EXPIRES: u64 = 900;
const KEY_PERMISSIONS: [&str; 2] = ["platform_read", "platform_write"];

pub fn build() -> Command {
    Command::new("auth")
        .about("Log in, check the key, and manage API keys")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(Command::new("whoami").about("Check that the configured API key works"))
        .subcommand(
            Command::new("login")
                .about("Sign in through the browser and print a new API key to stdout (pipe it)")
                .arg(opt(
                    "name",
                    "name",
                    "NAME",
                    "Name for the new API key (default: shadeform-cli-rs (<hostname>))",
                ))
                .arg(flag(
                    "no_browser",
                    "no-browser",
                    "Do not open the browser; only print the URL and code",
                )),
        )
        .subcommand(Command::new("keys").about("List API keys (id, name, created; never secrets)"))
        .subcommand(
            Command::new("logout")
                .about("Revoke an API key by id")
                .arg(opt("key_id", "key-id", "ID", "API key id to revoke").required(true))
                .arg(flag("yes", "yes", "Confirm the deletion")),
        )
}

pub fn run(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    match m.subcommand() {
        Some(("whoami", _)) => whoami(ctx),
        Some(("login", sm)) => login(ctx, sm),
        Some(("keys", _)) => keys(ctx),
        Some(("logout", sm)) => logout(ctx, sm),
        _ => Err(Error::Usage("auth: unknown subcommand".into())),
    }
}

// ---------------------------------------------------------------- whoami

#[derive(Serialize)]
struct Whoami<'a> {
    ok: bool,
    key_env: &'a str,
    api_url: &'a str,
    keys: Option<usize>,
}

fn whoami(ctx: &Ctx) -> Result<()> {
    if !ctx.has_key() {
        return Err(Error::Auth(format!(
            "no API key: set {} (for example via agent-secrets-cli exec)",
            ctx.key_env
        )));
    }
    let keys = match ctx.get_raw("/apikeys") {
        Ok(r) => count_keys(&r.body),
        Err(Error::Http { status: 404, .. }) => {
            ctx.get_raw("/instances")?;
            None
        }
        Err(e) => return Err(e),
    };
    let v = Whoami {
        ok: true,
        key_env: &ctx.key_env,
        api_url: &ctx.base,
        keys,
    };
    out::emit(ctx, &v, &["OK", "KEY_ENV", "API_URL", "KEYS"], || {
        vec![vec![
            "true".into(),
            ctx.key_env.clone(),
            ctx.base.clone(),
            keys.map(|n| n.to_string()).unwrap_or_else(|| "-".into()),
        ]]
    })
}

/// Pulls the array out of either `[...]` or `{"api_keys": [...]}`.
fn key_array(v: serde_json::Value) -> Vec<serde_json::Value> {
    match v {
        serde_json::Value::Array(a) => a,
        serde_json::Value::Object(mut o) => match o.remove("api_keys") {
            Some(serde_json::Value::Array(a)) => a,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn count_keys(body: &[u8]) -> Option<usize> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    match &v {
        serde_json::Value::Array(a) => Some(a.len()),
        serde_json::Value::Object(o) => match o.get("api_keys") {
            Some(serde_json::Value::Array(a)) => Some(a.len()),
            _ => None,
        },
        _ => None,
    }
}

// ------------------------------------------------------------------ keys

/// Deliberately has no field that could carry a secret; unknown fields are dropped.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Key {
    id: Option<String>,
    name: Option<String>,
    created_at: Option<String>,
    permissions: Vec<String>,
}

#[derive(Serialize)]
struct KeyList {
    api_keys: Vec<Key>,
}

fn keys(ctx: &Ctx) -> Result<()> {
    let resp = ctx.get_raw("/apikeys")?;
    let v: serde_json::Value = resp.json()?;
    let list = KeyList {
        api_keys: key_array(v)
            .into_iter()
            .filter_map(|e| serde_json::from_value::<Key>(e).ok())
            .collect(),
    };
    out::emit(
        ctx,
        &list,
        &["ID", "NAME", "CREATED", "PERMISSIONS"],
        || {
            list.api_keys
                .iter()
                .map(|k| {
                    vec![
                        out::opt(&k.id),
                        out::opt(&k.name),
                        out::opt(&k.created_at),
                        k.permissions.join(","),
                    ]
                })
                .collect()
        },
    )
}

// ---------------------------------------------------------------- logout

fn logout(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let id = get_str(m, "key_id").unwrap_or("").trim();
    if id.is_empty() {
        return Err(Error::Usage("--key-id must not be empty".into()));
    }
    if !m.get_flag("yes") {
        return Err(Error::Usage(if out::stdin_is_tty() {
            "revoking an API key is destructive; pass --yes to confirm".into()
        } else {
            "refusing to revoke an API key without --yes (stdin is not a tty)".into()
        }));
    }
    ctx.post_raw(
        &format!("/apikeys/{}/delete", http::enc(id)),
        &serde_json::json!({}),
    )?;
    out::ok(ctx, "revoked", id)
}

// ----------------------------------------------------------------- login

struct AuthCfg {
    base: String,
    client_id: String,
    audience: String,
}

impl AuthCfg {
    fn from_env() -> Self {
        let env = |k: &str| {
            std::env::var(k)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let base = match env("SHADEFORM_AUTH0_DOMAIN") {
            Some(d) if d.contains("://") => d.trim_end_matches('/').to_string(),
            Some(d) => format!("https://{}", d.trim_end_matches('/')),
            None => format!("https://{DEFAULT_DOMAIN}"),
        };
        Self {
            base,
            client_id: env("SHADEFORM_AUTH0_CLIENT_ID").unwrap_or_else(|| DEFAULT_CLIENT_ID.into()),
            audience: env("SHADEFORM_AUTH0_AUDIENCE").unwrap_or_else(|| DEFAULT_AUDIENCE.into()),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DeviceCode {
    device_code: Option<String>,
    user_code: Option<String>,
    verification_uri: Option<String>,
    verification_uri_complete: Option<String>,
    expires_in: Option<u64>,
    interval: Option<u64>,
}

// No Debug: holds a secret.
#[derive(Deserialize, Default)]
#[serde(default)]
struct TokenResp {
    access_token: Option<String>,
}

// No Debug: holds a secret.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Created {
    id: Option<String>,
    name: Option<String>,
    api_key: Option<String>,
}

fn login(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    if out::stdout_is_tty() {
        return Err(Error::Usage(
            "refusing to print a secret to a terminal; pipe stdout into your secret store".into(),
        ));
    }
    let cfg = AuthCfg::from_env();
    // The Auth0 token is sent to these hosts, so insist on TLS.
    if !secure_url(&cfg.base) {
        return Err(Error::Usage(
            "the Auth0 domain must be an https URL (http only for localhost)".into(),
        ));
    }
    if !secure_url(&ctx.base) {
        return Err(Error::Usage(
            "the API URL must be an https URL (http only for localhost) to mint a key".into(),
        ));
    }
    let name = match get_str(m, "name").map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => n.to_string(),
        None => format!("shadeform-cli-rs ({})", hostname()),
    };

    let dc = request_device_code(ctx, &cfg)?;
    let device_code = dc
        .device_code
        .clone()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Auth("sign-in response had no device code".into()))?;
    let user_code = dc
        .user_code
        .clone()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Auth("sign-in response had no user code".into()))?;
    let url = dc
        .verification_uri_complete
        .clone()
        .or_else(|| dc.verification_uri.clone())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Auth("sign-in response had no verification URL".into()))?;

    out::info(&format!("Confirm this code in your browser: {user_code}"));
    if m.get_flag("no_browser") {
        out::info(&format!("Open {url}"));
    } else {
        open_browser(&url);
        out::info(&format!("If the browser did not open, visit {url}"));
    }
    out::info("Waiting for sign-in...");

    let token = poll_token(ctx, &cfg, &dc, &device_code)?;
    let (id, key_name, key) = mint_key(ctx, &token, &name)?;
    drop(token);

    out::info(&format!(
        "Created API key {} ({}). Printing the key on stdout.",
        id.as_deref().unwrap_or("-"),
        key_name.as_deref().unwrap_or(&name)
    ));
    out::line(key.as_str());
    Ok(())
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", http::enc(k), http::enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn request_device_code(ctx: &Ctx, cfg: &AuthCfg) -> Result<DeviceCode> {
    let body = form_body(&[
        ("client_id", &cfg.client_id),
        ("audience", &cfg.audience),
        ("scope", SCOPE),
    ]);
    let resp = ctx.client.send(
        "POST",
        &format!("{}/oauth/device/code", cfg.base),
        &[],
        Some((FORM, body.as_bytes())),
    )?;
    if !(200..=299).contains(&resp.status) {
        return Err(failure("requesting a sign-in code", &resp));
    }
    serde_json::from_slice(&resp.body)
        .map_err(|_| Error::Auth("requesting a sign-in code: unreadable response".into()))
}

fn poll_token(
    ctx: &Ctx,
    cfg: &AuthCfg,
    dc: &DeviceCode,
    device_code: &str,
) -> Result<Zeroizing<String>> {
    let mut interval = dc.interval.filter(|n| *n > 0).unwrap_or(DEFAULT_INTERVAL);
    let ttl = dc.expires_in.filter(|n| *n > 0).unwrap_or(DEFAULT_EXPIRES);
    let started = Instant::now();
    let body = Zeroizing::new(form_body(&[
        ("grant_type", GRANT_DEVICE),
        ("device_code", device_code),
        ("client_id", &cfg.client_id),
    ]));
    let url = format!("{}/oauth/token", cfg.base);
    loop {
        nagoya::block_on(nagoya::sleep(Duration::from_secs(interval)));
        if started.elapsed().as_secs() > ttl {
            return Err(expired());
        }
        let mut resp = ctx
            .client
            .send("POST", &url, &[], Some((FORM, body.as_bytes())))?;
        if (200..=299).contains(&resp.status) {
            let parsed: std::result::Result<TokenResp, _> = serde_json::from_slice(&resp.body);
            resp.body.zeroize();
            let tok = parsed
                .ok()
                .and_then(|t| t.access_token)
                .filter(|t| !t.is_empty())
                .ok_or_else(|| {
                    Error::Auth("sign-in completed but no access token was returned".into())
                })?;
            return Ok(Zeroizing::new(tok));
        }
        match oauth_code(&resp.body).as_deref() {
            Some("authorization_pending") => continue,
            Some("slow_down") => interval += SLOW_DOWN_STEP,
            Some("expired_token") => return Err(expired()),
            Some("access_denied") => return Err(Error::Auth("sign-in was declined".into())),
            _ => return Err(failure("waiting for sign-in", &resp)),
        }
    }
}

fn expired() -> Error {
    Error::Auth("the sign-in code expired before it was confirmed".into())
}

fn mint_key(
    ctx: &Ctx,
    token: &Zeroizing<String>,
    name: &str,
) -> Result<(Option<String>, Option<String>, Zeroizing<String>)> {
    let bearer = Zeroizing::new(format!("Bearer {}", token.as_str()));
    let body = serde_json::to_vec(&serde_json::json!({
        "name": name,
        "permissions": KEY_PERMISSIONS,
    }))?;
    let mut resp = ctx.client.send(
        "POST",
        &format!("{}/apikeys", ctx.base),
        &[("Authorization", bearer.as_str())],
        Some(("application/json", &body)),
    )?;
    if !(200..=299).contains(&resp.status) {
        return Err(failure("creating the API key", &resp));
    }
    let parsed: std::result::Result<Created, _> = serde_json::from_slice(&resp.body);
    resp.body.zeroize();
    let created =
        parsed.map_err(|_| Error::Auth("creating the API key: unreadable response".into()))?;
    let key = created
        .api_key
        .filter(|k| !k.is_empty())
        .map(Zeroizing::new)
        .ok_or_else(|| Error::Auth("creating the API key: the response contained no key".into()))?;
    Ok((created.id, created.name, key))
}

// --------------------------------------------------------------- helpers

/// Auth error carrying only the status and the server's message.
fn failure(what: &str, resp: &Response) -> Error {
    let msg = server_message(&resp.body);
    if msg.is_empty() {
        Error::Auth(format!("{what}: HTTP {}", resp.status))
    } else {
        Error::Auth(format!("{what}: HTTP {}: {msg}", resp.status))
    }
}

fn oauth_code(body: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    v.get("error")?.as_str().map(str::to_string)
}

/// The server's error text: `error_description`, else `error`, else RFC 7807
/// `detail`/`title`, else short plain text. Control characters are dropped.
fn server_message(body: &[u8]) -> String {
    let raw = match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(v) => ["error_description", "error", "detail", "title"]
            .iter()
            .find_map(|k| v.get(*k).and_then(|x| x.as_str()).map(str::to_string))
            .unwrap_or_default(),
        Err(_) => String::from_utf8_lossy(body).into_owned(),
    };
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

fn secure_url(u: &str) -> bool {
    if u.starts_with("https://") {
        return true;
    }
    match u.strip_prefix("http://") {
        Some(rest) => {
            let host = rest.split(['/', ':', '?', '#']).next().unwrap_or("");
            matches!(host, "localhost" | "127.0.0.1" | "[::1]")
        }
        None => false,
    }
}

fn hostname() -> String {
    let clean = |s: String| {
        let t = s.trim().to_string();
        (!t.is_empty()).then_some(t)
    };
    std::env::var("HOSTNAME")
        .ok()
        .and_then(clean)
        .or_else(|| {
            Proc::new("hostname")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .and_then(clean)
        })
        .unwrap_or_else(|| "unknown".into())
}

/// Best effort: failure is ignored, the URL is already on stderr.
#[allow(clippy::zombie_processes)]
fn open_browser(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = Proc::new(opener)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
