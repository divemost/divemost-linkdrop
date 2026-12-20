// SPDX-License-Identifier: GPL-3.0-or-later
//! Native package-manager detection, update checks, and missing-tool installs.
use crate::{
    dependencies,
    engine::{self, RunResult},
};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    WinGet,
    Homebrew,
    Apt,
    Dnf,
    Pacman,
}
impl Manager {
    pub fn name(self) -> &'static str {
        match self {
            Self::WinGet => "WinGet",
            Self::Homebrew => "Homebrew",
            Self::Apt => "APT",
            Self::Dnf => "DNF",
            Self::Pacman => "Pacman",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub manager: Manager,
    pub executable: PathBuf,
    pub id: &'static str,
    pub scope: Option<&'static str>,
    pub selected: PathBuf,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    Available,
    NoneReported,
    Unknown,
}

// The caller must independently verify manager executable identity and
// re-establish ownership of the original discovery path after the transaction.
// A Homebrew upgrade can legitimately move the resolved path to a new keg.
pub(crate) fn same_installation(before: &Package, after: &Package) -> bool {
    before.manager == after.manager
        && before.executable == after.executable
        && before.id == after.id
        && before.scope == after.scope
}
#[cfg(target_os = "macos")]
fn same_file_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn run(path: &Path, args: &[&str], cancel: &AtomicBool) -> Option<RunResult> {
    if cancel.load(Ordering::Acquire) || crate::trust::validate(path).is_err() {
        return None;
    }
    engine::run_process(
        path,
        &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        cancel,
        Some(Duration::from_secs(25)),
        |_| {},
    )
    .ok()
}
#[cfg(any(windows, target_os = "macos"))]
fn within(path: &Path, root: &Path) -> bool {
    match (std::fs::canonicalize(path), std::fs::canonicalize(root)) {
        (Ok(p), Ok(r)) => p.starts_with(r),
        _ => false,
    }
}
#[cfg(target_os = "macos")]
fn brew_owner(i: usize, path: &Path, cancel: &AtomicBool) -> Option<Package> {
    let id = ["yt-dlp", "ffmpeg", "deno", "node"][i];
    for brew in dependencies::candidates("brew") {
        // Resolve the formula cellar using the *same* brew installation that
        // will execute the upgrade, including nonstandard prefixes.
        let Some(r) = run(&brew, &["--cellar", id], cancel).filter(|r| r.success) else {
            continue;
        };
        let Some(root) = r
            .captured
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_absolute() && p.is_dir())
        else {
            continue;
        };
        if !within(path, &root) {
            continue;
        }
        if i == 1
            && !path
                .parent()
                .is_some_and(|p| within(&p.join("ffprobe"), &root))
        {
            continue;
        }
        let Some(list) = run(&brew, &["list", "--versions", id], cancel).filter(|r| r.success)
        else {
            continue;
        };
        if !list.captured.iter().any(|s| {
            s.split_whitespace().next() == Some(id) && s.split_whitespace().nth(1).is_some()
        }) {
            continue;
        }
        let prefix = run(&brew, &["--prefix", "--installed", id], cancel).filter(|r| r.success);
        let Some(active) = prefix.and_then(|r| {
            r.captured
                .into_iter()
                .map(PathBuf::from)
                .find(|p| p.is_absolute() && p.is_dir())
        }) else {
            continue;
        };
        if !within(path, &active) || !same_file_path(path, &active.join("bin").join(id)) {
            continue;
        }
        if i == 1
            && !path.parent().is_some_and(|p| {
                let probe = p.join("ffprobe");
                within(&probe, &active) && same_file_path(&probe, &active.join("bin/ffprobe"))
            })
        {
            continue;
        }
        return Some(Package {
            manager: Manager::Homebrew,
            executable: brew,
            id,
            scope: None,
            selected: std::fs::canonicalize(path).ok()?,
        });
    }
    None
}
#[cfg(windows)]
fn winget_owner(i: usize, path: &Path, cancel: &AtomicBool) -> Option<Package> {
    let id = [
        "yt-dlp.yt-dlp",
        "Gyan.FFmpeg",
        "DenoLand.Deno",
        "OpenJS.NodeJS.LTS",
    ][i];
    let actual = std::fs::canonicalize(path).ok()?;
    let mut roots = Vec::new();
    if let Some(p) = std::env::var_os("LOCALAPPDATA") {
        roots.push(("user", PathBuf::from(p).join("Microsoft/WinGet/Packages")));
    }
    if let Some(p) = std::env::var_os("ProgramFiles") {
        roots.push(("machine", PathBuf::from(p).join("WinGet/Packages")));
    }
    // Require a path inside the expected WinGet portable package directory.
    // A package-list match by name alone does not establish executable ownership.
    let expected = format!("{id}_Microsoft.Winget.Source_8wekyb3d8bbwe");
    let scope = roots.iter().find_map(|(scope, r)| {
        std::fs::canonicalize(r)
            .ok()
            .and_then(|root| {
                let relative = actual.strip_prefix(&root).ok()?;
                let first = relative.components().next()?.as_os_str().to_str()?;
                if !first.eq_ignore_ascii_case(&expected) {
                    return Some(false);
                }
                if i == 1 {
                    let probe = path.parent()?.join("ffprobe.exe");
                    return Some(within(&probe, &root.join(first)));
                }
                Some(true)
            })
            .filter(|owned| *owned)
            .map(|_| *scope)
    })?;
    let winget = dependencies::find("winget")?;
    let r = run(
        &winget,
        &[
            "list",
            "--id",
            id,
            "--exact",
            "--source",
            "winget",
            "--scope",
            scope,
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
        cancel,
    )?;
    if !r.success || !winget_installed(&r.captured, id) {
        return None;
    }
    Some(Package {
        manager: Manager::WinGet,
        executable: winget,
        id,
        scope: Some(scope),
        selected: actual,
    })
}
pub fn owner(i: usize, path: &Path, cancel: &AtomicBool) -> Option<Package> {
    #[cfg(windows)]
    {
        winget_owner(i, path, cancel)
    }
    #[cfg(target_os = "macos")]
    {
        brew_owner(i, path, cancel)
    }
    #[cfg(target_os = "linux")]
    {
        linux_owner(i, path, cancel)
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (i, path, cancel);
        None
    }
}
fn winget_installed(lines: &[String], id: &str) -> bool {
    // Match a package table row, not a warning mentioning the package ID.
    lines.iter().any(|s| {
        let words: Vec<&str> = s.split_whitespace().collect();
        words
            .iter()
            .position(|v| v.eq_ignore_ascii_case(id))
            .is_some_and(|i| {
                i > 0
                    && (words.len() == i + 3 || words.len() == i + 4)
                    && words
                        .last()
                        .is_some_and(|v| v.eq_ignore_ascii_case("winget"))
                    && !words[i + 1].eq_ignore_ascii_case("unknown")
                    && words[i + 1].bytes().any(|b| b.is_ascii_digit())
            })
    })
}
fn winget_available(lines: &[String], id: &str) -> bool {
    lines.iter().any(|s| {
        let words: Vec<&str> = s.split_whitespace().collect();
        words
            .iter()
            .position(|v| v.eq_ignore_ascii_case(id))
            .is_some_and(|i| {
                words.len() == i + 4
                    && words[i + 3].eq_ignore_ascii_case("winget")
                    && !words[i + 1].eq_ignore_ascii_case("unknown")
                    && !words[i + 2].eq_ignore_ascii_case("unknown")
                    && words[i + 1] != words[i + 2]
            })
    })
}
#[cfg(target_os = "linux")]
fn linux_owner(i: usize, path: &Path, cancel: &AtomicBool) -> Option<Package> {
    let actual = std::fs::canonicalize(path).ok()?;
    // Only the active system executable is eligible; do not update a second
    // package when the chosen tool comes from pipx, a shim, or a custom path.
    let actual_str = actual.to_str()?;
    let candidates: &[(Manager, &str, &str, &[&str])] = &[
        (
            Manager::Apt,
            "apt-cache",
            "dpkg-query",
            &["yt-dlp", "ffmpeg", "deno", "nodejs"],
        ),
        (
            Manager::Dnf,
            "dnf",
            "rpm",
            &["yt-dlp", "ffmpeg", "deno", "nodejs"],
        ),
        (
            Manager::Pacman,
            "pacman",
            "pacman",
            &["yt-dlp", "ffmpeg", "deno", "nodejs"],
        ),
    ];
    for &(manager, command, query, ids) in candidates {
        let Some(executable) = dependencies::find(command) else {
            continue;
        };
        let Some(query) = dependencies::find(query) else {
            continue;
        };
        let args = match manager {
            Manager::Apt => vec!["-S", actual_str],
            Manager::Dnf => vec!["-qf", "--qf", "%{NAME}\\n", actual_str],
            Manager::Pacman => vec!["-Qqo", actual_str],
            _ => continue,
        };
        let Some(result) = run(&query, &args, cancel).filter(|r| r.success) else {
            continue;
        };
        let id = ids[i];
        let owned = result.captured.iter().any(|line| match manager {
            Manager::Apt => line
                .split_once(": ")
                .is_some_and(|(package, _)| package.split(':').next() == Some(id)),
            _ => line.trim() == id,
        });
        // Fedora's default repository provides ffmpeg-free, not necessarily
        // all the encoders required by LinkDrop.
        let id = if !owned
            && manager == Manager::Dnf
            && i == 1
            && result
                .captured
                .iter()
                .any(|line| line.trim() == "ffmpeg-free")
        {
            "ffmpeg-free"
        } else if owned {
            id
        } else {
            continue;
        };
        return Some(Package {
            manager,
            executable,
            id,
            scope: None,
            selected: actual,
        });
    }
    None
}

fn apt_versions(lines: &[String]) -> Option<(&str, &str)> {
    let installed = lines
        .iter()
        .find_map(|s| s.trim().strip_prefix("Installed: "))?;
    let candidate = lines
        .iter()
        .find_map(|s| s.trim().strip_prefix("Candidate: "))?;
    if installed == "(none)" || candidate == "(none)" {
        return None;
    }
    Some((installed, candidate))
}

fn native_check(p: &Package, cancel: &AtomicBool) -> Update {
    match p.manager {
        Manager::Apt => {
            let Some(result) = run(&p.executable, &["policy", p.id], cancel).filter(|r| r.success)
            else {
                return Update::Unknown;
            };
            let Some((installed, candidate)) = apt_versions(&result.captured) else {
                return Update::Unknown;
            };
            if installed == candidate {
                return Update::NoneReported;
            }
            let Some(dpkg) = dependencies::find("dpkg") else {
                return Update::Unknown;
            };
            match run(
                &dpkg,
                &["--compare-versions", candidate, "gt", installed],
                cancel,
            ) {
                Some(r) if r.success => Update::Available,
                Some(r) if r.verified && r.exit_code == Some(1) => Update::NoneReported,
                _ => Update::Unknown,
            }
        }
        Manager::Dnf => {
            // Use existing metadata; do not refresh all repositories on startup.
            match run(
                &p.executable,
                &["-q", "--cacheonly", "check-update", p.id],
                cancel,
            ) {
                Some(r) if r.verified && r.exit_code == Some(100) => Update::Available,
                Some(r) if r.success => Update::NoneReported,
                _ => Update::Unknown,
            }
        }
        Manager::Pacman => {
            // Read only: no refresh or partial upgrade.
            match run(&p.executable, &["-Qu", p.id], cancel) {
                Some(r)
                    if r.success
                        && r.captured
                            .iter()
                            .any(|s| s.split_whitespace().next() == Some(p.id)) =>
                {
                    Update::Available
                }
                Some(r) if r.verified && r.exit_code == Some(1) && r.captured.is_empty() => {
                    Update::NoneReported
                }
                _ => Update::Unknown,
            }
        }
        _ => Update::Unknown,
    }
}

pub fn check(p: &Package, cancel: &AtomicBool) -> Update {
    let args = match p.manager {
        Manager::WinGet => {
            let Some(scope) = p.scope else {
                return Update::Unknown;
            };
            vec![
                "list",
                "--id",
                p.id,
                "--exact",
                "--source",
                "winget",
                "--scope",
                scope,
                "--accept-source-agreements",
                "--disable-interactivity",
            ]
        }
        Manager::Homebrew => vec!["outdated", "--quiet", "--formula", p.id],
        _ => return native_check(p, cancel),
    };
    let Some(r) = run(&p.executable, &args, cancel).filter(|r| r.success) else {
        return Update::Unknown;
    };
    match p.manager {
        Manager::WinGet => {
            if winget_available(&r.captured, p.id) {
                Update::Available
            } else if winget_installed(&r.captured, p.id) {
                Update::NoneReported
            } else {
                Update::Unknown
            }
        }
        Manager::Homebrew => {
            if r.captured.iter().any(|s| s.trim() == p.id) {
                Update::Available
            } else if r.captured.iter().all(|s| s.trim().is_empty()) {
                Update::NoneReported
            } else {
                Update::Unknown
            }
        }
        _ => Update::Unknown,
    }
}
pub fn upgrade_args(p: &Package) -> Option<Vec<String>> {
    let args = match p.manager {
        Manager::WinGet => vec![
            "upgrade",
            "--id",
            p.id,
            "--exact",
            "--source",
            "winget",
            "--scope",
            p.scope?,
            "--accept-source-agreements",
            "--accept-package-agreements",
            "--silent",
            "--disable-interactivity",
        ],
        Manager::Homebrew => vec!["upgrade", "--formula", p.id],
        // Native Linux upgrades remain in the system package manager.
        _ => return None,
    };
    Some(args.into_iter().map(str::to_owned).collect())
}
/// Only Windows and macOS perform in-app installs. Linux uses native package
/// tools with the user's usual authorization/maintenance workflow.
pub fn install_manager() -> Option<(Manager, PathBuf)> {
    if cfg!(windows) {
        dependencies::find("winget").map(|path| (Manager::WinGet, path))
    } else if cfg!(target_os = "macos") {
        dependencies::find("brew").map(|path| (Manager::Homebrew, path))
    } else {
        None
    }
}

pub fn install_args(manager: Manager, index: usize) -> Option<Vec<String>> {
    let args = match manager {
        Manager::WinGet => vec![
            "install",
            "--id",
            *[
                "yt-dlp.yt-dlp",
                "Gyan.FFmpeg",
                "DenoLand.Deno",
                "OpenJS.NodeJS.LTS",
            ]
            .get(index)?,
            "--exact",
            "--source",
            "winget",
            "--scope",
            "user",
            "--accept-source-agreements",
            "--accept-package-agreements",
            "--silent",
            "--disable-interactivity",
        ],
        Manager::Homebrew => vec!["install", *["yt-dlp", "ffmpeg", "deno", "node"].get(index)?],
        _ => return None,
    };
    Some(args.into_iter().map(str::to_owned).collect())
}

pub fn already_registered(
    manager: Manager,
    path: &Path,
    index: usize,
    cancel: &AtomicBool,
) -> Option<bool> {
    match manager {
        Manager::WinGet => {
            let id = *[
                "yt-dlp.yt-dlp",
                "Gyan.FFmpeg",
                "DenoLand.Deno",
                "OpenJS.NodeJS.LTS",
            ]
            .get(index)?;
            let r = run(
                path,
                &[
                    "list",
                    "--id",
                    id,
                    "--exact",
                    "--source",
                    "winget",
                    "--accept-source-agreements",
                    "--disable-interactivity",
                ],
                cancel,
            )?;
            if r.success && winget_installed(&r.captured, id) {
                Some(true)
            } else if r.verified && r.exit_code.map(|v| v as u32) == Some(0x8a150014) {
                Some(false)
            } else {
                None
            }
        }
        Manager::Homebrew => {
            let id = *["yt-dlp", "ffmpeg", "deno", "node"].get(index)?;
            let r = run(path, &["list", "--formula"], cancel)?;
            r.success.then(|| r.captured.iter().any(|s| s.trim() == id))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installation_identity_allows_new_keg_but_not_other_manager_or_scope() {
        let before = Package {
            manager: Manager::Homebrew,
            executable: "/opt/homebrew/bin/brew".into(),
            id: "yt-dlp",
            scope: None,
            selected: "/opt/homebrew/Cellar/yt-dlp/1/bin/yt-dlp".into(),
        };
        let mut after = before.clone();
        after.selected = "/opt/homebrew/Cellar/yt-dlp/2/bin/yt-dlp".into();
        assert!(same_installation(&before, &after));
        after.executable = "/usr/local/bin/brew".into();
        assert!(!same_installation(&before, &after));
        let before = Package {
            manager: Manager::WinGet,
            executable: "winget.exe".into(),
            id: "yt-dlp.yt-dlp",
            scope: Some("user"),
            selected: "C:/tools/yt-dlp.exe".into(),
        };
        let mut after = before.clone();
        after.scope = Some("machine");
        assert!(!same_installation(&before, &after));
    }
    #[test]
    fn missing_install_uses_exact_package() {
        let args = install_args(Manager::WinGet, 2).unwrap();
        assert_eq!(&args[..3], ["install", "--id", "DenoLand.Deno"]);
        assert!(args.contains(&"--exact".into()));
        assert!(args.contains(&"--silent".into()));
        assert!(install_args(Manager::Apt, 0).is_none());
        assert!(install_args(Manager::Homebrew, 9).is_none());
    }
    #[test]
    fn apt_policy_requires_installed_and_candidate() {
        let lines = [" Installed: 1.0", " Candidate: 2.0"].map(str::to_owned);
        assert_eq!(apt_versions(&lines), Some(("1.0", "2.0")));
        let lines = [" Installed: (none)", " Candidate: 2.0"].map(str::to_owned);
        assert!(apt_versions(&lines).is_none());
    }
    #[test]
    fn winget_ownership_requires_package_row() {
        let id = "yt-dlp.yt-dlp";
        let lines = |s: &str| vec![s.to_owned()];
        assert!(winget_installed(
            &lines("yt-dlp yt-dlp.yt-dlp 1.0 winget"),
            id
        ));
        assert!(winget_installed(
            &lines("yt-dlp yt-dlp.yt-dlp 1.0 2.0 winget"),
            id
        ));
        assert!(!winget_installed(
            &lines("Warning: package yt-dlp.yt-dlp not found"),
            id
        ));
        assert!(!winget_installed(
            &lines("yt-dlp yt-dlp.yt-dlp Unknown winget"),
            id
        ));
    }
    #[test]
    fn exact_package_upgrade_only() {
        let p = Package {
            manager: Manager::Homebrew,
            executable: "/opt/homebrew/bin/brew".into(),
            id: "yt-dlp",
            scope: None,
            selected: "/opt/homebrew/bin/yt-dlp".into(),
        };
        assert_eq!(
            upgrade_args(&p).unwrap(),
            vec!["upgrade", "--formula", "yt-dlp"]
        );
        let p = Package {
            manager: Manager::WinGet,
            executable: "winget.exe".into(),
            id: "yt-dlp.yt-dlp",
            scope: Some("user"),
            selected: "C:/tools/yt-dlp.exe".into(),
        };
        assert_eq!(
            upgrade_args(&p).unwrap(),
            vec![
                "upgrade",
                "--id",
                "yt-dlp.yt-dlp",
                "--exact",
                "--source",
                "winget",
                "--scope",
                "user",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--silent",
                "--disable-interactivity"
            ]
        );
    }
    #[test]
    fn winget_requires_exact_id_and_two_distinct_versions() {
        let lines = |s: &str| vec![s.to_owned()];
        assert!(winget_available(
            &lines("yt-dlp yt-dlp.yt-dlp 1.0 2.0 winget"),
            "yt-dlp.yt-dlp"
        ));
        assert!(!winget_available(
            &lines("yt-dlp yt-dlp.yt-dlp 1.0 winget"),
            "yt-dlp.yt-dlp"
        ));
        assert!(!winget_available(
            &lines("yt-dlp yt-dlp.yt-dlp-other 1.0 2.0 winget"),
            "yt-dlp.yt-dlp"
        ));
        assert!(!winget_available(
            &lines("yt-dlp yt-dlp.yt-dlp Unknown 2.0 winget"),
            "yt-dlp.yt-dlp"
        ));
    }
}
