// SPDX-License-Identifier: GPL-3.0-or-later
//! Protect application-owned private directories before storing credentials
//! or trust receipts. No recursive permission changes.
use std::{fs, io, path::Path};
/// Recovery only inspects existing directories. Do not create or set ACLs
/// on a fresh install until a transaction or credential session needs one.
pub(crate) fn protect_if_present(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => protect_directory(path, meta).map(|()| true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub(crate) fn protect(path: &Path) -> io::Result<()> {
    protect_directory(path, fs::symlink_metadata(path)?)
}

fn protect_directory(path: &Path, meta: fs::Metadata) -> io::Result<()> {
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(io::Error::other(
            "Private directory is not a regular directory",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if meta.uid() != unsafe { libc::geteuid() } {
            return Err(io::Error::other("Private directory has unexpected owner"));
        }
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        let verified = fs::symlink_metadata(path)?;
        if !verified.is_dir()
            || verified.file_type().is_symlink()
            || verified.uid() != unsafe { libc::geteuid() }
            || verified.permissions().mode() & 0o777 != 0o700
        {
            return Err(io::Error::other(
                "Private directory permissions not verified",
            ));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("Private directory is a reparse point"));
        }
        win::protect(path)?;
    }
    Ok(())
}
#[cfg(windows)]
mod win {
    use super::*;
    use std::{ffi::c_void, mem::size_of, os::windows::ffi::OsStrExt, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, LocalFree, HANDLE},
        Security::{
            Authorization::{
                ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
                ConvertStringSecurityDescriptorToSecurityDescriptorW,
            },
            GetFileSecurityW, GetTokenInformation, SetFileSecurityW, TokenUser,
            DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
            TOKEN_QUERY, TOKEN_USER,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    struct Local(*mut c_void);
    impl Drop for Local {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    LocalFree(self.0);
                }
            }
        }
    }
    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    fn buffer(size: u32) -> io::Result<Vec<usize>> {
        if size == 0 || size > 1024 * 1024 {
            return Err(io::Error::other(
                "Invalid Windows security descriptor length",
            ));
        }
        Ok(vec![0; (size as usize).div_ceil(size_of::<usize>())])
    }
    fn read_wide(p: *const u16) -> io::Result<String> {
        if p.is_null() {
            return Err(io::Error::other("Windows security API returned null"));
        }
        // The Windows conversion APIs return an allocated NUL-terminated string.
        let mut len = 0usize;
        while unsafe { *p.add(len) } != 0 {
            len += 1;
            if len > 65536 {
                return Err(io::Error::other("Invalid Windows security string"));
            }
        }
        String::from_utf16(unsafe { std::slice::from_raw_parts(p, len) }).map_err(io::Error::other)
    }
    fn current_sid() -> io::Result<String> {
        let mut token: HANDLE = null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = Handle(token);
        let mut size = 0u32;
        unsafe {
            GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut size);
        }
        let mut data = buffer(size)?;
        if unsafe {
            GetTokenInformation(
                token.0,
                TokenUser,
                data.as_mut_ptr().cast(),
                size,
                &mut size,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let user = unsafe { &*(data.as_ptr().cast::<TOKEN_USER>()) };
        let mut sid = null_mut();
        if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let owned = Local(sid.cast());
        read_wide(owned.0.cast())
    }
    fn descriptor(s: &str) -> io::Result<Local> {
        let mut result: PSECURITY_DESCRIPTOR = null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(s).as_ptr(),
                1,
                &mut result,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Local(result))
    }
    fn dacl_string(sd: PSECURITY_DESCRIPTOR) -> io::Result<String> {
        let mut text = null_mut();
        if unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd,
                1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let owned = Local(text.cast());
        read_wide(owned.0.cast())
    }
    pub(super) fn protect(path: &Path) -> io::Result<()> {
        let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
        if name.contains(&0) {
            return Err(io::Error::other("Invalid private directory path"));
        }
        name.push(0);
        // Replace the entire DACL, rather than adding an ACE to a potentially
        // over-permissive DACL. Inheritance is protected and children inherit
        // only the current user's full-access ACE.
        let expected = descriptor(&format!("D:P(A;OICI;FA;;;{})", current_sid()?))?;
        if unsafe {
            SetFileSecurityW(
                name.as_ptr(),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                expected.0,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut size = 0;
        unsafe {
            GetFileSecurityW(
                name.as_ptr(),
                DACL_SECURITY_INFORMATION,
                null_mut(),
                0,
                &mut size,
            );
        }
        let mut actual = buffer(size)?;
        if unsafe {
            GetFileSecurityW(
                name.as_ptr(),
                DACL_SECURITY_INFORMATION,
                actual.as_mut_ptr().cast(),
                size,
                &mut size,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let actual = dacl_string(actual.as_mut_ptr().cast())?;
        let expected = dacl_string(expected.0)?;
        // Windows may add an auto-inheritance bookkeeping flag (AI). Require
        // a protected DACL and exactly the expected ACE, independent of AI.
        if !actual.starts_with("D:P")
            || actual.split_once('(').map(|(_, aces)| aces)
                != expected.split_once('(').map(|(_, aces)| aces)
        {
            return Err(io::Error::other(
                "Private directory DACL could not be verified",
            ));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn recovery_skips_missing_directories_and_rejects_files() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("not-created");
        assert!(!super::protect_if_present(&path).unwrap());
        assert!(!path.exists());
        std::fs::write(&path, "test").unwrap();
        assert!(super::protect_if_present(&path).is_err());
    }

    #[test]
    fn private_directory_is_protected_and_rechecked() {
        let d = tempfile::tempdir().unwrap();
        super::protect(d.path()).unwrap();
        super::protect(d.path()).unwrap();
        std::fs::write(d.path().join("fixture"), b"synthetic").unwrap();
    }
}
