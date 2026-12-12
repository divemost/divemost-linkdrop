// SPDX-License-Identifier: GPL-3.0-or-later
//! Approval of local executable identities. This is a user trust decision,
//! not publisher signature verification or a sandbox.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub path: PathBuf,
    pub resolved: PathBuf,
    pub sha256: String,
}
const MAX_BINARY: u64 = 1024 * 1024 * 1024;
fn reject() -> io::Error {
    io::Error::other("Executable approval is missing or its identity changed")
}
pub fn snapshot(path: &Path) -> io::Result<Identity> {
    if !path.is_absolute() {
        return Err(reject());
    }
    let resolved = fs::canonicalize(path)?;
    let mut file = File::open(&resolved)?;
    let before = file.metadata()?;
    if !before.is_file() || before.len() == 0 || before.len() > MAX_BINARY {
        return Err(reject());
    }
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    let mut bytes = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > MAX_BINARY {
            return Err(reject());
        }
        hash.update(&buf[..n]);
    }
    let after = file.metadata()?;
    let named = fs::metadata(&resolved)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if named.dev() != after.dev() || named.ino() != after.ino() {
            return Err(reject());
        }
    }
    if named.len() != after.len() || named.modified()? != after.modified()? {
        return Err(reject());
    }
    if bytes != before.len()
        || before.len() != after.len()
        || before.modified()? != after.modified()?
        || fs::canonicalize(path)? != resolved
    {
        return Err(reject());
    }
    Ok(Identity {
        path: path.to_owned(),
        resolved,
        sha256: format!("{:x}", hash.finalize()),
    })
}
fn store() -> io::Result<PathBuf> {
    let d = directories::ProjectDirs::from("net", "Divemost", "Linkdrop Rust")
        .ok_or_else(reject)?
        .data_local_dir()
        .join("executable-approvals");
    fs::create_dir_all(&d)?;
    crate::private_dir::protect(&d)?;
    Ok(d)
}
fn key(id: &Identity) -> String {
    format!(
        "{:x}",
        Sha256::digest(id.path.as_os_str().as_encoded_bytes())
    )
}
fn receipt(id: &Identity) -> String {
    let resolved = format!(
        "{:x}",
        Sha256::digest(id.resolved.as_os_str().as_encoded_bytes())
    );
    format!("linkdrop-executable-v1\n{resolved}\n{}\n", id.sha256)
}
fn approved_in(dir: &Path, id: &Identity) -> bool {
    let path = dir.join(key(id));
    if !fs::symlink_metadata(&path)
        .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink() && m.len() < 256)
    {
        return false;
    }
    fs::read_to_string(path).is_ok_and(|s| s == receipt(id))
}
pub fn is_approved(id: &Identity) -> bool {
    store().is_ok_and(|d| approved_in(&d, id))
}
pub fn require(path: &Path) -> io::Result<Identity> {
    let id = snapshot(path)?;
    if !is_approved(&id) {
        return Err(reject());
    }
    Ok(id)
}
fn approve_in(dir: &Path, id: &Identity) -> io::Result<()> {
    if snapshot(&id.path)? != *id {
        return Err(reject());
    }
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    staged.write_all(receipt(id).as_bytes())?;
    staged.as_file().sync_all()?;
    staged.persist(dir.join(key(id))).map_err(|e| e.error)?;
    Ok(())
}
/// Only call after showing the exact identities and receiving explicit approval.
pub fn approve(ids: &[Identity]) -> io::Result<()> {
    if ids.is_empty() || ids.len() > 2 {
        return Err(reject());
    }
    let d = store()?;
    // Recheck the complete group before writing any receipt.
    for id in ids {
        if snapshot(&id.path)? != *id {
            return Err(reject());
        }
    }
    for id in ids {
        approve_in(&d, id)?
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_and_stale_approval_are_rejected() {
        let d = tempfile::tempdir().unwrap();
        let executable = d.path().join("tool");
        fs::write(&executable, b"original").unwrap();
        let approvals = d.path().join("approvals");
        fs::create_dir(&approvals).unwrap();
        let id = snapshot(&executable).unwrap();
        assert!(!approved_in(&approvals, &id));
        approve_in(&approvals, &id).unwrap();
        assert!(approved_in(&approvals, &id));
        fs::write(&executable, b"modified").unwrap();
        let changed = snapshot(&executable).unwrap();
        assert_ne!(id, changed);
        assert!(!approved_in(&approvals, &changed));
        assert!(approve_in(&approvals, &id).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn symlink_retarget_requires_new_approval_even_for_equal_bytes() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        let b = d.path().join("b");
        let link = d.path().join("tool");
        fs::write(&a, b"same").unwrap();
        fs::write(&b, b"same").unwrap();
        std::os::unix::fs::symlink(&a, &link).unwrap();
        let id = snapshot(&link).unwrap();
        approve_in(d.path(), &id).unwrap();
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(&b, &link).unwrap();
        assert!(!approved_in(d.path(), &snapshot(&link).unwrap()));
    }
}
