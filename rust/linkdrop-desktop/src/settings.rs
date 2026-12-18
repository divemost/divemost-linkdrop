// SPDX-License-Identifier: GPL-3.0-or-later
use directories::{BaseDirs, ProjectDirs, UserDirs};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub folder: String,
    pub sign_in: String,
    pub credential_path: String,
    pub client: String,
    pub alternative_clients: bool,
    pub diagnostics: bool,
    pub video_codec: String,
    pub audio_codec: String,
    pub setup_complete: bool,
    /// Ask GitHub once per start whether a newer Linkdrop exists.
    pub check_updates: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "System".into(),
            folder: UserDirs::new()
                .and_then(|d| d.download_dir().map(|p| p.to_string_lossy().into_owned()))
                .or_else(|| {
                    BaseDirs::new().map(|d| {
                        d.home_dir()
                            .join("Downloads")
                            .to_string_lossy()
                            .into_owned()
                    })
                })
                .unwrap_or_default(),
            sign_in: "No sign-in fallback".into(),
            credential_path: String::new(),
            client: "Automatic".into(),
            alternative_clients: true,
            diagnostics: false,
            video_codec: "Automatic".into(),
            audio_codec: "Automatic".into(),
            setup_complete: false,
            check_updates: true,
        }
    }
}
fn dir() -> io::Result<PathBuf> {
    let d = ProjectDirs::from("net", "Divemost", "Linkdrop Rust")
        .ok_or_else(|| io::Error::other("User configuration directory unavailable"))?
        .config_dir()
        .to_owned();
    fs::create_dir_all(&d)?;
    Ok(d)
}
const MAX_SETTINGS: u64 = 1024 * 1024;
fn read_settings(path: &Path) -> io::Result<Settings> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_SETTINGS + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SETTINGS {
        return Err(io::Error::other("Settings file exceeds size limit"));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}
fn load_from(d: &Path) -> io::Result<Settings> {
    let primary = d.join("settings.json");
    let backup = d.join("settings.bak");
    match read_settings(&primary) {
        Ok(s) => Ok(s),
        Err(e) => match read_settings(&backup) {
            Ok(mut s) => {
                s.sign_in = "No sign-in fallback".into();
                s.credential_path.clear();
                Ok(s)
            }
            Err(b)
                if e.kind() == io::ErrorKind::NotFound && b.kind() == io::ErrorKind::NotFound =>
            {
                Ok(Settings::default())
            }
            Err(_) => Err(e),
        },
    }
}
pub fn load() -> io::Result<Settings> {
    load_from(&dir()?)
}
fn atomic_write(d: &Path, name: &str, s: &Settings) -> io::Result<()> {
    let mut staged = tempfile::NamedTempFile::new_in(d)?;
    let bytes = serde_json::to_vec_pretty(s).map_err(io::Error::other)?;
    if bytes.len() as u64 > MAX_SETTINGS {
        return Err(io::Error::other("Settings exceed size limit"));
    }
    staged.write_all(&bytes)?;
    staged.as_file().sync_all()?;
    staged.persist(d.join(name)).map_err(|e| e.error)?;
    #[cfg(unix)]
    File::open(d)?.sync_all()?;
    Ok(())
}
fn save_to(d: &Path, s: &Settings) -> io::Result<()> {
    // Never move the active file out of place. Preserve the last valid
    // version independently, then atomically replace the active file.
    if let Ok(previous) = read_settings(&d.join("settings.json")) {
        atomic_write(d, "settings.bak", &previous)?;
    }
    atomic_write(d, "settings.json", s)
}
pub fn save(s: &Settings) -> io::Result<()> {
    save_to(&dir()?, s)
}
pub fn instance_lock() -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir()?.join("instance.lock"))?;
    FileExt::try_lock_exclusive(&f)?;
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_roundtrip_and_backup_recovery() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Settings {
            theme: "Dark".into(),
            ..Settings::default()
        };
        save_to(d.path(), &s).unwrap();
        s.theme = "Light".into();
        save_to(d.path(), &s).unwrap();
        assert_eq!(load_from(d.path()).unwrap().theme, "Light");
        fs::write(d.path().join("settings.json"), b"broken").unwrap();
        assert_eq!(load_from(d.path()).unwrap().theme, "Dark");
    }
    #[test]
    fn recovered_settings_do_not_restore_revoked_authorization() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Settings {
            sign_in: "Use my browser".into(),
            credential_path: "synthetic-profile".into(),
            ..Settings::default()
        };
        save_to(d.path(), &s).unwrap();
        s.sign_in = "No sign-in fallback".into();
        s.credential_path.clear();
        save_to(d.path(), &s).unwrap();
        fs::write(d.path().join("settings.json"), b"broken").unwrap();
        let restored = load_from(d.path()).unwrap();
        assert_eq!(restored.sign_in, "No sign-in fallback");
        assert!(restored.credential_path.is_empty());
    }
    #[test]
    fn corrupt_settings_are_not_silently_reset() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("settings.json"), b"broken").unwrap();
        assert!(load_from(d.path()).is_err());
    }
    #[test]
    fn failed_save_preserves_current() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Settings {
            theme: "Dark".into(),
            ..Settings::default()
        };
        save_to(d.path(), &s).unwrap();
        fs::create_dir(d.path().join("settings.bak")).unwrap();
        s.theme = "Light".into();
        assert!(save_to(d.path(), &s).is_err());
        assert_eq!(load_from(d.path()).unwrap().theme, "Dark");
    }
}
