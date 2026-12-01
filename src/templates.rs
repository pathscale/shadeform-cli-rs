use clap::{ArgMatches, Command};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

pub fn build() -> Command {
    Command::new("templates").about("Manage launch templates")
}

pub fn run(_ctx: &Ctx, _m: &ArgMatches) -> Result<()> {
    Err(Error::Usage("templates: not yet implemented".into()))
}
