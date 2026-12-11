// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(all(windows,not(debug_assertions)),windows_subsystem="windows")]
mod settings;
#[cfg(target_os = "linux")]
mod linux_theme;
use iced::{alignment::Horizontal,clipboard,theme,window,Color,Element,Length,Size,Subscription,Task,Theme};
use iced::widget::{button,checkbox,column,container,space,image,pick_list,progress_bar,row,scrollable,text,text_input,Column};
use linkdrop_core::{Batch,engine::{self,AudioCodec,Auth,Content,Event,Format,Media,Purpose,Request,VideoCodec},dependencies::{self,ToolStatus}};
use std::{collections::VecDeque,path::PathBuf,sync::{atomic::{AtomicBool,Ordering},mpsc,Arc},thread,time::{Duration,Instant}};
use settings::Settings;

// Original settings artwork, embedded at compile time.
const GEAR_DARK: &[u8] = include_bytes!("../assets/gear-dark.png");

const GEAR_LIGHT: &[u8] = include_bytes!("../assets/gear-light.png");

const VERSION:&str=env!("CARGO_PKG_VERSION");
const CONTENT:&[&str]=&["Video + audio","Video only","Audio only"];
const VIDEO:&[&str]=&["MP4","MKV"];
const AUDIO:&[&str]=&["MP3","M4A","Opus","FLAC","WAV","Original audio"];
const RESOLUTION:&[&str]=&["Best available","2160p (4K)","1440p","1080p","720p","480p","360p"];
const BITRATE:&[&str]=&["Best (variable)","320 kbps","192 kbps","128 kbps"];
const THEME:&[&str]=&["System","Light","Dark"];
const SIGNIN:&[&str]=&["No sign-in fallback","Use an exported cookie file","Use my browser"];
const CLIENTS:&[&str]=&["Automatic","Android VR","Embedded web","Mobile web","Web","TV","iOS","Android"];
const VC:&[&str]=&["Automatic","H.264 / AVC (widely compatible)","VP9","AV1"];
const AC:&[&str]=&["Automatic","AAC","Opus"];
const RELEASES:&str="https://github.com/divemost/divemost-linkdrop/releases";
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Page { Main, Settings, Dependencies }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Kind { Scan, Media, Update }
struct Worker { kind:Kind, rx:mpsc::Receiver<Event>, cancel:Arc<AtomicBool>, started:Instant }
#[derive(Clone,Debug)]
enum Message {
    Tick,
    #[cfg(not(target_os = "linux"))]
    SystemTheme(theme::Mode),
    #[cfg(target_os = "linux")]
    PollSystemTheme,
    #[cfg(target_os = "linux")]
    LinuxSystemTheme(Option<bool>),
    CloseRequested(window::Id), Links(String), Paste, Pasted(Option<String>), Content(String), Format(String), Quality(String),
    Folder(String), Browse, PickFolder(Option<PathBuf>), Start, Cancel, ToggleDetails,
    ShowSettings, Tab(usize), Theme(String), SignIn(String), Credential(String), BrowseCredential, PickCredential(Option<PathBuf>),
    Client(String), Alternative(bool), Diagnostics(bool), VideoCodec(String), AudioCodec(String),
    Save, Back, Inspect, Test, Dependencies, Check, ReleasePage, DependencyLink(&'static str), UpgradeDependency(usize), ApproveDependency(usize), ApproveManager,
}
struct App {
    _lock:Arc<std::fs::File>, settings:Settings, draft:Settings, page:Page, tab:usize,
    links:String, content:String, format:String, quality:String, folder:String,
    rows:Vec<ToolStatus>, worker:Option<Worker>, details:bool, log:VecDeque<String>,
    status:String, detail:String, progress:f32, dependency_log:VecDeque<String>, dependency_status:String,
    dependency_detail:String, dependency_progress:f32, close_after:Option<window::Id>, system_dark:bool,
    logo:image::Handle, manager_approval:Option<linkdrop_core::trust::Identity>,
    #[cfg(target_os = "linux")]
    theme_query_pending:bool,
}
fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn options(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn selector<'a>(
    items: &[&str],
    selected: &str,
    on_select: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    pick_list(options(items), Some(selected.to_owned()), on_select)
        .width(Length::Fill)
        .padding(8)
        .into()
}

fn action<'a>(label: &str, message: Option<Message>, primary: bool) -> Element<'a, Message> {
    let control = button(text(label.to_owned()).align_x(Horizontal::Center))
        .width(Length::Fill)
        .padding([9, 12])
        .style(if primary { button::primary } else { button::secondary });
    match message {
        Some(message) => control.on_press(message).into(),
        None => control.into(),
    }
}

fn fixed_action<'a>(
    label: &str,
    message: Option<Message>,
    primary: bool,
    width: f32,
) -> Element<'a, Message> {
    container(action(label, message, primary)).width(width).into()
}

