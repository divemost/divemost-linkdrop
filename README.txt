LINKDROP 0.24.1 | Windows desktop downloader
========================================

INSTALL (RECOMMENDED)
- Run Linkdrop-0.24.1-Windows-Setup.exe. It installs for your Windows account
  only, into %LOCALAPPDATA%\Programs\Linkdrop, with no administrator prompt,
  and lets you choose shortcuts. Start menu is checked by default.
  Desktop is unchecked by default.
- The preview is unsigned. SmartScreen may ask you to confirm.
  Compare the file with SHA256SUMS.txt from the release first.
- Installing a newer version over an existing one keeps your settings.
- Uninstall from Settings > Apps. Your settings, saved sign-in choice and
  first-run marker are kept unless you tick "Settings and saved sign-in
  choice". A "tools" folder you added next to Linkdrop.exe is never removed.
- Silent install: Linkdrop-0.24.1-Windows-Setup.exe /S

BUILD AND RUN (ZIP OR SOURCE)
1. Extract the entire ZIP into a folder you own (e.g. Documents\Linkdrop-0.24.1).
2. For a compiled release, double-click Linkdrop.exe. If building from source,
   double-click Build Linkdrop.cmd; it uses the Windows .NET Framework 4.x
   C# compiler. No Python or separate SDK needed.
3. Linkdrop checks installed tools in the background on every launch.
   You can paste links and adjust preferences while the check runs. Open
   Settings > Dependencies to install or repair missing tools with WinGet.
   Each installation requires confirmation.
4. Afterwards, double-click Linkdrop.exe. The source and build script are not
   needed to run it. The EXE still needs the required tools and .NET Framework.

TOOL MANAGEMENT
- Downloads require yt-dlp and FFmpeg with FFprobe.
- Some YouTube videos also need a JavaScript runtime. Deno 2.3.0 or newer
  is preferred. Node.js 22 or newer works as an alternative. Both are optional.
- The active executables are discovered in an optional tools subfolder,
  WinGet links and the user/system PATH. The tool log shows their locations.
- WinGet checks installed packages and available updates from the winget source.
  Catalog failure or unmatched installations are shown as unknown, not current.
- Installs/upgrades are scoped to the selected package ID. Linkdrop does not
  elevate itself. Individual installers may request permission. The initial
  catalog check accepts the WinGet source agreement; selected package installs
  accept package/source agreements only after a confirmation prompt.
- For a usable, unmatched yt-dlp executable, its built-in updater is available.
  Local/unmatched FFmpeg and Deno builds may need manual updates. The app links
  to their download pages. A WinGet package match does not prove that the
  executable found on PATH is the same installation; check the logged path.
- Settings > Dependencies shows the latest results, including checks in
  progress. Opening the tab or reopening Settings reuses the same results.
  Select Check again at the top to refresh. Tool changes are verified after
  installation. Linkdrop checks for WinGet updates in the background.
- Settings > About shows the app version and links to GitHub releases.
- If WinGet is missing, install Microsoft App Installer or place trusted tools
  in the tools subfolder (including ffprobe.exe alongside ffmpeg.exe).

DOWNLOAD
Paste an HTTP or HTTPS media link from a supported website. Choose video + audio, video only, or audio
only; select a container or audio format, quality and destination. Download.
Under Settings > Preferences > Advanced, enter one video link and select
List available formats. This anonymous check uses yt-dlp and the saved
preferences. It shows stream IDs, codecs and resolutions in Download details
without downloading the video or saving changes in Settings.
MP4 selects MP4 video and M4A audio streams where available. It does not
transcode to H.264. MKV offers broader codec compatibility. Video only requires
an actual video-only stream. Resolution choices are ceilings, not guarantees.
Audio quality controls encoding, not source fidelity. FLAC/WAV do not recover
quality lost in the original YouTube stream. One video at a time; multiple links are queued.

