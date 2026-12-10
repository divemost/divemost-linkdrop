// SPDX-License-Identifier: GPL-3.0-or-later
//! Typed media arguments and bounded process execution. No shell is used.
use crate::{is_direct_youtube, Batch};
use std::{io::{self, BufRead, BufReader, Read}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc}, thread, time::{Duration, Instant}};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content { VideoAudio, VideoOnly, AudioOnly }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format { Mp4, Mkv, Mp3, M4a, Opus, Flac, Wav, Original }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec { Auto, Avc, Vp9, Av1 }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec { Auto, Aac, Opus }
#[derive(Debug, Clone)]
pub struct Media {
    pub content: Content, pub format: Format, pub resolution: Option<u16>,
    pub bitrate: Option<u16>, pub video_codec: VideoCodec, pub audio_codec: AudioCodec,
}
impl Default for Media { fn default() -> Self { Self { content:Content::VideoAudio,format:Format::Mp4,resolution:None,bitrate:None,video_codec:VideoCodec::Auto,audio_codec:AudioCodec::Auto } } }
#[derive(Debug, Clone)]
pub struct Tools { pub ytdlp:PathBuf, pub ffmpeg:PathBuf, pub deno:PathBuf }
#[derive(Debug, Clone)]
pub enum Auth { FirefoxProfile(PathBuf), CookieFile(PathBuf) }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose { Download, Inspect, TestSignIn }
#[derive(Debug, Clone)]
pub struct Request { pub batch: Batch, pub target: PathBuf, pub media: Media, pub tools: Tools, pub auth: Option<Auth>, pub alternative_clients: bool, pub diagnostics: bool, pub client: String, pub purpose: Purpose }

