// SPDX-License-Identifier: GPL-3.0-or-later
//! Typed media arguments and bounded process execution. No shell is used.
use crate::{is_direct_youtube, Batch};
use std::{
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    VideoAudio,
    VideoOnly,
    AudioOnly,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Mp4,
    Mkv,
    Mp3,
    M4a,
    Opus,
    Flac,
    Wav,
    Original,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    Auto,
    Avc,
    Vp9,
    Av1,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec {
    Auto,
    Aac,
    Opus,
}
#[derive(Debug, Clone)]
pub struct Media {
    pub content: Content,
    pub format: Format,
    pub resolution: Option<u16>,
    pub bitrate: Option<u16>,
    pub video_codec: VideoCodec,
    pub audio_codec: AudioCodec,
}
impl Default for Media {
    fn default() -> Self {
        Self {
            content: Content::VideoAudio,
            format: Format::Mp4,
            resolution: None,
            bitrate: None,
            video_codec: VideoCodec::Auto,
            audio_codec: AudioCodec::Auto,
        }
    }
}
#[derive(Debug, Clone)]
pub struct Tools {
    pub ytdlp: PathBuf,
    pub ffmpeg: Option<PathBuf>,
    pub runtime: Option<JsRuntime>,
}
#[derive(Debug, Clone)]
pub enum JsRuntime {
    Deno(PathBuf),
    Node(PathBuf),
}
impl JsRuntime {
    pub fn path(&self) -> &Path {
        match self {
            Self::Deno(path) | Self::Node(path) => path,
        }
    }
    fn argument(&self) -> String {
        match self {
            Self::Deno(path) => format!("deno:{}", path.display()),
            Self::Node(path) => format!("node:{}", path.display()),
        }
    }
}
#[derive(Debug, Clone)]
pub enum Auth {
    FirefoxProfile(PathBuf),
    CookieFile(PathBuf),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Download,
    Inspect,
    TestSignIn,
}
#[derive(Debug, Clone)]
pub struct Request {
    pub batch: Batch,
    pub target: PathBuf,
    pub media: Media,
    pub tools: Tools,
    pub auth: Option<Auth>,
    pub alternative_clients: bool,
    pub diagnostics: bool,
    pub client: String,
    pub purpose: Purpose,
}

impl Media {
    pub fn validate(&self) -> Result<(), String> {
        let audio = matches!(self.content, Content::AudioOnly);
        if audio == matches!(self.format, Format::Mp4 | Format::Mkv) {
            return Err("Choose a format compatible with the content type.".into());
        }
        if self.format == Format::Mp4
            && (self.video_codec == VideoCodec::Vp9
                || (self.content == Content::VideoAudio && self.audio_codec == AudioCodec::Opus))
        {
            return Err("Choose MKV for VP9 / Opus, or change source codecs.".into());
        }
        if self
            .resolution
            .is_some_and(|v| ![2160, 1440, 1080, 720, 480, 360].contains(&v))
            || self.bitrate.is_some_and(|v| ![320, 192, 128].contains(&v))
        {
            return Err("Unsupported quality.".into());
        }
        Ok(())
    }
    fn add_args(&self, a: &mut Vec<String>) {
        let vf = match self.video_codec {
            VideoCodec::Auto => "",
            VideoCodec::Avc => "[vcodec~='^(avc1|avc3|h264)']",
            VideoCodec::Vp9 => "[vcodec~='^(vp9|vp09)']",
            VideoCodec::Av1 => "[vcodec~='^(av01|av1)']",
        };
        let af = match self.audio_codec {
            AudioCodec::Auto => "",
            AudioCodec::Aac => "[acodec~='^(mp4a|aac)']",
            AudioCodec::Opus => "[acodec^=opus]",
        };
        if self.content == Content::AudioOnly {
            let original = self.format == Format::Original;
            a.extend([
                "-f".into(),
                if original {
                    format!("ba{af}")
                } else {
                    format!("ba{af}/b{af}")
                },
            ]);
            if !original {
                a.extend(["-x".into(), "--audio-format".into(), self.ext().into()]);
                if !matches!(self.format, Format::Flac | Format::Wav) {
                    a.extend([
                        "--audio-quality".into(),
                        self.bitrate.map(|v| format!("{v}K")).unwrap_or("0".into()),
                    ]);
                }
            }
        } else {
            let cap = self
                .resolution
                .map(|v| format!("[height<={v}]"))
                .unwrap_or_default();
            let (v, au) = if self.format == Format::Mp4 {
                ("[ext=mp4]", "[ext=m4a]")
            } else {
                ("", "")
            };
            let selector = if self.content == Content::VideoOnly {
                format!("bv{v}{cap}{vf}")
            } else {
                format!("bv{v}{cap}{vf}+ba{au}{af}/b{v}{cap}{vf}{af}")
            };
            a.extend([
                "-f".into(),
                selector,
                "--remux-video".into(),
                self.ext().into(),
            ]);
            if self.content == Content::VideoAudio {
                a.extend(["--merge-output-format".into(), self.ext().into()]);
            }
        }
    }
    fn ext(&self) -> &'static str {
        match self.format {
            Format::Mp4 => "mp4",
            Format::Mkv => "mkv",
            Format::Mp3 => "mp3",
            Format::M4a => "m4a",
            Format::Opus => "opus",
            Format::Flac => "flac",
            Format::Wav => "wav",
            Format::Original => "original",
        }
    }
    fn output_template(&self, link: &str) -> String {
        let mode = match self.content {
            Content::VideoAudio => "video",
            Content::VideoOnly => "video-only",
            Content::AudioOnly => "audio",
        };
        let quality = if self.content == Content::AudioOnly {
            self.bitrate
                .map(|v| v.to_string())
                .unwrap_or("source".into())
        } else {
            self.resolution
                .map(|v| v.to_string())
                .unwrap_or("best".into())
        };
        format!(
            "%(title).150B [{}%(id)s] [{}-{}-{}-{:?}-{:?}].%(ext)s",
            if is_direct_youtube(link) {
                ""
            } else {
                "%(extractor_key)s-"
            },
            mode,
            self.ext(),
            quality,
            self.video_codec,
            self.audio_codec
        )
    }
}
pub fn arguments(r: &Request, link: &str, auth: Option<&Auth>, client: &str) -> Vec<String> {
    let youtube = is_direct_youtube(link);
    let mut a: Vec<String> = [
        "--ignore-config",
        "--no-cookies",
        "--no-cookies-from-browser",
        "--no-playlist",
        "--playlist-items",
        "1",
        "--abort-on-error",
        "--no-overwrites",
        "--windows-filenames",
        "--newline",
        "--progress",
        "--color",
        "never",
        "--encoding",
        "utf-8",
        "--no-plugin-dirs",
        "--no-remote-components",
        "--no-js-runtimes",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if r.purpose == Purpose::Download {
        if let Some(dir) = r.tools.ffmpeg.as_deref().and_then(Path::parent) {
            a.extend([
                "--ffmpeg-location".into(),
                dir.to_string_lossy().into_owned(),
            ]);
        }
        a.extend([
            "-P".into(), r.target.to_string_lossy().into_owned(),
            "-o".into(), r.media.output_template(link),
            "--progress-template".into(),
            "download:LINKDROP:%(progress._percent_str)s | %(progress._speed_str)s | ETA %(progress._eta_str)s".into(),
        ]);
    }
    if let Some(runtime) = &r.tools.runtime {
        a.extend(["--js-runtimes".into(), runtime.argument()]);
    }
    if youtube {
        match auth {
            Some(Auth::FirefoxProfile(_)) => {} // Only Prepared may convert a profile into a scoped cookie file.
            Some(Auth::CookieFile(path)) => {
                a.retain(|v| v != "--no-cookies");
                a.extend(["--cookies".into(), path.to_string_lossy().into_owned()]);
            }
            None => {}
        }
        if [
            "android_vr",
            "web_embedded",
            "mweb",
            "web",
            "tv",
            "ios",
            "android",
        ]
        .contains(&client)
        {
            a.extend([
                "--extractor-args".into(),
                format!("youtube:player_client={client}"),
            ]);
        }
    }
    if r.diagnostics && auth.is_none() {
        a.push("--verbose".into());
    }
    match r.purpose {
        Purpose::TestSignIn => a.extend(["--simulate".into(), "--print".into(), "id".into()]),
        Purpose::Inspect => a.extend(["--simulate".into(), "--list-formats".into()]),
        Purpose::Download => {
            r.media.add_args(&mut a);
            a.extend([
                "--no-simulate".into(),
                "--print".into(),
                format!("after_move:{}%(filepath)j", crate::output::MARKER),
                // --print implies quiet mode unless explicitly disabled.
                "--no-quiet".into(),
            ]);
        }
    }
    a.extend(["--".into(), link.into()]);
    a
}
#[derive(Default, Debug)]
pub struct Outcome {
    pub auth_required: bool,
    pub extractor_failure: bool,
    pub media_started: bool,
}
impl Outcome {
    pub fn observe(&mut self, line: &str) {
        self.media_started |= [
            "LINKDROP:",
            "[download]",
            "[Merger]",
            "[ExtractAudio]",
            "[VideoRemuxer]",
        ]
        .iter()
        .any(|p| line.starts_with(p));
        let s = line.to_ascii_lowercase();
        if !s.starts_with("error:") {
            return;
        }
        self.auth_required |= (s.starts_with("error: [youtube]")
            || s.starts_with("error: [youtube:"))
            && [
                "cookies are no longer valid",
                "cookies have expired",
                "sign in to confirm your age",
                "age-restricted",
                "not a bot",
                "login required",
                "sign in to confirm",
            ]
            .iter()
            .any(|v| s.contains(v));
        self.extractor_failure |= [
            "requested format is not available",
            "no video formats",
            "unable to extract",
            "no formats found",
            "player response",
        ]
        .iter()
        .any(|v| s.contains(v));
    }
}
#[derive(Debug, Clone)]
pub enum Event {
    Status(String),
    Progress(f32, String),
    Log(String),
    Finished(String, bool),
    ToolState(Vec<crate::dependencies::ToolStatus>),
}
pub type Sender = mpsc::SyncSender<Event>;
pub fn redact_log(line: &str) -> String {
    if line.chars().any(|c| c.is_control() && c != '\t') {
        return "[Control characters in diagnostic omitted]".into();
    }
    let lower = line.to_ascii_lowercase();
    // Conservative whole-line redaction prevents leaking credentials embedded in
    // URLs, headers, verbose command lines or upstream diagnostic output.
    if [
        "://",
        "authorization",
        "proxy-authorization",
        "cookie",
        "bearer ",
        "token",
        "password",
        "signature",
        "secret",
        "api_key",
        "apikey",
        "[debug]",
        "x-goog-",
        "x-amz-",
        "private key",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return "[Sensitive diagnostic omitted]".into();
    }
    let mut clean = line.to_owned();
    if let Some(home) = directories::BaseDirs::new() {
        let path = home.home_dir().to_string_lossy();
        if !path.is_empty() {
            clean = clean.replace(path.as_ref(), "[home folder]");
        }
    }
    clean.chars().take(4096).collect()
}
pub fn log(tx: &Sender, line: String) {
    let _ = tx.try_send(Event::Log(redact_log(&line)));
}
pub fn send(tx: &Sender, event: Event) {
    let _ = tx.send(event);
}
pub fn hidden_command(path: &Path) -> Command {
    let mut c = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Use both creation flags and STARTUPINFO: some launchers are GUI
        // shims that start console children of their own.
        c.creation_flags(0x08000000).show_window(0);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    // Avoid loading libraries or configuration from an arbitrary download folder.
    #[cfg(windows)]
    {
        if let Some(root) = std::env::var_os("SystemRoot") {
            c.current_dir(PathBuf::from(root).join("System32"));
        }
    }
    #[cfg(unix)]
    {
        c.current_dir("/");
    }
    c
}
#[derive(Debug)]
pub struct RunResult {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub cancelled: bool,
    pub verified: bool,
    pub outcome: Outcome,
    pub captured: Vec<String>,
}
enum Pipe {
    Line(String),
    Done(bool),
}
/// Read complete lines with a fixed memory ceiling. Discard an oversized
/// line in its entirety; never emit a fragment containing a credential.
fn bounded_line<R: BufRead>(r: &mut R) -> io::Result<Option<String>> {
    const LIMIT: usize = 16384;
    let mut line = Vec::new();
    let mut oversized = false;
    let mut seen = false;
    loop {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            if !seen {
                return Ok(None);
            }
            break;
        }
        seen = true;
        let end = buf.iter().position(|b| *b == b'\n');
        let n = end.map_or(buf.len(), |i| i + 1);
        if !oversized {
            if line.len() + n > LIMIT {
                oversized = true;
                line.clear();
            } else {
                line.extend_from_slice(&buf[..n]);
            }
        }
        r.consume(n);
        if end.is_some() {
            break;
        }
    }
    if oversized {
        return Ok(Some("[Oversized diagnostic omitted]".into()));
    }
    Ok(Some(
        String::from_utf8_lossy(&line)
            .trim_end_matches(['\r', '\n'])
            .to_string(),
    ))
}
fn reader<R: Read + Send + 'static>(input: R, tx: mpsc::SyncSender<Pipe>) {
    thread::spawn(move || {
        let mut r = BufReader::new(input);
        let clean = loop {
            match bounded_line(&mut r) {
                Ok(None) => break true,
                Err(_) => break false,
                Ok(Some(line)) => {
                    if tx.send(Pipe::Line(line)).is_err() {
                        return;
                    }
                }
            }
        };
        let _ = tx.send(Pipe::Done(clean));
    });
}
#[cfg(unix)]
fn leader_exited(pid: u32) -> io::Result<bool> {
    // Observe the child without reaping it. Its unreaped PID reserves the
    // process-group ID until we finish signalling descendants.
    loop {
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let rc = unsafe {
            libc::waitid(
                libc::P_PID,
                pid as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if rc == 0 {
            return Ok(unsafe { info.si_pid() } == pid as libc::pid_t);
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}
pub fn run_process(
    path: &Path,
    args: &[String],
    cancel: &AtomicBool,
    timeout: Option<Duration>,
    observe: impl FnMut(&str),
) -> io::Result<RunResult> {
    run_inner(path, args, cancel, timeout, true, true, observe)
}
/// Package transactions must not use a kill-on-cancel process policy.
pub fn run_package_process(
    path: &Path,
    args: &[String],
    observe: impl FnMut(&str),
) -> io::Result<RunResult> {
    run_inner(
        path,
        args,
        &AtomicBool::new(false),
        None,
        false,
        true,
        observe,
    )
}
fn run_inner(
    path: &Path,
    args: &[String],
    cancel: &AtomicBool,
    timeout: Option<Duration>,
    contained: bool,
    capture: bool,
    mut observe: impl FnMut(&str),
) -> io::Result<RunResult> {
    if !path.is_absolute() {
        return Err(io::Error::other("Executable must have an absolute path"));
    }
    // Resolve executable links for media and package commands as well as probes.
    #[cfg(windows)]
    let resolved = std::fs::canonicalize(path).ok();
    #[cfg(windows)]
    let path = resolved.as_deref().unwrap_or(path);
    let mut command = hidden_command(path);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PYTHONIOENCODING", "utf-8");
    // Prevent Homebrew metadata probes from changing the package catalog or
    // emitting analytics. Explicit upgrades still use the existing local catalog.
    if path.file_name().is_some_and(|p| p == "brew") {
        command
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("HOMEBREW_NO_ANALYTICS", "1");
    }
    #[cfg(windows)]
    let mut child = {
        use process_wrap::std::{CommandWrap, CreationFlags, JobObject};
        let mut wrapped = CommandWrap::from(command);
        // Keep the flag on the wrapped command too, including Job Object launches.
        wrapped.wrap(CreationFlags(
            windows::Win32::System::Threading::CREATE_NO_WINDOW,
        ));
        if contained {
            wrapped.wrap(JobObject);
        }
        wrapped.spawn()?
    };
    #[cfg(unix)]
    let mut child = command.spawn()?;
    let (tx, rx) = mpsc::sync_channel(256);
    #[cfg(windows)]
    {
        reader(
            child
                .stdout()
                .take()
                .ok_or_else(|| io::Error::other("Missing stdout pipe"))?,
            tx.clone(),
        );
        reader(
            child
                .stderr()
                .take()
                .ok_or_else(|| io::Error::other("Missing stderr pipe"))?,
            tx,
        );
    }
    #[cfg(unix)]
    {
        reader(
            child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("Missing stdout pipe"))?,
            tx.clone(),
        );
        reader(
            child
                .stderr
                .take()
                .ok_or_else(|| io::Error::other("Missing stderr pipe"))?,
            tx,
        );
    }
    let start = Instant::now();
    let mut ended = None;
    let mut done = 0;
    let mut pipe_ok = true;
    let mut status = None;
    let mut outcome = Outcome::default();
    let mut captured = Vec::new();
    let mut captured_bytes = 0usize;
    let mut stopped = false;
    let mut stop_at = None;
    let mut stalled_notice = false;
    // Keep ownership of the group/job through the drain phase.
    #[cfg(windows)]
    let terminate = |child: &mut Box<dyn process_wrap::std::ChildWrapper>| {
        let _ = child.kill();
    };
    #[cfg(unix)]
    let terminate = |child: &std::process::Child, leader_already_exited: bool| -> bool {
        let pid = child.id() as libc::pid_t;
        let rc = unsafe { libc::kill(-pid, libc::SIGKILL) };
        if rc == 0 {
            return true;
        }
        let errno = io::Error::last_os_error().raw_os_error();
        if leader_already_exited
            && (errno == Some(libc::ESRCH)
                || (cfg!(target_os = "macos") && errno == Some(libc::EPERM)))
        {
            return true;
        }
        // Never call Child::kill/try_wait here: the group leader must remain
        // unreaped until group cleanup finishes. A failed group signal is
        // still an unverified outcome even if we can stop the leader.
        if !leader_already_exited {
            unsafe {
                libc::kill(pid, libc::SIGKILL);
            }
        }
        false
    };
    loop {
        for _ in 0..128 {
            match rx.try_recv() {
                Ok(Pipe::Line(line)) => {
                    outcome.observe(&line);
                    observe(&line);
                    if capture
                        && captured.len() < 4096
                        && captured_bytes + line.len() <= 1024 * 1024
                    {
                        captured_bytes += line.len();
                        captured.push(line)
                    }
                }
                Ok(Pipe::Done(clean)) => {
                    done += 1;
                    pipe_ok &= clean;
                }
                Err(_) => break,
            }
        }
        #[cfg(windows)]
        if status.is_none() {
            match child.try_wait() {
                Ok(s) => status = s,
                Err(e) => {
                    if contained {
                        terminate(&mut child);
                    }
                    return Err(e);
                }
            }
        }
        #[cfg(unix)]
        if status.is_none() && !contained {
            status = child.try_wait()?;
        }
        #[cfg(unix)]
        if contained && ended.is_none() && leader_exited(child.id())? {
            ended = Some(Instant::now());
        }
        if status.is_some() && ended.is_none() {
            ended = Some(Instant::now());
        }
        let drain_stalled =
            ended.is_some_and(|t: Instant| t.elapsed() > Duration::from_secs(3)) && done < 2;
        if contained
            && !stopped
            && (cancel.load(Ordering::Acquire)
                || timeout.is_some_and(|t| start.elapsed() > t)
                || drain_stalled
                || !pipe_ok)
        {
            stopped = true;
            stop_at = Some(Instant::now());
            #[cfg(windows)]
            terminate(&mut child);
            #[cfg(unix)]
            {
                if !terminate(&child, ended.is_some()) {
                    pipe_ok = false;
                }
            }
        }
        #[cfg(unix)]
        if contained && ended.is_some() && done >= 2 {
            // Also clean up silent descendants that closed their inherited pipes.
            // Signal before reaping to avoid targeting a reused process-group ID.
            let rc = unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
            if rc != 0 {
                let errno = io::Error::last_os_error().raw_os_error();
                // Darwin returns EPERM for a group containing only its
                // exited, unreaped leader. This exception is limited to
                // this final drain branch: waitid has confirmed leader exit
                // and BOTH pipes have reached EOF. During cancellation, the
                // earlier group signal must also have succeeded (pipe_ok).
                // Never accept EPERM for a running leader.
                let normal_empty_group = errno == Some(libc::ESRCH)
                    || (cfg!(target_os = "macos") && pipe_ok && errno == Some(libc::EPERM));
                if !normal_empty_group {
                    pipe_ok = false;
                }
            }
            status = Some(child.wait()?);
            break;
        }
        if status.is_some() && done >= 2 {
            break;
        }
        if stop_at.is_some_and(|t: Instant| t.elapsed() > Duration::from_secs(5)) {
            break;
        }
        if !contained && drain_stalled {
            break;
        }
        if !contained && !stalled_notice && start.elapsed() > Duration::from_secs(300) {
            stalled_notice = true;
            observe("Package manager still running after five minutes. Check for an authorization prompt. It has not been terminated.");
        }
        thread::sleep(Duration::from_millis(20));
    }
    #[cfg(unix)]
    if contained && status.is_none() {
        // A killed leader may remain waitable even if a detached process holds
        // a pipe. Reap only after all group signalling has finished.
        if leader_exited(child.id())? {
            status = Some(child.wait()?);
        } else {
            thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
    let verified = status.is_some() && done >= 2 && pipe_ok;
    Ok(RunResult {
        success: status.is_some_and(|s| s.success()) && !stopped && verified,
        exit_code: status.and_then(|s| s.code()),
        cancelled: cancel.load(Ordering::Acquire),
        verified,
        outcome,
        captured,
    })
}
// yt-dlp launches these tools itself. Match the targets used by probe_path,
// including the directory containing FFprobe, without resolving links on
// the UI thread or changing the paths tracked for package management.
#[cfg(windows)]
fn resolve_media_links(tools: &mut Tools) {
    fn resolve(path: &mut PathBuf) {
        if path.is_absolute() {
            if let Ok(target) = std::fs::canonicalize(&*path) {
                *path = target;
            }
        }
    }
    if let Some(path) = &mut tools.ffmpeg {
        resolve(path);
    }
    if let Some(JsRuntime::Deno(path) | JsRuntime::Node(path)) = &mut tools.runtime {
        resolve(path);
    }
}

pub fn run_batch(mut r: Request, tx: Sender, cancel: Arc<AtomicBool>) {
    #[cfg(windows)]
    resolve_media_links(&mut r.tools);
    let result = (|| -> Result<(String, bool), String> {
        if r.purpose == Purpose::Download {
            r.media.validate()?;
            if !r.target.is_absolute() {
                return Err("Select an absolute download folder.".into());
            }
            std::fs::create_dir_all(&r.target).map_err(|e| e.to_string())?;
        }
        if r.purpose == Purpose::TestSignIn
            && (!r.batch.current().is_some_and(is_direct_youtube) || r.auth.is_none())
        {
            return Err("Choose an authorized sign-in and a direct YouTube link.".into());
        }
        while let Some(link) = r.batch.current().map(str::to_owned) {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            let prefix = if r.batch.total() > 1 {
                format!(
                    "Video {} of {} — ",
                    r.batch.number().unwrap(),
                    r.batch.total()
                )
            } else {
                String::new()
            };
            send(
                &tx,
                Event::Status(format!("{prefix}Connecting to website…")),
            );
            let youtube = is_direct_youtube(&link);
            if youtube && r.tools.runtime.is_none() {
                log(&tx, "YouTube may need Deno or Node.js. Install one in Manage dependencies if extraction fails.".into());
            }
            let mut active_auth = r.purpose == Purpose::TestSignIn;
            let mut clients = vec![if youtube {
                r.client.clone()
            } else {
                "default".into()
            }];
            if youtube && r.alternative_clients && r.purpose == Purpose::Download {
                for name in ["android_vr", "web_embedded", "mweb"] {
                    if !clients.iter().any(|c| c == name) {
                        clients.push(name.into());
                    }
                }
            }
            let mut index = 0;
            let snapshot = if r.purpose == Purpose::Download {
                Some(crate::output::Snapshot::new(&r.target)?)
            } else {
                None
            };
            let mut existing = false;
            let success = loop {
                let client = &clients[index];
                // Check that selected tools still exist before opening browser credentials.
                let ffprobe = if r.purpose == Purpose::Download {
                    let ffmpeg = r
                        .tools
                        .ffmpeg
                        .as_deref()
                        .ok_or("FFmpeg is required for downloads.")?;
                    let probe = crate::dependencies::sibling_ffprobe(ffmpeg)
                        .ok_or("Invalid FFmpeg directory.")?;
                    for path in [ffmpeg, probe.as_path()] {
                        crate::trust::validate(path)
                            .map_err(|_| "Check FFmpeg and FFprobe in Manage dependencies.")?;
                    }
                    Some(probe)
                } else {
                    None
                };
                crate::trust::validate(&r.tools.ytdlp)
                    .map_err(|_| "Check yt-dlp in Manage dependencies.")?;
                if r.tools
                    .runtime
                    .as_ref()
                    .is_some_and(|runtime| crate::trust::validate(runtime.path()).is_err())
                {
                    r.tools.runtime = None;
                    log(
                        &tx,
                        "Optional JavaScript runtime unavailable. Continuing without it.".into(),
                    );
                }
                let prepared = if active_auth {
                    Some(crate::credentials::Prepared::new(
                        r.auth.as_ref().ok_or("No sign-in selected.")?,
                    )?)
                } else {
                    None
                };
                let auth = prepared.as_ref().map(|p| &p.auth);
                let args = arguments(&r, &link, auth, client);
                crate::trust::validate(&r.tools.ytdlp).map_err(|_| {
                    "yt-dlp missing or unusable before launch. Recheck Manage dependencies."
                })?;
                let mut final_report = crate::output::FinalReport::default();
                let result = run_inner(
                    &r.tools.ytdlp,
                    &args,
                    &cancel,
                    if r.purpose == Purpose::Download {
                        None
                    } else {
                        Some(Duration::from_secs(120))
                    },
                    true,
                    false,
                    |line| {
                        // Authenticated logs are suppressed: they may expose local credential paths.
                        if final_report.observe(line) {
                            return;
                        }
                        if let Some(p) = line.strip_prefix("LINKDROP:") {
                            if let Some(number) = p
                                .trim()
                                .split('%')
                                .next()
                                .and_then(|v| v.trim().parse::<f32>().ok())
                                .filter(|v| v.is_finite())
                            {
                                let detail = if active_auth {
                                    format!("{number:.1}%")
                                } else {
                                    redact_log(p.trim())
                                };
                                let _ =
                                    tx.try_send(Event::Progress(number.clamp(0.0, 100.0), detail));
                            }
                        } else if !active_auth {
                            let target = r.target.to_string_lossy();
                            let clean = if target.is_empty() {
                                line.to_owned()
                            } else {
                                line.replace(target.as_ref(), "[download folder]")
                            };
                            log(&tx, clean);
                        }
                    },
                )
                .map_err(|e| e.to_string())?;
                if let Some(p) = prepared {
                    p.cleanup()?;
                }
                if !result.verified {
                    return Err("Process completion could not be verified; batch stopped.".into());
                }
                if result.cancelled {
                    break false;
                }
                if result.success {
                    if let (Some(snapshot), Some(ffprobe)) = (&snapshot, &ffprobe) {
                        send(&tx, Event::Status(format!("{prefix}Verifying media…")));
                        match snapshot.verify(&final_report, ffprobe, &r.media, &cancel) {
                            Ok(crate::output::FileOutcome::Downloaded) => {}
                            Ok(crate::output::FileOutcome::Existing) => {
                                existing = true;
                            }
                            Err(message) => {
                                log(&tx, message);
                                break false;
                            }
                        }
                    }
                    break true;
                }
                if youtube
                    && !active_auth
                    && !result.outcome.media_started
                    && result.outcome.auth_required
                    && r.auth.is_some()
                    && r.purpose == Purpose::Download
                {
                    active_auth = true;
                    send(
                        &tx,
                        Event::Status(format!("{prefix}Retrying with saved sign-in…")),
                    );
                    continue;
                }
                if youtube
                    && !active_auth
                    && !result.outcome.auth_required
                    && !result.outcome.media_started
                    && result.outcome.extractor_failure
                    && index + 1 < clients.len()
                {
                    index += 1;
                    continue;
                }
                break false;
            };
            if cancel.load(Ordering::Acquire) {
                break;
            }
            if success && existing {
                r.batch.record_existing();
            } else {
                r.batch.record(success);
            }
            log(
                &tx,
                format!(
                    "{prefix}{}",
                    if success && existing {
                        "Already existed (verified)"
                    } else if success {
                        "Completed"
                    } else {
                        "Failed"
                    }
                ),
            );
            if r.purpose != Purpose::Download {
                return Ok((
                    match (r.purpose, success) {
                        (Purpose::TestSignIn, true) => "This video is accessible. Public videos may also work without signing in.",
                        (Purpose::TestSignIn, false) => "Could not access this video. Check the YouTube link and selected sign-in method.",
                        (_, true) => "Available formats are in Download details. No files were downloaded.",
                        (_, false) => "Could not list formats. Check the link and Download details.",
                    }.into(),
                    success,
                ));
            }
        }
        let ok = !cancel.load(Ordering::Acquire)
            && r.batch.unfinished() == 0
            && r.batch.failed().is_empty();
        Ok((
            if cancel.load(Ordering::Acquire) {
                format!("Cancelled — {}", r.batch.summary())
            } else {
                r.batch.summary()
            },
            ok,
        ))
    })();
    let (message, success) = result.unwrap_or_else(|e| (e, false));
    send(&tx, Event::Finished(message, success));
}
#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Request {
        Request {
            batch: Batch::from_input("https://youtu.be/dQw4w9WgXcQ").unwrap(),
            target: PathBuf::from("/output"),
            media: Media::default(),
            tools: Tools {
                ytdlp: "yt-dlp".into(),
                ffmpeg: Some("/tools/ffmpeg".into()),
                runtime: Some(JsRuntime::Deno("/tools/deno".into())),
            },
            auth: None,
            alternative_clients: true,
            diagnostics: false,
            client: "default".into(),
            purpose: Purpose::Download,
        }
    }
    #[test]
    fn no_auth_for_non_youtube_and_literal_url() {
        let r = request();
        let auth = Auth::FirefoxProfile("/private".into());
        let a = arguments(&r, "https://example.org/a?x=1&z=2", Some(&auth), "web");
        assert!(!a
            .iter()
            .any(|v| v == "--cookies-from-browser" || v == "--extractor-args"));
        assert_eq!(a[a.len() - 2], "--");
        assert_eq!(a.last().unwrap(), "https://example.org/a?x=1&z=2");
    }
    #[cfg(windows)]
    #[test]
    fn child_tool_arguments_use_resolved_media_directory() {
        let dir = tempfile::tempdir().unwrap();
        let links = dir.path().join("links");
        std::fs::create_dir(&links).unwrap();
        let mut r = request();
        r.tools.ffmpeg = Some(links.join("../ffmpeg.exe"));
        let node = links.join("../node.exe");
        std::fs::write(r.tools.ffmpeg.as_ref().unwrap(), []).unwrap();
        std::fs::write(&node, []).unwrap();
        r.tools.runtime = Some(JsRuntime::Node(node.clone()));
        resolve_media_links(&mut r.tools);
        let args = arguments(&r, "https://youtu.be/dQw4w9WgXcQ", None, "default");
        let folder = dir.path().canonicalize().unwrap();
        assert!(args
            .windows(2)
            .any(|w| w[0] == "--ffmpeg-location" && w[1] == folder.to_string_lossy()));
        assert!(args.windows(2).any(|w| w[0] == "--js-runtimes"
            && w[1] == format!("node:{}", node.canonicalize().unwrap().display())));
    }
    #[test]
    fn optional_runtime_arguments() {
        let mut r = request();
        r.tools.runtime = None;
        let a = arguments(&r, "https://example.org/a", None, "default");
        assert!(!a.iter().any(|v| v == "--js-runtimes"));
        r.tools.runtime = Some(JsRuntime::Node("/tools/node".into()));
        let a = arguments(
            &r,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            None,
            "default",
        );
        assert!(a
            .windows(2)
            .any(|w| w[0] == "--js-runtimes" && w[1] == "node:/tools/node"));
    }
    #[test]
    fn final_path_requested_only_for_downloads() {
        let mut r = request();
        let link = "https://example.org/a";
        let a = arguments(&r, link, None, "default");
        assert!(a
            .windows(2)
            .any(|w| w[0] == "--print" && w[1] == "after_move:LINKDROP_FILE:%(filepath)j"));
        assert!(a.iter().any(|v| v == "--no-simulate"));
        for purpose in [Purpose::Inspect, Purpose::TestSignIn] {
            r.purpose = purpose;
            let a = arguments(&r, link, None, "default");
            assert!(!a
                .iter()
                .any(|v| v.contains("LINKDROP_FILE:") || v == "--ffmpeg-location" || v == "-P"));
        }
    }
    #[test]
    fn format_constraints() {
        let mut m = Media {
            audio_codec: AudioCodec::Opus,
            ..Media::default()
        };
        assert!(m.validate().is_err());
        m.format = Format::Mkv;
        assert!(m.validate().is_ok());
    }
    #[test]
    fn logs_redact_sensitive_content() {
        for raw in [
            "https://example.org/a?token=secret",
            "Authorization: Bearer abc",
            "Cookie: abc",
            "[debug] Command-line config: ['secret']",
        ] {
            assert_eq!(redact_log(raw), "[Sensitive diagnostic omitted]");
        }
        assert_eq!(redact_log("Download complete"), "Download complete");
    }
    #[test]
    fn long_diagnostic_is_discarded_without_fragments() {
        let raw = format!("Authorization: {}\nnext\n", "x".repeat(40000));
        let mut reader = std::io::Cursor::new(raw.as_bytes());
        assert_eq!(
            bounded_line(&mut reader).unwrap().as_deref(),
            Some("[Oversized diagnostic omitted]")
        );
        assert_eq!(bounded_line(&mut reader).unwrap().as_deref(), Some("next"));
        assert!(bounded_line(&mut reader).unwrap().is_none());
    }
    #[test]
    fn diagnostic_auth_only() {
        let mut o = Outcome::default();
        o.observe("A title says sign in to confirm");
        assert!(!o.auth_required);
        o.observe("ERROR: [youtube] sign in to confirm your age");
        assert!(o.auth_required);
    }
}
