# Client add-on implementation — 2026-12-06

## Windows provider packages and embedded guide — 0.1.4 candidate

Source now includes ZIP review/import, explicit replacement with backups,
per-provider vendored Python packages, current-runtime binding and the built-in
Markdown handoff export. Existing provider identity is matched even when its
folder has a different name. Damaged ZIPs, unrelated/conflicting destinations,
changed archives and concurrent destination creation leave existing data intact.
Import never executes a provider; Check providers is a separate action.

Local evidence: 21 ZIP fixtures; 7 Rust unit tests; strict all-target Clippy;
26 CLI regressions; 25 existing graphical workflows; new end-to-end ZIP/guide
workflow; 5 clean-package checks including that workflow using the bundled
Python with no ambient runtime. A fixture initially started its server timeout
before earlier UI phases completed; initialization moved to the actual fetch
phase, keeping the same timeout/assertions. Logs and candidate artifact are at
V:/AMPVerse/Build/downloader-provider-import. Final independent reviews and CI
are pending; no 0.1.4 release or household install is claimed here.

The guide is embedded from docs/PROVIDER_ZIP_GUIDE.md, not fetched from GitHub.
Native interactive file-picker/visual acceptance remains separate from the
executable protocol checks. Android provider ZIP import is not implemented.

## Name-only Library ownership preview

Implemented the requested recording-name check on desktop and Android source:
Have it / Might have / Don't have, counts, missing-only defaults, match details,
filters, explicit missing-only selection and copied missing list. Tags take
precedence; versions and featured artists remain separate. An inferred artist
from an upload title stays a possible match and cannot override a valid tagged
artist/title. This does not use repeat-avoidance identity or analyze audio.
Preview emits no Library write calls; the existing Send to Library is separate.

The checkbox reset was an action-envelope bug: the host supplies the row index
at args.args.index, while the add-on read args.index. The regression fixture now
uses the actual host message shape. Owned single-song links also expose their
checkbox, so matching an existing recording never hides the download override. Manual checked and unchecked choices survive
redraws, filters and Library revision changes. Automatic defaults follow owned
status only for rows the user has not changed.

Qualification: 20 executable desktop workflows; 26 CLI regressions; seven Rust
unit tests; shared Rust/Java name fixtures (18 cases); ten host UI/protocol/grant
tests; strict Clippy for host/add-on; clean package checks (4); Android APK build
and lint; host Android Java compile and permission-resource compile. Cached
200/20,000 name comparison measured about 4 ms Rust and 5–7 ms Java locally.

Native visual check: isolated Library reports 5 have, 1 might, 143 missing on
its 149-row preview. Green and yellow rows show the matched Library filename;
a manually checked green row remains checked after refresh, then was restored.
No song was downloaded, analyzed, retagged or sent to Library by this test.

Desktop local candidate requires the matching host source. Public package and
catalog remain 0.1.2; no new release or household install was published. Android
candidate is version 0.1.3/code3, debug-built only. Phone permission/ContentObserver
IPC and selected-download runtime checks remain unqualified on a physical phone;
there has been no USB installation. [Contract](LIBRARY_NAME_CHECK.md).


## Contextual Downloader redesign — candidate, not installed

Minimal left cards now open one detailed workflow on the right. URL X clears;
check explicitly inspects a song/playlist before downloading. The result shows
provider metadata, optional artwork, truthful source quality, output settings
and Start download. Queue records have independent progress, cancellation,
retry, Explorer, Library and Lab actions. Background updates are pushed through
a read-only invalidation event; the matching host renderer is required.

Final standalone release binary: 15 executable workflow checks and 26 CLI
checks passed on December 6, including actual conversions, immutable queued
settings, selected-only playlist download and source preservation. This replaces
the earlier 15-check GUI suite with checks for the requested workflow. No private
provider is included. Clean-package checks (3) passed. Host tests/build and rendered visual acceptance
remain pending; local candidate package 0.1.3 has not replaced public package
0.1.2 or the household app. Android
has not received this revised layout yet.


## Current desktop testing patch

Package 0.1.2: feature cards and saved inputs on the left; playlist/conversion/history results on the right; source-reference Library/Lab actions below the results. Changing the link or provider clears old selections, and delayed preview replies cannot populate the new source. Selected feature buttons use the host theme. Fifteen executable GUI checks, 26 CLI checks, three clean-package checks and strict all-target Clippy passed for this binary. The private source-specific adapter remains excluded from source and packages.

Matching desktop host work is draft AMP Verse PR55. Its main navigation exposes installed modules directly, Add-ons & Updates includes external packages in the same list/filter/counts, and verified downloads remain available for installation retries. Stock RC35 does not contain these host changes. The published 0.1.1 package's Available → download/review → Installed path was verified in the real isolated host; settings and the main navigation entry survived reinstall. No household installation was replaced. Android playlist listing/local analysis and physical-device handoff qualification remain unfinished.

## Earlier checkpoints

Testing candidate. Owner authorized GitHub publication on December 6; publication and exact verification are recorded below. Household installations and frozen AMP Verse RC35 assets remain separate.

