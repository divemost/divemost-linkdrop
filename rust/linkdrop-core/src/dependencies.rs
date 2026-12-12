// SPDX-License-Identifier: GPL-3.0-or-later
//! Discover user-installed tools; explicitly approved upgrades use their verified package manager.
use crate::{
    engine::{self, Event, Sender, Tools},
    package_updates::{self, Package, Update},
    trust::{self, Identity},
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
    pub usable: bool,
    pub package: Option<Package>,
    pub update: Update,
    pub approval: Vec<Identity>,
}
const SPECS: [(&str, &str, &str); 3] = [
    ("yt-dlp", "yt-dlp", "--version"),
    ("FFmpeg", "ffmpeg", "-version"),
    ("Deno", "deno", "--version"),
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
    if !p.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return p
            .metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
    }
    #[cfg(not(unix))]
    {
        true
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
            dirs.push(local.join("Programs"));
        }
        if let Some(p) = std::env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(p).join("WinGet/Links"));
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
        .find(|p| is_executable(p) && trust::require(p).is_ok())
}
pub fn pending_manager_approval() -> Option<Identity> {
    let name = if cfg!(windows) { "winget" } else { "brew" };
    if find(name).is_some() {
        return None;
    }
    candidates(name)
        .into_iter()
        .filter(|p| is_executable(p))
        .find_map(|p| trust::snapshot(&p).ok())
}
fn identities(i: usize, path: &Path) -> Option<Vec<Identity>> {
    if !is_executable(path) {
        return None;
    }
    let mut ids = vec![trust::snapshot(path).ok()?];
    if i == 1 {
        let probe = sibling_ffprobe(path)?;
        if !is_executable(&probe) {
            return None;
        }
        ids.push(trust::snapshot(&probe).ok()?);
    }
    Some(ids)
}
// Minimum Deno version required by the current yt-dlp EJS runtime.
fn deno_supported(version: &str) -> bool {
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
    parsed.is_some_and(|v| v >= (2, 3, 0)) && numbers.next().is_none()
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
fn probe_path(
    i: usize,
    path: &Path,
    cancel: &AtomicBool,
    require_approval: bool,
) -> Option<String> {
    if cancel.load(Ordering::Acquire) || !is_executable(path) {
        return None;
    }
    let mut args = vec![SPECS[i].2.to_owned()];
    if i == 0 {
        args.splice(0..0, ["--ignore-config".into(), "--no-plugin-dirs".into()]);
    }
    let run = |p: &Path, args: &[String]| {
        if require_approval && trust::require(p).is_err() {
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
            _ => s.strip_prefix("deno ")?.split_whitespace().next()?,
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
    if i == 2 && !deno_supported(&version) {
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
        status: "Checking…".into(),
        usable: false,
        package: None,
        update: Update::Unknown,
        approval: Vec::new(),
    }
}
pub fn empty() -> Vec<ToolStatus> {
    (0..SPECS.len()).map(blank).collect()
}
fn probe(i: usize, cancel: &AtomicBool) -> ToolStatus {
    let mut t = blank(i);
    let mut broken = None;
    let mut pending = None;
    // Prefer already approved working candidates; never execute unapproved
    // binaries merely to check a version or detect a package manager.
    for p in candidates(t.id) {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let Some(ids) = identities(i, &p) else {
            if broken.is_none() {
                broken = Some(p);
            }
            continue;
        };
        if !ids.iter().all(trust::is_approved) {
            if pending.is_none() {
                pending = Some((p, ids));
            }
            continue;
        }
        if let Some(version) = probe_path(i, &p, cancel, true) {
            t.path = Some(p);
            t.version = version;
            t.usable = true;
            t.status = "Installed — verified".into();
            return t;
        }
        if broken.is_none() {
            broken = Some(p);
        }
    }
    if let Some((path, ids)) = pending {
        t.path = Some(path);
        t.approval = ids;
        t.status = "Executable approval required".into();
        return t;
    }
    t.path = broken;
    t.status = if cancel.load(Ordering::Acquire) {
        "Check cancelled"
    } else if t.path.is_some() {
        "Installed but incompatible or unusable — check requirements"
    } else {
        "Not installed"
    }
    .into();
    t
}
#[cfg(test)]
fn probe_external(
    i: usize,
    paths: Vec<PathBuf>,
    cancel: &AtomicBool,
) -> (Option<(PathBuf, String)>, Option<PathBuf>) {
    let mut broken = None;
    for p in paths {
        if let Some(version) = probe_path(i, &p, cancel, false) {
            return (Some((p, version)), broken);
        }
        if broken.is_none() {
            broken = Some(p);
        }
    }
    (None, broken)
}
pub fn tools(rows: &[ToolStatus]) -> Option<Tools> {
    let [ytdlp, ffmpeg, deno] = rows else {
        return None;
    };
    if !rows.iter().all(|tool| tool.usable) {
        return None;
    }
    Some(Tools {
        ytdlp: ytdlp.path.clone()?,
        ffmpeg: ffmpeg.path.clone()?,
        deno: deno.path.clone()?,
    })
}
// A post-update check must inspect the original discovery path, not silently
// fall back to another approved executable on PATH.
fn probe_selected(i: usize, path: &Path, cancel: &AtomicBool) -> ToolStatus {
    let mut t = blank(i);
    t.path = Some(path.to_owned());
    let Some(ids) = identities(i, path) else {
        t.status = "Selected installation missing or unusable after update".into();
        return t;
    };
    if !ids.iter().all(trust::is_approved) {
        t.approval = ids;
        t.status = "Updated executable approval required".into();
        return t;
    }
    if let Some(version) = probe_path(i, path, cancel, true) {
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
        rows[i] = match selected {
            Some((index, path)) if i == index => probe_selected(i, path, cancel),
            _ => probe(i, cancel),
        };
        if let Some(path) = &rows[i].path {
            engine::log(tx, format!("{}: {}", rows[i].name, path.display()));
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
fn transaction_marker() -> std::io::Result<PathBuf> {
    let d = directories::ProjectDirs::from("net", "Divemost", "Linkdrop Rust")
        .ok_or_else(|| std::io::Error::other("Application data unavailable"))?
        .data_local_dir()
        .join("package-transaction");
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
    marker_pending(&transaction_marker()?)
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
    if !cancel.load(Ordering::Acquire) {
        engine::send(&tx, Event::ManagerApproval(pending_manager_approval()));
    }
    let cancelled = cancel.load(Ordering::Acquire);
    let ok = tools(&rows).is_some() && !cancelled;
    engine::send(
        &tx,
        Event::Finished(
            if cancelled {
                "Dependency check cancelled".into()
            } else if ok {
                "Required executables verified".into()
            } else {
                "Required dependencies need attention".into()
            },
            ok,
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
        let Ok(manager) = trust::require(&actual.executable) else {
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
        if trust::require(&actual.executable).ok().as_ref() != Some(&manager) {
            engine::log(
                &tx,
                "Package manager identity changed; update refused.".into(),
            );
            return false;
        }
        // Reconfirm the selected installation immediately before launching.
        if package_updates::owner(index, path, &cancel).as_ref() != Some(&actual)
            || trust::require(path)
                .ok()
                .is_none_or(|id| id.resolved != actual.selected)
            || trust::require(&actual.executable).ok().as_ref() != Some(&manager)
        {
            engine::log(
                &tx,
                "Selected installation or manager changed; update refused.".into(),
            );
            return false;
        }
        if index == 1
            && identities(index, path).is_none_or(|ids| !ids.iter().all(trust::is_approved))
        {
            engine::log(
                &tx,
                "FFmpeg or FFprobe approval changed; update refused.".into(),
            );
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
    engine::send(&tx, Event::ManagerApproval(pending_manager_approval()));
    let post = selected.as_ref().and_then(|path| {
        if trust::require(&expected.executable).ok().as_ref() != manager_identity.as_ref() {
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
    let awaiting_approval =
        success && post.is_some() && row.is_some_and(|r| !r.approval.is_empty());
    let message = if verified {
        "Selected dependency updated and verified"
    } else if awaiting_approval {
        "Package command completed — approve the updated executable before verification"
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
        let (found, first_bad) = probe_external(
            1,
            vec![broken.clone(), working.clone()],
            &AtomicBool::new(false),
        );
        assert_eq!(found, Some((working, "9.1".into())));
        assert_eq!(first_bad, Some(broken));
    }
    #[cfg(unix)]
    #[test]
    fn ffmpeg_rejects_mismatched_ffprobe() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ffmpeg");
        fixture(&path, "ffmpeg version 9.1");
        fixture(&dir.path().join("ffprobe"), "ffprobe version 8.1");
        assert!(probe_path(1, &path, &AtomicBool::new(false), false).is_none());
    }
    #[test]
    fn deno_minimum_version() {
        for v in ["2.3.0", "2.3.1", "3.0.0", "2.4.0+build"] {
            assert!(deno_supported(v), "{v}");
        }
        for v in [
            "1.99.0",
            "2.2.99",
            "2.3.0-rc.1",
            "2.3",
            "2.3.0.extra",
            "unknown",
        ] {
            assert!(!deno_supported(v), "{v}");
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
        assert!(row.approval.is_empty());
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
    fn ready_tools_require_all_three_paths() {
        let mut rows = empty();
        for row in &mut rows {
            row.usable = true;
            row.path = Some(PathBuf::from(row.id));
        }
        let resolved = tools(&rows).unwrap();
        assert_eq!(resolved.ytdlp, PathBuf::from("yt-dlp"));
        assert_eq!(resolved.ffmpeg, PathBuf::from("ffmpeg"));
        assert_eq!(resolved.deno, PathBuf::from("deno"));
        assert!(tools(&rows[..2]).is_none());
        rows[1].path = None;
        assert!(tools(&rows).is_none());
    }

    #[test]
    fn missing_tools_are_not_ready() {
        let rows = empty();
        assert!(tools(&rows).is_none());
    }
}
