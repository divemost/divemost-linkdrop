# Rust security remediation — work in progress

Baseline: cc8ada44289774d8276b4c2b85c0dbf83a8e4c3b (PR #2).
Development freeze: do not merge this draft or publish a Rust prerelease until the required gates pass. WinForms is unaffected.

## Phase 1 — security and data integrity

| Finding | Current source changes | Remaining verification / work |
|---|---|---|
| H-01 | Normal-user-only startup; explicit SHA-256 + resolved-path approval before any discovered tool or optional manager runs; recheck before every media attempt and package command; private approval receipts; replacement and symlink tests | Test actual installation layouts and GUI approval flow; WinGet aliases that cannot be fingerprinted remain manual. Approval is not publisher verification. A launch-time race and interpreter/DLL/child executable trust remain; no sandbox. |
| H-02 | Windows Job Object; Unix waitid WNOWAIT holds group leader until final signalling; whole-line bounded pipe handling; cross-platform parent/descendant cancellation and inherited-pipe test | Run new native tests; verify crash cleanup on Windows and detached processes on Unix; no claim of sandbox containment. |
| H-03 | Scoped read-only SQLite access with trusted_schema OFF, bounded field lengths and table check; patched SQLite minimum; exact native Windows protected DACL / Unix owner-mode verification before writing; scoped cleanup and symlink tests | Native DACL verification tests and real Firefox/LibreWolf compatibility; crash and surviving-child tests. Older global-temp sessions are not blindly removed. |
| M-01 | Atomic replacement, valid backup recovery, corruption fail-closed, regression test that backup cannot restore revoked sign-in authorization | Verify new test and interrupted-save recovery on each platform; recovery UI feedback remains. |
| M-05 | Whole-line redaction before truncation, no fragment emission from oversized lines, home/download folder masking, no raw media capture, no authenticated raw logs | Verify tests and review error/status channels; redaction is defense in depth, cannot guarantee removal of all arbitrary secret text. |

## Phase 2 — reliability

| Finding | Current source changes | Remaining verification / work |
|---|---|---|
| M-02 | Exact WinGet scope, selected executable identity by canonical path, active Homebrew keg checks | Test real portable WinGet user/machine installations and multiple Homebrew prefixes; verify package identity/ownership after update; tighten trust. |
| M-03 | Separate non-interrupting package transaction path, five-minute long-running notice | Real package tests, safe stalled operation recovery and explicit authorization UI; no forced kill of package transactions. |
| M-04 | Typed update availability; disable Update unless confirmed; recheck before execution | Test real output, pinned/no-update/unknown and localized WinGet scenarios. |
| M-06 | Check required yt-dlp options, stricter version parsing, Deno minimum version, matching FFprobe and required FFmpeg encoders/muxers | Core test step passed on all four PR CI targets at head 1ec039c; verify actual installed versions and supported workflows. |
| M-07 | Final-path reporting, directory snapshot, structural FFprobe verification, reject missing/empty/changed or non-regular output, distinguish existing/new/failed/unfinished and preserve cancellation | Core test step passed on all four PR CI targets at head 1ec039c (run 48784114957); real media downloads and existing-file integration tests remain required. Structural verification is not a full decode or proof of media identity. |

## Phase 3 — release engineering

| Finding | Current source changes | Remaining verification / work |
|---|---|---|
| H-04 | Workspace, pinned Rust compiler, single candidate lock shared by all CI targets, locked builds, cargo-audit gate | Commit actual Cargo-generated lockfile, inspect dependency audit, license policy/cargo-deny, SBOM, format/lint gates. |
| H-05 | Rust publication explicitly disabled; read-only build jobs and checkout credentials disabled | Protected release environment and approval, artifact provenance/signing/verification, configure repository protections and require exact validated revision. |
| M-08 | New unit tests for settings recovery, credential scope, log redaction and exact upgrade arguments; CI compiles and links desktop | Complete native media/GUI, package and cancellation integration tests. |
| L-01 | Pinned rustfmt/clippy available | Format and enable strict lint gate after source compiles. |
| L-02 | No dependency replacement yet | Resolve block v0.1.6 warning and track dependency advisories. |
| L-03 | Clear obsolete dependency readiness message | Verify status transitions in GUI. |

Source changes are not verification. The branch remains a draft until the native matrix, lockfile audit, real process and package-manager tests, and remaining release controls are complete. No repository protection settings are assumed.

## Current advisory remediation

RUSTSEC-2026-0459: upgrade rusqlite from 0.37 to 0.41.1, with explicit libsqlite3-sys minimum 0.39.1 and bundled feature. CI must confirm resolved version and a clean vulnerability result. Disable unused Iced GPU and automatic theme features, retain software rendering and application-managed theme; update rfd to 0.18.0 (native dialog backend). The goal is to remove unnecessary affected dependencies, not suppress warnings. Remaining audit findings must be individually reviewed. The actual workspace Cargo.lock is committed. Iced 0.14.0 uses software rendering and the native system theme API; the active normal/build graph gate excludes iced_wgpu, cryoglyph and lru on all supported targets. The full lockfile still includes optional lru 0.16.4 through cryoglyph (RUSTSEC-2026-0253); strict audit remains enabled without suppression. No publication.
