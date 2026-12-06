# Library name checking in playlist preview

Preview checking reads names only. It does not open audio, run analysis,
fingerprint songs, edit tags or change playlists. Send to Library remains the
separate write handoff.

## Results and selection

Green **Have it** means the normalized primary artist, title, featured artists
and version all agree. Yellow **Might have** means a nearby name or a different
or unknown recording version. Red **Don't have** means no reasonable name match.
Names are normalized for case, Latin accents, punctuation, ampersands, featured
artist spellings and upload decoration. Clean/Dirty, radio/extended, remix,
live and intro labels are compared independently. The repeat-avoidance
`song_identity::same_song` function is not used.

A new checked preview selects available red rows only. Green and yellow stay
unchecked. Explicit checkbox choices, Select all/Clear and Select missing only
are retained through view refreshes, filters and Library change notifications.
Expanding a match shows the matched artist, title, version and filename. Copy
missing list copies the red names, not audio or Library data.

## Desktop read-only integration

The existing **library.read** grant exposes a schema-1 `library_names` descriptor
in request context: `revision` and `path`. This points to a host-written name-only
JSON snapshot with `schema`, `revision`, `available` and `tracks`. Every track has
`artist`, `title`, `version`, `filename`; loaded tags take precedence over the
filename. The snapshot includes the whole loaded Library, not the historical
500-row context limit. It contains no preparation or audio payloads.

Snapshot serialization runs off the UI thread. Library generation changes
invalidate the snapshot and request a repaint; no status timer is used. The
add-on parses/indexes the snapshot once per session revision. It stores only
preview decisions in its settings, not a second Library database. The old host
context without this descriptor produces **Library check unavailable** with
uncolored rows. A missing/invalid snapshot is never interpreted as an empty
Library full of missing songs.

## Android read-only integration

The host exports `content://cloud.gitwide.ampverse.library.names/names` under
`cloud.gitwide.ampverse.permission.LIBRARY_NAMES`, a dedicated dangerous read
permission requested when checking names. This does not grant the existing
module control or Library-write permission. The provider refuses insert,
update and delete and exports only saved text metadata, 200 rows per page.
Catalog Library changes invalidate its cache and send a ContentObserver event.
The add-on loads/indexes on a worker and refreshes on that event, without polling.

Standalone installs, older hosts and denied name access keep the preview
usable and uncolored with **Library check unavailable**. Providers need the
explicit `inspect` operation (same JSON song/playlist item shape as desktop).
There is no hidden change of provider verbs if inspection is unsupported.
Selected Android songs use a user-picked output folder; the provider stays
fixed to the inspected source. Existing Lab/Library handoffs are separate.

## Verification

`tests/name_matches.json` is shared by Rust unit tests and the pure-JVM
`tests/verify_name_matches.py` runner. It covers identical names, versions,
featured artists, upload junk, accents, punctuation, filename fallback and
missing songs. Both test a 200-track comparison against 20,000 cached names.
`tests/verify_plugin_gui.py` verifies counts/defaults, filters, expansion, copied
list, cache changes preserving manual choices, neutral unavailable state and
no fetch/Library calls from preview. Its checkbox requests use the actual host
nested action envelope; the earlier direct-index fixture missed that bug.

Compilation/JVM/protocol success is not a physical Android permission/IPC or
playback test. The candidate and remaining device qualification are recorded in
`docs/IMPLEMENTATION_STATUS.md`.
