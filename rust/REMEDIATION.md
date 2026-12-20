# LinkDrop Rust release checklist

Prioritize a small, maintainable video downloader, reliable media handling and real-world testing. Do not fork dependencies merely to remove an informational warning. Windows Forms is unchanged.

## Keep the existing safety work

- Normal-user execution, automatic installed-tool detection and compatibility checks. No executable approval receipts. Transient package-manager identity checks remain.
- Process cleanup and cancellation; package updates are never forcibly killed.
- Private browser-cookie handling, scoped temporary files, redacted logs and atomic settings.
- Verify media output using the reported final path and FFprobe.
- Reuse existing yt-dlp, FFmpeg and Deno installations; do not bundle or install duplicate copies.

## Dependency policy

Use official upstream Iced 0.14.0 with software rendering, PNG assets and the previously validated zbus 6 Linux theme integration. The experimental local renderer patch was removed to avoid ongoing framework maintenance. Commit Cargo.lock and use locked builds on all platforms.

Cargo audit denies new advisories and warnings, except for two individually reviewed exceptions:

| Advisory | Resolved version | Reason for exception |
|---|---|---|
| RUSTSEC-2026-0253 | lru 0.16.4 | Reported panic-safety/use-after-free issue. Only an optional GPU dependency in the full lockfile. CI must fail if lru, cryoglyph or iced_wgpu becomes active in any supported target's normal/build dependency graph. This is not a claim that the package is safe. |
| RUSTSEC-2026-0192 | ttf-parser 0.25.1 | Unmaintained font parser, active in text rendering. No specific vulnerability identified in this advisory; accept maintenance risk in preference to maintaining a private GUI fork. Reassess upon a new security advisory or supported upstream update. |

Exceptions apply only to the listed advisory IDs and versions; CI checks the versions, and all other advisories remain enforced. Review exceptions when updating dependencies and before each release; remove them when upstream fixes permit. An audit pass under this policy is not a zero-advisory audit.

## Before the first Rust prerelease

- [ ] Native locked build and automated tests pass on Windows x64, Linux x64 and both macOS architectures.
- [ ] Security policy checks pass.
- [ ] Test real video and audio downloads, batch links, duplicates, cancellation, existing output and FFprobe checks.
- [ ] Test dependency discovery/update on real supported systems, including automatic detection after replacement and restart recovery.
- [ ] Test browser sign-in fallback, cookie renewal and error redaction with non-sensitive test data.
- [ ] Verify GUI appearance, theme switching and settings recovery.
- [ ] Review remaining code for obvious correctness and safety issues; use standard Rust formatting, keep refactors targeted.
- [ ] Produce release checksums and verify the intended package. Signing is desirable where credentials and platform support exist; SBOM and elaborate provenance are not prerelease blockers.

No automatic merge or publication. Tim approves the release. Previous detailed findings and experimental patch history remain available in Git.
