// SPDX-License-Identifier: GPL-3.0-or-later
//! Discover user-installed tools automatically; update via their verified package manager.
use crate::{
    engine::{self, Event, JsRuntime, Purpose, Sender, Tools},
    package_updates::{self, Package, Update},
    trust,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

#[derive(Debug, Clone)]
pub struct ToolStatus {
    pub name: &'static str,
    pub id: &'static str,
    pub path: Option<PathBuf>,
    pub version: String,
    pub status: String,
    pub checked: bool,
    pub usable: bool,
    pub package: Option<Package>,
    pub update: Update,
}
const SPECS: [(&str, &str, &str); 4] = [
    ("yt-dlp", "yt-dlp", "--version"),
    ("FFmpeg + FFprobe", "ffmpeg", "-version"),
    ("Deno", "deno", "--version"),
    ("Node.js", "node", "--version"),
];
fn executable(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}
/// FFprobe must come from the same directory as the selected FFmpeg.
pub(crate) fn sibling_ffprobe(ffmpeg: &Path) -> Option<PathBuf> {
    Some(ffmpeg.parent()?.join(executable("ffprobe")))
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}
fn paths_from(value: std::ffi::OsString, dirs: &mut Vec<PathBuf>) {
    dirs.extend(std::env::split_paths(&value));
}
#[cfg(windows)]
fn windows_registered_paths(name: &str, dirs: &mut Vec<PathBuf>, files: &mut Vec<PathBuf>) {
    use winreg::{
        enums::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        },
        RegKey,
    };
    fn expand(s: &str) -> String {
        let mut result = String::new();
        let mut rest = s;
        while let Some(start) = rest.find('%') {
            result.push_str(&rest[..start]);
            rest = &rest[start + 1..];
            let Some(end) = rest.find('%') else {
                result.push('%');
                result.push_str(rest);
                return result;
            };
            let key = &rest[..end];
            match std::env::var(key) {
                Ok(v) => result.push_str(&v),
                Err(_) => {
                    result.push('%');
                    result.push_str(key);
                    result.push('%');
                }
            }
            rest = &rest[end + 1..];
        }
        result.push_str(rest);
        result
    }
    for (h, key) in [
        (HKEY_CURRENT_USER, "Environment"),
        (
            HKEY_LOCAL_MACHINE,
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        ),
    ] {
        if let Ok(k) = RegKey::predef(h).open_subkey(key) {
            if let Ok(path) = k.get_value::<String, _>("Path") {
                paths_from(expand(&path).into(), dirs);
            }
        }
    }
    for h in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let key = format!(
            r"Software\Microsoft\Windows\CurrentVersion\App Paths\{}",
            executable(name)
        );
        for access in [
            KEY_READ,
            KEY_READ | KEY_WOW64_64KEY,
            KEY_READ | KEY_WOW64_32KEY,
        ] {
            if let Ok(k) = RegKey::predef(h).open_subkey_with_flags(&key, access) {
                if let Ok(p) = k.get_value::<String, _>("") {
                    files.push(PathBuf::from(expand(&p).trim_matches('"')));
                }
            }
        }
    }
}
pub(crate) fn candidates(name: &str) -> Vec<PathBuf> {
    let exe = executable(name);
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        paths_from(path, &mut dirs);
    }
    // Per-user package-manager locations, including a freshly installed WinGet
    // package before the parent process has received an updated PATH.
    #[cfg(windows)]
    {
        windows_registered_paths(name, &mut dirs, &mut files);
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            dirs.push(local.join("Microsoft/WinGet/Links"));
            dirs.push(local.join("Microsoft/WindowsApps"));
            dirs.push(local.join("Programs"));
        }
        if let Some(p) = std::env::var_os("ProgramFiles") {
            let p = PathBuf::from(p);
            dirs.push(p.join("WinGet/Links"));
            dirs.push(p.join("nodejs"));
        }
        if let Some(p) = std::env::var_os("ChocolateyInstall") {
            dirs.push(PathBuf::from(p).join("bin"));
        }
        if let Some(p) = std::env::var_os("SCOOP") {
            dirs.push(PathBuf::from(p).join("shims"));
        }
    }
    if let Some(home) = directories::BaseDirs::new() {
        let h = home.home_dir();
        dirs.extend([
            h.join(".local/bin"),
            h.join(".deno/bin"),
            h.join(".cargo/bin"),
            h.join("bin"),
        ]);
        #[cfg(windows)]
        dirs.push(h.join("scoop/shims"));
    }
    if let Some(p) = std::env::var_os("DENO_INSTALL") {
        dirs.push(PathBuf::from(p).join("bin"));
    }
    if let Some(p) = std::env::var_os("PIPX_BIN_DIR") {
        dirs.push(PathBuf::from(p));
    }
    if let Some(p) = std::env::var_os("CARGO_HOME") {
        dirs.push(PathBuf::from(p).join("bin"));
    }
    #[cfg(unix)]
    dirs.extend([
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ]);
    #[cfg(target_os = "macos")]
    dirs.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/opt/local/bin"),
    ]);
    #[cfg(target_os = "linux")]
    {
        dirs.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin"));
        if let Some(home) = directories::BaseDirs::new() {
            dirs.push(home.home_dir().join(".linuxbrew/bin"));
        }
    }
    // Do not execute arbitrary binaries merely because they are located next
    // to the downloaded application. Portable tools must be explicitly placed
    // on the user's PATH; normal package-manager locations still work.
    files.extend(
        dirs.into_iter()
            .filter(|p| p.is_absolute())
            .map(|p| p.join(&exe)),
    );
    let mut seen = HashSet::new();
    files
        .into_iter()
        .filter(|p| p.is_absolute() && p.exists() && seen.insert(p.clone()))
        .collect()
}
pub fn find(name: &str) -> Option<PathBuf> {
    candidates(name)
        .into_iter()
        .find(|p| trust::validate(p).is_ok())
}
// Minimum Deno version required by the current yt-dlp EJS runtime.
fn runtime_supported(version: &str, minimum: (u32, u32, u32)) -> bool {
    let Some(core) = version.split('+').next() else {
        return false;
    };
    if core.contains('-') {
        return false;
    }
    let mut numbers = core.split('.');
    let parsed = (|| {
        Some((
            numbers.next()?.parse::<u32>().ok()?,
            numbers.next()?.parse::<u32>().ok()?,
            numbers.next()?.parse::<u32>().ok()?,
        ))
    })();
    parsed.is_some_and(|v| v >= minimum) && numbers.next().is_none()
}
fn table_has(lines: &[String], name: &str) -> bool {
    lines.iter().any(|line| {
        let mut words = line.split_whitespace();
        words.next().is_some_and(|flags| {
            !flags.is_empty() && flags.bytes().all(|b| b.is_ascii_uppercase() || b == b'.')
        }) && words
            .next()
            .is_some_and(|names| names.split(',').any(|n| n == name))
    })
}
fn ffmpeg_capabilities(encoders: &[String], muxers: &[String]) -> bool {
    // All offered audio conversions and video container operations must be
    // supported by this build; no silent substitution with another binary.
    ["aac", "libmp3lame", "libopus", "flac", "pcm_s16le"]
        .iter()
        .all(|n| table_has(encoders, n))
        && ["mp4", "matroska", "mp3", "ipod", "opus", "flac", "wav"]
            .iter()
            .all(|n| table_has(muxers, n))
}
fn probe_path(i: usize, path: &Path, cancel: &AtomicBool) -> Option<String> {
    if cancel.load(Ordering::Acquire) || !is_executable(path) {
        return None;
    }
    // Probe the actual target instead of a portable WinGet link when possible.
    // Avoid canonicalizing Unix Python entry points, which may rely on their path.
    #[cfg(windows)]
    let resolved = std::fs::canonicalize(path).ok();
    #[cfg(windows)]
    let path = resolved.as_deref().unwrap_or(path);
    let mut args = vec![SPECS[i].2.to_owned()];
    if i == 0 {
        args.splice(0..0, ["--ignore-config".into(), "--no-plugin-dirs".into()]);
    }
    let run = |p: &Path, args: &[String]| {
        if trust::validate(p).is_err() {
            return None;
        }
        engine::run_process(p, args, cancel, Some(Duration::from_secs(8)), |_| {}).ok()
    };
    let result = run(path, &args)?;
    if !result.success {
        return None;
    }
    let version = result.captured.iter().find_map(|s| {
        let v = match i {
            0 => {
                let v = s.trim();
                if !v.chars().next().is_some_and(|c| c.is_ascii_digit()) || !v.contains('.') {
                    return None;
                }
                v
            }
            1 => s
                .strip_prefix("ffmpeg version ")?
                .split_whitespace()
                .next()?,
            2 => s.strip_prefix("deno ")?.split_whitespace().next()?,
            _ => s.trim().strip_prefix('v')?,
        };
        if v.is_empty() || !v.bytes().any(|b| b.is_ascii_digit()) {
            None
        } else {
            Some(v.chars().take(80).collect::<String>())
        }
    })?;
    if i == 0 {
        let help = run(
            path,
            &[
                "--ignore-config".into(),
                "--no-plugin-dirs".into(),
                "--help".into(),
            ],
        )?;
        if !help.success
            || ![
                "--no-js-runtimes",
                "--no-remote-components",
                "--progress-template",
                "--no-plugin-dirs",
                "--no-simulate",
                "--print",
            ]
            .iter()
            .all(|flag| help.captured.iter().any(|line| line.contains(flag)))
        {
            return None;
        }
    }
    if (i == 2 && !runtime_supported(&version, (2, 3, 0)))
        || (i == 3 && !runtime_supported(&version, (22, 0, 0)))
    {
        return None;
    }
    if i == 1 {
        // yt-dlp uses --ffmpeg-location pointing at this directory. Do not mix
        // FFmpeg with an unrelated FFprobe installation elsewhere on PATH.
        let p = sibling_ffprobe(path)?;
        if !is_executable(&p) {
            return None;
        }
        let result = run(&p, &["-version".into()])?;
        if !result.success {
            return None;
        }
        let matching = result.captured.iter().any(|s| {
            s.strip_prefix("ffprobe version ")
                .and_then(|v| v.split_whitespace().next())
                .is_some_and(|v| v == version)
        });
        if !matching {
            return None;
        }
        let encoders = run(path, &["-hide_banner".into(), "-encoders".into()])?;
        let muxers = run(path, &["-hide_banner".into(), "-muxers".into()])?;
        if !encoders.success
            || !muxers.success
            || !ffmpeg_capabilities(&encoders.captured, &muxers.captured)
        {
            return None;
        }
    }
    Some(version)
}
fn blank(i: usize) -> ToolStatus {
    ToolStatus {
        name: SPECS[i].0,
        id: SPECS[i].1,
        path: None,
        version: String::new(),
        status: "Not checked".into(),
        checked: false,
        usable: false,
        package: None,
        update: Update::Unknown,
    }
}
pub fn empty() -> Vec<ToolStatus> {
    (0..SPECS.len()).map(blank).collect()
}
fn probe(i: usize, cancel: &AtomicBool) -> ToolStatus {
    probe_candidates(i, candidates(SPECS[i].1), cancel)
}

