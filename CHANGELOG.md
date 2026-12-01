# Changelog

## 0.1.1

- `templates update` now sends PUT, as the API requires (0.1.0 sent POST and got HTTP 405)
- README: `instances wait` right after `restart` may return before the reboot

## 0.1.0

Initial release.

- `instances`: list, types, create, get, update, restart, delete, wait
- `volumes`: list, types, create, get, delete
- `ssh-keys`: list, get, add, delete, set-default
- `templates`: list, featured, get, save, update, delete
- `ssh`, `scp`, and `ssh-config` for working with instances over SSH
- `auth`: whoami, login, keys, logout
- JSON output by default, `--human` for tables
- API key from `SHADEFORM_API_KEY` or `--api-key-env`, never on argv or disk
- `--api-url` / `SHADEFORM_API_URL` to override the API base URL
- Stable exit codes: 0 ok, 1 API error, 2 usage, 3 auth, 4 not found, 5 network
- Errors on stderr only (one JSON line when stderr is not a terminal), so a failed `auth login` cannot write into a piped secret store
- Empty resource ids rejected as a usage error; `ssh` and `scp` do not pass the API key env var to the child
- `--yes` required for destructive commands when stdin is not a terminal
- No async runtime, no background threads
