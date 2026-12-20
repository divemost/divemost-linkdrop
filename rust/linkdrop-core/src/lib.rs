// SPDX-License-Identifier: GPL-3.0-or-later
//! Platform-independent URL and queue logic ported from the Windows preview.
use std::collections::HashSet;
use url::Url;

pub const MAX_VIDEOS: usize = 100;
pub const MAX_INPUT: usize = 65_536;

fn video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn canonical_link(input: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty()
        || text
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    // Require explicit HTTP(S) authority; do not let URL normalization repair invalid links.
    let (scheme, rest) = text.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let bytes = text.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'%'
            && !(bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit))
        {
            return None;
        }
    }
    let parsed = Url::parse(text).ok()?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let host = parsed.host_str()?;
    let youtube = host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com");
    if youtube {
        if parsed.port().is_some() {
            return None;
        }
        let path = parsed.path();
        fn short_id(p: &str) -> &str {
            p.strip_suffix('/').unwrap_or(p)
        }
        let id = if host == "youtu.be" {
            path.strip_prefix('/').map(short_id)
        } else if path == "/watch" {
            parsed.query().and_then(|query| {
                query
                    .split('&')
                    .find_map(|part| part.strip_prefix("v=").filter(|id| video_id(id)))
            })
        } else {
            ["/shorts/", "/live/", "/embed/"]
                .iter()
                .find_map(|prefix| path.strip_prefix(*prefix).map(short_id))
        };
        if let Some(id) = id.filter(|id| video_id(id)) {
            return Some(format!("https://www.youtube.com/watch?v={id}"));
        }
        if host == "youtu.be"
            || path == "/watch"
            || ["/shorts", "/live", "/embed"].iter().any(|prefix| {
                path == *prefix
                    || path
                        .strip_prefix(*prefix)
                        .is_some_and(|tail| tail.starts_with('/'))
            })
        {
            return None;
        }
    }
    // Do not change signed parameters, case, or fragments on other sites.
    Some(text.to_owned())
}

