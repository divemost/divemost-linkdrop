// SPDX-License-Identifier: GPL-3.0-or-later
//! Per-user installations. No package manager, shell, elevation or arbitrary archive extraction.
//! Trust boundary: HTTPS to explicitly selected GitHub publishers plus the release asset SHA-256
//! digest supplied by GitHub's HTTPS REST API. This is not independent publisher signing.
use crate::engine::{self,Event,Sender};
use directories::ProjectDirs;
use reqwest::blocking::Client;
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,fs::{self,File,OpenOptions},io::{Read,Write},path::{Path,PathBuf},sync::atomic::{AtomicBool,Ordering},time::{Duration,Instant}};

const MAX_ASSET:u64=512*1024*1024;
const MAX_ARCHIVE:u64=1024*1024*1024;
const MAX_META:u64=4*1024*1024;
type Result<T>=std::result::Result<T,String>;
fn err(e:impl std::fmt::Display)->String{e.to_string()}
fn cancel_check(cancel:&AtomicBool)->Result<()>{if cancel.load(Ordering::Acquire){Err("Cancelled".into())}else{Ok(())}}
fn exe(s:&str)->String{if cfg!(windows){format!("{s}.exe")}else{s.to_owned()}}
pub const IDS:[&str;3]=["yt-dlp","ffmpeg","deno"];
fn names(i:usize)->Vec<String>{if i==1{vec![exe("ffmpeg"),exe("ffprobe")]}else{vec![exe(IDS[i])]}}
#[derive(Debug,Clone,Copy)]
enum Format{Raw,Zip,TarGz,TarXz}
#[derive(Debug,Clone)]
struct Source{repo:&'static str,endpoint:&'static str,asset:String,format:Format}
fn source_for(i:usize,os:&str,arch:&str)->Result<Source>{
    if !matches!(arch,"x86_64"|"aarch64"){return Err("No supported standalone build for this architecture.".into())}
    let s=match i{
        0=>Source{repo:"yt-dlp/yt-dlp",endpoint:"latest",asset:match(os,arch){
            ("windows","x86_64")=>"yt-dlp.exe",("windows","aarch64")=>"yt-dlp_arm64.exe",
            ("linux","x86_64")=>"yt-dlp_linux",("linux","aarch64")=>"yt-dlp_linux_aarch64",
            ("macos",_)=>"yt-dlp_macos",_=>return Err("Unsupported platform.".into())}.into(),format:Format::Raw},
        2=>{let target=match(os,arch){
            ("windows","x86_64")=>"x86_64-pc-windows-msvc",("windows","aarch64")=>"aarch64-pc-windows-msvc",
            ("linux","x86_64")=>"x86_64-unknown-linux-gnu",("linux","aarch64")=>"aarch64-unknown-linux-gnu",
            ("macos","x86_64")=>"x86_64-apple-darwin",("macos","aarch64")=>"aarch64-apple-darwin",
            _=>return Err("Unsupported platform.".into())};
            Source{repo:"denoland/deno",endpoint:"latest",asset:format!("deno-{target}.zip"),format:Format::Zip}},
        1=>match os{
            "windows"|"linux"=>{
                let platform=match(os,arch){("windows","x86_64")=>"win64",("windows",_)=>"winarm64",("linux","x86_64")=>"linux64",_=>"linuxarm64"};
                let (extension,format)=if os=="windows"{("zip",Format::Zip)}else{("tar.xz",Format::TarXz)};
                // Select the maintained FFmpeg 9.1 release branch, not nightly master.
                Source{repo:"FFmpeg-Builds/FFmpeg-Builds",endpoint:"tags/latest",asset:format!("ffmpeg-n9.1-latest-{platform}-gpl-9.1.{extension}"),format}
            },
            "macos"=>Source{repo:"vanloctech/ffmpeg-macos",endpoint:"latest",asset:format!("ffmpeg-macos-{}.tar.gz",if arch=="aarch64"{"arm64"}else{"x64"}),format:Format::TarGz},
            _=>return Err("Unsupported platform.".into())},
        _=>return Err("Unknown tool.".into())
    };Ok(s)
}
fn source(i:usize)->Result<Source>{source_for(i,std::env::consts::OS,std::env::consts::ARCH)}
#[derive(Deserialize)]
struct Release{tag_name:String,draft:bool,prerelease:bool,assets:Vec<Asset>}
#[derive(Deserialize)]
struct Asset{name:String,size:u64,digest:Option<String>,browser_download_url:String}
#[derive(Debug,Clone)]
pub struct Offer{pub tag:String,pub digest:String,size:u64,url:String,source:Source}
fn hex_digest(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn allowed_url(url:&reqwest::Url)->bool{
    url.scheme()=="https"&&url.username().is_empty()&&url.password().is_none()&&url.port().is_none()&&
    matches!(url.host_str(),Some("github.com"|"api.github.com"|"release-assets.githubusercontent.com"|"objects.githubusercontent.com"|"github-releases.githubusercontent.com"))
}
pub fn client()->Result<Client>{
    Client::builder().user_agent("Linkdrop-Rust/0.25 dependency-manager")
        .connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(600))
        .redirect(reqwest::redirect::Policy::custom(|a|{
            if a.previous().len()>=5||!allowed_url(a.url()){a.error("Untrusted or excessive download redirect")}else{a.follow()}
        })).build().map_err(err)
}
fn get(c:&Client,url:&str)->Result<reqwest::blocking::Response>{
    let u=reqwest::Url::parse(url).map_err(err)?;
    if !allowed_url(&u){return Err("Untrusted download URL.".into())}
    c.get(u).send().and_then(|r|r.error_for_status()).map_err(err)
}
fn select_offer(s:Source,r:Release)->Result<Offer>{
    if r.draft||r.prerelease{return Err("No stable release available.".into())}
    let a=r.assets.into_iter().find(|a|a.name==s.asset).ok_or("Expected release asset missing; no alternate binary selected.")?;
    let digest=a.digest.as_deref().and_then(|d|d.strip_prefix("sha256:")).filter(|d|hex_digest(d)).ok_or("Release asset lacks a trusted SHA-256 digest.")?.to_ascii_lowercase();
    let prefix=format!("https://github.com/{}/releases/download/",s.repo);
    if !a.browser_download_url.starts_with(&prefix)||!a.browser_download_url.ends_with(&format!("/{}",s.asset))||a.size==0||a.size>MAX_ASSET{return Err("Unexpected release asset location or size.".into())}
    Ok(Offer{tag:r.tag_name,digest,size:a.size,url:a.browser_download_url,source:s})
}
pub fn offer(c:&Client,i:usize)->Result<Offer>{
    let s=source(i)?;
    let url=format!("https://api.github.com/repos/{}/releases/{}",s.repo,s.endpoint);
    let response=c.get(&url).timeout(Duration::from_secs(25)).send().and_then(|r|r.error_for_status()).map_err(err)?;
    let mut bytes=Vec::new();response.take(MAX_META+1).read_to_end(&mut bytes).map_err(err)?;
    if bytes.len() as u64>MAX_META{return Err("Release metadata too large.".into())}
    select_offer(s,serde_json::from_slice(&bytes).map_err(err)?)
}
fn hash_file(path:&Path)->Result<String>{
    let mut f=File::open(path).map_err(err)?;let mut h=Sha256::new();
    let mut buf=[0u8;65536];let mut count=0u64;
    loop{let n=f.read(&mut buf).map_err(err)?;if n==0{break}count+=n as u64;if count>MAX_ASSET{return Err("File exceeds size limit.".into())}h.update(&buf[..n]);}
    Ok(format!("{:x}",h.finalize()))
}
fn verify_download(count:u64,actual:&str,expected_size:u64,expected_digest:&str)->Result<()>{
    if count!=expected_size||actual!=expected_digest{return Err("SHA-256 or size verification failed. Nothing installed.".into())}
    Ok(())
}
fn download(c:&Client,o:&Offer,to:&Path,tx:&Sender,cancel:&AtomicBool)->Result<()>{
    let mut r=get(c,&o.url)?;if r.content_length().is_some_and(|n|n!=o.size){return Err("Unexpected download size.".into())}
    let mut f=OpenOptions::new().create_new(true).write(true).open(to).map_err(err)?;
    let mut hash=Sha256::new();let mut count=0u64;let mut b=[0u8;65536];let mut last=Instant::now();let started=last;
    loop{
        cancel_check(cancel)?;let n=r.read(&mut b).map_err(err)?;if n==0{break}
        count+=n as u64;if count>o.size{return Err("Download exceeds declared size.".into())}
        hash.update(&b[..n]);f.write_all(&b[..n]).map_err(err)?;
        if last.elapsed()>=Duration::from_millis(250){
            let speed=count as f64/1048576./started.elapsed().as_secs_f64().max(0.001);
            let detail=format!("{:.1} / {:.1} MiB · {:.1} MiB/s",count as f64/1048576.,o.size as f64/1048576.,speed);
            let _=tx.try_send(Event::Progress(count as f32/o.size as f32*100.,detail));last=Instant::now();
        }
    }
    verify_download(count,&format!("{:x}",hash.finalize()),o.size,&o.digest)?;
    f.sync_all().map_err(err)?;Ok(())
}
fn copy_binary(mut input:impl Read,to:&Path,limit:u64,cancel:&AtomicBool)->Result<()>{
    let mut opts=OpenOptions::new();opts.write(true).create_new(true);
    #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;opts.mode(0o700);}
    let mut out=opts.open(to).map_err(err)?;let mut count=0u64;let mut b=[0u8;65536];
    loop{cancel_check(cancel)?;let n=input.read(&mut b).map_err(err)?;if n==0{break}count+=n as u64;if count>limit{return Err("Expanded executable exceeds size limit.".into())}out.write_all(&b[..n]).map_err(err)?}
    if count==0{return Err("Empty executable.".into())}
    out.sync_all().map_err(err)?;Ok(())
}
fn extract_tar<R:Read>(r:R,out:&Path,wanted:&[String],cancel:&AtomicBool)->Result<()>{
    let mut a=tar::Archive::new(r.take(MAX_ARCHIVE+1));let mut total=0u64;
    for (index,e) in a.entries().map_err(err)?.enumerate(){
        cancel_check(cancel)?;if index>=4096{return Err("Too many archive entries.".into())}
        let mut e=e.map_err(err)?;total=total.checked_add(e.size()).ok_or("Archive size overflow.")?;if total>MAX_ARCHIVE{return Err("Expanded archive too large.".into())}
        let path=e.path().map_err(err)?.into_owned();
        if path.components().any(|c|!matches!(c,std::path::Component::Normal(_)|std::path::Component::CurDir)){return Err("Unsafe archive path.".into())}
        if let Some(name)=path.file_name().and_then(|n|n.to_str()).filter(|n|wanted.iter().any(|w|w==n)){
            if !e.header().entry_type().is_file(){return Err("Executable is not a regular archive file.".into())}
            copy_binary(&mut e,&out.join(name),MAX_ASSET,cancel)?;
        }
    }Ok(())
}
fn extract(format:Format,archive:&Path,out:&Path,wanted:&[String],cancel:&AtomicBool)->Result<()>{
    match format{
        Format::Raw=>copy_binary(File::open(archive).map_err(err)?,&out.join(&wanted[0]),MAX_ASSET,cancel)?,
        Format::Zip=>{
            let mut z=zip::ZipArchive::new(File::open(archive).map_err(err)?).map_err(err)?;
            if z.len()>4096{return Err("Too many archive entries.".into())}
            let mut total=0u64;
            for i in 0..z.len(){
                cancel_check(cancel)?;let mut f=z.by_index(i).map_err(err)?;
                total=total.checked_add(f.size()).ok_or("Archive size overflow.")?;if total>MAX_ARCHIVE{return Err("Expanded archive too large.".into())}
                let path=f.enclosed_name().ok_or("Unsafe archive path.")?.to_owned();
                if let Some(name)=path.file_name().and_then(|n|n.to_str()).filter(|n|wanted.iter().any(|w|w==n)){
                    if f.is_dir()||f.unix_mode().is_some_and(|m|m&0o170000==0o120000){return Err("Executable archive entry is not a regular file.".into())}
                    copy_binary(&mut f,&out.join(name),MAX_ASSET,cancel)?;
                }
            }
        },
        Format::TarGz=>extract_tar(flate2::read::GzDecoder::new(File::open(archive).map_err(err)?),out,wanted,cancel)?,
        Format::TarXz=>extract_tar(xz2::read::XzDecoder::new(File::open(archive).map_err(err)?),out,wanted,cancel)?,
    }
    if wanted.iter().any(|n|!out.join(n).is_file()){return Err("Required executable missing from verified archive.".into())}
    Ok(())
}
#[derive(Debug,Clone,Serialize,Deserialize)]
struct Receipt{folder:String,repo:String,asset:String,tag:String,digest:String,files:BTreeMap<String,String>}
fn base(i:usize)->Result<PathBuf>{
    let d=ProjectDirs::from("net","Divemost","Linkdrop Rust").ok_or("User data directory unavailable.")?;
    Ok(d.data_local_dir().join("managed-tools").join(IDS[i]))
}
fn valid_folder(s:&str)->bool{s.starts_with("generation-")&&s.len()<100&&s.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'||c==b'_')}
fn read_receipt(base:&Path)->Result<Receipt>{
    let path=base.join("active.json");let file=File::open(path).map_err(err)?;let mut raw=Vec::new();file.take(65537).read_to_end(&mut raw).map_err(err)?;
    if raw.len()>65536{return Err("Invalid managed-tool receipt.".into())}
    let r:Receipt=serde_json::from_slice(&raw).map_err(err)?;
    if !valid_folder(&r.folder)||!hex_digest(&r.digest){return Err("Invalid managed-tool receipt.".into())}Ok(r)
}
fn validated(i:usize,base:&Path,r:&Receipt)->Result<PathBuf>{
    let s=source(i)?;if r.repo!=s.repo||r.asset!=s.asset{return Err("Managed tool source changed; repair required.".into())}
    let folder=base.join(&r.folder);if !fs::symlink_metadata(&folder).is_ok_and(|m|m.is_dir()&&!m.file_type().is_symlink()){return Err("Invalid managed-tool directory.".into())}
    let expected=names(i);
    if r.files.len()!=expected.len(){return Err("Invalid managed-tool receipt.".into())}
    for n in &expected{
        let file=folder.join(n);if !fs::symlink_metadata(&file).is_ok_and(|m|m.is_file()&&!m.file_type().is_symlink()){return Err("Managed tool missing or changed.".into())}
        if r.files.get(n).is_none_or(|v|!hex_digest(v))||r.files.get(n)!=Some(&hash_file(&file)?){return Err("Managed tool integrity check failed.".into())}
    }Ok(folder.join(&expected[0]))
}
pub struct Installed{pub path:PathBuf,pub digest:String}
pub fn owns_path(i:usize,path:&Path)->bool{
    let Ok(b)=base(i)else{return false};
    if path.starts_with(&b){return true}
    match (fs::canonicalize(path),fs::canonicalize(b)){(Ok(p),Ok(root))=>p.starts_with(root),_=>false}
}
pub fn current(i:usize)->Result<Option<Installed>>{
    let b=base(i)?;if !b.join("active.json").exists(){return Ok(None)}
    let r=read_receipt(&b)?;let path=validated(i,&b,&r)?;Ok(Some(Installed{path,digest:r.digest}))
}
pub fn install(c:&Client,i:usize,o:&Offer,tx:&Sender,cancel:&AtomicBool,probe:impl Fn(&Path)->bool)->Result<()>{
    let b=base(i)?;fs::create_dir_all(&b).map_err(err)?;
    let temp=tempfile::Builder::new().prefix("staging-").tempdir_in(&b).map_err(err)?;
    let archive=temp.path().join("download");
    download(c,o,&archive,tx,cancel)?;
    activate_verified(i,&b,o,&archive,tx,cancel,probe)
}
fn activate_verified(i:usize,b:&Path,o:&Offer,archive:&Path,tx:&Sender,cancel:&AtomicBool,probe:impl Fn(&Path)->bool)->Result<()>{
    // Verify the exact staged bytes again before extraction; do not execute
    // unverified material even if the caller or staging directory is changed.
    verify_download(fs::metadata(archive).map_err(err)?.len(),&hash_file(archive)?,o.size,&o.digest)?;
    let old=read_receipt(b).ok().filter(|r|validated(i,b,r).is_ok());
    engine::send(tx,Event::Status(format!("Verifying and extracting {}…",IDS[i])));
    let generation=tempfile::Builder::new().prefix("generation-").tempdir_in(b).map_err(err)?;
    let wanted=names(i);extract(o.source.format,archive,generation.path(),&wanted,cancel)?;
    cancel_check(cancel)?;
    let mut files=BTreeMap::new();for n in &wanted{files.insert(n.clone(),hash_file(&generation.path().join(n))?);}
    if !probe(&generation.path().join(&wanted[0])){return Err("New executable failed its version check; previous installation retained.".into())}
    cancel_check(cancel)?;
    let folder=generation.path().file_name().and_then(|n|n.to_str()).ok_or("Invalid staging directory.")?.to_owned();
    if !valid_folder(&folder){return Err("Invalid staging directory.".into())}
    let receipt=Receipt{folder,repo:o.source.repo.into(),asset:o.source.asset.clone(),tag:o.tag.clone(),digest:o.digest.clone(),files};
    let mut pointer=tempfile::NamedTempFile::new_in(&b).map_err(err)?;
    serde_json::to_writer(&mut pointer,&receipt).map_err(err)?;pointer.as_file().sync_all().map_err(err)?;
    cancel_check(cancel)?;
    // Persist the directory before atomically switching active.json. Failed commits
    // remove only the newly created generation and do not touch the previous one.
    let kept=generation.keep();
    if let Err(e)=pointer.persist(b.join("active.json")){let _=fs::remove_dir_all(&kept);return Err(err(e))}
    if let Some(old)=old{
        if old.folder!=receipt.folder&&valid_folder(&old.folder){
            let previous=b.join(old.folder);
            if fs::symlink_metadata(&previous).is_ok_and(|m|m.is_dir()&&!m.file_type().is_symlink()){
                if let Err(e)=fs::remove_dir_all(previous){engine::log(tx,format!("Previous managed version could not be removed: {e}"));}
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn platform_assets_are_explicit(){for os in ["windows","linux","macos"]{for arch in ["x86_64","aarch64"]{for i in 0..3{assert!(source_for(i,os,arch).is_ok());}}}assert!(source_for(0,"freebsd","x86_64").is_err());}
    #[test]fn metadata_requires_digest_and_expected_source(){
        let s=source_for(0,"windows","x86_64").unwrap();
        let data=|digest:Option<String>,url:&str| Release{tag_name:"test".into(),draft:false,prerelease:false,assets:vec![Asset{name:s.asset.clone(),size:123,digest,browser_download_url:url.into()}]};
        let url="https://github.com/yt-dlp/yt-dlp/releases/download/test/yt-dlp.exe";
        assert!(select_offer(s.clone(),data(None,url)).is_err());
        assert!(select_offer(s.clone(),data(Some(format!("sha256:{}","a".repeat(64))),"https://evil.example/yt-dlp.exe")).is_err());
        assert!(select_offer(s.clone(),data(Some(format!("sha256:{}","a".repeat(64))),url)).is_ok());
    }
    #[test]fn raw_extraction_refuses_overwrite_and_empty(){
        let dir=tempfile::tempdir().unwrap();let raw=dir.path().join("source");fs::write(&raw,b"fixture").unwrap();let out=dir.path().join("out");fs::create_dir(&out).unwrap();
        let flag=AtomicBool::new(false);let wanted=vec!["tool".to_string()];
        extract(Format::Raw,&raw,&out,&wanted,&flag).unwrap();
        assert_eq!(fs::read(out.join("tool")).unwrap(),b"fixture");
        assert!(extract(Format::Raw,&raw,&out,&wanted,&flag).is_err());
    }
    #[test]fn verified_activation_preserves_previous_on_failure_and_retires_on_success(){
        let dir=tempfile::tempdir().unwrap();let base=dir.path().join("managed");fs::create_dir(&base).unwrap();
        let archive=dir.path().join("source");let flag=AtomicBool::new(false);
        let (tx,_rx)=std::sync::mpsc::sync_channel(64);
        let make_offer=|bytes:&[u8]| Offer{tag:"test".into(),digest:format!("{:x}",Sha256::digest(bytes)),size:bytes.len() as u64,url:String::new(),source:source(0).unwrap()};
        fs::write(&archive,b"version1").unwrap();
        activate_verified(0,&base,&make_offer(b"version1"),&archive,&tx,&flag,|_|true).unwrap();
        let previous=read_receipt(&base).unwrap();let path=validated(0,&base,&previous).unwrap();
        assert_eq!(fs::read(&path).unwrap(),b"version1");
        fs::write(&archive,b"version2").unwrap();
        assert!(activate_verified(0,&base,&make_offer(b"version1"),&archive,&tx,&flag,|_|true).is_err());
        assert!(activate_verified(0,&base,&make_offer(b"version2"),&archive,&tx,&flag,|_|false).is_err());
        assert_eq!(read_receipt(&base).unwrap().folder,previous.folder);
        assert_eq!(fs::read(&path).unwrap(),b"version1");
        activate_verified(0,&base,&make_offer(b"version2"),&archive,&tx,&flag,|_|true).unwrap();
        let next=read_receipt(&base).unwrap();
        assert_ne!(next.folder,previous.folder);assert!(!path.exists());
        let next_path=validated(0,&base,&next).unwrap();assert_eq!(fs::read(&next_path).unwrap(),b"version2");
        fs::write(next_path,b"changed").unwrap();assert!(validated(0,&base,&next).is_err());
    }
    #[test]fn payload_size_and_digest_must_match(){
        let digest=format!("{:x}",Sha256::digest(b"fixture"));
        assert!(verify_download(7,&digest,7,&digest).is_ok());
        assert!(verify_download(6,&digest,7,&digest).is_err());
        assert!(verify_download(7,&"a".repeat(64),7,&digest).is_err());
    }
    #[test]fn redirect_allowlist(){assert!(allowed_url(&reqwest::Url::parse("https://release-assets.githubusercontent.com/a").unwrap()));assert!(!allowed_url(&reqwest::Url::parse("http://github.com/a").unwrap()));assert!(!allowed_url(&reqwest::Url::parse("https://github.com.evil.example/a").unwrap()));assert!(!valid_folder("../generation-a"));}
}
