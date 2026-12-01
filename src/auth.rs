use clap::{ArgMatches, Command};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

pub fn build() -> Command {
    Command::new("auth").about("Log in, check the key, and manage API keys")
}

pub fn run(_ctx: &Ctx, _m: &ArgMatches) -> Result<()> {
    Err(Error::Usage("auth: not yet implemented".into()))
}
