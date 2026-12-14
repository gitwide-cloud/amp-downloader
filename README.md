# AMP Downloader

An AMP Verse desktop/Android downloader and local audio converter, with a command-line engine for external providers. Copy a provider directory into `providers/` to add support without rebuilding the executable. Providers are separate programs speaking a one-request JSON protocol; the engine has no network client or built-in service adapters.

## Graphical add-on

Choose a local WAV, M4A, MP4 or other supported audio file, select MP3/M4A and 128/192/256/320 kbps, then convert. Downloads use separately installed providers. Providers with playlist support can populate a preview with track checkboxes; select the songs you want, then Download selected. Preview never starts downloads. A higher bitrate does not restore lost quality.

In the Windows 0.1.4 add-on, **Provider settings → Import provider ZIP…** reviews and installs a provider package, including its bundled dependencies. Replacing a provider keeps a backup. **Save provider guide (.md)** saves the built-in plain-English instructions, technical contract and an AI prompt. The [same guide is in this repository](docs/PROVIDER_ZIP_GUIDE.md).

After completion, **Send to Lab** opens the file for editing; **Send to Library** stores a reference to its existing location. Neither handoff moves or copies music. Keep the saved file accessible. Conversion uses temporary processing files and produces the chosen new output.

Desktop handoffs require the matching AMP Verse host update, with `lab.open` and `library.add_reference` permissions. Older hosts cannot load the new capability manifest. The updated desktop host queues only the chosen song for the optional analysis engine and requests missing-metadata suggestions for review. Existing cues and original MP3 tags stay protected.

Android is a separate client APK discovered through Lab add-ons. Providers are installed Android services, not desktop executables. Downloads and conversion work locally. Library handoff requires a compatible base app and persistent document access; it reads embedded tags but **Android local DJ analysis and online metadata enrichment are not implemented yet**. No Companion or server is required. Physical Android handoffs remain unqualified until device testing.

Desktop tasks notify the API-2 host when progress or results change. Android providers push progress through IPC.

## Command-line usage

```powershell
amp-downloader.exe providers list
amp-downloader.exe providers check
amp-downloader.exe new myprovider
amp-downloader.exe "https://audio.invalid/track/123" --format mp3 --out D:\Audio
amp-downloader.exe --batch links.txt --format mp3 --json --out D:\Audio
```

Use `--providers-dir DIR` or `AMPD_PROVIDERS` to select another provider root. Otherwise an executable-adjacent `providers` directory is preferred, then the current directory's `providers` folder. Each provider manifest names its executable and arguments; relative executables resolve within its own directory. Providers are trusted executable code, not sandboxed configuration files.

This package includes a provider scaffold and an optional external direct-audio adapter in `provider-examples/direct-audio`. The binary archive places it under `providers/`; from a source checkout, copy that directory into `providers/` to download directly accessible audio-file URLs with an audio extension and matching audio content type; it requires Python on PATH and does not extract audio from web pages. A pasted URL needs a matching installed provider. Other pasted text is not treated as a URL. Availability, permissions and provider support determine which audio can be downloaded; no universal source support is claimed. Use audio you are allowed to download.

`--format keep` preserves the fetched container. MP3 and M4A conversion require `ffmpeg` on PATH. Conversion changes the encoding; it does not improve source quality. The converter is not bundled. Providers may need their own runtimes, such as Python. `new` creates a Python scaffold with unimplemented resolve/fetch methods.

Existing output is skipped unless `--force` is supplied. Each item has an isolated workspace. Completed and failed items clean their own temporary workspace, and the remaining URLs continue. At startup, tagged abandoned workspaces are swept only when their ownership lock is free; active runs and unrelated partial files are left alone. Failures produce a nonzero exit status; they are not silently reported as success. Provider responses are bounded, timed out and must explicitly report success. Discovery errors are reported while valid providers remain available. The default timeout is 180 seconds per provider call.

See [the provider contract](docs/PROVIDER.md). The Windows `.ampplugin` package provides a graphical AMP Verse add-on. Use Add-ons & Updates to download and review a published package or choose Install plug-in package for a local file. Open Downloader directly from the main navigation after installation. Feature cards keep link entry and file selection on the left, results and playlist checkboxes on the right, and Library/Lab actions below the results.

This testing package requires the matching updated AMP Verse API-2 host with workspace layout and Lab/Library handoff support. Stock RC35 does not include those host changes. The package includes the Python runtime for its direct-audio provider and uses the installed audio converter shown in its settings. Android integration is still under development. No server is required or planned as a download relay.

## Build

Rust edition 2021, MSVC target on Windows:

```text
cargo build --release --locked
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
python tests/verify_cli.py --exe target/release/amp-downloader.exe
```

The verification script uses local generated audio and temporary providers; it does not download music from a remote service. License: MIT.


## Optional Library name check

The candidate playlist preview can mark **Have it**, **Might have** and
**Don't have** using local names only, with version-aware comparison, filters,
matched-file details and missing-only selection. It requires the compatible
AMP host and its read-only Library grant; standalone/older hosts show
**Library check unavailable**. It never analyzes audio or writes to Library
during preview. See [integration and tests](docs/LIBRARY_NAME_CHECK.md) for
current platform qualification; source availability is not an app release.

## Playlist importer (source work, not in 0.1.4)

The separate **Playlist importer** entry reads playlist metadata through an installed source provider. **Build playlist in Library…** opens AMP Verse matching/review with all names in source order, including unavailable songs; audio is never fetched by that action. This needs the matching host update and Library permission. Review before creating the playlist.

**To find** retains requested imports across restarts and independently of the current link. It shows missing/uncertain songs, per-song Copy, Copy all, source-link opening and manual removal. Ownership refreshes with Library context changes. Downloads remain explicit using the existing provider queue. Completed files can be sent to the saved playlist using the destination chooser.

Still open: built-in official service connectors, automatic missing-placeholder replacement and exact-position filling, direct pasted links per wanted row, and matching Android importer UI. These are not claimed delivered by this source slice. A provider may support only reading metadata, only selected URLs, or no playlist operation; errors remain visible.
