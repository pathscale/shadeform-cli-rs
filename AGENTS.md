# Working agreement

Small CLI (`shadeform`) over the Shadeform REST API. Keep it small.

## Layout

- Single crate. One module per command group under `src/` (`instances`, `volumes`, `sshkeys`, `templates`, `auth`, `ssh`).
- Shared plumbing lives in `src/ctx.rs` (API context), `src/http.rs` (HTTP client), `src/out.rs` (output), `src/cli.rs` (clap root and arg helpers), `src/error.rs` (errors and exit codes).
- Each command module exposes a `build()` for its clap subcommand and a dispatch function called from `src/main.rs`.

## Rules

- clap v4 Builder API only. No derive macros.
- I/O runs on the nagoya reactor. No tokio, no threads.
- Errors are values: return `crate::error::Result`. No `unwrap`, `expect`, or `panic`. Clippy denies them.
- All output goes through `src/out.rs`. No `println!` or `eprintln!`.
- Default output is JSON of the API response; `--human` renders a compact table.
- Secrets are never printed, never passed on argv, and never written to disk. Key material is zeroized after use.
- Destructive commands require `--yes` when stdin is not a terminal; on a terminal without `--yes` they return a usage error and do not prompt.
- Path ids go through `http::enc`.
- Models ignore unknown fields (no `deny_unknown_fields`) and use `Option` for optional API fields.
- No em dashes in code, docs, or commit messages.
- No AI attribution in code, docs, or commit messages.
- Do not commit `Cargo.lock`.
