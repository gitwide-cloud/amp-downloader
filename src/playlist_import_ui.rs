//! Playlist metadata handoff, separate from fetching audio.
use serde_json::{json, Value};

pub fn nodes(state: &Value, running: bool) -> Vec<Value> {
    let ready = state["inspection"]["kind"] == "playlist"
        && state["inspection"]["source"].as_str() == state["urls"].as_str().map(str::trim)
        && state["inspection"]["providers"] == state["providers"];
    vec![
        json!({"kind":"label","id":"playlist-import-help","text":"Paste a playlist link in the link box, then Read playlist. Reading the track list does not download audio. YouTube and Spotify use the service reader; other sources can use an installed provider."}),
        json!({"kind":"button","id":"read-playlist","text":"Read playlist link","action":if !running && state["playlist_service_available"]==true {json!({"name":"read_service_playlist","args":{}})}else{Value::Null}}),
        json!({"kind":"button","id":"read-provider-playlist","text":"Read with installed provider","action":if !running {json!({"name":"inspect_source","args":{}})}else{Value::Null}}),
        json!({"kind":"button","id":"create-library-playlist","text":"Build playlist in Library…","action":if ready && state["playlist_names_available"]==true {json!({"name":"import_playlist_library","args":{}})}else{Value::Null}}),
        json!({"kind":"label","id":"playlist-import-guidance","text":if state["playlist_names_available"]!=true {"The AMP Verse host needs the playlist-importer update to build a playlist from these names."} else {"Review Library matches before saving. Use Missing below to select songs you still need; downloads start only when you press Start download. After downloading, Send selected to playlist adds them to your saved list."}}),
    ]
}

pub fn handoff(state: &Value, context: &Value, grants: &Value) -> Result<Value, String> {
    if context["playlist_names_import"] != true
        || context["playlist_source_slots"] != true
        || !grants
            .as_array()
            .is_some_and(|g| g.iter().any(|v| v == "library.add_reference"))
    {
        return Err(
            "Update AMP Verse and allow Library handoff before building a playlist.".into(),
        );
    }
    if state["inspection"]["kind"] != "playlist"
        || state["inspection"]["source"].as_str() != state["urls"].as_str().map(str::trim)
        || state["inspection"]["providers"] != state["providers"]
    {
        return Err("Read the current playlist link before building it in Library.".into());
    }
    let rows = state["playlist"]
        .as_array()
        .filter(|r| !r.is_empty() && r.len() <= 1000)
        .ok_or("The playlist needs 1–1000 songs.")?;
    let mut tracks = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let title = row["title"].as_str().unwrap_or("").trim();
        let artist = row["artist"].as_str().unwrap_or("").trim();
        if title.is_empty() || title.len() > 2000 || artist.len() > 1000 {
            return Err("A playlist row has missing or oversized song details.".into());
        }
        let version = row["version"].as_str().unwrap_or("");
        if version.len() > 1000 {
            return Err("Song version details are too long.".into());
        }
        tracks.push(json!({"id":row["id"].as_str().map(str::to_owned).unwrap_or_else(||index.to_string()),"url":row["url"].as_str().unwrap_or(""),"title":title,"artist":artist,"version":version}));
    }
    let name = state["inspection"]["title"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or("Imported playlist")
        .chars()
        .take(180)
        .collect::<String>();
    let call = json!({"method":"library_playlist_import_names","import_id":state["inspection"]["import_id"].as_str().unwrap_or(""),"source_url":state["urls"],"name":name,"tracks":tracks});
    if serde_json::to_vec(&call).map_err(|e| e.to_string())?.len() > 250_000 {
        return Err("Playlist details are too large; import a smaller list.".into());
    }
    Ok(call)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> Value {
        json!({"urls":"https://fixture.invalid/list","providers":"fixture","inspection":{"kind":"playlist","source":"https://fixture.invalid/list","providers":"fixture","title":"My list"},"playlist":[{"artist":"First","title":"Have this","ownership":"have"},{"artist":"Second","title":"Missing this","ownership":"missing","available":false}]})
    }
    #[test]
    fn metadata_handoff_keeps_missing_unavailable_and_order_without_downloading() {
        let call = handoff(
            &state(),
            &json!({"playlist_names_import":true,"playlist_source_slots":true}),
            &json!(["library.add_reference"]),
        )
        .unwrap();
        assert_eq!(call["tracks"].as_array().unwrap().len(), 2);
        assert_eq!(call["tracks"][0]["title"], "Have this");
        assert_eq!(call["tracks"][1]["title"], "Missing this");
        assert!(call.get("paths").is_none());
    }
    #[test]
    fn stale_link_ungranted_and_old_hosts_cannot_handoff() {
        assert!(handoff(&state(), &json!({}), &json!(["library.add_reference"])).is_err());
        assert!(handoff(
            &state(),
            &json!({"playlist_names_import":true,"playlist_source_slots":true}),
            &json!([])
        )
        .is_err());
        let mut s = state();
        s["urls"] = json!("https://fixture.invalid/changed");
        assert!(handoff(
            &s,
            &json!({"playlist_names_import":true,"playlist_source_slots":true}),
            &json!(["library.add_reference"])
        )
        .is_err());
    }
}

