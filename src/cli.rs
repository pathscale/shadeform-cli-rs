use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::ctx::{DEFAULT_API_URL, DEFAULT_KEY_ENV};

pub fn flag(id: &'static str, long: &'static str, help: &'static str) -> Arg {
    Arg::new(id)
        .long(long)
        .action(ArgAction::SetTrue)
        .help(help)
}

pub fn opt(id: &'static str, long: &'static str, val: &'static str, help: &'static str) -> Arg {
    Arg::new(id)
        .long(long)
        .value_name(val)
        .num_args(1)
        .help(help)
}

pub fn multi(id: &'static str, long: &'static str, val: &'static str, help: &'static str) -> Arg {
    Arg::new(id)
        .long(long)
        .value_name(val)
        .num_args(1)
        .action(ArgAction::Append)
        .help(help)
}

pub fn pos(id: &'static str, val: &'static str, required: bool, help: &'static str) -> Arg {
    Arg::new(id)
        .value_name(val)
        .required(required)
        .num_args(1)
        .help(help)
}

/// Required positional `ID`.
pub fn id_arg() -> Arg {
    pos("id", "ID", true, "Resource id")
        .value_parser(clap::builder::NonEmptyStringValueParser::new())
}

pub fn get_str<'a>(m: &'a ArgMatches, id: &str) -> Option<&'a str> {
    m.get_one::<String>(id).map(String::as_str)
}

pub fn get_many(m: &ArgMatches, id: &str) -> Vec<String> {
    m.get_many::<String>(id)
        .map(|v| v.cloned().collect())
        .unwrap_or_default()
}

pub fn build() -> Command {
    Command::new("shadeform")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Agent-friendly CLI for the Shadeform GPU cloud API. JSON on stdout by default.")
        .after_help(
            "API key comes from $SHADEFORM_API_KEY (or the env var named by --api-key-env),\n\
             never from argv. Example:\n  agent-secrets-cli exec <project>/SHADEFORM_API_KEY -- shadeform instances list",
        )
        .subcommand_required(true)
        .arg_required_else_help(true)
        .arg(flag("human", "human", "Print tables instead of JSON").global(true))
        .arg(
            opt("api_key_env", "api-key-env", "NAME", "Env var holding the API key")
                .default_value(DEFAULT_KEY_ENV)
                .global(true),
        )
        .arg(
            opt("api_url", "api-url", "URL", "API base URL")
                .env("SHADEFORM_API_URL")
                .default_value(DEFAULT_API_URL)
                .global(true),
        )
        .subcommand(crate::instances::build())
        .subcommand(crate::volumes::build())
        .subcommand(crate::sshkeys::build())
        .subcommand(crate::templates::build())
        .subcommand(crate::auth::build())
        .subcommands(crate::ssh::build())
}
