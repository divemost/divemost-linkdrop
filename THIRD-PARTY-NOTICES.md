# Third-party software

Linkdrop invokes independently installed executables. The Windows source and application packages do not bundle these tools.

- [yt-dlp](https://github.com/yt-dlp/yt-dlp): Unlicense for project source; distributed builds may include GPL-covered components. Consult the license and release notices for the exact build installed.
- [FFmpeg](https://ffmpeg.org/legal.html): LGPL or GPL depending on build configuration; consult the distributor's notices.
- [Deno](https://github.com/denoland/deno): MIT and third-party notices.
- [WinGet](https://github.com/microsoft/winget-cli): MIT; provided by Microsoft App Installer.

If a future release bundles third-party binaries, audit the exact artifacts and satisfy their redistribution and corresponding-source obligations first. A Rust dependency/license audit is required before distributing the port.
