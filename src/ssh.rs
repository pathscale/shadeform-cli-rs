use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::cli::{flag, get_many, get_str, id_arg, opt, pos};
use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::out;

const IDENTITY_ENV: &str = "SHADEFORM_SSH_IDENTITY";
const DEFAULT_USER: &str = "shadeform";

fn identity_arg() -> Arg {
    opt(
        "identity",
        "identity",
        "FILE",
        "Private key file passed to ssh -i",
    )
    .short('i')
}

fn user_arg() -> Arg {
    opt("user", "user", "USER", "Override the SSH user")
}

/// Top-level commands: ssh, scp, ssh-config.
pub fn build() -> Vec<Command> {
    vec![
        Command::new("ssh")
            .about("SSH into an instance")
            .arg(id_arg())
            .arg(identity_arg())
            .arg(user_arg())
            .arg(
                Arg::new("cmd")
                    .value_name("CMD")
                    .num_args(0..)
                    .last(true)
                    .action(ArgAction::Append)
                    .help("Remote command, after --"),
            ),
        Command::new("scp")
            .about("Copy files to or from an instance (remote paths start with ':')")
            .arg(id_arg())
            .arg(pos(
                "src",
                "SRC",
                true,
                "Source; prefix with ':' for a remote path",
            ))
            .arg(pos(
                "dst",
                "DST",
                true,
                "Destination; prefix with ':' for a remote path",
            ))
            .arg(identity_arg())
            .arg(user_arg())
            .arg(flag("recursive", "recursive", "Copy directories recursively").short('r')),
        Command::new("ssh-config")
            .about("Print an ~/.ssh/config Host block for an instance")
            .arg(id_arg())
            .arg(identity_arg())
            .arg(user_arg())
            .arg(opt("alias", "alias", "ALIAS", "Host alias")),
    ]
}

struct Target {
    ip: String,
    user: String,
    port: String,
}

fn target(ctx: &Ctx, m: &ArgMatches) -> Result<(String, Target)> {
    let id = get_str(m, "id").ok_or_else(|| Error::Usage("missing ID".into()))?;
    let info = crate::instances::get_instance(ctx, id)?;
    let ip = info.ip.clone().filter(|s| !s.is_empty()).ok_or_else(|| {
        Error::Usage("instance has no IP yet; try: shadeform instances wait ID".into())
    })?;
    let user = match get_str(m, "user") {
        Some(u) => u.to_string(),
        None => info
            .ssh_user
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_USER.to_string()),
    };
    if user.starts_with('-') || ip.starts_with('-') {
        return Err(Error::Usage("invalid user or host".into()));
    }
    let port = info
        .ssh_port
        .as_ref()
        .map(|p| p.to_string())
        .unwrap_or_else(|| "22".to_string());
    // Instance name comes from the serialized form so we do not depend on its field type.
    let name = serde_json::to_value(&info)
        .ok()
        .and_then(|v| v.get("name").and_then(|n| n.as_str().map(str::to_string)))
        .unwrap_or_default();
    Ok((name, Target { ip, user, port }))
}

fn identity(m: &ArgMatches) -> Option<String> {
    get_str(m, "identity")
        .map(str::to_string)
        .or_else(|| std::env::var(IDENTITY_ENV).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn run(ctx: &Ctx, name: &str, m: &ArgMatches) -> Result<()> {
    match name {
        "ssh" => ssh(ctx, m),
        "scp" => scp(ctx, m),
        "ssh-config" => ssh_config(ctx, m),
        other => Err(Error::Usage(format!("{other}: unknown command"))),
    }
}

fn ssh(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let (_, t) = target(ctx, m)?;
    let mut cmd = std::process::Command::new("ssh");
    cmd.env_remove(&ctx.key_env)
        .arg("-p")
        .arg(&t.port)
        .arg("-o")
        .arg("StrictHostKeyChecking=accept-new");
    if let Some(id) = identity(m) {
        cmd.arg("-i").arg(id);
    }
    cmd.arg(format!("{}@{}", t.user, t.ip));
    cmd.args(get_many(m, "cmd"));
    exec(cmd)
}

fn scp(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let src = get_str(m, "src").ok_or_else(|| Error::Usage("missing SRC".into()))?;
    let dst = get_str(m, "dst").ok_or_else(|| Error::Usage("missing DST".into()))?;
    if src.starts_with(':') == dst.starts_with(':') {
        return Err(Error::Usage(
            "exactly one of SRC or DST must start with ':' (the remote path)".into(),
        ));
    }
    let (_, t) = target(ctx, m)?;
    let host = if t.ip.contains(':') {
        format!("[{}]", t.ip)
    } else {
        t.ip.clone()
    };
    let remote = |p: &str| match p.strip_prefix(':') {
        Some(rest) => format!("{}@{}:{}", t.user, host, rest),
        None => p.to_string(),
    };
    let mut cmd = std::process::Command::new("scp");
    cmd.env_remove(&ctx.key_env)
        .arg("-P")
        .arg(&t.port)
        .arg("-o")
        .arg("StrictHostKeyChecking=accept-new");
    if let Some(id) = identity(m) {
        cmd.arg("-i").arg(id);
    }
    if m.get_flag("recursive") {
        cmd.arg("-r");
    }
    cmd.arg("--").arg(remote(src)).arg(remote(dst));
    exec(cmd)
}

fn ssh_config(ctx: &Ctx, m: &ArgMatches) -> Result<()> {
    let (iname, t) = target(ctx, m)?;
    let id = get_str(m, "id").unwrap_or_default();
    let alias = match get_str(m, "alias") {
        Some(a) => a.to_string(),
        None => {
            let base = if iname.is_empty() { id } else { iname.as_str() };
            let clean: String = base
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            format!("shadeform-{clean}")
        }
    };
    if alias
        .chars()
        .any(|c| c.is_whitespace() || c == '*' || c == '?')
    {
        return Err(Error::Usage(
            "alias must not contain whitespace or wildcards".into(),
        ));
    }
    let ident = identity(m);
    if ctx.human {
        out::line(&format!("Host {alias}"));
        out::line(&format!("    HostName {}", t.ip));
        out::line(&format!("    User {}", t.user));
        out::line(&format!("    Port {}", t.port));
        if let Some(i) = &ident {
            out::line(&format!("    IdentityFile {i}"));
        }
        out::line("    StrictHostKeyChecking accept-new");
        Ok(())
    } else {
        let mut v = serde_json::json!({
            "alias": alias,
            "host": t.ip,
            "user": t.user,
            "port": t.port.parse::<u16>().unwrap_or(22),
        });
        if let (Some(i), Some(obj)) = (ident, v.as_object_mut()) {
            obj.insert("identity_file".into(), serde_json::Value::String(i));
        }
        out::json(&v)
    }
}

/// Replaces the current process with `cmd` on unix; elsewhere runs it and exits with its status.
#[cfg(unix)]
fn exec(mut cmd: std::process::Command) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let e = cmd.exec();
    Err(Error::Io(format!(
        "failed to exec {}: {e}",
        cmd.get_program().to_string_lossy()
    )))
}

#[cfg(not(unix))]
fn exec(mut cmd: std::process::Command) -> Result<()> {
    let status = cmd.status().map_err(|e| {
        Error::Io(format!(
            "failed to run {}: {e}",
            cmd.get_program().to_string_lossy()
        ))
    })?;
    std::process::exit(status.code().unwrap_or(1));
}
