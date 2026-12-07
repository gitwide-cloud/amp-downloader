//! Event-driven provider ZIP review/install and embedded Markdown export.
use super::{button, get, input, label, notify};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{io::AsyncWriteExt, process::Command, task::JoinHandle};

const GUIDE: &str = include_str!("../docs/PROVIDER_ZIP_GUIDE.md");
const HELPER: &str = include_str!("provider_package.py");

#[derive(Clone, Copy, PartialEq)]
enum Operation {
    Browse,
    Review,
    Install,
    Guide,
}
struct Pending {
    task: JoinHandle<()>,
    result: Arc<Mutex<Option<Result<Value, String>>>>,
    operation: Operation,
    archive: String,
    root: String,
}
#[derive(Default)]
pub(super) struct Manager {
    pending: Option<Pending>,
}
impl Drop for Manager {
    fn drop(&mut self) {
        if let Some(pending) = &self.pending {
            pending.task.abort();
        }
    }
}

fn runtime() -> Result<PathBuf, String> {
    crate::provider::python_runtime().map_err(|e| e.to_string())
}

async fn package(request: Value) -> Result<Value, String> {
    let python = runtime()?;
    let mut request = request;
    request["python"] = json!(python.to_string_lossy());
    let mut command = Command::new(python);
    command
        .args(["-c", HELPER])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Cannot start package installer: {e}"))?;
    let operation = async move {
        let mut input = child
            .stdin
            .take()
            .ok_or("Package installer input is unavailable")?;
        let mut bytes = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        if bytes.len() > 65536 {
            return Err("Package request is too large".into());
        }
        input.write_all(&bytes).await.map_err(|e| e.to_string())?;
        drop(input);
        child.wait_with_output().await.map_err(|e| e.to_string())
    };
    let output = tokio::time::timeout(Duration::from_secs(300), operation)
        .await
        .map_err(|_| {
            "Provider package operation timed out. Existing backups were retained.".to_string()
        })??;
    if output.stdout.len() > 1024 * 1024 {
        return Err("Package response exceeds its size limit".into());
    }
    let result: Value = serde_json::from_slice(&output.stdout).map_err(|_| {
        format!(
            "Package installer did not return a valid result: {}",
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(1000)
                .collect::<String>()
        )
    })?;
    if !output.status.success() || result["ok"] != true {
        return Err(result["error"]
            .as_str()
            .unwrap_or("Provider package operation failed")
            .into());
    }
    Ok(result["result"].clone())
}

#[cfg(windows)]
async fn dialog(save: bool) -> Result<Option<String>, String> {
    let script = if save {
        "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.SaveFileDialog; $d.Filter='Markdown guide|*.md'; $d.DefaultExt='md'; $d.AddExtension=$true; $d.OverwritePrompt=$true; $d.FileName='AMP-Downloader-Provider-Guide.md'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=New-Object System.Text.UTF8Encoding;[Console]::Write($d.FileName)}"
    } else {
        "Add-Type -AssemblyName System.Windows.Forms; $d=New-Object System.Windows.Forms.OpenFileDialog; $d.Filter='Provider ZIP|*.zip'; if($d.ShowDialog() -eq 'OK'){[Console]::OutputEncoding=New-Object System.Text.UTF8Encoding;[Console]::Write($d.FileName)}"
    };
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", script])
        .creation_flags(0x08000000)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("The file picker could not open".into());
    }
    let value = String::from_utf8(output.stdout)
        .map_err(|e| e.to_string())?
        .trim()
        .to_owned();
    Ok(if value.is_empty() { None } else { Some(value) })
}
#[cfg(not(windows))]
async fn dialog(_save: bool) -> Result<Option<String>, String> {
    Err("Enter the file path in the field on this platform.".into())
}

