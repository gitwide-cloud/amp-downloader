//! Session-local name snapshot. Preview never writes Library or reads audio.
use crate::name_match::{Index, Name};
use serde_json::{json, Value};
use std::io::Read;
#[derive(Default)]
pub struct LibraryCheck {
    key: String,
    pub index: Option<Index>,
    pub receipts: Value,
}
impl LibraryCheck {
    pub fn update(&mut self, context: &Value) {
        let descriptor = &context["library_names"];
        let key = descriptor.to_string();
        if key == self.key {
            return;
        }
        self.key = key;
        self.index = None;
        self.receipts = Value::Null;
        if descriptor["schema"] != 1 {
            return;
        }
        let Some(path) = descriptor["path"].as_str() else {
            return;
        };
        let result = (|| -> Result<(Index, Value), Box<dyn std::error::Error>> {
            let mut bytes = Vec::new();
            std::fs::File::open(path)?
                .take(64 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > 64 * 1024 * 1024 {
                return Err("Library names snapshot too large".into());
            }
            let document: Value = serde_json::from_slice(&bytes)?;
            if document["schema"] != 1
                || document["revision"] != descriptor["revision"]
                || document["available"] != true
            {
                return Err("Library names snapshot unavailable".into());
            }
            let rows: Vec<Name> = serde_json::from_value(document["tracks"].clone())?;
            Ok((Index::new(rows), document["playlist_imports"].clone()))
        })();
        if let Ok((index, receipts)) = result {
            self.index = Some(index);
            self.receipts = receipts;
        }
    }
    pub fn apply(&self, state: &mut Value) {
        if self.index.is_none() {
            state["ownership_filter"] = json!("all");
        }
        if let Some(lists) = state["wanted_playlists"].as_array_mut() {
            for list in lists {
                let receipt = self
                    .receipts
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|r| r["id"] == list["id"]);
                list["saved"] = json!(receipt.is_some());
                list["paused"] = json!(receipt.is_some_and(|r| r["paused"] == true));
                if let Some(rows) = list["rows"].as_array_mut() {
                    for row in rows {
                        if receipt.is_some_and(|r| {
                            r["filled"]
                                .as_array()
                                .is_some_and(|ids| ids.iter().any(|id| id == &row["id"]))
                        }) {
                            row["ownership"] = json!("have");
                            continue;
                        }
                        row["ownership"] = self
                            .index
                            .as_ref()
                            .map(|i| json!(i.find(&name(row)).status))
                            .unwrap_or(Value::Null);
                        if receipt.is_some() && row["ownership"] == "have" {
                            row["ownership"] = json!("maybe");
                        }
                    }
                }
            }
        }
        if let Some(rows) = state["playlist"].as_array_mut() {
            for row in rows {
                if let Some(index) = &self.index {
                    let found = index.find(&name(row));
                    row["ownership"] = json!(found.status);
                    if row["selection_manual"] != true {
                        row["selected"] =
                            json!(found.status == "missing" && row["available"] == true);
                    }
                } else {
                    row["ownership"] = Value::Null;
                }
            }
        }
    }
}
pub fn name(row: &Value) -> Name {
    Name {
        title: row["title"].as_str().unwrap_or("").into(),
        artist: row["artist"].as_str().unwrap_or("").into(),
        version: row["version"].as_str().unwrap_or("").into(),
        filename: String::new(),
    }
}
pub fn missing_text(state: &Value) -> String {
    state["playlist"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["ownership"] == "missing")
        .map(|r| Index::display(&name(r)))
        .collect::<Vec<_>>()
        .join("\n")
}
