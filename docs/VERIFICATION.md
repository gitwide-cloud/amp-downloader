# Local Windows qualification

Windows x64 MSVC optimized executable built. The supplied Cargo.toml is unchanged. Four Rust tests and strict all-target Clippy (-D warnings) pass. The latest end-to-end suite passes 26 checks using generated local audio, synthetic subprocesses and loopback HTTP; no remote music downloads are used.

The combined batch contains two good URLs and all six failures: nonzero exit/no stdout, exit-zero malformed JSON, explicit error response, one-second in-process sleep timeout, zero-byte fetch, and nonexistent executable. Assertions require exit1, two nonempty good files, six provider-named ! diagnostics, no partial/workspace residue, and bounded time. Observed wall time: 5.875 seconds. `providers check` tests ping only: the zero-byte-fetch fixture passes ping, then correctly fails fetch in the batch. Dry-run resolve failure returns exit1.

Other checks include WebM to actual MP4/M4A (ftyp), same-format MP3 conversion, no overwrite without force, real conversion decode, hidden converter with batch continuation, sanitized opaque/empty IDs and slash-bearing containers, catch-all-last including _example, environment provider selection, blocked-stdin timeout, protocol limits, tagged-stale cleanup and concurrent-lock preservation.

Known limits: Windows terminates/reaps only the immediate provider subprocess, not descendants. Fixture sleep is in-process. Earlier logs retain a Windows-line-ending fixture mismatch (fixed to exact marker bytes), and an isolated-case compound assertion failure whose intermittent cause is not established; granular diagnostics were added and the latest full suite passes. This is not an unattended-reliability claim.

Desktop Lab integration, Android packaging/runtime and device acceptance are not implemented or qualified. Neither requires a server in the intended design. Publishing is held for the owner's pre-push review.

Executable SHA256: `5578d27399d90b15648bb6eb0e6c0cb10a1c6863a11bd5a8ab68f97275b03cfa`