async fn save_guide(path: &str, overwrite: bool) -> Result<Value, String> {
    let path = PathBuf::from(path);
    if !path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("md"))
    {
        return Err("Choose a Markdown (.md) filename".into());
    }
    if path.exists() && !overwrite {
        return Err("Guide file already exists. Choose another filename.".into());
    }
    let parent = path.parent().ok_or("Guide destination needs a folder")?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temporary = parent.join(format!(
        ".amp-provider-guide-{}-{stamp}.tmp",
        std::process::id()
    ));
    let result = async {
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .await
            .map_err(|e| e.to_string())?;
        file.write_all(GUIDE.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        file.sync_all().await.map_err(|e| e.to_string())?;
        drop(file);
        tokio::fs::rename(&temporary, &path)
            .await
            .map_err(|e| e.to_string())?;
        Ok(json!({"kind":"guide","path":path.to_string_lossy()}))
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    result
}

impl Manager {
    pub(super) fn handles(name: &str) -> bool {
        name.starts_with("provider_package_")
    }
    pub(super) fn installing(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| p.operation == Operation::Install)
    }

    pub(super) fn apply(&mut self, state: &mut Value) {
        if !state["provider_package"].is_object() {
            state["provider_package"] = json!({});
        }
        let Some(pending) = &self.pending else {
            if state["provider_package"]["busy"] == true {
                state["provider_package"]["busy"] = json!(false);
                state["provider_package"]["status"] =
                    json!("Previous operation was interrupted. Review the ZIP again to continue.");
            }
            return;
        };
        let result = match pending.result.lock() {
            Ok(mut result) => result.take(),
            Err(_) => Some(Err("Package operation result is unavailable".into())),
        };
        let Some(result) = result else {
            return;
        };
        let Some(pending) = self.pending.take() else {
            return;
        };
        state["provider_package"]["busy"] = json!(false);
        if matches!(pending.operation, Operation::Browse | Operation::Review)
            && (pending.root != get(state, "providers")
                || pending.archive != get(state, "provider_zip"))
        {
            state["provider_package"]["status"] =
                json!("Package input changed. Review the current ZIP.");
            return;
        }
        match result {
            Ok(value) if value["kind"] == "preview" => {
                state["provider_zip"] = value["archive"].clone();
                state["provider_package"]["preview"] = value["report"].clone();
                state["provider_package"]["archive"] = value["archive"].clone();
                state["provider_package"]["root"] = json!(pending.root);
                state["provider_package"]["status"] = json!(
                    "Review these providers, then install. Importing does not run their code."
                );
            }
            Ok(value) if value["kind"] == "preview_error" => {
                state["provider_zip"] = value["archive"].clone();
                state["provider_package"]["preview"] = Value::Null;
                state["provider_package"]["status"] = value["error"].clone();
            }
            Ok(value) if value["kind"] == "guide" => {
                state["provider_package"]["status"] = json!(format!(
                    "Guide saved: {}",
                    value["path"].as_str().unwrap_or("")
                ));
                state["provider_package"]["guide_path"] = value["path"].clone();
            }
            Ok(value) if value["kind"] == "installed" => {
                state["provider_package"]["preview"] = Value::Null;
                state["provider_package"]["last_install"] = value["report"].clone();
                state["provider_package"]["status"] = json!(format!(
                    "Installed {} provider(s) in {}. Click Check providers to test them.{}",
                    value["report"]["installed"].as_array().map_or(0, Vec::len),
                    value["report"]["folder"]
                        .as_str()
                        .unwrap_or("the selected folder"),
                    value["report"]["backup"]
                        .as_str()
                        .map(|p| format!(" Previous versions: {p}"))
                        .unwrap_or_default()
                ));
            }
            Ok(_) => state["provider_package"]["status"] = json!("File selection canceled."),
            Err(error) => state["provider_package"]["status"] = json!(error),
        }
    }

    pub(super) fn action(&mut self, action: &Value, state: &mut Value, install_allowed: bool) {
        let name = action["name"].as_str().unwrap_or("");
        if name == "provider_package_set_archive" {
            if self.installing() {
                return;
            }
            if let Some(path) = action["args"]["value"]
                .as_str()
                .filter(|s| s.len() <= 16384)
            {
                state["provider_zip"] = json!(path.trim());
                state["provider_package"]["preview"] = Value::Null;
            }
            return;
        }
        if self.pending.is_some() {
            return;
        }
        let operation = match name {
            "provider_package_browse" => Operation::Browse,
            "provider_package_review" => Operation::Review,
            "provider_package_install" | "provider_package_replace" => Operation::Install,
            "provider_package_guide" => Operation::Guide,
            _ => return,
        };
        if operation == Operation::Install && !install_allowed {
            state["provider_package"]["status"] =
                json!("Finish or cancel active downloads before installing providers.");
            return;
        }
        let archive = get(state, "provider_zip").to_owned();
        let root = get(state, "providers").to_owned();
        if operation != Operation::Guide && root.trim().is_empty() {
            state["provider_package"]["status"] = json!("Choose a Provider folder first.");
            return;
        }
        let preview = state["provider_package"].clone();
        if operation == Operation::Install
            && (preview["archive"].as_str() != Some(archive.as_str())
                || preview["root"].as_str() != Some(root.as_str())
                || !preview["preview"]["sha256"].is_string())
        {
            state["provider_package"]["status"] =
                json!("Review this ZIP and destination before installing.");
            return;
        }
        let output = Arc::new(Mutex::new(None));
        let result = output.clone();
        let source = archive.clone();
        let destination = root.clone();
        let chosen = action["args"]["path"].as_str().map(str::to_owned);
        let overwrite = action["args"]["overwrite"] == true;
        let replace = name == "provider_package_replace";
        state["provider_package"]["busy"] = json!(true);
        state["provider_package"]["operation"] = json!(if operation == Operation::Install {
            "install"
        } else {
            "other"
        });
        state["provider_package"]["status"] = json!(if operation == Operation::Install {
            "Installing provider package…"
        } else if operation == Operation::Guide {
            "Choose where to save the guide…"
        } else {
            "Reading provider package…"
        });
        let task = tokio::spawn(async move {
            let completed = async {
                if operation == Operation::Guide {
                    let from_dialog = chosen.is_none();
                    let path = match chosen { Some(path) => Some(path), None => dialog(true).await? };
                    return match path { Some(path) => save_guide(&path, overwrite || from_dialog).await, None => Ok(json!({"kind":"canceled"})) };
                }
                let source = if operation == Operation::Browse {
                    match chosen { Some(path) => Some(path), None => dialog(false).await? }
                } else { Some(source) };
                let Some(source) = source else { return Ok(json!({"kind":"canceled"})); };
                if operation == Operation::Install {
                    let report = package(json!({"action":"install","archive":source,"root":destination,"sha256":preview["preview"]["sha256"],"replace":replace})).await?;
                    Ok(json!({"kind":"installed","report":report}))
                } else {
                    match package(json!({"action":"inspect","archive":source,"root":destination})).await {
                        Ok(report) => Ok(json!({"kind":"preview","archive":source,"report":report})),
                        Err(error) => Ok(json!({"kind":"preview_error","archive":source,"error":error})),
                    }
                }
            }.await;
            if let Ok(mut slot) = result.lock() {
                *slot = Some(completed);
            }
            notify();
        });
        self.pending = Some(Pending {
            task,
            result: output,
            operation,
            archive,
            root,
        });
    }
}

