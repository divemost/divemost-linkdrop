// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(windows, windows_subsystem = "windows")]
mod browser_profiles;
#[cfg(target_os = "linux")]
mod linux_theme;
mod settings;
mod views;
#[cfg(windows)]
mod windows_frame;
use iced::widget::image;
use iced::{clipboard, theme, window, Color, Size, Subscription, Task, Theme};
use linkdrop_core::release_check::{self, Release};
use linkdrop_core::{
    dependencies::{self, Install, ToolStatus},
    engine::{self, AudioCodec, Auth, Content, Event, Format, Media, Purpose, Request, VideoCodec},
    Batch,
};
use settings::Settings;
use std::{
    collections::VecDeque,
    ffi::OsString,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};

const SETTINGS_SIZE: Size = Size::new(860., 832.);
// The window opens at its minimum: the smallest height that shows the main page,
// including the result line under the actions, without a scrollbar. Windows draws
// its 44 px title bar inside the window; macOS and Linux show a larger logo row
// and more padding below the system title bar instead.
const MAIN_SIZE: Size = Size::new(840., if cfg!(windows) { 500. } else { 530. });
const MAIN_MIN_SIZE: Size = Size::new(700., MAIN_SIZE.height);
const LOGO: &[u8] = include_bytes!("../../../Linkdrop.png");
fn window_icon() -> window::Icon {
    let rgba = ::image::load_from_memory(LOGO)
        .expect("Embedded Linkdrop logo")
        .into_rgba8();
    let (width, height) = rgba.dimensions();
    window::icon::from_rgba(rgba.into_raw(), width, height).expect("RGBA window icon")
}

/// Set with `Release` by the background thread in `main` once the system
/// fonts have been parsed, and read with `Acquire` when the app state is
/// built, so a warm start that already has them skips the logo screen.
static FONTS_READY: AtomicBool = AtomicBool::new(false);

const CONTENT: &[&str] = &["Video + audio", "Video only", "Audio only"];
const VIDEO: &[&str] = &["MP4", "MKV"];
const AUDIO: &[&str] = &["MP3", "M4A", "Opus", "FLAC", "WAV", "Original audio"];
const RESOLUTION: &[&str] = &[
    "Best available",
    "2160p (4K)",
    "1440p",
    "1080p",
    "720p",
    "480p",
    "360p",
];
const BITRATE: &[&str] = &["Best (variable)", "320 kbps", "192 kbps", "128 kbps"];
const RELEASES: &str = "https://github.com/divemost/divemost-linkdrop/releases";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Main,
    Preferences,
    Dependencies,
    About,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Scan,
    Media(Purpose),
    Update,
}
struct Worker {
    kind: Kind,
    rx: mpsc::Receiver<Event>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}
