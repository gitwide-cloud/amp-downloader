use std::path::{Path, PathBuf};

use crate::provider::{Error, Result};

const MANIFEST: &str = r#"{
  "name": "REPLACE_NAME",
  "description": "What this provider fetches.",
  "hosts": ["REPLACE_HOST"],
  "path_prefixes": [],
  "run": ["python", "main.py"],
  "timeout_secs": 180
}
"#;

const STUB: &str = r#"#!/usr/bin/env python3
"""Provider for REPLACE_NAME.

Protocol: read one JSON object from stdin, write one to stdout, exit.
  {"verb":"ping"}                                  -> {"ok":true}
  {"verb":"resolve","url":"..."}                   -> {"ok":true,"id":..,"title":..,
                                                       "artist":..,"container":"m4a"}
  {"verb":"fetch","url":"..","id":"..","out":"/abs/path"} -> write the file, {"ok":true}
Failures: {"ok":false,"error":"reason"} -- never raise a traceback at the core.
"""
import json
import sys
from pathlib import Path


def resolve(url: str) -> dict:
    # 1. pull the record id out of the URL
    # 2. fetch metadata
    # 3. return id, title, artist, container
    raise NotImplementedError


def fetch(url: str, rid: str, out: Path) -> None:
    # write the downloaded audio bytes to `out`
    raise NotImplementedError


def main() -> None:
    req = json.loads(sys.stdin.readline())
    verb = req.get("verb")
    try:
        if verb == "ping":
            pass
        elif verb == "resolve":
            r = resolve(req["url"])
            print(json.dumps({"ok": True, **r}))
            return
        elif verb == "fetch":
            fetch(req["url"], req["id"], Path(req["out"]))
        else:
            raise ValueError(f"unknown verb {verb!r}")
        print(json.dumps({"ok": True}))
    except Exception as e:
        print(json.dumps({"ok": False, "error": f"{type(e).__name__}: {e}"}))


if __name__ == "__main__":
    main()
"#;

pub fn scaffold(root: &Path, name: &str) -> Result<PathBuf> {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        return Err(Error::Msg(
            "name needs at least one alphanumeric character".into(),
        ));
    }
    let dir = root.join(&slug);
    if dir.exists() {
        return Err(Error::Msg(format!("{} already exists", dir.display())));
    }
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("provider.json"),
        MANIFEST.replace("REPLACE_NAME", &slug),
    )?;
    std::fs::write(dir.join("main.py"), STUB.replace("REPLACE_NAME", &slug))?;
    Ok(dir)
}
