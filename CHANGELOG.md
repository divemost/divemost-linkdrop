# Changelog

## 0.24.1 — Windows prerelease

- Integrated the Windows title controls and a lighter Settings gear into the main window. The taskbar uses the Linkdrop icon.
- Grouped preferences on one page. Dependencies shows the background check and a manual refresh. About links to Linkdrop updates.
- Made Deno and Node.js optional. Access tests and anonymous format listings need only yt-dlp and an appropriate video link.
- New per-user Windows installer (no admin rights) with Start menu entry, optional desktop shortcut and uninstaller; app settings are kept unless removal is chosen.
- Status explanation sits directly under the status line again; Cancel / Download stay the last row.
- The window shrinks back when the explanation clears instead of leaving an empty band.
- General settings rows grow to fit long descriptions instead of clipping them.
- Releases publish only on an explicit opt-in (tag, manual run or publish commit) and never silently skip a different commit.

## 0.24.0 — Windows prerelease

- Compact progress bar and right-aligned Cancel / Download controls on one row.
- Remove redundant idle instruction and collapse unused details space.
- General settings: label and description left, matching control right.

## 0.23.0 — Windows preview

- Retain the approved flat chain icon, themes, download options and sequential mixed-site batches.
- One Settings gear in the header; appearance dropdown, YouTube sign-in, advanced options and dependency manager in Settings.
- Dependency update notifications only for confirmed available updates.
- Setup window only until successful first-run verification; subsequent background readiness checks prevent downloads if tools are missing.
- One instance per Windows user/session; second launch requests activation of the existing window.
- Manual GitHub release link; signed automatic application updates are pending.
- New startup changes and the public-release build require Windows validation.
