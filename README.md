# shadeform-cli-rs

A small, agent-friendly command line client for the [Shadeform](https://www.shadeform.ai) GPU cloud REST API. Output is JSON by default so scripts and agents can parse it directly, with `--human` for compact tables. It has no async runtime and no background threads, and the API key is read from the environment only: it is never accepted on argv and never written to disk.

The binary is called `shadeform`.

## Install

```sh
cargo install shadeform-cli-rs
```

Requires Rust 1.85 or newer.

## Authentication

The API key is read from the `SHADEFORM_API_KEY` environment variable, or from the variable named by `--api-key-env NAME`. There is deliberately no `--api-key` flag, so the key never shows up in process listings or shell history.

Recommended: inject the key per command with [agent-secrets-cli](https://crates.io/crates/agent-secrets-cli):

```sh
agent-secrets-cli exec --config prd --secret <project>/SHADEFORM_API_KEY -- shadeform instances list
```

`shadeform auth login` obtains a key and writes it to stdout. It refuses to run when stdout is a terminal, so the key cannot end up on screen or in scrollback. Pipe it straight into your secret store's stdin intake:

```sh
shadeform auth login | <your secret store's stdin intake>
```

## Global flags

| Flag | Description |
| --- | --- |
| `--human` | Print tables instead of JSON |
| `--api-key-env NAME` | Env var holding the API key (default `SHADEFORM_API_KEY`) |
| `--api-url URL` | API base URL (env `SHADEFORM_API_URL`) |

Run `shadeform <command> --help` for the flags of any command.

## Commands

### instances

| Command | Description |
| --- | --- |
| `instances list` | List your instances |
| `instances types` | List instance types and availability (`--available` to show only what can be launched now) |
| `instances create` | Launch an instance |
| `instances get ID` | Show one instance |
| `instances update ID` | Update an instance |
| `instances restart ID` | Restart an instance |
| `instances delete ID` | Delete an instance (needs `--yes` unless stdin is not a terminal) |
| `instances wait ID` | Block until the instance reaches a status (default `active`). Right after `restart` the API may still report `active`, so `wait` can return before the reboot |

### volumes

| Command | Description |
| --- | --- |
| `volumes list` | List volumes |
| `volumes types` | List volume types |
| `volumes create` | Create a volume |
| `volumes get ID` | Show one volume |
| `volumes delete ID` | Delete a volume (needs `--yes` unless stdin is not a terminal) |

### ssh-keys

| Command | Description |
| --- | --- |
| `ssh-keys list` | List SSH keys |
| `ssh-keys get ID` | Show one SSH key |
| `ssh-keys add` | Add an SSH public key |
| `ssh-keys delete ID` | Delete an SSH key (needs `--yes` unless stdin is not a terminal) |
| `ssh-keys set-default ID` | Make a key the default for new instances |

### templates

| Command | Description |
| --- | --- |
| `templates list` | List your templates |
| `templates featured` | List featured templates |
| `templates get ID` | Show one template |
| `templates save` | Save a new template |
| `templates update ID` | Update a template |
| `templates delete ID` | Delete a template (needs `--yes` unless stdin is not a terminal) |

### ssh, scp, ssh-config

| Command | Description |
| --- | --- |
| `ssh ID [-- CMD...]` | Open a session on an instance, or run a command on it |
| `scp SRC DST` | Copy files to or from an instance. A `:` marks the remote side, as with plain scp |
| `ssh-config` | Emit an OpenSSH config block for your instances |

### auth

| Command | Description |
| --- | --- |
| `auth whoami` | Show which account the current key belongs to |
| `auth login` | Obtain an API key and write it to stdout (refuses a terminal) |
| `auth keys` | List API keys |
| `auth logout` | Revoke the current key |

## Output and errors

stdout carries the API response as JSON, or a table with `--human`. Diagnostics go to stderr.

Exit codes:

| Code | Meaning |
| --- | --- |
| 0 | OK |
| 1 | API error |
| 2 | Usage error |
| 3 | Authentication error |
| 4 | Not found |
| 5 | Network error |

Errors never go to stdout. When a command fails and stderr is not a terminal, stderr gets one JSON line:

```json
{"ok":false,"error":"http","message":"HTTP 404: Not Found","exit":4}
```

Destructive commands (`delete`) require `--yes` when stdin is not a terminal. On a terminal without `--yes` they fail with a usage error instead of prompting.

## Example agent flow

```sh
# 1. Find something launchable
shadeform instances types --available

# 2. Launch it and capture the id (see `shadeform instances create --help` for flags)
shadeform instances create ... > instance.json

# 3. Wait until it is ready
shadeform instances wait <id>

# 4. Run a command on it
shadeform ssh <id> -- nvidia-smi

# 5. Tear it down
shadeform instances delete <id> --yes
```

## License

Licensed under either of MIT or Apache-2.0, at your option. See `LICENSE-MIT` and `LICENSE-APACHE`.
