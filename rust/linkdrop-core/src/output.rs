// SPDX-License-Identifier: GPL-3.0-or-later
//! Verify the final yt-dlp output without trusting a zero exit status alone.
//! Structural verification is not a full decode or a sandbox.
use crate::engine::{self, Content, Format, Media};
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};
const MAX_ENTRIES: usize = 100_000;
pub(crate) const MARKER: &str = "LINKDROP_FILE:";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileOutcome {
    Downloaded,
    Existing,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: SystemTime,
}
fn stamp(path: &Path) -> io::Result<Stamp> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() || m.file_type().is_symlink() {
        return Err(io::Error::other("Not a regular media file"));
    }
    // Cloud-synced Windows files can be regular files with reparse metadata.
    // The final canonical path must still remain in the selected directory.
    Ok(Stamp {
        len: m.len(),
        modified: m.modified()?,
    })
}
fn name_key(name: &OsStr) -> OsString {
    #[cfg(windows)]
    {
        name.to_string_lossy().to_lowercase().into()
    }
    #[cfg(not(windows))]
    {
        name.to_owned()
    }
}
pub(crate) struct Snapshot {
    root: PathBuf,
    entries: HashMap<OsString, Option<Stamp>>,
}
impl Snapshot {
    pub(crate) fn new(folder: &Path) -> Result<Self, String> {
        let root = fs::canonicalize(folder).map_err(|_| "Cannot resolve download folder.")?;
        let mut entries = HashMap::new();
        for (i, e) in fs::read_dir(&root)
            .map_err(|_| "Cannot inspect download folder.")?
            .enumerate()
        {
            if i >= MAX_ENTRIES {
                return Err("Download folder has too many entries to verify safely. Choose a smaller folder.".into());
            }
            let e = e.map_err(|_| "Cannot inspect existing download files.")?;
            entries.insert(name_key(&e.file_name()), stamp(&e.path()).ok());
        }
        Ok(Self { root, entries })
    }
    fn checked_file(&self, reported: &Path) -> Result<(PathBuf, Stamp, FileOutcome), String> {
        if !reported.is_absolute()
            || reported
                .as_os_str()
                .to_string_lossy()
                .chars()
                .any(char::is_control)
        {
            return Err("Invalid final media path.".into());
        }
        let parent = reported.parent().ok_or("Invalid final media path.")?;
        if fs::canonicalize(parent).ok().as_ref() != Some(&self.root) {
            return Err("Final media path is outside the download folder.".into());
        }
        let name = reported
            .file_name()
            .ok_or("Invalid final media filename.")?;
        // Open the actual reported path, not a reconstruction that can alter
        // Win32 path normalization or Unicode filename handling.
        let current =
            stamp(reported).map_err(|e| format!("Final media file could not be opened: {e}"))?;
        let path = fs::canonicalize(reported)
            .map_err(|e| format!("Final media path could not be resolved: {e}"))?;
        if path.parent() != Some(self.root.as_path()) {
            return Err("Final media file resolves outside the download folder.".into());
        }
        if current.len == 0 {
            return Err("Final media file is empty.".into());
        }
        let outcome = match self.entries.get(&name_key(name)) {
            None => FileOutcome::Downloaded,
            Some(Some(previous)) if previous == &current => FileOutcome::Existing,
            _ => {
                return Err(
                    "A pre-existing file changed during the operation; result not verified.".into(),
                )
            }
        };
        Ok((reported.to_owned(), current, outcome))
    }
    pub(crate) fn verify(
        &self,
        report: &FinalReport,
        probe: &Path,
        media: &Media,
        cancel: &AtomicBool,
    ) -> Result<FileOutcome, String> {
        let path = report
            .path()
            .ok_or("Downloader did not report exactly one final media file.")?;
        let (path, before, outcome) = self.checked_file(path)?;
        if cancel.load(Ordering::Acquire) {
            return Err("Verification cancelled.".into());
        }
        crate::trust::validate(probe).map_err(|_| "FFprobe missing or unusable.")?;
        let args = vec![
            "-v".into(),
            "error".into(),
            "-protocol_whitelist".into(),
            "file".into(),
            "-show_entries".into(),
            "stream=codec_type:stream_disposition=attached_pic:format=format_name".into(),
            "-of".into(),
            "compact=p=0:nk=0".into(),
            "-i".into(),
            path.to_str()
                .ok_or("Final media path is not representable.")?
                .into(),
        ];
        let result =
            engine::run_process(probe, &args, cancel, Some(Duration::from_secs(30)), |_| {})
                .map_err(|_| "Could not run final media verification.")?;
        if !result.success || !result.verified || !matches_media(&result.captured, media, &path) {
            return Err(
                "Final media file does not match the requested streams or container.".into(),
            );
        }
        if stamp(&path).ok().as_ref() != Some(&before) {
            return Err("Final media changed during verification.".into());
        }
        Ok(outcome)
    }
}
#[derive(Default)]
pub(crate) struct FinalReport {
    path: Option<PathBuf>,
    invalid: bool,
}
impl FinalReport {
    pub(crate) fn observe(&mut self, line: &str) -> bool {
        let Some(value) = line.strip_prefix(MARKER) else {
            return false;
        };
        // JSON escaping preserves paths containing Unicode or backslashes even
        // when yt-dlp is running under a Windows locale.
        let decoded = serde_json::from_str::<String>(value).ok();
        if self.path.is_some()
            || decoded
                .as_ref()
                .is_none_or(|path| path.is_empty() || path.chars().any(char::is_control))
        {
            self.invalid = true;
        } else {
            self.path = decoded.map(PathBuf::from);
        }
        true
    }
    fn path(&self) -> Option<&Path> {
        if self.invalid {
            None
        } else {
            self.path.as_deref()
        }
    }
}
fn matches_media(lines: &[String], media: &Media, path: &Path) -> bool {
    let mut audio = false;
    let mut video = false;
    let mut formats = None;
    for line in lines {
        let fields: Vec<_> = line.split('|').collect();
        if fields.contains(&"codec_type=audio") {
            audio = true;
        }
        if fields.contains(&"codec_type=video") && fields.contains(&"disposition:attached_pic=0") {
            video = true;
        }
        if let Some(value) = fields.iter().find_map(|f| f.strip_prefix("format_name=")) {
            formats = Some(value);
        }
    }
    let streams = match media.content {
        Content::VideoAudio => video && audio,
        Content::VideoOnly => video && !audio,
        Content::AudioOnly => audio && !video,
    };
    if !streams {
        return false;
    }
    let Some(formats) = formats else { return false };
    if media.format == Format::Original {
        return !formats.is_empty() && media.content == Content::AudioOnly;
    }
    let (extension, format) = match media.format {
        Format::Mp4 => ("mp4", "mp4"),
        Format::Mkv => ("mkv", "matroska"),
        Format::Mp3 => ("mp3", "mp3"),
        Format::M4a => ("m4a", "m4a"),
        Format::Opus => ("opus", "ogg"),
        Format::Flac => ("flac", "flac"),
        Format::Wav => ("wav", "wav"),
        Format::Original => unreachable!(),
    };
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        && formats.split(',').any(|f| f == format)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_distinguishes_existing_new_changed_and_empty() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("existing.mp4");
        fs::write(&existing, b"existing").unwrap();
        let snapshot = Snapshot::new(dir.path()).unwrap();
        assert_eq!(
            snapshot.checked_file(&existing).unwrap().2,
            FileOutcome::Existing
        );
        let new = dir.path().join("new.mp4");
        fs::write(&new, b"new").unwrap();
        assert_eq!(
            snapshot.checked_file(&new).unwrap().2,
            FileOutcome::Downloaded
        );
        fs::write(&existing, b"changed size").unwrap();
        assert!(snapshot.checked_file(&existing).is_err());
        let empty = dir.path().join("empty.mp4");
        fs::write(&empty, b"").unwrap();
        assert!(snapshot.checked_file(&empty).is_err());
        assert!(snapshot
            .checked_file(&dir.path().join("missing.mp4"))
            .is_err());
        let outside = tempfile::tempdir().unwrap();
        let file = outside.path().join("video.mp4");
        fs::write(&file, b"outside").unwrap();
        assert!(snapshot.checked_file(&file).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn symlink_output_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("file.mp4");
        fs::write(&target, b"data").unwrap();
        let snap = Snapshot::new(d.path()).unwrap();
        let link = d.path().join("link.mp4");
        std::os::unix::fs::symlink(target, &link).unwrap();
        assert!(snap.checked_file(&link).is_err());
    }
    #[test]
    fn exactly_one_report_is_required() {
        let mut report = FinalReport::default();
        assert!(report.path().is_none());
        assert!(!report.observe("ordinary output"));
        assert!(report.observe(r#"LINKDROP_FILE:"/output/a.mp4""#));
        assert!(report.path().is_some());
        assert!(report.observe(r#"LINKDROP_FILE:"/output/b.mp4""#));
        assert!(report.path().is_none());
    }
    #[test]
    fn unicode_output_report_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let snapshot = Snapshot::new(dir.path()).unwrap();
        let path = dir.path().join("Café — 日本語 [video-id].mp4");
        fs::write(&path, b"media").unwrap();
        let encoded = serde_json::to_string(path.to_str().unwrap()).unwrap();
        let mut report = FinalReport::default();
        assert!(report.observe(&format!("{MARKER}{encoded}")));
        let (_, _, outcome) = snapshot.checked_file(report.path().unwrap()).unwrap();
        assert_eq!(outcome, FileOutcome::Downloaded);
    }
    #[test]
    fn stream_and_container_checks() {
        let lines = [
            "codec_type=video|disposition:attached_pic=0",
            "codec_type=audio|disposition:attached_pic=0",
            "format_name=mov,mp4,m4a,3gp,3g2,mj2",
        ]
        .map(str::to_owned);
        let m = Media::default();
        assert!(matches_media(&lines, &m, Path::new("x.mp4")));
        assert!(!matches_media(&lines, &m, Path::new("x.mkv")));
        assert!(!matches_media(&lines[1..], &m, Path::new("x.mp4")));
        let m = Media {
            content: Content::AudioOnly,
            format: Format::Mp3,
            ..m
        };
        let cover = [
            "codec_type=video|disposition:attached_pic=1",
            "codec_type=audio|disposition:attached_pic=0",
            "format_name=mp3",
        ]
        .map(str::to_owned);
        assert!(matches_media(&cover, &m, Path::new("x.mp3")));
    }
}
