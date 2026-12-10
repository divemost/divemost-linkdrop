// SPDX-License-Identifier: GPL-3.0-or-later
//! Existing executables always take priority over new Linkdrop-managed copies.
use crate::{engine::{self,Event,Sender,Tools},managed_tools};
use std::{collections::HashSet,path::{Path,PathBuf},sync::{atomic::{AtomicBool,Ordering},Arc},time::Duration};

#[derive(Debug,Clone)]
pub struct ToolStatus{
    pub name:&'static str,pub id:&'static str,pub path:Option<PathBuf>,pub version:String,pub status:String,
    pub usable:bool,pub update:bool,pub managed:bool,pub update_key:Option<String>,
}
const SPECS:[(&str,&str,&str);3]=[("yt-dlp","yt-dlp","--version"),("FFmpeg","ffmpeg","-version"),("Deno","deno","--version")];
fn executable(name:&str)->String{if cfg!(windows){format!("{name}.exe")}else{name.to_owned()}}
fn is_executable(p:&Path)->bool{
    if !p.is_file(){return false}
    #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;return p.metadata().is_ok_and(|m|m.permissions().mode()&0o111!=0)}
    #[cfg(not(unix))] {true}
}
fn paths_from(value:std::ffi::OsString,dirs:&mut Vec<PathBuf>){dirs.extend(std::env::split_paths(&value));}
#[cfg(windows)]
fn windows_registered_paths(name:&str,dirs:&mut Vec<PathBuf>,files:&mut Vec<PathBuf>){
    use winreg::{enums::{HKEY_CURRENT_USER,HKEY_LOCAL_MACHINE,KEY_READ,KEY_WOW64_32KEY,KEY_WOW64_64KEY},RegKey};
    fn expand(s:&str)->String{
        let mut result=String::new();let mut rest=s;
        while let Some(start)=rest.find('%'){
            result.push_str(&rest[..start]);rest=&rest[start+1..];
            let Some(end)=rest.find('%')else{result.push('%');result.push_str(rest);return result};
            let key=&rest[..end];match std::env::var(key){Ok(v)=>result.push_str(&v),Err(_)=>{result.push('%');result.push_str(key);result.push('%');}}
            rest=&rest[end+1..];
        }result.push_str(rest);result
    }
    for (h,key) in [(HKEY_CURRENT_USER,"Environment"),(HKEY_LOCAL_MACHINE,r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment")]{
        if let Ok(k)=RegKey::predef(h).open_subkey(key){
            if let Ok(path)=k.get_value::<String,_>("Path"){paths_from(expand(&path).into(),dirs);}
        }
    }
    for h in [HKEY_CURRENT_USER,HKEY_LOCAL_MACHINE]{
        let key=format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{}",executable(name));
        for access in [KEY_READ,KEY_READ|KEY_WOW64_64KEY,KEY_READ|KEY_WOW64_32KEY]{
            if let Ok(k)=RegKey::predef(h).open_subkey_with_flags(&key,access){
                if let Ok(p)=k.get_value::<String,_>(""){files.push(PathBuf::from(expand(&p).trim_matches('"')));}
            }
        }
    }
}
fn candidates(name:&str)->Vec<PathBuf>{
    let exe=executable(name);let mut dirs=Vec::new();let mut files=Vec::new();
    if let Some(path)=std::env::var_os("PATH"){paths_from(path,&mut dirs);}
    // Per-user package-manager locations, including a freshly installed WinGet
    // package before the parent process has received an updated PATH.
    #[cfg(windows)] {
        windows_registered_paths(name,&mut dirs,&mut files);
        if let Some(local)=std::env::var_os("LOCALAPPDATA"){
            let local=PathBuf::from(local);dirs.push(local.join("Microsoft/WinGet/Links"));
            dirs.push(local.join("Programs"));
        }
        if let Some(p)=std::env::var_os("ProgramFiles"){dirs.push(PathBuf::from(p).join("WinGet/Links"));}
        if let Some(p)=std::env::var_os("ChocolateyInstall"){dirs.push(PathBuf::from(p).join("bin"));}
        if let Some(p)=std::env::var_os("SCOOP"){dirs.push(PathBuf::from(p).join("shims"));}
    }
    if let Some(home)=directories::BaseDirs::new(){
        let h=home.home_dir();
        dirs.extend([h.join(".local/bin"),h.join(".deno/bin"),h.join(".cargo/bin"),h.join("bin")]);
        #[cfg(windows)] dirs.push(h.join("scoop/shims"));
    }
    if let Some(p)=std::env::var_os("DENO_INSTALL"){dirs.push(PathBuf::from(p).join("bin"));}
    if let Some(p)=std::env::var_os("PIPX_BIN_DIR"){dirs.push(PathBuf::from(p));}
    if let Some(p)=std::env::var_os("CARGO_HOME"){dirs.push(PathBuf::from(p).join("bin"));}
    #[cfg(unix)] dirs.extend([PathBuf::from("/usr/local/bin"),PathBuf::from("/usr/bin"),PathBuf::from("/bin")]);
    #[cfg(target_os="macos")] dirs.extend([PathBuf::from("/opt/homebrew/bin"),PathBuf::from("/opt/local/bin")]);
    // Explicit, portable tools are also external; never overwrite them.
    if let Ok(p)=std::env::current_exe(){
        if let Some(dir)=p.parent(){dirs.push(dir.join("tools"));}
        #[cfg(target_os="macos")] if let Some(parent)=p.parent().and_then(Path::parent).and_then(Path::parent).and_then(Path::parent){
            if p.parent().and_then(Path::file_name).is_some_and(|n|n=="MacOS"){dirs.push(parent.join("tools"));}
        }
    }
    files.extend(dirs.into_iter().filter(|p|p.is_absolute()).map(|p|p.join(&exe)));
    let mut seen=HashSet::new();
    files.into_iter().filter(|p|p.is_absolute()&&p.exists()&&seen.insert(p.clone())).collect()
}
pub fn find(name:&str)->Option<PathBuf>{candidates(name).into_iter().find(|p|is_executable(p))}
fn probe_path(i:usize,path:&Path,cancel:&AtomicBool)->Option<String>{
    if cancel.load(Ordering::Acquire)||!is_executable(path){return None}
    let mut args=vec![SPECS[i].2.to_owned()];
    if i==0{args.splice(0..0,["--ignore-config".into(),"--no-plugin-dirs".into()]);}
    let result=engine::run_process(path,&args,cancel,Some(Duration::from_secs(8)),|_|{}).ok()?;
    if !result.success{return None}
    let version=result.captured.iter().find_map(|s|{
        let v=match i{
            0=>s.trim(),
            1=>s.strip_prefix("ffmpeg version ")?.split_whitespace().next()?,
            _=>s.strip_prefix("deno ")?.split_whitespace().next()?,
        };
        if v.is_empty()||!v.bytes().any(|b|b.is_ascii_digit()){None}else{Some(v.chars().take(80).collect::<String>())}
    })?;
    if i==1{
        // yt-dlp uses --ffmpeg-location pointing at this directory. Do not mix
        // FFmpeg with an unrelated FFprobe installation elsewhere on PATH.
        let p=path.parent()?.join(executable("ffprobe"));
        if !is_executable(&p){return None}
        let result=engine::run_process(&p,&["-version".into()],cancel,Some(Duration::from_secs(8)),|_|{}).ok()?;
        if !result.success{return None}
        let matching=result.captured.iter().any(|s|s.strip_prefix("ffprobe version ").and_then(|v|v.split_whitespace().next()).is_some_and(|v|v==version));
        if !matching{return None}
    }
    Some(version)
}
fn blank(i:usize)->ToolStatus{ToolStatus{name:SPECS[i].0,id:SPECS[i].1,path:None,version:String::new(),status:"Checking…".into(),usable:false,update:false,managed:false,update_key:None}}
pub fn empty()->Vec<ToolStatus>{(0..3).map(blank).collect()}
fn probe(i:usize,cancel:&AtomicBool)->ToolStatus{
    let mut t=blank(i);
    // Inspect all candidates, not just the first PATH hit. Canonicalizing for
    // de-duplication must not change the path used to locate matching FFprobe.
    let (existing,broken)=probe_external(i,candidates(t.id),cancel);
    if let Some((path,version))=existing{
        t.path=Some(path);t.version=version;t.usable=true;t.status="Using existing installation — managed externally".into();return t
    }
    match managed_tools::current(i){
        Ok(Some(owned))=>{
            t.managed=true;t.path=Some(owned.path.clone());
            if let Some(v)=probe_path(i,&owned.path,cancel){t.usable=true;t.version=v;t.status="Managed by Linkdrop — checking updates…".into();}
            else{t.status="Managed installation needs repair".into();}
        },
        Err(_)=>{t.managed=true;t.status="Managed installation integrity check failed — repair required".into();}
        Ok(None)=>{
            t.path=broken;
            t.status=if t.path.is_some(){"Existing installation unusable — repair externally"}else{"Not installed"}.into();
        }
    }
    t
}
fn probe_external(i:usize,paths:Vec<PathBuf>,cancel:&AtomicBool)->(Option<(PathBuf,String)>,Option<PathBuf>){
    let mut seen=HashSet::new();let mut broken=None;
    for p in paths{
        if managed_tools::owns_path(i,&p){continue}
        if cancel.load(Ordering::Acquire){break}
        if !seen.insert(if i==1{p.clone()}else{fs_key(&p)}){continue}
        if let Some(version)=probe_path(i,&p,cancel){return (Some((p,version)),broken)}
        if broken.is_none(){broken=Some(p);}
    }
    (None,broken)
}
fn fs_key(p:&Path)->PathBuf{std::fs::canonicalize(p).unwrap_or_else(|_|p.to_owned())}
pub fn can_install(t:&ToolStatus)->bool{(!t.usable&&(t.managed||t.path.is_none()))||(t.managed&&t.update)}
pub fn tools(rows:&[ToolStatus])->Option<Tools>{if rows.len()!=3||!rows.iter().all(|t|t.usable){return None}Some(Tools{ytdlp:rows[0].path.clone()?,ffmpeg:rows[1].path.clone()?,deno:rows[2].path.clone()?})}
fn check_update(i:usize,t:&mut ToolStatus,c:&reqwest::blocking::Client){
    if !t.usable||!t.managed{return}
    match (managed_tools::current(i),managed_tools::offer(c,i)){
        (Ok(Some(installed)),Ok(offer))=>{
            t.update=installed.digest!=offer.digest;t.update_key=t.update.then_some(offer.digest);
            t.status=if t.update{format!("New managed release available — {}",offer.tag)}else{"Up to date — managed by Linkdrop".into()};
        },
        _=>t.status="Managed by Linkdrop — update status unverified".into()
    }
}
pub fn scan(tx:Sender,cancel:Arc<AtomicBool>){
    let mut rows=empty();
    for i in 0..3{rows[i]=probe(i,&cancel);if let Some(path)=&rows[i].path{engine::log(&tx,format!("{}: {}",rows[i].name,path.display()));}engine::send(&tx,Event::ToolState(rows.clone()));}
    // No HTTP requests for externally managed installations.
    if rows.iter().any(|t|t.usable&&t.managed){
        if let Ok(c)=managed_tools::client(){
            for i in 0..3{if cancel.load(Ordering::Acquire){break}check_update(i,&mut rows[i],&c);engine::send(&tx,Event::ToolState(rows.clone()));}
        }else{for t in &mut rows{if t.usable&&t.managed{t.status="Managed by Linkdrop — update status unverified".into();}}engine::send(&tx,Event::ToolState(rows.clone()));}
    }
    let ok=tools(&rows).is_some()&&!cancel.load(Ordering::Acquire);
    engine::send(&tx,Event::Finished(if ok{"Dependency check complete".into()}else{"Required dependencies need attention".into()},ok));
}
pub fn install(tx:Sender,cancel:Arc<AtomicBool>,mut rows:Vec<ToolStatus>){
    let c=match managed_tools::client(){Ok(c)=>c,Err(e)=>{engine::send(&tx,Event::Finished(e,false));return}};
    let mut ok=true;
    for i in 0..3{
        if cancel.load(Ordering::Acquire){ok=false;break}
        if !can_install(&rows[i]){continue}
        // Re-discover before each download: a user may have installed the tool
        // between the initial scan and approval. Reuse it instead.
        rows[i]=probe(i,&cancel);
        if rows[i].usable&&!rows[i].managed{engine::send(&tx,Event::ToolState(rows.clone()));continue}
        if !rows[i].usable&&!rows[i].managed&&rows[i].path.is_some(){ok=false;engine::send(&tx,Event::ToolState(rows.clone()));continue}
        let name=rows[i].name;rows[i].status="Checking trusted release…".into();engine::send(&tx,Event::ToolState(rows.clone()));
        let result=(||->Result<(),String>{
            let offer=managed_tools::offer(&c,i)?;
            if rows[i].usable&&managed_tools::current(i).ok().flatten().is_some_and(|p|p.digest==offer.digest){return Ok(())}
            if cancel.load(Ordering::Acquire){return Err("Cancelled".into())}
            engine::send(&tx,Event::Status(format!("Downloading {name}…")));
            managed_tools::install(&c,i,&offer,&tx,&cancel,|p|probe_path(i,p,&cancel).is_some())
        })();
        rows[i]=probe(i,&cancel);
        match result{
            Ok(())=>{if rows[i].usable&&rows[i].managed{rows[i].status="Up to date — managed by Linkdrop".into();}else if !rows[i].usable{ok=false;}},
            Err(e)=>{ok=false;engine::log(&tx,format!("{name}: {e}"));rows[i].status=if rows[i].usable{format!("Update failed — existing version retained: {e}")}else{format!("Installation failed: {e}")};}
        }
        engine::send(&tx,Event::ToolState(rows.clone()));
    }
    let ready=tools(&rows).is_some();
    engine::send(&tx,Event::Finished(if ok&&ready{"Required executables verified".into()}else{"Dependency operation incomplete; review details.".into()},ok&&ready));
}
#[cfg(test)]mod tests{
    use super::*;
    #[cfg(unix)]
    fn fixture(path:&Path,output:&str){
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path,format!("#!/bin/sh\nprintf '%s\\n' '{}'\n",output)).unwrap();
        std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    #[cfg(unix)]
    #[test]fn external_discovery_tries_later_working_installations(){
        let dir=tempfile::tempdir().unwrap();
        let bad=dir.path().join("bad");let good=dir.path().join("good");
        std::fs::create_dir(&bad).unwrap();std::fs::create_dir(&good).unwrap();
        let broken=bad.join("ffmpeg");let working=good.join("ffmpeg");
        fixture(&broken,"ffmpeg version 9.1");fixture(&working,"ffmpeg version 9.1");
        fixture(&good.join("ffprobe"),"ffprobe version 9.1");
        let (found,first_bad)=probe_external(1,vec![broken.clone(),working.clone()],&AtomicBool::new(false));
        assert_eq!(found,Some((working,"9.1".into())));assert_eq!(first_bad,Some(broken));
    }
    #[cfg(unix)]
    #[test]fn ffmpeg_rejects_mismatched_ffprobe(){
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("ffmpeg");
        fixture(&path,"ffmpeg version 9.1");fixture(&dir.path().join("ffprobe"),"ffprobe version 8.1");
        assert!(probe_path(1,&path,&AtomicBool::new(false)).is_none());
    }
    #[test]fn external_tools_are_not_install_targets(){
        let mut t=blank(0);assert!(can_install(&t));
        t.path=Some(PathBuf::from("external"));t.usable=true;t.update=true;assert!(!can_install(&t));
        t.usable=false;assert!(!can_install(&t));
        t.managed=true;assert!(can_install(&t));
    }
}
