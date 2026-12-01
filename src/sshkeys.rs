use clap::{ArgMatches, Command};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

pub fn build() -> Command {
    Command::new("ssh-keys").about("Manage SSH public keys on the account")
}

pub fn run(_ctx: &Ctx, _m: &ArgMatches) -> Result<()> {
    Err(Error::Usage("ssh-keys: not yet implemented".into()))
}
