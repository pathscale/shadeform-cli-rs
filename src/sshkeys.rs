use clap::{ArgMatches, Command};
use serde::{Deserialize, Serialize};

use crate::cli::{get_str, id_arg, opt};
use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::http;
use crate::out;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SshKey {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub public_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SshKeysResponse {
    pub ssh_keys: Vec<SshKey>,
}

#[derive(Debug, Clone, Serialize)]
struct AddSshKeyRequest<'a> {
    name: &'a str,
    public_key: &'a str,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AddSshKeyResponse {
    pub id: String,
}

pub fn build() -> Command {
    Command::new("ssh-keys")
        .about("Manage SSH public keys on the account")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(Command::new("list").about("List SSH keys"))
        .subcommand(Command::new("get").about("Show one SSH key").arg(id_arg()))
        .subcommand(
            Command::new("add")
                .about("Add a public key from a .pub file")
                .arg(opt("name", "name", "NAME", "Key name").required(true))
                .arg(
                    opt(
                        "public_key_file",
                        "public-key-file",
                        "PATH",
                        "Path to the public key file (.pub)",
                    )
                    .required(true),
                ),
        )
        .subcommand(
            Command::new("delete")
                .about("Delete an SSH key")
                .arg(id_arg())
                .arg(crate::cli::flag("yes", "yes", "Confirm deletion")),
        )
        .subcommand(
            Command::new("set-default")
                .about("Make a key the default for new instances")
                .arg(id_arg()),
        )
}

pub fn run(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    match m.subcommand() {
        Some(("list", _)) => list(ctx),
        Some(("get", sm)) => get(ctx, req_id(sm)?),
        Some(("add", sm)) => add(ctx, sm),
        Some(("delete", sm)) => delete(ctx, sm),
        Some(("set-default", sm)) => set_default(ctx, req_id(sm)?),
        _ => Err(Error::Usage("ssh-keys: unknown subcommand".into())),
    }
}

fn req_id(m: &ArgMatches) -> Result<&str> {
    get_str(m, "id").ok_or_else(|| Error::Usage("missing ID".into()))
}

fn list(ctx: &Ctx) -> Result<()> {
    let resp: SshKeysResponse = ctx.get("/sshkeys")?;
    let with_fp = resp.ssh_keys.iter().any(|k| k.fingerprint.is_some());
    if with_fp {
        out::emit(
            ctx,
            &resp,
            &["id", "name", "default", "fingerprint"],
            || {
                resp.ssh_keys
                    .iter()
                    .map(|k| {
                        vec![
                            k.id.clone(),
                            k.name.clone(),
                            k.is_default.to_string(),
                            out::opt(&k.fingerprint),
                        ]
                    })
                    .collect()
            },
        )
    } else {
        out::emit(ctx, &resp, &["id", "name", "default"], || {
            resp.ssh_keys
                .iter()
                .map(|k| vec![k.id.clone(), k.name.clone(), k.is_default.to_string()])
                .collect()
        })
    }
}

fn get(ctx: &Ctx, id: &str) -> Result<()> {
    let key: SshKey = ctx.get(&format!("/sshkeys/{}/info", http::enc(id)))?;
    out::emit(ctx, &key, &["field", "value"], || {
        let mut rows = vec![
            vec!["id".to_string(), key.id.clone()],
            vec!["name".to_string(), key.name.clone()],
            vec!["is_default".to_string(), key.is_default.to_string()],
        ];
        if let Some(fp) = &key.fingerprint {
            rows.push(vec!["fingerprint".to_string(), fp.clone()]);
        }
        rows.push(vec!["public_key".to_string(), key.public_key.clone()]);
        rows
    })
}

fn add(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let name = get_str(m, "name").ok_or_else(|| Error::Usage("missing --name".into()))?;
    let path = get_str(m, "public_key_file")
        .ok_or_else(|| Error::Usage("missing --public-key-file".into()))?;
    let raw = std::fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("cannot read public key file {path}: {e}")))?;
    let public_key = raw.trim();
    let ok_prefix = ["ssh-", "ecdsa-", "sk-ssh-", "sk-ecdsa-"]
        .iter()
        .any(|p| public_key.starts_with(p));
    if !ok_prefix {
        return Err(Error::Usage(
            "file does not look like an SSH public key (expected ssh-... or ecdsa-...); \
             pass the .pub file, never the private key"
                .into(),
        ));
    }
    let resp: AddSshKeyResponse =
        ctx.post("/sshkeys/add", &AddSshKeyRequest { name, public_key })?;
    out::emit(ctx, &resp, &["id"], || vec![vec![resp.id.clone()]])
}

fn delete(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let id = req_id(m)?;
    if !m.get_flag("yes") {
        let msg = if out::stdin_is_tty() {
            "refusing to delete without confirmation; pass --yes"
        } else {
            "non-interactive delete requires --yes"
        };
        return Err(Error::Usage(msg.into()));
    }
    ctx.post_raw(
        &format!("/sshkeys/{}/delete", http::enc(id)),
        &serde_json::json!({}),
    )?;
    out::ok(ctx, "deleted", id)
}

fn set_default(ctx: &Ctx, id: &str) -> Result<()> {
    ctx.post_raw(
        &format!("/sshkeys/{}/setdefault", http::enc(id)),
        &serde_json::json!({}),
    )?;
    out::ok(ctx, "set-default", id)
}