impl Media {
    pub fn validate(&self)->Result<(),String>{
        let audio=matches!(self.content,Content::AudioOnly);
        if audio==matches!(self.format,Format::Mp4|Format::Mkv){return Err("Choose a format compatible with the content type.".into())}
        if self.format==Format::Mp4&&(self.video_codec==VideoCodec::Vp9||(self.content==Content::VideoAudio&&self.audio_codec==AudioCodec::Opus)){return Err("Choose MKV for VP9 / Opus, or change source codecs.".into())}
        if self.resolution.is_some_and(|v|![2160,1440,1080,720,480,360].contains(&v))||self.bitrate.is_some_and(|v|![320,192,128].contains(&v)){return Err("Unsupported quality.".into())}
        Ok(())
    }
    fn add_args(&self,a:&mut Vec<String>){
        let vf=match self.video_codec{VideoCodec::Auto=>"",VideoCodec::Avc=>"[vcodec~='^(avc1|avc3|h264)']",VideoCodec::Vp9=>"[vcodec~='^(vp9|vp09)']",VideoCodec::Av1=>"[vcodec~='^(av01|av1)']"};
        let af=match self.audio_codec{AudioCodec::Auto=>"",AudioCodec::Aac=>"[acodec~='^(mp4a|aac)']",AudioCodec::Opus=>"[acodec^=opus]"};
        if self.content==Content::AudioOnly {
            let original=self.format==Format::Original;
            a.extend(["-f".into(),if original{format!("ba{af}")}else{format!("ba{af}/b{af}")}]);
            if !original { a.extend(["-x".into(),"--audio-format".into(),self.ext().into()]);if !matches!(self.format,Format::Flac|Format::Wav){a.extend(["--audio-quality".into(),self.bitrate.map(|v|format!("{v}K")).unwrap_or("0".into())]);} }
        }else{
            let cap=self.resolution.map(|v|format!("[height<={v}]")).unwrap_or_default();
            let (v,au)=if self.format==Format::Mp4{("[ext=mp4]","[ext=m4a]")}else{("","")};
            let selector=if self.content==Content::VideoOnly{format!("bv{v}{cap}{vf}")}else{format!("bv{v}{cap}{vf}+ba{au}{af}/b{v}{cap}{vf}{af}")};
            a.extend(["-f".into(),selector,"--remux-video".into(),self.ext().into()]);
            if self.content==Content::VideoAudio{a.extend(["--merge-output-format".into(),self.ext().into()]);}
        }
    }
    fn ext(&self)->&'static str{match self.format{Format::Mp4=>"mp4",Format::Mkv=>"mkv",Format::Mp3=>"mp3",Format::M4a=>"m4a",Format::Opus=>"opus",Format::Flac=>"flac",Format::Wav=>"wav",Format::Original=>"original"}}
    fn output_template(&self,link:&str)->String{
        let mode=match self.content{Content::VideoAudio=>"video",Content::VideoOnly=>"video-only",Content::AudioOnly=>"audio"};
        let quality=if self.content==Content::AudioOnly{self.bitrate.map(|v|v.to_string()).unwrap_or("source".into())}else{self.resolution.map(|v|v.to_string()).unwrap_or("best".into())};
        format!("%(title).150B [{}%(id)s] [{}-{}-{}-{:?}-{:?}].%(ext)s",if is_direct_youtube(link){""}else{"%(extractor_key)s-"},mode,self.ext(),quality,self.video_codec,self.audio_codec)
    }
}
pub fn arguments(r:&Request,link:&str,auth:Option<&Auth>,client:&str)->Vec<String>{
    let youtube=is_direct_youtube(link);
    let mut a:Vec<String>=["--ignore-config","--no-cookies","--no-cookies-from-browser","--no-playlist","--playlist-items","1","--abort-on-error","--no-overwrites","--windows-filenames","--newline","--progress","--color","never","--no-plugin-dirs","--no-remote-components","--no-js-runtimes"].iter().map(|s|s.to_string()).collect();
    a.extend(["--ffmpeg-location".into(),r.tools.ffmpeg.parent().unwrap_or(&r.tools.ffmpeg).to_string_lossy().into_owned(),"--js-runtimes".into(),format!("deno:{}",r.tools.deno.display()),"-P".into(),r.target.to_string_lossy().into_owned(),"-o".into(),r.media.output_template(link),"--progress-template".into(),"download:LINKDROP:%(progress._percent_str)s | %(progress._speed_str)s | ETA %(progress._eta_str)s".into()]);
    if youtube {
        match auth {
            Some(Auth::FirefoxProfile(path))=>{a.retain(|v|v!="--no-cookies-from-browser");a.extend(["--cookies-from-browser".into(),format!("firefox:{}",path.display())]);}
            Some(Auth::CookieFile(path))=>{a.retain(|v|v!="--no-cookies");a.extend(["--cookies".into(),path.to_string_lossy().into_owned()]);}
            None=>{}
        }
        if ["android_vr","web_embedded","mweb","web","tv","ios","android"].contains(&client){a.extend(["--extractor-args".into(),format!("youtube:player_client={client}")]);}
    }
    if r.diagnostics&&auth.is_none(){a.push("--verbose".into());}
    match r.purpose {
        Purpose::TestSignIn=>a.extend(["--simulate".into(),"--print".into(),"id".into()]),
        Purpose::Inspect=>a.extend(["--simulate".into(),"--list-formats".into()]),
        Purpose::Download=>r.media.add_args(&mut a),
    }
    a.extend(["--".into(),link.into()]);a
}
#[derive(Default,Debug)]
pub struct Outcome { pub auth_required:bool,pub extractor_failure:bool,pub media_started:bool }
impl Outcome{
    pub fn observe(&mut self,line:&str){
        self.media_started|=["LINKDROP:","[download]","[Merger]","[ExtractAudio]","[VideoRemuxer]"].iter().any(|p|line.starts_with(p));
        let s=line.to_ascii_lowercase();
        if !s.starts_with("error:"){return}
        self.auth_required|=(s.starts_with("error: [youtube]")||s.starts_with("error: [youtube:"))&&["cookies are no longer valid","cookies have expired","sign in to confirm your age","age-restricted","not a bot","login required","sign in to confirm"].iter().any(|v|s.contains(v));
        self.extractor_failure|=["requested format is not available","no video formats","unable to extract","no formats found","player response"].iter().any(|v|s.contains(v));
    }
}
#[derive(Debug,Clone)]
pub enum Event { Status(String), Progress(f32,String), Log(String), Finished(String,bool), ToolState(Vec<crate::dependencies::ToolStatus>) }
pub type Sender=mpsc::SyncSender<Event>;
pub fn log(tx:&Sender,line:String){let _=tx.try_send(Event::Log(line));}
pub fn send(tx:&Sender,event:Event){let _=tx.send(event);}
pub fn hidden_command(path:&Path)->Command{
    let mut c=Command::new(path);
    #[cfg(windows)] {use std::os::windows::process::CommandExt;c.creation_flags(0x08000000);}
    #[cfg(unix)] {use std::os::unix::process::CommandExt;c.process_group(0);}
    // Avoid loading libraries or configuration from an arbitrary download folder.
    if let Some(dir)=path.parent(){c.current_dir(dir);}
    c
}
fn stop_tree(child:&mut Child){
    #[cfg(windows)] {
        if let Some(root)=std::env::var_os("SystemRoot"){
            let path=PathBuf::from(root).join("System32").join("taskkill.exe");
            let mut k=hidden_command(&path);
            if let Ok(mut p)=k.args(["/PID",&child.id().to_string(),"/T","/F"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn(){
                let until=Instant::now()+Duration::from_secs(3);
                while Instant::now()<until{if p.try_wait().ok().flatten().is_some(){break}thread::sleep(Duration::from_millis(30));}
                let _=p.kill();let _=p.wait();
            }
        }
    }
    #[cfg(unix)] unsafe {libc::kill(-(child.id() as i32),libc::SIGKILL);}
    let _=child.kill();
}
#[derive(Debug)]
pub struct RunResult{pub success:bool,pub cancelled:bool,pub verified:bool,pub outcome:Outcome,pub captured:Vec<String>}
enum Pipe{Line(String),Done}
fn reader<R:Read+Send+'static>(input:R,tx:mpsc::SyncSender<Pipe>){
    thread::spawn(move||{
        let mut r=BufReader::new(input);
        loop{
            let mut line=Vec::new();
            match r.by_ref().take(16384).read_until(b'\n',&mut line){
                Ok(0)|Err(_)=>break,
                Ok(_)=>{let line=String::from_utf8_lossy(&line).trim_end_matches(['\r','\n']).to_string();if tx.send(Pipe::Line(line)).is_err(){return}}
            }
        }
        let _=tx.send(Pipe::Done);
    });
}
pub fn run_process(path:&Path,args:&[String],cancel:&AtomicBool,timeout:Option<Duration>,mut observe:impl FnMut(&str))->io::Result<RunResult>{
    let mut child=hidden_command(path).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).env("PYTHONIOENCODING","utf-8").spawn()?;
    let (tx,rx)=mpsc::sync_channel(256);
    reader(child.stdout.take().unwrap(),tx.clone());reader(child.stderr.take().unwrap(),tx);
    let start=Instant::now();let mut ended=None;let mut done=0;let mut status=None;let mut outcome=Outcome::default();let mut captured=Vec::new();let mut stopped=false;let mut stop_at=None;
    loop{
        for _ in 0..128{
            match rx.try_recv(){
                Ok(Pipe::Line(line))=>{outcome.observe(&line);observe(&line);if captured.len()<4096{captured.push(line)}},
                Ok(Pipe::Done)=>done+=1,
                Err(_)=>break,
            }
        }
        if status.is_none(){match child.try_wait(){Ok(s)=>status=s,Err(e)=>{stop_tree(&mut child);return Err(e)}}}
        if status.is_some()&&ended.is_none(){ended=Some(Instant::now());}
        if !stopped&&status.is_none()&&(cancel.load(Ordering::Acquire)||timeout.is_some_and(|t|start.elapsed()>t)){
            stopped=true;stop_at=Some(Instant::now());stop_tree(&mut child);
        }
        if status.is_some()&&done>=2{break}
        if ended.is_some_and(|t|t.elapsed()>Duration::from_secs(3))||stop_at.is_some_and(|t|t.elapsed()>Duration::from_secs(5)){break}
        thread::sleep(Duration::from_millis(20));
    }
    Ok(RunResult{success:status.is_some_and(|s|s.success())&&!stopped&&done>=2,cancelled:cancel.load(Ordering::Acquire),verified:status.is_some()&&done>=2,outcome,captured})
}
pub fn run_batch(mut r:Request,tx:Sender,cancel:Arc<AtomicBool>){
    let result=(||->Result<(String,bool),String>{
        r.media.validate()?;
        if !r.target.is_absolute(){return Err("Select an absolute download folder.".into())}
        if r.purpose==Purpose::Download{std::fs::create_dir_all(&r.target).map_err(|e|e.to_string())?;}
        if r.purpose==Purpose::TestSignIn&&(!r.batch.current().is_some_and(is_direct_youtube)||r.auth.is_none()){return Err("Choose an authorized sign-in and a direct YouTube link.".into())}
        while let Some(link)=r.batch.current().map(str::to_owned){
            if cancel.load(Ordering::Acquire){break}
            let prefix=if r.batch.total()>1{format!("Video {} of {} — ",r.batch.number().unwrap(),r.batch.total())}else{String::new()};
            send(&tx,Event::Status(format!("{prefix}Connecting to website…")));
            let youtube=is_direct_youtube(&link);
            let mut active_auth=r.purpose==Purpose::TestSignIn;
            let mut clients=vec![if youtube{r.client.clone()}else{"default".into()}];
            if youtube&&r.alternative_clients&&r.purpose==Purpose::Download{for name in ["android_vr","web_embedded","mweb"]{if !clients.iter().any(|c|c==name){clients.push(name.into());}}}
            let mut index=0;
            let success=loop{
                let client=&clients[index];
                let prepared=if active_auth{Some(crate::credentials::Prepared::new(r.auth.as_ref().ok_or("No sign-in selected.")?)?)}else{None};
                let auth=prepared.as_ref().map(|p|&p.auth);
                let args=arguments(&r,&link,auth,client);
                let result=run_process(&r.tools.ytdlp,&args,&cancel,if r.purpose==Purpose::Download{None}else{Some(Duration::from_secs(120))},|line|{
                    // Authenticated logs are suppressed: they may expose local credential paths.
                    if let Some(p)=line.strip_prefix("LINKDROP:"){
                        if let Some(number)=p.trim().split('%').next().and_then(|v|v.trim().parse::<f32>().ok()){let _=tx.try_send(Event::Progress(number.clamp(0.0,100.0),p.trim().to_owned()));}
                    }else if !active_auth{log(&tx,line.to_owned());}
                }).map_err(|e|e.to_string())?;
                if let Some(p)=prepared{p.cleanup()?;}
                if !result.verified{return Err("Process completion could not be verified; batch stopped.".into())}
                if result.cancelled{break false}
                if result.success{break true}
                if youtube&&!active_auth&&!result.outcome.media_started&&result.outcome.auth_required&&r.auth.is_some()&&r.purpose==Purpose::Download{
                    active_auth=true;send(&tx,Event::Status(format!("{prefix}Retrying with saved sign-in…")));continue
                }
                if youtube&&!active_auth&&!result.outcome.auth_required&&!result.outcome.media_started&&result.outcome.extractor_failure&&index+1<clients.len(){index+=1;continue}
                break false
            };
            if cancel.load(Ordering::Acquire){break}
            r.batch.record(success);
            log(&tx,format!("{prefix}{}",if success{"Completed"}else{"Failed"}));
            if r.purpose!=Purpose::Download{return Ok((if success{"Diagnostic complete".into()}else{"Diagnostic failed".into()},success))}
        }
        let ok=r.batch.unfinished()==0&&r.batch.failed().is_empty();
        Ok((if cancel.load(Ordering::Acquire){format!("Cancelled — {}",r.batch.summary())}else{r.batch.summary()},ok))
    })();
    let (message,success)=result.unwrap_or_else(|e|(e,false));send(&tx,Event::Finished(message,success));
}
#[cfg(test)]
mod tests{
    use super::*;
    fn request()->Request{Request{batch:Batch::from_input("https://youtu.be/dQw4w9WgXcQ").unwrap(),target:PathBuf::from("/output"),media:Media::default(),tools:Tools{ytdlp:"yt-dlp".into(),ffmpeg:"/tools/ffmpeg".into(),deno:"/tools/deno".into()},auth:None,alternative_clients:true,diagnostics:false,client:"default".into(),purpose:Purpose::Download}}
    #[test]fn no_auth_for_non_youtube_and_literal_url(){let r=request();let auth=Auth::FirefoxProfile("/private".into());let a=arguments(&r,"https://example.org/a?x=1&z=2",Some(&auth),"web");assert!(!a.iter().any(|v|v=="--cookies-from-browser"||v=="--extractor-args"));assert_eq!(a[a.len()-2],"--");assert_eq!(a.last().unwrap(),"https://example.org/a?x=1&z=2");}
    #[test]fn format_constraints(){let mut m=Media::default();m.audio_codec=AudioCodec::Opus;assert!(m.validate().is_err());m.format=Format::Mkv;assert!(m.validate().is_ok());}
    #[test]fn diagnostic_auth_only(){let mut o=Outcome::default();o.observe("A title says sign in to confirm");assert!(!o.auth_required);o.observe("ERROR: [youtube] sign in to confirm your age");assert!(o.auth_required);}
}
