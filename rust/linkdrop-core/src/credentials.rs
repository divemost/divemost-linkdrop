// SPDX-License-Identifier: GPL-3.0-or-later
//! Prepare explicitly authorized credentials only for direct YouTube retries.
use crate::engine::Auth;
use rusqlite::{Connection, OpenFlags};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
pub struct Prepared {
    pub auth: Auth,
    temp: Option<tempfile::TempDir>,
}
impl Prepared {
    pub fn new(auth: &Auth) -> Result<Self, String> {
        let clean = match auth {
            Auth::FirefoxProfile(p) => read_firefox(p)?,
            Auth::CookieFile(p) => {
                let mut raw = Vec::new();
                File::open(p)
                    .map_err(|_| "Cannot open authorized cookie file.")?
                    .take(MAX_COOKIE_BYTES + 1)
                    .read_to_end(&mut raw)
                    .map_err(|_| "Cannot read authorized cookie file.")?;
                if raw.len() as u64 > MAX_COOKIE_BYTES {
                    return Err("Cookie file exceeds 5 MiB.".into());
                }
                filter_netscape(
                    std::str::from_utf8(&raw).map_err(|_| "Cookie file is not UTF-8.")?,
                )?
            }
        };
        // Restrict the directory before any secret bytes are written.
        let root = session_root()?;
        let dir = tempfile::Builder::new()
            .prefix("session-")
            .tempdir_in(&root)
            .map_err(|_| "Cannot create private session directory.")?;
        crate::private_dir::protect(dir.path())
            .map_err(|_| "Cannot verify private cookie directory permissions.")?;
        let path = dir.path().join("cookies.txt");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut f = options
            .open(&path)
            .map_err(|_| "Cannot create private cookie file.")?;
        f.write_all(clean.as_bytes())
            .map_err(|_| "Cannot write private cookie file.")?;
        drop(f);
        Ok(Self {
            auth: Auth::CookieFile(path),
            temp: Some(dir),
        })
    }
    pub fn cleanup(mut self) -> Result<(), String> {
        if let Some(dir) = self.temp.take() {
            dir.close()
                .map_err(|_| "Could not remove temporary cookies. Batch stopped.".to_owned())?;
        }
        Ok(())
    }
}