COMPATIBILITY
Automatic uses yt-dlp's own client selection. Manual selection is available
for Android VR, embedded web, mobile web, web, TV, iOS and Android.
Fallback retries selected extraction/format errors before media transfer or
post-processing starts. It attempts default, Android VR, embedded web and
mobile web, skipping the initial client. It does not retry general network,
filesystem, cancellation or post-processing failures. The activity log names
all attempted clients. Detailed diagnostics enable yt-dlp verbose output in
anonymous mode only. Client selection is not age verification. YouTube can
still require authentication; no fake age or guaranteed bypass is implemented.

COOKIE EXPORT GUIDE
Open Settings > Preferences > Cookies & sign-in > Use an exported cookie file > How to export cookies to see this guide in the app.

Chrome / Edge / Helium / Brave:
https://chromewebstore.google.com/detail/get-cookiestxt-locally/cclelndahbckbenkjhflpdbgdldlbecc
Firefox / LibreWolf:
https://addons.mozilla.org/en-US/firefox/addon/cookies-txt/

1. Install a cookie export extension using one of the browser links above. Use only a trusted extension that exports locally.

2. Allow the extension to run in private windows:
   Chrome / Edge / Helium / Brave: open the extension's Details page and enable Allow in incognito (or InPrivate).
   Firefox / LibreWolf: open about:addons, select the extension and allow Run in Private Windows.

3. Close other private windows. Open a new private window, visit YouTube and sign in to your own account. Confirm that you can watch the intended video and complete any required verification in the browser.

4. In the same tab, go to https://www.youtube.com/robots.txt. Export only youtube.com cookies in Netscape (cookies.txt) format. Do not export all sites. Save the file in a private local folder.

5. Close the private window without signing out. Do not reuse the exported browser session.

6. In Linkdrop, open Settings > Preferences > Cookies & sign-in, select the exported file, check the validation result, then click Save. Leave Player client on Automatic unless troubleshooting. The file location is remembered; it is used only for a sign-in retry or explicit connection test.

If the export is empty, check the extension's private-window and site permissions. If authentication is rejected, verify your account can access the video and export a fresh file. There is no fixed renewal schedule.

SECURITY: Cookie files can grant access to your account. Never share them, upload them to chat or include them with Linkdrop.exe. Each user should export their own file. Linkdrop cannot verify account age or guarantee that YouTube will accept a session.

Official guide:
https://github.com/yt-dlp/yt-dlp/wiki/Extractors#exporting-youtube-cookies

BROWSER SESSION AUTHENTICATION
1. Sign in to YouTube in your own dedicated browser profile. Confirm the
   intended video can be viewed using that account.
2. Paste the video link in Linkdrop. Open Settings > Preferences > Cookies & sign-in and choose
   Use my browser. Select a detected browser and profile, or use
   Browse to select the profile directory containing the cookie store.
3. Read the privacy warning and choose Save. To check a specific video,
   enter one direct YouTube video link and choose Save and test access.
   This uses yt-dlp and your selected profile to check video metadata.
   Public videos may work even when signed out. The test downloads no media.
4. yt-dlp reads the selected profile cookie store on demand; this may include
   cookies for other websites. Linkdrop does not export a cookie file or retain
   cookie values in its preferences. Only the method and browser/profile path are saved.
   Select No sign-in fallback and Save to revoke access. Downloads always
   begin anonymously; the saved method is used only on sign-in errors.
5. Direct browser sign-in supports Firefox and LibreWolf only. The browser
   list is populated from detected standard installations, registered app
   paths or usable profiles (including profiles.ini). Other browsers remain
   available through manual cookie-file import. Unusual portable installations
   may not be detected. If neither browser appears, install and open one or
   use a cookie file. Sessions may expire.

APP ICON
Linkdrop.ico and Linkdrop.png are embedded at compile time. They are required
for building, but the resulting EXE does not need separate image files.

