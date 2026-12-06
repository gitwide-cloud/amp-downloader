//! AMP Verse API-2 user interface. The host owns all widgets and styling.
use crate::{
    engine::{self, Format, Options},
    provider::Registry,
};
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Read, Write},
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, Mutex},
};
use tokio::task::JoinHandle;

const MAX_MESSAGE: u64 = 1024 * 1024;
struct ListedPlaylist {
    source: String,
    providers: String,
    items: Vec<crate::provider::process::PlaylistItem>,
}
struct Job {
    task: JoinHandle<()>,
    status: Arc<Mutex<String>>,
    completed: Arc<Mutex<Vec<PathBuf>>>,
    picker: bool,
    listing: Option<Arc<Mutex<Option<ListedPlaylist>>>>,
}
fn label(id: &str, text: &str) -> Value {
    json!({"kind":"label","id":id,"text":text.chars().take(3000).collect::<String>()})
}
fn button(id: &str, text: &str, action: &str, enabled: bool) -> Value {
    json!({"kind":"button","id":id,"text":text,"action":if enabled{json!({"name":action,"args":{}})}else{Value::Null}})
}
fn feature_button(id: &str, text: &str, action: &str, selected: bool) -> Value {
    let mut node = button(id, text, action, true);
    node["value"] = json!(selected);
    node
}
fn input(id: &str, action: &str, value: &str) -> Value {
    json!({"kind":"text_input","id":id,"value":value,"action":{"name":action,"args":{}}})
}
fn get<'a>(state: &'a Value, key: &str) -> &'a str {
    state[key].as_str().unwrap_or("")
}
fn defaults(state: &mut Value) {
    if !state.is_object() {
        *state = json!({});
    }
    if !state["history"].is_array() {
        state["history"] = json!([]);
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("amp-downloader.exe"));
    let base = exe.parent().unwrap_or(std::path::Path::new("."));
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| base.into());
    let installed = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Programs/AMP Verse/ffmpeg.exe"));
    for (key, value) in [
        ("urls", String::new()),
        ("local", String::new()),
        ("completed_file", String::new()),
        ("bitrate", "192".into()),
        (
            "out",
            home.join("Music/AMP Downloads")
                .to_string_lossy()
                .into_owned(),
        ),
        ("format", "MP3".into()),
        (
            "providers",
            base.join("providers").to_string_lossy().into_owned(),
        ),
        (
            "converter",
            installed
                .filter(|p| p.is_file())
                .unwrap_or_else(|| PathBuf::from("ffmpeg"))
                .to_string_lossy()
                .into_owned(),
        ),
    ] {
        if state[key].as_str().is_none() {
            state[key] = json!(value);
        }
    }
}
fn remember_completed(state: &mut Value, path: &std::path::Path) {
    let value = json!(path.to_string_lossy());
    if let Some(history) = state["history"].as_array_mut() {
        if !history.contains(&value) {
            history.push(value.clone());
            if history.len() > 200 {
                history.remove(0);
            }
            state["completed_file"] = value;
        }
    }
}
fn take_listing(state: &mut Value, job: &Job) {
    if let Some(listing) = &job.listing {
        if let Ok(mut slot) = listing.lock() {
            if let Some(result) = slot.take() {
                if result.source.trim() == get(state, "urls").trim()
                    && result.providers == get(state, "providers")
                {
                    state["playlist"] = json!(result.items.into_iter().map(|i|json!({"title":i.title,"url":i.url,"artist":i.artist,"available":i.available,"selected":false})).collect::<Vec<_>>());
                    state["playlist_page"] = json!(0);
                    state["preview_changed"] = json!(false);
                } else {
                    state["preview_changed"] = json!(true);
                }
            }
        }
    }
}
fn tree(state: &Value, status: &str, running: bool) -> Value {
    let mut root = json!({"kind":"column","id":"downloader","children":[
    {"kind":"heading","id":"heading","text":"AMP Downloader"},
    label("intro","Paste audio links and save them locally. No server needed."),
    label("url-label","Audio links — separate multiple links with spaces"),input("urls","set_urls",get(state,"urls")),
    {"kind":"row","id":"playlist-buttons","children":[button("inspect-playlist","Preview playlist","inspect_playlist",!running),button("download-selected","Download selected","download_selected",!running)]},
    {"kind":"column","id":"playlist-rows","children":[]},
    label("format-label","Save as"),{"kind":"select","id":"format","value":get(state,"format"),"options":["MP3","M4A","Original"],"action":{"name":"set_format","args":{}}},
    label("bitrate-label","Bitrate (kbps)"),{"kind":"select","id":"bitrate","value":get(state,"bitrate"),"options":["128","192","256","320"],"action":{"name":"set_bitrate","args":{}}},
    label("local-label","Or convert a local audio file — WAV, M4A, MP4 and other audio formats"),input("local","set_local",get(state,"local")),button("browse-local","Choose audio file…","browse_local",!running),button("convert-local","Convert local file","convert_local",!running),
    label("quality-note","Higher bitrate does not improve the original recording quality."),
    label("folder-label","Save in folder"),input("out","set_out",get(state,"out")),
    {"kind":"row","id":"buttons","children":[button("download","Download","download",!running),button("cancel","Cancel","cancel",running),button("status-button","Check result","status",true),button("open-folder","Open download folder","open_folder",true)]},
    label("completed-label","Completed file (existing location)"),input("completed-file","set_completed_file",get(state,"completed_file")),
    {"kind":"row","id":"handoff-buttons","children":[button("send-lab","Send to Lab","send_lab",!running && !get(state,"completed_file").is_empty()),button("send-library","Send to Library","send_library",!running && !get(state,"completed_file").is_empty())]},
    label("status",status),label("refresh-note","This host updates plug-in status after an action. Check result shows the latest outcome; no timer polling is used."),
    {"kind":"separator","id":"settings-divider"},label("provider-label","Provider folder"),input("providers","set_providers",get(state,"providers")),
    button("check-providers","Check providers","check_providers",!running),label("converter-label","Audio converter"),input("converter","set_converter",get(state,"converter")),
    label("support","The included provider accepts direct audio-file links. Other sources need a compatible provider. Original files are never replaced.")
    ]});
    if let Some(items) = state["playlist"].as_array() {
        let page = state["playlist_page"].as_u64().unwrap_or(0) as usize;
        let selected = items
            .iter()
            .filter(|i| i["selected"].as_bool() == Some(true))
            .count();
        let mut rows = vec![
            label(
                "playlist-count",
                &format!(
                    "{} tracks · {selected} selected · page {}",
                    items.len(),
                    page + 1
                ),
            ),
            button("select-all", "Select all", "select_all", !running),
            button("select-none", "Clear selection", "select_none", !running),
            button("previous-page", "Previous", "previous_page", page > 0),
            button(
                "next-page",
                "Next",
                "next_page",
                (page + 1) * 50 < items.len(),
            ),
        ];
        for (index, item) in items.iter().enumerate().skip(page * 50).take(50) {
            let available = item["available"].as_bool().unwrap_or(false);
            let title = item["title"].as_str().unwrap_or("Untitled");
            let artist = item["artist"].as_str().unwrap_or("");
            let text = format!(
                "{title}{}{}",
                if artist.is_empty() {
                    String::new()
                } else {
                    format!(" · {artist}")
                },
                if available { "" } else { " (unavailable)" }
            );
            rows.push(json!({"kind":"toggle","id":format!("playlist-{index}"),"text":text,"value":item["selected"].as_bool().unwrap_or(false),"action":if available && !running {json!({"name":"select_track","args":{"index":index}})}else{Value::Null}}));
        }
        if let Some(children) = root["children"].as_array_mut() {
            if let Some(group) = children.iter_mut().find(|n| n["id"] == "playlist-rows") {
                group["children"] = json!(rows);
            }
        }
    }
    // Reuse the protocol controls, but give inputs, results and final actions
    // separate places so a long playlist cannot push the handoff off screen.
    let mut nodes = root["children"].as_array().cloned().unwrap_or_default();
    let mut take = |ids: &[&str]| -> Vec<Value> {
        ids.iter()
            .filter_map(|id| {
                nodes
                    .iter()
                    .position(|n| n["id"] == *id)
                    .map(|p| nodes.remove(p))
            })
            .collect()
    };
    let view = match get(state, "view") {
        "converter" => "converter",
        "history" => "history",
        "queue" => "queue",
        _ => "downloader",
    };
    let mut download = vec![feature_button(
        "download-card",
        "Downloader",
        "view_downloader",
        view == "downloader",
    )];
    download.extend(take(&["url-label", "urls"]));
    let mut convert = vec![feature_button(
        "converter-card",
        "Converter",
        "view_converter",
        view == "converter",
    )];
    convert.extend(take(&["local-label", "local", "browse-local"]));
    let mut results = vec![
        json!({"kind":"heading","id":"results-title","text":match view { "converter"=>"Convert audio", "history"=>"Downloaded files", "queue"=>"Current job", _=>"Playlist & link results" }}),
        label("status", status),
    ];
    if view == "queue" {
        results.push(label(
            "batch-description",
            if running {
                "Current batch — completed files are kept in Downloaded files."
            } else {
                "No active job. Select songs in Downloader to start a batch."
            },
        ));
        if running {
            for (i, url) in state["queued_urls"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
            {
                results.push(label(&format!("queued-{i}"), url.as_str().unwrap_or("")));
            }
            results.push(button(
                "queue-cancel",
                "Cancel remaining downloads",
                "cancel",
                true,
            ));
        }
    } else if view == "history" {
        if let Some(files) = state["history"].as_array() {
            for (index, file) in files.iter().enumerate() {
                let path = file.as_str().unwrap_or("");
                let name = std::path::Path::new(path)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                results.push(json!({"kind":"button","id":format!("history-{index}"),"text":name,"action":{"name":"select_completed","args":{"index":index}}}));
            }
            if files.is_empty() {
                results.push(label("empty-history","Finished downloads and conversions appear here. Select a file to send it to Library or Lab."));
            }
        }
    } else {
        results.extend(take(&[
            "format-label",
            "format",
            "bitrate-label",
            "bitrate",
            "quality-note",
            "folder-label",
            "out",
        ]));
        if view == "downloader" {
            results.extend(take(&["playlist-buttons", "playlist-rows", "buttons"]));
        } else {
            results.extend(take(&["convert-local"]));
            results.push(button("converter-cancel", "Cancel", "cancel", running));
            results.push(button("converter-result", "Check result", "status", true));
        }
    }
    let footer = take(&["completed-label", "completed-file", "handoff-buttons"]);
    let mut settings = take(&[
        "provider-label",
        "providers",
        "check-providers",
        "converter-label",
        "converter",
        "support",
    ]);
    settings.insert(
        0,
        json!({"kind":"heading","id":"provider-heading","text":"Provider settings"}),
    );
    let queued = state["queued_urls"].as_array().map_or(0, Vec::len);
    let left = json!({"kind":"column","id":"feature-cards","children":[
        {"kind":"card","id":"download-feature","children":download},
        {"kind":"card","id":"convert-feature","children":convert},
        {"kind":"card","id":"history-feature","children":[button("history-card","Downloaded files","view_history",true),button("queue-card","Queue / current job","view_queue",true),label("queue-summary",&if running {format!("Job active · {queued} links in this batch")}else{"No active job".into()}),button("queue-result","Check job result","status",true),button("history-folder","Open download folder","open_folder",true)]},
        {"kind":"details","id":"provider-settings","text":"Provider settings","children":settings}
    ]});
    json!({"kind":"workspace","id":"downloader","children":[left,{"kind":"column","id":"results-pane","children":results},{"kind":"card","id":"result-actions","children":footer}]})
}
async fn action(request: &Value, state: &mut Value, job: &mut Option<Job>, message: &mut String) {
    let action = &request["action"];
    let mut name = action["name"].as_str().unwrap_or("");
    let mut selected_urls = None;
    if let Some(view) = name.strip_prefix("view_") {
        if ["downloader", "converter", "history", "queue"].contains(&view) {
            state["view"] = json!(view);
        }
        return;
    }
    if name == "select_completed" {
        if let Some(path) = action["args"]["index"]
            .as_u64()
            .and_then(|i| state["history"].get(i as usize))
            .and_then(Value::as_str)
            .map(str::to_owned)
        {
            state["completed_file"] = json!(path);
        }
        return;
    }
    if let Some(key) = name.strip_prefix("set_") {
        if [
            "urls",
            "out",
            "format",
            "providers",
            "converter",
            "local",
            "bitrate",
            "completed_file",
        ]
        .contains(&key)
        {
            if let Some(value) = action["args"]["value"].as_str() {
                if value.len() <= 16384 {
                    if ["urls", "providers"].contains(&key)
                        && get(state, key).trim() != value.trim()
                    {
                        state["playlist"] = json!([]);
                        state["playlist_page"] = json!(0);
                        *message =
                            "Link changed. Preview the current link before choosing songs.".into();
                        state["preview_changed"] = json!(true);
                    }
                    state[key] = json!(value);
                }
            }
        }
        return;
    }
    if name == "download_selected" {
        let urls: Vec<_> = state["playlist"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["selected"] == true && i["available"] == true)
            .filter_map(|i| i["url"].as_str().map(str::to_owned))
            .collect();
        if urls.is_empty() {
            *job = None;
            *message = "Select at least one available track.".into();
            return;
        }
        selected_urls = Some(urls);
        name = "download";
    }
    if matches!(name, "select_all" | "select_none" | "select_track") {
        if job.as_ref().is_some_and(|j| !j.task.is_finished()) {
            return;
        }
        if let Some(rows) = state["playlist"].as_array_mut() {
            if name == "select_track" {
                if let Some(index) = action["args"]["index"]
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                {
                    if let Some(row) = rows.get_mut(index) {
                        if row["available"] == true {
                            row["selected"] =
                                json!(action["args"]["value"].as_bool().unwrap_or(false));
                        }
                    }
                }
            } else {
                for row in rows {
                    row["selected"] = json!(name == "select_all" && row["available"] == true);
                }
            }
        }
        return;
    }
    if matches!(name, "previous_page" | "next_page") {
        let page = state["playlist_page"].as_u64().unwrap_or(0);
        let pages = state["playlist"]
            .as_array()
            .map_or(0, |r| r.len().saturating_sub(1) / 50) as u64;
        state["playlist_page"] = json!(if name == "previous_page" {
            page.saturating_sub(1)
        } else {
            (page + 1).min(pages)
        });
        return;
    }
    match name {
        "inspect_playlist" if job.as_ref().is_none_or(|j| j.task.is_finished()) => {
            let url = get(state, "urls").trim().to_owned();
            if url.split_whitespace().count() != 1 {
                *message = "Paste one playlist link to preview.".into();
                return;
            }
            let provider = match url::Url::parse(&url)
                .map_err(|e| e.to_string())
                .and_then(|u| {
                    Registry::load(&PathBuf::from(get(state, "providers")))
                        .map_err(|e| e.to_string())
                        .and_then(|r| r.find(&u).cloned().map_err(|e| e.to_string()))
                }) {
                Ok(p) => p,
                Err(e) => {
                    *message = e;
                    return;
                }
            };
            state["playlist"] = json!([]);
            state["playlist_page"] = json!(0);
            state["preview_changed"] = json!(false);
            let listing = Arc::new(Mutex::new(None));
            let providers = get(state, "providers").to_owned();
            let result = listing.clone();
            let status = Arc::new(Mutex::new(
                "Reading playlist — no audio is being downloaded…".into(),
            ));
            let update = status.clone();
            let task = tokio::spawn(async move {
                let message = match crate::provider::process::list(&provider, &url).await {
                    Ok(items) => {
                        let count = items.len();
                        if let Ok(mut slot) = result.lock() {
                            *slot = Some(ListedPlaylist {
                                source: url,
                                providers,
                                items,
                            });
                        }
                        format!("Playlist loaded · {count} tracks. Check the songs you want, then Download selected.")
                    }
                    Err(e) => format!("Cannot preview playlist: {e}"),
                };
                if let Ok(mut slot) = update.lock() {
                    *slot = message;
                }
            });
            *job = Some(Job {
                task,
                status,
                completed: Arc::new(Mutex::new(Vec::new())),
                picker: false,
                listing: Some(listing),
            });
        }
        "inspect_playlist" => *message = "Finish or cancel the current job first.".into(),
        "browse_local" if job.as_ref().is_none_or(|j| j.task.is_finished()) => {
            let completed = Arc::new(Mutex::new(Vec::new()));
            let chosen = completed.clone();
            let status = Arc::new(Mutex::new(
                "Choose an audio file in the file picker…".into(),
            ));
            let update = status.clone();
            let task = tokio::spawn(async move {
                #[cfg(windows)]
                let result = {
                    let mut command = tokio::process::Command::new("powershell.exe");
                    command.args(["-NoProfile","-STA","-Command","Add-Type -AssemblyName System.Windows.Forms; $picker = New-Object System.Windows.Forms.OpenFileDialog; $picker.Filter = 'Audio and video|*.mp3;*.m4a;*.mp4;*.wav;*.flac;*.ogg;*.opus;*.aac;*.webm|All files|*.*'; if ($picker.ShowDialog() -eq 'OK') { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding; [Console]::Write($picker.FileName) }"])
                        .creation_flags(0x08000000).kill_on_drop(true);
                    command
                        .output()
                        .await
                        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
                };
                #[cfg(not(windows))]
                let result: Result<String, std::io::Error> = Err(std::io::Error::other(
                    "Enter the source file path directly on this platform",
                ));
                let message = match result {
                    Ok(path) if !path.is_empty() => {
                        if let Ok(mut files) = chosen.lock() {
                            files.push(path.into());
                        }
                        "Audio selected. Choose a bitrate and Convert local file.".into()
                    }
                    Ok(_) => "File selection canceled.".into(),
                    Err(e) => format!("Cannot select file: {e}"),
                };
                if let Ok(mut value) = update.lock() {
                    *value = message;
                }
            });
            *job = Some(Job {
                task,
                status,
                completed,
                picker: true,
                listing: None,
            });
        }
        "convert_local" if job.as_ref().is_none_or(|j| j.task.is_finished()) => {
            if !["128", "192", "256", "320"].contains(&get(state, "bitrate")) {
                *message = "Choose a supported bitrate.".into();
                return;
            }
            let source = PathBuf::from(get(state, "local"));
            let completed = Arc::new(Mutex::new(Vec::new()));
            let saved = completed.clone();
            let opts = Options {
                completed: None,
                errors: None,
                quiet: true,
                converter: get(state, "converter").into(),
                out: get(state, "out").into(),
                format: if get(state, "format") == "M4A" {
                    Format::M4a
                } else {
                    Format::Mp3
                },
                bitrate: format!("{}k", get(state, "bitrate")),
                json: false,
                force: false,
                dry_run: false,
            };
            let status = Arc::new(Mutex::new("Converting local audio…".into()));
            let update = status.clone();
            let task = tokio::spawn(async move {
                let result = match engine::convert_local(&source, &opts).await {
                    Ok(path) => {
                        if let Ok(mut files) = saved.lock() {
                            files.push(path.clone());
                        }
                        format!("Finished. {}", path.display())
                    }
                    Err(e) => format!("Conversion failed: {e}"),
                };
                if let Ok(mut value) = update.lock() {
                    *value = result;
                }
            });
            *job = Some(Job {
                task,
                status,
                completed,
                picker: false,
                listing: None,
            });
        }
        "convert_local" => *message = "Finish or cancel the current job first.".into(),
        "download" if job.as_ref().is_none_or(|j| j.task.is_finished()) => {
            let urls: Vec<String> = selected_urls.unwrap_or_else(|| {
                get(state, "urls")
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect()
            });
            if urls.is_empty() {
                *message = "Paste an audio link first.".into();
                return;
            }
            state["queued_urls"] = json!(urls);
            let registry = match Registry::load(&PathBuf::from(get(state, "providers"))) {
                Ok(r) if !r.all().is_empty() => r,
                Ok(_) => {
                    *message = "No providers installed in the selected folder.".into();
                    return;
                }
                Err(e) => {
                    *message = e.to_string();
                    return;
                }
            };
            let errors = Arc::new(Mutex::new(Vec::new()));
            let detail = errors.clone();
            let completed = Arc::new(Mutex::new(Vec::new()));
            let opts = Options {
                completed: Some(completed.clone()),
                errors: Some(errors),
                out: get(state, "out").into(),
                format: match get(state, "format") {
                    "M4A" => Format::M4a,
                    "Original" => Format::Keep,
                    _ => Format::Mp3,
                },
                bitrate: format!("{}k", get(state, "bitrate")),
                json: true,
                force: false,
                dry_run: false,
                quiet: true,
                converter: get(state, "converter").into(),
            };
            let status = Arc::new(Mutex::new("Downloading and converting…".into()));
            let update = status.clone();
            let task = tokio::spawn(async move {
                let result = match engine::run(&urls, &opts, &registry).await {
                    Ok(0) => format!("Finished. Files are in {}", opts.out.display()),
                    Ok(n) => format!(
                        "{n} item(s) failed: {}. Completed files are in {}",
                        detail.lock().map(|e| e.join("; ")).unwrap_or_default(),
                        opts.out.display()
                    ),
                    Err(e) => format!("Download stopped: {e}"),
                };
                if let Ok(mut value) = update.lock() {
                    *value = result;
                }
            });
            *job = Some(Job {
                task,
                status,
                completed,
                picker: false,
                listing: None,
            });
            *message = "Downloading and converting…".into();
        }
        "download" => *message = "A download is already running.".into(),
        "cancel" => {
            if let Some(j) = job.take() {
                j.task.abort();
            }
            *message = "Canceled. Completed files were kept.".into();
        }
        "status" => {}
        "check_providers" if job.as_ref().is_none_or(|j| j.task.is_finished()) => {
            let registry = match Registry::load(&PathBuf::from(get(state, "providers"))) {
                Ok(r) => r,
                Err(e) => {
                    *message = e.to_string();
                    return;
                }
            };
            let completed = Arc::new(Mutex::new(Vec::new()));
            // Handshake checks run in the same background job; never hold a host request open.
            let status = Arc::new(Mutex::new("Checking providers…".into()));
            let update = status.clone();
            let task = tokio::spawn(async move {
                let mut lines = Vec::new();
                for p in registry.all() {
                    let result = match crate::provider::process::ping(p).await {
                        Ok(()) => "Ready".into(),
                        Err(e) => e.to_string(),
                    };
                    lines.push(format!("{}: {result}", p.name()));
                }
                if let Ok(mut value) = update.lock() {
                    *value = if lines.is_empty() {
                        "No providers installed.".into()
                    } else {
                        lines.join("\n")
                    };
                }
            });
            *job = Some(Job {
                task,
                status,
                completed,
                picker: false,
                listing: None,
            });
        }
        "check_providers" => *message = "Finish or cancel the current job first.".into(),
        "open_folder" => {
            let path = PathBuf::from(get(state, "out"));
            if !path.is_dir() {
                *message = "The download folder does not exist yet.".into();
                return;
            }
            #[cfg(windows)]
            {
                if let Err(e) = std::process::Command::new("explorer.exe").arg(path).spawn() {
                    *message = format!("Cannot open folder: {e}");
                }
            }
            #[cfg(not(windows))]
            {
                *message = format!("Download folder: {}", path.display());
            }
        }
        _ => {}
    }
}
pub async fn run() -> ExitCode {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut job: Option<Job> = None;
    let mut message = "Ready. Paste a link to begin.".to_string();
    loop {
        let mut bytes = Vec::new();
        match (&mut input)
            .take(MAX_MESSAGE + 1)
            .read_until(b'\n', &mut bytes)
        {
            Ok(0) => break,
            Ok(_) if bytes.len() as u64 <= MAX_MESSAGE => {}
            _ => return ExitCode::FAILURE,
        }
        let request: Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(_) => return ExitCode::FAILURE,
        };
        let Some(id) = request["request_id"].as_u64() else {
            return ExitCode::FAILURE;
        };
        if request["host_api"] != 2 {
            return ExitCode::FAILURE;
        }
        let mut state = request["state"].clone();
        defaults(&mut state);
        let previous = PathBuf::from(get(&state, "completed_file"));
        if !previous.as_os_str().is_empty() {
            remember_completed(&mut state, &previous);
        }
        if let Some(j) = &job {
            take_listing(&mut state, j);
        }

        if let Some(j) = &job {
            if let Ok(files) = j.completed.lock() {
                if j.picker {
                    if let Some(path) = files.last() {
                        state["local"] = json!(path.to_string_lossy());
                    }
                } else {
                    for path in files.iter() {
                        remember_completed(&mut state, path);
                    }
                }
            }
        }
        let mut calls = Vec::new();
        if request["type"] == "render" {
            state["handoff_grants"] = request["grants"].clone();
        }
        if request["type"] == "action" {
            let name = request["action"]["name"].as_str().unwrap_or("");
            if matches!(name, "send_lab" | "send_library") {
                let capability = if name == "send_lab" {
                    "lab.open"
                } else {
                    "library.add_reference"
                };
                let granted = state["handoff_grants"]
                    .as_array()
                    .is_some_and(|g| g.iter().any(|v| v.as_str() == Some(capability)));
                let path = PathBuf::from(get(&state, "completed_file"));
                if !granted {
                    message = "This action needs the compatible AMP Verse host update and its permission grant.".into();
                    job = None;
                } else if path.is_file() {
                    calls.push(json!({"method":if name=="send_lab"{"lab_open"}else{"library_add_reference"},"path":path}));
                } else {
                    message = "The completed file is no longer available at this location.".into();
                    job = None;
                }
            }
            action(&request, &mut state, &mut job, &mut message).await;
        }
        if let Some(j) = &job {
            take_listing(&mut state, j);
        }
        let status = if state["preview_changed"] == true
            && job.as_ref().is_some_and(|j| j.listing.is_some())
        {
            "Link changed. Preview the current link before choosing songs.".into()
        } else {
            job.as_ref()
                .and_then(|j| j.status.lock().ok().map(|s| s.clone()))
                .unwrap_or_else(|| message.clone())
        };
        // Read completion paths after status: observing Finished must expose its file in the same reply.
        if let Some(j) = &job {
            if let Ok(files) = j.completed.lock() {
                if j.picker {
                    if let Some(path) = files.last() {
                        state["local"] = json!(path.to_string_lossy());
                    }
                } else {
                    for path in files.iter() {
                        remember_completed(&mut state, path);
                    }
                }
            }
        }
        let running = job.as_ref().is_some_and(|j| !j.task.is_finished());
        let reply = json!({"request_id":id,"tree":tree(&state,&status,running),"state":state,"calls":calls});
        if writeln!(output, "{reply}")
            .and_then(|_| output.flush())
            .is_err()
        {
            break;
        }
    }
    if let Some(j) = job {
        j.task.abort();
        let _ = j.task.await;
    }
    ExitCode::SUCCESS
}
