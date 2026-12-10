# Linkdrop Rust — 0.25.0-alpha.1

Experimental Rust/Iced port. Windows x64 is the public alpha target; Linux x64 and macOS arm64/x86_64 are development builds. The WinForms 0.24.0 prerelease remains the reference. The Rust executable is a separate preview and does not migrate or overwrite the Windows settings.

## Build
Install stable Rust with MSVC build tools. From the repository root:
- cargo test --manifest-path rust/linkdrop-core/Cargo.toml
- cargo build --release --manifest-path rust/linkdrop-desktop/Cargo.toml
- Run rust/linkdrop-desktop/target/release/Linkdrop.exe.

### macOS development builds
Install Xcode Command Line Tools and stable Rust for development. Homebrew is optional; the application can reuse existing tools or install missing standalone binaries for the current user.
Run the same Cargo commands above on macOS, then open the executable from Terminal or the CI-produced Linkdrop.app. Finder launches discover native Homebrew paths even without the shell PATH. CI creates separate Apple Silicon and Intel .app ZIP artifacts; these are ad-hoc signed for development only, not Developer ID signed or notarized. The oldest supported macOS version is not yet established. Do not bypass system security checks for untrusted downloads.

### Linux development builds
Install the required desktop libraries. Build with Cargo or use the Linux development artifact. Existing system media tools are reused; missing tools can be installed by Linkdrop without root. Distribution packages are not yet provided.

## Implemented in source
HTTP(S) URL validation and sequential batches, typed video/audio options, yt-dlp process execution, cancellation, bounded event/log queues, anonymous-first direct YouTube sign-in retries, temporary cookie preparation, cross-platform dependency discovery and verified per-user installation, live package status, settings persistence and instance locking. Iced UI uses the existing logo, theme colours, compact progress/action row, General settings description/control rows, sign-in and advanced pages, and dependency notifications.

## Release gates / known limitations
- Windows compilation, regression tests and live GUI/download/setup tests are required before advertising parity.
- Settings and notifications currently use in-window pages, not separate native dialogs. System theme sampled at startup. Single-instance guard prevents another Rust instance but does not activate the first or coordinate with WinForms.
- Dependency installation and updates use standalone downloads, not package-manager commands. Only Linkdrop-managed tools receive automatic update offers; external versions are left alone. Slow or offline upstream requests may delay readiness checks. No automatic application replacement or signed update verification yet; the app opens GitHub releases.
- Process-tree termination is best effort, not a Windows Job Object. Validate cancellation, inherited pipes and credential cleanup before distribution.
- Firefox/LibreWolf profile selection is manual. No automated profile discovery. No cookie data is persisted by settings.
- No code signing or resolved dependency license audit yet; do not treat as production-ready. Only ship Windows x64 as a clearly marked public alpha after build/tests and review. Linux/macOS development artifacts are not public releases; native GUI validation, platform-specific packaging review and macOS Developer ID signing/notarization remain outstanding.

## Managed dependencies — development security contract

- Search inherited PATH, Windows registry PATH/App Paths, WinGet links, common Scoop/Chocolatey/user locations, Homebrew/MacPorts and portable tools before any installation. Check all discovered candidates and run version probes. FFmpeg and FFprobe must be a matched pair from the same directory. No exhaustive disk scan; nonstandard locations should be added to PATH or the portable tools folder.
- Existing usable external binaries take precedence. External installations found but unusable require external repair; never install a second copy automatically. Recheck immediately before a managed installation. Previously created managed copies are not silently deleted if a new external version appears.
- Store owned binaries under the current user's local application data directory, in private staged generations. The old active receipt is replaced only after checksum, extraction and executable checks succeed. Never modify PATH, registry, system folders or external executables. Retire a superseded verified managed generation after successful activation; preserve invalid or orphaned data for manual review.
- yt-dlp and Deno: their official GitHub releases. FFmpeg on Windows/Linux: FFmpeg-Builds/FFmpeg-Builds, currently the 9.1 static GPL release branch. macOS: candidate static FFmpeg/FFprobe builds from vanloctech/ffmpeg-macos. That third-party provider requires source/build provenance and licensing review before public distribution. A future stable FFmpeg branch transition needs a catalog change.
- Require the SHA-256 digest in the HTTPS GitHub release asset metadata; missing digest, unexpected asset, redirects to other domains, wrong size or hash cause a hard failure. This authenticates the GitHub transport and checks asset integrity, not an independent publisher signature. Publisher signing, provenance verification, dependency license review and an anti-rollback policy remain release gates. Do not present this as a signed dependency update system.
- Extract only the expected executable names, refuse unsafe archive paths, enforce input and expansion limits, and check hashes again at startup for managed binaries. Test direct downloads and executable compatibility on each OS/architecture before release. Windows ARM64 and Linux ARM64 asset selections are included in source, but are not yet build targets.