pub(super) fn nodes(state: &Value) -> Vec<Value> {
    let busy = state["provider_package"]["busy"] == true;
    let installing = busy && state["provider_package"]["operation"] == "install";
    let mut nodes = vec![
        button(
            "provider-package-import",
            "Import provider ZIP…",
            "provider_package_browse",
            !busy,
        ),
        button(
            "provider-package-guide",
            "Save provider guide (.md)",
            "provider_package_guide",
            !busy,
        ),
        label(
            "provider-package-status",
            state["provider_package"]["status"]
                .as_str()
                .unwrap_or("Add a provider ZIP, or save the guide to build your own."),
        ),
        if installing {
            label("provider-package-path", get(state, "provider_zip"))
        } else {
            input(
                "provider-package-path",
                "provider_package_set_archive",
                get(state, "provider_zip"),
            )
        },
        button(
            "provider-package-review",
            "Review ZIP",
            "provider_package_review",
            !busy && !get(state, "provider_zip").is_empty(),
        ),
    ];
    let current = state["provider_package"]["archive"].as_str() == Some(get(state, "provider_zip"))
        && state["provider_package"]["root"].as_str() == Some(get(state, "providers"));
    if let Some(providers) = state["provider_package"]["preview"]["providers"]
        .as_array()
        .filter(|_| current)
    {
        for (i, provider) in providers.iter().enumerate() {
            let hosts = provider["hosts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            nodes.push(label(
                &format!("provider-package-item-{i}"),
                &format!(
                    "{} · {} · {}{}",
                    provider["name"].as_str().unwrap_or("Provider"),
                    hosts,
                    provider["runtime"].as_str().unwrap_or(""),
                    if provider["installed"] == true {
                        " · already installed"
                    } else {
                        ""
                    }
                ),
            ));
        }
        let replacing = providers.iter().any(|p| p["installed"] == true);
        let allowed = !busy && state["provider_install_blocked"] != true;
        nodes.push(button(
            "provider-package-install",
            if replacing {
                "Replace existing providers"
            } else {
                "Install providers"
            },
            if replacing {
                "provider_package_replace"
            } else {
                "provider_package_install"
            },
            allowed,
        ));
        if state["provider_install_blocked"] == true {
            nodes.push(label(
                "provider-package-install-blocked",
                "Finish or cancel active downloads before installing providers.",
            ));
        }
    }
    nodes
}
