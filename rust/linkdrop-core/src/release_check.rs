// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional check for a newer Linkdrop release on GitHub.
//!
//! Uses the operating system's own curl (built into Windows 10 and 11 and
//! macOS) so the app needs no HTTP or TLS library. It makes one anonymous
//! HTTPS request for the public release list and sends no links, settings or
//! identifiers. The release page link is built from the version tag, never
//! taken from the response.
use std::{cmp::Ordering, path::PathBuf, sync::atomic::AtomicBool, time::Duration};

const API: &str = "https://api.github.com/repos/divemost/divemost-linkdrop/releases?per_page=30";
const MAX_RESPONSE: u64 = 2_000_000;
const RELEASE_PAGE: &str = "https://github.com/divemost/divemost-linkdrop/releases/tag/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Version {
    core: [u64; 3],
    pre: Vec<String>,
}

impl Version {
    fn parse(tag: &str) -> Option<Self> {
        let s = tag.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        let (core, pre) = match s.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (s, None),
        };
        let mut parts = core.split('.');
        let mut numbers = [0u64; 3];
        for n in &mut numbers {
            *n = parts.next()?.parse().ok()?;
        }
        if parts.next().is_some() {
            return None;
        }
        let pre: Vec<String> = match pre {
            None => Vec::new(),
            Some(p) => p.split('.').map(str::to_owned).collect(),
        };
        if pre
            .iter()
            .any(|id| id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            return None;
        }
        Some(Self { core: numbers, pre })
    }
}

impl Ord for Version {
    /// Semantic versioning precedence: 0.25.0-beta.1 < 0.25.0-beta.2 < 0.25.0.
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => return Ordering::Equal,
                (true, false) => return Ordering::Greater,
                (false, true) => return Ordering::Less,
                _ => {}
            }
            for (a, b) in self.pre.iter().zip(&other.pre) {
                let order = match (a.parse::<u64>(), b.parse::<u64>()) {
                    (Ok(a), Ok(b)) => a.cmp(&b),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => a.cmp(b),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
            self.pre.len().cmp(&other.pre.len())
        })
    }
}
impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The newest published release above `current`, from the GitHub API response.
/// A beta is offered newer betas and full releases; a full release is offered
/// full releases only. Drafts and unrecognised tags are ignored.
fn newest(current: &str, json: &str) -> Result<Option<Release>, String> {
    let current = Version::parse(current).ok_or("Unrecognised current version")?;
    let releases: Vec<serde_json::Value> =
        serde_json::from_str(json).map_err(|_| "Unexpected response from GitHub")?;
    let mut best: Option<(Version, &str)> = None;
    for release in &releases {
        if release["draft"].as_bool() != Some(false) {
            continue;
        }
        let Some(tag) = release["tag_name"].as_str() else {
            continue;
        };
        let Some(version) = Version::parse(tag) else {
            continue;
        };
        let prerelease = release["prerelease"].as_bool().unwrap_or(true) || !version.pre.is_empty();
        if prerelease && current.pre.is_empty() {
            continue;
        }
        if version > current && best.as_ref().is_none_or(|(b, _)| version > *b) {
            best = Some((version, tag));
        }
    }
    Ok(best.map(|(_, tag)| {
        let tag = tag.trim();
        Release {
            version: tag.strip_prefix('v').unwrap_or(tag).to_owned(),
            url: format!("{RELEASE_PAGE}{tag}"),
        }
    }))
}

fn curl() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        Some(root.join("System32").join("curl.exe"))
    }
    #[cfg(not(windows))]
    {
        ["/usr/bin/curl", "/bin/curl"]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
    }
}

