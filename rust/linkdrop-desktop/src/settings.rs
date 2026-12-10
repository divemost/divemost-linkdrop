// SPDX-License-Identifier: GPL-3.0-or-later
use directories::{BaseDirs, ProjectDirs, UserDirs};
use fs2::FileExt;
use serde::{Deserialize,Serialize};
use std::{fs::{self,File,OpenOptions},io::{self,Write},path::PathBuf};
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme:String,pub folder:String,pub sign_in:String,pub credential_path:String,
    pub client:String,pub alternative_clients:bool,pub diagnostics:bool,pub video_codec:String,pub audio_codec:String,
    pub setup_complete:bool,
}
impl Default for Settings {
    fn default()->Self{
        Self{theme:"System".into(),folder:UserDirs::new().and_then(|d|d.download_dir().map(|p|p.to_string_lossy().into_owned())).or_else(||BaseDirs::new().map(|d|d.home_dir().join("Downloads").to_string_lossy().into_owned())).unwrap_or_default(),sign_in:"No sign-in fallback".into(),credential_path:String::new(),client:"Automatic".into(),alternative_clients:true,diagnostics:false,video_codec:"Automatic".into(),audio_codec:"Automatic".into(),setup_complete:false}
    }
}
fn dir()->io::Result<PathBuf>{
    let d=ProjectDirs::from("net","Divemost","Linkdrop Rust").ok_or_else(||io::Error::other("User configuration directory unavailable"))?.config_dir().to_owned();
    fs::create_dir_all(&d)?;Ok(d)
}
pub fn load()->Settings{
    dir().ok().and_then(|d|fs::read(d.join("settings.json")).ok()).and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub fn save(s:&Settings)->io::Result<()>{
    let d=dir()?;let tmp=d.join("settings.tmp");let dest=d.join("settings.json");
    let mut f=OpenOptions::new().write(true).create(true).truncate(true).open(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(s).map_err(io::Error::other)?)?;f.sync_all()?;drop(f);
    // On Windows rename cannot replace an existing file. Preserve the previous
    // file until the new contents are flushed; restore it on replacement failure.
    let backup=d.join("settings.bak");
    if dest.exists(){let _=fs::remove_file(&backup);fs::rename(&dest,&backup)?;}
    if let Err(e)=fs::rename(&tmp,&dest){if backup.exists(){let _=fs::rename(&backup,&dest);}return Err(e)}
    let _=fs::remove_file(backup);Ok(())
}
pub fn instance_lock()->io::Result<File>{
    let f=OpenOptions::new().read(true).write(true).create(true).truncate(false).open(dir()?.join("instance.lock"))?;
    FileExt::try_lock_exclusive(&f)?;Ok(f)
}
