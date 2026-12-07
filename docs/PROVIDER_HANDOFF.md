# AMP Downloader — adding another source

For an installable ZIP, manual JSON authoring, or a prompt to hand to another AI,
use [the provider ZIP guide](PROVIDER_ZIP_GUIDE.md). That file is embedded in the
desktop Downloader and exported by **Save provider guide (.md)**. The remaining
sections here also cover the separate Android APK service contract.

Checkpoint: 2026-12-06. This document describes the current code, not a promise that every source or phone workflow is qualified.

## What to extend

A **provider** resolves a pasted URL and fetches its audio. It lives outside the Rust engine. A desktop provider is a directory containing a manifest and a subprocess adapter. An Android provider is an installed APK service speaking Messenger IPC. They can implement the same source, but Windows executables do not run on Android.

The existing graphical add-on owns source selection, output format, bitrate, conversion and completed-file actions. A new source should not add networking, credentials or source-specific identifiers to `src/engine.rs`, `src/main.rs`, or the AMP Verse base app. Do not add Cargo dependencies for a provider. Add/remove a desktop provider by copying/removing its directory; no engine rebuild is needed.

Do not confuse these two interfaces:

- `plugin/plugin.json` and `src/plugin_ui.rs`: AMP Verse host API-2, which renders this downloader's GUI.
- `provider.json` and `src/provider/process.rs`: downloader-to-provider protocol, which actually resolves/fetches audio.

## Desktop folder and manifest

Use the exact **Provider folder** shown by the Downloader screen. Each immediate child directory is one provider. Put installation staging files and backups outside that folder; otherwise they can be discovered as additional providers.

```text
providers/
  sample-source/
    provider.json
    main.py
    optional-provider-tool.exe
```

```json
{
  "name": "sample-source",
  "description": "Audio from the selected source",
  "hosts": ["audio.example.invalid", "*.audio.example.invalid"],
  "path_prefixes": ["/track/"],
  "run": ["C:/Path/To/python.exe", "main.py"],
  "timeout_secs": 180
}
```

`name` is a unique ASCII alphanumeric/underscore/hyphen identifier, at most 80 characters. Manifests are at most 64 KiB. Timeout range is 1–3600 seconds. `path_prefixes` is optional. Include the bare host explicitly when also accepting subdomains. Use `hosts: ["*"]` only for a genuine catch-all; any provider containing `*` is placed after specific providers, then names sort alphabetically. First matching provider wins. A selected provider's failure is reported; the engine does not silently try another.

The adapter's working directory is its own directory. `run` is argv, not a shell command: avoid command-string interpolation. Prefer an explicit verified runtime path for a portable installation.

## Desktop wire protocol

One JSON request on stdin, one JSON response on stdout, then exit. Each verb gets a fresh process; do not rely on in-memory state between resolve and fetch. Progress/logs must not contaminate stdout. stderr is bounded to 64 KiB; stdout to 1 MiB.

Handshake:

```json
{"verb":"ping"}
{"ok":true}
```

Resolution must provide a stable identity and the **actual fetched container**. It should not download the full audio.

```json
{"verb":"resolve","url":"https://audio.example.invalid/track/123"}
{"ok":true,"id":"123","title":"Song title","artist":"Artist","container":"m4a"}
```

Fetch writes only the supplied new absolute output path. Stream bytes, close/flush the file, then report success. Do not re-encode, choose a destination filename, move user files or alter the library. Core owns MP3/M4A conversion.

```json
{"verb":"fetch","url":"https://audio.example.invalid/track/123","id":"123","out":"C:/Temporary/work/source.m4a"}
{"ok":true}
```

A normal reported failure:

```json
{"ok":false,"error":"The requested audio is unavailable"}
```

