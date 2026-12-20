# Linkdrop — 0.25.0-beta.2

Beta 1 uses Rust and Iced. Windows and Linux have separate 64-bit x64 and ARM64
downloads. One Universal app supports Intel and Apple Silicon Macs on macOS 13+.
Linux builds require a graphical desktop and glibc 2.39 or newer. This beta
reuses the Rust alpha settings. Earlier WinForms settings remain separate.

## Dependencies

Linkdrop reuses existing installations of yt-dlp and FFmpeg (including FFprobe).
For full YouTube support it prefers Deno 2.3+ or falls back to Node.js 22+.
Other downloads can work without a JavaScript runtime. No media tools are bundled.

Startup checks run in the background. A download requested during the initial
check waits for the required tools only. Cancel also works while waiting.
Settings → Dependencies shows the latest results. Choose Check again to refresh.
Windows uses WinGet and macOS uses Homebrew. Choose Install for missing tools
or Update all for verified updates. Linkdrop does not install a second copy of an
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

## Windows beta

The unsigned per-user setup installs the same Rust executable as the portable
download in `%LOCALAPPDATA%\Programs\Linkdrop Rust`. The Start menu shortcut
is selected by default. The desktop shortcut is optional. Both builds share
Rust settings and a single-instance lock. Close one before opening the other.
WinForms remains separate. Run Linkdrop as a standard user.

The installer runs `Linkdrop.exe --warm-up` once so Windows scans the new file
during setup and loads the installed fonts. It exits with code 0 and opens no
window.

To package on Linux, install the MinGW-w64 cross compiler, NSIS 3 and the
Rust x86_64-pc-windows-gnu target. From the Rust workspace run

```sh
WINDRES=x86_64-w64-mingw32-windres cargo build --release --locked --target x86_64-pc-windows-gnu -p linkdrop-desktop
scripts/package-windows.sh target/x86_64-pc-windows-gnu/release/Linkdrop.exe target/preview
```

## Headless Debian UI testing

With the Linux build prerequisites, Python 3, Xvfb, xauth, dbus-x11, Openbox,
xdotool, wmctrl, ImageMagick, DejaVu fonts, yt-dlp, FFmpeg and Deno on PATH,
run `scripts/headless-ui.sh /tmp/linkdrop-screenshots` as a regular user.
It opens the compiled Iced app on a temporary X11 display with an isolated home,
downloads two locally generated videos over loopback, and captures both themes,
Settings and maximized windows. Windows-specific rendering needs a Windows host.

## Current implementation and limitations

HTTP(S) URL validation and sequential batches, typed video/audio options, yt-dlp subprocess management, cancellation, bounded event/log queues, anonymous-first direct YouTube sign-in retries, temporary cookie preparation, cross-platform dependency discovery, settings persistence and instance locking. Iced uses the original logo, colours, compact action row and description/control settings layout. The first window shows the logo and a small indeterminate loading bar until a background thread has parsed the installed fonts.

- Practical GUI/download/setup tests and dependency compatibility checks are required before advertising parity.
- Settings opens in a separate window. Preferences includes appearance, YouTube sign-in and advanced options. To test access or list formats, enter one video link. About opens GitHub releases. The Iced software renderer is selected to reduce the dependency graph; visual parity and performance require smoke testing. Single-instance guard prevents another Rust instance but does not activate the existing one or coordinate with WinForms.
- New-version check: a few seconds after start, Linkdrop asks GitHub's public release list whether a newer version exists, using the system's own curl (built into Windows 10/11 and macOS; skipped on Linux if curl is missing). It is one anonymous HTTPS request that sends no links, settings or identifiers. A beta is offered newer betas and full releases; a full release only full releases. Turn it off in Settings → About.
- No automatic application replacement or signed update verification yet; a found update opens its GitHub release page.
- Process supervision now uses a Windows Job Object for contained processes, Unix process groups, and a separate non-interrupting package transaction runner. Validate cancellation, inherited pipes and credential cleanup before distribution; process containment is not a sandbox.
- Firefox/LibreWolf profiles are detected automatically; manual browsing is also available in Cookies & sign-in. Only YouTube cookies from the default, unpartitioned browser context are read via read-only SQLite access. Container-specific/partitioned cookies are excluded; if the profile is incompatible, use an explicitly exported YouTube cookie file. No cookie data is persisted in settings. Private temporary sessions are recovered after abnormal closure.
- Windows builds are unsigned. The Mac app is ad hoc signed and has no Apple notarization. See the release assets for checksums and third-party notices.
