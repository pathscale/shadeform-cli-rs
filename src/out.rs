//! All terminal output goes through here (clippy bans print macros elsewhere).
#![allow(clippy::disallowed_macros)]

use std::io::IsTerminal;

use serde::Serialize;

use crate::ctx::Ctx;
use crate::error::Result;

pub fn json<T: Serialize + ?Sized>(v: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

/// Plain table: left-aligned columns, two-space gap.
pub fn table(headers: &[&str], rows: &[Vec<String>]) {
    let mut w: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate() {
            if i < w.len() && c.len() > w[i] {
                w[i] = c.len();
            }
        }
    }
    let line = |cells: Vec<&str>| {
        let mut s = String::new();
        for (i, c) in cells.iter().enumerate() {
            if i + 1 == cells.len() {
                s.push_str(c);
            } else {
                s.push_str(&format!("{c:<width$}  ", width = w[i]));
            }
        }
        println!("{}", s.trim_end());
    };
    line(headers.to_vec());
    for r in rows {
        line(r.iter().map(String::as_str).collect());
    }
}

/// Emits `v` as JSON, or as a table when `--human` is set.
pub fn emit<T: Serialize + ?Sized>(
    ctx: &Ctx,
    v: &T,
    headers: &[&str],
    rows: impl FnOnce() -> Vec<Vec<String>>,
) -> Result<()> {
    if ctx.human {
        table(headers, &rows());
        Ok(())
    } else {
        json(v)
    }
}

/// Success message for actions with no useful body.
pub fn ok(ctx: &Ctx, action: &str, id: &str) -> Result<()> {
    if ctx.human {
        println!("{action} {id}");
        Ok(())
    } else {
        json(&serde_json::json!({ "ok": true, "action": action, "id": id }))
    }
}

/// Raw line to stdout (used only for values meant to be piped).
pub fn line(s: &str) {
    println!("{s}");
}

pub fn info(s: &str) {
    eprintln!("{s}");
}

pub fn stdin_is_tty() -> bool {
    std::io::stdin().is_terminal()
}

pub fn stdout_is_tty() -> bool {
    std::io::stdout().is_terminal()
}

pub fn stderr_is_tty() -> bool {
    std::io::stderr().is_terminal()
}

pub fn opt<T: ToString>(v: &Option<T>) -> String {
    v.as_ref()
        .map(ToString::to_string)
        .unwrap_or_else(|| "-".into())
}
