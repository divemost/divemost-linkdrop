# Linkdrop 1.17 engineering audit

**Baseline:** Linkdrop 1.16 source archive. **Status:** release candidate; Windows validation pending. Scope: source-level review of the main form, process orchestration, dependency manager, cookie parsing, browser discovery, theming, controls, scrolling and packaging. Impeccable audit/optimize/harden/polish guidance consulted; launcher and independent reviewer unavailable. The mobile-native audit rubric is not directly applicable to WinForms, so no artificial score is assigned.

## Findings and remediation

| ID | Priority | Finding in 1.16 | Change in 1.17 |
|---|---|---|---|
| E01 | High | Cancel and close synchronously wait for process termination on the UI thread; lifecycle overlaps with completion. | Asynchronous tree cancellation, deferred close, deferred completion until cancellation callback finishes. Best-effort termination only. |
| E02 | High | Retry decisions search a concatenated log including ordinary output; a title or unrelated error may trigger authentication. | Separate diagnostic classifier; saved authentication only on explicit YouTube extractor authentication errors, before media starts. No retry on cancellation, unknown completion or already-authenticated attempt. |
| E03 | High | Cookie temporary file inherits the parent ACL; failure messages may expose the temporary location. | Unique per-attempt directory with protected current-user ACL, nonrecursive cleanup, generic cleanup warning. Crash residue remains possible. |
| E04 | Medium | Size check occurs before opening cookie file. | Check length on the open read-only stream using FileShare.Read. |
| E05 | Medium | Every output line posts a UI callback and appends/scans the log individually; accumulated string allocations. | 80 ms UI batch timer; queue capped at 2048 entries and 512 Ki characters, line size capped at 8192; classification before dropping display lines. Final drain after EOF. |
| E06 | Medium | Native log follows end on every append; reading older details is interrupted. | Bounded append with preservation of selection/scroll where feasible; follows end when already there. Trimming old content may reset scroll. |
| E07 | High | Dependency upgrades wait indefinitely; parent exit can be followed by indefinite redirected output wait. | 10/15 minute update timeouts; three-second dependency pipe drain; five-second download pipe drain; unverified completion does not report success. |
| E08 | Medium | Sign-in method/path saved in separate registry mutations. | One registry MultiString selection, legacy read fallback. Legacy authorization cleared on best-effort basis when new selection saved. |
| E09 | Medium | Download processes run with selected output folder as working directory. | Neutral Windows system directory as child working directory; existing absolute executable and output paths retained. This is not a sandbox. |
| E10 | Medium | Explicit authentication test can run with no method configured. | Require a saved method selection for explicit testing. |
| E11 | Low | Previous download folder may override a newly selected folder for Open folder. | Clear cached folder when the folder field changes. |
| E12 | Low | Duplicate quality resets, progress invalidation, repeated form handle event registration. | Suppress redundant updates; maintain one event registration. |
| E13 | Low | Some owned icons, logo and launched shell process wrappers were not explicitly disposed. | Explicit disposal on form/control lifetime or immediately for shell launches. |
| E14 | Low | Browser profile INI read unbounded. | Size-limited stream read. |
| E15 | Medium | Failed WinGet listing could be parsed as a managed package. | Only successful output can establish a package ID match. |

## Preservation and UI review

The existing icon and custom controls are retained byte-for-byte. Existing source codec selections, media argument construction, first-launch setup, theme palette, layout, anonymous-first behavior and supported browser choices remain in place. The progress control suppresses redundant paints; the log batches updates. No speed or memory claim is made without Windows measurements. Some native dialogs, rich-text scrollbars, combo popups and high-contrast rendering remain OS-dependent. Accessibility and DPI behavior are not certified.

## Residual risks / deferred work

