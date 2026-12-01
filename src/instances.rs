use clap::{ArgMatches, Command};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

pub fn build() -> Command {
    Command::new("instances").about("Launch, list, update, and delete GPU instances")
}

pub fn run(_ctx: &Ctx, _m: &ArgMatches) -> Result<()> {
    Err(Error::Usage("instances: not yet implemented".into()))
}
