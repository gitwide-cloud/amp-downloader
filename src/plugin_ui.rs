//! AMP Verse API-2 user interface. The host owns all widgets and styling.
use crate::provider::Registry;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Read, Write},
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, Mutex},
};
use tokio::task::JoinHandle;
#[path = "playlist_import_ui.rs"]
mod playlist_import;
#[path = "provider_package_ui.rs"]
mod provider_packages;
#[path = "plugin_queue.rs"]
mod transfers;
static OUTPUT: std::sync::OnceLock<Mutex<std::io::Stdout>> = std::sync::OnceLock::new();
fn send(value: &Value) -> bool {
    OUTPUT
        .get_or_init(|| Mutex::new(std::io::stdout()))
        .lock()
        .ok()
        .is_some_and(|mut out| writeln!(out, "{value}").and_then(|_| out.flush()).is_ok())
}
fn notify() {
    let _ = send(&json!({"event":"invalidate"}));
}

const MAX_MESSAGE: u64 = 1024 * 1024;
struct ListedPlaylist {
    source: String,
    providers: String,
    items: Vec<crate::provider::process::PlaylistItem>,
    summary: Value,
}
struct Job {
    task: JoinHandle<()>,
    status: Arc<Mutex<String>>,
    completed: Arc<Mutex<Vec<PathBuf>>>,
    picker: bool,
    listing: Option<Arc<Mutex<Option<ListedPlaylist>>>>,
    done: Arc<std::sync::atomic::AtomicBool>,
}
impl Job {
    fn running(&self) -> bool {
        !self.done.load(std::sync::atomic::Ordering::Acquire) && !self.task.is_finished()
    }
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
            if state["history_selected"] != true {
                state["completed_file"] = value;
            }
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
                    let single = result.summary["kind"] == "song";
                    state["playlist"] = json!(result.items.into_iter().enumerate().map(|(row,i)|json!({"id":row.to_string(),"title":i.title,"url":i.url,"artist":i.artist,"version":i.version,"available":i.available,"quality":i.quality,"duration":i.duration,"selected":single && i.available})).collect::<Vec<_>>());
                    let mut summary = result.summary;
                    summary["import_id"] = json!(format!(
                        "import-{}-{}",
                        std::process::id(),
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |t| t.as_nanos())
                    ));
                    if let Some(object) = summary.as_object_mut() {
                        object.remove("items");
                    }
                    state["inspection"] = summary;
                    state["playlist_page"] = json!(0);
                    state["preview_changed"] = json!(false);
                } else {
                    state["preview_changed"] = json!(true);
                }
            }
        }
    }
}
fn card(id: &str, children: Vec<Value>) -> Value {
    json!({"kind":"card","id":id,"children":children})
}
fn icon(
    id: &str,
    text: &str,
    symbol: &str,
    action: &str,
    args: Value,
    named: bool,
    enabled: bool,
) -> Value {
    json!({"kind":"icon_button","id":id,"text":text,"value":{"icon":symbol,"label":named},"action":if enabled{json!({"name":action,"args":args})}else{Value::Null}})
}
fn options(state: &Value, prefix: &str) -> Vec<Value> {
    vec![
        label(&format!("{prefix}-format-label"), "Save as"),
        json!({"kind":"select","id":format!("{prefix}-format"),"value":get(state,"format"),"options":["MP3","M4A","Original"],"action":{"name":"set_format","args":{}}}),
        label(&format!("{prefix}-bitrate-label"), "Output bitrate (kbps)"),
        json!({"kind":"select","id":format!("{prefix}-bitrate"),"value":get(state,"bitrate"),"options":["128","192","256","320"],"action":{"name":"set_bitrate","args":{}}}),
        label(
            &format!("{prefix}-quality-note"),
            "Higher output bitrate cannot improve source quality.",
        ),
        label(
            &format!("{prefix}-folder-label"),
            "Download / conversion location",
        ),
        input(&format!("{prefix}-out"), "set_out", get(state, "out")),
    ]
}
fn progress(record: Option<&Value>, id: &str) -> Value {
    let value = record
        .map(|r| {
            let total = r["total"].as_u64().unwrap_or(1).max(1);
            let done = r["done"].as_u64().unwrap_or(0);
            if total == 1
                && matches!(
                    r["phase"].as_str(),
                    Some("Downloading" | "Converting" | "Canceling")
                )
            {
                Value::Null
            } else {
                json!((done as f64 / total as f64).clamp(0., 1.))
            }
        })
        .unwrap_or(json!(0.));
    let text = record
        .map(|r| {
            format!(
                "{} · {} / {} songs",
                if r["phase"] == "Failed" && r["files"].as_array().is_some_and(|f| !f.is_empty()) {
                    "Completed with errors"
                } else {
                    r["phase"].as_str().unwrap_or("Ready")
                },
                r["done"],
                r["total"]
            )
        })
        .unwrap_or_else(|| "Ready".into());
    json!({"kind":"column","id":format!("{id}-status"),"children":[label(&format!("{id}-label"),&text),{"kind":"progress","id":id,"value":value}]})
}
fn playback_actions(state: &Value, prefix: &str, args: &Value, ready: bool) -> Value {
    let granted = |cap: &str| {
        state["handoff_grants"]
            .as_array()
            .is_some_and(|items| items.iter().any(|v| v == cap))
    };
    let action = |id: &str, label: &str, name: &str, enabled: bool| {
        json!({
            "kind":"button","id":format!("{prefix}-{id}"),"text":label,
            "action":if enabled {json!({"name":name,"args":args})} else {Value::Null}
        })
    };
    json!({"kind":"row","id":format!("{prefix}-playback"),"children":[
        action("preview","Preview","preview_file",ready && granted("preview.play")),
        action("stop","Stop preview","stop_preview",granted("preview.play")),
        action("player","Send to Player","send_player",ready && granted("player.play_file"))
    ]})
}