PRIVACY & SECURITY
Normal downloads always start anonymously. Browser cookies are not read in
anonymous mode. Saving a sign-in method authorizes future sign-in retries
across application restarts. An explicit connection test can use the saved
method directly. External plugins
and yt-dlp configuration files are disabled. Optional manual authentication
accepts a cookie file (Netscape format) that you supply from a dedicated browser session. This
is not an integrated Google login or age-verification service. Cookie files
contain sensitive credentials. Linkdrop validates the selected file on selection and before an authenticated attempt.
Only active YouTube-domain cookies are copied; malformed, unrelated and expired
entries are skipped. Fractional Unix timestamps are converted to integer
seconds for yt-dlp. At least one recognized authentication marker is required.
Validation is offline and cannot prove Google accepts the session or verified
age. If rejected, export fresh cookies from your own account. No fixed renewal
schedule applies. Never distribute cookie files with the executable.
Linkdrop writes filtered cookies into a unique session directory with a user-only
Windows ACL in %LOCALAPPDATA%\Linkdrop and deletes the copy when an
operation finishes or is cancelled normally. The original is not modified.
If the program or computer crashes, a temporary session-* directory (or an older
*.cookies.txt file) may remain;
delete it manually after ensuring no Linkdrop process is using it. Only sign-in method and file/profile location are persisted between app launches
under HKCU\Software\Linkdrop\SignIn. Other advanced settings reset.
Verbose logging is disabled during authenticated attempts. Review logs before sharing.
yt-dlp communicates directly with the selected website and its media servers. This does not
make your downloads anonymous to YouTube or your ISP. Linkdrop implements no
telemetry. Only download content you are authorized to download.

The app does not deliberately overwrite completed files. Interrupted downloads
may remain and can be resumed with the same settings. The executable is unsigned;
managed PCs may prevent building/running it or installing packages. No execution
policy bypass is used.

VALIDATION
Source and build scripts were prepared and statically reviewed on Linux.
No Windows C# compiler or Windows runtime was available in that environment.
Windows compilation, UI rendering, live WinGet operations, and live downloads
still need to be tested locally. Keep a copy of the previous release if needed.

REFERENCES
https://github.com/yt-dlp/yt-dlp
https://github.com/yt-dlp/yt-dlp/wiki/EJS
https://learn.microsoft.com/windows/package-manager/winget/list
https://learn.microsoft.com/windows/package-manager/winget/upgrade

VERSION 1.7
Direct browser sign-in is limited to detected Firefox and LibreWolf browsers.
The Open YouTube button and separate authorization checkbox are removed.
A visible privacy warning explains what selecting and saving a browser permits.
The cookie export guide now uses a scrollable rich-text view with bold step
headings and separate paragraphs, including troubleshooting and security notes.
The Advanced tab, manual cookie import, icon and dependency checks are retained.

VERSION 1.8
- Main window: larger Download button; technical log collapsed by default.
  Show download details expands the log; failures and format inspections
  automatically show details. Inspect available formats moved to Advanced.
- Advanced source codec selectors: Automatic, H.264, VP9, AV1 for video;
  Automatic, AAC and Opus for audio. Explicit choices are strict source
  filters, not transcoding requests. Choose MKV for VP9 / Opus video downloads
  (conservative container compatibility restriction). MP4 allows H.264 and
  AV1 when an MP4 source exists. Audio-only formats can transcode the chosen
  source, while Original audio keeps an audio-only stream in its source
  container, e.g. M4A or WebM, with no re-encoding. Availability depends on
  YouTube. The selected source codec is part of the output filename.
- Save a sign-in method (browser/profile or cookie-file location) once.
  No cookie values are saved in settings. Existing 1.7 browser preferences
  can help preselect a profile but are not treated as authorization.
- Normal downloads and inspections start without credentials. If YouTube
  requests authentication before transfer, retry once with the saved method
  and yt-dlp automatic client selection. No credential use for ordinary
  format or network failures. Explicit Save and test connection tests the
  selected method directly. Clear remembered authorization by selecting
  No sign-in fallback and Save. Expired sessions must be renewed by the user.

