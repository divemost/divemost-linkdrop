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
use linkdrop_core::{
    dependencies::{self, Install, ToolStatus},
    engine::{self, AudioCodec, Auth, Content, Event, Format, Media, Purpose, Request, VideoCodec},
    Batch,
};
use settings::Settings;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

const LOGO: &[u8] = include_bytes!("../../../Linkdrop.png");
fn window_icon() -> window::Icon {
    let rgba = ::image::load_from_memory(LOGO)
        .expect("Embedded Linkdrop logo")
        .into_rgba8();
    let (width, height) = rgba.dimensions();
    window::icon::from_rgba(rgba.into_raw(), width, height).expect("RGBA window icon")
}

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
    #[cfg(not(target_os = "linux"))]
    SystemTheme(theme::Mode),
    #[cfg(target_os = "linux")]
    PollSystemTheme,
    #[cfg(target_os = "linux")]
    LinuxSystemTheme(Option<bool>),
    CloseRequested(window::Id),
    WindowResized(Size),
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
    DependencyLink(&'static str),
    UpgradeDependency(usize),
    InstallMissing(Install),
}
struct App {
    _lock: Arc<std::fs::File>,
    settings: Settings,
    draft: Settings,
    profiles: Vec<browser_profiles::Profile>,
    page: Page,
    links: String,
    check_link: String,
    content: String,
    format: String,
    quality: String,
    folder: String,
    rows: Vec<ToolStatus>,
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
    system_dark: bool,
    logo: image::Handle,
    chevrons: [image::Handle; 4],
    window_size: Size,
    #[cfg(windows)]
    frame: windows_frame::Frame,
    initial_install_attempted: bool,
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
        a.scan();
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
            links: String::new(),
            check_link: String::new(),
            content: CONTENT[0].into(),
            format: VIDEO[0].into(),
            quality: RESOLUTION[0].into(),
            rows: dependencies::empty(),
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
            window_size: Size::new(840., 540.),
            #[cfg(windows)]
            frame: windows_frame::Frame::default(),
            initial_install_attempted: false,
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
            window::resize_events().map(|(_, size)| Message::WindowResized(size)),
        ];
        #[cfg(windows)]
        subscriptions.push(
            window::open_events().map(|id| Message::Frame(windows_frame::Action::Opened(id))),
        );
        #[cfg(not(target_os = "linux"))]
        subscriptions.push(iced::system::theme_changes().map(Message::SystemTheme));
        #[cfg(target_os = "linux")]
        if self.settings.theme == "System" {
            subscriptions
                .push(iced::time::every(Duration::from_secs(5)).map(|_| Message::PollSystemTheme));
        }
        Subscription::batch(subscriptions)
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
    fn can_start(&self) -> bool {
        self.ready() && !self.downloading() && !self.updating()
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
        self.initial_install_attempted = true;
        self.dependency_status = "Installing missing dependencies…".into();
        self.dependency_log.clear();
        self.dependency_detail.clear();
        self.dependency_progress = 0.;
        self.launch(Kind::Update, move |tx, _| {
            dependencies::install_missing(tx, choice)
        });
    }
    fn upgrade_dependency(&mut self, index: usize) {
        if self.busy() {
            return;
        }
        let Some(tool) = self.rows.get(index) else {
            return;
        };
        if tool.update != linkdrop_core::package_updates::Update::Available {
            return;
        }
        let Some(package) = tool.package.clone() else {
            return;
        };
        // Clicking Update is the explicit request. Start the worker without
        // a synchronous modal dialog on the GUI thread.
        self.dependency_status = "Preparing package update…".into();
        self.dependency_log.clear();
        self.dependency_detail.clear();
        self.dependency_progress = 0.;
        self.launch(Kind::Update, move |tx, _| {
            dependencies::upgrade(tx, index, package)
        });
    }
    fn refresh_profiles(&mut self) {
        self.profiles = browser_profiles::discover();
        if self.draft.sign_in == "Use my browser" {
            let selected = std::fs::canonicalize(&self.draft.credential_path).ok();
            let profile = if self.draft.credential_path.is_empty() {
                self.profiles.first()
            } else {
                self.profiles
                    .iter()
                    .find(|p| selected.is_some() && std::fs::canonicalize(&p.path).ok() == selected)
            };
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
    fn diagnostic_problem(&self, purpose: Purpose) -> Option<&'static str> {
        if self.updating() || self.downloading() {
            return Some("Wait for the current operation to finish.");
        }
        if self.busy() && self.rows.iter().take(2).any(|row| !row.checked) {
            return Some("Checking local tools…");
        }
        if dependencies::tools_for(&self.rows, purpose).is_none() {
            return Some("Check yt-dlp on the Dependencies tab.");
        }
        if purpose == Purpose::TestSignIn && self.draft.credential_path.trim().is_empty() {
            return Some("Choose a browser profile or cookie file first.");
        }
        check_link_problem(&self.check_link, purpose)
    }

    fn start(&mut self, purpose: Purpose) {
        if let Some(worker) = &self.worker {
            if worker.kind == Kind::Scan
                && dependencies::tools_for(&self.rows, purpose).is_some()
                && self.pending_media.is_none()
            {
                // Yield optional checks to the requested media task.
                self.pending_media = Some(purpose);
                self.page = Page::Main;
                self.status = if purpose == Purpose::Download {
                    "Preparing download…"
                } else {
                    "Preparing check…"
                }
                .into();
                worker.cancel.store(true, Ordering::Release);
            }
            return;
        }
        let Some(tools) = dependencies::tools_for(&self.rows, purpose) else {
            self.status = "Required dependencies need attention".into();
            return;
        };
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
        if self.draft.sign_in != "No sign-in fallback"
            && (!PathBuf::from(&self.draft.credential_path).is_absolute()
                || (self.draft.sign_in == "Use my browser"
                    && !PathBuf::from(&self.draft.credential_path)
                        .join("cookies.sqlite")
                        .is_file())
                || (self.draft.sign_in == "Use an exported cookie file"
                    && !PathBuf::from(&self.draft.credential_path).is_file()))
        {
            self.detail = "Select a valid cookie file or browser profile.".into();
            return false;
        }
        let mut s = self.draft.clone();
        s.folder = self.folder.clone();
        s.setup_complete = self.settings.setup_complete;
        match settings::save(&s) {
            Ok(()) => {
                self.settings = s;
                self.detail.clear();
                true
            }
            Err(e) => {
                self.detail = format!("Could not save settings: {e}");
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
        if !ready
            && !self.settings.setup_complete
            && self.page == Page::Main
            && self.pending_media.is_none()
        {
            self.page = Page::Dependencies;
        }
        if kind == Kind::Scan
            && !ready
            && !self.settings.setup_complete
            && self.pending_media.is_none()
            && !self.initial_install_attempted
            && self.close_after.is_none()
            && !dependencies::missing_install_indices(&self.rows, Install::Required).is_empty()
            && linkdrop_core::package_updates::install_manager().is_some()
        {
            self.install_missing(Install::Required);
            return;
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
        self.status = self.tool_summary();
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
                        if kind == Some(Kind::Scan) && self.pending_media.is_none() {
                            self.status = if self.ready() {
                                format!("Ready to download · {s}")
                            } else {
                                s.clone()
                            };
                        }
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
                    if kind == Some(Kind::Scan) && self.ready() && self.pending_media.is_none() {
                        self.status = "Ready to download".into();
                    }
                }
                Event::Finished(s, ok) => {
                    self.worker = None;
                    if let Some(k) = kind {
                        self.finish(k, s, ok)
                    }
                }
            }
        }
        if disconnected && self.worker.is_some() {
            self.worker = None;
            if let Some(k) = kind {
                if k == Kind::Update {
                    self.rows = dependencies::empty();
                }
                self.finish(k,"Worker exited without a verified result. Restart Linkdrop before retrying an update.".into(),false)
            }
        }
        if self.worker.is_none() {
            if let Some(id) = self.close_after.take() {
                self.pending_media = None;
                return window::close(id);
            }
            if let Some(purpose) = self.pending_media.take() {
                self.start(purpose);
            }
        }
        Task::none()
    }
    fn update(&mut self, m: Message) -> Task<Message> {
        match m {
            Message::Tick => return self.tick(),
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
            Message::CloseRequested(id) => {
                if self.busy() {
                    self.close_after = Some(id);
                    if self.updating() {
                        self.dependency_detail =
                            "Linkdrop will close after the package manager finishes.".into();
                    } else {
                        self.cancel()
                    }
                } else {
                    return window::close(id);
                }
            }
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
            Message::Frame(action) => return self.frame.update(action).map(Message::Frame),
            Message::WindowResized(size) => {
                self.window_size = size;
                #[cfg(windows)]
                if let Some(id) = self.frame.id {
                    return window::is_maximized(id)
                        .map(|state| Message::Frame(windows_frame::Action::Maximized(state)));
                }
            }
            Message::ToggleDetails => self.details = !self.details,
            Message::ShowSettings(page) => {
                if self.downloading() {
                    return Task::none();
                }
                if self.page == Page::Main {
                    self.draft = self.settings.clone();
                    self.check_link = self
                        .links
                        .split([',', '\n', '\r'])
                        .map(str::trim)
                        .find(|s| !s.is_empty())
                        .unwrap_or_default()
                        .into();
                }
                // Tabs share one draft. Opening Dependencies only reads the current scan.
                self.page = page;
                self.detail.clear();
                if page == Page::Preferences && self.draft.sign_in == "Use my browser" {
                    self.refresh_profiles();
                }
                return iced::widget::operation::snap_to(
                    "settings-body",
                    iced::widget::scrollable::RelativeOffset::START,
                );
            }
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
                if self.save_draft() {
                    self.page = Page::Main;
                }
            }
            Message::Back => {
                self.page = Page::Main;
                self.detail.clear();
            }
            Message::CheckLink(value) => {
                self.check_link = value;
                self.detail.clear();
            }
            Message::Diagnostic(purpose) => {
                if self.diagnostic_problem(purpose).is_none() && self.save_draft() {
                    self.start(purpose);
                }
            }
            Message::Check => self.scan(),
            Message::InstallMissing(choice) => self.install_missing(choice),
            Message::UpgradeDependency(index) => self.upgrade_dependency(index),
            Message::DependencyLink(url) => {
                if let Err(e) = open::that(url) {
                    self.dependency_detail = format!("Could not open GitHub: {e}");
                }
            }
            Message::ReleasePage => {
                if let Err(e) = open::that(RELEASES) {
                    self.detail = format!("Could not open GitHub: {e}");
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

fn main() -> iced::Result {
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
    iced::application(
        move || {
            let mut app = App::new(lock.clone(), settings.clone());
            let task = app.initial_theme();
            (app, task)
        },
        App::update,
        App::view,
    )
    .title(concat!("Linkdrop ", env!("CARGO_PKG_VERSION")))
    .theme(App::theme)
    .subscription(App::subscription)
    .window(window::Settings {
        size: Size::new(840., 540.),
        min_size: Some(Size::new(700., 480.)),
        icon: Some(window_icon()),
        decorations: !cfg!(windows),
        #[cfg(windows)]
        platform_specific: window::settings::PlatformSpecific {
            undecorated_shadow: true,
            ..Default::default()
        },
        exit_on_close_request: false,
        ..Default::default()
    })
    .run()
}
