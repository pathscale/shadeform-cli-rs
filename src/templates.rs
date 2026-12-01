use std::io::Read;

use clap::{ArgMatches, Command};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::cli::{flag, get_str, id_arg, opt};
use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::http;
use crate::out;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Template {
    id: Option<Value>,
    name: Option<String>,
    description: Option<String>,
    author: Option<String>,
    featured: Option<bool>,
    is_account_owner: Option<bool>,
    public: Option<bool>,
    tags: Option<Vec<String>>,
    metadata: Option<Vec<String>>,
    alert: Option<Value>,
    auto_delete: Option<Value>,
    envs: Option<Value>,
    launch_configuration: Option<Value>,
    logo: Option<String>,
    networking: Option<Value>,
    volume_mount: Option<Value>,
    /// Any field the API adds later is passed through untouched.
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct TemplatesResponse {
    templates: Vec<Template>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct SaveTemplateResponse {
    id: Option<Value>,
}

pub fn build() -> Command {
    Command::new("templates")
        .about("Manage launch templates")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(Command::new("list").about("List your templates and public templates"))
        .subcommand(Command::new("featured").about("List featured templates"))
        .subcommand(Command::new("get").about("Show one template").arg(id_arg()))
        .subcommand(
            Command::new("save")
                .about("Create a template from a JSON body")
                .arg(from_json_arg()),
        )
        .subcommand(
            Command::new("update")
                .about("Replace a template with a JSON body")
                .arg(id_arg())
                .arg(from_json_arg()),
        )
        .subcommand(
            Command::new("delete")
                .about("Delete a template")
                .arg(id_arg())
                .arg(flag("yes", "yes", "Confirm deletion")),
        )
}

fn from_json_arg() -> clap::Arg {
    opt(
        "from_json",
        "from-json",
        "FILE|-",
        "Template JSON body from a file, or '-' for stdin",
    )
    .required(true)
}

pub fn run(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    match m.subcommand() {
        Some(("list", _)) => list(ctx, "/templates"),
        Some(("featured", _)) => list(ctx, "/templates/featured"),
        Some(("get", sm)) => get(ctx, req_id(sm)?),
        Some(("save", sm)) => save(ctx, req_from_json(sm)?),
        Some(("update", sm)) => update(ctx, req_id(sm)?, req_from_json(sm)?),
        Some(("delete", sm)) => delete(ctx, req_id(sm)?, sm.get_flag("yes")),
        _ => Err(Error::Usage("unknown templates command".into())),
    }
}

fn req_id(m: &ArgMatches) -> Result<&str> {
    get_str(m, "id").ok_or_else(|| Error::Usage("missing template ID".into()))
}

fn req_from_json(m: &ArgMatches) -> Result<&str> {
    get_str(m, "from_json").ok_or_else(|| Error::Usage("--from-json is required".into()))
}

fn id_text(v: &Option<Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => "-".into(),
        Some(other) => other.to_string(),
    }
}

fn truncate(s: &str, max: usize) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if flat.chars().count() <= max {
        flat
    } else {
        let cut: String = flat.chars().take(max.saturating_sub(3)).collect();
        format!("{cut}...")
    }
}

fn list(ctx: &Ctx, path: &str) -> Result<()> {
    let resp: TemplatesResponse = ctx.get(path)?;
    out::emit(ctx, &resp, &["ID", "NAME", "DESCRIPTION"], || {
        resp.templates
            .iter()
            .map(|t| {
                vec![
                    id_text(&t.id),
                    out::opt(&t.name),
                    t.description
                        .as_deref()
                        .map(|d| truncate(d, 50))
                        .unwrap_or_else(|| "-".into()),
                ]
            })
            .collect()
    })
}

fn get(ctx: &Ctx, id: &str) -> Result<()> {
    let t: Template = ctx.get(&format!("/templates/{}/info", http::enc(id)))?;
    out::emit(ctx, &t, &["FIELD", "VALUE"], || {
        let v = serde_json::to_value(&t).unwrap_or(Value::Null);
        let mut rows = Vec::new();
        if let Value::Object(map) = v {
            for (k, val) in map {
                let text = match val {
                    Value::Null => continue,
                    Value::String(s) => truncate(&s, 120),
                    other => truncate(&other.to_string(), 120),
                };
                rows.push(vec![k, text]);
            }
        }
        rows
    })
}

/// Reads and parses the JSON body from a file path, or stdin for `-`.
fn read_body(src: &str) -> Result<Value> {
    let mut buf = Vec::new();
    if src == "-" {
        std::io::stdin()
            .read_to_end(&mut buf)
            .map_err(|e| Error::Io(format!("reading stdin: {e}")))?;
    } else {
        buf = std::fs::read(src).map_err(|e| Error::Io(format!("reading {src}: {e}")))?;
    }
    if buf.iter().all(u8::is_ascii_whitespace) {
        return Err(Error::Usage("--from-json input is empty".into()));
    }
    Ok(serde_json::from_slice(&buf)?)
}

fn save(ctx: &Ctx, src: &str) -> Result<()> {
    let body = read_body(src)?;
    let resp: SaveTemplateResponse = ctx.post("/templates/save", &body)?;
    out::emit(ctx, &resp, &["ID"], || vec![vec![id_text(&resp.id)]])
}

fn update(ctx: &Ctx, id: &str, src: &str) -> Result<()> {
    let body = read_body(src)?;
    ctx.post_raw(&format!("/templates/{}/update", http::enc(id)), &body)?;
    out::ok(ctx, "updated", id)
}

fn delete(ctx: &Ctx, id: &str, yes: bool) -> Result<()> {
    if !yes {
        let hint = if out::stdin_is_tty() {
            "refusing to delete without confirmation: pass --yes"
        } else {
            "stdin is not a terminal: pass --yes to delete"
        };
        return Err(Error::Usage(hint.into()));
    }
    ctx.post_raw(&format!("/templates/{}/delete", http::enc(id)), &json!({}))?;
    out::ok(ctx, "deleted", id)
}