Success requires exit status zero, `ok:true`, and (for fetch) a nonempty regular output file. A missing file, zero-byte file, malformed JSON or nonzero exit fails that URL. Other batch items continue. The timeout covers stdin delivery, output collection and process termination. Windows currently kills the direct child only; adapters must bound/terminate their own subprocesses. Do not claim grandchildren are covered by core cancellation.

Use `provider-examples/direct-audio/main.py` as a small working example. `amp-downloader new sample-source` creates an intentionally unimplemented scaffold. Replace its resolve/fetch operations rather than reporting fake success.

## Optional desktop playlist listing

The desktop GUI now has Preview playlist, paged checkboxes, Select all, Clear selection and Download selected. Preview does not fetch audio. All tracks start unchecked; unavailable rows remain visible and cannot be selected. Only checked individual URLs enter the batch downloader.

An optional provider request is `{"verb":"list","url":"https://audio.example.invalid/playlist/123"}`. Reply with `{"ok":true,"items":[{"title":"First track","artist":"Artist","url":"https://audio.example.invalid/track/1","available":true}]}`. Use `available:false` and an empty URL for unavailable rows. Each available URL must identify one track.

The current bound is 1000 entries and 500 KB of serialized details, within the existing 1 MiB response limit. Larger lists fail explicitly. The GUI displays 50 tracks per page and retains selections across pages. A preview is bound to its input link and provider directory: changing either clears its selections, and delayed results from the previous source are discarded. Unsupported providers should return a clear error for this optional verb. Android still needs a corresponding listing screen/provider implementation.

Test that preview performs zero fetches, nothing is initially selected, unavailable entries stay unselected under Select all, and only checked URLs are fetched.

## Android provider contract

Build a separately installed APK with a service advertising:

```xml
<service android:name=".SourceProviderService" android:exported="true" android:process=":provider">
  <intent-filter><action android:name="cloud.gitwide.ampverse.DOWNLOAD_PROVIDER"/></intent-filter>
  <meta-data android:name="amp.provider.protocol" android:value="1"/>
  <meta-data android:name="amp.provider.name" android:value="Sample source"/>
</service>
```

Add Internet permission if networking is needed. The service returns a Messenger binder from `onBind`. Use the shipped `DirectProviderService.java` as the IPC reference. Its private service setting is appropriate only for a provider inside the downloader APK; an independently installed provider must be discoverable/bindable by the downloader.

Requests are Android Messages with:

- `message.replyTo`: reply Messenger.
- `message.data["json"]`: JSON string containing `request_id`, `verb`, and `url`.
- For `fetch`, `message.data["out"]`: writable `ParcelFileDescriptor`. Write through that descriptor, not an arbitrary pathname, and close your descriptor when finished.

Every reply uses `data["json"]` and echoes `request_id` with `ok:true` or `ok:false`/`error`. Supported verbs are `ping`, `resolve`, `fetch`, `cancel`. A resolve reply may include `id` and `title`; the current GUI calls fetch with the original URL rather than forwarding the resolved ID. Do not assume desktop request fields are present.

Optional pushed progress:

```json
{"request_id":"opaque-job-id","ok":true,"event":"progress","bytes":1048576,"total":8388608}
```

A final fetch success has no progress event and is sent only after output closure. Clear busy state before sending completion so the next request is accepted. Reject/close a second active fetch safely. `cancel` must stop the matching job, release sockets/descriptors and avoid a late success reply. The GUI correlates responses with its active job, uses deadlines and does not poll for progress.

The Downloader screen discovers installed services. Its **Add provider manifest** button can add a reference to an already installed service:

```json
{"name":"Sample source","component":"example.provider/.SourceProviderService"}
```

That JSON does not install code. An APK must already supply that compatible component. Validate URLs in the provider: the current Android UI uses explicit provider selection, not desktop host routing.

## Installation and distribution

Keep provider dependencies, licenses and an install record inside the provider distribution. Fetch executables from official upstream releases, pin the release chosen during installation, verify checksums and exact asset identity, then publish the complete directory. Do not modify packaged AMP Verse binaries or registry hashes to enable a provider. Avoid automatic installers that execute unverified remote scripts. Preserve an existing provider until the replacement has passed verification.

