// SPDX-License-Identifier: GPL-3.0-or-later
use crate::engine::{self,Event,Sender,Tools};
use std::{path::{Path,PathBuf},sync::{atomic::{AtomicBool,Ordering},Arc},time::{Duration,Instant}};
#[derive(Debug,Clone)]
pub struct ToolStatus{pub name:&'static str,pub id:&'static str,pub path:Option<PathBuf>,pub version:String,pub status:String,pub usable:bool,pub update:bool,pub managed:bool}
const SPECS:[(&str,&str,&str,&str);3]=[("yt-dlp","yt-dlp","yt-dlp.yt-dlp","--version"),("FFmpeg","ffmpeg","Gyan.FFmpeg","-version"),("Deno","deno","DenoLand.Deno","--version")];
pub fn find(name:&str)->Option<PathBuf>{
    let exe=if cfg!(windows){format!("{name}.exe")}else{name.to_owned()};
    let mut dirs=Vec::new();
    if let Ok(p)=std::env::current_exe(){if let Some(dir)=p.parent(){dirs.push(dir.join("tools"));}}
    #[cfg(windows)] if let Some(local)=std::env::var_os("LOCALAPPDATA"){dirs.push(PathBuf::from(local).join("Microsoft").join("WinGet").join("Links"));}
    if let Some(path)=std::env::var_os("PATH"){dirs.extend(std::env::split_paths(&path));}
    // Finder-launched .app bundles do not inherit an interactive shell's PATH.
    // Respect explicit PATH first; then try the native Homebrew prefix.
    #[cfg(target_os="macos")] {
        #[cfg(target_arch="aarch64")] dirs.push(PathBuf::from("/opt/homebrew/bin"));
        #[cfg(target_arch="x86_64")] dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
        if let Ok(p)=std::env::current_exe(){
            if let Some(parent)=p.parent().and_then(Path::parent).and_then(Path::parent).and_then(Path::parent){
                if p.parent().and_then(Path::file_name).is_some_and(|n|n=="MacOS"){dirs.push(parent.join("tools"));}
            }
        }
    }
    dirs.into_iter().filter(|p|p.is_absolute()).map(|p|p.join(&exe)).find(|p| {
        if !p.is_file(){return false}
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            return p.metadata().is_ok_and(|m|m.permissions().mode()&0o111!=0);
        }
        #[cfg(not(unix))] {true}
    })
}
pub fn empty()->Vec<ToolStatus>{SPECS.iter().map(|(name,_,id,_)|ToolStatus{name,id,path:None,version:String::new(),status:"Checking…".into(),usable:false,update:false,managed:false}).collect()}
fn probe(i:usize,cancel:&AtomicBool)->ToolStatus{
    let (name,exe,id,arg)=SPECS[i];let path=find(exe);
    let mut t=ToolStatus{name,id,path:path.clone(),version:String::new(),status:"Not installed".into(),usable:false,update:false,managed:false};
    if let Some(p)=path{
        let mut args=vec![arg.to_owned()];if i==0{args.splice(0..0,["--ignore-config".into(),"--no-plugin-dirs".into()]);}
        if let Ok(r)=engine::run_process(&p,&args,cancel,Some(Duration::from_secs(8)),|_|{}){
            t.usable=r.success;
            if t.usable {
                t.version=r.captured.first().map(|s|{let v=if i==1{s.split_whitespace().nth(2).unwrap_or("")}else if i==2{s.split_whitespace().nth(1).unwrap_or("")}else{s.trim()};v.chars().take(36).collect()}).unwrap_or_default();
                if i==1{t.usable=find("ffprobe").is_some_and(|p|engine::run_process(&p,&["-version".into()],cancel,Some(Duration::from_secs(8)),|_|{}).is_ok_and(|r|r.success));}
            }
        }
        t.status=if t.usable{"Installed — update not checked".into()}else{"Installation not verified".into()};
    }t
}
fn query_catalog(winget:&Path,cancel:&AtomicBool,updates:bool)->Option<Vec<String>>{
    let mut args=vec!["list".into(),"--source".into(),"winget".into(),"--accept-source-agreements".into(),"--disable-interactivity".into()];
    if updates{args.push("--upgrade-available".into())}
    let r=engine::run_process(winget,&args,cancel,Some(Duration::from_secs(45)),|_|{}).ok()?;
    // APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND / no applicable update may return
    // a nonzero code. Treat unknown results conservatively rather than claim freshness.
    r.success.then_some(r.captured)
}
fn contains_id(lines:&[String],id:&str)->bool{lines.iter().any(|line|line.split_whitespace().any(|part|part.eq_ignore_ascii_case(id)))}
fn verify_catalog(rows:&mut[ToolStatus],cancel:&AtomicBool){
    if !cfg!(windows){return;}
    if let Some(w)=find("winget"){
        let installed=query_catalog(&w,cancel,false);let updates=query_catalog(&w,cancel,true);
        for t in rows.iter_mut(){
            t.managed=installed.as_ref().is_some_and(|lines|contains_id(lines,t.id));
            t.update=t.usable&&t.managed&&updates.as_ref().is_some_and(|lines|contains_id(lines,t.id));
            if t.usable{t.status=if t.update{"New version available"}else if t.managed&&updates.is_some(){"Up to date"}else{"Installed — update unverified"}.into();}
        }
    }
}
pub fn tools(rows:&[ToolStatus])->Option<Tools>{if rows.len()!=3||!rows.iter().all(|t|t.usable){return None}Some(Tools{ytdlp:rows[0].path.clone()?,ffmpeg:rows[1].path.clone()?,deno:rows[2].path.clone()?})}
fn scan_rows(tx:&Sender,cancel:&AtomicBool)->Vec<ToolStatus>{
    let mut rows=empty();for i in 0..3{rows[i]=probe(i,cancel);engine::send(tx,Event::ToolState(rows.clone()));}
    verify_catalog(&mut rows,cancel);engine::send(tx,Event::ToolState(rows.clone()));rows
}
pub fn scan(tx:Sender,cancel:Arc<AtomicBool>){let rows=scan_rows(&tx,&cancel);let ok=tools(&rows).is_some();engine::send(&tx,Event::Finished(if ok{"Dependency check complete".into()}else{"Required dependencies need attention".into()},ok));}
fn transfer(line:&str)->Option<(f64,f64)>{
    let line=line.replace('\r'," ");let words:Vec<&str>=line.split_whitespace().collect();
    fn amount(v:&str,u:&str)->Option<f64>{let n=v.replace(',',".").parse::<f64>().ok()?;let scale=match u.to_ascii_lowercase().as_str(){"b"|"bytes"=>1.,"kb"|"kib"=>1024.,"mb"|"mib"=>1048576.,"gb"|"gib"=>1073741824.,_=>return None};Some(n*scale)}
    for i in 2..words.len().saturating_sub(2){if words[i]=="/"{let n=amount(words[i-2],words[i-1])?;let total=amount(words[i+1],words[i+2])?;if total>0.&&n>=0.&&n<=total{return Some((n,total))}}}None
}
pub fn install(tx:Sender,cancel:Arc<AtomicBool>,mut rows:Vec<ToolStatus>){
    if !cfg!(windows){engine::send(&tx,Event::Finished("Install dependencies separately on Linux or macOS, then check again.".into(),false));return;}
    let Some(w)=find("winget") else{engine::send(&tx,Event::Finished("WinGet unavailable. Install Microsoft App Installer or the required tools manually.".into(),false));return};
    let targets:Vec<usize>=(0..3).filter(|&i|!rows[i].usable||rows[i].update).collect();
    for &i in &targets{rows[i].status="Pending".into();}
    engine::send(&tx,Event::ToolState(rows.clone()));
    let mut ok=true;
    for (number,&i) in targets.iter().enumerate(){
        if cancel.load(Ordering::Acquire){ok=false;break}
        let update=rows[i].usable&&rows[i].update;
        let repair=!rows[i].usable&&rows[i].managed;
        let verb=if update{"upgrade"}else{"install"};
        let name=rows[i].name;rows[i].status=if update{"Updating…"}else{"Installing…"}.into();
        engine::send(&tx,Event::ToolState(rows.clone()));
        engine::send(&tx,Event::Status(format!("{} of {} — {name}",number+1,targets.len())));
        let mut args:Vec<String>=[verb,"--id",rows[i].id,"--exact","--source","winget","--accept-source-agreements","--accept-package-agreements","--disable-interactivity"].iter().map(|x|x.to_string()).collect();
        if !update&&!repair{args.extend(["--scope".into(),"user".into()]);}if repair{args.push("--force".into());}
        let mut sample:Option<(f64,Instant)>=None;
        let result=engine::run_process(&w,&args,&cancel,Some(Duration::from_secs(900)),|line|{
            engine::log(&tx,line.to_owned());
            if let Some((bytes,total))=transfer(line){let speed=sample.and_then(|(old,at)|{let dt=at.elapsed().as_secs_f64();(dt>0.15&&bytes>=old).then_some((bytes-old)/dt/1048576.)});let desc=format!("{:.1} / {:.1} MiB{}",bytes/1048576.,total/1048576.,speed.map(|s|format!(" · ~{s:.1} MiB/s")).unwrap_or_default());let _=tx.try_send(Event::Progress((bytes/total*100.) as f32,desc));sample=Some((bytes,Instant::now()));}
        });
        rows[i].status="Verifying installation…".into();engine::send(&tx,Event::ToolState(rows.clone()));
        rows[i]=probe(i,&cancel);verify_catalog(&mut rows[i..i+1],&cancel);
        if !result.is_ok_and(|r|r.success&&r.verified)||!rows[i].usable{ok=false;rows[i].status="Installation not verified".into();}
        engine::send(&tx,Event::ToolState(rows.clone()));
        if cancel.load(Ordering::Acquire){break}
    }
    let ready=tools(&rows).is_some();
    engine::send(&tx,Event::Finished(if ok&&ready{"Required executables verified".into()}else{"Dependency operation incomplete; review details.".into()},ok&&ready));
}
#[cfg(test)]mod tests{use super::*;#[test]fn bytes(){assert_eq!(transfer("████  128 MB / 200 MB"),Some((128.*1048576.,200.*1048576.)));assert_eq!(transfer("nothing"),None);}}
