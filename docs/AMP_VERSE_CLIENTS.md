# AMP Verse client integration

Owner scope: desktop and Android Lab add-on. No server installation or dependency.

Current state: the Windows subprocess engine is built locally. It is not yet an AMP Verse graphical add-on or an Android build. Do not represent the Windows executable as Android compatible.

Desktop: package a Lab-facing adapter using the existing process-module host and JSON contract, with pasted URL, provider selection/status, destination, MP3 conversion, progress/cancel and local-editor import. The engine and each provider remain outside the AMP Verse host process. The existing module host does not yet register downloader providers or expose Lab file-import actions; those are explicit integration work, not fulfilled by a CLI package.

Android: integrate with the existing signed Lab companion/embedded Full module and its local FFmpegKit converter. Keep downloads and import on the phone; preserve the base PlaybackService as the sole music/DJ playback owner. External provider execution needs an Android-compatible packaged runtime/IPC adapter. The Windows MSVC binary and Python desktop provider directories cannot simply be copied onto a phone and executed. The current Android module contract explicitly has no arbitrary downloaded executable/DEX plug-in loader; platform execution and installation must be implemented and tested rather than assumed.

Reuse the same provider request/response semantics and failure fixtures where the platform permits, with platform-specific execution adapters. Do not introduce a desktop/server relay as a substitute for phone-local operation. Existing music, playlists, pairing and installed applications remain unchanged during development.

Publishing is held for the owner's pre-push fixture review. No RC35 assets are changed.

## Shared To find queue

The owner queued a two-repository playlist-missing-song workflow. AMP Verse sends the list and owns playlist resolution; amp-downloader shows the To find card. See [TO_FIND_INTEGRATION.md](TO_FIND_INTEGRATION.md). This is queued, not a delivered API/card. The existing pre-push review hold remains.