fn setting_row<'a>(
    title: &str,
    description: &str,
    control: Element<'a, Message>,
    muted: Color,
) -> Element<'a, Message> {
    row![
        column![
            text(title.to_owned()).size(15),
            text(description.to_owned()).size(13).color(muted)
        ]
        .spacing(4)
        .width(Length::Fill),
        container(control).width(235)
    ]
    .spacing(24)
    .align_y(iced::Alignment::Center)
    .padding([10, 0])
    .into()
}

fn field<'a>(label: &str, control: Element<'a, Message>) -> Element<'a, Message> {
    column![text(label.to_owned()).size(13), control]
        .spacing(5)
        .width(Length::Fill)
        .into()
}

impl App {
    fn new(lock:Arc<std::fs::File>,settings:Settings)->Self{
        let first=!settings.setup_complete;
        let mut a=Self{_lock:lock,folder:settings.folder.clone(),draft:settings.clone(),settings,page:if first{Page::Dependencies}else{Page::Main},tab:0,
            links:String::new(),content:CONTENT[0].into(),format:VIDEO[0].into(),quality:RESOLUTION[0].into(),rows:dependencies::empty(),worker:None,details:false,
            log:VecDeque::new(),status:"Checking required tools…".into(),detail:String::new(),progress:0.,dependency_log:VecDeque::new(),dependency_status:"Checking dependencies…".into(),dependency_detail:String::new(),dependency_progress:0.,close_after:None,
            manager_approval:None,system_dark:false,
            #[cfg(target_os = "linux")]
            theme_query_pending:false,
            logo:image::Handle::from_bytes(include_bytes!("../../../Linkdrop.png").as_slice())};
        a.scan();a
    }
    fn dark(&self)->bool{match self.settings.theme.as_str(){"Light"=>false,"Dark"=>true,_=>self.system_dark}}
    fn muted(&self)->Color{rgb(if self.dark(){0xbecece}else{0x455759})}
    fn theme(&self)->Theme{
        let dark=self.dark();
        Theme::custom("Linkdrop",theme::Palette{background:rgb(if dark{0x161c1e}else{0xf6f9f8}),text:rgb(if dark{0xebf2f1}else{0x19292b}),primary:rgb(if dark{0x60d8c5}else{0x00645b}),success:rgb(if dark{0x60d8c5}else{0x00645b}),warning:rgb(if dark{0xe5bc72}else{0x805800}),danger:rgb(if dark{0xff9f9f}else{0xb42318})})
    }
    fn subscription(&self)->Subscription<Message>{
        let mut subscriptions=vec![iced::time::every(Duration::from_millis(if self.worker.is_some(){80}else{500})).map(|_|Message::Tick),window::close_requests().map(Message::CloseRequested)];
        #[cfg(not(target_os = "linux"))]
        subscriptions.push(iced::system::theme_changes().map(Message::SystemTheme));
        #[cfg(target_os = "linux")]
        if self.settings.theme=="System"{
            subscriptions.push(iced::time::every(Duration::from_secs(5)).map(|_|Message::PollSystemTheme));
        }
        Subscription::batch(subscriptions)
    }
    fn initial_theme(&mut self)->Task<Message>{
        #[cfg(not(target_os = "linux"))]
        {iced::system::theme().map(Message::SystemTheme)}
        #[cfg(target_os = "linux")]
        {self.poll_linux_theme()}
    }
    #[cfg(target_os = "linux")]
    fn poll_linux_theme(&mut self)->Task<Message>{
        if self.settings.theme!="System"||self.theme_query_pending{return Task::none()}
        self.theme_query_pending=true;
        Task::perform(linux_theme::query(),Message::LinuxSystemTheme)
    }
    fn busy(&self)->bool{self.worker.is_some()}
    fn updating(&self)->bool{self.worker.as_ref().is_some_and(|w|w.kind==Kind::Update)}
    fn downloading(&self)->bool{self.worker.as_ref().is_some_and(|w|w.kind==Kind::Media)}
    fn ready(&self)->bool{dependencies::tools(&self.rows).is_some()}
    fn launch(&mut self,kind:Kind,run:impl FnOnce(engine::Sender,Arc<AtomicBool>)+Send+'static){
        if self.busy(){return}
        let (tx,rx)=mpsc::sync_channel(1024);
        let cancel=Arc::new(AtomicBool::new(false));
        let flag=cancel.clone();
        self.worker=Some(Worker{kind,rx,cancel,started:Instant::now()});
        thread::spawn(move||run(tx,flag));
    }
    fn scan(&mut self){
        if self.busy(){return}
        self.dependency_status="Checking dependencies…".into();self.dependency_progress=0.;self.dependency_detail.clear();self.dependency_log.clear();self.rows=dependencies::empty();self.manager_approval=None;
        self.launch(Kind::Scan,dependencies::scan);
    }
    fn approve_executables(&mut self,ids:Vec<linkdrop_core::trust::Identity>){
        if self.busy()||ids.is_empty(){return}
        let mut description=String::from("Approve these exact executable files only if you recognize their installation source. They will run with your user permissions. Linkdrop checks their SHA-256 identity, not their publisher signature. Changed files require approval again.\n\n");
        for id in &ids{
            description.push_str(&format!("Selected: {}\nResolved: {}\nSHA-256: {}\n\n",id.path.display(),id.resolved.display(),id.sha256));
        }
        let answer=rfd::MessageDialog::new().set_title("Approve dependency executable").set_description(description).set_buttons(rfd::MessageButtons::YesNo).show();
        if answer!=rfd::MessageDialogResult::Yes{return}
        match linkdrop_core::trust::approve(&ids){
            Ok(())=>self.scan(),
            Err(_)=>self.dependency_detail="Executable identity changed or approval could not be saved. Check again.".into()
        }
    }
    fn upgrade_dependency(&mut self,index:usize){
        if self.busy(){return}
        let Some(tool)=self.rows.get(index)else{return};
        if tool.update!=linkdrop_core::package_updates::Update::Available{return}
        let Some(package)=tool.package.clone()else{return};
        let answer=rfd::MessageDialog::new()
            .set_title("Update dependency")
            .set_description(format!("Update {} using {}? The package manager may update required dependencies or request authorization. Linkdrop will wait for it to finish.",tool.name,package.manager.name()))
            .set_buttons(rfd::MessageButtons::YesNo).show();
        if answer!=rfd::MessageDialogResult::Yes{return}
        self.dependency_status="Preparing package update…".into();
        self.dependency_log.clear();self.dependency_detail.clear();self.dependency_progress=0.;
        self.launch(Kind::Update,move|tx,_|dependencies::upgrade(tx,index,package));
    }
    fn auth(&self)->Option<Auth>{
        if self.settings.credential_path.is_empty(){return None}
        let path=PathBuf::from(&self.settings.credential_path);
        match self.settings.sign_in.as_str(){ "Use an exported cookie file"=>Some(Auth::CookieFile(path)), "Use my browser"=>Some(Auth::FirefoxProfile(path)), _=>None }
    }
    fn media(&self)->Media{
        let content=match self.content.as_str(){"Video only"=>Content::VideoOnly,"Audio only"=>Content::AudioOnly,_=>Content::VideoAudio};
        let format=match self.format.as_str(){"MKV"=>Format::Mkv,"MP3"=>Format::Mp3,"M4A"=>Format::M4a,"Opus"=>Format::Opus,"FLAC"=>Format::Flac,"WAV"=>Format::Wav,"Original audio"=>Format::Original,_=>Format::Mp4};
        let number=self.quality.split_whitespace().next().unwrap_or("").trim_end_matches('p').parse::<u16>().ok();
        Media{content,format,resolution:if content==Content::AudioOnly{None}else{number},bitrate:if content==Content::AudioOnly{number}else{None},
            video_codec:match self.settings.video_codec.as_str(){"H.264 / AVC (widely compatible)"=>VideoCodec::Avc,"VP9"=>VideoCodec::Vp9,"AV1"=>VideoCodec::Av1,_=>VideoCodec::Auto},
            audio_codec:match self.settings.audio_codec.as_str(){"AAC"=>AudioCodec::Aac,"Opus"=>AudioCodec::Opus,_=>AudioCodec::Auto}}
    }
    fn qualities(&self)->&'static[&'static str]{if self.content=="Audio only"{if ["Original audio","FLAC","WAV"].contains(&self.format.as_str()){&["Source quality"]}else{BITRATE}}else{RESOLUTION}}
    fn formats(&self)->&'static[&'static str]{if self.content=="Audio only"{AUDIO}else{VIDEO}}
    fn start(&mut self,purpose:Purpose){
        if self.busy(){return}
        let Some(tools)=dependencies::tools(&self.rows)else{self.status="Required dependencies need attention".into();return};
        let batch=match Batch::from_input(&self.links){Ok(b)=>b,Err(e)=>{self.status="Invalid video links".into();self.detail=format!("{e:?} — use HTTP or HTTPS links.");return}};
        let media=self.media();if let Err(e)=media.validate(){self.status="Invalid download settings".into();self.detail=e;return}
        let client=match self.settings.client.as_str(){"Android VR"=>"android_vr","Embedded web"=>"web_embedded","Mobile web"=>"mweb","Web"=>"web","TV"=>"tv","iOS"=>"ios","Android"=>"android",_=>"default"}.into();
        let request=Request{batch,target:PathBuf::from(&self.folder),media,tools,auth:self.auth(),alternative_clients:self.settings.alternative_clients,diagnostics:self.settings.diagnostics,client,purpose};
        self.log.clear();self.detail.clear();self.progress=0.;self.page=Page::Main;self.details=purpose!=Purpose::Download;self.status="Connecting…".into();
        self.settings.folder=self.folder.clone();if let Err(e)=settings::save(&self.settings){self.detail=format!("Could not save folder: {e}");}
        self.launch(Kind::Media,move|tx,flag|engine::run_batch(request,tx,flag));
    }
    fn cancel(&mut self){if self.updating(){return}if let Some(w)=&self.worker{w.cancel.store(true,Ordering::Release);if w.kind==Kind::Media{self.status="Cancelling…".into()}else{self.dependency_status="Cancelling…".into()}}}
    fn save_draft(&mut self)->bool{
        if self.draft.sign_in=="No sign-in fallback"{self.draft.credential_path.clear()}
        if self.draft.sign_in!="No sign-in fallback"&&(!PathBuf::from(&self.draft.credential_path).is_absolute()||
            (self.draft.sign_in=="Use my browser"&&!PathBuf::from(&self.draft.credential_path).join("cookies.sqlite").is_file())||
            (self.draft.sign_in=="Use an exported cookie file"&&!PathBuf::from(&self.draft.credential_path).is_file())){
            self.detail="Select a valid cookie file or browser profile.".into();return false
        }
        let mut s=self.draft.clone();s.folder=self.folder.clone();s.setup_complete=self.settings.setup_complete;
        match settings::save(&s){Ok(())=>{self.settings=s;self.detail.clear();true},Err(e)=>{self.detail=format!("Could not save settings: {e}");false}}
    }
    fn finish(&mut self,kind:Kind,msg:String,ok:bool){
        if kind==Kind::Media{self.status=if ok{"Download / diagnostic complete"}else{"Operation finished"}.into();self.detail=msg;self.progress=if ok{100.}else{0.};if !ok{self.details=true};return}
        self.dependency_status=msg;self.dependency_progress=if ok{100.}else{0.};self.dependency_detail.clear();
        let ready=self.ready();
        if ready&&ok&&!self.settings.setup_complete {
            self.settings.setup_complete=true;
            if let Err(e)=settings::save(&self.settings){self.settings.setup_complete=false;self.dependency_status=format!("Setup verified but could not save completion: {e}");}
            else{self.page=Page::Main;}
        }
        self.status=if ready{"Ready to download"}else{"Required dependencies need attention"}.into();
        if !ready{self.detail="Open Settings > General > Manage dependencies.".into();}else if self.detail=="Open Settings > General > Manage dependencies."{self.detail.clear();}

    }
    fn tick(&mut self)->Task<Message>{
        let mut events=Vec::new();let mut disconnected=false;let mut kind=None;
        if let Some(w)=&self.worker{
            kind=Some(w.kind);
            for _ in 0..256{match w.rx.try_recv(){Ok(e)=>events.push(e),Err(mpsc::TryRecvError::Disconnected)=>{disconnected=true;break},Err(_)=>break}}
        }
        for event in events{
            let dep=kind!=Some(Kind::Media);
            match event{
                Event::Log(line)=>{let log=if dep{&mut self.dependency_log}else{&mut self.log};if log.len()==350{log.pop_front();}log.push_back(line);},
                Event::Status(s)=>{if dep{self.dependency_status=s;self.dependency_progress=0.;self.dependency_detail.clear()}else{self.status=s;self.progress=0.;self.detail.clear()}},
                Event::Progress(p,d)=>{if dep{self.dependency_progress=p;self.dependency_detail=d}else{self.status="Downloading…".into();self.progress=p;self.detail=d}},
                Event::ToolState(rows)=>self.rows=rows,
                Event::ManagerApproval(id)=>self.manager_approval=id,
                Event::Finished(s,ok)=>{self.worker=None;if let Some(k)=kind{self.finish(k,s,ok)}}
            }
        }
        if disconnected&&self.worker.is_some(){
            self.worker=None;
            if let Some(k)=kind{
                if k==Kind::Update{self.rows=dependencies::empty();self.manager_approval=None;}
                self.finish(k,"Worker exited without a verified result. Restart Linkdrop before retrying an update.".into(),false)
            }
        }
        if self.worker.is_none(){if let Some(id)=self.close_after.take(){return window::close(id)}}
        Task::none()
    }
    fn update(&mut self,m:Message)->Task<Message>{
        match m{
            Message::Tick=>return self.tick(),
            #[cfg(not(target_os = "linux"))]
            Message::SystemTheme(mode)=>self.system_dark=matches!(mode,theme::Mode::Dark),
            #[cfg(target_os = "linux")]
            Message::PollSystemTheme=>return self.poll_linux_theme(),
            #[cfg(target_os = "linux")]
            Message::LinuxSystemTheme(value)=>{
                self.theme_query_pending=false;
                if let Some(dark)=value{self.system_dark=dark;}
            },
            Message::CloseRequested(id)=>{if self.busy(){self.close_after=Some(id);if self.updating(){self.dependency_detail="Linkdrop will close after the package manager finishes.".into();}else{self.cancel()}}else{return window::close(id)}},
            Message::Links(s)=>self.links=s,Message::Paste=>return clipboard::read().map(Message::Pasted),
            Message::Pasted(s)=>{if let Some(s)=s{self.links=s.trim().replace("\r\n",",").replace(['\r','\n'],",");}},
            Message::Content(s)=>{self.content=s;self.format=self.formats()[0].into();self.quality=self.qualities()[0].into();},
            Message::Format(s)=>{self.format=s;self.quality=self.qualities()[0].into();},Message::Quality(s)=>self.quality=s,
            Message::Folder(s)=>self.folder=s,
            Message::Browse=>return Task::perform(async{rfd::AsyncFileDialog::new().pick_folder().await.map(|p|p.path().to_owned())},Message::PickFolder),
            Message::PickFolder(p)=>{if let Some(p)=p{self.folder=p.to_string_lossy().into_owned();}},
            Message::Start=>self.start(Purpose::Download),Message::Cancel=>self.cancel(),Message::ToggleDetails=>self.details=!self.details,
            Message::ShowSettings=>{if !self.downloading(){self.draft=self.settings.clone();self.tab=0;self.page=Page::Settings;self.detail.clear();}},
            Message::Tab(i)=>{self.tab=i;self.detail.clear();},
            Message::Theme(s)=>self.draft.theme=s,Message::SignIn(s)=>{if self.draft.sign_in!=s{self.draft.credential_path.clear();}self.draft.sign_in=s;},
            Message::Credential(s)=>self.draft.credential_path=s,
            Message::BrowseCredential=>{let folder=self.draft.sign_in=="Use my browser";return Task::perform(async move{let dialog=rfd::AsyncFileDialog::new();if folder{dialog.pick_folder().await.map(|p|p.path().to_owned())}else{dialog.add_filter("Cookie files",&["txt"]).pick_file().await.map(|p|p.path().to_owned())}},Message::PickCredential)},
            Message::PickCredential(p)=>{if let Some(p)=p{self.draft.credential_path=p.to_string_lossy().into_owned()}},
            Message::Client(s)=>self.draft.client=s,Message::Alternative(v)=>self.draft.alternative_clients=v,Message::Diagnostics(v)=>self.draft.diagnostics=v,
            Message::VideoCodec(s)=>self.draft.video_codec=s,Message::AudioCodec(s)=>self.draft.audio_codec=s,
            Message::Save=>{if self.save_draft(){self.page=Page::Main;}},
            Message::Back=>{if self.page==Page::Dependencies{if self.settings.setup_complete&&!self.busy(){self.page=Page::Settings;}}else{self.page=Page::Main;self.detail.clear();}},
            Message::Inspect=>{if self.save_draft(){self.start(Purpose::Inspect);}},Message::Test=>{if self.save_draft(){self.start(Purpose::TestSignIn);}},
            Message::Dependencies=>{self.page=Page::Dependencies;self.scan()},
            Message::Check=>self.scan(),
            Message::UpgradeDependency(index)=>self.upgrade_dependency(index),
            Message::ApproveDependency(index)=>{if let Some(row)=self.rows.get(index){self.approve_executables(row.approval.clone());}},
            Message::ApproveManager=>{if let Some(id)=self.manager_approval.clone(){self.approve_executables(vec![id]);}},
            Message::DependencyLink(url)=>{if let Err(e)=open::that(url){self.dependency_detail=format!("Could not open GitHub: {e}");}},
            Message::ReleasePage=>{if let Err(e)=open::that(RELEASES){self.detail=format!("Could not open GitHub: {e}");}}
        }
        Task::none()
    }
    fn view(&self)->Element<'_,Message>{
        let body=match self.page{Page::Main=>self.main_page(),Page::Settings=>self.settings_page(),Page::Dependencies=>self.dependency_page()};
        // Same centered width cap and compact form as the Windows reference.
        container(scrollable(container(body).padding([22,26]).width(Length::Fill).max_width(880)).width(Length::Fill)).width(Length::Fill).height(Length::Fill).align_x(Horizontal::Center).into()
    }
    fn main_page(&self)->Element<'_,Message>{
        let busy=self.downloading();let ready=self.ready()&&!self.busy();
        let icon=image(image::Handle::from_bytes(if self.dark(){GEAR_DARK}else{GEAR_LIGHT})).width(20).height(20);
        let gear_btn=button(icon).padding(7).style(button::secondary);
        let gear_btn=if busy{gear_btn}else{gear_btn.on_press(Message::ShowSettings)};
        let title=row![image(self.logo.clone()).width(46).height(46),text("Linkdrop").size(30),space::horizontal(),gear_btn].spacing(12).align_y(iced::Alignment::Center);
        let mut url=text_input("Paste video links",&self.links).padding(8);let mut folder=text_input("Select a folder",&self.folder).padding(8);
        if !busy{url=url.on_input(Message::Links);if ready{url=url.on_submit(Message::Start)}folder=folder.on_input(Message::Folder)}
        let fields=row![
            field("Content",selector(CONTENT,&self.content,Message::Content)),
            field("Format",selector(self.formats(),&self.format,Message::Format)),
            field(if self.content=="Audio only"{"Encoding quality"}else{"Maximum resolution"},selector(self.qualities(),&self.quality,Message::Quality))
        ].spacing(12);
        // Freeze format changes while downloading by rendering the selected values.
        let fields:Element<'_,Message>=if busy{row![field("Content",text(&self.content).into()),field("Format",text(&self.format).into()),field("Quality",text(&self.quality).into())].spacing(12).into()}else{fields.into()};
        let mut layout=column![title,text("Save video or audio from supported websites. YouTube sign-in is optional.").size(13).color(self.muted()),
            text("Video links (separate with commas)").size(15),
            row![url,fixed_action("Paste",(!busy).then_some(Message::Paste),false,86.)].spacing(10),
            text("Download settings").size(15),fields,
            text("Save to").size(15),row![folder,fixed_action("Browse…",(!busy).then_some(Message::Browse),false,106.)].spacing(10),
            button(text(if self.details{"⌄  Download details"}else{"›  Download details"}).size(14)).on_press(Message::ToggleDetails).style(button::text).padding([6,0])
        ].spacing(10);
        if self.details{layout=layout.push(container(scrollable(text(self.log.iter().cloned().collect::<Vec<_>>().join("\n")).size(12)).height(190)).padding(8).style(container::rounded_box));}
        let progress=progress_bar(0.0..=100.0,self.progress).girth(8);
        layout=layout.push(text(&self.status).size(15)).push(row![progress,fixed_action("Cancel",busy.then_some(Message::Cancel),false,98.),fixed_action("Download",ready.then_some(Message::Start),true,140.)].spacing(12).align_y(iced::Alignment::Center));
        if !self.detail.is_empty(){layout=layout.push(text(&self.detail).size(13).color(self.muted()));}
        layout.into()
    }
    fn settings_page(&self)->Element<'_,Message>{
        let muted=self.muted();let mut content=Column::new().spacing(10);
        match self.tab{
            0=>{
                let dep_status:String=if self.busy(){"Checking dependencies…".into()}else if !self.ready(){"Required dependencies need attention".into()}else{"Required executables verified".into()};
                content=content.push(setting_row("Appearance","Choose the colour theme.",selector(THEME,&self.draft.theme,Message::Theme),muted));
                content=content.push(setting_row("Dependencies",&dep_status,action("Manage dependencies…",(!self.busy()).then_some(Message::Dependencies),false),muted));
                content=content.push(setting_row("Linkdrop updates",&format!("{VERSION} — Rust {} preview",if cfg!(windows){"Windows"}else if cfg!(target_os="linux"){"Linux"}else{"macOS"}),action("View GitHub releases…",Some(Message::ReleasePage),false),muted));
            }
            1=>{
                content=content.push(text("Linkdrop tries every download anonymously first. Save a sign-in method only for direct YouTube videos that require your account.").size(14));
                content=content.push(setting_row("Sign-in method","Optional and explicitly authorized.",selector(SIGNIN,&self.draft.sign_in,Message::SignIn),muted));
                if self.draft.sign_in!="No sign-in fallback"{
                    content=content.push(text(if self.draft.sign_in=="Use my browser"{"Firefox / LibreWolf profile (default browser context)"}else{"Exported YouTube Netscape cookie file"}).size(14));
                    content=content.push(row![text_input("Select a private file or profile",&self.draft.credential_path).on_input(Message::Credential).padding(8),fixed_action("Browse…",Some(Message::BrowseCredential),false,105.)].spacing(10));
                    content=content.push(text("Saving authorizes future direct YouTube retries with this method. Do not share cookie files or use another person's browser profile.").size(13).color(muted));
                    content=content.push(fixed_action("Save and test connection",(!self.busy()&&self.ready()).then_some(Message::Test),false,235.));
                }
            }
            _=>{
                content=content.push(text("Leave these settings unchanged unless troubleshooting a failed download.").size(14));
                content=content.push(setting_row("Player client","YouTube extraction only.",selector(CLIENTS,&self.draft.client,Message::Client),muted));
                content=content.push(checkbox(self.draft.alternative_clients).label("Retry with alternative clients").on_toggle(Message::Alternative));
                content=content.push(checkbox(self.draft.diagnostics).label("Detailed diagnostics (anonymous attempts only)").on_toggle(Message::Diagnostics));
                content=content.push(setting_row("Video codec","Source codec preference.",selector(VC,&self.draft.video_codec,Message::VideoCodec),muted));
                content=content.push(setting_row("Audio codec","Source codec preference.",selector(AC,&self.draft.audio_codec,Message::AudioCodec),muted));
                content=content.push(text("Choose MKV for VP9 / Opus video. Original audio avoids conversion.").size(13).color(muted));
                content=content.push(fixed_action("Inspect available formats",(!self.busy()&&self.ready()).then_some(Message::Inspect),false,235.));
            }
        }
        let tabs=row![fixed_action("General",Some(Message::Tab(0)),self.tab==0,125.),fixed_action("YouTube sign-in",Some(Message::Tab(1)),self.tab==1,155.),fixed_action("Advanced",Some(Message::Tab(2)),self.tab==2,125.)].spacing(8);
        let mut page=column![text("Settings").size(25),tabs,content].spacing(15);
        if !self.detail.is_empty(){page=page.push(text(&self.detail).color(muted).size(13))}
        page.push(row![space::horizontal(),fixed_action("Cancel",Some(Message::Back),false,100.),fixed_action("Save",Some(Message::Save),true,130.)].spacing(10)).into()
    }
    fn dependency_page(&self)->Element<'_,Message>{
        let mut rows=Column::new().spacing(12);
        for (index,t) in self.rows.iter().enumerate(){
            let url=match t.id{
                "yt-dlp"=>"https://github.com/yt-dlp/yt-dlp",
                "ffmpeg"=>"https://github.com/FFmpeg/FFmpeg",
                "deno"=>"https://github.com/denoland/deno",
                _=>continue,
            };
            let status_color=if t.usable{rgb(if self.dark(){0x60d8c5}else{0x00645b})}else{self.muted()};
            let mut info=column![
                row![text(t.name).size(16),text(&t.version).size(12).color(self.muted())].spacing(8).align_y(iced::Alignment::Center),
                text(&t.status).size(13).color(status_color)
            ].spacing(3).width(Length::Fill);
            if let Some(path)=&t.path{info=info.push(text(path.display().to_string()).size(11).color(self.muted()));}
            let mut controls=row![];
            if !t.approval.is_empty(){controls=controls.push(fixed_action("Approve…",(!self.busy()).then_some(Message::ApproveDependency(index)),false,110.));}
            if t.package.is_some(){
                controls=controls.push(fixed_action("Update",(!self.busy()&&t.update==linkdrop_core::package_updates::Update::Available).then_some(Message::UpgradeDependency(index)),false,90.));
            }
            controls=controls.push(fixed_action("GitHub ↗",Some(Message::DependencyLink(url)),false,110.));
            rows=rows.push(row![info,controls.spacing(8)].spacing(16).align_y(iced::Alignment::Center));
        }
        if let Some(id)=&self.manager_approval{
            let info=column![text("Optional package manager").size(15),text(id.path.display().to_string()).size(11).color(self.muted()),text("Approve to enable package-manager update checks.").size(13).color(self.muted())].spacing(3).width(Length::Fill);
            rows=rows.push(row![info,fixed_action("Approve…",(!self.busy()).then_some(Message::ApproveManager),false,110.)].spacing(16).align_y(iced::Alignment::Center));
        }
        let elapsed=self.worker.as_ref().map(|w|w.started.elapsed().as_secs());
        let stats=match elapsed{Some(v)=>format!("{}{}Elapsed {:02}:{:02}",self.dependency_detail,if self.dependency_detail.is_empty(){""}else{" · "},v/60,v%60),None=>self.dependency_detail.clone()};
        let stalled=self.updating()&&elapsed.is_some_and(|v|v>=300);
        let first=!self.settings.setup_complete;
        let instructions=if cfg!(windows){"WinGet packages can be updated here when ownership is verified."}else{"Homebrew packages can be updated here when ownership is verified."};
        let mut page=column![text(if first{"Dependency setup"}else{"Manage dependencies"}).size(25),
            text("Linkdrop reuses installed tools. Approve recognized executables before first use or after replacement. Install missing tools yourself.").size(13).color(self.muted()),
            text(instructions).size(13).color(self.muted()),rows,
            text("Dependency details").size(15),container(scrollable(text(self.dependency_log.iter().cloned().collect::<Vec<_>>().join("\n")).size(12)).height(150)).padding(8).style(container::rounded_box),
            text(&self.dependency_status).size(15),progress_bar(0.0..=100.0,self.dependency_progress).girth(8)].spacing(12);
        if !stats.is_empty(){page=page.push(text(stats).size(13).color(self.muted()));}
        if stalled{page=page.push(text("Still waiting for the package manager. Check for installer or authorization prompts. Do not start another update or force-close the installer.").size(13).color(self.muted()));}
        page.push(row![fixed_action("Check again",(!self.busy()).then_some(Message::Check),true,116.),space::horizontal(),fixed_action(if self.updating(){"Updating…"}else if self.busy(){"Cancel"}else{"Back"},if self.updating(){None}else if self.busy(){Some(Message::Cancel)}else{(!first).then_some(Message::Back)},false,100.)].spacing(8)).into()
    }
}
fn main()->iced::Result {
    if !matches!(linkdrop_core::unprivileged_session(),Ok(true)){
        let _=rfd::MessageDialog::new().set_title("Linkdrop").set_description("Run Linkdrop as a normal user, not as administrator or root. This protects your system when external dependencies are executed.").show();return Ok(())
    }
    let lock=match settings::instance_lock(){Ok(f)=>f,Err(_)=>{let _=rfd::MessageDialog::new().set_title("Linkdrop").set_description("Linkdrop is already running, or its settings directory is unavailable.").show();return Ok(())}};
    match dependencies::package_recovery_required(){
        Ok(false)=>{},
        Ok(true)=>{
            let answer=rfd::MessageDialog::new().set_title("Unverified package update")
                .set_description("An earlier package update may have been interrupted. Check that WinGet or Homebrew and all installers have finished, and repair the installation if necessary. Only confirm when no related transaction is still running. Linkdrop will then recheck dependencies; it will not retry the update automatically.")
                .set_buttons(rfd::MessageButtons::YesNo).show();
            if answer!=rfd::MessageDialogResult::Yes{return Ok(())}
            if dependencies::acknowledge_package_recovery().is_err(){
                let _=rfd::MessageDialog::new().set_title("Linkdrop").set_description("Could not clear the package recovery marker. No dependency commands will be run.").show();return Ok(())
            }
        },
        Err(_)=>{
            let _=rfd::MessageDialog::new().set_title("Linkdrop").set_description("Could not verify package recovery state. No dependency commands will be run.").show();return Ok(())
        },
    }
    if let Err(e)=linkdrop_core::cleanup_credential_sessions(){
        let _=rfd::MessageDialog::new().set_title("Linkdrop").set_description(format!("Credential session cleanup failed: {e}")).show();return Ok(())
    }
    let settings=match settings::load(){Ok(s)=>s,Err(_)=>{
        let _=rfd::MessageDialog::new().set_title("Linkdrop").set_description("Settings could not be read and no valid backup is available. The original files have been preserved. Repair or move the settings files before restarting.").show();return Ok(())
    }};
    let lock=Arc::new(lock);
    iced::application(move||{
        let mut app=App::new(lock.clone(),settings.clone());
        let task=app.initial_theme();
        (app,task)
    },App::update,App::view)
        .title(concat!("Linkdrop ", env!("CARGO_PKG_VERSION")))
        .theme(App::theme).subscription(App::subscription)
        .window(window::Settings{size:Size::new(840.,540.),min_size:Some(Size::new(700.,480.)),exit_on_close_request:false,..Default::default()})
        .run()
}
