# To find — AMP Verse and amp-downloader

Owner addition, December 6, 2026. Queued cross-repository contract; not an
implemented feature. This covers **AMP Verse and amp-downloader**. Schedule
with AMP Verse Task41 after its shared identity/playlist prerequisites.
Keep private-provider exclusions and follow the repository's current publication and fixture-review instructions. Earlier unpublished/hold notes are historical; verify current delivery status before publishing.

AMP Verse sends missing (red) playlist occurrences through its add-on API;
amber other versions are included only when the user selects that option.
AMP owns the canonical persisted list, playlist order/identities, red
placeholders, review decisions, sync and resolution events. The downloader
shows its own To find card and owns the download UI, using stable playlist,
row/occurrence and request IDs. Reconnection resumes that list without
creating a second competing store or polling.

Each row shows Artist - Title (version), the source playlist, Copy for only
that song, a row-specific pasted-link field, and Found elsewhere / remove.
Copy all exports the remaining list; text/CSV export stays available. The
owner finds and pastes links manually. Receiving a list never searches for
songs or starts downloads.

A row-specific link retains exact request correlation. A normal-link download
uses AMP's tags/title/duration/fingerprint matching. After completion and
successful Library acceptance, AMP resolves the matching placeholder in its
original position and emits a correlated event that removes the To find row.
An uncertain or conflicting recording/version asks Is this <song>?; it never
silently replaces a reviewed match, skip or another playlist occurrence.
Failed/canceled downloads or Library handoffs leave the row pending. Receipt
handling and manual removal must be idempotent across restart/reconnection.
Inbox arrivals use the same event-driven resolution, without polling.

Acceptance uses fixture libraries and a stub add-on transport first: exact red
rows, opt-in amber, duplicate playlist occurrences, per-row clipboard versus
Copy all, independent links, cancel/failure, uncertain confirmation, accepted
Library handoff, ordered placeholder resolution, restart/sync and repeated
receipts. Real provider access is qualified separately. No original audio,
cues, preparation or household installs are changed by this task definition.

## Verified implementation constraint
AMP's current crates/amp-core/src/song_identity.rs is repeat-avoidance identity: it intentionally ignores mix/edit and featured-credit distinctions. It must not be reused as an exact To find recording matcher. Task31 permanent identity and Task41 version-aware confirmation remain prerequisites. These are source observations, not an implemented matching service.

## Host Library-save integration

When the host's downloader-launcher work is combined with AMP Task25, migrate
LibraryImportActivity from the old two-argument LibraryStore.write to a
captured LibraryStore.snapshot and write(context, snapshot, items). Capture
the snapshot before adding the new reference, retain duplicate/source checks,
and preserve the clear conflict result. Do not restore a blind whole-Library
overload to make the branch compile. This is an integration requirement; the
separate host worktree has not been edited by this documentation change.