#[derive(Clone, Debug)]
enum Message {
    Tick,
    FontsReady,
    FontsFrame(Instant),
    #[cfg(not(target_os = "linux"))]
    SystemTheme(theme::Mode),
    #[cfg(target_os = "linux")]
    PollSystemTheme,
    #[cfg(target_os = "linux")]
    LinuxSystemTheme(Option<bool>),
    CloseRequested(window::Id),
    WindowResized(window::Id, Size),
    WindowOpened(window::Id),
    DragSettings,
    #[cfg(windows)]
    Frame(windows_frame::Action),
    Links(String),
    Paste,
    Pasted(Option<String>),
    Content(String),
    Format(String),
    Quality(String),
    Folder(String),
    Browse,
    PickFolder(Option<PathBuf>),
    Start,
    Cancel,
    ToggleDetails,
    ShowSettings(Page),
    Theme(String),
    SignIn(String),
    Credential(String),
    SelectProfile(browser_profiles::Profile),
    RefreshProfiles,
    BrowseCredential,
    PickCredential(Option<PathBuf>),
    Client(String),
    Alternative(bool),
    Diagnostics(bool),
    VideoCodec(String),
    AudioCodec(String),
    Save,
    Back,
    CheckLink(String),
    Diagnostic(Purpose),
    Check,
    ReleasePage,
    CheckForUpdates(bool),
    ReleaseChecked(Result<Option<Release>, String>),
    OpenNewRelease,
    DependencyLink(&'static str),
    UpgradeDependency(usize),
    UpdateAll,
    InstallMissing(Install),
}
struct App {
    _lock: Arc<std::fs::File>,
    settings: Settings,
    draft: Settings,
    profiles: Vec<browser_profiles::Profile>,
    page: Page,
    fonts_ready: bool,
    startup: Instant,
    // The newest redraw tick while the fonts load drives the loading bar.
    frame_at: Instant,
    main_id: window::Id,
    dialog: Option<window::Id>,
    settings_error: String,
    links: String,
    check_link: String,
    content: String,
    format: String,
    quality: String,
    folder: String,
    rows: Vec<ToolStatus>,
    initial_scan_pending: bool,
    worker: Option<Worker>,
    pending_media: Option<Purpose>,
    details: bool,
    log: VecDeque<String>,
    status: String,
    detail: String,
    progress: f32,
    dependency_log: VecDeque<String>,
    dependency_status: String,
    dependency_detail: String,
    dependency_progress: f32,
    close_after: Option<window::Id>,
    new_release: Option<Release>,
    release_status: String,
    system_dark: bool,
    logo: image::Handle,
    chevrons: [image::Handle; 4],
    window_size: Size,
    #[cfg(windows)]
    frame: windows_frame::Frame,
    update_queue: VecDeque<(usize, linkdrop_core::package_updates::Package)>,
    #[cfg(target_os = "linux")]
    theme_query_pending: bool,
}
fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

// A single chevron shape, rasterized at 2x and rotated by 90 degrees.
// Fixed optical bounds prevent the label shifting between states.
fn chevron(dark: bool, expanded: bool) -> image::Handle {
    let color = if dark { [235, 242, 241] } else { [25, 41, 43] };
    let mut pixels = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32 {
        for x in 0..32 {
            let (x, y) = if expanded { (y, 31 - x) } else { (x, y) };
            let x = x as f32 + 0.5;
            let y = y as f32 + 0.5;
            let distance = ((x - 11.0) - (10.0 - (y - 16.0).abs())).abs();
            let alpha = if (6.0..=26.0).contains(&y) {
                ((2.2 - distance) * 255.0).clamp(0.0, 255.0) as u8
            } else {
                0
            };
            pixels.extend([color[0], color[1], color[2], alpha]);
        }
    }
    image::Handle::from_rgba(32, 32, pixels)
}

impl App {
    fn new(lock: Arc<std::fs::File>, settings: Settings) -> Self {
        let mut a = Self::initial_state(lock, settings);
        a.initial_scan_pending = true;
        a
    }
    fn initial_state(lock: Arc<std::fs::File>, settings: Settings) -> Self {
        Self {
            _lock: lock,
            folder: settings.folder.clone(),
            draft: settings.clone(),
            profiles: Vec::new(),
            settings,
            page: Page::Main,
            fonts_ready: FONTS_READY.load(Ordering::Acquire),
            startup: Instant::now(),
            frame_at: Instant::now(),
            main_id: window::Id::unique(),
            dialog: None,
            settings_error: String::new(),
            links: String::new(),
            check_link: String::new(),
            content: CONTENT[0].into(),
            format: VIDEO[0].into(),
            quality: RESOLUTION[0].into(),
            rows: dependencies::empty(),
            initial_scan_pending: false,
            worker: None,
            pending_media: None,
            details: false,
            log: VecDeque::new(),
            status: "Checking required tools…".into(),
            detail: String::new(),
            progress: 0.,
            dependency_log: VecDeque::new(),
            dependency_status: "Checking dependencies…".into(),
            dependency_detail: String::new(),
            dependency_progress: 0.,
            close_after: None,
            new_release: None,
            release_status: String::new(),
            system_dark: false,
            #[cfg(target_os = "linux")]
            theme_query_pending: false,
            logo: image::Handle::from_bytes(LOGO),
            chevrons: [
                chevron(false, false),
                chevron(false, true),
                chevron(true, false),
                chevron(true, true),
            ],
            window_size: MAIN_SIZE,
            #[cfg(windows)]
            frame: windows_frame::Frame::default(),
            update_queue: VecDeque::new(),
        }
    }
    fn dark(&self) -> bool {
        match self.settings.theme.as_str() {
            "Light" => false,
            "Dark" => true,
            _ => self.system_dark,
        }
    }
    fn muted(&self) -> Color {
        rgb(if self.dark() { 0xbecece } else { 0x455759 })
    }
    fn theme(&self) -> Theme {
        let dark = self.dark();
        Theme::custom(
            "Linkdrop",
            theme::Palette {
                background: rgb(if dark { 0x161c1e } else { 0xf6f9f8 }),
                text: rgb(if dark { 0xebf2f1 } else { 0x19292b }),
                primary: rgb(if dark { 0x60d8c5 } else { 0x00645b }),
                success: rgb(if dark { 0x60d8c5 } else { 0x00645b }),
                warning: rgb(if dark { 0xe5bc72 } else { 0x805800 }),
                danger: rgb(if dark { 0xff9f9f } else { 0xb42318 }),
            },
        )
    }
    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            iced::time::every(Duration::from_millis(if self.worker.is_some() {
                80
            } else {
                500
            }))
            .map(|_| Message::Tick),
            window::close_requests().map(Message::CloseRequested),
            window::resize_events().map(|(id, size)| Message::WindowResized(id, size)),
        ];
        // Redraw the logo screen at a fixed ~30 fps rather than following
        // the monitor: every redraw BitBlts the whole window on the CPU
        // while the font thread parses, and the timer keeps ticking while
        // the window is minimised, so the ready-flag check in fonts_tick
        // always runs. Once the fonts are ready nothing keeps waking the
        // app.
        if !self.fonts_ready {
            subscriptions
                .push(iced::time::every(Duration::from_millis(33)).map(Message::FontsFrame));
        }
        #[cfg(not(target_os = "linux"))]
        subscriptions.push(iced::system::theme_changes().map(Message::SystemTheme));
        #[cfg(target_os = "linux")]
        if self.settings.theme == "System" {
            subscriptions
                .push(iced::time::every(Duration::from_secs(5)).map(|_| Message::PollSystemTheme));
        }
        Subscription::batch(subscriptions)
    }
    /// Ask GitHub for a newer release on a worker thread, if the user allows it.
    fn check_release(&mut self, at_startup: bool) -> Task<Message> {
        if !self.settings.check_updates {
            return Task::none();
        }
        self.release_status = "Checking for a newer version…".into();
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        thread::spawn(move || {
            if at_startup {
                // Keep the network request out of the busy first seconds.
                thread::sleep(Duration::from_secs(3));
            }
            let _ = tx.send(release_check::check(env!("CARGO_PKG_VERSION")));
        });
        Task::perform(
            async move { rx.await.unwrap_or_else(|_| Err("Check stopped".into())) },
            Message::ReleaseChecked,
        )
    }
    fn initial_theme(&mut self) -> Task<Message> {
        #[cfg(not(target_os = "linux"))]
        {
            iced::system::theme().map(Message::SystemTheme)
        }
        #[cfg(target_os = "linux")]
        {
            self.poll_linux_theme()
        }
    }
    #[cfg(target_os = "linux")]
    fn poll_linux_theme(&mut self) -> Task<Message> {
        if self.settings.theme != "System" || self.theme_query_pending {
            return Task::none();
        }
        self.theme_query_pending = true;
        Task::perform(linux_theme::query(), Message::LinuxSystemTheme)
    }
    fn busy(&self) -> bool {
        self.worker.is_some()
    }
    fn updating(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.kind == Kind::Update)
    }
    fn downloading(&self) -> bool {
        self.pending_media.is_some()
            || self
                .worker
                .as_ref()
                .is_some_and(|w| matches!(w.kind, Kind::Media(_)))
    }
    fn ready(&self) -> bool {
        dependencies::tools(&self.rows).is_some()
    }
    fn checking_required(&self) -> bool {
        self.initial_scan_pending
            || (self.worker.as_ref().is_some_and(|w| w.kind == Kind::Scan)
                && self.rows.iter().take(2).any(|r| !r.checked))
    }
    fn can_start(&self) -> bool {
        (self.ready() || self.checking_required()) && !self.downloading() && !self.updating()
    }
    fn launch(
        &mut self,
        kind: Kind,
        run: impl FnOnce(engine::Sender, Arc<AtomicBool>) + Send + 'static,
    ) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1024);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        self.worker = Some(Worker {
            kind,
            rx,
            cancel,
            started: Instant::now(),
        });
        thread::spawn(move || run(tx, flag));
    }
    fn scan(&mut self) {
        if self.busy() {
            return;
        }
        self.initial_scan_pending = false;
        self.status = "Checking required tools…".into();
        self.dependency_status = "Checking dependencies…".into();
        self.dependency_progress = 0.;
        self.dependency_detail.clear();
        self.dependency_log.clear();
        self.rows = dependencies::empty();
        self.launch(Kind::Scan, dependencies::scan);
    }
    fn install_missing(&mut self, choice: Install) {
        if self.busy() || dependencies::missing_install_indices(&self.rows, choice).is_empty() {
            return;
        }
        self.dependency_status = "Installing missing dependencies…".into();
        self.dependency_log.clear();
        self.dependency_detail.clear();
        self.dependency_progress = 0.;
        self.launch(Kind::Update, move |tx, _| {
            dependencies::install_missing(tx, choice)
        });
    }
    fn available_updates(
        &self,
    ) -> impl Iterator<Item = (usize, linkdrop_core::package_updates::Package)> + '_ {
        self.rows.iter().enumerate().filter_map(|(index, tool)| {
            let package = tool.package.as_ref()?;
            (tool.update == linkdrop_core::package_updates::Update::Available
                && linkdrop_core::package_updates::upgrade_args(package).is_some())
            .then(|| (index, package.clone()))
        })
    }
    fn upgrade_dependencies(&mut self, only: Option<usize>) {
        if self.busy() {
            return;
        }
        self.update_queue = self
            .available_updates()
            .filter(|(index, _)| only.is_none_or(|i| i == *index))
            .collect();
        if self.update_queue.is_empty() {
            return;
        }
        self.dependency_log.clear();
        self.next_update();
    }
    fn next_update(&mut self) {
        // Only update the specific packages selected at click time. The core
        // rechecks ownership, the installation and available version each time.
        if let Some((index, package)) = self.update_queue.pop_front() {
            self.dependency_status = "Preparing package update…".into();
            self.dependency_detail.clear();
            self.dependency_progress = 0.;
            self.launch(Kind::Update, move |tx, _| {
                dependencies::upgrade(tx, index, package)
            });
        }
    }
    fn refresh_profiles(&mut self) {
        self.profiles = browser_profiles::discover();
        if self.draft.sign_in == "Use my browser" {
            let selected = std::fs::canonicalize(&self.draft.credential_path).ok();
            // Discover profiles without authorizing the first one implicitly.
            let profile = self
                .profiles
                .iter()
                .find(|p| selected.is_some() && std::fs::canonicalize(&p.path).ok() == selected);
            if let Some(profile) = profile {
                // Keep the readable original path, not a Win32 extended-length prefix.
                self.draft.credential_path = profile.path.to_string_lossy().into_owned();
            }
        }
    }
    fn auth(&self) -> Option<Auth> {
        if self.settings.credential_path.is_empty() {
            return None;
        }
        let path = PathBuf::from(&self.settings.credential_path);
        match self.settings.sign_in.as_str() {
            "Use an exported cookie file" => Some(Auth::CookieFile(path)),
            "Use my browser" => Some(Auth::FirefoxProfile(path)),
            _ => None,
        }
    }
    fn media(&self) -> Media {
        let content = match self.content.as_str() {
            "Video only" => Content::VideoOnly,
            "Audio only" => Content::AudioOnly,
            _ => Content::VideoAudio,
        };
        let format = match self.format.as_str() {
            "MKV" => Format::Mkv,
            "MP3" => Format::Mp3,
            "M4A" => Format::M4a,
            "Opus" => Format::Opus,
            "FLAC" => Format::Flac,
            "WAV" => Format::Wav,
            "Original audio" => Format::Original,
            _ => Format::Mp4,
        };
        let number = self
            .quality
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('p')
            .parse::<u16>()
            .ok();
        Media {
            content,
            format,
            resolution: if content == Content::AudioOnly {
                None
            } else {
                number
            },
            bitrate: if content == Content::AudioOnly {
                number
            } else {
                None
            },
            video_codec: match self.settings.video_codec.as_str() {
                "H.264 / AVC (widely compatible)" => VideoCodec::Avc,
                "VP9" => VideoCodec::Vp9,
                "AV1" => VideoCodec::Av1,
                _ => VideoCodec::Auto,
            },
            audio_codec: match self.settings.audio_codec.as_str() {
                "AAC" => AudioCodec::Aac,
                "Opus" => AudioCodec::Opus,
                _ => AudioCodec::Auto,
            },
        }
    }
    fn qualities(&self) -> &'static [&'static str] {
        if self.content == "Audio only" {
            if ["Original audio", "FLAC", "WAV"].contains(&self.format.as_str()) {
                &["Source quality"]
            } else {
                BITRATE
            }
        } else {
            RESOLUTION
        }
    }
    fn formats(&self) -> &'static [&'static str] {
        if self.content == "Audio only" {
            AUDIO
        } else {
            VIDEO
        }
    }
    fn valid_sign_in_path(&self) -> bool {
        let path = PathBuf::from(&self.draft.credential_path);
        match self.draft.sign_in.as_str() {
            "No sign-in fallback" => true,
            "Use my browser" => path.is_absolute() && path.join("cookies.sqlite").is_file(),
            "Use an exported cookie file" => path.is_absolute() && path.is_file(),
            _ => false,
        }
    }

    fn diagnostic_problem(&self, purpose: Purpose) -> Option<&'static str> {
        if self.updating() || self.downloading() {
            return Some("Wait for the current operation to finish.");
        }
        if self.busy() && !self.rows[0].checked {
            return Some("Checking local tools…");
        }
        if dependencies::tools_for(&self.rows, purpose).is_none() {
            return Some("Check yt-dlp on the Dependencies tab.");
        }
        if purpose == Purpose::TestSignIn
            && (self.draft.sign_in == "No sign-in fallback"
                || self.draft.credential_path.trim().is_empty())
        {
            return Some("Choose a browser profile or cookie file first.");
        }
        check_link_problem(&self.check_link, purpose)
    }

    fn start(&mut self, purpose: Purpose) {
        if self.downloading() || self.updating() {
            return;
        }
        let input = if purpose == Purpose::Download {
            &self.links
        } else {
            &self.check_link
        };
        let batch = match Batch::from_input(input) {
            Ok(b) => b,
            Err(e) => {
                self.status = "Invalid video links".into();
                self.detail = format!("{e:?} — use HTTP or HTTPS links.");
                return;
            }
        };
        let media = if purpose == Purpose::Download {
            self.media()
        } else {
            Media::default()
        };
        if let Err(e) = media.validate() {
            self.status = "Invalid download settings".into();
            self.detail = e;
            return;
        }
        if purpose == Purpose::Download && self.checking_required() {
            self.pending_media = Some(purpose);
            self.status = "Waiting for required tools before downloading…".into();
            self.detail.clear();
            return;
        }
        let Some(tools) = dependencies::tools_for(&self.rows, purpose) else {
            self.status = self.tool_summary();
            return;
        };
        if let Some(worker) = &self.worker {
            // Interrupt only the optional part of the scan, never the required probes.
            self.pending_media = Some(purpose);
            self.status = "Preparing…".into();
            self.detail.clear();
            worker.cancel.store(true, Ordering::Release);
            return;
        }
        let client = match self.settings.client.as_str() {
            "Android VR" => "android_vr",
            "Embedded web" => "web_embedded",
            "Mobile web" => "mweb",
            "Web" => "web",
            "TV" => "tv",
            "iOS" => "ios",
            "Android" => "android",
            _ => "default",
        }
        .into();
        let request = Request {
            batch,
            target: PathBuf::from(&self.folder),
            media,
            tools,
            auth: if purpose == Purpose::Inspect {
                None
            } else {
                self.auth()
            },
            alternative_clients: self.settings.alternative_clients,
            diagnostics: self.settings.diagnostics,
            client,
            purpose,
        };
        self.log.clear();
        self.detail.clear();
        self.progress = 0.;
        self.page = Page::Main;
        self.details |= purpose != Purpose::Download;
        self.status = "Connecting…".into();
        if purpose == Purpose::Download {
            self.settings.folder = self.folder.clone();
            if let Err(e) = settings::save(&self.settings) {
                self.detail = format!("Could not save folder: {e}");
            }
        }
        self.launch(Kind::Media(purpose), move |tx, flag| {
            engine::run_batch(request, tx, flag)
        });
    }
    fn cancel(&mut self) {
        if self.pending_media.take().is_some() {
            self.status = "Download cancelled".into();
            return;
        }
        if self.updating() {
            return;
        }
        if let Some(w) = &self.worker {
            w.cancel.store(true, Ordering::Release);
            if matches!(w.kind, Kind::Media(_)) {
                self.status = "Cancelling…".into()
            } else {
                self.dependency_status = "Cancelling…".into()
            }
        }
    }
    fn save_draft(&mut self) -> bool {
        if self.draft.sign_in == "No sign-in fallback" {
            self.draft.credential_path.clear()
        }
        let changed = self.draft.sign_in != self.settings.sign_in
            || self.draft.credential_path != self.settings.credential_path;
        if changed && !self.valid_sign_in_path() {
            self.settings_error = "Select a valid cookie file or browser profile.".into();
            return false;
        }
        let mut s = self.draft.clone();
        s.folder = self.folder.clone();
        s.setup_complete = self.settings.setup_complete;
        match settings::save(&s) {
            Ok(()) => {
                self.settings = s;
                self.settings_error.clear();
                true
            }
            Err(e) => {
                self.settings_error = format!("Could not save settings: {e}");
                false
            }
        }
    }
    fn finish(&mut self, kind: Kind, msg: String, ok: bool) {
        if let Kind::Media(purpose) = kind {
            self.status = match (purpose, ok) {
                (Purpose::Download, true) => "Download complete",
                (Purpose::Download, false) if msg.starts_with("Cancelled") => "Download cancelled",
                (Purpose::Download, false) => "Download incomplete",
                (Purpose::Inspect, true) => "Available formats are in Download details",
                (Purpose::TestSignIn, true) => "Video access test passed",
                (_, false) => "Check unsuccessful",
            }
            .into();
            self.detail = msg;
            self.progress = if ok { 100. } else { 0. };
            if !ok {
                self.details = true
            };
            return;
        }
        self.dependency_status = msg;
        self.dependency_progress = if ok { 100. } else { 0. };
        self.dependency_detail.clear();
        let ready = self.ready();
        if kind == Kind::Update {
            if ok && self.close_after.is_none() && !self.update_queue.is_empty() {
                self.next_update();
                return;
            }
            self.update_queue.clear();
        }
        // Installation is always an explicit action in Settings. A failed
        // probe must never trigger a download later when the tools change.
        if kind == Kind::Scan && !ready && self.pending_media == Some(Purpose::Download) {
            self.pending_media = None;
        }
        // Cancelling optional probes for a download does not invalidate
        // the required tools. Neither does a failed optional install.
        if ready && !self.settings.setup_complete {
            self.settings.setup_complete = true;
            if let Err(e) = settings::save(&self.settings) {
                self.settings.setup_complete = false;
                self.dependency_status =
                    format!("Setup verified but could not save completion: {e}");
            }
        }
        if !ready || self.detail.is_empty() {
            self.status = self.tool_summary();
        }
    }

    fn tool_summary(&self) -> String {
        if self.ready() {
            return "Ready to download".into();
        }
        let missing: Vec<_> = self
            .rows
            .iter()
            .take(2)
            .filter(|row| !row.usable)
            .map(|row| row.name)
            .collect();
        format!("Check {}", missing.join(" and "))
    }

    fn tick(&mut self) -> Task<Message> {
        let mut events = Vec::new();
        let mut disconnected = false;
        let mut kind = None;
        if let Some(w) = &self.worker {
            kind = Some(w.kind);
            for _ in 0..256 {
                match w.rx.try_recv() {
                    Ok(e) => events.push(e),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
        let mut finished = false;
        for event in events {
            let dep = !matches!(kind, Some(Kind::Media(_)));
            match event {
                Event::Log(line) => {
                    let log = if dep {
                        &mut self.dependency_log
                    } else {
                        &mut self.log
                    };
                    if log.len() == 350 {
                        log.pop_front();
                    }
                    log.push_back(line);
                }
                Event::Status(s) => {
                    if dep {
                        self.dependency_status = s;
                        self.dependency_progress = 0.;
                        self.dependency_detail.clear()
                    } else {
                        self.status = s;
                        self.progress = 0.;
                        self.detail.clear()
                    }
                }
                Event::Progress(p, d) => {
                    if dep {
                        self.dependency_progress = p;
                        self.dependency_detail = d
                    } else {
                        self.status = "Downloading…".into();
                        self.progress = p;
                        self.detail = d
                    }
                }
                Event::ToolState(rows) => {
                    self.rows = rows;
                    if kind == Some(Kind::Scan) && !self.checking_required() {
                        if self.pending_media == Some(Purpose::Download) {
                            if self.ready() {
                                if let Some(w) = &self.worker {
                                    w.cancel.store(true, Ordering::Release);
                                }
                            } else {
                                self.pending_media = None;
                            }
                        }
                        if self.pending_media.is_none() && self.detail.is_empty() {
                            self.status = self.tool_summary();
                        }
                    }
                }
                Event::Finished(s, ok) => {
                    finished = true;
                    self.worker = None;
                    if let Some(k) = kind {
                        self.finish(k, s, ok)
                    }
                }
            }
        }
        if disconnected && !finished {
            self.worker = None;
            if let Some(k) = kind {
                if k == Kind::Update {
                    self.rows = dependencies::empty();
                }
                self.finish(k,"Worker exited without a verified result. Restart Linkdrop before retrying an update.".into(),false)
            }
        }
        if self.worker.is_none() {
            if self.close_after.take().is_some() {
                self.pending_media = None;
                return iced::exit();
            }
            if let Some(purpose) = self.pending_media.take() {
                self.start(purpose);
            }
        }
        Task::none()
    }
    fn close_settings(&mut self) -> Task<Message> {
        self.page = Page::Main;
        self.settings_error.clear();
        let Some(id) = self.dialog.take() else {
            return Task::none();
        };
        window::close(id).chain(window::gain_focus(self.main_id))
    }
    fn show_settings(&mut self, page: Page) -> Task<Message> {
        if self.downloading() {
            return Task::none();
        }
        self.settings_error.clear();
        let open = if self.dialog.is_none() {
            self.draft = self.settings.clone();
            self.check_link = self
                .links
                .split([',', '\n', '\r'])
                .map(str::trim)
                .find(|s| !s.is_empty())
                .unwrap_or_default()
                .into();
            let (id, task) = window::open(window::Settings {
                size: SETTINGS_SIZE,
                visible: !cfg!(windows),
                min_size: Some(Size::new(670., 400.)),
                position: window::Position::Centered,
                decorations: false,
                minimizable: false,
                resizable: !cfg!(windows),
                icon: Some(window_icon()),
                exit_on_close_request: false,
                #[cfg(windows)]
                platform_specific: window::settings::PlatformSpecific {
                    skip_taskbar: true,
                    undecorated_shadow: false,
                    ..Default::default()
                },
                ..Default::default()
            });
            self.dialog = Some(id);
            task.map(Message::WindowOpened)
        } else {
            Task::none()
        };
        self.page = page;
        if page == Page::Preferences && self.draft.sign_in == "Use my browser" {
            self.refresh_profiles();
        }
        Task::batch([
            open,
            iced::widget::operation::snap_to(
                "settings-body",
                iced::widget::scrollable::RelativeOffset::START,
            ),
        ])
    }
    /// Records a redraw while the fonts load; `loaded` ends the logo
    /// screen, so completion never depends on the boot signal alone.
    fn fonts_tick(&mut self, at: Instant, loaded: bool) {
        self.frame_at = at;
        if loaded {
            self.fonts_ready = true;
        }
    }
    fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Tick => return self.tick(),
            Message::FontsFrame(at) => self.fonts_tick(at, FONTS_READY.load(Ordering::Acquire)),
            Message::FontsReady => self.fonts_ready = true,
            Message::Start
            | Message::Paste
            | Message::Browse
            | Message::ToggleDetails
            | Message::Links(_)
            | Message::Folder(_)
            | Message::Content(_)
            | Message::Format(_)
            | Message::Quality(_)
                if self.dialog.is_some() =>
            {
                return window::gain_focus(self.dialog.expect("settings open"));
            }
            #[cfg(not(target_os = "linux"))]
            Message::SystemTheme(mode) => self.system_dark = matches!(mode, theme::Mode::Dark),
            #[cfg(target_os = "linux")]
            Message::PollSystemTheme => return self.poll_linux_theme(),
            #[cfg(target_os = "linux")]
            Message::LinuxSystemTheme(value) => {
                self.theme_query_pending = false;
                if let Some(dark) = value {
                    self.system_dark = dark;
                }
            }
            Message::WindowOpened(id) => {
                #[cfg(windows)]
                if Some(id) == self.dialog {
                    return self.frame.attach_dialog(id).map(Message::Frame);
                } else if id == self.main_id {
                    return self
                        .frame
                        .update(windows_frame::Action::Opened(id))
                        .map(Message::Frame);
                }
                #[cfg(not(windows))]
                if id == self.main_id {
                    self.scan();
                }
            }
            Message::DragSettings => {
                if let Some(id) = self.dialog {
                    return window::drag(id);
                }
            }
            Message::CloseRequested(id) if Some(id) == self.dialog => {
                if !self.updating() {
                    return self.close_settings();
                }
                self.page = Page::Dependencies;
            }
            Message::CloseRequested(id) if id == self.main_id => {
                if self.busy() {
                    self.close_after = Some(id);
                    if self.updating() {
                        self.dependency_detail =
                            "Linkdrop will close after the package manager finishes.".into();
                    } else {
                        self.cancel();
                        if let Some(w) = &self.worker {
                            w.cancel.store(true, Ordering::Release);
                        }
                    }
                } else {
                    return iced::exit();
                }
            }
            Message::Links(_)
            | Message::Pasted(_)
            | Message::PickFolder(_)
            | Message::Folder(_)
            | Message::Content(_)
            | Message::Format(_)
            | Message::Quality(_)
                if self.downloading() => {}
            Message::Links(s) => self.links = s,
            Message::Paste => return clipboard::read().map(Message::Pasted),
            Message::Pasted(s) => {
                if let Some(s) = s {
                    self.links = s.trim().replace("\r\n", ",").replace(['\r', '\n'], ",");
                }
            }
            Message::Content(s) => {
                self.content = s;
                self.format = self.formats()[0].into();
                self.quality = self.qualities()[0].into();
            }
            Message::Format(s) => {
                self.format = s;
                self.quality = self.qualities()[0].into();
            }
            Message::Quality(s) => self.quality = s,
            Message::Folder(s) => self.folder = s,
            Message::Browse => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_folder()
                            .await
                            .map(|p| p.path().to_owned())
                    },
                    Message::PickFolder,
                )
            }
            Message::PickFolder(p) => {
                if let Some(p) = p {
                    self.folder = p.to_string_lossy().into_owned();
                }
            }
            Message::Start => self.start(Purpose::Download),
            Message::Cancel => self.cancel(),
            #[cfg(windows)]
            Message::Frame(action) => {
                let ready = matches!(action, windows_frame::Action::Attached(_, _));
                let task = self.frame.update(action).map(Message::Frame);
                // Give the window priority over starting external tools on first launch.
                return if ready {
                    task.chain(Task::done(Message::Check))
                } else {
                    task
                };
            }
            Message::CloseRequested(_) => {}
            Message::WindowResized(id, size) => {
                if id != self.main_id {
                    return Task::none();
                }
                self.window_size = size;
                #[cfg(windows)]
                if let Some(id) = self.frame.id {
                    return window::is_maximized(id)
                        .map(|state| Message::Frame(windows_frame::Action::Maximized(state)));
                }
            }
            Message::ToggleDetails => self.details = !self.details,
            Message::ShowSettings(page) => return self.show_settings(page),
            Message::Theme(s) => self.draft.theme = s,
            Message::SignIn(s) => {
                if self.draft.sign_in != s {
                    self.draft.credential_path.clear();
                }
                self.draft.sign_in = s;
                if self.draft.sign_in == "Use my browser" {
                    self.refresh_profiles();
                }
            }
            Message::RefreshProfiles => self.refresh_profiles(),
            Message::SelectProfile(profile) => {
                self.draft.credential_path = profile.path.to_string_lossy().into_owned();
            }
            Message::Credential(s) => self.draft.credential_path = s,
            Message::BrowseCredential => {
                let folder = self.draft.sign_in == "Use my browser";
                return Task::perform(
                    async move {
                        let dialog = rfd::AsyncFileDialog::new();
                        if folder {
                            dialog.pick_folder().await.map(|p| p.path().to_owned())
                        } else {
                            dialog
                                .add_filter("Cookie files", &["txt"])
                                .pick_file()
                                .await
                                .map(|p| p.path().to_owned())
                        }
                    },
                    Message::PickCredential,
                );
            }
            Message::PickCredential(p) => {
                if let Some(p) = p {
                    self.draft.credential_path = p.to_string_lossy().into_owned()
                }
            }
            Message::Client(s) => self.draft.client = s,
            Message::Alternative(v) => self.draft.alternative_clients = v,
            Message::Diagnostics(v) => self.draft.diagnostics = v,
            Message::VideoCodec(s) => self.draft.video_codec = s,
            Message::AudioCodec(s) => self.draft.audio_codec = s,
            Message::Save => {
                let enabled = self.draft.check_updates && !self.settings.check_updates;
                if !self.updating() && self.save_draft() {
                    let close = self.close_settings();
                    return if enabled {
                        Task::batch([close, self.check_release(false)])
                    } else {
                        close
                    };
                }
            }
            Message::Back => {
                if !self.updating() {
                    return self.close_settings();
                }
                self.page = Page::Dependencies;
            }
            Message::CheckLink(value) => {
                self.check_link = value;
                self.settings_error.clear();
            }
            Message::Diagnostic(purpose) => {
                if purpose == Purpose::TestSignIn && !self.valid_sign_in_path() {
                    self.settings_error = "Select a valid cookie file or browser profile.".into();
                    return Task::none();
                }
                if self.diagnostic_problem(purpose).is_none() && self.save_draft() {
                    let close = self.close_settings();
                    self.start(purpose);
                    return close;
                }
            }
            Message::Check => self.scan(),
            Message::InstallMissing(choice) => self.install_missing(choice),
            Message::UpgradeDependency(index) => self.upgrade_dependencies(Some(index)),
            Message::UpdateAll => self.upgrade_dependencies(None),
            Message::DependencyLink(url) => {
                if let Err(e) = open::that(url) {
                    self.dependency_detail = format!("Could not open GitHub: {e}");
                }
            }
            Message::ReleasePage => {
                if let Err(e) = open::that(RELEASES) {
                    self.settings_error = format!("Could not open GitHub: {e}");
                }
            }
            Message::CheckForUpdates(v) => self.draft.check_updates = v,
            Message::ReleaseChecked(result) => {
                (self.new_release, self.release_status) = match result {
                    Ok(Some(release)) => {
                        let status = format!("Linkdrop {} is available.", release.version);
                        (Some(release), status)
                    }
                    Ok(None) => (None, "You have the newest version.".into()),
                    Err(e) => (None, format!("Could not check for a newer version: {e}.")),
                };
            }
            Message::OpenNewRelease => {
                if let Some(release) = &self.new_release {
                    if let Err(e) = open::that(&release.url) {
                        self.detail = format!("Could not open GitHub: {e}");
                    }
                }
            }
        }
        Task::none()
    }
}