- Process termination uses taskkill with a root-process Kill fallback. It is not a Windows Job Object guarantee: detached or protected descendants may survive, especially after a crash. Test cancel during FFmpeg and Deno processing and after child creation. Do not treat cancellation as confirmed child cleanup.
- Authenticated Gecko profile reads remain broader than YouTube-only; the existing warning and saved opt-in are retained. External yt-dlp handles browser access. Use a dedicated profile. An interrupted cookie-file session may leave a restricted plaintext copy; remove it after confirming no Linkdrop process is active. The original supplied export remains the user's responsibility.
- Dependency manager trusts executables in the application tools directory, WinGet links and PATH. It does not cryptographically pin package hashes or publishers itself; WinGet and the external updater are separate trust boundaries. Use a trusted installation directory; never distribute user-supplied binaries or cookies.
- Dependency update streams still post individual live UI notifications. Background scan completion callbacks and tool availability changes need stress tests. Timeout may leave a partially installed package.
- Source-level changes are not a full architectural rewrite. MainWindow remains large; further separation of tool resolution, configuration, and download argument generation can follow after the Windows regression baseline is green.
- GDI handle counts, keyboard navigation, accessibility, DPI behavior, native text wrapping, process lifetime, disk-full recovery, and performance remain unmeasured on Windows. The application is unsigned.
- Error parsing depends on yt-dlp diagnostic strings. New wording may require an explicit sign-in test or a classifier update. The fallback intentionally errs toward not using cookies.

## Validation and release gate

1. Extract the archive in a trusted folder. Run `Run regression tests.cmd`; require a successful exit. Tests use synthetic data only: Windows argument quoting, URL validation, retry decisions, bounded log buffer, EOF timeout, cookie domain/expiry/normalization and file size checks. No Windows compiler was available during authoring; these tests have not run here.
2. Run `Build Linkdrop.cmd` and confirm version 1.17. Test clean first startup, ordinary startup, missing tools and WinGet update/unknown status. Check timeouts with a controlled mock executable; never use real credentials in a test fixture.
3. Test an authorized public video, video-only, audio-only (original and conversion), explicit codecs, and an unavailable format. Confirm ordinary downloads do not access sign-in. Test saved sign-in with your own authorized account, rejection and revocation. Test manual cookie import with a synthetic file first.
4. Cancel during extraction, download and postprocessing; close while active; verify no orphan processes and no temporary cookie copies. Test repeated cancel/retry and rapid output. Check folder permissions, read-only and disk-full failures.
5. Check scrolling with keyboard, mouse wheel, thumb drag and high contrast. Verify top/bottom, selection preservation, long log trimming, both themes, and 100/125/150/200% DPI. Verify dialogs and dependency updates.
6. Compare 1.16/1.17 using the same machine and workload: startup time to first frame, UI response during download and cancel, private bytes, GDI handles, and CPU while idle/receiving output. Repeat runs. Do not claim optimization results until measured.
7. Code-sign the distributable if possible. Keep 1.16 as rollback until all release tests pass (saved sign-in may need reconfiguration on rollback).


## 1.18 batch-download extension

The 1.17 audit above remains the baseline, not a new independent security or runtime audit. The 1.18 changes add a bounded, canonicalized, sequential queue (100 unique videos), per-item anonymous-first attempts, batch summaries, failure URLs, and whole-queue cancellation. Ordinary per-video failures advance; unverified process completion, process start failure or failed temporary-cookie cleanup stop the queue. Progress refers to the current item, not aggregate bytes. The existing diagnostic test/inspection functions use the first video only. Download settings are disabled throughout active processing. The queue is in memory only. Existing authentication and format argument generation are retained.

New Windows regression cases cover parsing, duplicate IDs, invalid/empty lists, limits, progression after failure and result reporting. Windows runtime validation remains pending: test three authorized videos, a valid/failed/valid sequence, cancellation during extraction and postprocessing, and a fresh anonymous attempt for each item after an authenticated retry. Retain the prior build until validation is complete.

## 1.19 follow-up: mandatory setup and progress

- Prior setup marker no longer authorizes opening the main window. Every launch
  requires the setup dialog to return OK and confirm local tool readiness.
- Startup has one explicit install action; no bypass. WinGet installs the latest
  applicable catalog versions for missing or managed packages. Usable unmanaged
  packages are preserved; their latest-version status is not guaranteed.
- Download progress and dependency progress are below their respective logs.
- WinGet output, where available, is parsed for progress percentages or byte
  counts (displayed byte counts are rounded, so derived percentages are approximate).
  On recent WinGet versions with no console, progress may be unavailable; the
  bar remains indeterminate and displays the current tool number/name.
