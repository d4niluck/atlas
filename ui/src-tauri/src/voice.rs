use std::{fs::{self,OpenOptions},io::{Read,Write},os::unix::{fs::{MetadataExt,OpenOptionsExt},process::CommandExt},path::{Path,PathBuf},process::{Child,Command,Stdio},sync::Mutex,time::Duration};
use tauri::Manager;
#[path="voice_ane.rs"]
mod ane;
#[path="voice_worker.rs"]
mod worker;
use ane::{VoiceCommand,Recognizer};
static DOWNLOAD: Mutex<Option<String>> = Mutex::new(None);
static DOWNLOAD_CHILD: Mutex<Option<(Child,PathBuf)>> = Mutex::new(None);
static SHUTTING_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static VOICE_WORKERS:(Mutex<usize>,std::sync::Condvar)=(Mutex::new(0),std::sync::Condvar::new());
struct VoiceWorker;
impl VoiceWorker{
 fn start()->Result<Self,String>{let mut count=VOICE_WORKERS.0.lock().map_err(|_|"Ошибка распознавания")?;if SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst){return Err("Atlas завершает работу".into())}*count+=1;Ok(Self)}
}
impl Drop for VoiceWorker{fn drop(&mut self){if let Ok(mut count)=VOICE_WORKERS.0.lock(){*count-=1;VOICE_WORKERS.1.notify_all()}}}
static ACTIVE: Mutex<Option<(String,Child,PathBuf)>> = Mutex::new(None);
struct Prepared {id:String,device:String,model:PathBuf,child:Child,reader:std::thread::JoinHandle<std::io::Result<(Vec<u8>,bool)>>}
static PREWARM: Mutex<Option<Prepared>> = Mutex::new(None);
static CANCELLED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MODEL_CACHE: Mutex<Vec<(PathBuf,u64,std::time::SystemTime,String,u64,u64,i64,i64)>> = Mutex::new(Vec::new());
static QUALITY_GATE: Mutex<()> = Mutex::new(());
static QUALITY_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn downloading()->bool{DOWNLOAD.lock().map(|x|x.is_some()).unwrap_or(true)}

fn model(q:&str)->Result<(&'static str,&'static str,u64),String>{match q{
 "base"=>Ok(("ggml-base-q5_1.bin","422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",59707625)),
 "small"=>Ok(("ggml-small-q5_1.bin","ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",190085487)),
 "medium"=>Ok(("ggml-medium-q5_0.bin","19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f",539212467)),
 _=>Err("Неизвестная модель распознавания".into())}}
