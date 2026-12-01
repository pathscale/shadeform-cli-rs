// Scaffold only: removed once the lanes land and every helper has a caller.
#![allow(dead_code)]

mod auth;
mod cli;
mod ctx;
mod error;
mod http;
mod instances;
mod out;
mod ssh;
mod sshkeys;
mod templates;
mod volumes;

use ctx::Ctx;
use error::{Error, Result};

fn run() -> Result<()> {
    let m = cli::build().try_get_matches().map_err(|e| {
        // --help and --version are not errors.
        if matches!(
            e.kind(),
            clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
        ) {
            let _ = e.print();
            std::process::exit(0);
        }
        Error::Usage(e.to_string())
    })?;
    let client = http::Client::new()?;
    let base = cli::get_str(&m, "api_url")
        .unwrap_or(ctx::DEFAULT_API_URL)
        .to_string();
    let key_env = cli::get_str(&m, "api_key_env")
        .unwrap_or(ctx::DEFAULT_KEY_ENV)
        .to_string();
    let ctx = Ctx::new(client, base, m.get_flag("human"), key_env);
    match m.subcommand() {
        Some(("instances", sm)) => instances::run(&ctx, sm),
        Some(("volumes", sm)) => volumes::run(&ctx, sm),
        Some(("ssh-keys", sm)) => sshkeys::run(&ctx, sm),
        Some(("templates", sm)) => templates::run(&ctx, sm),
        Some(("auth", sm)) => auth::run(&ctx, sm),
        Some((name @ ("ssh" | "scp" | "ssh-config"), sm)) => ssh::run(&ctx, name, sm),
        _ => Err(Error::Usage("unknown command".into())),
    }
}

fn main() {
    if let Err(e) = run() {
        let code = e.exit_code();
        out::info(&format!("shadeform: {e}"));
        if !out::stdout_is_tty() {
            let _ = out::json(
                &serde_json::json!({ "ok": false, "error": e.kind(), "message": e.to_string(), "exit": code }),
            );
        }
        std::process::exit(code);
    }
}