- Desktop API-2 GUI: URL download, local file selection, MP3/M4A, four bitrates, cancellation, completed-file Lab/Library calls.
- Thirteen executable GUI checks pass, including real conversion/decode, source preservation, overwrite refusal and granted/ungranted handoff protocol.
- Android local converter/download APK assembles and passes lint. Host Full Java source type-check passes including content-URI Library handoff. No connected device at check time; runtime IPC/URI persistence/audio remain unqualified.
- Desktop host integration in V:/AMPVerse/Worktrees/downloader-launcher. Full amp-player native check passed; selected-file source persistence/cue/audio-preservation test passed; all three amp-plugin capability tests passed; strict all-target host Clippy passed after updating two startup-index fixture initializers. Host commit735632e is local-only.
- Android Library reads embedded metadata but local DJ analysis and online enrichment are not implemented. This is an explicit remaining feature, not a hidden server dependency.
- Desktop metadata identification produces review suggestions; it does not automatically overwrite source tags.
- Desktop Check result is still explicit because the existing API-2 host has no job-status push delivery.
- First Windows host check failed before compilation with transient rustc launch error 193. The smaller amp-plugin check subsequently passed. Full check restarted only after verifying rustc --version succeeds.
- Two CLI runs timed out the healthy three-second NAS Python fixture. Measured independent imports at 9.4046542 seconds. All 26 CLI checks then passed with the same unmodified assertions using an isolated local-temp Python runtime and generated local fixtures; engine/source/artifacts remain on their existing paths.

Do not present host compilation or protocol fixture success as a phone runtime test.

Pixel 7 connected: cloud.gitwide.ampverse is RC33/versionCode77; no LAB_ADDON activities or downloader package are installed. No phone installation or update was performed. New candidate is debug-signed and not in the normal updater catalog.

Desktop optional playlist listing is implemented: paged unchecked track rows, Select all/Clear selection, unavailable-row protection and selected-only fetching. Its two new executable GUI checks pass. Generic protocol details are in PROVIDER_HANDOFF.md. Android does not yet implement this listing screen.

Real 50-track owner-authorized dataset: all downloads and audio decode checks passed; order-preserving normal playlist and no-copy source reference checks passed. Source metadata stays unreviewed and source MP3 tags unchanged. Actual desktop checkbox and Lab waveform handoff verified. Library navigation in isolated add-ons-only view remains unqualified. No publication or household update.


Final desktop visual check: matching native host built, strict all-target host
Clippy and8renderer/protocol tests passed. In the isolated native app the real
playlist inspection returned149rows with artwork/title/source quality; explicit
selection is required before Start download. Start sits above the track list.
The fixed footer has readable status, progress, Explorer, Library and Lab
buttons. Queue opens its own right pane. Restart retained the inspected source.
Private provider inspection import bug was fixed outside Git; no private code
or music is included in the package. Local0.1.3 remains a test candidate; public
catalog/release remains0.1.2. Android layout has not been updated in this pass.


## Start download feedback repair — 2026-12-06

Start download moved from above the playlist to the fixed bottom actions. Starting opens the queue with per-job progress/errors; active same-source work takes precedence over a later waiting batch in the footer. Repeated identical active submissions reuse the existing job. Regression first failed on the old executable (bottom action missing); final 20 executable workflow checks and strict all-target Clippy pass. Local Windows package rebuilt and staged for the next isolated app launch; the currently running download process remains untouched, so the old UI stays until restart. No public release or private provider publication.

Queue-capacity root cause followup: actual native Start produced no new job because four Interrupted records reserved hypothetical future files, triggering Queue history is full above the scrolled viewport. Terminal records now reserve actual serialized bytes; pending jobs retain future-path reservation. Added adjacent footer feedback. New four-large-interrupted-batch regression fails on previous installed binary and passes final:21workflowchecks/strictClippy. Applied locally for native verification.

Queue controls: explicit Cancel download per activebatch; Cancel all downloads abovequeue; Remove from queue perterminalrecord. These change queue records only, never delete completed audio.22 executableworkflowchecks passed including two-jobcancelall and preserved completedfiles. Host redrawfix tracked in PR55.

Completed-download usability: concise ready/failed counts, partial-success label, collapsed technical errors (new jobs retain song-level error records), file checkboxes with pagination, selected-only reference handoffs to Library and one-file Lab. Existing jobs retain legacydiagnostics. No moves/copies/retagging. Metadata gap remains: file-derived names and Local audio placeholders are not verified recordingmetadata; future explicit opt-in review must present confidence-scored artist/title/version proposals, acceptreviewbefore downstreamgenre/ownership use, and writeMP3tags only with explicitwriteconsent. Preserveaudioidentity/cues/preparation/playlistreferences/revisions. This UI pass only displays filenames as filenames.

Playlist destinations: Send selected to playlist… carries checked completed paths in source order and source playlist title to an updated host. Host chooser supports Create new/Add to existing; unsupported hosts expose no write call. No audio copies/moves/tag edits.25workflowchecks and strictClippy passed; host integration in PR55.
