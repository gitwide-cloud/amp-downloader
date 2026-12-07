# AMP Downloader: make and install a provider ZIP

A provider adds a download source to AMP Downloader. You can write one yourself
or give the technical section and AI prompt below to another developer or AI.
Keep this file: it is the same guide saved by the Downloader's
**Save provider guide (.md)** button.

Provider ZIPs install inside Downloader. Full AMP Verse add-ons still install
through **Add-ons & Updates**.

## The simple version

1. Put the provider's files together in one folder. It needs `provider.json`
   and its program, usually `main.py`.
2. Include everything the program needs. Python packages go in a `vendor`
   folder. Extra executable tools go alongside the program, or in its own
   tools folder if the program uses that location.
3. Compress that folder into a **ZIP**. You can also ZIP several provider
   folders together to install them in one go.
4. In AMP Downloader, use a permanent **Provider folder** such as a folder in
   Documents, then choose **Provider settings → Import provider ZIP…**. Keep
   providers outside app-cache folders that may be removed during cleanup.
5. Choose the ZIP, review its name and supported websites, then press
   **Install providers**. Replacing an installed provider uses a separate
   **Replace existing providers** action and keeps a backup.
6. Press **Check providers**. “Ready” means its basic connection test worked.
   Test a single song next; a successful connection test does not prove every
   song or playlist on that source can be downloaded.

You can keep the ZIP anywhere, including Documents or a USB drive. The importer
puts its contents into the Provider folder shown in Settings. It does not add
music to your Library or begin downloading songs.

### What to ZIP

One provider:

```text
sample-source/
  provider.json
  main.py
  vendor/             only when Python packages are needed
  tools/              only when your program needs extra tools
  LICENSES/           notices for anything you bundle
```

Several providers:

```text
my-providers/
  source-one/
    provider.json
    main.py
  source-two/
    provider.json
    main.py
    vendor/
```

The outer folder may be included in the ZIP. Leave unrelated projects, music,
build caches and example providers out. Include the actual dependencies, rather
than an empty folder or instructions that assume they are already installed.

### Common problems

- **Cannot find `provider.json`:** the ZIP has too many nested folders. Use one
  of the layouts above. Check that Windows has not named it `provider.json.txt`.
- **A Python module is missing:** include that module and its dependencies in
  `vendor`. A JSON file does not install Python packages.
- **A tool is missing:** include the tool at the path used by your program.
  Use paths based on the provider's folder, rather than your own username.
- **Provider already installed:** review the package and use the Replace action.
  AMP keeps the previous folder outside the active Provider folder.
- **Archive changed after review:** select and review the ZIP again.
- **Ready but a download fails:** open the reported error. “Ready” tests `ping`;
  the source may still reject that particular link or need a provider update.

This ZIP import screen is for the Windows desktop downloader. Android's current provider
interface uses an installed provider APK service; Windows executables and these
Python ZIPs do not become Android applications when imported.

## Technical contract

The core discovers external provider directories. Each has a UTF-8
`provider.json`. Providers run as subprocesses with their own directory as the
working directory. They own source-specific networking. AMP Downloader owns
conversion, output naming and the later Library/Lab handoff.

### Manifest

```json
{
  "name": "sample-source",
  "description": "Audio from the selected source",
  "hosts": ["audio.example.invalid", "*.audio.example.invalid"],
  "path_prefixes": [],
  "run": ["python", "main.py"],
  "amp_runtime": "python",
  "timeout_secs": 180
}
```

- `name`: unique ASCII letters, digits, `_` or `-`; 1–80 characters. It is the
  provider's identity and the folder name used for a new installation. Updating
  an existing provider preserves its current folder name.
- `hosts`: nonempty list of exact hostnames or wildcards. `"*"` is a catch-all
  and sorts after specific providers. Include the base hostname explicitly.
- `path_prefixes`: optional list. An accepted URL must start with one of these
  paths when the list is nonempty.
- `run`: an argument array, not a shell command. Include the entry program in
  the ZIP. A portable Python package uses `["python", "main.py"]`.
- `amp_runtime`: optional; `"python"` explicitly selects the current Downloader's
  included Python at launch. The ZIP importer sets this for Python providers so
  add-on updates do not leave them pointing at a removed runtime. Omit it for a
  self-contained native executable.
- `timeout_secs`: 1–3600; default 180.
- Manifest limit: 64 KiB. Keep all arguments and paths portable.

For imported Python packages, AMP selects its bundled Python and adds the
provider directory and `vendor` to the import path. This also fixes packages
whose author used a machine-specific path ending in `python.exe`. The package
review identifies this as **AMP bundled Python**. The importer preserves the
script's arguments; it does not install dependencies from the internet.

Native providers use a relative executable path such as `["provider.exe"]` or
`["tools/provider.exe"]`. Ship the executable and all files it needs for the
target operating system. The importer does not run installation scripts.

### Requests and replies

One UTF-8 JSON request arrives on standard input. Write one JSON reply to
standard output, then exit. Put diagnostic logs on standard error. Each request
uses a fresh process; store any required state explicitly.

