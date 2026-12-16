// SPDX-License-Identifier: GPL-3.0-or-later
//! Discover Firefox and LibreWolf profiles without reading their cookies.
use std::{
    collections::HashSet,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub browser: &'static str,
    pub path: PathBuf,
    name: Option<String>,
}
impl std::fmt::Display for Profile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Profile");
        let fallback = name
            .split_once('.')
            .filter(|(prefix, _)| {
                prefix.len() == 8 && prefix.bytes().all(|b| b.is_ascii_alphanumeric())
            })
            .map_or(name, |(_, suffix)| suffix);
        let readable = self.name.as_deref().unwrap_or(fallback);
        let short: String = readable.chars().take(17).collect();
        let ellipsis = if readable.chars().count() > 17 {
            "…"
        } else {
            ""
        };
        write!(f, "{} — {}{}", self.browser, short, ellipsis)
    }
}

fn add_profile(
    browser: &'static str,
    path: &Path,
    name: Option<&str>,
    preferred: bool,
    seen: &mut HashSet<PathBuf>,
    result: &mut Vec<Profile>,
) {
    if !path.join("cookies.sqlite").is_file() {
        return;
    }
    let Ok(canonical) = fs::canonicalize(path) else {
        return;
    };
    if seen.insert(canonical) {
        let profile = Profile {
            browser,
            path: path.to_owned(),
            name: name.map(str::to_owned),
        };
        if preferred {
            result.insert(0, profile);
        } else {
            result.push(profile);
        }
    }
}

fn discover_root(
    browser: &'static str,
    root: &Path,
    seen: &mut HashSet<PathBuf>,
    result: &mut Vec<Profile>,
) {
    // Match WinForms: profiles.ini may point outside the browser's default root.
    if let Ok(file) = File::open(root.join("profiles.ini")) {
        let mut ini = String::new();
        if file.take(1024 * 1024 + 1).read_to_string(&mut ini).is_ok() && ini.len() <= 1024 * 1024 {
            for section in ini.split('[').skip(1) {
                let Some((header, contents)) = section.split_once(']') else {
                    continue;
                };
                if !header.to_ascii_lowercase().starts_with("profile") {
                    continue;
                }
                let mut path = None;
                let mut name = None;
                let mut relative = true;
                let mut preferred = false;
                for line in contents.lines().map(str::trim) {
                    if let Some(value) = line.strip_prefix("Path=") {
                        path = Some(value);
                    } else if let Some(value) = line.strip_prefix("Name=") {
                        let value = value.trim();
                        if !value.is_empty() && !value.chars().any(char::is_control) {
                            name = Some(value);
                        }
                    } else if line == "IsRelative=0" {
                        relative = false;
                    } else if line == "Default=1" {
                        preferred = true;
                    }
                }
                if let Some(path) = path {
                    let path = if relative {
                        root.join(path)
                    } else {
                        PathBuf::from(path)
                    };
                    if path.is_absolute() {
                        add_profile(browser, &path, name, preferred, seen, result);
                    }
                }
            }
        }
    }
    for folder in [root.to_owned(), root.join("Profiles")] {
        add_profile(browser, &folder, None, false, seen, result);
        if let Ok(entries) = fs::read_dir(folder) {
            for entry in entries.take(256).flatten() {
                add_profile(browser, &entry.path(), None, false, seen, result);
            }
        }
    }
}

pub fn discover() -> Vec<Profile> {
    let Some(base) = directories::BaseDirs::new() else {
        return Vec::new();
    };
    let home = base.home_dir();
    let mut roots = Vec::new();
    if cfg!(windows) {
        roots.extend([
            ("Firefox", base.config_dir().join("Mozilla/Firefox")),
            ("LibreWolf", base.config_dir().join("librewolf")),
        ]);
    } else if cfg!(target_os = "macos") {
        roots.extend([
            ("Firefox", home.join("Library/Application Support/Firefox")),
            (
                "LibreWolf",
                home.join("Library/Application Support/LibreWolf"),
            ),
            (
                "LibreWolf",
                home.join("Library/Application Support/librewolf"),
            ),
        ]);
    } else {
        roots.extend([
            ("Firefox", home.join(".mozilla/firefox")),
            ("Firefox", base.config_dir().join("mozilla/firefox")),
            (
                "Firefox",
                home.join(".var/app/org.mozilla.firefox/.mozilla/firefox"),
            ),
            ("Firefox", home.join("snap/firefox/common/.mozilla/firefox")),
            ("LibreWolf", home.join(".librewolf")),
            ("LibreWolf", base.config_dir().join("librewolf")),
            (
                "LibreWolf",
                home.join(".var/app/io.gitlab.librewolf-community/.librewolf"),
            ),
        ]);
    }
    let mut seen = HashSet::new();
    let mut profiles = Vec::new();
    for (browser, root) in roots {
        discover_root(browser, &root, &mut seen, &mut profiles);
    }
    profiles
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_label_omits_random_directory_prefix() {
        let profile = Profile {
            browser: "LibreWolf",
            name: None,
            path: "2ngvai7w.default-default".into(),
        };
        assert_eq!(profile.to_string(), "LibreWolf — default-default");
    }
    #[test]
    fn default_and_external_profiles_are_detected_without_reading_cookies() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("browser");
        let external = dir.path().join("custom");
        fs::create_dir_all(root.join("Profiles/local")).unwrap();
        fs::create_dir_all(&external).unwrap();
        fs::write(
            root.join("Profiles/local/cookies.sqlite"),
            b"not a database",
        )
        .unwrap();
        fs::write(external.join("cookies.sqlite"), b"not a database").unwrap();
        fs::write(
            root.join("profiles.ini"),
            format!(
                "[Profile0]\nIsRelative=1\nPath=Profiles/local\n[Profile1]\nName=Work and school\nIsRelative=0\nPath={}\nDefault=1\n",
                external.display()
            ),
        )
        .unwrap();
        let mut profiles = Vec::new();
        discover_root("Firefox", &root, &mut HashSet::new(), &mut profiles);
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].to_string(), "Firefox — Work and school");
        assert_eq!(
            fs::canonicalize(&profiles[0].path).unwrap(),
            fs::canonicalize(external).unwrap()
        );
    }
}
