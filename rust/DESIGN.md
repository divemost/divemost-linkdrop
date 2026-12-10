# Linkdrop UI contract — preserve Windows 0.23.0

This is a port, not a visual redesign. Reference the root Linkdrop.cs, Controls.cs, Theme.cs, ToolWindow.cs and Linkdrop.png. Reuse the exact approved logo, without re-drawing its chain.

## Main window
- Single settings gear in the header; Linkdrop wordmark and logo on the left. No separate theme, folder-opening or dependency-update buttons.
- Existing subtitle, link input and Paste; Content, Format and Quality in three aligned columns; save folder and Browse.
- Expandable Download details log, then the state label, progress bar and transfer statistics.
- Bottom actions: compact Cancel on the left, wide primary Download on the right. Disabled Cancel while idle. Enter starts only eligible downloads.
- Preserve the centered content cap (880–1120 logical px), compact layout, native desktop feel, restrained rounding, and existing relative typography.

## Settings
- General, YouTube sign-in and Advanced sections. General contains normal System/Light/Dark dropdown, dependency management and application updates.
- Dependency management: name with small muted version beside it; separate live status below. Update-all action; compact individual repair/manual actions only when necessary. Details above progress and live transfer stats.
- First successful setup is remembered; later startup checks in background. Block downloads when required tools are missing.
- Notify only confirmed updates, deferred during operations/modal dialogs. No credentials in update requests.

## Palette
Dark: background #161C1E, surface #20282B, text #EBF2F1, muted #BECDCD, primary #60D8C5, on-primary #0D2824, border #667B7C, track #354244.
Light: background #F6F9F8, surface #FFFFFF, text #19292B, muted #455759, primary #00645B, on-primary #FFFFFF, border #849997, track #DAE7E4.
Logo: use the existing PNG asset; flat dark teal and mint. No gradients or shadows.

## Acceptance
Compare Windows, Linux and macOS captures at representative scaling and in both themes against the approved Windows UI. Keep settings, single-instance activation, anonymous-first downloads, batch behavior and cancellation consistent. Do not label unfinished UI controls or unimplemented behavior as working. Support keyboard navigation, visible focus, screen-reader labels, usable long paths and text, and native file dialogs.
