use super::*;
use std::os::unix::fs::DirBuilderExt;

pub(super) fn check_device(device:&str)->Result<(),String>{
 match device {"cpu"|"gpu"|"ane"=>Ok(()),_=>Err("Неизвестный режим Whisper".into())}
}

pub(super) struct Recognizer { executable:PathBuf, device:String }
impl Recognizer {
 pub(super) fn new(resources:PathBuf,device:String)->Result<Self,String>{
  check_device(&device)?;
  let binary=if device=="ane"{"whisper-ane"}else{"whisper-cli"};
  Ok(Self{executable:resources.join("resources/whisper").join(binary),device})
 }
}
pub(super) trait VoiceCommand {
 fn command(&self)->Command;
 fn device(&self)->&str;
}
impl VoiceCommand for Recognizer {
 fn command(&self)->Command{
  let mut c=Command::new(&self.executable);
  if self.device!="gpu"{c.arg("--no-gpu");}
  c
 }
 fn device(&self)->&str{&self.device}
}
#[cfg(test)]
impl VoiceCommand for PathBuf {
 fn command(&self)->Command{Command::new(self)}
 fn device(&self)->&str{"gpu"}
}

struct Encoder {
 archive:&'static str,sha:&'static str,size:u64,
 files:&'static [(&'static str,&'static str,u64)]
}
include!("voice_encoders.rs");

fn validate(root:&Path,info:&Encoder)->Result<bool,String>{
 for (path,count) in [(root.to_path_buf(),5),(root.join("weights"),1),(root.join("analytics"),1)]{
  if !fs::symlink_metadata(&path).is_ok_and(|m|m.is_dir()){return Ok(false)}
  if fs::read_dir(path).map_err(|e|e.to_string())?.take(count+1).count()!=count{return Ok(false)}
 }
 for &(file,sha,size) in info.files{
  let path=root.join(file);
  if !fs::symlink_metadata(&path).is_ok_and(|m|m.is_file())||model_status(&path,sha,size)?!="installed"{return Ok(false)}
 }
 Ok(true)
}
fn folder(info:&Encoder)->&str{info.archive.trim_end_matches(".zip")}
pub(super) fn installed(dir:&Path,q:&str)->Result<bool,String>{
 let info=encoder(q)?;
 validate(&dir.join(folder(&info)),&info)
}
pub(super) fn require(dir:&Path,q:&str,device:&str)->Result<(),String>{
 if device=="ane"&&!installed(dir,q)?{return Err("Загрузите кодировщик ANE в настройках голосового ввода.".into())}
 Ok(())
}

pub(super) fn install(dir:&Path,q:&str)->Result<(),String>{
 let info=encoder(q)?;
 if installed(dir,q)?{return Ok(())}
 fs::create_dir_all(dir).map_err(|e|e.to_string())?;
 let stage=dir.join(format!(".voice-ane-{}-{}",std::process::id(),QUALITY_SEQUENCE.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
 fs::DirBuilder::new().mode(0o700).create(&stage).map_err(|e|e.to_string())?;
 let result=(||{
  download(&stage,info.archive,info.sha,info.size)?;
  // Extract only the pinned archive in our private staging directory.
  let mut unzip=Command::new("/usr/bin/unzip");
  unzip.current_dir(&stage).env_remove("UNZIP").env_remove("UNZIPOPT").args(["-qq",info.archive]);
  let extracted=stage.join(folder(&info));
  if !bounded_hash(unzip,Duration::from_secs(90))?.status.success()||!validate(&extracted,&info)?{
   return Err("Не удалось проверить кодировщик ANE".into())
  }
  let dest=dir.join(folder(&info));
  if SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst){return Err("Atlas завершает работу".into())}
  // Preserve a damaged or unrecognised directory for recovery.
  if fs::symlink_metadata(&dest).is_ok(){
   let backup=dir.join(format!(".{}-{}.backup",folder(&info),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
   fs::rename(&dest,&backup).map_err(|e|e.to_string())?;
   if let Err(e)=fs::rename(&extracted,&dest){let _=fs::rename(&backup,&dest);return Err(e.to_string())}
  }else{fs::rename(&extracted,&dest).map_err(|e|e.to_string())?}
  Ok(())
 })();
 let _=fs::remove_dir_all(stage);
 result
}