/// Retain the wanted list independently of the current download URL.
/// This records a requested review, not confirmation that Library saved it.
pub fn remember(state: &mut Value) -> Result<(), String> {
    let source = state["urls"].as_str().unwrap_or("").trim().to_string();
    let mut lists = state["wanted_playlists"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let import_id = state["inspection"]["import_id"].as_str().unwrap_or(&source);
    let record = json!({"id":import_id,"source":source,"name":state["inspection"]["title"],"rows":state["playlist"],"review_requested":true});
    if let Some(index) = lists.iter().position(|l| l["id"] == import_id) {
        lists[index] = record;
    } else {
        lists.push(record);
    }
    if lists.len() > 50 {
        return Err(
            "Remove a saved To find list before importing another (50 lists saved).".into(),
        );
    }
    let proposed = json!(lists);
    if serde_json::to_vec(&proposed)
        .map_err(|e| e.to_string())?
        .len()
        > 200_000
    {
        return Err(
            "Saved To find lists are full. Remove a finished list before importing another.".into(),
        );
    }
    let mut candidate = state.clone();
    candidate["wanted_playlists"] = proposed.clone();
    if serde_json::to_vec(&candidate)
        .map_err(|e| e.to_string())?
        .len()
        > 600_000
    {
        return Err(
            "Downloader history is full. Remove a saved To find list before importing another."
                .into(),
        );
    }
    state["wanted_playlists"] = proposed;
    Ok(())
}

/// Versions picked in AMP Verse playlists that the Library doesn't have:
/// each with its search to copy. AMP Verse clears one once it's imported.
pub fn version_request_nodes(state: &Value) -> Vec<Value> {
    let requests: Vec<&Value> = state["version_requests"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["search"].as_str().is_some_and(|s| !s.trim().is_empty()))
        .take(50)
        .collect();
    if requests.is_empty() {
        return Vec::new();
    }
    let mut out = vec![
        json!({"kind":"label","id":"version-requests-help","text":format!(
            "Versions picked in your playlists ({}). Copy a search, find the song, then download it here. Once it's imported, switch the playlist to it with Switch version.",
            requests.len()
        )}),
    ];
    for (i, r) in requests.iter().enumerate() {
        let search = r["search"].as_str().unwrap_or("");
        let id = format!("version-request-{i}");
        out.push(json!({"kind":"card","id":id,"children":[
            {"kind":"label","id":format!("{id}-title"),"text":search},
            {"kind":"copy_text","id":format!("{id}-copy"),"text":"Copy search","value":search}
        ]}));
    }
    out
}

pub fn wanted_nodes(state: &Value) -> Vec<Value> {
    let mut out = version_request_nodes(state);
    out.push(
        json!({"kind":"label","id":"wanted-help","text":"Missing songs from requested playlist imports. Copy one song to search for it, or use its source link in Downloader. Library ownership is checked again when Library changes."}),
    );
    for (list, l) in state["wanted_playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .take(50)
    {
        let source = l["id"]
            .as_str()
            .unwrap_or(l["source"].as_str().unwrap_or(""));
        if state["discard_delivery_confirm"] == source {
            out.push(json!({"kind":"label","id":format!("discard-info-{list}"),"text":"Keep downloaded audio and discard this list's pending deliveries? Its missing positions will stay unresolved."}));
            out.push(json!({"kind":"button","id":format!("discard-confirm-{list}"),"text":"Keep files; discard pending deliveries","action":{"name":"discard_playlist_delivery","args":{"source":source}}}));
            out.push(json!({"kind":"button","id":format!("discard-cancel-{list}"),"text":"Cancel","action":{"name":"cancel_discard_delivery","args":{}}}));
        } else {
            out.push(json!({"kind":"button","id":format!("discard-open-{list}"),"text":format!("Resolve stuck delivery: {}",l["name"].as_str().unwrap_or("Imported playlist")),"action":{"name":"ask_discard_delivery","args":{"source":source}}}));
        }
        out.push(json!({"kind":"button","id":format!("wanted-remove-list-{list}"),"text":format!("Remove To find list: {}",l["name"].as_str().unwrap_or("Imported playlist")),"action":{"name":"wanted_remove_list","args":{"source":l["id"].as_str().unwrap_or(l["source"].as_str().unwrap_or(""))}}}));
    }
    out.push(json!({"kind":"button","id":"wanted-retry-delivery","text":"Retry Library handoff","action":{"name":"retry_playlist_delivery","args":{}}}));
    let page = state["wanted_page"].as_u64().unwrap_or(0) as usize;
    let rows: Vec<_> = state["wanted_playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .flat_map(|(list, l)| {
            l["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .filter(|(_, r)| r["ownership"] != "have" && r["dismissed"] != true)
                .map(move |(row, r)| (list, row, l, r))
        })
        .collect();
    let page = page.min(rows.len().saturating_sub(1) / 20);
    let all = rows
        .iter()
        .map(|(_, _, _, r)| crate::name_match::Index::display(&crate::ownership::name(r)))
        .collect::<Vec<_>>()
        .join("\n");
    out.push(json!({"kind":"copy_text","id":"wanted-copy-all","text":"Copy all missing songs","value":all}));
    for (list, row, l, r) in rows.iter().skip(page * 20).take(20) {
        let id = format!("wanted-{list}-{row}");
        let title = crate::name_match::Index::display(&crate::ownership::name(r));
        let url = r["url"].as_str().unwrap_or("");
        out.push(json!({"kind":"card","id":id,"children":[
            {"kind":"label","id":format!("{id}-title"),"text":format!("{} · {} · {}",title,l["name"].as_str().unwrap_or("Imported playlist"),r["ownership"].as_str().unwrap_or("Library not checked"))},
            {"kind":"copy_text","id":format!("{id}-copy"),"text":"Copy song","value":title},
            {"kind":"text_input","id":format!("{id}-link"),"text":"Paste a download link for this song","value":r["download_link"].as_str().unwrap_or(""),"action":{"name":"wanted_set_link","args":{"source":l["id"].as_str().unwrap_or(l["source"].as_str().unwrap_or("")),"row":row}}},
            {"kind":"button","id":format!("{id}-pasted"),"text":"Use pasted link","action":{"name":"wanted_use_link","args":{"source":l["id"].as_str().unwrap_or(l["source"].as_str().unwrap_or("")),"row":row}}},

            {"kind":"button","id":format!("{id}-use"),"text":"Open source in Downloader","action":if url.starts_with("https://")||url.starts_with("http://") {json!({"name":"wanted_use_source","args":{"source":l["id"].as_str().unwrap_or(l["source"].as_str().unwrap_or("")),"row":row}})}else{Value::Null}},
            {"kind":"button","id":format!("{id}-dismiss"),"text":"Found elsewhere / remove","action":{"name":"wanted_dismiss","args":{"source":l["id"].as_str().unwrap_or(l["source"].as_str().unwrap_or("")),"row":row}}}
        ]}));
    }
    if rows.is_empty() {
        out.push(json!({"kind":"label","id":"wanted-empty","text":"No missing songs from a requested import. Open Playlist importer to read a playlist first."}));
    }
    out.push(json!({"kind":"row","id":"wanted-pages","children":[
        {"kind":"button","id":"wanted-previous","text":"Previous","action":if page>0 {json!({"name":"wanted_page","args":{"page":page-1}})}else{Value::Null}},
        {"kind":"button","id":"wanted-next","text":"Next","action":if (page+1)*20<rows.len() {json!({"name":"wanted_page","args":{"page":page+1}})}else{Value::Null}}
    ]}));
    out
}

pub fn action(state: &mut Value, name: &str, args: &Value) -> bool {
    if name == "ask_discard_delivery" {
        state["discard_delivery_confirm"] = args["source"].clone();
        return true;
    }
    if name == "cancel_discard_delivery" || name == "discard_playlist_delivery" {
        state["discard_delivery_confirm"] = Value::Null;
        return true;
    }

    if name == "wanted_remove_list" {
        if let Some(source) = args["source"].as_str() {
            if let Some(lists) = state["wanted_playlists"].as_array_mut() {
                lists.retain(|l| l["id"].as_str().or(l["source"].as_str()) != Some(source));
            }
        }
        return true;
    }
    if name == "wanted_page" {
        state["wanted_page"] = json!(args["page"].as_u64().unwrap_or(0));
        return true;
    }
    if !matches!(
        name,
        "wanted_set_link" | "wanted_use_link" | "wanted_use_source" | "wanted_dismiss"
    ) {
        return false;
    }
    let link_value = args["value"]
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .take(2049)
        .collect::<String>();
    let args = if name == "wanted_set_link" {
        &args["args"]
    } else {
        args
    };
    let Some(list) = args["source"].as_str().and_then(|source| {
        state["wanted_playlists"]
            .as_array()?
            .iter()
            .position(|l| l["id"].as_str().or(l["source"].as_str()) == Some(source))
    }) else {
        return true;
    };
    let Some(row) = args["row"].as_u64().and_then(|v| usize::try_from(v).ok()) else {
        return true;
    };
    if name == "wanted_set_link" {
        if link_value.len() <= 2048 {
            if let Some(r) = state["wanted_playlists"]
                .get_mut(list)
                .and_then(|l| l["rows"].get_mut(row))
            {
                r["download_link"] = json!(link_value);
            }
        }
        return true;
    }
    if name == "wanted_dismiss" {
        if let Some(r) = state["wanted_playlists"]
            .get_mut(list)
            .and_then(|l| l["rows"].get_mut(row))
        {
            r["dismissed"] = json!(true);
        }
    } else if let Some(url) = state["wanted_playlists"]
        .get(list)
        .and_then(|l| l["rows"].get(row))
        .and_then(|r| {
            if name == "wanted_use_link" {
                r["download_link"].as_str()
            } else {
                r["url"].as_str()
            }
        })
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(str::to_owned)
    {
        state["pending_playlist_binding"] = json!({"import_id":state["wanted_playlists"][list]["id"],"row_id":state["wanted_playlists"][list]["rows"][row]["id"].as_str().map(str::to_owned).unwrap_or_else(||row.to_string()),"url":url});
        state["urls"] = json!(url);
        state["playlist"] = json!([]);
        state["inspection"] = Value::Null;
        state["view"] = json!("downloader");
    }
    true
}

#[cfg(test)]
mod wanted_tests {
    use super::*;
    #[test]
    fn version_requests_show_their_search_to_copy() {
        let state = json!({"version_requests":[
            {"id":"a","search":"Band - Song (Official Music Video)"},
            {"id":"b","search":"  "}
        ]});
        let nodes = wanted_nodes(&state);
        let text = serde_json::to_string(&nodes).unwrap();
        assert!(text.contains("Versions picked in your playlists (1)"));
        assert!(text.contains("\"value\":\"Band - Song (Official Music Video)\""));
        assert!(wanted_nodes(&json!({}))
            .iter()
            .all(|n| n["id"] != "version-requests-help"));
    }

    #[test]
    fn wanted_list_survives_source_change_and_copies_only_one_song() {
        let mut state = json!({"urls":"https://fixture.invalid/list","inspection":{"title":"Friday"},"playlist":[{"title":"Wanted","artist":"One","ownership":"missing","url":"https://fixture.invalid/song"},{"title":"Owned","artist":"Two","ownership":"have"}]});
        remember(&mut state).unwrap();
        state["urls"] = json!("https://fixture.invalid/another");
        state["playlist"] = json!([]);
        let restored: Value = serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
        let nodes = wanted_nodes(&restored);
        let card = nodes.iter().find(|n| n["id"] == "wanted-0-0").unwrap();
        let copied = card["children"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["kind"] == "copy_text")
            .unwrap();
        assert_eq!(copied["value"], "One - Wanted");
        assert!(!nodes.iter().any(|n| n["id"] == "wanted-0-1"));
        action(
            &mut state,
            "wanted_use_source",
            &json!({"source":"https://fixture.invalid/list","row":0}),
        );
        assert_eq!(state["urls"], "https://fixture.invalid/song");
        assert_eq!(state["view"], "downloader");
        assert!(state["inspection"].is_null());
    }
}

#[cfg(test)]
mod retention_tests {
    use super::*;
    #[test]
    fn removing_a_saved_list_reclaims_storage() {
        let mut state = json!({"urls":"https://fixture.invalid/list","inspection":{"title":"List"},"playlist":[{"title":"Song","version":"Clean","artist":"Artist"}]});
        remember(&mut state).unwrap();
        let bytes = serde_json::to_vec(&state).unwrap().len();
        action(
            &mut state,
            "wanted_remove_list",
            &json!({"source":"https://fixture.invalid/list"}),
        );
        assert!(state["wanted_playlists"].as_array().unwrap().is_empty());
        assert!(serde_json::to_vec(&state).unwrap().len() < bytes);
        remember(&mut state).unwrap();
        assert_eq!(state["wanted_playlists"][0]["rows"][0]["version"], "Clean");
    }
}

#[cfg(test)]
mod framing_tests {
    use super::*;
    fn count(n: &Value) -> usize {
        1 + n["children"]
            .as_array()
            .into_iter()
            .flatten()
            .map(count)
            .sum::<usize>()
    }
    #[test]
    fn restored_large_ledger_renders_bounded_recovery_controls() {
        let lists:Vec<_>=(0..925).map(|i|json!({"name":"List","source":format!("https://fixture.invalid/{i}"),"rows":[{"title":"Song","artist":"Artist","ownership":"missing"}]})).collect();
        let mut state = json!({"wanted_playlists":lists});
        let nodes = wanted_nodes(&state);
        assert!(nodes.iter().map(count).sum::<usize>() < 300);
        action(
            &mut state,
            "wanted_remove_list",
            &json!({"source":"https://fixture.invalid/0"}),
        );
        action(
            &mut state,
            "wanted_remove_list",
            &json!({"source":"https://fixture.invalid/1"}),
        );
        assert_eq!(
            state["wanted_playlists"][0]["source"],
            "https://fixture.invalid/2"
        );
    }
}

/// Send one completed bound row per host exchange. Only a real Library receipt
/// acknowledges it; the in-memory sent set resets after restart for safe retry.
pub fn next_completion(
    state: &Value,
    receipts: &Value,
    sent: &std::collections::BTreeSet<String>,
) -> Option<(String, Value)> {
    for record in state["transfers"].as_array().into_iter().flatten() {
        for completed in record["completions"].as_array().into_iter().flatten() {
            let b = &completed["binding"];
            let key = format!(
                "{}\n{}\n{}",
                b["import_id"].as_str().unwrap_or(""),
                b["row_id"].as_str().unwrap_or(""),
                completed["path"].as_str().unwrap_or("")
            );
            let acknowledged = receipts.as_array().into_iter().flatten().any(|r| {
                r["id"] == b["import_id"]
                    && r["filled"]
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|id| id == &b["row_id"]))
            });
            if sent.contains(&key) && !acknowledged {
                return None;
            }
        }
    }
    for record in state["transfers"].as_array().into_iter().flatten() {
        for completed in record["completions"].as_array().into_iter().flatten() {
            let b = &completed["binding"];
            let (Some(import), Some(row), Some(path)) = (
                b["import_id"].as_str(),
                b["row_id"].as_str(),
                completed["path"].as_str(),
            ) else {
                continue;
            };
            if import.is_empty() || row.is_empty() || path.is_empty() {
                continue;
            }
            let key = format!("{import}\n{row}\n{path}");
            let filled = receipts.as_array().into_iter().flatten().any(|r| {
                r["id"] == import
                    && r["filled"]
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|v| v == row))
            });
            if !filled && !sent.contains(&key) {
                return Some((
                    key,
                    json!({"method":"library_playlist_fill","import_id":import,"row_id":row,"path":path}),
                ));
            }
        }
    }
    None
}

