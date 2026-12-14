// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional updates of existing packages. No installation, elevation, shell or
//! binary downloads. Uncertain package ownership always means manual updates.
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
}
impl Manager {
    pub fn name(self) -> &'static str {
        match self {
            Self::WinGet => "WinGet",
            Self::Homebrew => "Homebrew",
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
#[cfg(unix)]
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
fn within(path: &Path, root: &Path) -> bool {
    match (std::fs::canonicalize(path), std::fs::canonicalize(root)) {
        (Ok(p), Ok(r)) => p.starts_with(r),
        _ => false,
    }
}
#[cfg(unix)]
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
    let id = ["yt-dlp.yt-dlp", "Gyan.FFmpeg", "DenoLand.Deno", "OpenJS.NodeJS.LTS"][i];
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
    #[cfg(unix)]
    {
        brew_owner(i, path, cancel)
    }
    #[cfg(not(any(windows, unix)))]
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
            "--disable-interactivity",
        ],
        Manager::Homebrew => vec!["upgrade", "--formula", p.id],
    };
    Some(args.into_iter().map(str::to_owned).collect())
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