fn file_actions(prefix: &str, job: Option<u64>, has_file: bool) -> Value {
    let args = job.map(|id| json!({"job":id})).unwrap_or(json!({}));
    json!({"kind":"row","id":format!("{prefix}-file-actions"),"children":[
        icon(&format!("{prefix}-folder"),"Open output folder in file explorer","folder","open_folder",args.clone(),false,true),
        icon(&format!("{prefix}-library"),"Library","library","send_library",args.clone(),true,has_file),
        icon(&format!("{prefix}-lab"),"Send to Lab","lab","send_lab",args,true,has_file)
    ]})
}
fn completed_choices(state: &Value, prefix: &str, job: Option<u64>, files: &[Value]) -> Value {
    let checked = state["completed_checks"].as_array();
    let is_checked = |file: &Value| checked.is_some_and(|rows| rows.contains(file));
    let count = files.iter().filter(|f| is_checked(f)).count();
    let mut args = job
        .map(|id| json!({"job":id}))
        .unwrap_or(json!({"history":true}));
    args["selected_only"] = json!(true);
    let mut children = vec![
        label(
            &format!("{prefix}-count"),
            &format!("{} downloaded files · {count} selected", files.len()),
        ),
        label(
            &format!("{prefix}-names-note"),
            "File names shown below. Song details may still need metadata review.",
        ),
        json!({"kind":"row","id":format!("{prefix}-select-actions"),"children":[
            {"kind":"button","id":format!("{prefix}-select-all"),"text":"Select all files","action":{"name":"select_completed_files","args":{"job":job,"all":true}}},
            {"kind":"button","id":format!("{prefix}-select-none"),"text":"Clear selection","action":{"name":"select_completed_files","args":{"job":job,"all":false}}}]}),
    ];
    let page = (state["completed_page"].as_u64().unwrap_or(0) as usize)
        .min(files.len().saturating_sub(1) / 50);
    children.push(json!({"kind":"row","id":format!("{prefix}-pages"),"children":[
        {"kind":"button","id":format!("{prefix}-previous"),"text":"Previous files","action":if page>0 {json!({"name":"completed_page","args":{"page":page-1}})}else{Value::Null}},
        {"kind":"button","id":format!("{prefix}-next"),"text":"Next files","action":if (page+1)*50<files.len() {json!({"name":"completed_page","args":{"page":page+1}})}else{Value::Null}}
    ]}));
    for (index, file) in files.iter().enumerate().skip(page * 50).take(50) {
        let path = file.as_str().unwrap_or("");
        let filename = std::path::Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        children.push(json!({"kind":"toggle","id":format!("{prefix}-file-{index}"),"text":filename,"value":is_checked(file),"action":{"name":"check_completed_file","args":{"file":path}}}));
    }
    children.push(json!({"kind":"button","id":format!("{prefix}-playlist"),"text":"Send selected to playlist…","action":if count>0 && state["playlist_import_available"]==true {json!({"name":"send_playlist","args":args.clone()})}else{Value::Null}}));
    if state["playlist_import_available"] != true {
        children.push(label(
            &format!("{prefix}-playlist-unavailable"),
            "Playlist import needs the updated AMP Verse host.",
        ));
    }
    children.push(playback_actions(state, prefix, &args, count == 1));
    children.push(json!({"kind":"row","id":format!("{prefix}-selected-actions"),"children":[
        icon(&format!("{prefix}-folder"),"Open output folder","folder","open_folder",args.clone(),false,true),
        icon(&format!("{prefix}-library"),"Send selected to Library","library","send_library",args.clone(),true,count>0),
        icon(&format!("{prefix}-lab"),"Send selected to Lab","lab","send_lab",args,true,count==1)]}));
    if count > 1 {
        children.push(label(
            &format!("{prefix}-lab-hint"),
            "Select one file to open in Lab.",
        ));
    }
    card(&format!("{prefix}-completed"), children)
}
fn preview_row(index: usize, item: &Value, library: &crate::ownership::LibraryCheck) -> Vec<Value> {
    let mut body = Vec::new();
    let owned = item["ownership"].as_str();
    let badge = match owned {
        Some("have") => "Have it · ",
        Some("maybe") => "Might have · ",
        Some("missing") => "Don't have · ",
        _ => "",
    };
    body.push(json!({"kind":if owned.is_some(){"ownership_toggle"}else{"toggle"},"id":format!("playlist-{index}"),"text":format!("{badge}{} · {}{}",item["title"].as_str().unwrap_or("Untitled"),item["artist"].as_str().unwrap_or(""),if item["available"]==false{" (unavailable)"}else{""}),"value":if owned.is_some(){json!({"status":owned,"selected":item["selected"]==true})}else{json!(item["selected"]==true)},"action":if item["available"]==true{json!({"name":"select_track","args":{"index":index}})}else{Value::Null}}));
    if matches!(owned, Some("have" | "maybe")) {
        let mut expand = button(
            &format!("match-{index}"),
            if item["match_expanded"] == true {
                "Hide Library match"
            } else {
                "Show Library match"
            },
            "expand_match",
            true,
        );
        expand["action"]["args"] = json!({"index":index});
        body.push(expand);
        if item["match_expanded"] == true {
            if let Some(indexer) = &library.index {
                for (n, matched) in indexer
                    .find(&crate::ownership::name(item))
                    .matches
                    .iter()
                    .enumerate()
                {
                    body.push(label(
                        &format!("matched-{index}-{n}"),
                        &format!(
                            "{} - {}{} · {}",
                            matched.artist,
                            matched.title,
                            if matched.version.is_empty() {
                                String::new()
                            } else {
                                format!(" ({})", matched.version)
                            },
                            matched.filename
                        ),
                    ));
                }
            }
        }
    }
    body
}
fn tree(
    state: &Value,
    status: &str,
    running: bool,
    library: &crate::ownership::LibraryCheck,
) -> Value {
    let view = get(state, "view");
    let records = state["transfers"].as_array().cloned().unwrap_or_default();
    let active = records
        .iter()
        .filter(|r| {
            matches!(
                r["phase"].as_str(),
                Some("Queued" | "Downloading" | "Converting" | "Canceling")
            )
        })
        .count();
    let done = records.iter().filter(|r| r["phase"] == "Finished").count();
    let source = if view == "converter" {
        get(state, "local")
    } else {
        get(state, "urls").trim()
    };
    let belongs = |r: &&Value| view == "queue" || r["spec"]["source"].as_str() == Some(source);
    let selected = records
        .iter()
        .find(|r| {
            belongs(r)
                && matches!(
                    r["phase"].as_str(),
                    Some("Downloading" | "Converting" | "Canceling")
                )
        })
        .or_else(|| {
            state["selected_job"]
                .as_u64()
                .and_then(|id| records.iter().find(|r| r["id"].as_u64() == Some(id)))
                .filter(belongs)
        })
        .or_else(|| records.iter().rev().find(|r| belongs(r)));
    let entry = json!({"kind":"input_actions","id":"url-entry","children":[input("urls","set_urls",get(state,"urls")),icon("clear-url","Clear URL","close","clear_url",json!({}),false,true),icon("confirm-url",if view=="importer" {"Read playlist"}else{"Inspect URL"},"check","inspect_source",json!({}),false,true)]});
    let mut downloader = vec![feature_button(
        "download-card",
        "Downloader",
        "view_downloader",
        !matches!(
            view,
            "importer" | "wanted" | "converter" | "queue" | "history" | "settings"
        ),
    )];
    let mut importer = vec![feature_button(
        "playlist-import-card",
        "Playlist importer",
        "view_importer",
        view == "importer",
    )];
    if view == "importer" {
        importer.push(entry);
    } else {
        downloader.push(entry);
    }
    let left = json!({"kind":"column","id":"feature-cards","children":[
        card("download-feature",downloader),
        card("playlist-import-feature",importer),
        card("wanted-feature",vec![feature_button("wanted-card","To find","view_wanted",view=="wanted")]),
        card("convert-feature",vec![feature_button("converter-card","Converter","view_converter",view=="converter"),button("browse-local","Choose local file…","browse_local",!running)]),
        card("queue-feature",vec![feature_button("queue-card","Queue","view_queue",view=="queue"),label("queue-summary",&format!("{active} queued / active · {done} finished"))]),
        card("history-feature",vec![feature_button("history-card","Downloaded files","view_history",view=="history"),label("history-summary",&format!("{} files",state["history"].as_array().map_or(0,Vec::len)))]),
        card("settings-feature",vec![feature_button("settings-card","Provider settings","view_settings",view=="settings")])
    ]});
    let mut results = vec![
        json!({"kind":"heading","id":"results-title","text":match view{"importer"=>"Playlist importer","wanted"=>"To find","converter"=>"Convert audio","queue"=>"Queue","history"=>"Downloaded files","settings"=>"Provider settings",_=>"Download library"}}),
        label(
            "status",
            if view == "queue" {
                "Each queued process keeps its own settings and output folder."
            } else if view == "history" {
                "Choose a completed file to send to Library or Lab."
            } else {
                status
            },
        ),
    ];
    if view == "importer" {
        results.extend(playlist_import::nodes(state, running));
    }
    match view {
        "wanted" => results.extend(playlist_import::wanted_nodes(state)),
        "settings" => {
            results.extend(vec![
                label("provider-label", "Provider folder"),
                input("providers", "set_providers", get(state, "providers")),
                button(
                    "check-providers",
                    "Check providers",
                    "check_providers",
                    !running,
                ),
            ]);
            results.extend(provider_packages::nodes(state));
            results.extend(vec![
                label("converter-label", "Audio converter"),
                input("converter", "set_converter", get(state, "converter")),
            ]);
        }
        "converter" => {
            let mut body = vec![
                label("local-label", "Source file"),
                input("local", "set_local", get(state, "local")),
            ];
            body.extend(options(state, "convert"));
            body.push(button(
                "convert-local",
                "Start conversion",
                "convert_local",
                !get(state, "local").is_empty(),
            ));
            results.push(card("conversion-options", body));
        }
        "history" => {
            let files = state["history"].as_array().cloned().unwrap_or_default();
            results.push(completed_choices(state, "history", None, &files));
            if state["history"].as_array().is_none_or(Vec::is_empty) {
                results.push(label(
                    "empty-history",
                    "Completed downloads and conversions appear here.",
                ));
            }
        }
        "queue" => {
            results.push(button(
                "cancel-all",
                "Cancel all downloads",
                "cancel_all",
                active > 0,
            ));
            results.push(button(
                "clear-finished",
                "Clear finished jobs",
                "clear_finished",
                true,
            ));
            if records.is_empty() {
                results.push(label(
                    "empty-queue",
                    "Nothing queued. Inspect a link or choose a local file.",
                ));
            }
            for record in &records {
                let id = record["id"].as_u64().unwrap_or(0);
                let prefix = format!("job-{id}");
                let pending = matches!(
                    record["phase"].as_str(),
                    Some("Queued" | "Downloading" | "Converting" | "Canceling")
                );
                let mut body = vec![
                    json!({"kind":"heading","id":format!("{prefix}-title"),"text":record["spec"]["title"]}),
                    label(
                        &format!("{prefix}-detail"),
                        &if pending {
                            record["detail"].as_str().unwrap_or("").to_owned()
                        } else {
                            format!(
                                "{} files ready · {} could not be downloaded",
                                record["files"].as_array().map_or(0, Vec::len),
                                record["failed"].as_u64().unwrap_or(0)
                            )
                        },
                    ),
                    label(
                        &format!("{prefix}-out"),
                        record["spec"]["out"].as_str().unwrap_or(""),
                    ),
                    progress(Some(record), &format!("{prefix}-progress")),
                ];
                let expanded = state["selected_job"].as_u64() == Some(id);
                if expanded && !pending && record["failed"].as_u64().unwrap_or(0) > 0 {
                    let mut failures = Vec::new();
                    for (n, failure) in record["failures"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                        .take(50)
                    {
                        let title = state["playlist"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .find(|r| r["url"] == failure["url"])
                            .and_then(|r| r["title"].as_str())
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("Song {}", failure["song"]));
                        failures.push(label(
                            &format!("{prefix}-failure-{n}"),
                            &format!("{title}: could not download"),
                        ));
                        failures.push(json!({"kind":"details","id":format!("{prefix}-failure-detail-{n}"),"text":"Technical details","children":[label(&format!("{prefix}-failure-url-{n}"),failure["url"].as_str().unwrap_or("")),label(&format!("{prefix}-failure-message-{n}"),failure["message"].as_str().unwrap_or(""))]}));
                    }
                    if failures.is_empty() {
                        failures.push(label(
                            &format!("{prefix}-error-log"),
                            record["detail"].as_str().unwrap_or(""),
                        ));
                    }
                    body.push(json!({"kind":"details","id":format!("{prefix}-errors"),"text":"Download problems — details","children":failures}));
                }
                if let Some(files) = record["files"].as_array().filter(|f| !f.is_empty()) {
                    if expanded {
                        body.push(completed_choices(state, &prefix, Some(id), files));
                    } else {
                        body.push(icon(
                            &format!("{prefix}-folder"),
                            "Open output folder",
                            "folder",
                            "open_folder",
                            json!({"job":id}),
                            false,
                            true,
                        ));
                        body.push(json!({"kind":"button","id":format!("{prefix}-show-files"),"text":"Select downloaded files…","action":{"name":"show_completed_job","args":{"job":id}}}));
                    }
                }
                body.push(json!({"kind":"button","id":format!("{prefix}-control"),"text":if pending{"Cancel download"}else{"Queue again"},"action":{"name":if pending{"cancel_job"}else{"retry_job"},"args":{"job":id}}}));
                if !pending {
                    body.push(json!({"kind":"button","id":format!("{prefix}-remove"),"text":"Remove from queue","action":{"name":"remove_job","args":{"job":id}}}));
                }
                results.push(card(&prefix, body));
            }
        }
        _ => {
            let inspected = state["inspection"].is_object()
                && state["inspection"]["source"].as_str() == Some(get(state, "urls").trim())
                && state["inspection"]["providers"].as_str() == Some(get(state, "providers"));
            if !inspected {
                results.push(card("empty-source",vec![label("empty-source-hint","Paste one song or playlist link on the left, then click the check mark to inspect it.")]));
            } else {
                let info = &state["inspection"];
                let items = state["playlist"].as_array().cloned().unwrap_or_default();
                let chosen = items
                    .iter()
                    .filter(|i| i["selected"] == true && i["available"] == true)
                    .count();
                let mut body = vec![
                    json!({"kind":"row","id":"source-heading","children":[{"kind":"image","id":"source-artwork","value":info["artwork"]},{"kind":"column","id":"source-text","children":[{"kind":"heading","id":"source-title","text":info["title"]},label("source-artist",info["artist"].as_str().filter(|s|!s.is_empty()).unwrap_or("Artist not listed")),label("source-kind",if info["kind"]=="playlist"{"Playlist"}else{"Song"})]}]}),
                    label(
                        "source-quality",
                        &format!(
                            "Source quality: {}",
                            info["quality"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .unwrap_or("Not supplied")
                        ),
                    ),
                ];
                body.extend(options(state, "download"));
                if info["kind"] == "playlist" {
                    let filter = if library.index.is_some() {
                        get(state, "ownership_filter")
                    } else {
                        "all"
                    };
                    let visible_count = items
                        .iter()
                        .filter(|r| {
                            filter.is_empty()
                                || filter == "all"
                                || r["ownership"].as_str() == Some(filter)
                        })
                        .count();
                    let page = (state["playlist_page"].as_u64().unwrap_or(0) as usize)
                        .min(visible_count.saturating_sub(1) / 50);
                    if library.index.is_some() {
                        let have = items.iter().filter(|r| r["ownership"] == "have").count();
                        let maybe = items.iter().filter(|r| r["ownership"] == "maybe").count();
                        let missing = items.iter().filter(|r| r["ownership"] == "missing").count();
                        body.push(label(
                            "ownership-counts",
                            &format!("{have} have · {maybe} might have · {missing} missing"),
                        ));
                        body.push(json!({"kind":"row","id":"ownership-filters","children":[button("owned-all","All","filter_all",true),button("owned-missing","Missing","filter_missing",true),button("owned-maybe","Might have","filter_maybe",true),button("owned-have","Have","filter_have",true)]}));
                        body.push(json!({"kind":"row","id":"ownership-actions","children":[button("select-missing","Select missing only","select_missing",!running),{"kind":"copy_text","id":"copy-missing","text":"Copy missing list","value":crate::ownership::missing_text(state)}]}));
                    } else {
                        body.push(label("ownership-unavailable", "Library check unavailable"));
                    }
                    body.push(label(
                        "playlist-count",
                        &format!("{} songs · {chosen} selected", items.len()),
                    ));
                    body.push(json!({"kind":"row","id":"selection-actions","children":[button("select-all","Select all","select_all",!running),button("select-none","Clear selection","select_none",!running),button("previous-page","Previous","previous_page",page>0),button("next-page","Next","next_page",(page+1)*50<visible_count)]}));
                    let visible = items
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| {
                            filter.is_empty()
                                || filter == "all"
                                || r["ownership"].as_str() == Some(filter)
                        })
                        .collect::<Vec<_>>();
                    let page = page.min(visible.len().saturating_sub(1) / 50);
                    for (index, item) in visible.into_iter().skip(page * 50).take(50) {
                        body.extend(preview_row(index, item, library));
                    }
                } else if let Some(item) = items.first() {
                    if library.index.is_none() {
                        body.push(label("ownership-unavailable", "Library check unavailable"));
                    }
                    body.extend(preview_row(0, item, library));
                }
                results.push(card("inspected-source", body));
            }
        }
    }
    let file = if view == "history" {
        get(state, "completed_file")
    } else {
        selected
            .and_then(|r| r["files"].as_array())
            .and_then(|files| {
                files
                    .iter()
                    .find(|p| p.as_str() == Some(get(state, "completed_file")))
                    .or_else(|| files.last())
            })
            .and_then(Value::as_str)
            .unwrap_or("")
    };
    let mut actions = file_actions(
        "result",
        if view == "history" {
            None
        } else {
            selected.and_then(|r| r["id"].as_u64())
        },
        !file.is_empty(),
    );
    if view == "history" && !file.is_empty() {
        actions["children"][0]["action"]["args"]["file"] = json!(file);
    }
    let footer = if matches!(view, "wanted" | "queue" | "settings" | "history") {
        json!({"kind":"spacer","id":"result-actions","value":0})
    } else {
        let mut node = card(
            "result-actions",
            vec![
                if view.is_empty() || view == "downloader" {
                    let inspected = state["inspection"].is_object()
                        && state["inspection"]["source"].as_str() == Some(source)
                        && state["inspection"]["providers"].as_str()
                            == Some(get(state, "providers"));
                    let chosen = state["playlist"].as_array().is_some_and(|rows| {
                        rows.iter()
                            .any(|r| r["selected"] == true && r["available"] == true)
                    });
                    button(
                        "download",
                        "Start download",
                        "start_download",
                        inspected && chosen && !running,
                    )
                } else {
                    json!({"kind":"spacer","id":"download-placeholder","value":0})
                },
                label("download-feedback", status),
                progress(selected, "transfer-progress"),
                label(
                    "transfer-detail",
                    selected
                        .and_then(|r| r["detail"].as_str())
                        .unwrap_or("Choose songs, then Start download."),
                ),
                label(
                    "completed-file",
                    &if file.is_empty() {
                        "No completed file for this source".into()
                    } else {
                        format!(
                            "Selected file: {}",
                            std::path::Path::new(file)
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                        )
                    },
                ),
                playback_actions(
                    state,
                    "result",
                    &json!({"job":selected.and_then(|r| r["id"].as_u64()),"file":file}),
                    !file.is_empty(),
                ),
                actions,
            ],
        );
        node["value"] = json!(282);
        node
    };
    json!({"kind":"workspace","id":"downloader","children":[left,{"kind":"column","id":"results-pane","children":results},footer]})
}
async fn action(
    request: &Value,
    state: &mut Value,
    job: &mut Option<Job>,
    queue: &transfers::Queue,
    message: &mut String,
) {
    let action = &request["action"];
    let name = action["name"].as_str().unwrap_or("");
    if name == "inspect_source" && job.as_ref().is_some_and(|j| j.listing.is_some()) {
        if let Some(old) = job.take() {
            old.task.abort();
        }
    }
    if name == "completed_page" {
        state["completed_page"] = json!(action["args"]["page"].as_u64().unwrap_or(0));
        return;
    }
    if name == "show_completed_job" {
        state["selected_job"] = action["args"]["job"].clone();
        state["completed_page"] = json!(0);
        return;
    }
    if name == "check_completed_file" || name == "select_completed_files" {
        if !state["completed_checks"].is_array() {
            state["completed_checks"] = json!([]);
        }
        let mut checks = state["completed_checks"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if name == "check_completed_file" {
            let file = &action["args"]["args"]["file"];
            if file.is_string() {
                checks.retain(|f| f != file);
                if action["args"]["value"] == true {
                    checks.push(file.clone());
                }
            }
        } else {
            let records = queue.snapshot();
            let files = action["args"]["job"]
                .as_u64()
                .and_then(|id| {
                    records
                        .as_array()?
                        .iter()
                        .find(|r| r["id"].as_u64() == Some(id))
                })
                .and_then(|r| r["files"].as_array())
                .or_else(|| state["history"].as_array());
            if let Some(files) = files {
                for file in files {
                    checks.retain(|f| f != file);
                    if action["args"]["all"] == true {
                        checks.push(file.clone());
                    }
                }
            }
        }
        state["completed_checks"] = json!(checks);
        return;
    }
    if name == "cancel_all" {
        queue.cancel_all();
        *message = "Downloads canceled. Completed files kept.".into();
        return;
    }
    if name == "remove_job" {
        if let Some(id) = action["args"]["job"].as_u64() {
            queue.remove(id);
        }
        return;
    }
    if let Some(filter) = name.strip_prefix("filter_") {
        if ["all", "missing", "maybe", "have"].contains(&filter) {
            state["ownership_filter"] = json!(filter);
            state["playlist_page"] = json!(0);
        }
        return;
    }
    if name == "expand_match" {
        if let Some(index) = action["args"]["index"].as_u64() {
            if let Some(row) = state["playlist"]
                .as_array_mut()
                .and_then(|r| r.get_mut(index as usize))
            {
                row["match_expanded"] = json!(row["match_expanded"] != true);
            }
        }
        return;
    }
    if name == "clear_url" {
        state["urls"] = json!("");
        state["playlist"] = json!([]);
        state["inspection"] = Value::Null;
        if state["view"] != "importer" {
            state["view"] = json!("downloader");
        }
        if job.as_ref().is_some_and(|j| j.listing.is_some()) {
            if let Some(old) = job.take() {
                old.task.abort();
            }
        }
        *message = "Paste a song or playlist link, then click the check mark.".into();
        return;
    }
    if name == "cancel_job" {
        if let Some(id) = action["args"]["job"].as_u64() {
            queue.cancel(id);
        }
        return;
    }
    if name == "clear_finished" {
        queue.clear_finished();
        return;
    }
    if name == "retry_job" {
        let snapshot = queue.snapshot();
        if let Some(record) = snapshot
            .as_array()
            .and_then(|a| a.iter().find(|r| r["id"] == action["args"]["job"]))
        {
            match serde_json::from_value::<transfers::Spec>(record["spec"].clone())
                .map_err(|e| e.to_string())
                .and_then(|spec| queue.enqueue(spec))
            {
                Ok(id) => {
                    state["selected_job"] = json!(id);
                    state["history_selected"] = json!(false);
                    *message = "Job queued again. Existing files will be kept.".into();
                }
                Err(error) => *message = error,
            }
        }
        return;
    }
    if matches!(
        name,
        "start_download" | "download" | "download_selected" | "convert_local"
    ) {
        if !["128", "192", "256", "320"].contains(&get(state, "bitrate")) {
            *message = "Choose a supported bitrate.".into();
            return;
        }
        let mut urls = Vec::new();
        let local = if name == "convert_local" {
            Some(PathBuf::from(get(state, "local")))
        } else {
            None
        };
        if name == "start_download"
            && (state["inspection"]["source"].as_str() != Some(get(state, "urls").trim())
                || state["inspection"]["providers"].as_str() != Some(get(state, "providers")))
        {
            *message = "Inspect this link before downloading.".into();
            return;
        }
        if name == "download" {
            urls = get(state, "urls")
                .split_whitespace()
                .map(str::to_owned)
                .collect();
        } else if local.is_none() {
            urls = state["playlist"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|i| i["selected"] == true && i["available"] == true)
                .filter_map(|i| i["url"].as_str().map(str::to_owned))
                .collect();
        }
        if local.is_none() && urls.is_empty() {
            *message = "Select at least one available song.".into();
            return;
        }
        let title = if let Some(path) = &local {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            state["inspection"]["title"]
                .as_str()
                .filter(|t| !t.is_empty())
                .unwrap_or("Audio download")
                .to_owned()
        };
        let bindings = if local.is_none() {
            playlist_import::bindings(state, &urls)
        } else {
            Vec::new()
        };
        let spec = transfers::Spec {
            bindings,
            title,
            source: if local.is_some() {
                get(state, "local").into()
            } else {
                get(state, "urls").trim().into()
            },
            urls,
            local,
            out: get(state, "out").into(),
            providers: get(state, "providers").into(),
            converter: get(state, "converter").into(),
            format: get(state, "format").into(),
            bitrate: get(state, "bitrate").into(),
        };
        match queue.enqueue(spec) {
            Ok(id) => {
                state["selected_job"] = json!(id);
                state["history_selected"] = json!(false);
                if let Some(old) = job.take() {
                    old.task.abort();
                }
                state["view"] = json!("queue");
                *message = "Download queued. Progress and any errors appear below.".into();
            }
            Err(error) => *message = error,
        }
        return;
    }
    if let Some(view) = name.strip_prefix("view_") {
        if [
            "downloader",
            "importer",
            "wanted",
            "converter",
            "history",
            "queue",
            "settings",
        ]
        .contains(&view)
        {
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
            state["history_selected"] = json!(true);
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
                        state["inspection"] = Value::Null;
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
    if matches!(
        name,
        "select_all" | "select_none" | "select_track" | "select_missing"
    ) {
        if job.as_ref().is_some_and(|j| j.running()) {
            return;
        }
        if let Some(rows) = state["playlist"].as_array_mut() {
            if name == "select_track" {
                if let Some(index) = action["args"]["args"]["index"]
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                {
                    if let Some(row) = rows.get_mut(index) {
                        if row["available"] == true {
                            row["selected"] =
                                json!(action["args"]["value"].as_bool().unwrap_or(false));
                            row["selection_manual"] = json!(true);
                        }
                    }
                }
            } else {
                for row in rows {
                    row["selected"] = json!(
                        (name == "select_all"
                            || name == "select_missing" && row["ownership"] == "missing")
                            && row["available"] == true
                    );
                    row["selection_manual"] = json!(true);
                }
            }
        }
        return;
    }
    if matches!(name, "previous_page" | "next_page") {
        let page = state["playlist_page"].as_u64().unwrap_or(0);
        let filter = get(state, "ownership_filter");
        let pages = state["playlist"].as_array().map_or(0, |rows| {
            rows.iter()
                .filter(|r| {
                    filter.is_empty() || filter == "all" || r["ownership"].as_str() == Some(filter)
                })
                .count()
                .saturating_sub(1)
                / 50
        }) as u64;
        state["playlist_page"] = json!(if name == "previous_page" {
            page.saturating_sub(1)
        } else {
            (page + 1).min(pages)
        });
        return;
    }
    match name {
        "inspect_source" | "inspect_playlist" if job.as_ref().is_none_or(|j| !j.running()) => {
            if state["view"] != "importer" {
                state["view"] = json!("downloader");
            }
            let legacy = name == "inspect_playlist";
            let url = get(state, "urls").trim().to_owned();
            if url.split_whitespace().count() != 1 {
                *message = "Paste one song or playlist link, then inspect it.".into();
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
            state["inspection"] = Value::Null;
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
            let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let finished = done.clone();
            let task = tokio::spawn(async move {
                let inspected = if legacy {
                    crate::provider::process::list(&provider, &url)
                        .await
                        .map(|items| json!({"kind":"playlist","title":"Playlist","items":items}))
                } else {
                    crate::provider::process::inspect(&provider, &url).await
                };
                let message = match inspected {
                    Ok(mut summary) => {
                        let items =
                            serde_json::from_value(summary["items"].take()).unwrap_or_default();
                        summary["source"] = json!(url);
                        summary["providers"] = json!(providers);
                        let count = summary["kind"] == "song";
                        if let Ok(mut slot) = result.lock() {
                            *slot = Some(ListedPlaylist {
                                source: url,
                                providers,
                                items,
                                summary,
                            });
                        }
                        if count {
                            "Song ready. Choose quality and location, then Start download.".into()
                        } else {
                            "Playlist loaded. Select songs, then Start download.".into()
                        }
                    }
                    Err(error) => format!("Cannot inspect source: {error}"),
                };
                if let Ok(mut slot) = update.lock() {
                    *slot = message;
                }
                finished.store(true, std::sync::atomic::Ordering::Release);
                notify();
            });
            *job = Some(Job {
                task,
                status,
                completed: Arc::new(Mutex::new(Vec::new())),
                picker: false,
                listing: Some(listing),
                done,
            });
        }
        "inspect_source" | "inspect_playlist" => {
            *message = "Finish or cancel the current job first.".into()
        }
        "browse_local" if job.as_ref().is_none_or(|j| !j.running()) => {
            state["view"] = json!("converter");
            let completed = Arc::new(Mutex::new(Vec::new()));
            let chosen = completed.clone();
            let status = Arc::new(Mutex::new(
                "Choose an audio file in the file picker…".into(),
            ));
            let update = status.clone();
            let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let finished = done.clone();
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
                finished.store(true, std::sync::atomic::Ordering::Release);
                notify();
            });
            *job = Some(Job {
                task,
                status,
                completed,
                picker: true,
                listing: None,
                done,
            });
        }
        "cancel" => {
            if let Some(j) = job.take() {
                j.task.abort();
            }
            *message = "Canceled. Completed files were kept.".into();
        }
        "status" => {}
        "check_providers" if job.as_ref().is_none_or(|j| !j.running()) => {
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
            let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let finished = done.clone();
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
                finished.store(true, std::sync::atomic::Ordering::Release);
                notify();
            });
            *job = Some(Job {
                task,
                status,
                completed,
                picker: false,
                listing: None,
                done,
            });
        }
        "check_providers" => *message = "Finish or cancel the current job first.".into(),
        "open_folder" => {
            let snapshot = queue.snapshot();
            let selected = action["args"]["job"].as_u64().and_then(|id| {
                snapshot
                    .as_array()
                    .and_then(|a| a.iter().find(|r| r["id"].as_u64() == Some(id)))
            });
            let path = if let Some(file) = action["args"]["file"].as_str() {
                let file = PathBuf::from(file);
                if !file.is_file() {
                    *message = "The selected file is no longer available.".into();
                    return;
                }
                file.parent()
                    .unwrap_or(std::path::Path::new("."))
                    .to_owned()
            } else {
                PathBuf::from(
                    selected
                        .and_then(|r| r["spec"]["out"].as_str())
                        .unwrap_or(get(state, "out")),
                )
            };
            if !path.is_dir() {
                *message = "The download folder does not exist yet.".into();
                return;
            }
            #[cfg(windows)]
            {
                if let Err(e) = std::process::Command::new("explorer.exe")
                    .arg(path.to_string_lossy().replace('/', "\\"))
                    .spawn()
                {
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
    let mut queue: Option<transfers::Queue> = None;
    let mut library = crate::ownership::LibraryCheck::default();
    let mut job: Option<Job> = None;
    let mut provider_packages = provider_packages::Manager::default();
    let mut message = "Ready. Paste a link to begin.".to_string();
    let mut sent_completions = std::collections::BTreeSet::new();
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
        provider_packages.apply(&mut state);
        library.update(&request["context"]);
        let transfers = queue.get_or_insert_with(|| transfers::Queue::restore(&state["transfers"]));
        transfers.acknowledge_imports(&library.receipts);
        state["transfers"] = transfers.snapshot();
        for path in transfers.completed() {
            remember_completed(&mut state, &path);
        }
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
        // Versions picked in AMP Verse playlists that the Library lacks.
        state["version_requests"] = match request["context"]["download_requests"].as_array() {
            Some(list) => json!(list.iter().take(200).cloned().collect::<Vec<_>>()),
            None => json!([]),
        };
        state["playlist_import_available"] = json!(request["context"]["playlist_import"] == true);
        state["playlist_names_available"] = json!(
            request["context"]["playlist_names_import"] == true
                && request["context"]["playlist_source_slots"] == true
        );
        state["playlist_service_available"] =
            json!(request["context"]["playlist_service_reader"] == true);
        playlist_import::service_result(&mut state, &request["context"]);
        let mut calls = Vec::new();
        if request["type"] == "render" {
            state["handoff_grants"] = request["grants"].clone();
        }
        if request["type"] == "action" {
            let name = request["action"]["name"].as_str().unwrap_or("");
            if name == "discard_playlist_delivery" {
                if let Some(import) = request["action"]["args"]["source"].as_str() {
                    transfers.discard_deliveries(import);
                    sent_completions.clear();
                    message =
                        "Pending playlist deliveries discarded. Downloaded files were kept.".into();
                }
            }
            if name == "read_service_playlist" {
                if request["context"]["playlist_service_reader"] == true
                    && state["handoff_grants"]
                        .as_array()
                        .is_some_and(|g| g.iter().any(|v| v == "library.add_reference"))
                {
                    let url = get(&state, "urls").trim().to_string();
                    if !url.is_empty() && url.len() <= 2048 {
                        state["service_reading"] = json!(url);
                        calls.push(json!({"method":"library_playlist_read","url":url}));
                        message =
                            "Choose service access in AMP Verse to read this playlist.".into();
                    } else {
                        message = "Paste one playlist link first.".into();
                    }
                } else {
                    message =
                        "Update AMP Verse and allow Library access to use the service reader."
                            .into();
                }
            }
            if name == "import_playlist_library" {
                match playlist_import::handoff(
                    &state,
                    &request["context"],
                    &state["handoff_grants"],
                ) {
                    Ok(call) => match playlist_import::remember(&mut state) {
                        Ok(()) => {
                            calls.push(call);
                            message =
                                "Review the matches in Library, then create your playlist.".into();
                        }
                        Err(error) => message = error,
                    },
                    Err(error) => message = error,
                }
            }
            if name == "stop_preview"
                && state["handoff_grants"]
                    .as_array()
                    .is_some_and(|g| g.iter().any(|v| v == "preview.play"))
            {
                calls.push(json!({"method":"preview_stop"}));
            }
            if matches!(
                name,
                "send_lab" | "send_library" | "send_playlist" | "preview_file" | "send_player"
            ) {
                let capability = if name == "preview_file" {
                    "preview.play"
                } else if name == "send_player" {
                    "player.play_file"
                } else if name == "send_lab" {
                    "lab.open"
                } else {
                    "library.add_reference"
                };
                let granted = state["handoff_grants"]
                    .as_array()
                    .is_some_and(|g| g.iter().any(|v| v.as_str() == Some(capability)));
                let snapshot = transfers.snapshot();
                let selected = request["action"]["args"]["job"].as_u64().and_then(|id| {
                    snapshot
                        .as_array()
                        .and_then(|a| a.iter().find(|r| r["id"].as_u64() == Some(id)))
                });
                let mut files = selected
                    .and_then(|r| r["files"].as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(PathBuf::from)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_else(|| vec![PathBuf::from(get(&state, "completed_file"))]);
                if request["action"]["args"]["history"] == true {
                    files = state["history"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(PathBuf::from)
                        .collect();
                }
                if request["action"]["args"]["selected_only"] == true {
                    files.retain(|file| {
                        state["completed_checks"]
                            .as_array()
                            .is_some_and(|rows| rows.iter().any(|p| p.as_str() == file.to_str()))
                    });
                }
                if name == "send_playlist" && request["context"]["playlist_import"] != true {
                    message = "Playlist import needs the updated AMP Verse host.".into();
                } else if !granted {
                    message="This action needs the compatible AMP Verse host update and its permission grant.".into();
                } else if files.is_empty() || files.iter().any(|p| !p.is_file()) {
                    message = "No completed file is available for this job.".into();
                } else if matches!(name, "preview_file" | "send_player") {
                    let args = &request["action"]["args"];
                    let path = if args["job"].is_u64() && selected.is_none() {
                        None
                    } else if args["selected_only"] == true {
                        files.first().filter(|_| files.len() == 1)
                    } else {
                        args["file"].as_str().and_then(|expected| {
                            files
                                .iter()
                                .find(|path| path.as_path() == std::path::Path::new(expected))
                        })
                    };
                    if let Some(path) = path {
                        calls.push(json!({"method":if name == "preview_file" {"preview_play"} else {"player_play_file"},"path":path}));
                    } else {
                        message = "Select one downloaded song.".into();
                    }
                } else if name == "send_playlist" {
                    let title = selected
                        .and_then(|r| r["spec"]["title"].as_str())
                        .unwrap_or("Downloaded songs")
                        .chars()
                        .take(180)
                        .collect::<String>();
                    calls.push(
                        json!({"method":"library_playlist_import","paths":files,"name":title}),
                    );
                } else if name == "send_lab"
                    && request["action"]["args"]["selected_only"] == true
                    && files.len() != 1
                {
                    message = "Select one downloaded file to open in Lab.".into();
                } else if name == "send_library"
                    && (selected.is_some() || request["action"]["args"]["history"] == true)
                {
                    calls.push(json!({"method":"library_add_references","paths":files}));
                } else {
                    let selected_path = PathBuf::from(get(&state, "completed_file"));
                    if let Some(path) = files
                        .iter()
                        .find(|p| **p == selected_path)
                        .or_else(|| files.last())
                    {
                        calls.push(json!({"method":if name=="send_lab"{"lab_open"}else{"library_add_reference"},"path":path}));
                    }
                }
            }
            let active_transfers = transfers.snapshot().as_array().is_some_and(|rows| {
                rows.iter().any(|row| {
                    matches!(
                        row["phase"].as_str(),
                        Some("Queued" | "Downloading" | "Converting" | "Canceling")
                    )
                })
            });
            if playlist_import::action(&mut state, name, &request["action"]["args"]) {
                message = "To find updated.".into();
            } else if provider_packages::Manager::handles(name) {
                provider_packages.action(
                    &request["action"],
                    &mut state,
                    !active_transfers && job.as_ref().is_none_or(|j| !j.running()),
                );
            } else if provider_packages.installing()
                && !name.starts_with("view_")
                && name != "status"
            {
                message = "Wait for provider installation to finish.".into();
            } else {
                action(&request, &mut state, &mut job, transfers, &mut message).await;
            }
        }
        if let Some(j) = &job {
            take_listing(&mut state, j);
        }
        let status = if request["type"] == "action"
            && (request["action"]["name"] == "import_playlist_library"
                || request["action"]["name"]
                    .as_str()
                    .is_some_and(|n| n.starts_with("wanted_")))
        {
            message.clone()
        } else if state["preview_changed"] == true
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
        state["transfers"] = transfers.snapshot();
        for path in transfers.completed() {
            remember_completed(&mut state, &path);
        }
        provider_packages.apply(&mut state);
        state["provider_install_blocked"] = json!(
            job.as_ref().is_some_and(|j| j.running())
                || transfers
                    .snapshot()
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|row| matches!(
                        row["phase"].as_str(),
                        Some("Queued" | "Downloading" | "Converting" | "Canceling")
                    )))
        );
        let running = job.as_ref().is_some_and(|j| j.running()) || provider_packages.installing();
        state["inspecting"] = json!(running);
        library.apply(&mut state);
        if request["type"] == "action" && request["action"]["name"] == "retry_playlist_delivery" {
            sent_completions.clear();
        }
        if request["type"] == "action"
            && calls.is_empty()
            && request["context"]["playlist_source_slots"] == true
            && state["handoff_grants"]
                .as_array()
                .is_some_and(|g| g.iter().any(|v| v == "library.add_reference"))
        {
            if let Some((key, call)) =
                playlist_import::next_completion(&state, &library.receipts, &sent_completions)
            {
                sent_completions.insert(key);
                calls.push(call);
            }
        }
        let reply = json!({"request_id":id,"tree":tree(&state,&status,running,&library),"state":state,"calls":calls});
        if !send(&reply) {
            break;
        }
    }
    if let Some(j) = job {
        j.task.abort();
        let _ = j.task.await;
    }
    ExitCode::SUCCESS
}
