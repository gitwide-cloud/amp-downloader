//! Playlist metadata handoff, separate from fetching audio.
use serde_json::{json, Value};

pub fn nodes(state: &Value, running: bool) -> Vec<Value> {
    let ready = state["inspection"]["kind"] == "playlist"
        && state["inspection"]["source"].as_str() == state["urls"].as_str().map(str::trim)
        && state["inspection"]["providers"] == state["providers"];
    vec![
        json!({"kind":"label","id":"playlist-import-help","text":"Paste a playlist link in the link box, then Read playlist. Reading the track list does not download audio. A provider supporting this source must be installed."}),
        json!({"kind":"button","id":"read-playlist","text":"Read playlist","action":if !running {json!({"name":"inspect_source","args":{}})}else{Value::Null}}),
        json!({"kind":"button","id":"create-library-playlist","text":"Build playlist in Library…","action":if ready && state["playlist_names_available"]==true {json!({"name":"import_playlist_library","args":{}})}else{Value::Null}}),
        json!({"kind":"label","id":"playlist-import-guidance","text":if state["playlist_names_available"]!=true {"The AMP Verse host needs the playlist-importer update to build a playlist from these names."} else {"Review Library matches before saving. Use Missing below to select songs you still need; downloads start only when you press Start download. After downloading, Send selected to playlist adds them to your saved list."}}),
    ]
}

pub fn handoff(state: &Value, context: &Value, grants: &Value) -> Result<Value, String> {
    if context["playlist_names_import"] != true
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
    for row in rows {
        let title = row["title"].as_str().unwrap_or("").trim();
        let artist = row["artist"].as_str().unwrap_or("").trim();
        if title.is_empty() || title.len() > 2000 || artist.len() > 1000 {
            return Err("A playlist row has missing or oversized song details.".into());
        }
        let version = row["version"].as_str().unwrap_or("");
        if version.len() > 1000 {
            return Err("Song version details are too long.".into());
        }
        tracks.push(json!({"title":title,"artist":artist,"version":version}));
    }
    let name = state["inspection"]["title"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or("Imported playlist")
        .chars()
        .take(180)
        .collect::<String>();
    let call = json!({"method":"library_playlist_import_names","name":name,"tracks":tracks});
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
            &json!({"playlist_names_import":true}),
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
        assert!(handoff(&state(), &json!({"playlist_names_import":true}), &json!([])).is_err());
        let mut s = state();
        s["urls"] = json!("https://fixture.invalid/changed");
        assert!(handoff(
            &s,
            &json!({"playlist_names_import":true}),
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
    let record = json!({"source":source,"name":state["inspection"]["title"],"rows":state["playlist"],"review_requested":true});
    if let Some(index) = lists.iter().position(|l| l["source"] == source) {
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

pub fn wanted_nodes(state: &Value) -> Vec<Value> {
    let mut out = vec![
        json!({"kind":"label","id":"wanted-help","text":"Missing songs from requested playlist imports. Copy one song to search for it, or use its source link in Downloader. Library ownership is checked again when Library changes."}),
    ];
    for (list, l) in state["wanted_playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .take(50)
    {
        out.push(json!({"kind":"button","id":format!("wanted-remove-list-{list}"),"text":format!("Remove To find list: {}",l["name"].as_str().unwrap_or("Imported playlist")),"action":{"name":"wanted_remove_list","args":{"source":l["source"]}}}));
    }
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
            {"kind":"button","id":format!("{id}-use"),"text":"Open source in Downloader","action":if url.starts_with("https://")||url.starts_with("http://") {json!({"name":"wanted_use_source","args":{"source":l["source"],"row":row}})}else{Value::Null}},
            {"kind":"button","id":format!("{id}-dismiss"),"text":"Found elsewhere / remove","action":{"name":"wanted_dismiss","args":{"source":l["source"],"row":row}}}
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
    if name == "wanted_remove_list" {
        if let Some(source) = args["source"].as_str() {
            if let Some(lists) = state["wanted_playlists"].as_array_mut() {
                lists.retain(|l| l["source"].as_str() != Some(source));
            }
        }
        return true;
    }
    if name == "wanted_page" {
        state["wanted_page"] = json!(args["page"].as_u64().unwrap_or(0));
        return true;
    }
    if !matches!(name, "wanted_use_source" | "wanted_dismiss") {
        return false;
    }
    let Some(list) = args["source"].as_str().and_then(|source| {
        state["wanted_playlists"]
            .as_array()?
            .iter()
            .position(|l| l["source"].as_str() == Some(source))
    }) else {
        return true;
    };
    let Some(row) = args["row"].as_u64().and_then(|v| usize::try_from(v).ok()) else {
        return true;
    };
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
        .and_then(|r| r["url"].as_str())
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(str::to_owned)
    {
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
