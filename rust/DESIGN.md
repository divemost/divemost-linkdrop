# Linkdrop UI contract — preserve Windows 0.24.0

This is a port, not a visual redesign. Reference the root Linkdrop.cs, Controls.cs, Theme.cs, ToolWindow.cs and Linkdrop.png. Reuse the exact approved logo, without re-drawing its chain.

## Main window
- Single settings gear in the header; Linkdrop wordmark and logo on the left. No separate theme, folder-opening or dependency-update buttons.
- Existing subtitle, link input and Paste; Content, Format and Quality in three aligned columns; save folder and Browse.
- Expandable full-width Download details log with a stable rotating chevron and bottom anchoring, then the state label, progress bar and transfer statistics.
- Footer: progress track on the left, compact Cancel and Download buttons on the right in the same row. Only show meaningful transfer/error text underneath; no redundant idle instruction. Disabled Cancel while idle. Enter starts only eligible downloads.
- Preserve the centered content cap (880–1120 logical px), compact layout, native desktop feel, restrained rounding, and existing relative typography.

## Settings
- General, Cookies & sign-in and Advanced sections. General uses horizontal settings rows: label and description on the left, aligned dropdown or button on the right. Normal System/Light/Dark dropdown, dependency management and application updates.
- Dependency management: name with small muted version beside it; separate local verification status below, GitHub link on the right. Check again, GitHub links and an optional Update action for verified WinGet or Homebrew packages. Install missing dependencies through WinGet/Homebrew; on Linux use native package-manager instructions. Reuse installed tools. No bundled downloads.
- First successful setup is remembered; later startup checks in background. Block downloads when required tools are missing.
- Check package-manager catalog status for recognized packages and show available updates; no independent upstream checks. Preserve the application release link.

## Palette
Dark: background #161C1E, surface #20282B, text #EBF2F1, muted #BECDCD, primary #60D8C5, on-primary #0D2824, border #667B7C, track #354244.
Light: background #F6F9F8, surface #FFFFFF, text #19292B, muted #455759, primary #00645B, on-primary #FFFFFF, border #849997, track #DAE7E4.
Logo: use the existing PNG asset; flat dark teal and mint. No gradients or shadows.

## Acceptance
First prerelease is Windows x64 only. Compare Windows captures at representative scaling and in both themes against the approved Windows UI. Keep settings, single-instance activation, anonymous-first downloads, batch behavior and cancellation consistent. Do not label unfinished UI controls or unimplemented behavior as working. Support keyboard navigation, visible focus, screen-reader labels, usable long paths and text, and native file dialogs.