Basic test:

```json
{"verb":"ping"}
{"ok":true}
```

Inspect one song's metadata without fetching its complete audio:

```json
{"verb":"resolve","url":"https://audio.example.invalid/track/123"}
{"ok":true,"id":"123","title":"Track title","artist":"Artist","container":"m4a"}
```

Fetch the resolved audio into the supplied new absolute path:

```json
{"verb":"fetch","url":"https://audio.example.invalid/track/123","id":"123","out":"C:/Temporary/source.m4a"}
{"ok":true}
```

Stream into `out`, close the file, and reply only after a nonempty regular file
exists. Report the real source container during resolve. Conversion to MP3/M4A
is the core's job. Fetch writes the requested output only; it does not import,
rename or organize the user's music.

Failure:

```json
{"ok":false,"error":"The requested audio is unavailable"}
```

Success requires exit status zero and `ok:true`. Malformed JSON, a nonzero exit,
timeout, missing output or zero-byte output fails that item. The core reports
the selected provider's failure rather than silently choosing another provider.
Standard output is limited to 1 MiB and error output to 64 KiB. Windows timeout
handling kills the direct subprocess; a provider must manage descendants it starts.

### Optional song/playlist preview

Support `inspect` to populate the download screen, and `list` for playlist
selection. Each available item must identify one song, not the whole playlist.

```json
{"verb":"inspect","url":"https://audio.example.invalid/playlist/123"}
{"ok":true,"kind":"playlist","title":"My playlist","artist":"Owner","items":[{"title":"First song","artist":"Artist","url":"https://audio.example.invalid/track/1","available":true}]}
```

For `list`, return `ok:true` and the same `items` array. Keep unavailable rows
with `available:false` and an empty URL. The current preview limit is 1,000 rows
and 500 KB of serialized details. Optional `duration` is in seconds and `quality`
is readable source information. Preview must perform zero audio fetches.

### Packaging dependencies

Build wheels for the Python version, architecture and operating system shipped
with the target downloader. Place their installed contents, including transitive
dependencies, inside `vendor/`. A Windows Python 3.12 package may need different
wheels from a Linux package. Include notices and a dependency/version list.
Use the provider directory to locate bundled tools. Do not assume `python`, a
third-party module, or an executable is available on another person's PATH.
Standalone developer tests can select a Python executable explicitly with the
`AMPD_PYTHON` environment variable. Installed Windows add-ons use their bundled
runtime without that override.

### Making the files manually

Save the manifest above as UTF-8 `provider.json`, with its own source name and
hosts. Save the program as `main.py`, implementing the request/reply examples.
The CLI command `amp-downloader new sample-source` can create a starting
scaffold; its unimplemented methods still need to be written.

Using a matching Python development installation, authors can prepare dependencies
with `python -m pip install --only-binary=:all: --target vendor PACKAGE==VERSION`.
Replace `PACKAGE==VERSION` with each pinned requirement. Include its dependencies
and notices. This preparation is for the author; someone importing the finished
ZIP should not need to run pip.

Test JSON replies, not just whether the program starts. For example, in PowerShell
from the provider folder: `'{"verb":"ping"}' | python main.py`. For dependencies
installed in `vendor`, test through the Downloader's importer or configure the
development interpreter's import path accordingly. Then test resolve, inspect
and fetch with fixtures before trying a live source.

### Import validation and updates

ZIP limits: 128 MB compressed, 512 MB expanded, 256 MB per file, 8,192 entries,
and 32 providers. Use ordinary ZIP stored/deflated entries. Linked/encrypted
files, absolute/traversing paths, duplicate case-conflicting names and unsupported
layouts are rejected. Each provider needs a unique manifest name.

Review is bound to the ZIP's SHA-256. Installation verifies a staged copy before
publishing provider folders. Existing providers require the Replace action and
are backed up outside the active provider root. Importing a package does not run
its code; **Check providers** explicitly starts its `ping` program.

## Prompt to give another AI

Copy this section together with the technical contract above. Replace the square
brackets with the source and target platform you want.

```text
Build an external AMP Downloader provider for [source] on [operating system].
Use the manifest and subprocess JSON contract in the attached guide.

Deliver a ready-to-import ZIP containing provider.json, the entry program,
all required tools/dependencies and their license notices. For Python use
run: ["python", "main.py"] and put installed third-party packages in vendor/.
Include their versions and make paths relative to the provider folder.

Implement ping, metadata-only resolve and streamed fetch. Support inspect/list
when the source supports playlists. Replies must be a single JSON object on
stdout; errors use ok:false with a readable explanation. Confirm the actual
source container. Core handles conversion and destination filenames.

Provide tests for ping, a successful resolve/fetch fixture, unavailable content,
malformed links, empty results, timeouts and playlist selection without fetching.
Keep provider networking outside the AMP Downloader core. Preserve user files
and report failures directly. Include plain-English import instructions.

Before handing over the ZIP, verify its layout, dependencies and protocol replies
using the target Python/runtime. State what was actually tested and what still
requires a live source check. A ping result alone is not a download test.
```
