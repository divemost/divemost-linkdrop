// SPDX-License-Identifier: GPL-3.0-or-later
//! Basic executable validation, plus transient identity checks for package updates.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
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
    io::Error::other("Executable is invalid or changed during the operation")
}
/// Normal discovery and execution need no approval receipt or file hashing.
pub(crate) fn validate(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(reject());
    }
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(reject());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(reject());
        }
    }
    Ok(())
}

/// Only used to compare identities around an explicit package update.
pub(crate) fn snapshot(path: &Path) -> io::Result<Identity> {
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
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_is_detected_by_transient_identity_check() {
        let d = tempfile::tempdir().unwrap();
        let executable = d.path().join("tool");
        fs::write(&executable, b"original").unwrap();
        let id = snapshot(&executable).unwrap();
        fs::write(&executable, b"modified").unwrap();
        assert_ne!(id, snapshot(&executable).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn executable_validation_needs_no_approval_and_accepts_replacement() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let executable = d.path().join("tool");
        fs::write(&executable, b"original").unwrap();
        assert!(validate(&executable).is_err());
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(validate(&executable).is_ok());
        fs::write(&executable, b"modified").unwrap();
        assert!(validate(&executable).is_ok());
        assert!(validate(d.path()).is_err());
        assert!(validate(Path::new("tool")).is_err());
    }
}