External providers are trusted executable code, not a sandbox created by a JSON manifest. Keep private providers and their installers outside Git staging/public packages when the owner requests that. The default package builder includes only its explicitly listed direct-file adapter.

## Acceptance checklist

1. `providers list` includes the provider; a specific host sorts ahead of the catch-all.
2. `providers check` passes the handshake. This alone does **not** prove downloading works.
3. `--dry-run URL` resolves real metadata and fails visibly when resolve fails.
4. A real fetch yields the declared container; conversion produces decodable MP3/M4A, not a renamed file.
5. Run again: existing output stays unchanged. Test a local source conversion and verify its source hash stays unchanged.
6. In one batch with two good URLs, exercise nonzero/no-stdout, malformed JSON, `ok:false`, a one-second in-process timeout, zero-byte output, and missing executable. Require exit 1, both good outputs nonempty, one named diagnostic per failure, bounded wall time and no failed-item workspace residue.
7. Test cancellation, slow connections, redirected URLs, non-audio HTML, empty responses, long titles, Unicode, percent signs, path separators and missing conversion tools. Pass output paths as literal argv; escape template syntax if an external tool treats its output argument as a template.
8. Install in a clean environment without developer PATH/runtime dependencies. Verify source licenses and updater behavior.
9. Android: test actual cross-process IPC, URI/descriptor grants, cancellation, activity recreation and audible saved output on a physical phone. A JVM transport test or APK compilation is not this test.
10. Check Send to Lab/Library against the compatible AMP Verse host. Neither may copy/move audio or start playback. Test saved references after app restart and unavailable source storage.

Useful tests: `tests/verify_cli.py`, `tests/verify_plugin_gui.py`, `tests/verify_package.py`, `tests/DirectAudioTest.java`. Current source status and remaining limits are in `docs/IMPLEMENTATION_STATUS.md`.

## Outstanding host work

Desktop source handoffs compile and their capability/source-persistence tests pass. The updated host is not a published release. Android reference import reads embedded tags, but local DJ analysis and online metadata enrichment are not implemented; do not substitute a server or falsely show analysis complete. The revised desktop GUI uses read-only invalidate events for progress refresh; it requires the corresponding host change in PR55. Older hosts do not implement that event. These host limits are separate from adding a new provider.


## Explicit inspection and queued GUI jobs (candidate)

The check button sends `inspect` with the URL. Providers return `ok:true`,
`kind` (`song` or `playlist`), title, artist, source quality and `items`.
Playlist items contain id, title, URL and optional artist, quality and duration.
A single song uses the same item shape. Inspection must not fetch audio.
Unsupported inspection fails visibly; the UI does not try another verb.
Optional artwork is an object with mime (`image/png` or `image/jpeg`) and a
bytes array, at most 49,152 bytes; the host checks decoded dimensions.

A provider remains a subprocess using the existing request/response protocol.
The add-on, rather than the provider, sends the separate host notification
`{"event":"invalidate"}` after state changes. This event carries no calls or
permissions. The host coalesces notifications into a render request; no status
timer is used.

Each queued job captures its source, selected items, output folder, format and
bitrate. Later draft changes cannot change queued work. Transfers run serially;
failure or cancellation of one job does not cancel its successors. Restored
unfinished jobs show Interrupted and require explicit retry. Folder and
Library/Lab actions are scoped to the completed job, using source references.
The batch Library call requires the same Library permission and validates every
path before saving references. It does not copy audio or write music tags.


## Ownership preview

Include truthful `artist`, `title` and optional `version` in inspection items.
Do not invent version labels or resolve/download audio for Library matching.
AMP performs a separate local name comparison; providers do not receive the
Library snapshot. See [Library name checking](LIBRARY_NAME_CHECK.md).