fn check_link_problem(input: &str, purpose: Purpose) -> Option<&'static str> {
    let batch = Batch::from_input(input).ok();
    let link = batch
        .as_ref()
        .filter(|batch| batch.total() == 1)
        .and_then(Batch::current);
    if purpose == Purpose::TestSignIn && !link.is_some_and(linkdrop_core::is_direct_youtube) {
        Some("Enter one direct YouTube video link to test access.")
    } else if link.is_none() {
        Some("Enter one video link to see available formats.")
    } else {
        None
    }
}

#[test]
fn checks_require_one_link_and_keep_sign_in_scoped() {
    let youtube = "https://youtu.be/dQw4w9WgXcQ";
    let other = "https://example.org/a";
    assert!(check_link_problem("", Purpose::Inspect).is_some());
    assert!(check_link_problem(other, Purpose::Inspect).is_none());
    assert!(check_link_problem(other, Purpose::TestSignIn).is_some());
    assert!(check_link_problem(youtube, Purpose::TestSignIn).is_none());
    assert!(check_link_problem(&format!("{youtube},{other}"), Purpose::TestSignIn).is_some());
}

#[test]
fn settings_tabs_reuse_the_startup_results_and_draft() {
    let mut app = App::initial_state(Arc::new(tempfile::tempfile().unwrap()), Settings::default());
    app.rows[0].version = "cached".into();
    app.links = "https://example.org/a, https://example.org/b".into();
    let _ = app.update(Message::ShowSettings(Page::Preferences));
    app.draft.theme = "Dark".into();
    for page in [
        Page::Dependencies,
        Page::About,
        Page::Preferences,
        Page::Dependencies,
    ] {
        let _ = app.update(Message::ShowSettings(page));
        assert_eq!(app.page, page);
        assert!(app.worker.is_none());
        assert_eq!(app.rows[0].version, "cached");
        assert_eq!(app.draft.theme, "Dark");
        assert_eq!(app.check_link, "https://example.org/a");
    }
}

