// SPDX-License-Identifier: GPL-3.0-or-later
//! Prepare explicitly authorized credentials only for direct YouTube retries.
use crate::engine::Auth;
use std::{io::{Read,Write},fs::File};
#[cfg(windows)] use crate::engine::hidden_command;
#[cfg(windows)] use std::{path::PathBuf,process::Stdio};
pub struct Prepared {pub auth:Auth, temp:Option<tempfile::TempDir>}
impl Prepared{
    pub fn new(auth:&Auth)->Result<Self,String>{
        match auth{
            Auth::FirefoxProfile(p)=>{
                if !p.is_absolute()||p.to_string_lossy().contains("::")||!p.join("cookies.sqlite").is_file(){return Err("Select a valid Firefox or LibreWolf profile containing cookies.sqlite.".into())}
                Ok(Self{auth:auth.clone(),temp:None})
            }
            Auth::CookieFile(p)=>{
                let mut raw=Vec::new();
                File::open(p).map_err(|e|format!("Cannot open authorized cookie file: {e}"))?.take(5*1024*1024+1).read_to_end(&mut raw).map_err(|e|e.to_string())?;
                if raw.len()>5*1024*1024{return Err("Cookie file exceeds 5 MiB.".into())}
                let text=std::str::from_utf8(&raw).map_err(|_|"Cookie file is not UTF-8.")?;
                let mut clean=String::from("# Netscape HTTP Cookie File\n");let mut count=0;
                for line in text.lines(){
                    let cookie=line.strip_prefix("#HttpOnly_").unwrap_or(line);
                    if cookie.starts_with('#')||cookie.is_empty(){continue}
                    let fields:Vec<_>=cookie.split('\t').collect();
                    if fields.len()!=7{continue}
                    let domain=fields[0].trim_start_matches('.').to_ascii_lowercase();
                    if domain!="youtube.com"&&!domain.ends_with(".youtube.com"){continue}
                    if !matches!(fields[1],"TRUE"|"FALSE")||!matches!(fields[3],"TRUE"|"FALSE")||!fields[2].starts_with('/')||fields[4].parse::<u64>().is_err()||fields[5].is_empty(){continue}
                    clean.push_str(line);clean.push('\n');count+=1;
                }
                if count==0{return Err("No valid YouTube Netscape cookies found.".into())}
                // Restrict the directory before any secret bytes are written.
                let dir=tempfile::Builder::new().prefix("linkdrop-session-").tempdir().map_err(|e|e.to_string())?;
                #[cfg(unix)]{
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(dir.path(),std::fs::Permissions::from_mode(0o700)).map_err(|e|e.to_string())?;
                }
                #[cfg(windows)]{
                    let root=std::env::var_os("SystemRoot").ok_or("Windows system directory unavailable.")?;
                    let system=PathBuf::from(root).join("System32");
                    let who=hidden_command(&system.join("whoami.exe")).args(["/user","/fo","csv","/nh"]).stdin(Stdio::null()).output().map_err(|e|e.to_string())?;
                    if !who.status.success(){return Err("Could not verify the current user SID.".into())}
                    let text=String::from_utf8_lossy(&who.stdout);
                    let sid=text.trim().rsplit(',').next().unwrap_or("").trim_matches('"');
                    if !sid.starts_with("S-1-")||!sid.bytes().all(|b|b.is_ascii_digit()||b==b'S'||b==b'-'){return Err("Could not verify the current user SID.".into())}
                    let grant=format!("*{sid}:(OI)(CI)F");
                    let status=hidden_command(&system.join("icacls.exe")).arg(dir.path()).args(["/inheritance:r","/grant:r",&grant]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e|e.to_string())?;
                    if !status.success(){return Err("Could not restrict the temporary cookie directory.".into())}
                }
                let path=dir.path().join("cookies.txt");
                let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|e.to_string())?;
                f.write_all(clean.as_bytes()).map_err(|e|e.to_string())?;drop(f);
                Ok(Self{auth:Auth::CookieFile(path),temp:Some(dir)})
            }
        }
    }
    pub fn cleanup(mut self)->Result<(),String>{if let Some(dir)=self.temp.take(){dir.close().map_err(|_|"Could not remove temporary cookies. Batch stopped.".to_owned())?;}Ok(())}
}
