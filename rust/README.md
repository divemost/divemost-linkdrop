# Linkdrop Rust — 0.25.0-alpha.1

Experimental Rust/Iced port. Windows x64 is the public alpha target; Linux x64 and macOS arm64/x86_64 are development builds. WinForms 0.24.0 is the UI reference. Rust uses separate settings.

## Required dependencies

Linkdrop is distributed without yt-dlp, FFmpeg, FFprobe or Deno. Install and maintain these tools yourself. Linkdrop checks existing installations, displays their versions and links to the projects. It never installs missing dependencies or distributes binaries. You can explicitly approve upgrades of existing, verified WinGet or Homebrew packages from the dependency manager.

- [yt-dlp](https://github.com/yt-dlp/yt-dlp) — [releases](https://github.com/yt-dlp/yt-dlp/releases)
- [FFmpeg and FFprobe](https://github.com/FFmpeg/FFmpeg) — [binary download instructions](https://ffmpeg.org/download.html)
- [Deno](https://github.com/denoland/deno) — [releases](https://github.com/denoland/deno/releases)

### Windows

WinGet is recommended if available (Microsoft App Installer). Run the following in a terminal **only for packages that are missing**:

```powershell
winget install --id yt-dlp.yt-dlp --exact
winget install --id Gyan.FFmpeg --exact
winget install --id DenoLand.Deno --exact
```

Scoop, Chocolatey and standalone binaries are also supported when the executables are available in the discovered locations. Restart Linkdrop after changing PATH if needed.

### macOS

Homebrew is not included with macOS. If you choose this recommended method, install Homebrew from [brew.sh](https://brew.sh) first, then install only the missing packages:

```sh
brew install yt-dlp ffmpeg deno
```

Homebrew is not a runtime requirement if the tools are installed by another method. Linkdrop searches the standard Homebrew and MacPorts locations even when launched from Finder.

### Linux

Homebrew is the recommended optional integration for in-app dependency upgrades, including on immutable desktops such as Bazzite. Install it from [brew.sh](https://brew.sh) if desired, then run `brew install yt-dlp ffmpeg deno` **only for missing tools**. Existing distribution-installed tools remain usable; do not install duplicate Homebrew copies just to enable the Update button.

Alternatively, use your distribution's package manager or trusted upstream downloads. Package versions and names vary by distribution. For Debian/Ubuntu, for example:

```sh
sudo apt install yt-dlp ffmpeg
```

Install Deno using its [official installation instructions](https://docs.deno.com/runtime/getting_started/installation/). Distribution packages can lag upstream versions, especially yt-dlp; consider the official standalone binary or pipx if the packaged version no longer works. On immutable distributions, ensure that tools are available to the host application rather than only inside a container. Do not mix package-manager and standalone copies unnecessarily.

### Detection and updates

- Existing PATH entries, Windows registry PATH/App Paths, WinGet links, common Scoop/Chocolatey/user locations, Homebrew/MacPorts and portable tools are searched.
- A working installation is reused; missing or broken executables are reported. FFmpeg and FFprobe must have matching versions in the same directory.
- Arbitrary custom locations are not scanned. Add intentionally installed standalone tools to PATH. Linkdrop no longer automatically runs executables merely because they are beside the application. Review selected paths in Manage dependencies. Before first use, approve the selected executable's resolved path and SHA-256; FFmpeg and FFprobe are approved together. A changed binary or retargeted link requires a new approval, including after package upgrades. Optional Homebrew/WinGet executables need separate approval before package checks. If an executable or WinGet alias cannot be fingerprinted, use the manual update method. These approvals establish local file identity, not publisher authenticity. Run as a normal user, never as administrator/root.
- The first successful verification is remembered. Subsequent startups verify tools in the background. Downloads require all tools to be verified. Use Settings > General > Manage dependencies > Check again after installing or updating them.
- Use the original installation method. For an executable verified to belong to a supported WinGet portable package or Homebrew formula, the manager offers an Update button. It checks the package manager's reported catalog status, not independent upstream release versions. Homebrew metadata may need refreshing with `brew update`; WinGet source or ownership uncertainty is reported conservatively.
- Updates are individually approved and target the exact existing package; the package manager may also upgrade dependencies or request authorization. Linkdrop does not elevate itself, install a package manager, modify PATH, run system-wide upgrades or terminate an active package transaction. APT, DNF, Pacman, Scoop, Chocolatey and standalone installations can be detected but must be updated externally in this version. Some WinGet installation layouts cannot be reliably associated with their package and remain manual.

## Build from source

Rust 1.100.1 is pinned in the workspace toolchain file. During remediation, the candidate Cargo.lock generated by CI must be reviewed and committed before locked local builds and release packaging can proceed.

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
- Firefox/LibreWolf profile selection is manual. Only YouTube cookies from the default, unpartitioned browser context are read via read-only SQLite access. Container-specific/partitioned cookies are excluded; if the profile is incompatible, use an explicitly exported YouTube cookie file. No cookie data is persisted in settings. Private temporary sessions are recovered after abnormal closure.
- No code signing or resolved Rust dependency license audit yet. macOS development artifacts use ad-hoc signing; Developer ID signing/notarization and minimum OS compatibility remain outstanding.