pub fn bindings(state: &Value, urls: &[String]) -> Vec<super::transfers::Binding> {
    if urls.len() == 1 {
        if let Ok(bound) = serde_json::from_value::<super::transfers::Binding>(
            state["pending_playlist_binding"].clone(),
        ) {
            if bound.url == urls[0] {
                return vec![bound];
            }
        }
    }
    let Some(import) = state["inspection"]["import_id"].as_str() else {
        return Vec::new();
    };
    let Some(list) = state["wanted_playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| l["id"] == import)
    else {
        return Vec::new();
    };
    list["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let url = r["url"].as_str()?;
            let row = r["id"].as_str()?;
            urls.iter()
                .any(|u| u == url)
                .then(|| super::transfers::Binding {
                    import_id: import.into(),
                    row_id: row.into(),
                    url: url.into(),
                })
        })
        .collect()
}

/// Apply only the result of the explicitly requested source read. Late results
/// cannot replace another link, and restarts do not re-apply the same result.
pub fn service_result(state: &mut Value, context: &Value) {
    let result = &context["playlist_source_result"];
    let Some(id) = result["import_id"].as_str() else {
        return;
    };
    if state["applied_service_result"] == id {
        return;
    }
    state["applied_service_result"] = json!(id);
    if result["source"] != state["service_reading"]
        || result["source"].as_str() != state["urls"].as_str().map(str::trim)
        || result["kind"] != "playlist"
    {
        return;
    }
    let Some(items) = result["items"]
        .as_array()
        .filter(|r| !r.is_empty() && r.len() <= 1000)
    else {
        return;
    };
    state["playlist"] = json!(items
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut row = r.clone();
            row["id"] = json!(i.to_string());
            row["selected"] = json!(false);
            row
        })
        .collect::<Vec<_>>());
    let mut summary = result.clone();
    if let Some(object) = summary.as_object_mut() {
        object.remove("items");
    }
    summary["providers"] = state["providers"].clone();
    summary["quality"] = json!("Track list only — no service audio downloaded");
    state["inspection"] = summary;
    state["view"] = json!("importer");
    state["playlist_page"] = json!(0);
    state["preview_changed"] = json!(false);
}