fn confirm(title: &str, description: impl Into<String>) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(description)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

fn startup_error(description: impl Into<String>) {
    let _ = rfd::MessageDialog::new()
        .set_title("Linkdrop")
        .set_description(description)
        .show();
}

/// True only when `--warm-up` is the first argument after the program name.
fn is_warm_up(args: impl IntoIterator<Item = OsString>) -> bool {
    args.into_iter().nth(1).is_some_and(|a| a == "--warm-up")
}

fn main() -> iced::Result {
    // The installer runs this once so the new exe is scanned during install and
    // the system fonts the first window would read are loaded (and cached by
    // Windows). It then exits: no dialog, lock, window, settings, files or network.
    if is_warm_up(std::env::args_os()) {
        let _ = iced::advanced::graphics::text::font_system();
        return Ok(());
    }
    if !matches!(linkdrop_core::unprivileged_session(), Ok(true)) {
        startup_error("Run Linkdrop as a normal user, not as administrator or root. This protects your system when external dependencies are executed.");
        return Ok(());
    }
    let lock = match settings::instance_lock() {
        Ok(f) => f,
        Err(_) => {
            startup_error("Linkdrop is already running, or its settings directory is unavailable.");
            return Ok(());
        }
    };
    match dependencies::package_recovery_required() {
        Ok(false) => {}
        Ok(true) => {
            if !confirm(
                "Unverified package update",
                "An earlier package update may have been interrupted. Check that WinGet or Homebrew and all installers have finished, and repair the installation if necessary. Only confirm when no related transaction is still running. Linkdrop will then recheck dependencies; it will not retry the update automatically.",
            ) {
                return Ok(());
            }
            if dependencies::acknowledge_package_recovery().is_err() {
                startup_error("Could not clear the package recovery marker. No dependency commands will be run.");
                return Ok(());
            }
        }
        Err(_) => {
            startup_error(
                "Could not verify package recovery state. No dependency commands will be run.",
            );
            return Ok(());
        }
    }
    if let Err(e) = linkdrop_core::cleanup_credential_sessions() {
        startup_error(format!("Credential session cleanup failed: {e}"));
        return Ok(());
    }
    let settings = match settings::load() {
        Ok(s) => s,
        Err(_) => {
            startup_error("Settings could not be read and no valid backup is available. The original files have been preserved. Repair or move the settings files before restarting.");
            return Ok(());
        }
    };
    let lock = Arc::new(lock);
    // Parsing every installed system font blocks Iced's first text layout
    // for seconds after a reboot. Load them on this thread while the first
    // window shows a logo screen without a single word; `FontsReady` then
    // swaps in the normal interface.
    let (fonts_done, fonts_loaded) = iced::futures::channel::oneshot::channel();
    thread::spawn(move || {
        let _ = iced::advanced::graphics::text::font_system();
        FONTS_READY.store(true, Ordering::Release);
        let _ = fonts_done.send(());
    });
    // `daemon` takes an `Fn` boot closure and only ever calls it once; the
    // receiver waits in a lock until that call takes it out.
    let fonts_loaded = Mutex::new(Some(fonts_loaded));
    iced::daemon(
        move || {
            let mut app = App::new(lock.clone(), settings.clone());
            let (main_id, open) = window::open(window::Settings {
                size: MAIN_SIZE,
                // Attach the native frame and icons before Explorer sees the window.
                visible: !cfg!(windows),
                min_size: Some(MAIN_MIN_SIZE),
                icon: Some(window_icon()),
                decorations: !cfg!(windows),
                #[cfg(windows)]
                platform_specific: window::settings::PlatformSpecific {
                    undecorated_shadow: false,
                    ..Default::default()
                },
                exit_on_close_request: false,
                ..Default::default()
            });
            app.main_id = main_id;
            // A poisoned lock still hands over the receiver, and a second
            // boot call that finds None is covered by the ready-flag check
            // in fonts_tick.
            let fonts = fonts_loaded
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            let task = Task::batch([
                open.map(Message::WindowOpened),
                app.initial_theme(),
                app.check_release(true),
                match fonts {
                    Some(loaded) => Task::future(async move {
                        // `Ok(())` means the fonts finished parsing;
                        // `Err(Canceled)` means the thread died before it
                        // could signal. Both end the logo screen: the
                        // normal interface then loads the fonts on its
                        // first text layout, exactly the behaviour before
                        // this feature.
                        match loaded.await {
                            Ok(()) | Err(_) => Message::FontsReady,
                        }
                    }),
                    None => Task::none(),
                },
            ]);
            (app, task)
        },
        App::update,
        App::view,
    )
    .title(|app: &App, id| {
        if app.dialog == Some(id) {
            String::from("Linkdrop — Settings")
        } else {
            format!("Linkdrop {}", env!("CARGO_PKG_VERSION"))
        }
    })
    .theme(|app: &App, _| app.theme())
    .subscription(App::subscription)
    .run()
}
#[cfg(test)]
mod startup_tests {
    use super::*;
    #[test]
    fn a_frame_while_fonts_load_keeps_the_logo_screen() {
        let mut app =
            App::initial_state(Arc::new(tempfile::tempfile().unwrap()), Settings::default());
        // No background thread ran in tests, so the logo screen is due.
        assert!(!app.fonts_ready);
        let at = Instant::now();
        app.fonts_tick(at, false);
        assert_eq!(app.frame_at, at);
        assert!(!app.fonts_ready);
        // The message path routes through the same method with the live flag.
        let later = Instant::now();
        let _ = app.update(Message::FontsFrame(later));
        assert_eq!(app.frame_at, later);
        assert!(!app.fonts_ready);
    }
    #[test]
    fn fonts_tick_with_the_fonts_loaded_ends_the_logo_screen() {
        let mut app =
            App::initial_state(Arc::new(tempfile::tempfile().unwrap()), Settings::default());
        app.fonts_tick(Instant::now(), true);
        assert!(app.fonts_ready);
    }
    #[test]
    fn the_boot_signal_ends_the_logo_screen_on_its_own() {
        let mut app =
            App::initial_state(Arc::new(tempfile::tempfile().unwrap()), Settings::default());
        let _ = app.update(Message::FontsReady);
        assert!(app.fonts_ready);
    }
    fn checking() -> (App, engine::Sender) {
        let mut app = App::initial_state(
            Arc::new(tempfile::tempfile().unwrap()),
            Settings {
                setup_complete: true,
                ..Settings::default()
            },
        );
        let (tx, rx) = mpsc::sync_channel(16);
        app.worker = Some(Worker {
            kind: Kind::Scan,
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
            started: Instant::now(),
        });
        app.links = "https://example.org/video".into();
        (app, tx)
    }
    fn checked_rows(success: bool) -> Vec<ToolStatus> {
        let mut rows = dependencies::empty();
        for row in rows.iter_mut().take(2) {
            row.checked = true;
            row.usable = success;
            row.path = success.then(|| PathBuf::from(row.id));
        }
        rows
    }
    #[test]
    fn download_is_available_before_the_first_window_is_shown() {
        let mut app = App::new(Arc::new(tempfile::tempfile().unwrap()), Settings::default());
        assert!(app.worker.is_none());
        assert!(app.can_start());
        app.links = "https://example.org/video".into();
        app.start(Purpose::Download);
        assert_eq!(app.pending_media, Some(Purpose::Download));
        assert!(app.worker.is_none());
    }

