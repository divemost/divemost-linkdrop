# Linkdrop Rust — 0.25.0-alpha.1

Experimental Rust/Iced port. Windows x64 is the public alpha target; Linux x64 and macOS arm64/x86_64 are development builds. The WinForms 0.24.0 prerelease remains the reference. The Rust executable is a separate preview and does not migrate or overwrite the Windows settings.

## Build
Install stable Rust with MSVC build tools. From the repository root:
- cargo test --manifest-path rust/linkdrop-core/Cargo.toml
- cargo build --release --manifest-path rust/linkdrop-desktop/Cargo.toml
- Run rust/linkdrop-desktop/target/release/Linkdrop.exe.

### macOS development builds
Install Xcode Command Line Tools, stable Rust, and Homebrew dependencies:
`brew install yt-dlp ffmpeg deno`.
Run the same Cargo commands above on macOS, then open the executable from Terminal or the CI-produced Linkdrop.app. Finder launches discover native Homebrew paths even without the shell PATH. CI creates separate Apple Silicon and Intel .app ZIP artifacts; these are ad-hoc signed for development only, not Developer ID signed or notarized. The oldest supported macOS version is not yet established. Do not bypass system security checks for untrusted downloads.

### Linux development builds
Install yt-dlp, FFmpeg (including ffprobe), Deno and the required desktop libraries. Build with Cargo or use the Linux development artifact. Distribution packages and automatic dependency installation are not yet provided.

## Implemented in source
HTTP(S) URL validation and sequential batches, typed video/audio options, yt-dlp process execution, cancellation, bounded event/log queues, anonymous-first direct YouTube sign-in retries, temporary cookie preparation, cross-platform dependency discovery and Windows WinGet install/update, live package status, settings persistence and instance locking. Iced UI uses the existing logo, theme colours, compact progress/action row, General settings description/control rows, sign-in and advanced pages, and dependency notifications.

## Release gates / known limitations
- Windows compilation, regression tests and live GUI/download/setup tests are required before advertising parity.
- Settings and notifications currently use in-window pages, not separate native dialogs. System theme sampled at startup. Single-instance guard prevents another Rust instance but does not activate the first or coordinate with WinForms.
- Dependency updates use WinGet on Windows; other OS installers are not implemented. Progress depends on available output. No automatic application replacement or signed update verification yet; the app opens GitHub releases.
- Process-tree termination is best effort, not a Windows Job Object. Validate cancellation, inherited pipes and credential cleanup before distribution.
- Firefox/LibreWolf profile selection is manual. No automated profile discovery. No cookie data is persisted by settings.
- No code signing or resolved dependency license audit yet; do not treat as production-ready. Only ship Windows x64 as a clearly marked public alpha after build/tests and review. Linux/macOS development artifacts are not public releases; native GUI validation, platform-specific packaging review and macOS Developer ID signing/notarization remain outstanding.
