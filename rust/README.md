# Linkdrop Rust — 0.25.0-alpha.1

Experimental Rust/Iced port. Windows x64 is the public alpha target; Linux x64 and macOS arm64/x86_64 are development builds. WinForms 0.24.0 is the UI reference. Rust uses separate settings.

## Dependencies

Linkdrop reuses existing installations of yt-dlp and FFmpeg (including FFprobe).
For full YouTube support it prefers Deno 2.3+ or falls back to Node.js 22+.
Other downloads can work without a JavaScript runtime. No media tools are bundled.

Windows uses WinGet, and macOS uses Homebrew if installed. When required tools are missing, first-run setup
attempts to install missing packages once, and Manage dependencies offers
Install missing and Update actions. It does not install a second copy of an
already detected or registered tool. Installers may request OS authorization.
Install App Installer or Homebrew separately if the package manager is absent.

On Linux, use the distribution's native package manager. Linkdrop checks the
active executable's package ownership and locally available updates using APT,
DNF or Pacman. It does not initiate privileged or system-wide Linux upgrades.
Homebrew is not required on Linux.

- Debian/Ubuntu: `sudo apt install yt-dlp ffmpeg nodejs`.
- Fedora: `sudo dnf install yt-dlp ffmpeg-free nodejs`; a full FFmpeg build
  may be needed for all supported encoders.
- Arch: `sudo pacman -Syu --needed yt-dlp ffmpeg nodejs` (normal full system update,
  not a partial upgrade).

Package versions vary by distro. If the repository's Node.js is below 22 or
yt-dlp is outdated, use a supported installation method instead. For immutable
systems use the OS-supported software installation workflow; tools must be
available to the host app.

Existing PATH entries, standard package-manager locations and Windows registry
paths are searched. Compatible tools are reused without executable approvals.
The dependency manager reports the package catalog status, not independent
upstream release availability. Unknown ownership or unavailable metadata
is reported as unverified. Run Linkdrop as a normal user.

## Build from source

Rust 1.100.1 is pinned in the workspace toolchain file. The reviewed Cargo.lock is committed; use locked builds.

Install stable Rust and the platform build prerequisites (MSVC build tools on Windows, Xcode Command Line Tools on macOS, desktop development libraries on Linux).

```sh
cd rust
cargo test --locked --workspace
cargo build --locked --release -p linkdrop-desktop
```

Run `rust/target/release/Linkdrop.exe` on Windows or `Linkdrop` on Linux/macOS, or the CI-produced macOS .app.

## Current implementation and limitations

HTTP(S) URL validation and sequential batches, typed video/audio options, yt-dlp subprocess management, cancellation, bounded event/log queues, anonymous-first direct YouTube sign-in retries, temporary cookie preparation, cross-platform dependency discovery, settings persistence and instance locking. Iced uses the original logo, colours, compact action row and description/control settings layout.

- Practical GUI/download/setup tests and dependency compatibility checks are required before advertising parity.
- Settings use in-window pages. System theme sampled at startup. The Iced software renderer is selected to reduce the dependency graph; visual parity and performance require smoke testing. Single-instance guard prevents another Rust instance but does not activate the existing one or coordinate with WinForms.
- No automatic application replacement or signed update verification yet; the app opens GitHub releases.
- Process supervision now uses a Windows Job Object for contained processes, Unix process groups, and a separate non-interrupting package transaction runner. Validate cancellation, inherited pipes and credential cleanup before distribution; process containment is not a sandbox.
- Firefox/LibreWolf profiles are detected automatically; manual browsing is also available in Cookies & sign-in. Only YouTube cookies from the default, unpartitioned browser context are read via read-only SQLite access. Container-specific/partitioned cookies are excluded; if the profile is incompatible, use an explicitly exported YouTube cookie file. No cookie data is persisted in settings. Private temporary sessions are recovered after abnormal closure.
- No code signing or resolved Rust dependency license audit yet. macOS development artifacts use ad-hoc signing; Developer ID signing/notarization and minimum OS compatibility remain outstanding.