/// Ask GitHub for the release list. Blocks for up to about 20 seconds, so call
/// it from a worker thread. `Ok(None)` means this is the newest version.
pub fn check(current: &str) -> Result<Option<Release>, String> {
    let curl = curl().ok_or("curl is not available on this system")?;
    crate::trust::validate(&curl).map_err(|_| "curl is not available on this system")?;
    // GitHub returns the list as one long line, and the process runner drops
    // lines over 16 KB by design, so curl writes to a private temporary file.
    let dir = tempfile::tempdir().map_err(|_| "Could not create a temporary file")?;
    let output = dir.path().join("releases.json");
    let mut args: Vec<String> = [
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-time",
        "15",
        "--max-filesize",
        "2000000",
        "-H",
        "Accept: application/vnd.github+json",
        "-A",
        "Linkdrop",
        API,
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    args.extend(["--output".into(), output.to_string_lossy().into_owned()]);
    let result = crate::engine::run_process(
        &curl,
        &args,
        &AtomicBool::new(false),
        Some(Duration::from_secs(20)),
        |_| {},
    )
    .map_err(|_| "Could not start curl")?;
    if !result.success {
        return Err("Could not reach GitHub".into());
    }
    // --max-filesize caps the download; check again in case the size was unknown.
    let size = std::fs::metadata(&output).map_or(u64::MAX, |m| m.len());
    if size > MAX_RESPONSE {
        return Err("Unexpected response from GitHub".into());
    }
    let json = std::fs::read_to_string(&output).map_err(|_| "Unexpected response from GitHub")?;
    newest(current, &json)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }
    fn release(tag: &str, prerelease: bool, draft: bool) -> String {
        format!(
            r#"{{"tag_name":"{tag}","prerelease":{prerelease},"draft":{draft},"html_url":"https://example.invalid/"}}"#
        )
    }
    fn list(items: &[String]) -> String {
        format!("[{}]", items.join(","))
    }

    #[test]
    fn orders_versions_like_semver() {
        assert!(v("0.25.0-beta.1") < v("0.25.0-beta.2"));
        assert!(v("0.25.0-beta.2") < v("0.25.0-beta.10"));
        assert!(v("0.25.0-beta.9") < v("0.25.0"));
        assert!(v("0.25.0-alpha.1") < v("0.25.0-beta.1"));
        assert!(v("0.25.0") < v("v0.25.1"));
        assert!(v("0.25.0-beta") < v("0.25.0-beta.1"));
        assert_eq!(v("v0.25.0").cmp(&v("0.25.0")), Ordering::Equal);
        for bad in [
            "",
            "0.25",
            "0.25.0.1",
            "x.1.0",
            "0.25.0-",
            "0.25.0-beta..1",
            "0.25.0-be ta",
            "0.25.0+build",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn beta_is_offered_newer_betas_and_full_releases() {
        let json = list(&[
            release("v0.25.0-beta.3", true, false),
            release("v0.25.0-beta.2", true, false),
            release("v0.24.0", true, false),
        ]);
        let found = newest("0.25.0-beta.2", &json).unwrap().unwrap();
        assert_eq!(found.version, "0.25.0-beta.3");
        assert_eq!(
            found.url,
            "https://github.com/divemost/divemost-linkdrop/releases/tag/v0.25.0-beta.3"
        );
        let json = list(&[
            release("v0.25.0-beta.3", true, false),
            release("v0.25.0", false, false),
        ]);
        assert_eq!(
            newest("0.25.0-beta.2", &json).unwrap().unwrap().version,
            "0.25.0"
        );
    }

    #[test]
    fn full_release_ignores_betas() {
        let json = list(&[
            release("v0.26.0-beta.1", true, false),
            release("v0.25.1", true, false),
        ]);
        assert_eq!(newest("0.25.0", &json).unwrap(), None);
        let json = list(&[
            release("v0.26.0-beta.1", true, false),
            release("v0.25.1", false, false),
        ]);
        assert_eq!(newest("0.25.0", &json).unwrap().unwrap().version, "0.25.1");
    }

    #[test]
    fn skips_drafts_old_and_unrecognised_tags() {
        let json = list(&[
            release("v0.25.0-beta.9", true, true),
            release("nightly", true, false),
            release("v0.25.0-beta.1", true, false),
            r#"{"prerelease":true,"draft":false}"#.to_owned(),
        ]);
        assert_eq!(newest("0.25.0-beta.2", &json).unwrap(), None);
    }

    #[test]
    fn link_comes_from_the_tag_not_the_response() {
        let json = r#"[{"tag_name":"v0.25.0-beta.3","prerelease":true,"draft":false,"html_url":"https://attacker.invalid/"}]"#;
        let found = newest("0.25.0-beta.2", json).unwrap().unwrap();
        assert!(found.url.starts_with(RELEASE_PAGE));
    }

    #[test]
    fn rejects_unexpected_responses() {
        assert!(newest("0.25.0-beta.2", "<html>rate limited</html>").is_err());
        assert!(newest("0.25.0-beta.2", r#"{"message":"Not Found"}"#).is_err());
        assert_eq!(newest("0.25.0-beta.2", "[]").unwrap(), None);
    }
}