const MAX_COOKIE_BYTES: u64 = 5 * 1024 * 1024;
const HEADER: &str = "# Netscape HTTP Cookie File\n";
fn youtube_domain(host: &str) -> bool {
    let domain = host.strip_prefix('.').unwrap_or(host).to_ascii_lowercase();
    (domain == "youtube.com" || domain.ends_with(".youtube.com"))
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
fn valid_fields(fields: &[&str]) -> bool {
    fields.len() == 7
        && youtube_domain(fields[0])
        && matches!(fields[1], "TRUE" | "FALSE")
        && matches!(fields[3], "TRUE" | "FALSE")
        && fields[2].starts_with('/')
        && fields[4].parse::<u64>().is_ok()
        && !fields[5].is_empty()
        && fields.iter().all(|f| !f.chars().any(char::is_control))
}
fn filter_netscape(text: &str) -> Result<String, String> {
    let mut clean = String::from(HEADER);
    for line in text.lines() {
        let cookie = line.strip_prefix("#HttpOnly_").unwrap_or(line);
        if cookie.starts_with('#') || cookie.is_empty() {
            continue;
        }
        let fields: Vec<_> = cookie.split('\t').collect();
        if valid_fields(&fields) {
            clean.push_str(line);
            clean.push('\n');
        }
    }
    if clean == HEADER {
        return Err("No valid YouTube Netscape cookies found.".into());
    }
    Ok(clean)
}
fn read_firefox(profile: &Path) -> Result<String, String> {
    if !profile.is_absolute()
        || !fs::symlink_metadata(profile.join("cookies.sqlite"))
            .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
    {
        return Err(
            "Select a valid Firefox or LibreWolf profile containing cookies.sqlite.".into(),
        );
    }
    // Read only explicitly authorized, unpartitioned YouTube cookies from the
    // default browser context. Never export the full profile to yt-dlp.
    let db=Connection::open_with_flags(profile.join("cookies.sqlite"),OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|_|"Cannot open browser cookie database. Close the browser or use an exported YouTube cookie file.")?;
    db.busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|_| "Cannot configure browser cookie reader.")?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
        .map_err(|_| "Cannot configure read-only browser cookie access.")?;
    let table:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='moz_cookies' AND type='table' AND upper(sql) NOT LIKE 'CREATE VIRTUAL TABLE%')",[],|r|r.get(0))
        .map_err(|_|"Unsupported browser cookie schema.")?;
    if !table {
        return Err("Unsupported browser cookie schema.".into());
    }
    let mut stmt=db.prepare("SELECT host,path,isSecure,expiry,name,value,isHttpOnly FROM moz_cookies WHERE originAttributes='' AND (lower(host)='youtube.com' OR lower(host) LIKE '%.youtube.com') AND length(CAST(host AS BLOB))<=255 AND length(CAST(path AS BLOB))<=4096 AND length(CAST(name AS BLOB))<=1024 AND length(CAST(value AS BLOB))<=16384 LIMIT 4097")
        .map_err(|_|"Unsupported browser cookie schema. Use an exported YouTube cookie file.")?;
    let mut rows = stmt
        .query([])
        .map_err(|_| "Cannot read browser cookie database.")?;
    let mut clean = String::from(HEADER);
    let mut count = 0usize;
    while let Some(row) = rows
        .next()
        .map_err(|_| "Cannot read browser cookie database.")?
    {
        count += 1;
        if count > 4096 {
            return Err("Too many browser cookies; use an exported YouTube cookie file.".into());
        }
        let get = |i| {
            row.get::<_, String>(i)
                .map_err(|_| "Invalid browser cookie.")
        };
        let host = get(0)?;
        let path = get(1)?;
        let name = get(4)?;
        let value = get(5)?;
        let secure: i64 = row.get(2).map_err(|_| "Invalid browser cookie.")?;
        let expiry: i64 = row.get(3).map_err(|_| "Invalid browser cookie.")?;
        let http_only: i64 = row.get(6).map_err(|_| "Invalid browser cookie.")?;
        let expiry = expiry.to_string();
        let fields = [
            host.as_str(),
            if host.starts_with('.') {
                "TRUE"
            } else {
                "FALSE"
            },
            path.as_str(),
            if secure != 0 { "TRUE" } else { "FALSE" },
            expiry.as_str(),
            name.as_str(),
            value.as_str(),
        ];
        if !valid_fields(&fields) {
            continue;
        }
        if http_only != 0 {
            clean.push_str("#HttpOnly_");
        }
        clean.push_str(&fields.join("\t"));
        clean.push('\n');
        if clean.len() as u64 > MAX_COOKIE_BYTES {
            return Err("Browser cookie export exceeds size limit.".into());
        }
    }
    if clean == HEADER {
        return Err("No eligible YouTube cookies in the default browser context.".into());
    }
    Ok(clean)
}
fn session_path() -> Result<PathBuf, String> {
    let base = directories::ProjectDirs::from("net", "Divemost", "Linkdrop Rust")
        .ok_or("User data directory unavailable.")?;
    Ok(base.data_local_dir().join("credential-sessions"))
}
fn session_root() -> Result<PathBuf, String> {
    let root = session_path()?;
    fs::create_dir_all(&root).map_err(|_| "Cannot create credential session directory.")?;
    crate::private_dir::protect(&root)
        .map_err(|_| "Cannot verify credential session directory permissions.")?;
    Ok(root)
}
/// Call after acquiring the app's single-instance lock. Only remove regular
/// cookie files in known, private session directories; never follow links.
pub fn cleanup_abandoned() -> Result<(), String> {
    let root = session_path()?;
    if !crate::private_dir::protect_if_present(&root)
        .map_err(|_| "Cannot verify credential session directory permissions.")?
    {
        return Ok(());
    }
    cleanup_in(&root)
}
fn cleanup_in(root: &Path) -> Result<(), String> {
    for entry in fs::read_dir(root).map_err(|_| "Cannot inspect credential sessions.")? {
        let entry = entry.map_err(|_| "Cannot inspect credential session.")?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("session-")
            || !name[8..].bytes().all(|b| b.is_ascii_alphanumeric())
            || name.len() <= 8
        {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|_| "Cannot verify abandoned credential directory.")?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.uid() != unsafe { libc::geteuid() } {
                continue;
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        let path = entry.path().join("cookies.txt");
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_file() && !m.file_type().is_symlink() => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if m.uid() != unsafe { libc::geteuid() } || m.nlink() != 1 {
                        return Err("Unexpected credential file owner or hardlink.".into());
                    }
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if m.file_attributes() & 0x400 != 0 {
                        return Err("Unexpected credential file reparse point.".into());
                    }
                }
                fs::remove_file(&path).map_err(|_| "Cannot remove abandoned credentials.")?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err("Unexpected abandoned credential file.".into()),
        }
        // Never recursively delete unexpected contents.
        fs::remove_dir(entry.path())
            .map_err(|_| "Credential session contains unexpected files or is still in use.")?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn netscape_scope_excludes_lookalikes_and_controls() {
        let raw=".youtube.com\tTRUE\t/\tTRUE\t2000000000\tTEST\tallowed\n.youtube.com.example.org\tTRUE\t/\tTRUE\t2000000000\tTEST\tdenied\n.google.com\tTRUE\t/\tTRUE\t2000000000\tTEST\tother\n";
        let result = filter_netscape(raw).unwrap();
        assert!(result.contains("allowed"));
        assert!(!result.contains("denied"));
        assert!(!result.contains("other"));
    }
    #[test]
    fn abandoned_cleanup_is_scoped() {
        let d = tempfile::tempdir().unwrap();
        let session = d.path().join("session-example");
        fs::create_dir(&session).unwrap();
        fs::write(session.join("cookies.txt"), b"synthetic").unwrap();
        let unrelated = d.path().join("unrelated");
        fs::write(&unrelated, b"keep").unwrap();
        cleanup_in(d.path()).unwrap();
        assert!(!session.exists());
        assert!(unrelated.exists());
    }
    #[cfg(unix)]
    #[test]
    fn cleanup_does_not_follow_session_symlink() {
        let d = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("cookies.txt");
        fs::write(&target, b"keep").unwrap();
        std::os::unix::fs::symlink(outside.path(), d.path().join("session-link")).unwrap();
        cleanup_in(d.path()).unwrap();
        assert!(target.exists());
    }
    #[test]
    fn firefox_reads_only_default_youtube_context() {
        let dir = tempfile::tempdir().unwrap();
        let db = Connection::open(dir.path().join("cookies.sqlite")).unwrap();
        db.execute_batch("CREATE TABLE moz_cookies(host TEXT,path TEXT,isSecure INTEGER,expiry INTEGER,name TEXT,value TEXT,isHttpOnly INTEGER,originAttributes TEXT); INSERT INTO moz_cookies VALUES('.youtube.com','/',1,2000000000,'TEST','allowed',1,''),('.example.org','/',1,2000000000,'TEST','other',1,''),('.youtube.com','/',1,2000000000,'TEST','container',1,'^userContextId=1');").unwrap();
        drop(db);
        let result = read_firefox(dir.path()).unwrap();
        assert!(result.contains("allowed"));
        assert!(!result.contains("other"));
        assert!(!result.contains("container"));
    }
}