fn probe_candidates(i: usize, paths: Vec<PathBuf>, cancel: &AtomicBool) -> ToolStatus {
    let mut t = blank(i);
    let mut broken = None;
    for p in paths {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        if let Some(version) = probe_path(i, &p, cancel) {
            t.path = Some(p);
            t.version = version;
            t.checked = true;
            t.usable = true;
            t.status = "Installed — verified".into();
            return t;
        }
        if broken.is_none() {
            broken = Some(p);
        }
    }
    t.path = broken;
    t.checked = !cancel.load(Ordering::Acquire);
    t.status = if !t.checked {
        "Check cancelled"
    } else if t.path.is_some() {
        "Installed but incompatible or unusable — check requirements"
    } else {
        "Not installed"
    }
    .into();
    t
}

pub fn tools(rows: &[ToolStatus]) -> Option<Tools> {
    tools_for(rows, Purpose::Download)
}

pub fn tools_for(rows: &[ToolStatus], purpose: Purpose) -> Option<Tools> {
    let [ytdlp, ffmpeg, deno, node] = rows else {
        return None;
    };
    if !ytdlp.usable {
        return None;
    }
    let runtime = if deno.usable {
        deno.path.clone().map(JsRuntime::Deno)
    } else if node.usable {
        node.path.clone().map(JsRuntime::Node)
    } else {
        None
    };
    Some(Tools {
        ytdlp: ytdlp.path.clone()?,
        ffmpeg: if purpose == Purpose::Download {
            Some(ffmpeg.path.clone().filter(|_| ffmpeg.usable)?)
        } else {
            None
        },
        runtime,
    })
}
// A post-update check must inspect the original discovery path, not silently
// fall back to another executable on PATH.
fn probe_selected(i: usize, path: &Path, cancel: &AtomicBool) -> ToolStatus {
    let mut t = blank(i);
    t.checked = true;
    t.path = Some(path.to_owned());
    if let Some(version) = probe_path(i, path, cancel) {
        t.version = version;
        t.usable = true;
        t.status = "Installed — verified".into();
    } else {
        t.status = "Selected installation incompatible or unusable after update".into();
    }
    t
}
fn scan_rows(
    tx: &Sender,
    cancel: &AtomicBool,
    selected: Option<(usize, &Path)>,
) -> Vec<ToolStatus> {
    let mut rows = empty();
    for i in 0..SPECS.len() {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        engine::send(tx, Event::Status(format!("Checking {}…", SPECS[i].0)));
        rows[i] = match selected {
            Some((index, path)) if i == index => probe_selected(i, path, cancel),
            _ => probe(i, cancel),
        };
        if let Some(path) = &rows[i].path {
            engine::log(tx, format!("{}: {}", rows[i].name, path.display()));
        }
        engine::send(tx, Event::ToolState(rows.clone()));
    }
    // Complete all local executable checks before asking package managers
    // about updates. The GUI can use the tools as soon as these checks pass.
    engine::send(tx, Event::Status("Checking for dependency updates…".into()));
    for i in 0..SPECS.len() {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        if rows[i].usable {
            if let Some(path) = &rows[i].path {
                if let Some(package) = package_updates::owner(i, path, cancel) {
                    let manager = package.manager.name();
                    rows[i].update = package_updates::check(&package, cancel);
                    rows[i].status = match rows[i].update {
                        Update::Available => format!("Installed via {manager} — update available"),
                        Update::NoneReported => {
                            format!("Installed via {manager} — no update reported")
                        }
                        Update::Unknown => {
                            format!("Installed via {manager} — update status unverified")
                        }
                    };
                    rows[i].package = Some(package);
                } else {
                    rows[i].status = "Installed — update manually".into();
                }
            }
        }
        engine::send(tx, Event::ToolState(rows.clone()));
        let checked = i + 1;
        let total = SPECS.len();
        let _ = tx.try_send(Event::Progress(
            checked as f32 * 100.0 / total as f32,
            format!("Checked {checked} of {total} dependencies"),
        ));
    }
    rows
}
// A crash or unverified installer exit must never silently permit another
// package operation. Keep a private, persistent marker before launching.
fn transaction_dir() -> std::io::Result<PathBuf> {
    let d = directories::ProjectDirs::from("net", "Divemost", "Linkdrop Rust")
        .ok_or_else(|| std::io::Error::other("Application data unavailable"))?
        .data_local_dir()
        .join("package-transaction");
    Ok(d)
}
fn transaction_marker() -> std::io::Result<PathBuf> {
    let d = transaction_dir()?;
    std::fs::create_dir_all(&d)?;
    crate::private_dir::protect(&d)?;
    Ok(d.join("pending"))
}
fn marker_pending(path: &Path) -> std::io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
fn begin_marker(path: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(b"Linkdrop package transaction pending\\n")?;
    file.sync_all()?;
    #[cfg(unix)]
    std::fs::File::open(
        path.parent()
            .ok_or_else(|| std::io::Error::other("Missing transaction directory"))?,
    )?
    .sync_all()?;
    Ok(())
}
pub fn package_recovery_required() -> std::io::Result<bool> {
    let dir = transaction_dir()?;
    if !crate::private_dir::protect_if_present(&dir)? {
        return Ok(false);
    }
    marker_pending(&dir.join("pending"))
}
/// Call only after explicit user confirmation that the external manager and
/// its installers have finished, with the application's instance lock held.
pub fn acknowledge_package_recovery() -> std::io::Result<()> {
    let path = transaction_marker()?;
    if marker_pending(&path)? {
        std::fs::remove_file(path)?;
    }
    Ok(())
}
pub fn scan(tx: Sender, cancel: Arc<AtomicBool>) {
    if !matches!(package_recovery_required(), Ok(false)) {
        engine::send(&tx, Event::ToolState(empty()));
        engine::send(
            &tx,
            Event::Finished(
                "Package recovery required — restart Linkdrop after the installer finishes.".into(),
                false,
            ),
        );
        return;
    }
    let rows = scan_rows(&tx, &cancel, None);
    let cancelled = cancel.load(Ordering::Acquire);
    let ok = tools(&rows).is_some() && !cancelled;
    engine::send(
        &tx,
        Event::Finished(
            if cancelled {
                "Check interrupted. Select Check again to finish.".into()
            } else if ok {
                "Required executables verified".into()
            } else {
                "Required dependencies need attention".into()
            },
            ok,
        ),
    );
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Install {
    Required,
    Deno,
}

/// Never replace an existing external installation or install a second runtime.
pub fn missing_install_indices(rows: &[ToolStatus], choice: Install) -> Vec<usize> {
    let [ytdlp, ffmpeg, deno, node] = rows else {
        return Vec::new();
    };
    if rows.iter().any(|row| !row.checked) {
        return Vec::new();
    }
    if choice == Install::Deno {
        return if !deno.usable && !node.usable && deno.path.is_none() && node.path.is_none() {
            vec![2]
        } else {
            Vec::new()
        };
    }
    let mut missing = Vec::new();
    for (index, row) in [(0, ytdlp), (1, ffmpeg)] {
        if row.path.is_none() && !row.usable {
            missing.push(index);
        }
    }
    missing
}

pub fn install_missing(tx: Sender, choice: Install) {
    let cancel = AtomicBool::new(false);
    let Some((manager, executable)) = package_updates::install_manager() else {
        engine::send(
            &tx,
            Event::Finished(
                "No supported installer found. Install the missing tools manually.".into(),
                false,
            ),
        );
        return;
    };
    if !matches!(package_recovery_required(), Ok(false)) {
        engine::send(
            &tx,
            Event::Finished(
                "Package recovery required — no installation started.".into(),
                false,
            ),
        );
        return;
    }
    let rows = scan_rows(&tx, &cancel, None);
    let missing = missing_install_indices(&rows, choice);
    let mut all_ok = true;
    for index in missing {
        // Discovery may have changed since the scan, including after installing
        // another package. Reuse whatever is present instead of making a copy.
        if probe(index, &cancel).path.is_some() {
            continue;
        }
        if index == 2 && probe(3, &cancel).usable {
            continue;
        }
        if package_updates::already_registered(manager, &executable, index, &cancel) != Some(false)
        {
            engine::log(&tx, format!("{}: installation already registered or status unknown; repair or check manually.", SPECS[index].0));
            all_ok = false;
            continue;
        }
        let Some(args) = package_updates::install_args(manager, index) else {
            all_ok = false;
            break;
        };
        let Ok(marker) = transaction_marker() else {
            all_ok = false;
            break;
        };
        if begin_marker(&marker).is_err() {
            all_ok = false;
            break;
        }
        engine::send(
            &tx,
            Event::Status(format!(
                "Installing {} with {}…",
                SPECS[index].0,
                manager.name()
            )),
        );
        let result = engine::run_package_process(&executable, &args, |line| {
            engine::log(&tx, line.to_owned())
        });
        // A completed, nonzero installer exit is a reported failure, not an
        // ongoing installer. An unverified process leaves the recovery marker.
        match result {
            Ok(result) if result.verified => {
                if std::fs::remove_file(&marker).is_err() {
                    all_ok = false;
                    break;
                }
                if !result.success {
                    engine::log(
                        &tx,
                        format!(
                            "{} installation failed: exit {:?}",
                            SPECS[index].0, result.exit_code
                        ),
                    );
                    all_ok = false;
                    break;
                }
            }
            _ => {
                all_ok = false;
                break;
            }
        }
        if !probe(index, &cancel).usable {
            engine::log(
                &tx,
                format!(
                    "{} installed but not verified; check the installation or restart Linkdrop.",
                    SPECS[index].0
                ),
            );
            all_ok = false;
        }
    }
    if !matches!(package_recovery_required(), Ok(false)) {
        engine::send(&tx, Event::ToolState(empty()));
        engine::send(
            &tx,
            Event::Finished(
                "Installation not verified — finish the installer, then restart Linkdrop.".into(),
                false,
            ),
        );
        return;
    }
    let rows = scan_rows(&tx, &cancel, None);
    let ready = tools(&rows).is_some();
    engine::send(
        &tx,
        Event::Finished(
            if all_ok && ready {
                "Dependencies ready"
            } else {
                "Installation incomplete — review dependency details"
            }
            .into(),
            all_ok && ready,
        ),
    );
}

pub fn upgrade(tx: Sender, index: usize, expected: Package) {
    // Once a package transaction begins, never terminate it through the media
    // cancellation mechanism. The UI defers closure until this worker returns.
    let cancel = AtomicBool::new(false);
    if !matches!(package_recovery_required(), Ok(false)) {
        engine::send(&tx, Event::ToolState(empty()));
        engine::send(
            &tx,
            Event::Finished(
                "Package recovery required — no update started.".into(),
                false,
            ),
        );
        return;
    }
    let mut selected = None;
    let mut manager_identity = None;
    let mut old_version = None;
    let success = (|| {
        if index >= SPECS.len() {
            return false;
        }
        let row = probe(index, &cancel);
        let Some(path) = row.path.as_ref().filter(|_| row.usable) else {
            return false;
        };
        let Some(actual) = package_updates::owner(index, path, &cancel) else {
            return false;
        };
        if actual != expected {
            engine::log(&tx, "Package ownership changed; update refused.".into());
            return false;
        }
        engine::send(
            &tx,
            Event::Status(format!(
                "Updating {} with {}…",
                row.name,
                actual.manager.name()
            )),
        );
        let Ok(manager) = trust::snapshot(&actual.executable) else {
            return false;
        };
        if package_updates::check(&actual, &cancel) != Update::Available {
            engine::log(
                &tx,
                "Update is no longer confirmed; no package command executed.".into(),
            );
            return false;
        }
        let Some(args) = package_updates::upgrade_args(&actual) else {
            return false;
        };
        if trust::snapshot(&actual.executable).ok().as_ref() != Some(&manager) {
            engine::log(
                &tx,
                "Package manager identity changed; update refused.".into(),
            );
            return false;
        }
        // Reconfirm the selected installation immediately before launching.
        if package_updates::owner(index, path, &cancel).as_ref() != Some(&actual)
            || trust::snapshot(path)
                .ok()
                .is_none_or(|id| id.resolved != actual.selected)
            || trust::snapshot(&actual.executable).ok().as_ref() != Some(&manager)
        {
            engine::log(
                &tx,
                "Selected installation or manager changed; update refused.".into(),
            );
            return false;
        }
        #[cfg(windows)]
        let probe_base = &actual.selected;
        #[cfg(not(windows))]
        let probe_base = path;
        if index == 1
            && sibling_ffprobe(probe_base).is_none_or(|probe| trust::validate(&probe).is_err())
        {
            engine::log(&tx, "FFprobe missing or unusable; update refused.".into());
            return false;
        }
        let Ok(marker) = transaction_marker() else {
            return false;
        };
        if begin_marker(&marker).is_err() {
            engine::log(
                &tx,
                "Could not record package transaction safely; update refused.".into(),
            );
            return false;
        }
        selected = Some(path.clone());
        manager_identity = Some(manager);
        old_version = Some(row.version.clone());
        let result = engine::run_package_process(&actual.executable, &args, |line| {
            engine::log(&tx, line.to_owned())
        });
        match result {
            Ok(r) if r.success && r.verified => std::fs::remove_file(&marker).is_ok(),
            Ok(_) => false,
            Err(e) => {
                engine::log(&tx, format!("Package manager failed: {e}"));
                false
            }
        }
    })();
    if !matches!(package_recovery_required(), Ok(false)) {
        engine::send(&tx, Event::ToolState(empty()));
        engine::send(&tx,Event::Finished("Package transaction not verified — finish or repair the installer, then restart Linkdrop.".into(),false));
        return;
    }
    engine::send(
        &tx,
        Event::Status("Rechecking installed executables…".into()),
    );
    let rows = scan_rows(&tx, &cancel, selected.as_deref().map(|p| (index, p)));
    let post = selected.as_ref().and_then(|path| {
        if trust::snapshot(&expected.executable).ok().as_ref() != manager_identity.as_ref() {
            return None;
        }
        let package = package_updates::owner(index, path, &cancel)?;
        if !package_updates::same_installation(&expected, &package) {
            return None;
        }
        Some(package)
    });
    let row = rows.get(index);
    let verified = success
        && post.is_some()
        && row.is_some_and(|r| {
            r.usable
                && r.package.as_ref() == post.as_ref()
                && old_version.as_ref() != Some(&r.version)
        });
    let message = if verified {
        "Selected dependency updated and verified"
    } else {
        "Update not verified — review dependency details"
    };
    engine::send(
        &tx,
        Event::Finished(message.into(), verified && tools(&rows).is_some()),
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    fn fixture(path: &Path, output: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, format!("#!/bin/sh\nprintf '%s\\n' '{}'\n", output)).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn external_discovery_tries_later_working_installations() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad");
        let good = dir.path().join("good");
        std::fs::create_dir(&bad).unwrap();
        std::fs::create_dir(&good).unwrap();
        let broken = bad.join("ffmpeg");
        let working = good.join("ffmpeg");
        fixture(&broken, "ffmpeg version 9.1");
        fixture(&working,"ffmpeg version 9.1\n A..... aac\n A..... libmp3lame\n A..... libopus\n A..... flac\n A..... pcm_s16le\n .E mp4\n .E matroska\n .E mp3\n .E ipod\n .E opus\n .E flac\n .E wav");
        fixture(&good.join("ffprobe"), "ffprobe version 9.1");
        let row = probe_candidates(1, vec![broken, working.clone()], &AtomicBool::new(false));
        assert!(row.usable);
        assert_eq!(row.path, Some(working));
        assert_eq!(row.version, "9.1");
    }
    #[cfg(unix)]
    #[test]
    fn ffmpeg_rejects_mismatched_ffprobe() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ffmpeg");
        fixture(&path, "ffmpeg version 9.1");
        fixture(&dir.path().join("ffprobe"), "ffprobe version 8.1");
        assert!(probe_path(1, &path, &AtomicBool::new(false)).is_none());
    }
    #[cfg(unix)]
    #[test]
    fn replaced_dependency_is_detected_without_approval() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deno");
        let cancel = AtomicBool::new(false);
        fixture(&path, "deno 2.3.0");
        assert!(probe_selected(2, &path, &cancel).usable);
        fixture(&path, "deno 2.4.0");
        let row = probe_selected(2, &path, &cancel);
        assert!(row.usable);
        assert_eq!(row.version, "2.4.0");
    }
    #[test]
    fn deno_minimum_version() {
        for v in ["2.3.0", "2.3.1", "3.0.0", "2.4.0+build"] {
            assert!(runtime_supported(v, (2, 3, 0)), "{v}");
        }
        for v in [
            "1.99.0",
            "2.2.99",
            "2.3.0-rc.1",
            "2.3",
            "2.3.0.extra",
            "unknown",
        ] {
            assert!(!runtime_supported(v, (2, 3, 0)), "{v}");
        }
    }
    #[test]
    fn ffmpeg_capability_table_is_exact() {
        let encoders = [
            " A..... aac",
            " A..... libmp3lame",
            " A..... libopus",
            " A..... flac",
            " A..... pcm_s16le",
        ]
        .map(str::to_owned);
        let muxers = [
            " E mp4",
            " E matroska",
            " E mp3",
            " E ipod",
            " E opus",
            " E flac",
            " E wav",
        ]
        .map(str::to_owned);
        assert!(ffmpeg_capabilities(&encoders, &muxers));
        assert!(!ffmpeg_capabilities(&encoders[..4], &muxers));
        assert!(!table_has(
            &[" A..... libmp3lame_other".into()],
            "libmp3lame"
        ));
    }
    #[test]
    fn package_transaction_marker_blocks_second_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("pending");
        assert!(!marker_pending(&marker).unwrap());
        begin_marker(&marker).unwrap();
        assert!(marker_pending(&marker).unwrap());
        assert!(begin_marker(&marker).is_err());
        std::fs::remove_file(&marker).unwrap();
        assert!(!marker_pending(&marker).unwrap());
    }
    #[test]
    fn targeted_probe_does_not_fall_back_when_selected_path_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing");
        let row = probe_selected(0, &path, &AtomicBool::new(false));
        assert_eq!(row.path.as_deref(), Some(path.as_path()));
        assert!(!row.usable);
    }
    #[test]
    fn ffprobe_is_resolved_next_to_ffmpeg() {
        let directory = tempfile::tempdir().unwrap();
        let ffmpeg = directory.path().join(executable("ffmpeg"));
        assert_eq!(
            sibling_ffprobe(&ffmpeg),
            Some(directory.path().join(executable("ffprobe")))
        );
        assert_eq!(sibling_ffprobe(Path::new("")), None);
    }

    #[test]
    fn required_tools_and_optional_runtime() {
        let mut rows = empty();
        for row in &mut rows {
            row.usable = true;
            row.path = Some(PathBuf::from(row.id));
        }
        let resolved = tools(&rows).unwrap();
        assert_eq!(resolved.ytdlp, PathBuf::from("yt-dlp"));
        assert_eq!(resolved.ffmpeg, Some(PathBuf::from("ffmpeg")));
        assert!(matches!(resolved.runtime, Some(JsRuntime::Deno(_))));
        rows[2].usable = false;
        assert!(matches!(
            tools(&rows).unwrap().runtime,
            Some(JsRuntime::Node(_))
        ));
        rows[3].usable = false;
        assert!(tools(&rows).unwrap().runtime.is_none());
        assert!(runtime_supported("22.0.0", (22, 0, 0)));
        assert!(!runtime_supported("20.19.0", (22, 0, 0)));
        assert!(tools(&rows[..2]).is_none());
        rows[1].path = None;
        assert!(tools(&rows).is_none());
    }

    #[test]
    fn install_only_missing_tools_and_one_runtime() {
        let mut rows = empty();
        assert!(missing_install_indices(&rows, Install::Required).is_empty());
        assert!(missing_install_indices(&rows, Install::Deno).is_empty());
        for row in &mut rows {
            row.checked = true;
        }
        assert_eq!(
            missing_install_indices(&rows, Install::Required),
            vec![0, 1]
        );
        assert_eq!(missing_install_indices(&rows, Install::Deno), vec![2]);
        rows[0].path = Some(PathBuf::from("yt-dlp"));
        rows[3].path = Some(PathBuf::from("node"));
        rows[3].usable = true;
        assert_eq!(missing_install_indices(&rows, Install::Required), vec![1]);
        assert!(missing_install_indices(&rows, Install::Deno).is_empty());
    }

    #[test]
    fn diagnostics_only_need_yt_dlp() {
        let mut rows = empty();
        assert!(tools_for(&rows, Purpose::Inspect).is_none());
        rows[0].usable = true;
        rows[0].path = Some("yt-dlp".into());
        for purpose in [Purpose::Inspect, Purpose::TestSignIn] {
            assert!(tools_for(&rows, purpose).unwrap().ffmpeg.is_none());
        }
        assert!(tools(&rows).is_none());
    }
    #[test]
    fn missing_tools_are_not_ready() {
        let rows = empty();
        assert!(tools(&rows).is_none());
    }
}
