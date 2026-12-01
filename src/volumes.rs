use clap::{ArgMatches, Command};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

pub fn build() -> Command {
    Command::new("volumes").about("Create, list, and delete storage volumes")
}

pub fn run(_ctx: &Ctx, _m: &ArgMatches) -> Result<()> {
    Err(Error::Usage("volumes: not yet implemented".into()))
}
