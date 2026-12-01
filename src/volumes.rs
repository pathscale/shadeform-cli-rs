use clap::{value_parser, ArgMatches, Command};
use serde::{Deserialize, Serialize};

use crate::cli::{flag, get_str, id_arg, opt};
use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::http;
use crate::out;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Volume {
    cloud: String,
    cloud_assigned_id: String,
    /// Cost incurred so far, decimal dollar string.
    cost_estimate: String,
    fixed_size: bool,
    id: String,
    mounted_by: Vec<String>,
    name: String,
    region: String,
    size_in_gb: i64,
    supports_multi_mount: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct VolumesResponse {
    volumes: Vec<Volume>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct VolumeType {
    cloud: String,
    display_name: String,
    fixed_size: bool,
    /// Decimal dollar string.
    price_per_gb_per_hour: String,
    region: String,
    supports_multiple_mounts: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct VolumeTypesResponse {
    volume_types: Vec<VolumeType>,
}

#[derive(Debug, Clone, Serialize)]
struct CreateVolumeRequest {
    cloud: String,
    name: String,
    region: String,
    size_in_gb: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct CreateVolumeResponse {
    id: String,
}

pub fn build() -> Command {
    Command::new("volumes")
        .about("Create, list, and delete storage volumes")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(Command::new("list").about("List volumes"))
        .subcommand(
            Command::new("types").about("List volume types (clouds and regions) and prices"),
        )
        .subcommand(
            Command::new("create")
                .about("Create a volume")
                .arg(
                    opt(
                        "cloud",
                        "cloud",
                        "CLOUD",
                        "Cloud provider, from `volumes types`",
                    )
                    .required(true),
                )
                .arg(
                    opt("region", "region", "REGION", "Region, from `volumes types`")
                        .required(true),
                )
                .arg(
                    opt("size_gb", "size-gb", "N", "Size in GB")
                        .required(true)
                        .value_parser(value_parser!(i64).range(1..)),
                )
                .arg(opt("name", "name", "NAME", "Volume name").required(true)),
        )
        .subcommand(Command::new("get").about("Show one volume").arg(id_arg()))
        .subcommand(
            Command::new("delete")
                .about("Delete a volume")
                .arg(id_arg())
                .arg(flag("yes", "yes", "Confirm deletion")),
        )
}

pub fn run(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    match m.subcommand() {
        Some(("list", _)) => list(ctx),
        Some(("types", _)) => types(ctx),
        Some(("create", sm)) => create(ctx, sm),
        Some(("get", sm)) => get(ctx, sm),
        Some(("delete", sm)) => delete(ctx, sm),
        _ => Err(Error::Usage("volumes: unknown subcommand".into())),
    }
}

fn dash(s: &str) -> String {
    if s.is_empty() {
        "-".into()
    } else {
        s.to_string()
    }
}

fn mounted(v: &Volume) -> String {
    if v.mounted_by.is_empty() {
        "-".into()
    } else {
        v.mounted_by.join(",")
    }
}

fn list(ctx: &Ctx) -> Result<()> {
    let resp: VolumesResponse = ctx.get("/volumes")?;
    out::emit(
        ctx,
        &resp,
        &[
            "id",
            "name",
            "cloud",
            "region",
            "size_in_gb",
            "mounted_by",
            "cost",
        ],
        || {
            resp.volumes
                .iter()
                .map(|v| {
                    vec![
                        v.id.clone(),
                        v.name.clone(),
                        v.cloud.clone(),
                        v.region.clone(),
                        v.size_in_gb.to_string(),
                        mounted(v),
                        dash(&v.cost_estimate),
                    ]
                })
                .collect()
        },
    )
}

fn types(ctx: &Ctx) -> Result<()> {
    let resp: VolumeTypesResponse = ctx.get("/volumes/types")?;
    out::emit(
        ctx,
        &resp,
        &["cloud", "region", "supports_multi_mount", "$/GB/hr"],
        || {
            resp.volume_types
                .iter()
                .map(|t| {
                    vec![
                        t.cloud.clone(),
                        t.region.clone(),
                        t.supports_multiple_mounts.to_string(),
                        dash(&t.price_per_gb_per_hour),
                    ]
                })
                .collect()
        },
    )
}

fn create(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let need = |id: &str| {
        get_str(m, id)
            .map(str::to_string)
            .ok_or_else(|| Error::Usage(format!("missing --{}", id.replace('_', "-"))))
    };
    let size_in_gb = *m
        .get_one::<i64>("size_gb")
        .ok_or_else(|| Error::Usage("missing --size-gb".into()))?;
    let req = CreateVolumeRequest {
        cloud: need("cloud")?,
        name: need("name")?,
        region: need("region")?,
        size_in_gb,
    };
    let resp: CreateVolumeResponse = ctx.post("/volumes/create", &req)?;
    out::emit(ctx, &resp, &["id"], || vec![vec![resp.id.clone()]])
}

fn get(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let id = get_str(m, "id").ok_or_else(|| Error::Usage("missing ID".into()))?;
    let v: Volume = ctx.get(&format!("/volumes/{}/info", http::enc(id)))?;
    out::emit(ctx, &v, &["field", "value"], || {
        let row = |k: &str, val: String| vec![k.to_string(), val];
        vec![
            row("id", v.id.clone()),
            row("name", v.name.clone()),
            row("cloud", v.cloud.clone()),
            row("cloud_assigned_id", dash(&v.cloud_assigned_id)),
            row("region", v.region.clone()),
            row("size_in_gb", v.size_in_gb.to_string()),
            row("fixed_size", v.fixed_size.to_string()),
            row("supports_multi_mount", v.supports_multi_mount.to_string()),
            row("mounted_by", mounted(&v)),
            row("cost_estimate", dash(&v.cost_estimate)),
        ]
    })
}

fn delete(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let id = get_str(m, "id").ok_or_else(|| Error::Usage("missing ID".into()))?;
    if !m.get_flag("yes") {
        let why = if out::stdin_is_tty() {
            "refusing to delete without confirmation"
        } else {
            "stdin is not a tty"
        };
        return Err(Error::Usage(format!(
            "{why}: pass --yes to delete volume {id}"
        )));
    }
    ctx.post_raw(
        &format!("/volumes/{}/delete", http::enc(id)),
        &serde_json::json!({}),
    )?;
    out::ok(ctx, "deleted", id)
}
