# Rust security remediation — work in progress

Baseline: cc8ada44289774d8276b4c2b85c0dbf83a8e4c3b (PR #2).
Development freeze: do not merge this draft or publish a Rust prerelease until the required gates pass. WinForms is unaffected.

## Phase 1 — security and data integrity

| Finding | Current source changes | Remaining verification / work |
|---|---|---|
| H-01 | Normal-user-only startup; no implicit adjacent portable-tool execution; selected paths shown; safe subprocess working directory | Explicit trust/approval and identity binding for untrusted candidates; reject path substitution; validate known package-manager locations and executable aliases on each OS. PATH and existing installed tools remain a trust boundary. |
| H-02 | Windows process-wrap Job Object, Unix group termination during drain, pipe error distinction, bounded capture, separate package runner | Native Windows process-tree tests, inherited pipe/descendant exit cases, job behavior on failed assignment, detached descendants and crash containment. Do not equate group containment with a sandbox. |
| H-03 | Read-only scoped Firefox database access, Netscape filtering, restricted per-session files and startup recovery | Test real Firefox/LibreWolf profiles and ACLs; verify failure/cleanup behavior and handling of surviving child processes. Older global-temp sessions are not blindly removed. |
| M-01 | Atomic settings replacement, valid backup recovery, corruption fail-closed, reset sign-in consent on backup recovery | Run settings tests on all OSes; fault injection and UI feedback for recovery. |
| M-05 | Conservative URL/header redaction, bounded logs, suppression of authenticated diagnostics, download-folder masking | Broader secret/path redaction, tests for unusual and multiline output, audit error/status channels. |

## Phase 2 — reliability

| Finding | Current source changes | Remaining verification / work |
|---|---|---|
| M-02 | Exact WinGet scope, selected executable identity by canonical path, active Homebrew keg checks | Test real portable WinGet user/machine installations and multiple Homebrew prefixes; verify package identity/ownership after update; tighten trust. |
| M-03 | Separate non-interrupting package transaction path, five-minute long-running notice | Real package tests, safe stalled operation recovery and explicit authorization UI; no forced kill of package transactions. |
| M-04 | Typed update availability; disable Update unless confirmed; recheck before execution | Test real output, pinned/no-update/unknown and localized WinGet scenarios. |
| M-06 | Check required yt-dlp options, stricter version parsing | Validate Deno version and FFmpeg capabilities; test compatible/outdated versions. |
| M-07 | Not yet implemented | Verify final output and distinguish existing, completed, failed and cancelled files. |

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