VERSION 1.9
- System, Light and Dark appearance options in the main window. The choice is stored per Windows user. System appearance is checked when the app is activated. Windows high-contrast settings take priority.
- Shared styling across the main window, sign-in, dependency manager and export guide. Native Windows dialogs and some control chrome may retain Windows styling.
- Refined spacing, visual hierarchy, accessible control names and an accent-coloured progress indicator.
- Downloader, codec selection and anonymous-first sign-in behaviour retained from 1.8.
- Windows compilation, DPI/visual checks and live download tests are required before distribution.

VERSION 1.10
- Rounded themed buttons, closed dropdowns and single-line fields.
- Icon-based appearance menu: follow Windows, light or dark.
- Explicit disabled-button foreground and improved label contrast.
- Native popup scrollbars, high-contrast mode and Windows dialogs retain system styling.
- Windows runtime visual validation required.

VERSION 1.11
- Main window: fixed-height input and footer rows, explicit nested table row
  sizing, and a permanent flexible log host (even when details are collapsed).
- Update dependencies stays a compact, right-aligned button as the window grows.
- Smaller icon-only theme selector; Download details is a borderless chevron
  disclosure row with keyboard support.
- Native input placement is recalculated after layout and size/font changes.
- Download and authentication behavior unchanged. Windows visual and DPI checks
  remain necessary; no native Windows rendering was available for this build.

VERSION 1.12
- Borderless, themed Sign-in and Advanced section navigation.
- Shared one-device-pixel filled border renderer for rounded controls.
- Aligned sign-in controls, more compact spacing, fixed action footer.
- No changes to download or authentication behavior.
- Advanced checkboxes use themed indicators.
- Manual verification required: compile on Windows, inspect both themes at
  100/125/150% DPI, resize the dialog, switch sections by mouse and keyboard,
  confirm Save/Cancel and all sign-in modes. Native scrollbars and Windows
  dialogs remain system-managed.

VERSION 1.13
- Main content and footer share a centered responsive maximum width. At
  a 1920-wide logical desktop the layout cap is 880; it grows by 0.2 per
  extra logical pixel to a maximum of 1120. Existing Windows font/DPI
  scaling is preserved; the cap does not reduce font sizes. For a high-DPI
  monitor use Windows display scaling appropriate to the physical size.
- More compact main window fields and action row, consistent with Sign-in.
- Compact rounded icon-only theme popup; system, sun and moon icons, active
  indication, accessible names and tooltips. Existing theme settings retained.
- Continuous section navigation underline and aligned profile Browse button.
- Verify on Windows: maximize/restore at 1920x1080 100%, 2560x1440 at
  100/125%, 3840x2160 at 150/200%; test moving between monitors, theme
  selection with mouse and keyboard, all sign-in modes and expanded log.
  Windows Forms rendering and per-monitor DPI behavior are not tested here.
- No changes to downloader, saved authentication or dependency management.

VERSION 1.14
- YouTube sign-in is a fixed dialog, centered on its parent, with no minimize
  or maximize buttons. Windows font scaling stays enabled; the dialog is
  capped to the available work area on short displays.
- Download details chevron points right when collapsed, down when expanded.
- Main download log uses a themed scrollbar and retains selectable native text.
  Mouse wheel, thumb drag, page clicks and keyboard scrolling are supported.
  High contrast uses the native scrollbar. Other system dialogs may still
  show their Windows-native scrollbars.
- Icon theme popup removes native non-client borders and draws its inset
  border once inside the rounded window region.
- No changes to downloader, dependency or sign-in behavior.
- Windows checks pending: compile; test both themes, all scrollbar controls
  with long wrapped output, keyboard selection/copy, high contrast, and
  fixed sign-in dialog at 100%, 125%, 150% and 200% Windows scaling.

VERSION 1.15
- Download details: use native rendered line pitch for scrollbar range,
  explicitly follow the final page when log output is appended or opened,
  and use the same track geometry for drawing and dragging.
