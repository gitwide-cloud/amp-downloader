# Provider ZIP import and built-in guide

Owner request, 2026-12-07, while testing desktop providers:

> I would like to just zip all the files and have an import button or thing on amp downloader.

> Add the handoff file that explains how to make the zip in simple English, and all the technical jargon also so if someone wants to manually make a file they can, or if they want to run it through an AI they can also.

> The handoff should be built into the downloader, so you can click and download a md file.

Acceptance for this Windows desktop increment:

1. Provider settings exposes Import provider ZIP and Save provider guide (.md).
2. A ZIP can contain one provider folder or several, with their programs and
   dependencies. The user reviews its contents before installation.
3. Working Python packages with vendor dependencies do not require manual edits
   to another machine's interpreter path. Runtime binding survives add-on updates.
4. Import preserves unrelated files and existing providers. Replacement is
   explicit, retains a backup and rolls back on a normal publication failure.
5. Guide export works offline from the add-on, with plain steps, complete JSON
   and subprocess details, dependency packaging and an AI prompt in one file.
6. Import and guide export do not start downloads or change Library/Lab data.
   Active downloads block provider replacement.
7. Tests use fixtures and local loopback. Private provider code, binaries and
   packages remain outside this public repository.

Android's provider APK service contract remains unchanged. This increment does
not claim desktop ZIPs can execute on Android. No AMP Verse RC is published by
the Library lane; release coordination remains with Engine Codex.