/// Eligibility only. Future authentication code must additionally require explicit
/// consent and a diagnostic-triggered retry. Non-YouTube links never qualify.
pub fn is_direct_youtube(canonical: &str) -> bool {
    canonical
        .strip_prefix("https://www.youtube.com/watch?v=")
        .is_some_and(video_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    TooLong,
    InvalidLink(usize),
    TooManyVideos,
}

pub fn parse_batch(input: &str) -> Result<Vec<String>, ParseError> {
    if input.encode_utf16().count() > MAX_INPUT {
        return Err(ParseError::TooLong);
    }
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    for (index, item) in input
        .split([',', '\r', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .enumerate()
    {
        let link = canonical_link(item).ok_or(ParseError::InvalidLink(index + 1))?;
        if seen.insert(link.clone()) {
            if links.len() == MAX_VIDEOS {
                return Err(ParseError::TooManyVideos);
            }
            links.push(link);
        }
    }
    if links.is_empty() {
        Err(ParseError::Empty)
    } else {
        Ok(links)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    links: Vec<String>,
    completed: usize,
    succeeded: usize,
    existing: usize,
    failed_links: Vec<String>,
}

impl Batch {
    pub fn from_input(input: &str) -> Result<Self, ParseError> {
        Ok(Self {
            links: parse_batch(input)?,
            completed: 0,
            succeeded: 0,
            existing: 0,
            failed_links: Vec::new(),
        })
    }
    pub fn current(&self) -> Option<&str> {
        self.links.get(self.completed).map(String::as_str)
    }
    pub fn total(&self) -> usize {
        self.links.len()
    }
    pub fn number(&self) -> Option<usize> {
        self.current().map(|_| self.completed + 1)
    }
    pub fn succeeded(&self) -> usize {
        self.succeeded
    }
    pub fn existing(&self) -> usize {
        self.existing
    }
    pub fn failed(&self) -> &[String] {
        &self.failed_links
    }
    pub fn unfinished(&self) -> usize {
        self.total() - self.completed
    }
    /// Record a completed attempt. Cancellation must leave the current and remaining
    /// entries unfinished; do not call this method for a cancelled attempt.
    pub fn record(&mut self, success: bool) -> bool {
        let Some(link) = self.links.get(self.completed) else {
            return false;
        };
        if success {
            self.succeeded += 1;
        } else {
            self.failed_links.push(link.clone());
        }
        self.completed += 1;
        true
    }
    pub fn record_existing(&mut self) -> bool {
        if self.current().is_none() {
            return false;
        }
        self.existing += 1;
        self.completed += 1;
        true
    }
    pub fn summary(&self) -> String {
        format!(
            "{} downloaded, {} already existed, {} failed, {} unfinished ({} total).",
            self.succeeded(),
            self.existing(),
            self.failed().len(),
            self.unfinished(),
            self.total()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "dQw4w9WgXcQ";
    const CANON: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

    #[test]
    fn canonical_forms_and_auth_boundary() {
        for raw in [
            format!("https://youtu.be/{ID}"),
            format!("https://youtube.com/watch?v={ID}"),
            format!("https://www.youtube.com/shorts/{ID}"),
            format!("https://www.youtube.com/live/{ID}"),
            format!("http://youtube.com/watch?v={ID}"),
        ] {
            assert_eq!(canonical_link(&raw).as_deref(), Some(CANON));
        }
        assert!(is_direct_youtube(CANON));
        assert!(!is_direct_youtube("https://youtu.be/dQw4w9WgXcQ"));
        assert!(!is_direct_youtube(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&x=1"
        ));
        let other = "https://youtube.com.example.org/watch?v=dQw4w9WgXcQ";
        assert_eq!(canonical_link(other).as_deref(), Some(other));
        assert!(!is_direct_youtube(other));
    }

    #[test]
    fn rejects_invalid_and_preserves_signed_urls() {
        for raw in [
            "--help",
            "file:///test.mp4",
            "ftp://example.org/a",
            "https://user:pass@example.org/a",
            "https://@example.org/a",
            "https://youtube.com:444/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?v=short",
            "https:///example.org/a",
            "https://example.org/a b",
            "https://example.org/%zz",
            "https://example.org\\a",
        ] {
            assert_eq!(canonical_link(raw), None, "{raw}");
        }
        let raw = "https://vimeo.com/123456789?token=Example%2C123#t=10";
        assert_eq!(canonical_link(raw).as_deref(), Some(raw));
    }

    #[test]
    fn batch_order_dedup_validation_and_limits() {
        let other = "https://example.org/video.mp4";
        let input = format!("{CANON}, https://youtu.be/{ID}\n{other}, {other},");
        assert_eq!(
            parse_batch(&input).unwrap(),
            vec![CANON.to_owned(), other.to_owned()]
        );
        assert_eq!(
            parse_batch(&format!("{CANON}, --help")),
            Err(ParseError::InvalidLink(2))
        );
        assert_eq!(parse_batch(", \n ,"), Err(ParseError::Empty));
        let links = (0..101)
            .map(|i| format!("https://youtu.be/{i:011}"))
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(parse_batch(&links), Err(ParseError::TooManyVideos));
        assert_eq!(
            parse_batch(&"x".repeat(MAX_INPUT + 1)),
            Err(ParseError::TooLong)
        );
    }

    #[test]
    fn existing_items_are_not_new_downloads() {
        let mut batch = Batch::from_input("https://example.org/a,https://example.org/b").unwrap();
        assert!(batch.record_existing());
        assert_eq!(batch.existing(), 1);
        assert_eq!(batch.succeeded(), 0);
        assert_eq!(batch.unfinished(), 1);
        assert!(batch.record(true));
        assert_eq!(batch.unfinished(), 0);
    }
    #[test]
    fn queue_failure_progress_and_cancellation_accounting() {
        let mut batch = Batch::from_input(&format!("{CANON}, https://example.org/a")).unwrap();
        assert_eq!(batch.number(), Some(1));
        assert_eq!(batch.unfinished(), 2);
        assert!(batch.record(false));
        assert_eq!(batch.number(), Some(2));
        assert_eq!(batch.failed(), &[CANON.to_owned()]);
        assert_eq!(
            batch.summary(),
            "0 downloaded, 0 already existed, 1 failed, 1 unfinished (2 total)."
        );
        assert!(batch.record(true));
        assert_eq!(batch.current(), None);
        assert!(!batch.record(true));
        assert_eq!(
            batch.summary(),
            "1 downloaded, 0 already existed, 1 failed, 0 unfinished (2 total)."
        );
    }
}

mod credentials;
pub mod dependencies;
pub mod engine;

pub mod package_updates;

pub use credentials::cleanup_abandoned as cleanup_credential_sessions;
/// Running Linkdrop elevated would turn dependency discovery into privileged
/// execution of user-controlled binaries. Failure to query elevation fails closed.
pub fn unprivileged_session() -> std::io::Result<bool> {
    #[cfg(unix)]
    {
        Ok(unsafe { libc::geteuid() } != 0)
    }
    #[cfg(windows)]
    {
        use std::{
            io,
            mem::{size_of, zeroed},
            ptr::null_mut,
        };
        use windows_sys::Win32::{
            Foundation::{CloseHandle, HANDLE},
            Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
            System::Threading::{GetCurrentProcess, OpenProcessToken},
        };
        unsafe {
            let mut handle: HANDLE = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut elevation: TOKEN_ELEVATION = zeroed();
            let mut size = 0;
            let ok = GetTokenInformation(
                handle,
                TokenElevation,
                (&mut elevation as *mut TOKEN_ELEVATION).cast(),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut size,
            );
            let result = if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(elevation.TokenIsElevated == 0)
            };
            CloseHandle(handle);
            result
        }
    }
}

pub mod trust;

mod private_dir;

mod output;

mod progress;

pub mod release_check;
