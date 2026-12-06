# AMP Downloader

A small command-line audio engine for external providers. Copy a provider directory into `providers/` to add support without rebuilding the executable. Providers are separate programs speaking a one-request JSON protocol; the engine has no network client or built-in service adapters.

## Windows usage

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

See [the provider contract](docs/PROVIDER.md). This is the Windows engine foundation for a planned desktop/Android Lab add-on; graphical client integration and the Android runtime are not yet built. No server is required or planned as a download relay.

## Build

Rust edition 2021, MSVC target on Windows:

```text
cargo build --release --locked
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
python tests/verify_cli.py --exe target/release/amp-downloader.exe
```

The verification script uses local generated audio and temporary providers; it does not download music from a remote service. License: MIT.