#[cfg(test)]
mod completion_tests {
    use super::*;
    #[test]
    fn exact_completion_waits_for_receipt_and_skips_malformed_restored_rows() {
        let state = json!({"transfers":[{"completions":[{}, {"path":"song.mp3","binding":{"import_id":"import","row_id":"second","url":"https://example.invalid/song"}}]}]});
        let mut sent = std::collections::BTreeSet::new();
        let (key, call) = next_completion(&state, &json!([]), &sent).unwrap();
        assert_eq!(call["row_id"], "second");
        sent.insert(key);
        assert!(next_completion(&state, &json!([]), &sent).is_none());
        assert!(next_completion(
            &state,
            &json!([{"id":"import","filled":["second"]}]),
            &std::collections::BTreeSet::new()
        )
        .is_none());
    }
    #[test]
    fn service_result_is_consumed_once_and_cannot_replace_a_new_link() {
        let context = json!({"playlist_source_result":{"import_id":"new","source":"https://example.invalid/list","kind":"playlist","title":"List","items":[{"artist":"Artist","title":"Song"}]}});
        let mut state = json!({"urls":"https://example.invalid/list","service_reading":"https://example.invalid/list"});
        service_result(&mut state, &context);
        assert_eq!(state["playlist"][0]["id"], "0");
        state["playlist"][0]["selected"] = json!(true);
        service_result(&mut state, &context);
        assert_eq!(state["playlist"][0]["selected"], true);
        let mut changed = json!({"urls":"https://example.invalid/other","service_reading":"https://example.invalid/list"});
        service_result(&mut changed, &context);
        assert!(changed["playlist"].is_null());
    }
}