- Add actual bottom padding between the log and footer divider. The old
  docked control margin did not create this separation.
- Theme popup: symmetric pixel-centred masks for both the window clip and
  inner fill, updated on handle, size and font changes. Native popup
  regions are binary; the corners remain pixel-based, not per-pixel alpha.
- No changes to downloader, sign-in or dependency management.
- Windows verification pending: compile; check both themes and 100/125/150/200%
  DPI; inspect popup corners, log/footer separation; test top/bottom thumb,
  wrapped output, mouse wheel, drag, End and keyboard selection.


VERSION 1.16 - visual and maintenance pass
- Embedded approved flat two-colour icon; chain geometry retained, multi-size ICO.
- Theme button opens three inline icon choices in the header, not a separate
  popup. Same renderer as regular controls; current choice is highlighted.
  Tooltips, accessibility names and Escape/focus-loss dismissal are included.
- Theme selection stays saved, including across restarts. Windows scaling and
  centered width limit remain unchanged.
- Dependency activity now uses the same themed, selectable log and scrollbar
  as Download details. High contrast still uses the native scrollbar.
- Native log notifications are coalesced and measured row pitch cached until
  font/size changes. This reduces redundant queries; not benchmarked on Windows.
- Native combo closed field gets themed hover feedback.
- No changes to yt-dlp arguments, download retries, authentication storage or
  dependency installation rules. Cookie guide keeps native rich-text scrollbar.
- Windows verification still needed: compile, switch all three themes via mouse
  and keyboard, verify Escape, focus and icon at 100/125/150/200% DPI, resize and
  maximize, run a public download, inspect log at bottom, test dependency log.
  No independent Impeccable review or Windows runtime benchmark was performed.

VERSION 1.17 - engineering hardening (release candidate)
- Run Run regression tests.cmd before distribution. It compiles the C# tests
  with the installed Windows .NET Framework compiler and uses synthetic data.
- Download output is processed in bounded batches; retry decisions are tracked
  independently from the displayed log. Cancellation is asynchronous.
- Sign-in fallback requires an explicit YouTube extractor authentication error.
  The saved sign-in selection is stored together in SelectionV2; existing settings
  are read on upgrade. After saving again, older releases may need reconfiguration.
- Temporary imported cookie copies are restricted to the current Windows user.
- Dependency updates time out after 10 minutes (yt-dlp) or 15 minutes (WinGet).
  Process output completion waits are bounded. Timed-out installers may still
  leave changes or detached child processes; check tool versions before retrying.
- See AUDIT.md for findings, limitations and the Windows release checklist.
- Source review only: no Windows compilation, runtime tests or performance
  benchmarks were available in the authoring environment.

VERSION 1.18 - sequential batch downloading
- Paste individual HTTPS YouTube video URLs separated by commas. The Paste
  button also accepts newline-separated lists and converts them to commas.
- All entries are checked before the first download starts. Empty separators
  are ignored, duplicate canonical video IDs are removed, and the queue is
  limited to 100 different videos.
- Every item uses the same content, format, codec, quality and folder choices.
  The progress bar is for the current video, and the status shows its position.
- Each item starts anonymously; the existing sign-in fallback is per item.
- Ordinary video failures are logged and the next item starts. Cancellation,
  unverified process completion, process start failure or failed temporary
  cookie cleanup stops the queue. A summary counts successful, failed and
  unfinished items. No parallel downloading or persistent queue is added.
- Sign-in tests and format inspection use only the first video in a list.
- Run regression tests.cmd before building, then test a public video batch,
  a mixed success/failure batch and cancellation on Windows.

VERSION 1.19 - mandatory dependency setup and progress placement
- One Install dependencies action requests the latest catalog versions for
  missing or WinGet-managed tools. Usable external installations are preserved.
- No Continue bypass; previous setup marker no longer used.
- Both windows show progress below details. WinGet-reported progress is used
  when present; otherwise the bar is indeterminate with the current tool name.