    #[test]
    fn stable_startup_and_late_catalog_updates() {
        let (mut app, tx) = checking();
        assert!(app.can_start());
        tx.send(Event::ToolState(checked_rows(true))).unwrap();
        tx.send(Event::Status("Checking for updates".into()))
            .unwrap();
        let _ = app.tick();
        assert_eq!(app.status, "Ready to download");
        assert!(app.can_start() && app.detail.is_empty());
        assert_eq!(app.dependency_status, "Checking for updates");
    }
    #[test]
    fn early_click_waits_without_cancelling_required_probes() {
        let (mut app, tx) = checking();
        app.start(Purpose::Download);
        assert!(app.downloading() && !app.can_start());
        assert!(!app.worker.as_ref().unwrap().cancel.load(Ordering::Acquire));
        let _ = app.update(Message::Pasted(Some("https://example.org/other".into())));
        assert_eq!(app.links, "https://example.org/video");
        tx.send(Event::ToolState(checked_rows(true))).unwrap();
        let _ = app.tick();
        assert!(app.worker.as_ref().unwrap().cancel.load(Ordering::Acquire));
        app.cancel();
        tx.send(Event::Finished("Stopped checking".into(), false))
            .unwrap();
        let _ = app.tick();
        assert!(app.can_start() && !app.busy() && !app.downloading());
    }
    #[test]
    fn missing_tools_clear_the_request_without_installing() {
        let (mut app, tx) = checking();
        app.settings.setup_complete = false;
        app.start(Purpose::Download);
        tx.send(Event::ToolState(checked_rows(false))).unwrap();
        tx.send(Event::Finished("Missing tools".into(), false))
            .unwrap();
        let _ = app.tick();
        assert!(!app.busy() && !app.can_start() && !app.downloading());
        assert_eq!(app.page, Page::Main);
        assert!(app.status.contains("yt-dlp"));
    }
    #[test]
    fn invalid_links_never_wait_for_a_scan() {
        let (mut app, tx) = checking();
        app.links.clear();
        app.start(Purpose::Download);
        tx.send(Event::ToolState(checked_rows(true))).unwrap();
        let _ = app.tick();
        assert_eq!(app.status, "Invalid video links");
        assert!(!app.downloading());
    }
}

#[cfg(test)]
mod warm_up_tests {
    use super::*;
    fn v(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }
    #[test]
    fn warm_up_exact_match() {
        assert!(is_warm_up(v(&["linkdrop", "--warm-up"])));
    }
    #[test]
    fn warm_up_no_args() {
        assert!(!is_warm_up(v(&["linkdrop"])));
        assert!(!is_warm_up(v(&[])));
    }
    #[test]
    fn warm_up_other_args() {
        assert!(!is_warm_up(v(&["linkdrop", "--warm-up2"])));
        assert!(!is_warm_up(v(&["linkdrop", "--other"])));
    }
    #[test]
    fn warm_up_not_first() {
        assert!(!is_warm_up(v(&["linkdrop", "x", "--warm-up"])));
    }
    #[cfg(unix)]
    #[test]
    fn warm_up_non_utf8() {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(vec![0xff, 0xfe]);
        assert!(!is_warm_up(vec![OsString::from("linkdrop"), bad]));
    }
}
