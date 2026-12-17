# Linkdrop

Lightweight desktop video and audio downloader powered by yt-dlp and FFmpeg. Windows preview, with a Rust/Iced cross-platform port planned on `feat/rust-port`.

## Windows preview (0.24.1)

- Native WinForms interface; no web runtime or separate .NET SDK needed.
- Single and sequential batch downloads, audio/video formats and quality selection.
- Optional YouTube sign-in, used only after an eligible anonymous attempt fails or an explicit test.
- One background check per launch. **Settings → Dependencies** shows the results, a **Check again** button and WinGet actions.
- Deno 2.3+ and Node.js 22+ are optional alternatives for sites that require JavaScript.
- One running instance per Windows user/session. Settings groups General, Cookies & sign-in and Advanced under Preferences. About links to GitHub releases.

Download only media you have permission to save. Site compatibility depends on yt-dlp; DRM-protected media is not supported.

Install with `Linkdrop-<version>-Windows-Setup.exe` from [Releases](https://github.com/divemost/divemost-linkdrop/releases): a per-user install, no administrator rights, with an uninstaller. The portable ZIP is still published.

### Build and test

Windows with .NET Framework 4.8 and the included Framework compiler: run `Run regression tests.cmd` and `Build Linkdrop.cmd`. See [README.txt](README.txt) for instructions and [AUDIT.md](AUDIT.md) for limitations and outstanding tests. This is a preview, not a fully validated release. The application currently links to GitHub Releases; a signed self-updater is not implemented.

The installer is built in CI from the tested ZIP with NSIS (`installer/Linkdrop.nsi`). Locally: `makensis -DVERSION=<version> -DSTAGE=<absolute path to a folder with the ZIP contents> installer/Linkdrop.nsi`.

## License

Linkdrop source is licensed under GNU GPL version 3 or (at your option) any later version, SPDX `GPL-3.0-or-later`. See [LICENSE](LICENSE) and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
