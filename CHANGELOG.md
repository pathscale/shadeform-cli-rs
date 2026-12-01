# Changelog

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
- JSON error object on stdout when a command fails and stdout is not a terminal
- `--yes` required for destructive commands when stdin is not a terminal
- No async runtime, no background threads