fn dir(app:&tauri::AppHandle)->Result<PathBuf,String>{Ok(super::model_data_dir(app)?.join("models"))}
fn get_quality(path:&Path)->Result<String,String>{
 let path=path.join("voice-quality");if !path.exists(){return Ok("small".into())}
 let metadata=fs::metadata(&path).map_err(|e|e.to_string())?;if !metadata.is_file()||metadata.len()>16{return Err("Не удалось прочитать настройки голосового ввода".into())}
 let value=fs::read_to_string(path).map_err(|e|e.to_string())?;model(&value)?;Ok(value)
}
fn set_quality(path:&Path,quality:&str)->Result<(),String>{
 model(quality)?;
 write_preference(path,"voice-quality",quality)
}
fn write_preference(path:&Path,key:&str,quality:&str)->Result<(),String>{
 fs::create_dir_all(path).map_err(|e|e.to_string())?;
 let mut candidate=None;
 for _ in 0..1000{let number=QUALITY_SEQUENCE.fetch_add(1,std::sync::atomic::Ordering::Relaxed);let tmp=path.join(format!(".voice-quality-{}-{number}",std::process::id()));match OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp){Ok(file)=>{candidate=Some((tmp,file));break},Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},Err(e)=>return Err(e.to_string())}}
 let (tmp,mut file)=candidate.ok_or("Не удалось сохранить настройку")?;
 let result=(||{file.write_all(quality.as_bytes()).map_err(|e|e.to_string())?;file.sync_all().map_err(|e|e.to_string())?;fs::rename(&tmp,path.join(key)).map_err(|e|e.to_string())})();
 let _=fs::remove_file(tmp);result
}
#[tauri::command]
pub fn voice_get_device(app:tauri::AppHandle)->Result<String,String>{
 let path=super::model_data_dir(&app)?.join("voice-device");
 if !path.exists(){return Ok("gpu".into())}
 let device=fs::read_to_string(path).map_err(|e|e.to_string())?;
 ane::check_device(&device)?;
 Ok(device)
}
#[tauri::command]
pub fn voice_set_device(app:tauri::AppHandle,device:String)->Result<(),String>{
 ane::check_device(&device)?;
 let _guard=QUALITY_GATE.lock().map_err(|_|"Не удалось сохранить настройки")?;
 write_preference(&super::model_data_dir(&app)?,"voice-device",&device)
}
#[tauri::command]
pub fn voice_get_quality(app:tauri::AppHandle)->Result<String,String>{let _guard=QUALITY_GATE.lock().map_err(|_|"Не удалось прочитать настройки")?;get_quality(&super::model_data_dir(&app)?)}
#[tauri::command]
pub fn voice_set_quality(app:tauri::AppHandle,quality:String)->Result<(),String>{let _guard=QUALITY_GATE.lock().map_err(|_|"Не удалось сохранить настройки")?;set_quality(&super::model_data_dir(&app)?,&quality)}
#[tauri::command]
pub async fn voice_model_status(app:tauri::AppHandle,quality:String,device:Option<String>)->Result<String,String>{
 let(name,sha,size)=model(&quality)?;
 let for_capture=device.is_none();
 let device=match device{Some(d)=>d,None=>voice_get_device(app.clone())?};
 ane::check_device(&device)?;
 if DOWNLOAD.lock().map_err(|_|"Ошибка загрузки")?.as_deref()==Some(&quality){return Ok("downloading".into())}
 let path=dir(&app)?;
 tauri::async_runtime::spawn_blocking(move||{
  if device=="ane" {
   if !ane::installed(&path,&quality)?{return Ok("kit".to_owned())}
  }else{
   let status=model_status(&path.join(name),sha,size)?;
   if status!="installed"{return Ok(status)}
  }
  Ok(if for_capture{device}else{"installed".into()})
 }).await.map_err(|e|e.to_string())?
}
fn bounded_hash(mut command:Command,timeout:Duration)->Result<std::process::Output,String>{
 let mut child=command.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e|e.to_string())?;let deadline=std::time::Instant::now()+timeout;
 loop{match child.try_wait(){Ok(Some(_))=>return child.wait_with_output().map_err(|e|e.to_string()),Ok(None)=>{},Err(e)=>{let _=child.kill();let _=child.wait();return Err(e.to_string())}}
  if std::time::Instant::now()>=deadline{let _=child.kill();let _=child.wait();return Err("Превышено время проверки модели".into())}std::thread::sleep(Duration::from_millis(25));
 }
}
fn model_status(path:&Path,sha:&str,size:u64)->Result<String,String>{
 if !path.exists(){return Ok("missing".into())}
 let metadata=fs::metadata(path).map_err(|e|e.to_string())?;if !metadata.is_file()||metadata.len()!=size{return Ok("corrupt".into())}
 let modified=metadata.modified().map_err(|e|e.to_string())?;
 let mut cache=MODEL_CACHE.lock().map_err(|_|"Ошибка проверки модели")?;
 if cache.iter().any(|(p,n,t,h,dev,ino,ctime,ctime_ns)|p==path&&*n==size&&*t==modified&&h==sha&&*dev==metadata.dev()&&*ino==metadata.ino()&&*ctime==metadata.ctime()&&*ctime_ns==metadata.ctime_nsec()){return Ok("installed".into())}
 use sha2::{Digest,Sha256};
 let mut digest=Sha256::new();
 let file=fs::File::open(path).map_err(|e|e.to_string())?;
 std::io::copy(&mut file.take(size+1),&mut digest).map_err(|e|e.to_string())?;
 let unchanged=fs::metadata(path).is_ok_and(|m|m.len()==size&&m.modified().ok()==Some(modified)&&m.dev()==metadata.dev()&&m.ino()==metadata.ino()&&m.ctime()==metadata.ctime()&&m.ctime_nsec()==metadata.ctime_nsec());
 if unchanged&&format!("{:x}",digest.finalize())==sha{cache.retain(|entry|entry.0!=path);if cache.len()>=96{cache.remove(0);}cache.push((path.to_path_buf(),size,modified,sha.to_owned(),metadata.dev(),metadata.ino(),metadata.ctime(),metadata.ctime_nsec()));Ok("installed".into())}else{Ok("corrupt".into())}
}
#[tauri::command]
pub async fn voice_repair_model(app:tauri::AppHandle,quality:String)->Result<(),String>{
 let(name,sha,size)=model(&quality)?;let path=dir(&app)?.join(name);
 {let _gate=super::DOWNLOAD_GATE.lock().map_err(|_|"Ошибка загрузки")?;let mut downloading=DOWNLOAD.lock().map_err(|_|"Ошибка загрузки")?;if downloading.is_some(){return Err("Модель уже загружается".into())}*downloading=Some(quality)}
 let result=tauri::async_runtime::spawn_blocking(move||{if model_status(&path,sha,size)?!="corrupt"{return Err("Модель исправна или отсутствует".into())}fs::remove_file(path).map_err(|e|e.to_string())}).await.map_err(|e|e.to_string());
 *DOWNLOAD.lock().map_err(|_|"Ошибка загрузки")?=None;result?
}
#[tauri::command]
pub async fn voice_download_model(app:tauri::AppHandle,quality:String,whisperkit:Option<bool>)->Result<(),String>{
 let(name,sha,size)=model(&quality)?;let path=dir(&app)?;
 {let _gate=super::DOWNLOAD_GATE.lock().map_err(|_|"Ошибка загрузки")?;let mut active=DOWNLOAD.lock().map_err(|_|"Ошибка загрузки")?;if active.is_some(){return Err("Другая модель уже загружается".into())}*active=Some(quality.clone())}
 let result=tauri::async_runtime::spawn_blocking(move||if whisperkit==Some(true){ane::install(&path,&quality)}else{download(&path,name,sha,size)}).await.map_err(|e|e.to_string());
 *DOWNLOAD.lock().map_err(|_|"Ошибка загрузки")?=None;result?
}
fn download(path:&Path,name:&str,sha:&str,size:u64)->Result<(),String>{
  let url=format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/{name}");
 download_file(path,name,sha,size,&url)
}
fn download_file(path:&Path,name:&str,sha:&str,size:u64,url:&str)->Result<(),String>{
 fs::create_dir_all(path).map_err(|e|e.to_string())?;let dest=path.join(name);if dest.exists(){
  if !fs::metadata(&dest).is_ok_and(|m|m.is_file()&&m.len()==size){return Err("Файл модели повреждён".into())}
  let digest=Command::new("/usr/bin/shasum").args(["-a","256"]).arg(&dest).output().map_err(|e|e.to_string())?;
  return if digest.status.success()&&String::from_utf8_lossy(&digest.stdout).split_whitespace().next()==Some(sha){Ok(())}else{Err("Файл модели повреждён".into())}
 }
 let tmp=path.join(format!(".atlas-voice-{}-{}",std::process::id(),name));
 let file=OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).map_err(|e|e.to_string())?;
 let run=||->Result<(),String>{

  let mut active=DOWNLOAD_CHILD.lock().map_err(|_|"Ошибка загрузки")?;
  if SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst){return Err("Atlas завершает работу".into())}
  let child=Command::new("/usr/bin/curl").args(["-q","--proto","=https","--max-filesize",&size.to_string(),"--fail","--location","--silent","--show-error","--max-time","3600",&url]).stdout(Stdio::from(file)).spawn().map_err(|e|e.to_string())?;
  *active=Some((child,tmp.clone()));drop(active);
  let status=loop{std::thread::sleep(Duration::from_millis(50));let mut active=DOWNLOAD_CHILD.lock().map_err(|_|"Ошибка загрузки")?;let child=&mut active.as_mut().ok_or("Загрузка отменена")?.0;if let Some(status)=child.try_wait().map_err(|e|e.to_string())?{active.take();break status}};
  if !status.success()||fs::metadata(&tmp).map_err(|e|e.to_string())?.len()!=size{return Err("Не удалось загрузить модель".into())}
  let mut hash=Command::new("/usr/bin/shasum");hash.args(["-a","256"]).arg(&tmp);
  let digest=bounded_hash(hash,Duration::from_secs(60))?;
  if !digest.status.success()||String::from_utf8_lossy(&digest.stdout).split_whitespace().next()!=Some(sha){return Err("Модель не прошла проверку".into())}
  fs::hard_link(&tmp,&dest).map_err(|e|e.to_string())?;Ok(())};
 let result=run();let _=fs::remove_file(tmp);result
}
#[cfg(test)]
#[path="voice_tests.rs"]
mod tests;
#[tauri::command]
pub fn voice_cancel(id:String)->Result<(),String>{
 let mut active=ACTIVE.lock().map_err(|_|"Ошибка остановки")?;
 if let Some((key,child,_))=active.as_mut(){if *key==id{child.kill().map_err(|e|e.to_string())?}}
 let mut warm=PREWARM.lock().map_err(|_|"Ошибка остановки")?;
 let mut cancelled=CANCELLED.lock().map_err(|_|"Ошибка остановки")?;
 if cancelled.len()>=128{cancelled.remove(0);}
 cancelled.push(id.clone());let prepared=if warm.as_ref().is_some_and(|entry|entry.id==id){warm.take()}else{None};
 drop(cancelled);worker::cancel(&id);drop(warm);drop(active);
 if let Some(mut prepared)=prepared{let _=prepared.child.kill();let _=prepared.child.wait();let _=prepared.reader.join();}
 Ok(())
}
fn output_reader(mut stdout:std::process::ChildStdout)->std::thread::JoinHandle<std::io::Result<(Vec<u8>,bool)>>{
 std::thread::spawn(move||{let mut result=Vec::new();let mut chunk=[0u8;4096];let mut overflow=false;loop{let n=stdout.read(&mut chunk)?;if n==0{break}let keep=n.min(65536usize.saturating_sub(result.len()));result.extend_from_slice(&chunk[..keep]);overflow|=keep<n}Ok((result,overflow))})
}
fn prepare_process(executable:&impl VoiceCommand,model:&Path,id:&str)->Result<(),String>{
 if id.is_empty()||id.len()>64||!id.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'){return Err("Некорректный идентификатор".into())}
 let active=ACTIVE.lock().map_err(|_|"Ошибка распознавания")?;let mut warm=PREWARM.lock().map_err(|_|"Ошибка распознавания")?;
 if SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst){return Err("Atlas завершает работу".into())}
 {let mut cancelled=CANCELLED.lock().map_err(|_|"Ошибка остановки")?;if let Some(i)=cancelled.iter().position(|x|x==id){cancelled.remove(i);return Err("Распознавание остановлено".into())}}
 if active.is_some()||warm.is_some()||worker::busy(){return Err("Распознавание уже выполняется".into())}
 let mut child=executable.command().arg("-m").arg(model).args(["-f","-","-otxt","-of","-","-l","auto","-nt","-t","4"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e|e.to_string())?;
 let stdout=match child.stdout.take(){Some(v)=>v,None=>{let _=child.kill();let _=child.wait();return Err("Не удалось прочитать результат распознавания".into())}};
 *warm=Some(Prepared{id:id.to_owned(),device:executable.device().to_owned(),model:model.to_path_buf(),child,reader:output_reader(stdout)});Ok(())
}
#[tauri::command]
pub async fn voice_prepare(app:tauri::AppHandle,quality:String,device:String,id:String)->Result<(),String>{
 let(name,sha,size)=model(&quality)?;
 if device=="ane"{
  if id.is_empty()||id.len()>64||!id.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'){return Err("Некорректный идентификатор".into())}
  return worker::run(app,quality,id,None).await.map(|_|());
 }
 let model_path=dir(&app)?.join(name);let executable=Recognizer::new(app.path().resource_dir().map_err(|e|e.to_string())?,device)?;
 tauri::async_runtime::spawn_blocking(move||{if model_status(&model_path,sha,size)?!="installed"{return Err("Сначала загрузите модель распознавания".into())}prepare_process(&executable,&model_path,&id)}).await.map_err(|e|e.to_string())?
}
const VOICE_TIMEOUT:&str="Превышено время распознавания";
fn discard_prepared(id:&str){
 let prepared=PREWARM.lock().ok().and_then(|mut warm|if warm.as_ref().is_some_and(|entry|entry.id==id){warm.take()}else{None});
 if let Some(mut prepared)=prepared{let _=prepared.child.kill();let _=prepared.child.wait();let _=prepared.reader.join();}
}
fn finish_prepared(model:&Path,id:&str,wav:&[u8])->Result<Option<String>,String>{finish_prepared_until(model,id,wav,std::time::Instant::now()+Duration::from_secs(120))}
fn finish_prepared_until(model:&Path,id:&str,wav:&[u8],deadline:std::time::Instant)->Result<Option<String>,String>{
 let result=finish_prepared_inner(model,id,wav,deadline);if result.is_err(){discard_prepared(id)}result
}
fn finish_prepared_inner(model:&Path,id:&str,wav:&[u8],deadline:std::time::Instant)->Result<Option<String>,String>{
 let stdin={let mut warm=PREWARM.lock().map_err(|_|"Ошибка распознавания")?;let Some(entry)=warm.as_mut() else{return Ok(None)};if entry.id!=id{return Ok(None)}if entry.model!=model{return Err("Модель распознавания изменилась".into())}entry.child.stdin.take().ok_or("Запись уже отправлена")?};
 // Loading can block reads from stdin, so a writer thread is supervised by the same deadline.
 let audio=wav.to_vec();let (tx,rx)=std::sync::mpsc::sync_channel(1);let writer=std::thread::spawn(move||{let mut stdin=stdin;let result=stdin.write_all(&audio);drop(stdin);let _=tx.send(result);});
 loop{match rx.recv_timeout(Duration::from_millis(25)){
  Ok(result)=>{let _=writer.join();result.map_err(|e|format!("Не удалось передать запись: {e}"))?;break},
  Err(std::sync::mpsc::RecvTimeoutError::Timeout)=>{if std::time::Instant::now()>=deadline{discard_prepared(id);let _=writer.join();return Err(VOICE_TIMEOUT.into())}if !PREWARM.lock().map_err(|_|"Ошибка распознавания")?.as_ref().is_some_and(|v|v.id==id){let _=writer.join();return Err("Распознавание остановлено".into())}},
  Err(_)=>{let _=writer.join();return Err("Не удалось передать запись".into())}
 }}
 loop{if std::time::Instant::now()>=deadline{return Err(VOICE_TIMEOUT.into())}std::thread::sleep(Duration::from_millis(25));let mut warm=PREWARM.lock().map_err(|_|"Ошибка распознавания")?;
  let entry=warm.as_mut().filter(|entry|entry.id==id).ok_or("Распознавание остановлено")?;
  if entry.child.try_wait().map_err(|e|e.to_string())?.is_some(){let mut prepared=warm.take().ok_or("Распознавание остановлено")?;drop(warm);let status=prepared.child.wait().map_err(|e|e.to_string())?;let(output,overflow)=prepared.reader.join().map_err(|_|"Не удалось прочитать результат")?.map_err(|e|e.to_string())?;if !status.success(){return Err("Распознавание остановлено или не удалось".into())}if overflow{return Err("Результат распознавания слишком длинный".into())}return Ok(Some(clean_voice_output(&String::from_utf8_lossy(&output))))}
 }
}
fn validate_request(quality:&str,id:&str,wav:&[u8])->Result<(&'static str,&'static str,u64),String>{
 if id.len()>64||id.is_empty()||!id.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'){return Err("Некорректный идентификатор".into())}
 let result=if wav.len()>1_920_044||wav.len()<46||(wav.len()-44)%2!=0||&wav[..4]!=b"RIFF"{Err("Некорректная запись".into())}else{model(quality)};
 if result.is_err(){let _=voice_cancel(id.to_owned());}result
}
fn transcribe_with_prepared(executable:&impl VoiceCommand,model:&Path,id:&str,wav:&[u8])->Result<String,String>{
 transcribe_with_prepared_until(executable,model,id,wav,std::time::Instant::now()+Duration::from_secs(120))
}
fn transcribe_with_prepared_until(executable:&impl VoiceCommand,model:&Path,id:&str,wav:&[u8],deadline:std::time::Instant)->Result<String,String>{
 if PREWARM.lock().map_err(|_|"Ошибка распознавания")?.as_ref().is_some_and(|p|p.id==id&&p.device!=executable.device()){discard_prepared(id)}
 match finish_prepared_until(model,id,wav,deadline){Ok(Some(text))=>return Ok(text),Ok(None)=>{},Err(error)=>{
  if error==VOICE_TIMEOUT||CANCELLED.lock().map_err(|_|"Ошибка остановки")?.iter().any(|item|item==id){return Err(error)}
 }}
 if std::time::Instant::now()>=deadline{return Err(VOICE_TIMEOUT.into())}transcribe_until(executable,model,id,wav,deadline)
}
#[tauri::command]
pub async fn voice_transcribe(app:tauri::AppHandle,quality:String,device:String,id:String,wav:Vec<u8>)->Result<String,String>{
 let(name,sha,size)=validate_request(&quality,&id,&wav)?;
 // Only exact digital silence is skipped: low-volume speech must reach Whisper.
 if pcm_is_digital_silence(&wav[44..]){let _=voice_cancel(id);return Ok(String::new())}
 if device=="ane"{return worker::run(app,quality,id,Some(wav)).await}
 let model_path=dir(&app).map_err(|e|{let _=voice_cancel(id.clone());e})?.join(name);if !fs::metadata(&model_path).is_ok_and(|m|m.is_file()&&m.len()==size){let _=voice_cancel(id);return Err("Сначала загрузите модель распознавания".into())}
 let executable=app.path().resource_dir().map_err(|e|e.to_string()).and_then(|path|Recognizer::new(path,device)).map_err(|e|{let _=voice_cancel(id.clone());e})?;
 let cleanup_id=id.clone();match tauri::async_runtime::spawn_blocking(move||{if !matches!(model_status(&model_path,sha,size),Ok(status) if status=="installed"){let _=voice_cancel(id);return Err("Файл модели повреждён".into())}
  transcribe_with_prepared(&executable,&model_path,&id,&wav)}).await{Ok(result)=>result,Err(e)=>{let _=voice_cancel(cleanup_id);Err(e.to_string())}}
}
fn transcribe(executable:&impl VoiceCommand,model:&Path,id:&str,wav:&[u8])->Result<String,String>{
 transcribe_until(executable,model,id,wav,std::time::Instant::now()+Duration::from_secs(120))
}
fn transcribe_until(executable:&impl VoiceCommand,model:&Path,id:&str,wav:&[u8],deadline:std::time::Instant)->Result<String,String>{
 if !id.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'){return Err("Некорректный идентификатор".into())}
 let _worker=VoiceWorker::start()?;
 let (record,mut file)=super::voice_temp::create(&std::env::temp_dir(),std::process::id(),id).map_err(|e|e.to_string())?;
 let path=record.path.clone();
 let result=(||{
  file.write_all(wav).map_err(|e|e.to_string())?;drop(file);
  let mut active=ACTIVE.lock().map_err(|_|"Ошибка распознавания")?;
  if SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst){return Err("Atlas завершает работу".into())}
  if worker::busy()||PREWARM.lock().map_err(|_|"Ошибка распознавания")?.is_some(){return Err("Распознавание уже выполняется".into())}
  {let mut cancelled=CANCELLED.lock().map_err(|_|"Ошибка остановки")?;if let Some(i)=cancelled.iter().position(|x|x==id){cancelled.remove(i);return Err("Распознавание остановлено".into())}}
  if active.is_some(){return Err("Распознавание уже выполняется".into())}
  let lock_fd=record.lock_fd();
  let mut command=executable.command();command.arg("-m").arg(model).arg("-f").arg(&path).args(["-l","auto","-nt","-t","4"]).stdout(Stdio::piped()).stderr(Stdio::null());
  // Only the recognizer inherits the lock; unrelated children must not retain it.
  unsafe{command.pre_exec(move||{let flags=libc::fcntl(lock_fd,libc::F_GETFD);if flags<0||libc::fcntl(lock_fd,libc::F_SETFD,flags&!libc::FD_CLOEXEC)<0{return Err(std::io::Error::last_os_error())}Ok(())});}
  let mut child=command.spawn().map_err(|e|e.to_string())?;
  let mut stdout=child.stdout.take().ok_or("Не удалось прочитать результат распознавания")?;
  // Drain the pipe even after the limit, otherwise a verbose child can block forever.
  let reader=std::thread::spawn(move||{let mut result=Vec::new();let mut chunk=[0u8;4096];let mut overflow=false;loop{let n=stdout.read(&mut chunk)?;if n==0{break}let keep=n.min(65536usize.saturating_sub(result.len()));result.extend_from_slice(&chunk[..keep]);overflow|=keep<n}Ok::<_,std::io::Error>((result,overflow))});
  *active=Some((id.to_string(),child,path.clone()));drop(active);
  loop{if std::time::Instant::now()>=deadline{let child=ACTIVE.lock().ok().and_then(|mut active|if active.as_ref().is_some_and(|entry|entry.0==id){active.take()}else{None});if let Some((_,mut child,_))=child{let _=child.kill();let _=child.wait();}let _=reader.join();return Err(VOICE_TIMEOUT.into())}std::thread::sleep(Duration::from_millis(50));let mut active=ACTIVE.lock().map_err(|_|"Ошибка распознавания")?;
   let done=active.as_mut().ok_or("Распознавание остановлено")?.1.try_wait().map_err(|e|e.to_string())?.is_some();
   if done{let(_,mut child,_)=active.take().ok_or("Распознавание остановлено")?;drop(active);let status=child.wait().map_err(|e|e.to_string())?;let(output,overflow)=reader.join().map_err(|_|"Не удалось прочитать результат")?.map_err(|e|e.to_string())?;if !status.success(){return Err("Распознавание остановлено или не удалось".into())}if overflow{return Err("Результат распознавания слишком длинный".into())}return Ok(clean_voice_output(&String::from_utf8_lossy(&output)))}
  }
 })();drop(record);result
}
fn clean_voice_output(text:&str)->String{text.replace("[BLANK_AUDIO]", "").trim().to_owned()}
fn pcm_is_digital_silence(samples:&[u8])->bool{samples.iter().all(|x|*x==0)}
pub fn shutdown(){
 SHUTTING_DOWN.store(true,std::sync::atomic::Ordering::SeqCst);
 worker::shutdown();
 if let Ok(mut active)=ACTIVE.lock(){if let Some((_,mut child,_))=active.take(){let _=child.kill();let _=child.wait();}}
 if let Ok(mut warm)=PREWARM.lock(){if let Some(mut entry)=warm.take(){let _=entry.child.kill();let _=entry.child.wait();let _=entry.reader.join();}}
 if let Ok(workers)=VOICE_WORKERS.0.lock(){drop(VOICE_WORKERS.1.wait_timeout_while(workers,Duration::from_secs(2),|count|*count>0));}
 if let Ok(mut active)=DOWNLOAD_CHILD.lock(){if let Some((mut child,path))=active.take(){let _=child.kill();let _=child.wait();let _=fs::remove_file(path);}}
}