- Windows compilation and live installation require local verification.

VERSION 1.20 - dependency transfer telemetry
- Dependency setup and updates show WinGet-reported downloaded and total amounts
  and an estimated speed derived from successive timestamped reports.
- No speed is displayed until enough samples arrive or when reports are stale.
  When byte counts are unavailable, progress details remain unknown; elapsed
  time updates independently. Each new package resets its transfer telemetry.
- WinGet may suppress telemetry when redirected. No new runtime or dependency.
- Windows compilation and live installation require local verification.

VERSION 1.21 - live dependency rows
- Show compact version alongside each name and a separate status below. Full
  version/build output stays in Dependency details.
- Pending, installing/updating, downloading (when reported), and verifying
  states are displayed during sequential operations. Re-read each executable
  and check WinGet before starting the next package. Up to date means WinGet
  matched the package and reported no upgrade; external tools or failed catalog
  queries are labelled unverified. Failed changes remain visible.
- Update all applies verified WinGet updates in sequence after confirmation.
- Source review only; Windows build and live dependency tests remain pending.

VERSION 1.22 - general websites and dependency polish
- Media links are accepted over HTTP/HTTPS; extraction is delegated to the installed yt-dlp.
- Direct YouTube links retain canonical deduplication and optional saved sign-in. Other links use the automatic extractor with no browser or cookie credentials and no YouTube client overrides.
- Exact duplicate other-site URLs are removed; query strings and fragments are preserved. Literal commas delimit links; use a percent-encoded comma where the source accepts it.
- One media item per link (first item of a playlist); full playlist downloading is not enabled.
- Site compatibility depends on yt-dlp, available formats, site access and enabled built-in components. No DRM removal or new site-specific login support.
- Normal dependency upgrades use Update all; compact individual repair/manual options appear only when necessary. Smaller version text and cleaned, area-resampled icon assets.

- New WinGet-managed dependencies use current-user installation scope. Existing managed installations retain their installed scope. Windows policies can still prevent installation.

VERSION 1.23 - Main-window action hierarchy
- Header: Settings gear next to the existing appearance button; the Settings
  dialog retains YouTube sign-in and Advanced tabs. No authentication changes.
- Removed Open folder; Cancel and Download are grouped at the bottom, below
  details, progress and dependency status. Cancel remains disabled when idle.
- Tab order follows the updated layout; Enter still starts an eligible download.
- All media arguments, batch handling, dependency management and icon assets
  are unchanged. Recheck the UI at normal and high-DPI scaling on Windows.

VERSION 0.23.0 — public Windows preview
- One settings gear; System, Light and Dark in Settings > General.
- Dependency manager in Settings, with confirmed-update notifications.
- Manual GitHub release link; signed automatic updates are not implemented.

- A single instance is allowed per Windows user and interactive session. A second
  launch requests activation of the first window (or flashes its taskbar entry).
- Reset first-run setup by deleting %LOCALAPPDATA%\Linkdrop\setup-v1.complete.

VERSION 0.24.0 — Windows prerelease, compact layout
- The progress bar shares one row with Cancel and Download, which sit on the
  right. The status explanation row collapses when there is nothing to explain.
- The idle "paste links" hint is gone; the Video links label already says it.
- Settings > General lists each setting with its description on the left and
  its control on the right.

VERSION 0.24.1 — Windows prerelease, layout fixes
- The status explanation is back directly under the status line, above the
  progress and Cancel / Download row, which is again the last row.
- The window shrinks again when the explanation clears, so no empty band is
  left under the actions.
- Settings > General rows grow to fit long descriptions (for example a long
  dependency status or large text) instead of cutting them off.
- New per-user installer (Linkdrop-0.24.1-Windows-Setup.exe) alongside the ZIP.
- Release publishing again requires an explicit opt-in; an existing release
  is never silently left in place for a different commit.
- Recheck the UI at normal and high-DPI scaling on Windows.
