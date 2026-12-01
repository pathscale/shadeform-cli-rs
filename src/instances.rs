use std::io::Read;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clap::{ArgMatches, Command};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::cli::{flag, get_many, get_str, id_arg, multi, opt};
use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::http;
use crate::out;

/// Hardware block shared by instances and instance types.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hardware {
    pub gpu_type: Option<String>,
    pub num_gpus: Option<i64>,
    pub vram_per_gpu_in_gb: Option<i64>,
    pub memory_in_gb: Option<i64>,
    pub storage_in_gb: Option<i64>,
    pub vcpus: Option<i64>,
    pub os: Option<String>,
}

/// The /instances/{id}/info model (also the element type of GET /instances).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InstanceInfo {
    pub id: Option<String>,
    pub name: Option<String>,
    pub status: Option<String>,
    pub status_details: Option<String>,
    pub cloud: Option<String>,
    pub region: Option<String>,
    pub shade_instance_type: Option<String>,
    pub cloud_instance_type: Option<String>,
    pub cloud_assigned_id: Option<String>,
    pub ip: Option<String>,
    pub ssh_user: Option<String>,
    pub ssh_port: Option<u16>,
    pub ssh_key_id: Option<String>,
    /// Cents per hour.
    pub hourly_price: Option<i64>,
    pub created_at: Option<String>,
    pub configuration: Option<Hardware>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Availability {
    available: Option<bool>,
    region: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct InstanceType {
    cloud: Option<String>,
    shade_instance_type: Option<String>,
    gpu_type: Option<String>,
    num_gpus: Option<i64>,
    hourly_price: Option<i64>,
    configuration: Option<Hardware>,
    availability: Option<Vec<Availability>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EnvVar {
    name: String,
    value: String,
}

#[derive(Debug, Clone, Serialize)]
struct CreateBody {
    cloud: String,
    region: String,
    shade_instance_type: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    os: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ssh_key_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    template_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    volume_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    envs: Vec<EnvVar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    launch_configuration: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_delete: Option<Value>,
}

pub fn build() -> Command {
    Command::new("instances")
        .about("Launch, list, update, and delete GPU instances")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(Command::new("list").about("List instances").arg(opt(
            "status",
            "status",
            "STATUS",
            "Only instances with this status",
        )))
        .subcommand(
            Command::new("types")
                .about("List instance types and where they are available")
                .arg(opt("gpu_type", "gpu-type", "TYPE", "GPU model, e.g. H100"))
                .arg(opt("cloud", "cloud", "CLOUD", "Cloud provider"))
                .arg(opt("region", "region", "REGION", "Region"))
                .arg(opt("num_gpus", "num-gpus", "N", "Number of GPUs"))
                .arg(flag(
                    "available",
                    "available",
                    "Only types available right now",
                ))
                .arg(opt("sort", "sort", "KEY", "Sort order, e.g. price")),
        )
        .subcommand(
            Command::new("create")
                .about("Launch an instance")
                .arg(opt("cloud", "cloud", "CLOUD", "Cloud provider"))
                .arg(opt("region", "region", "REGION", "Region"))
                .arg(opt(
                    "shade_instance_type",
                    "shade-instance-type",
                    "TYPE",
                    "Shadeform instance type",
                ))
                .arg(opt("name", "name", "NAME", "Instance name"))
                .arg(opt("os", "os", "OS", "Operating system image"))
                .arg(opt(
                    "ssh_key_id",
                    "ssh-key-id",
                    "ID",
                    "SSH key id to install",
                ))
                .arg(multi(
                    "volume",
                    "volume",
                    "ID",
                    "Volume id to attach (repeatable)",
                ))
                .arg(opt("template_id", "template-id", "ID", "Template id"))
                .arg(multi(
                    "env",
                    "env",
                    "K=V",
                    "Environment variable (repeatable)",
                ))
                .arg(opt(
                    "script_file",
                    "script-file",
                    "PATH",
                    "Startup script file, sent base64 encoded",
                ))
                .arg(opt(
                    "docker_image",
                    "docker-image",
                    "IMG",
                    "Docker image to run",
                ))
                .arg(opt(
                    "auto_delete_after",
                    "auto-delete-after",
                    "SECS",
                    "Delete the instance after this many seconds",
                ))
                .arg(opt(
                    "from_json",
                    "from-json",
                    "FILE",
                    "Full request body from FILE, or - for stdin (excludes other flags)",
                )),
        )
        .subcommand(Command::new("get").about("Show one instance").arg(id_arg()))
        .subcommand(
            Command::new("update")
                .about("Rename an instance or set auto-delete")
                .arg(id_arg())
                .arg(opt("name", "name", "NAME", "New name"))
                .arg(opt(
                    "auto_delete_after",
                    "auto-delete-after",
                    "SECS",
                    "Delete the instance after this many seconds",
                )),
        )
        .subcommand(
            Command::new("restart")
                .about("Restart an instance")
                .arg(id_arg()),
        )
        .subcommand(
            Command::new("delete")
                .about("Delete an instance")
                .arg(id_arg())
                .arg(flag("yes", "yes", "Confirm deletion")),
        )
        .subcommand(
            Command::new("wait")
                .about("Wait until an instance reaches a status")
                .arg(id_arg())
                .arg(opt("status", "status", "STATUS", "Target status").default_value("active"))
                .arg(
                    opt(
                        "timeout",
                        "timeout",
                        "SECS",
                        "Give up after this many seconds",
                    )
                    .default_value("900"),
                ),
        )
}

pub fn run(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    match m.subcommand() {
        Some(("list", sm)) => list(ctx, sm),
        Some(("types", sm)) => types(ctx, sm),
        Some(("create", sm)) => create(ctx, sm),
        Some(("get", sm)) => get(ctx, sm),
        Some(("update", sm)) => update(ctx, sm),
        Some(("restart", sm)) => simple_post(ctx, sm, "restart", "restarted"),
        Some(("delete", sm)) => delete(ctx, sm),
        Some(("wait", sm)) => wait(ctx, sm),
        _ => Err(Error::Usage("unknown instances subcommand".into())),
    }
}

/// Fetches one instance via /instances/{id}/info.
pub fn get_instance(ctx: &Ctx, id: &str) -> Result<InstanceInfo> {
    let v = fetch_info(ctx, id)?;
    Ok(serde_json::from_value(v)?)
}

fn fetch_info(ctx: &Ctx, id: &str) -> Result<Value> {
    ctx.get(&format!("/instances/{}/info", http::enc(id)))
}

fn id_of(m: &ArgMatches) -> Result<&str> {
    get_str(m, "id").ok_or_else(|| Error::Usage("missing instance id".into()))
}

fn dollars(cents: Option<i64>) -> String {
    match cents {
        Some(c) => format!("{:.2}", c as f64 / 100.0),
        None => "-".into(),
    }
}

fn scalar(v: &Value) -> String {
    match v {
        Value::Null => "-".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Top-level key/value rows for a single-object human view.
fn kv_rows(v: &Value) -> Vec<Vec<String>> {
    match v {
        Value::Object(o) => o
            .iter()
            .map(|(k, val)| vec![k.clone(), scalar(val)])
            .collect(),
        other => vec![vec!["value".into(), scalar(other)]],
    }
}

fn emit_object(ctx: &Ctx, v: &Value) -> Result<()> {
    out::emit(ctx, v, &["field", "value"], || kv_rows(v))
}

fn list(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let mut v: Value = ctx.get("/instances")?;
    if let Some(want) = get_str(m, "status") {
        if let Some(arr) = v.get_mut("instances").and_then(Value::as_array_mut) {
            arr.retain(|i| {
                i.get("status")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.eq_ignore_ascii_case(want))
            });
        }
    }
    out::emit(
        ctx,
        &v,
        &[
            "id", "name", "status", "cloud", "region", "type", "gpu", "ip", "$/hr",
        ],
        || {
            let items: Vec<InstanceInfo> = v
                .get("instances")
                .cloned()
                .and_then(|a| serde_json::from_value(a).ok())
                .unwrap_or_default();
            items
                .iter()
                .map(|i| {
                    let gpu = i
                        .configuration
                        .as_ref()
                        .map(|c| match (c.num_gpus, &c.gpu_type) {
                            (Some(n), Some(t)) => format!("{n}x {t}"),
                            (None, Some(t)) => t.clone(),
                            _ => "-".into(),
                        })
                        .unwrap_or_else(|| "-".into());
                    vec![
                        out::opt(&i.id),
                        out::opt(&i.name),
                        out::opt(&i.status),
                        out::opt(&i.cloud),
                        out::opt(&i.region),
                        out::opt(&i.shade_instance_type),
                        gpu,
                        out::opt(&i.ip),
                        dollars(i.hourly_price),
                    ]
                })
                .collect()
        },
    )
}

fn types(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let mut q: Vec<String> = Vec::new();
    for (id, key) in [
        ("gpu_type", "gpu_type"),
        ("cloud", "cloud"),
        ("region", "region"),
        ("num_gpus", "num_gpus"),
        ("sort", "sort"),
    ] {
        if let Some(val) = get_str(m, id) {
            if id == "num_gpus" && val.parse::<u32>().is_err() {
                return Err(Error::Usage(format!("--num-gpus: not a number: {val}")));
            }
            q.push(format!("{key}={}", http::enc(val)));
        }
    }
    if m.get_flag("available") {
        q.push("available=true".into());
    }
    let path = if q.is_empty() {
        "/instances/types".to_string()
    } else {
        format!("/instances/types?{}", q.join("&"))
    };
    let v: Value = ctx.get(&path)?;
    out::emit(
        ctx,
        &v,
        &[
            "cloud",
            "shade_instance_type",
            "gpu_type",
            "num_gpus",
            "vram",
            "$/hr",
            "available regions",
        ],
        || {
            let items: Vec<InstanceType> = v
                .get("instance_types")
                .cloned()
                .and_then(|a| serde_json::from_value(a).ok())
                .unwrap_or_default();
            items
                .iter()
                .map(|t| {
                    let vram = t
                        .configuration
                        .as_ref()
                        .and_then(|c| c.vram_per_gpu_in_gb)
                        .map(|g| format!("{g}GB"))
                        .unwrap_or_else(|| "-".into());
                    let mut regions: Vec<&str> = Vec::new();
                    for a in t.availability.as_deref().unwrap_or(&[]) {
                        if a.available == Some(true) {
                            if let Some(r) = a.region.as_deref() {
                                if !regions.contains(&r) {
                                    regions.push(r);
                                }
                            }
                        }
                    }
                    let regions = if regions.is_empty() {
                        "-".to_string()
                    } else {
                        regions.join(",")
                    };
                    let gpu_type = t
                        .gpu_type
                        .clone()
                        .or_else(|| t.configuration.as_ref().and_then(|c| c.gpu_type.clone()));
                    let num_gpus = t
                        .num_gpus
                        .or_else(|| t.configuration.as_ref().and_then(|c| c.num_gpus));
                    vec![
                        out::opt(&t.cloud),
                        out::opt(&t.shade_instance_type),
                        out::opt(&gpu_type),
                        out::opt(&num_gpus),
                        vram,
                        dollars(t.hourly_price),
                        regions,
                    ]
                })
                .collect()
        },
    )
}

fn parse_secs(flag_name: &str, s: &str) -> Result<u64> {
    match s.parse::<u64>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(Error::Usage(format!(
            "--{flag_name}: expected a positive number of seconds, got {s}"
        ))),
    }
}

fn now_secs() -> Result<i64> {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| Error::Io(format!("system clock: {e}")))?;
    i64::try_from(d.as_secs()).map_err(|_| Error::Io("system clock out of range".into()))
}

/// RFC 3339 UTC timestamp for `secs` seconds from now.
fn rfc3339_in(secs: u64) -> Result<String> {
    let add = i64::try_from(secs).map_err(|_| Error::Usage("seconds value too large".into()))?;
    let t = now_secs()?
        .checked_add(add)
        .ok_or_else(|| Error::Usage("seconds value too large".into()))?;
    let days = t.div_euclid(86_400);
    let rem = t.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    Ok(format!(
        "{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    ))
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(c.get(1).copied().unwrap_or(0)) << 8)
            | u32::from(c.get(2).copied().unwrap_or(0));
        s.push(char::from(T[(n >> 18) as usize & 63]));
        s.push(char::from(T[(n >> 12) as usize & 63]));
        s.push(if c.len() > 1 {
            char::from(T[(n >> 6) as usize & 63])
        } else {
            '='
        });
        s.push(if c.len() > 2 {
            char::from(T[n as usize & 63])
        } else {
            '='
        });
    }
    s
}

const CREATE_FLAGS: [&str; 11] = [
    "cloud",
    "region",
    "shade_instance_type",
    "name",
    "os",
    "ssh_key_id",
    "volume",
    "template_id",
    "env",
    "script_file",
    "docker_image",
];

fn create(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let body: Value = if let Some(path) = get_str(m, "from_json") {
        let others = CREATE_FLAGS
            .iter()
            .chain(["auto_delete_after"].iter())
            .any(|f| m.contains_id(f));
        if others {
            return Err(Error::Usage(
                "--from-json cannot be combined with other create flags".into(),
            ));
        }
        let mut raw = Vec::new();
        if path == "-" {
            std::io::stdin().read_to_end(&mut raw)?;
        } else {
            raw = std::fs::read(path)?;
        }
        serde_json::from_slice(&raw)?
    } else {
        let req = |id: &str, flag_name: &str| -> Result<String> {
            get_str(m, id)
                .map(str::to_string)
                .ok_or_else(|| Error::Usage(format!("--{flag_name} is required")))
        };
        let docker = get_str(m, "docker_image");
        let script = get_str(m, "script_file");
        if docker.is_some() && script.is_some() {
            return Err(Error::Usage(
                "--docker-image and --script-file are mutually exclusive".into(),
            ));
        }
        let launch_configuration = if let Some(img) = docker {
            Some(json!({
                "type": "docker",
                "docker_configuration": { "image": img },
            }))
        } else if let Some(p) = script {
            let bytes = std::fs::read(p)?;
            Some(json!({
                "type": "script",
                "script_configuration": { "base64_script": b64(&bytes) },
            }))
        } else {
            None
        };
        let mut envs = Vec::new();
        for kv in get_many(m, "env") {
            let (k, v) = kv
                .split_once('=')
                .filter(|(k, _)| !k.is_empty())
                .ok_or_else(|| Error::Usage(format!("--env: expected K=V, got {kv}")))?;
            envs.push(EnvVar {
                name: k.to_string(),
                value: v.to_string(),
            });
        }
        let auto_delete = match get_str(m, "auto_delete_after") {
            Some(s) => {
                Some(json!({ "date_threshold": rfc3339_in(parse_secs("auto-delete-after", s)?)? }))
            }
            None => None,
        };
        let body = CreateBody {
            cloud: req("cloud", "cloud")?,
            region: req("region", "region")?,
            shade_instance_type: req("shade_instance_type", "shade-instance-type")?,
            name: req("name", "name")?,
            os: get_str(m, "os").map(str::to_string),
            ssh_key_id: get_str(m, "ssh_key_id").map(str::to_string),
            template_id: get_str(m, "template_id").map(str::to_string),
            volume_ids: get_many(m, "volume"),
            envs,
            launch_configuration,
            auto_delete,
        };
        serde_json::to_value(&body)?
    };
    let v: Value = ctx.post("/instances/create", &body)?;
    emit_object(ctx, &v)
}

fn get(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let v = fetch_info(ctx, id_of(m)?)?;
    emit_object(ctx, &v)
}

fn update(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let id = id_of(m)?;
    let mut body = Map::new();
    if let Some(n) = get_str(m, "name") {
        body.insert("name".into(), json!(n));
    }
    if let Some(s) = get_str(m, "auto_delete_after") {
        let when = rfc3339_in(parse_secs("auto-delete-after", s)?)?;
        body.insert("auto_delete".into(), json!({ "date_threshold": when }));
    }
    if body.is_empty() {
        return Err(Error::Usage(
            "nothing to update: pass --name and/or --auto-delete-after".into(),
        ));
    }
    ctx.post_raw(
        &format!("/instances/{}/update", http::enc(id)),
        &Value::Object(body),
    )?;
    out::ok(ctx, "updated", id)
}

fn simple_post(ctx: &Ctx, m: &ArgMatches, verb: &str, done: &str) -> Result<()> {
    let id = id_of(m)?;
    ctx.post_raw(&format!("/instances/{}/{verb}", http::enc(id)), &json!({}))?;
    out::ok(ctx, done, id)
}

fn delete(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    if !m.get_flag("yes") {
        return Err(Error::Usage(
            "refusing to delete without confirmation: pass --yes".into(),
        ));
    }
    simple_post(ctx, m, "delete", "deleted")
}

fn wait(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let id = id_of(m)?;
    let target = get_str(m, "status")
        .unwrap_or("active")
        .to_ascii_lowercase();
    let timeout = Duration::from_secs(
        get_str(m, "timeout")
            .unwrap_or("900")
            .parse::<u64>()
            .map_err(|_| Error::Usage("--timeout: expected a number of seconds".into()))?,
    );
    let start = Instant::now();
    let mut delay = 5u64;
    loop {
        let v = fetch_info(ctx, id)?;
        let status = v
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if status == target {
            return emit_object(ctx, &v);
        }
        if status == "error" || status == "deleted" {
            return Err(Error::Http {
                status: 409,
                body: format!("instance {id} is {status}, will not become {target}"),
            });
        }
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            return Err(Error::Usage(format!(
                "timeout after {}s waiting for instance {id} to be {target} (last status: {})",
                elapsed.as_secs(),
                if status.is_empty() {
                    "unknown"
                } else {
                    &status
                }
            )));
        }
        out::info(&format!(
            "instance {id}: {} ({}s elapsed), waiting for {target}",
            if status.is_empty() {
                "unknown"
            } else {
                &status
            },
            elapsed.as_secs()
        ));
        let remaining = timeout - elapsed;
        let nap = Duration::from_secs(delay).min(remaining);
        nagoya::block_on(nagoya::sleep(nap));
        delay = match delay {
            5 => 10,
            10 => 20,
            _ => 30,
        };
    }
}