- Added synthetic parsing and return-code tests. No WinGet COM integration or
  runtime change. Actual installation, compilation, DPI and progress rendering
  remain pending Windows testing.

## 1.20 follow-up: dependency transfer telemetry

- WinGet byte-count reports now retain both transferred and total size.
- Speed is an estimate based on monotonic receipt timestamps and a minimum
  one-second sample window. Stale reports (over five seconds), unchanged
  counts and completed transfers do not imply a current transfer rate.
- Elapsed time continues when WinGet supplies no progress, including installer
  processing. No network activity is inferred from elapsed time.
- Added synthetic regression tests for parsing, rate calculation, stale data,
  out-of-order reports and reset. Windows compilation and live rendering pending.

## 1.21 follow-up: dependency row state

- The 1.20 scan showed the initial status throughout the install loop. Shared
  row rendering now separates compact versions from status. Per-package local
  and catalog verification runs before advancing. No success is inferred from
  download completion alone. Failed changes are labelled explicitly.
- Update all uses the same sequential WinGet path as individual changes.
  Only verified managed updates are selected; external tools remain untouched.
- New tests cover compact version extraction and status classification.
  Windows runtime, DPI rendering and WinGet integration remain unverified.

## 1.22 follow-up

- Accept HTTP/HTTPS media links and delegate extractor selection to yt-dlp. Only canonical direct YouTube videos can trigger saved authentication or YouTube client retries. Non-YouTube links preserve their query strings and fragments. No new site-specific authentication. One media item per link.
- Hide normal per-package update actions in favor of Update all; keep compact repair and manual actions. Smaller version labels.
- Area-resample the approved icon into all ICO sizes; render header image once per actual pixel size.
- New WinGet installs request user scope; managed updates and repairs retain scope.
- Windows compilation, mixed-site live downloads, standard-account installation and DPI/icon rendering remain unverified.

## 1.23 — Main window action hierarchy
- Settings gear uses the existing rounded button and theme palette, including
  high contrast, a tooltip and accessible name. The existing sign-in dialog
  is now Settings with explicitly labelled YouTube sign-in and Advanced tabs.
- Removed the Open folder button and its now-unused destination cache.
- Reordered fixed rows so the Cancel/Download pair is the last row, below the
  disclosure/log, progress and dependency footer. The header has room for the
  expanded appearance choices and Settings. Tab order follows root row order.
- Download logic, credentials, dependency manager and icon artwork unchanged.
- Source and archive verification only; Windows build, keyboard traversal,
  high contrast, DPI scaling and real download/cancellation need local testing.

## 0.23.0 — startup and single instance

- A version-independent per-user, per-session named mutex is acquired before any setup or main window appears. An auto-reset named event requests activation of the existing window; Windows may restrict foreground activation. The lock is held for the complete UI lifetime and released on exit; abandoned mutex ownership is recovered.
- Setup completion is recorded only after the required tools are verified. Later launches open directly and independently verify readiness before enabling downloads. Removing the marker re-runs setup.
- Windows tests still required: simultaneous starts, second launch during setup or a modal dialog, minimized window activation, abnormal termination and restart, different Windows users, missing dependency after successful setup.

## 0.24.1 — per-user installer

- NSIS installer (`installer/Linkdrop.nsi`), built in CI from the files in the tested ZIP. Installs to `%LOCALAPPDATA%\Programs\Linkdrop` without elevation, with a Start menu shortcut, an optional desktop shortcut and an HKCU Apps entry.
- The uninstaller deletes only the files it installed. A user-added `tools` folder next to `Linkdrop.exe` is kept. App data (`%LOCALAPPDATA%\Linkdrop`, `HKCU\Software\Linkdrop`) is removed only when chosen.
- Verified under Wine: silent install, install over an existing copy, silent uninstall (tools folder and settings kept; shortcut and Apps entry removed).
- Windows tests still required: interactive pages at 100–200% scaling, SmartScreen on the unsigned installer, upgrade while Linkdrop is running (Retry/Cancel prompt), uninstall with settings removal, a standard (non-admin) account, and first-run setup after installation.
