use clap::{ArgMatches, Command};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

/// Top-level commands: ssh, scp, ssh-config.
pub fn build() -> Vec<Command> {
    vec![
        Command::new("ssh").about("SSH into an instance"),
        Command::new("scp").about("Copy files to or from an instance"),
        Command::new("ssh-config").about("Print an ~/.ssh/config Host block for an instance"),
    ]
}

pub fn run(_ctx: &Ctx, name: &str, _m: &ArgMatches) -> Result<()> {
    Err(Error::Usage(format!("{name}: not yet implemented")))
}
