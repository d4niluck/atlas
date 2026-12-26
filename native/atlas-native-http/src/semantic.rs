use std::{collections::HashMap, path::{Path,PathBuf}, sync::{Arc,Mutex,mpsc,atomic::{AtomicU64,Ordering}}, thread};
use serde_json::{json, Value};
use atlas_llama_probe::Encoder;
use atlas_joined_probe::{Source,publish_sources};
use rusqlite::Connection;
use sha2::{Digest,Sha256};
fn source_fingerprint(db:&Connection)->Result<String,String>{source_fingerprint_with(db, |_|{})}
fn source_fingerprint_with(db:&Connection,mut after_query:impl FnMut(usize))->Result<String,String>{
 let mut hash=Sha256::new();
 for (query_number,query) in ["SELECT objects.id, objects.title, COALESCE(search_index.body,''), objects.description FROM objects JOIN search_index ON objects.id=search_index.object_id WHERE NOT (objects.kind='note' AND objects.title='Новая заметка' AND trim(COALESCE(search_index.body,''), char(9)||char(10)||char(13)||' ')='') ORDER BY objects.id", "SELECT id,title,path,'' FROM objects WHERE kind='file' ORDER BY id", "SELECT id,CAST(deleted_at AS TEXT),'','' FROM trash ORDER BY id"].into_iter().enumerate() {
  let mut statement=db.prepare(query).map_err(|e|e.to_string())?;let mut rows=statement.query([]).map_err(|e|e.to_string())?;while let Some(row)=rows.next().map_err(|e|e.to_string())?{for i in 0..4{let value=row.get_ref(i).map_err(|e|e.to_string())?;let bytes=value.as_str().map_err(|e|e.to_string())?.as_bytes();hash.update((bytes.len() as u64).to_le_bytes());hash.update(bytes);}}drop(rows);drop(statement);after_query(query_number);hash.update([0xff]);
 }Ok(format!("{:x}",hash.finalize()))
}

// Compute the expensive source digest without holding the workspace lock. The
// connection is kept open so data_version can detect a write before publish.
fn fingerprint_snapshot(dir:&Path)->Result<(Connection,i64,String,(u64,u64)),String>{fingerprint_snapshot_with(dir, |_|{})}
fn fingerprint_snapshot_with(dir:&Path,after_query:impl FnMut(usize))->Result<(Connection,i64,String,(u64,u64)),String>{
 use std::os::unix::fs::MetadataExt;
 let root=dir.canonicalize().map_err(|e|e.to_string())?;let path=root.join("atlas.sqlite3");let before=std::fs::symlink_metadata(&path).map_err(|e|e.to_string())?;if !before.is_file()||before.file_type().is_symlink(){return Err("workspace unavailable".into())}
 let db=Connection::open_with_flags(&path,rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW).map_err(|e|e.to_string())?;db.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e|e.to_string())?;
 let version:i64=db.query_row("PRAGMA data_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;let fingerprint=source_fingerprint_with(&db,after_query)?;let after:i64=db.query_row("PRAGMA data_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;let current=std::fs::symlink_metadata(&path).map_err(|e|e.to_string())?;
 if version!=after||(before.dev(),before.ino())!=(current.dev(),current.ino()){return Ok((db,after,String::new(),(current.dev(),current.ino())))}Ok((db,after,fingerprint,(before.dev(),before.ino())))
}
fn fingerprint_snapshot_current(dir:&Path,db:&Connection,version:i64,identity:(u64,u64))->Result<bool,String>{use std::os::unix::fs::MetadataExt;let current:i64=db.query_row("PRAGMA data_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;let meta=std::fs::symlink_metadata(dir.canonicalize().map_err(|e|e.to_string())?.join("atlas.sqlite3")).map_err(|e|e.to_string())?;Ok(current==version&&!meta.file_type().is_symlink()&&(meta.dev(),meta.ino())==identity)}
// A workspace may be opened by another Atlas process. Serialize preparation
// through cleanup without holding the workspace lock during model inference.
// Hidden images are only read when their vectors can already be reused.
fn should_read_index_image(id:&str,trash:&[String],cached:Option<&std::collections::HashSet<String>>)->bool{!trash.iter().any(|item|item==id)||cached.is_none_or(|ids|ids.contains(id))}

fn acquire_prepare_lock(dir:&Path,still_current:impl Fn()->bool)->Result<std::fs::File,String>{
 use std::os::{fd::AsRawFd,unix::fs::OpenOptionsExt};
 let guard=atlas_native_storage_contract::workspace_lock(dir).map_err(|e|e.to_string())?;let index=dir.join(".atlas-semantic-native");
 if !index.exists(){std::fs::create_dir(&index).map_err(|e|e.to_string())?;}let metadata=std::fs::symlink_metadata(&index).map_err(|e|e.to_string())?;if !metadata.is_dir()||metadata.file_type().is_symlink(){return Err("invalid index directory".into())}
 let lock=std::fs::OpenOptions::new().read(true).write(true).create(true).mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(index.join(".prepare.lock")).map_err(|e|e.to_string())?;if !lock.metadata().map_err(|e|e.to_string())?.is_file(){return Err("invalid index lock".into())}drop(guard);
 loop{if !still_current(){return Err("indexing cancelled".into())}if unsafe{libc::flock(lock.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}==0{return Ok(lock)}let error=std::io::Error::last_os_error();if !matches!(error.kind(),std::io::ErrorKind::WouldBlock|std::io::ErrorKind::Interrupted){return Err(error.to_string())}std::thread::sleep(std::time::Duration::from_millis(25));}
}
// Validate bounded input before inference; model errors remain infrastructure errors.
fn validate_image(bytes:&[u8],mime:&str)->Result<(),String>{
 if bytes.len()>32*1024*1024{return Err(format!("{}Изображение превышает предел 32 МиБ",atlas_joined_probe::INDEX_ABORT_PREFIX))}
 let format=match mime {"image/png"=>image::ImageFormat::Png,"image/jpeg"=>image::ImageFormat::Jpeg,"image/webp"=>image::ImageFormat::WebP,"image/gif"=>image::ImageFormat::Gif,_=>return Err("unsupported image".into())};
 let mut reader=image::ImageReader::with_format(std::io::Cursor::new(bytes),format);
 let mut limits=image::Limits::default();limits.max_image_width=Some(8192);limits.max_image_height=Some(8192);limits.max_alloc=Some(128*1024*1024);reader.limits(limits);
 reader.decode().map(|_|()).map_err(|e|match e {image::ImageError::Limits(_)=>format!("{}Изображение превышает предел 8192 × 8192 или 128 МиБ памяти",atlas_joined_probe::INDEX_ABORT_PREFIX),_=>"invalid image".into()})
}
fn image_mime(title:&str)->Option<&'static str>{match Path::new(title).extension()?.to_str()?.to_ascii_lowercase().as_str(){"png"=>Some("image/png"),"jpg"|"jpeg"=>Some("image/jpeg"),"webp"=>Some("image/webp"),"gif"=>Some("image/gif"),_=>None}}

fn cleanup_generations(dir:&Path,current:&str)->std::io::Result<()> {
 let base=atlas_joined_probe::overlay_gen::base_generation(dir,current).map_err(std::io::Error::other)?;
 for entry in std::fs::read_dir(dir)? {let entry=entry?;let name=entry.file_name();let Some(name)=name.to_str() else {continue};
  if name!=current && base.as_deref()!=Some(name) && name.starts_with("gen-") && name.chars().all(|c|c.is_ascii_alphanumeric()||c=='-') && entry.file_type()?.is_dir(){std::fs::remove_dir_all(entry.path())?;}
 }
 Ok(())
}

struct ModelSlot { images:bool, enabled:bool, encoder:Option<Encoder>, exe:String, path:String, device:String, last_used:std::time::Instant }
struct ModelGuard<'a>(std::sync::MutexGuard<'a,ModelSlot>, crate::model_queue::Permit<'a>);
impl std::ops::Deref for ModelGuard<'_> {type Target=Encoder;fn deref(&self)->&Encoder {self.0.encoder.as_ref().expect("loaded encoder")}}
impl Drop for ModelGuard<'_> {fn drop(&mut self){if self.0.encoder.as_ref().is_some_and(Encoder::broken){self.0.encoder.take();}self.0.last_used=std::time::Instant::now();}}
fn acquire<'a>(slot:&'a Mutex<ModelSlot>,queue:&'a crate::model_queue::ModelQueue)->Result<ModelGuard<'a>,String> {acquire_cancellable(slot,queue,||true)}
fn acquire_cancellable<'a>(slot:&'a Mutex<ModelSlot>,queue:&'a crate::model_queue::ModelQueue,should_continue:impl Fn()->bool)->Result<ModelGuard<'a>,String> {acquire_model(slot,queue,should_continue,false)}
fn acquire_model<'a>(slot:&'a Mutex<ModelSlot>,queue:&'a crate::model_queue::ModelQueue,should_continue:impl Fn()->bool,background:bool)->Result<ModelGuard<'a>,String> {let cancelled=||!should_continue()||atlas_llama_probe::remaining_search_time().is_err();let deadline=std::time::Instant::now()+std::time::Duration::from_secs(86400);let permit=(if background {queue.acquire_background(deadline,cancelled)} else {queue.acquire(deadline,cancelled)}).map_err(str::to_owned)?;let mut guard=loop {if !should_continue(){return Err("indexing cancelled".into())}match slot.try_lock(){Ok(g)=>break g,Err(std::sync::TryLockError::WouldBlock)=>{atlas_llama_probe::remaining_search_time()?;std::thread::sleep(std::time::Duration::from_millis(25))},Err(_)=>return Err("model unavailable".into())}};if !guard.enabled{return Err("Семантический поиск выключен".into())}if guard.encoder.is_none(){guard.encoder=Some((if guard.images {Encoder::start_device_with_images(&guard.exe,&guard.path,&guard.device,&std::path::Path::new(&guard.path).with_file_name("embeddinggemma-2-mmproj-q8.gguf").to_string_lossy())}else{Encoder::start_device(&guard.exe,&guard.path,&guard.device)}).map_err(|e|if guard.device=="metal"{format!("Не удалось запустить модель на GPU Apple. Выберите CPU в настройках. {e}")}else{e})?);}Ok(ModelGuard(guard,permit))}

fn index_abort(error:impl std::fmt::Display)->String {format!("{}{error}",atlas_joined_probe::INDEX_ABORT_PREFIX)}
// A model permit is held for one input or a bounded ANE window, allowing searches between windows.
struct QueuedEncoder<'a> { ane:bool, slot:&'a Mutex<ModelSlot>, queue:&'a crate::model_queue::ModelQueue, identity:String, alternate:String, diagnostic:String, images:bool, valid:&'a dyn Fn()->bool }
impl atlas_joined_probe::IndexEncoder for QueuedEncoder<'_> {
 fn identity(&self)->&str {&self.identity} fn alternate_identity(&self)->&str {&self.alternate} fn diagnostic(&self)->&str {&self.diagnostic}
 fn matches_identity(&self,v:&str)->bool {atlas_llama_probe::index_keys_compatible(v,&self.identity)||atlas_llama_probe::index_keys_compatible(v,&self.alternate)}
 fn supports_images(&self)->bool {self.images}
 fn pipelined(&self)->bool {self.ane}
 fn encode_window(&self, texts:&[&str])->Result<Vec<Vec<f32>>,String>{
    let model=acquire_model(self.slot,self.queue,|| (self.valid)(),true)?;
    if !(self.valid)(){return Err("indexing cancelled".into())}
    let result=model.encode_documents(texts,self.valid)?;
    if !(self.valid)(){return Err("indexing cancelled".into())}
    Ok(result)
 }
 fn encode(&self,text:&str,query:bool)->Result<Vec<f32>,String>{let model=acquire_model(self.slot,self.queue,|| (self.valid)(),true)?;if !(self.valid)(){return Err("indexing cancelled".into())}model.encode(text,query)}
 fn encode_image(&self,bytes:&[u8],mime:&str)->Result<Vec<f32>,String>{validate_image(bytes,mime)?;let model=acquire_model(self.slot,self.queue,|| (self.valid)(),true).map_err(|e|format!("{}{e}",atlas_joined_probe::INDEX_ABORT_PREFIX))?;if !(self.valid)(){return Err(format!("{}indexing cancelled",atlas_joined_probe::INDEX_ABORT_PREFIX))}model.encode_image(bytes,mime).map_err(index_abort)}
}

#[derive(Default)]
struct State { force:bool, revision:u64, indexed:u64, error:Option<String>, processing:Vec<String>, cancelled:bool, progress:Option<Value>, running:bool }
#[derive(Clone)]
pub struct SemanticService { identity:Arc<std::sync::RwLock<(String,String)>>, sender:mpsc::Sender<PathBuf>, states:Arc<Mutex<HashMap<PathBuf,State>>>, model:Arc<Mutex<ModelSlot>>, queue:Arc<crate::model_queue::ModelQueue>, enabled:Arc<std::sync::atomic::AtomicBool>, counter:Arc<AtomicU64>, model_epoch:Arc<AtomicU64>, cache_instance:uuid::Uuid }

impl SemanticService {
 // Use the same slot as indexing. If a real request got there first,
 // it is already warming up the encoder and needs no competing process.
 pub fn prepare_ane(&self) {
    let weak=Arc::downgrade(&self.model);
    std::thread::spawn(move || {
        let Some(model)=weak.upgrade() else{return};
        let Ok(mut slot)=model.try_lock() else{return};
        if !slot.enabled || slot.device!="ane" || slot.images || slot.encoder.is_some(){return}
        let Ok(encoder)=Encoder::start_device(&slot.exe,&slot.path,"ane") else{return};
        if encoder.encode("Atlas",true).is_ok(){
            slot.encoder=Some(encoder);
            slot.last_used=std::time::Instant::now();
        }
    });
 }
 pub fn cache_identity(&self)->String {format!("{}:{}",self.cache_instance,self.model_epoch.load(Ordering::Acquire))}
 pub fn reconfigure(&self,device:&str,enabled:bool)->Result<(),String>{self.reconfigure_model(None,device,enabled)}
 pub fn reconfigure_model(&self,path:Option<&str>,device:&str,enabled:bool)->Result<(),String>{let proposed=path.map(|p|Encoder::model_identities(p,device)).transpose()?;let compatible=proposed.as_ref().is_some_and(|p|self.worker_model_identity().map(|i|atlas_llama_probe::index_keys_compatible(i.split(':').next().unwrap_or(&i),&p.0)).unwrap_or(false));let will_change=proposed.as_ref().is_some_and(|p|self.worker_model_identity().map(|i|i.split(':').next()!=Some(p.0.as_str())).unwrap_or(true));if will_change {self.model_epoch.fetch_add(1,Ordering::AcqRel);let mut states=self.states.lock().map_err(|_|"state unavailable")?;for state in states.values_mut(){if !compatible||state.running{state.revision=self.counter.fetch_add(1,Ordering::Relaxed)+1;state.error=None;}}}let mut slot=self.model.lock().map_err(|_|"model unavailable")?;let path=path.unwrap_or(&slot.path).to_owned();let was_enabled=slot.enabled;let changed=slot.device!=device||slot.path!=path;if changed {let (mut identity,mut alternate)=match proposed{Some(pair)=>pair,None=>Encoder::model_identities(&path,device)?};if slot.images {identity.push_str(":vision-q8-v1");alternate.push_str(":vision-q8-v1");}*self.identity.write().map_err(|_|"model unavailable")?=(identity,alternate);}if changed||!enabled {slot.encoder.take();}slot.path=path;slot.device=device.to_owned();slot.enabled=enabled;self.enabled.store(enabled,Ordering::Release);drop(slot);if changed {let mut states=self.states.lock().map_err(|_|"state unavailable")?;for state in states.values_mut(){if !compatible||state.running{state.revision=self.counter.fetch_add(1,Ordering::Relaxed)+1;state.error=None;}}}if enabled&&(!was_enabled||changed) {let pending:Vec<_>=self.states.lock().map_err(|_|"state unavailable")?.iter().filter(|(_,s)|s.revision>s.indexed).map(|(p,_)|p.clone()).collect();for dir in pending {self.sender.send(dir).map_err(|e|e.to_string())?;}}Ok(())}
 pub fn set_images(&self,images:bool)->Result<(),String>{let mut slot=self.model.lock().map_err(|_|"model unavailable")?;if slot.images==images{return Ok(())}let (mut identity,mut alternate)=Encoder::model_identities(&slot.path,&slot.device)?;if images {identity.push_str(":vision-q8-v1");alternate.push_str(":vision-q8-v1");}*self.identity.write().map_err(|_|"model unavailable")?=(identity,alternate);slot.encoder.take();slot.images=images;let enabled=slot.enabled;drop(slot);let mut states=self.states.lock().map_err(|_|"state unavailable")?;for (path,state) in states.iter_mut(){state.revision=self.counter.fetch_add(1,Ordering::Relaxed)+1;state.error=None;if enabled {self.sender.send(path.clone()).map_err(|e|e.to_string())?;}}Ok(())}
 pub fn active_device(&self)->Result<Option<String>,()>{self.model.try_lock().map(|slot|slot.encoder.as_ref().map(|_|slot.device.clone())).map_err(|_|())}
 pub fn unload_if_idle(&self,age:std::time::Duration)->bool {if let Ok(mut slot)=self.model.try_lock(){if slot.last_used.elapsed()>=age {slot.encoder.take();return true}}false}
 pub fn worker_model_identity(&self)->Result<String,String>{Ok(self.identity.read().map_err(|_|"model unavailable")?.0.clone())}
 pub fn worker_model_identities(&self)->Result<(String,String),String>{Ok(self.identity.read().map_err(|_|"model unavailable")?.clone())}
 pub fn matches_identity(&self,key:&str)->bool {self.identity.read().is_ok_and(|ids|atlas_llama_probe::index_keys_compatible(&ids.0,key)||atlas_llama_probe::index_keys_compatible(&ids.1,key))}
 pub fn worker_encode(&self,text:&str,query:bool)->Result<Vec<f32>,String>{acquire(&self.model,&self.queue)?.encode(text,query)}
 pub fn with_model_identity<T>(&self,expected:&str,f:impl FnOnce()->Result<T,String>)->Result<T,String>{let _guard=self.model.lock().map_err(|_|"model unavailable")?;if self.worker_model_identity()?!=expected{return Err("Модель поиска изменилась".into())}f()}
 pub fn worker_encode_expected(&self,expected:&str,text:&str,query:bool)->Result<Vec<f32>,String>{let model=acquire(&self.model,&self.queue)?;if self.worker_model_identity()?!=expected{return Err("Модель поиска изменилась".into())}model.encode(text,query)}
 pub fn worker_encode_image_expected(&self,expected:&str,bytes:&[u8],mime:&str)->Result<Vec<f32>,String>{let model=acquire(&self.model,&self.queue)?;if self.worker_model_identity()?!=expected{return Err("Модель поиска изменилась".into())}model.encode_image(bytes,mime)}
 pub fn worker_encode_index(&self,expected:&str,text:&str,should_continue:impl Fn()->bool)->Result<Vec<f32>,String>{let model=acquire_model(&self.model,&self.queue,should_continue,true)?;if self.worker_model_identity()?!=expected{return Err("Модель поиска изменилась".into())}model.encode(text,false)}
 pub fn worker_encode_image_index(&self,expected:&str,bytes:&[u8],mime:&str,should_continue:impl Fn()->bool)->Result<Vec<f32>,String>{validate_image(bytes,mime)?;let model=acquire_model(&self.model,&self.queue,should_continue,true).map_err(|e|format!("{}{e}",atlas_joined_probe::INDEX_ABORT_PREFIX))?;if self.worker_model_identity()?!=expected{return Err(format!("{}Модель поиска изменилась",atlas_joined_probe::INDEX_ABORT_PREFIX))}model.encode_image(bytes,mime).map_err(index_abort)}

 pub fn index_enabled(&self)->bool{self.enabled.load(Ordering::Acquire)}
 pub fn worker_images_enabled(&self)->bool{self.model.lock().map(|m|m.images).unwrap_or(false)}
 pub fn worker_encode_image(&self,bytes:&[u8],mime:&str)->Result<Vec<f32>,String>{acquire(&self.model,&self.queue)?.encode_image(bytes,mime)}

 pub fn start(exe:&str,model_path:&str)->Result<Self,String>{Self::start_inner(exe,model_path,None,"cpu")}
 #[cfg(feature="test-hook")]
 pub fn start_with_hook(exe:&str,model_path:&str,ready:mpsc::Sender<()>,resume:mpsc::Receiver<()>)->Result<Self,String>{Self::start_inner(exe,model_path,Some((ready,resume)),"cpu")}
 pub fn start_device(exe:&str,model_path:&str,device:&str)->Result<Self,String>{Self::start_inner(exe,model_path,None,device)}
 pub fn start_lazy(exe:&str,model_path:&str,device:&str)->Result<Self,String>{Self::start_slot(exe,model_path,None,device,true)}
 fn start_inner(exe:&str,model_path:&str,mut hook:Option<(mpsc::Sender<()>,mpsc::Receiver<()>)>,device:&str)->Result<Self,String>{
  Self::start_slot(exe,model_path,hook.take(),device,false)
 }
 fn start_slot(exe:&str,model_path:&str,mut hook:Option<(mpsc::Sender<()>,mpsc::Receiver<()>)>,device:&str,lazy:bool)->Result<Self,String>{
  let (initial_identity,initial_alternate)=Encoder::model_identities(model_path,device)?;let identity=Arc::new(std::sync::RwLock::new((initial_identity,initial_alternate)));let worker_identity=Arc::clone(&identity);let encoder=if lazy {None}else{Some(Encoder::start_device(exe,model_path,device)?)};let model=Arc::new(Mutex::new(ModelSlot{images:false,enabled:true,encoder,exe:exe.to_owned(),path:model_path.to_owned(),device:device.to_owned(),last_used:std::time::Instant::now()}));
  let states:Arc<Mutex<HashMap<PathBuf,State>>>=Arc::new(Mutex::new(HashMap::new()));
  let (sender,receiver)=mpsc::channel::<PathBuf>();
  let counter=Arc::new(AtomicU64::new(0));let worker_counter=Arc::clone(&counter);let worker_sender=sender.clone();
  let queue=Arc::new(crate::model_queue::ModelQueue::new(8));let worker_queue=Arc::clone(&queue);let worker_states=Arc::clone(&states);let worker_model=Arc::clone(&model);
  thread::spawn(move || {while let Ok(dir)=receiver.recv(){
   let (rev,force)={let mut states=worker_states.lock().unwrap();match states.get_mut(&dir){Some(s) if s.revision>s.indexed&&!s.cancelled=>{s.running=true;(s.revision,s.force)},_=>continue}};
   let _prepare_guard=match acquire_prepare_lock(&dir,||worker_states.lock().unwrap().get(&dir).is_some_and(|s|s.revision==rev&&!s.cancelled)){Ok(guard)=>guard,Err(e)=>{if let Some(s)=worker_states.lock().unwrap().get_mut(&dir){s.running=false;if s.revision==rev&&!s.cancelled{s.error=Some(e);}}continue}};
   let result=(||->Result<(String,String,String,bool,Option<String>),String>{
    let guard=atlas_native_storage_contract::workspace_lock(&dir).map_err(|e|e.to_string())?;
    use std::os::unix::fs::MetadataExt;let db_path=dir.canonicalize().map_err(|e|e.to_string())?.join("atlas.sqlite3");let snapshot_meta=std::fs::symlink_metadata(&db_path).map_err(|e|e.to_string())?;if !snapshot_meta.is_file()||snapshot_meta.file_type().is_symlink(){return Err("workspace unavailable".into())}let db=Connection::open_with_flags(&db_path,rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW).map_err(|e|e.to_string())?;db.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e|e.to_string())?;let snapshot_version:i64=db.query_row("PRAGMA data_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;drop(guard);
    let mut stmt=db.prepare("SELECT objects.id, objects.title, COALESCE(search_index.body,''), objects.description FROM objects JOIN search_index ON objects.id=search_index.object_id WHERE NOT (objects.kind='note' AND objects.title='Новая заметка' AND trim(COALESCE(search_index.body,''), char(9)||char(10)||char(13)||' ')='') ORDER BY objects.id").map_err(|e|e.to_string())?;
    let mut rows=Vec::new();for row in stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).map_err(|e|e.to_string())? {if !worker_states.lock().unwrap().get(&dir).is_some_and(|s|s.revision==rev&&!s.cancelled){return Err("indexing cancelled".into())}rows.push(row.map_err(|e|e.to_string())?);}
    drop(stmt);
    let mut image_stmt=db.prepare("SELECT id,title,path FROM objects WHERE kind='file' ORDER BY id").map_err(|e|e.to_string())?;
    let image_rows=image_stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;
    drop(image_stmt);let mut trash_stmt=db.prepare("SELECT id FROM trash ORDER BY id").map_err(|e|e.to_string())?;let trash=trash_stmt.query_map([],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;drop(trash_stmt);if !worker_states.lock().unwrap().get(&dir).is_some_and(|s|s.revision==rev&&!s.cancelled){return Err("indexing cancelled".into())}let fingerprint=source_fingerprint(&db)?;let after:i64=db.query_row("PRAGMA data_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;let current_meta=std::fs::symlink_metadata(&db_path).map_err(|e|e.to_string())?;if after!=snapshot_version||current_meta.file_type().is_symlink()||(snapshot_meta.dev(),snapshot_meta.ino())!=(current_meta.dev(),current_meta.ino()){return Err("workspace changed during preparation".into())}drop(db);
    let sources:Vec<_>=rows.iter().map(|(id,title,body,description)|Source{id,title,body,description}).collect();
    let keep_model=||worker_states.lock().unwrap().get(&dir).is_some_and(|s|s.revision==rev&&!s.cancelled);let (identity,alternate,diagnostic,images_enabled,ane)={let m=acquire_model(&worker_model,&worker_queue,&keep_model,true)?;(m.identity().to_owned(),m.alternate_identity().to_owned(),m.diagnostic().to_owned(),m.supports_images(),m.uses_ane())};let valid=||keep_model()&&worker_identity.read().is_ok_and(|v|v.0==identity);let model=QueuedEncoder{ane,slot:&worker_model,queue:&worker_queue,identity:identity.clone(),alternate,diagnostic,images:images_enabled,valid:&valid};
    let root=dir.canonicalize().map_err(|e|e.to_string())?;
    let worker_current=std::fs::read_to_string(dir.join(".atlas-worker-index/current")).ok();let worker_reconciled=std::fs::read_to_string(dir.join(".atlas-semantic-native/worker-reconciled")).ok()==worker_current;let hidden_image_ids=if !model.images||trash.is_empty()||(worker_current.is_some()&&!worker_reconciled){None}else{Some(atlas_joined_probe::overlay_gen::reusable_image_ids(&dir.join(".atlas-semantic-native"),&model).unwrap_or_default())};
    let images=||image_rows.clone().into_iter().filter(|(id,_,_)|should_read_index_image(id,&trash,hidden_image_ids.as_ref())).filter_map(|(id,title,path)|{let mime=image_mime(&title)?;Some((id,title,path,mime))}).filter(|_|model.images).map(|(id,title,path,mime)|{let target=root.join(path).canonicalize().map_err(|e|e.to_string())?;if !target.starts_with(&root){return Err("Недопустимый путь файла".into())}let metadata=std::fs::metadata(&target).map_err(|e|e.to_string())?;if !metadata.is_file()||metadata.len()>32*1024*1024{return Err(format!("{}Изображение «{}» превышает предел 32 МиБ",atlas_joined_probe::INDEX_ABORT_PREFIX,title))}let bytes=std::fs::read(target).map_err(|e|e.to_string())?;Ok((id,title,bytes,mime.to_owned()))});
    let keep=||worker_states.lock().unwrap().get(&dir).is_some_and(|s|s.revision==rev);let progress=|title:&str,completed:usize,total:usize|{if let Some(s)=worker_states.lock().unwrap().get_mut(&dir){if s.revision==rev{s.progress=Some(json!({"phase":"Индексация текста","current_title":title,"completed":completed,"total":total}));}}};let index_dir=dir.join(".atlas-semantic-native");let mut worker_generation=std::fs::read_to_string(dir.join(".atlas-worker-index/current")).ok();let worker_exists=worker_generation.is_some();let reconciled=std::fs::read_to_string(index_dir.join("worker-reconciled")).ok()==worker_generation;let prepared=if force{atlas_joined_probe::overlay_gen::prepare_fresh_with_trash(&model,&sources,images(),&trash,&index_dir,keep,progress)?}else if worker_exists&&!reconciled{match atlas_joined_probe::overlay_gen::prepare_from_worker(&model,&sources,images(),&trash,&index_dir,&dir.join(".atlas-worker-index"),keep,progress){Ok(Some(prepared))=>prepared,Ok(None)=>{worker_generation=None;atlas_joined_probe::overlay_gen::prepare_with_trash(&model,&sources,images(),&trash,&index_dir,keep,progress)?},Err(e) if !keep()=>return Err(e),Err(_)=>{worker_generation=None;atlas_joined_probe::overlay_gen::prepare_with_trash(&model,&sources,images(),&trash,&index_dir,keep,progress)?}}}else{atlas_joined_probe::overlay_gen::prepare_with_trash(&model,&sources,images(),&trash,&index_dir,keep,progress)?};Ok((prepared.generation,fingerprint,model.identity.clone(),prepared.owned,worker_generation))
   })();
   if let Some((ready,resume))=hook.take(){let _=ready.send(());let _=resume.recv();}
   // Keep generation files alive while another query reads them.
   let fresh_snapshot=if result.is_ok(){Some(fingerprint_snapshot(&dir))}else{None};
   let _model_guard=worker_model.lock().unwrap();
   let workspace_guard=atlas_native_storage_contract::workspace_lock(&dir);
   let mut states=worker_states.lock().unwrap();if let Some(s)=states.get_mut(&dir){s.running=false;match result {Ok((generation,fingerprint,identity,owned,worker_generation)) if s.revision==rev && workspace_guard.is_ok()=>{let fresh=fresh_snapshot.unwrap_or_else(||Err("snapshot unavailable".into())).and_then(|(db,version,fingerprint,identity)|{if fingerprint_snapshot_current(&dir,&db,version,identity)?{Ok(fingerprint)}else{Ok(String::new())}});if fresh.as_deref()!=Ok(fingerprint.as_str()){let index_dir=dir.join(".atlas-semantic-native");if owned {let _=atlas_joined_probe::overlay_gen::discard_prepared(&index_dir,&generation);}match fresh{Ok(_)=>{s.revision=worker_counter.fetch_add(1,Ordering::Relaxed)+1;s.error=None;let _=worker_sender.send(dir.clone());},Err(e)=>s.error=Some(e)}continue}let index_dir=dir.join(".atlas-semantic-native");let alternate=match worker_identity.read(){Ok(value) if value.0==identity=>value.1.clone(),_=>{if owned {let _=atlas_joined_probe::overlay_gen::discard_prepared(&index_dir,&generation);}s.revision=worker_counter.fetch_add(1,Ordering::Relaxed)+1;s.error=None;let _=worker_sender.send(dir.clone());continue}};if let Err(e)=atlas_joined_probe::overlay_gen::validate_prepared_compatible(&index_dir,&generation,&identity,&alternate){if owned {let _=atlas_joined_probe::overlay_gen::discard_prepared(&index_dir,&generation);}if e=="base generation missing"{s.revision=worker_counter.fetch_add(1,Ordering::Relaxed)+1;s.error=None;let _=worker_sender.send(dir.clone());}else{s.error=Some(e)}continue}match publish_sources(&dir.join(".atlas-semantic-native"),&generation){Ok(())=>{if let Some(expected)=worker_generation {if std::fs::read_to_string(dir.join(".atlas-worker-index/current")).ok().as_deref()==Some(expected.as_str()){let path=index_dir.join("worker-reconciled");let temporary=index_dir.join(format!(".worker-reconciled-{}",std::process::id()));let written=std::fs::write(&temporary,expected).and_then(|_|std::fs::rename(&temporary,&path));if let Err(e)=written{eprintln!("Atlas: cannot record reconciled index: {e}");}}}if let Err(e)=cleanup_generations(&dir.join(".atlas-semantic-native"),&generation){eprintln!("Atlas: cannot remove old search index: {e}");}#[cfg(any(feature="test-hook",feature="agent-upload"))] {let marker=dir.join(".atlas-agent-index-dirty");if marker.exists(){if let Err(e)=std::fs::remove_file(marker){s.error=Some(format!("Cannot clear indexing marker: {e}"));continue}}}s.indexed=rev;s.force=false;s.error=None;s.processing.clear()},Err(e)=>s.error=Some(e)}},Ok((generation,_,_,owned,_))=>{if s.revision==rev && workspace_guard.is_err(){s.error=Some("Workspace unavailable".to_owned());}let index_dir=dir.join(".atlas-semantic-native");if owned {let _=atlas_joined_probe::overlay_gen::discard_prepared(&index_dir,&generation);}},Err(e) if s.revision==rev&&e=="workspace changed during preparation"=>{s.revision=worker_counter.fetch_add(1,Ordering::Relaxed)+1;s.error=None;let _=worker_sender.send(dir.clone());},Err(e) if s.revision==rev=>s.error=Some(e),Err(_)=>{}}} else if let Ok((generation,_,_,owned,_))=result {let index_dir=dir.join(".atlas-semantic-native");if owned {let _=atlas_joined_probe::overlay_gen::discard_prepared(&index_dir,&generation);}}
  }});
  Ok(Self {identity,sender,states,model,queue,enabled:Arc::new(std::sync::atomic::AtomicBool::new(true)),counter,model_epoch:Arc::new(AtomicU64::new(0)),cache_instance:uuid::Uuid::new_v4()})
 }

 pub fn protected_identity(&self)->String{self.identity.read().unwrap().0.clone()}
 pub fn protected_build(&self,mut next:impl FnMut()->Result<Option<(String,String,String,String)>,String>,mut image:impl FnMut(&str)->Result<Option<Vec<u8>>,String>,previous:Option<(&atlas_faiss_probe::Index,&Value)>,force:bool,should_continue:impl Fn()->bool,progress:impl Fn(&str,usize,usize))->Result<(Vec<u8>,Value),String>{
  let epoch=self.model_epoch.load(Ordering::Acquire);let identity=self.worker_model_identity()?;let still_current=||self.model_epoch.load(Ordering::Acquire)==epoch && self.worker_model_identity().is_ok_and(|current|current==identity) && should_continue();
  let (alternate,diagnostic,images)={let m=acquire_model(&self.model,&self.queue,&still_current,true)?;(m.alternate_identity().to_owned(),m.diagnostic().to_owned(),m.supports_images())};let model=QueuedEncoder{ane:false,slot:&self.model,queue:&self.queue,identity:identity.clone(),alternate,diagnostic,images,valid:&still_current};let mut builder=atlas_joined_probe::MemoryBuilder::new(&model,previous)?;
  while let Some((id,title,body,description))=next()?{
   if !still_current(){return Err("indexing cancelled".into())}
   builder.push_progress(&model,&Source{id:&id,title:&title,body:&body,description:&description},&still_current,&progress)?;
   if model.images {if let Some(mime)=image_mime(&title){match image(&id){Ok(Some(bytes))=>{if let Err(e)=builder.push_image(&model,&id,&title,&bytes,mime){if force||atlas_joined_probe::index_abort_error(&e){return Err(format!("{e} ({title})"))}eprintln!("Atlas: image indexing skipped: {e}");}},Ok(None)=>{},Err(e)=>{if force||atlas_joined_probe::index_abort_error(&e){return Err(format!("{e} ({title})"))}eprintln!("Atlas: image indexing skipped: {e}")}}}}
  }
  if !still_current(){return Err("indexing cancelled".into())}builder.finish(&model)
 }

 /// Experimental segmented build.  The caller publishes only after this returns.
 pub fn protected_build_segments(&self,mut next:impl FnMut()->Result<Option<(String,String,String,String,bool)>,String>,mut image:impl FnMut(&str,bool)->Result<Option<Vec<u8>>,String>,emit:impl FnMut(Vec<u8>,Value)->Result<(),String>,reuse:impl FnMut(&str)->Result<Option<[f32;512]>,String>,reuse_active:bool,should_continue:impl Fn()->bool)->Result<usize,String>{
  let epoch=self.model_epoch.load(Ordering::Acquire);let identity=self.worker_model_identity()?;let still_current=||self.model_epoch.load(Ordering::Acquire)==epoch&&self.worker_model_identity().is_ok_and(|current|current==identity)&&should_continue();
  let (alternate,diagnostic,images)={let m=acquire_model(&self.model,&self.queue,&still_current,true)?;(m.alternate_identity().to_owned(),m.diagnostic().to_owned(),m.supports_images())};let model=QueuedEncoder{ane:false,slot:&self.model,queue:&self.queue,identity:identity.clone(),alternate,diagnostic,images,valid:&still_current};let reusable=atlas_joined_probe::semantic_segments::ReuseEncoder::with_policy(&model,reuse,reuse_active);let mut builder=atlas_joined_probe::semantic_segments::SegmentBuilder::new(&reusable,emit)?;
  while let Some((id,title,body,description,hidden))=next()?{if !still_current(){return Err("indexing cancelled".into())}builder.push_with_hidden(&Source{id:&id,title:&title,body:&body,description:&description},hidden,&still_current)?;if images{if let Some(mime)=image_mime(&title){let result=image(&id,hidden).and_then(|bytes|match bytes{Some(bytes)=>builder.push_image_with_hidden(&id,&title,&bytes,mime,hidden,&still_current),None=>Ok(())});if let Err(error)=result{if !reuse_active||atlas_joined_probe::index_abort_error(&error)||!still_current(){return Err(format!("{error} ({title})"))}eprintln!("Atlas: image indexing skipped: {error}");}}}}
  if !still_current(){return Err("indexing cancelled".into())}builder.finish()
 }
 /// The callback reads segments from an independently opened encrypted vault.
 pub fn protected_search_segments(&self,q:&str,mut search:impl FnMut(&[f32;512])->Result<Vec<Value>,String>)->Result<Vec<Value>,String>{let model=acquire(&self.model,&self.queue)?;let vector:[f32;512]=model.encode(q,true)?.try_into().map_err(|_|"invalid dimensions")?;drop(model);let rows=search(&vector)?;Ok(rows.into_iter().map(|v|{let score=v["score"].clone();let chunks=if v["field"]=="title"{vec![]}else{vec![json!({"text":v["text"],"start":v["start"],"end":v["end"],"field":v["field"],"score":score})]};json!({"id":v["id"],"title":v["title"],"chunks":chunks,"score":score})}).collect())}
 pub fn protected_build_delta(&self,base:atlas_faiss_probe::Index,base_meta:&Value,previous:Option<(&[u8],&Value)>,next:impl FnMut()->Result<Option<(String,String,String,String)>,String>,image:impl FnMut(&str)->Result<Option<Vec<u8>>,String>,trash:&[String],should_continue:impl Fn()->bool,progress:impl Fn(&str,usize,usize))->Result<(Vec<u8>,Value,Option<(Vec<u8>,Value)>),String>{let epoch=self.model_epoch.load(Ordering::Acquire);let identity=self.worker_model_identity()?;let still_current=||self.model_epoch.load(Ordering::Acquire)==epoch&&self.worker_model_identity().is_ok_and(|current|current==identity)&&should_continue();let (alternate,diagnostic,images)={let m=acquire_model(&self.model,&self.queue,&still_current,true)?;(m.alternate_identity().to_owned(),m.diagnostic().to_owned(),m.supports_images())};let model=QueuedEncoder{ane:false,slot:&self.model,queue:&self.queue,identity:identity.clone(),alternate,diagnostic,images,valid:&still_current};let result=atlas_joined_probe::protected_overlay::prepare(&model,base,base_meta,previous,next,image,trash,&still_current,progress)?;if !still_current(){return Err("indexing cancelled".into())}Ok(result)}
 pub fn protected_search_delta(&self,index:&atlas_joined_probe::protected_overlay::SearchIndex,q:&str,ids:Option<&[String]>)->Result<Vec<Value>,String>{let model=acquire(&self.model,&self.queue)?;let rows=atlas_joined_probe::protected_overlay::search(&model,index,q,ids,128)?;Ok(rows.into_iter().map(|v|{let score=v["score"].clone();let chunks=if v["field"]=="title"{vec![]}else{vec![json!({"text":v["text"],"start":v["start"],"end":v["end"],"field":v["field"],"score":score})]};json!({"id":v["id"],"title":v["title"],"chunks":chunks,"score":score})}).collect())}
 pub fn protected_search(&self,index:&atlas_faiss_probe::Index,meta:&Value,q:&str,ids:Option<&[String]>)->Result<Vec<Value>,String>{let model=acquire(&self.model,&self.queue)?;let rows=atlas_joined_probe::search_memory(&model,index,meta,q,ids,128)?;Ok(rows.into_iter().map(|v|{let score=v["score"].clone();let chunks=if v["field"]=="title"{vec![]}else{vec![json!({"text":v["text"],"start":v["start"],"end":v["end"],"field":v["field"],"score":score})]};json!({"id":v["id"],"title":v["title"],"chunks":chunks,"score":score})}).collect())}
 pub fn ensure(&self,dir:&Path)->Result<(),String>{
  let pending={let mut states=self.states.lock().unwrap();if states.contains_key(dir){false}else{states.insert(dir.to_owned(),State{revision:self.counter.fetch_add(1,Ordering::Relaxed)+1,..State::default()});true}};
  if pending && self.enabled.load(Ordering::Acquire) {self.sender.send(dir.to_owned()).map_err(|e|e.to_string())?}
  #[cfg(any(feature="test-hook",feature="agent-upload"))]
  if !pending && dir.join(".atlas-agent-index-dirty").exists() {let ready=self.states.lock().map_err(|_|"state unavailable")?.get(dir).is_some_and(|s|s.indexed>0&&s.indexed==s.revision&&!s.running);if ready {self.enqueue(dir,None)?;}}
  Ok(())
 }
 #[cfg(feature="test-hook")]
 pub fn with_model_lock_for_test(&self,ready:mpsc::Sender<()>,resume:mpsc::Receiver<()>){let _guard=self.model.lock().unwrap();let _=ready.send(());let _=resume.recv();}
 pub fn close(&self,dir:&Path)->Result<(),String>{let mut states=self.states.lock().unwrap();if !states.get(dir).is_some_and(|s|s.cancelled){states.remove(dir);}Ok(())}
 pub fn enqueue(&self,dir:&Path,id:Option<&str>)->Result<(),String>{
  #[cfg(feature="test-hook")] if std::env::var_os("ATLAS_TEST_FAIL_AGENT_ENQUEUE").is_some_and(|p|std::path::Path::new(&p).exists()){return Err("injected enqueue failure".into())}
  {let mut states=self.states.lock().unwrap();let s=states.entry(dir.to_owned()).or_default();s.revision=self.counter.fetch_add(1,Ordering::Relaxed)+1;s.error=None;s.progress=None;if let Some(id)=id {if !s.processing.iter().any(|x|x==id){s.processing.push(id.to_owned())}}}
  if self.enabled.load(Ordering::Acquire) {self.sender.send(dir.to_owned()).map_err(|e|e.to_string())?;}Ok(())
 }
 pub fn resume(&self,dir:&Path)->Result<(),String>{if let Some(s)=self.states.lock().unwrap().get_mut(dir){if s.running&&s.cancelled{return Err("Индексация останавливается".into())}s.cancelled=false;}self.enqueue(dir,None)}
 pub fn rebuild_fresh(&self,dir:&Path)->Result<(),String>{if !self.index_enabled(){return Err("Включите поиск по смыслу в настройках".into())} {let mut states=self.states.lock().unwrap();let s=states.entry(dir.to_owned()).or_default();if s.running{return Err("Дождитесь завершения текущей индексации".into())}s.force=true;s.cancelled=false;}self.enqueue(dir,None)}
 pub fn cancel(&self,dir:&Path){if let Some(s)=self.states.lock().unwrap().get_mut(dir){s.force=false;s.revision=self.counter.fetch_add(1,Ordering::Relaxed)+1;s.cancelled=true;s.progress=None;s.processing.clear();s.error=None;}}
 pub fn revision(&self,dir:&Path)->Option<u64>{let states=self.states.lock().ok()?;let s=states.get(dir)?;if s.indexed>0 && s.indexed==s.revision && s.error.is_none(){Some(s.revision)}else{None}}
 pub fn wait_ready(&self,dir:&Path,cancelled:impl Fn()->bool,progress:impl Fn())->Result<u64,String>{self.ensure(dir)?;let mut announced=false;loop{atlas_llama_probe::remaining_search_time()?;if cancelled(){return Err("Поиск остановлен".into())}if let Some(revision)=self.revision(dir){return Ok(revision)}let status=self.status(dir);if status["cancelled"]==true||status["stopping"]==true{return Err("Индексация остановлена".into())}if !self.index_enabled(){return Err("Семантический поиск выключен".into())}if status["indexing"]!=true{let message=status["message"].as_str().filter(|s|!s.is_empty()).unwrap_or("Индекс поиска недоступен");return Err(message.into())}if !announced{progress();announced=true}std::thread::sleep(std::time::Duration::from_millis(150));}}
 pub fn status(&self,dir:&Path)->Value{let states=self.states.lock().unwrap();match states.get(dir){None=>json!({"available":true,"message":"","processing_ids":[],"failed_ids":[]}),Some(s)=>json!({"available":s.indexed==s.revision&&s.indexed>0&&s.error.is_none(),"message":s.error.clone().map(|e|e.strip_prefix(atlas_joined_probe::INDEX_ABORT_PREFIX).unwrap_or(&e).to_owned()).unwrap_or_else(||if s.cancelled {"Индексация остановлена".to_owned()}else if s.indexed!=s.revision {"Подготовка семантического поиска".to_string()} else {String::new()}),"indexing":(self.index_enabled()&&s.indexed!=s.revision&&s.error.is_none()&&!s.cancelled)||s.running,"cancelled":s.cancelled&&!s.running,"stopping":s.cancelled&&s.running,"progress":if s.cancelled&&s.running{Some(json!({"phase":"Останавливаем…","current_title":null,"completed":null,"total":null}))}else{s.progress.clone()},"processing_ids":s.processing,"failed_ids":if s.error.is_some(){s.processing.clone()}else{vec![]}})}}
 pub fn search(&self,dir:&Path,query:&str,ids:Option<&[String]>)->Result<Vec<Value>,String>{
  let rev={let states=self.states.lock().unwrap();let s=states.get(dir).ok_or("index unavailable")?;if s.indexed==0||s.indexed!=s.revision||s.error.is_some(){return Err("index unavailable".into())}s.revision};
  let model=acquire(&self.model,&self.queue)?;let vector:[f32;512]=model.encode(query,true)?.try_into().map_err(|_|"invalid dimensions")?;let filter=ids.map(|v|v.iter().map(String::as_str).collect::<Vec<_>>());let rows={let _guard=atlas_native_storage_contract::workspace_lock(dir).map_err(|e|e.to_string())?;match atlas_joined_probe::overlay_gen::search_vector(model.identity(),&dir.join(".atlas-semantic-native"),&vector,filter.as_deref(),128){Err(e) if e=="model key mismatch"||e=="model mismatch"=>atlas_joined_probe::overlay_gen::search_vector(model.alternate_identity(),&dir.join(".atlas-semantic-native"),&vector,filter.as_deref(),128)?,result=>result?}};
  let states=self.states.lock().unwrap();let state=states.get(dir).ok_or("index unavailable")?;if state.revision!=rev||state.indexed!=rev{return Err("index changed".into())}
  Ok(rows.into_iter().map(|v|{let score=v["score"].clone();let chunks=if v["field"]=="title"{vec![]}else{vec![json!({"text":v["text"],"start":v["start"],"end":v["end"],"field":v["field"],"score":score})]};json!({"id":v["id"],"title":v["title"],"chunks":chunks,"score":score})}).collect())
 }
}

#[cfg(test)]
mod lifecycle_tests {
 use super::*;
 #[test] fn image_model_crash_aborts_index(){let e=super::index_abort("model process exited");assert!(atlas_joined_probe::index_abort_error(&e));}
 fn idle_service()->SemanticService{SemanticService{identity:Arc::new(std::sync::RwLock::new((String::new(),String::new()))),sender:mpsc::channel().0,states:Arc::new(Mutex::new(HashMap::new())),model:Arc::new(Mutex::new(ModelSlot{images:false,enabled:true,encoder:None,exe:String::new(),path:String::new(),device:String::new(),last_used:std::time::Instant::now()})),queue:Arc::new(crate::model_queue::ModelQueue::new(8)),enabled:Arc::new(std::sync::atomic::AtomicBool::new(true)),counter:Arc::new(AtomicU64::new(0)),model_epoch:Arc::new(AtomicU64::new(0)),cache_instance:uuid::Uuid::new_v4()}}
 #[test] fn external_index_can_cancel_while_model_busy(){let service=idle_service();let _held=service.queue.acquire(std::time::Instant::now()+std::time::Duration::from_secs(1),||false).unwrap();let result=service.worker_encode_index("","x",||false);assert_eq!(result.err().as_deref(),Some("cancelled"));}
 #[test] fn chat_waits_for_pending_index_and_returns_ready_revision(){let service=idle_service();let path=PathBuf::from("/tmp/chat-index-wait-test");service.states.lock().unwrap().insert(path.clone(),State{revision:2,indexed:1,..State::default()});let copy=service.clone();let target=path.clone();let t=std::thread::spawn(move||copy.wait_ready(&target,||false,||{}));std::thread::sleep(std::time::Duration::from_millis(30));assert!(!t.is_finished());service.states.lock().unwrap().get_mut(&path).unwrap().indexed=2;assert_eq!(t.join().unwrap().unwrap(),2);}
 #[test] fn chat_does_not_wait_for_failed_or_cancelled_index(){let service=idle_service();let path=PathBuf::from("/tmp/chat-index-failure-test");service.states.lock().unwrap().insert(path.clone(),State{revision:2,indexed:1,error:Some("failure".into()),..State::default()});assert_eq!(service.wait_ready(&path,||false,||{}).unwrap_err(),"failure");let mut states=service.states.lock().unwrap();let state=states.get_mut(&path).unwrap();state.error=None;state.cancelled=true;drop(states);assert_eq!(service.wait_ready(&path,||false,||{}).unwrap_err(),"Индексация остановлена");}
 #[test]
 fn locked_model_is_not_unloaded() {
  let service=SemanticService{identity:Arc::new(std::sync::RwLock::new((String::new(),String::new()))),sender:mpsc::channel().0,states:Arc::new(Mutex::new(HashMap::new())),model:Arc::new(Mutex::new(ModelSlot{images:false,enabled:true,encoder:None,exe:String::new(),path:String::new(),device:String::new(),last_used:std::time::Instant::now()})),queue:Arc::new(crate::model_queue::ModelQueue::new(8)),enabled:Arc::new(std::sync::atomic::AtomicBool::new(true)),counter:Arc::new(AtomicU64::new(0)),model_epoch:Arc::new(AtomicU64::new(0)),cache_instance:uuid::Uuid::new_v4()};
  let dir=PathBuf::from("/tmp/atlas-status-test");
  service.states.lock().unwrap().insert(dir.clone(),State{revision:2,indexed:1,..State::default()});
  assert_eq!(service.status(&dir)["indexing"],true);
  service.enabled.store(false,Ordering::Release);assert_eq!(service.status(&dir)["indexing"],false);
  service.enabled.store(true,Ordering::Release);service.states.lock().unwrap().get_mut(&dir).unwrap().error=Some("error".into());assert_eq!(service.status(&dir)["indexing"],false);
  service.states.lock().unwrap().remove(&dir);assert_ne!(service.status(&dir)["indexing"],true);
  let held=service.model.lock().unwrap();
  assert!(!service.unload_if_idle(std::time::Duration::ZERO));
  drop(held);
  assert!(service.unload_if_idle(std::time::Duration::ZERO));
 }
 #[test]
 fn changing_variant_updates_identity_and_missing_model_preserves_it() {
  let dir=std::env::temp_dir().join(format!("atlas-variant-unit-{}",uuid::Uuid::new_v4()));
  std::fs::create_dir(&dir).unwrap();
  let bf=dir.join("bf.gguf");let q8=dir.join("q8.gguf");
  std::fs::write(&bf,b"bf16").unwrap();std::fs::write(&q8,b"q8").unwrap();
  let service=SemanticService::start_lazy("unused",bf.to_str().unwrap(),"cpu").unwrap();
  let before=service.worker_model_identity().unwrap();
  assert!(service.reconfigure_model(Some(dir.join("missing").to_str().unwrap()),"cpu",true).is_err());
  assert_eq!(service.worker_model_identity().unwrap(),before);
  service.reconfigure_model(Some(q8.to_str().unwrap()),"cpu",true).unwrap();
  assert_ne!(service.worker_model_identity().unwrap(),before);
  assert_eq!(service.worker_model_identity().unwrap(),Encoder::model_identity(q8.to_str().unwrap(),"cpu").unwrap());
  std::fs::remove_dir_all(dir).unwrap();
 }
 #[test]
 #[ignore = "requires verified Q8 and BF16 model files"]
 fn compatible_variant_preserves_ready_index_and_invalidates_running_work() {
  let q8=std::env::var("ATLAS_TEST_Q8_MODEL").unwrap();let bf=std::env::var("ATLAS_TEST_BF16_MODEL").unwrap();
  let identities=Encoder::model_identities(&q8,"cpu").unwrap();let (sender,receiver)=mpsc::channel();
  let service=SemanticService{identity:Arc::new(std::sync::RwLock::new(identities)),sender,states:Arc::new(Mutex::new(HashMap::new())),model:Arc::new(Mutex::new(ModelSlot{images:false,enabled:true,encoder:None,exe:String::new(),path:q8.clone(),device:"cpu".into(),last_used:std::time::Instant::now()})),queue:Arc::new(crate::model_queue::ModelQueue::new(8)),enabled:Arc::new(std::sync::atomic::AtomicBool::new(true)),counter:Arc::new(AtomicU64::new(100)),model_epoch:Arc::new(AtomicU64::new(0)),cache_instance:uuid::Uuid::new_v4()};
  let dir=PathBuf::from("/not-a-real-workspace");service.states.lock().unwrap().insert(dir.clone(),State{revision:7,indexed:7,..State::default()});
  service.reconfigure_model(Some(&bf),"metal",true).unwrap();
  assert_eq!(service.revision(&dir),Some(7),"a ready compatible index must not be invalidated");assert!(receiver.try_recv().is_err(),"a ready compatible index must not be queued");
  service.states.lock().unwrap().get_mut(&dir).unwrap().running=true;
  service.reconfigure_model(Some(&q8),"cpu",true).unwrap();
  assert_ne!(service.states.lock().unwrap().get(&dir).unwrap().revision,7,"active work must be invalidated");assert_eq!(receiver.try_recv().unwrap(),dir);
 }
 #[test]
 #[ignore = "requires local embedding model and llama-server"]
 fn real_model_unloads_and_reloads() {
  let exe=std::env::var("ATLAS_TEST_LLAMA_SERVER").unwrap();let path=std::env::var("ATLAS_TEST_EMBEDDING_MODEL").unwrap();
  let service=SemanticService::start_device(&exe,&path,"cpu").unwrap();
  assert_eq!(service.worker_encode("test",true).unwrap().len(),512);
  assert!(service.unload_if_idle(std::time::Duration::ZERO));
  assert!(service.model.lock().unwrap().encoder.is_none());
  assert_eq!(service.worker_encode("test",true).unwrap().len(),512);
  assert!(service.model.lock().unwrap().encoder.is_some());
 }
}

#[cfg(test)] mod image_validation_tests { use super::*; #[test] fn valid_and_corrupted_png(){let img=image::RgbaImage::new(2,2);let mut out=std::io::Cursor::new(Vec::new());image::DynamicImage::ImageRgba8(img).write_to(&mut out,image::ImageFormat::Png).unwrap();let bytes=out.into_inner();assert!(validate_image(&bytes,"image/png").is_ok());assert!(validate_image(&bytes[..bytes.len()/2],"image/png").is_err());assert!(validate_image(&bytes,"image/jpeg").is_err());} #[test] fn supported_formats_validate(){for (format,mime) in [(image::ImageFormat::Png,"image/png"),(image::ImageFormat::Jpeg,"image/jpeg"),(image::ImageFormat::WebP,"image/webp"),(image::ImageFormat::Gif,"image/gif")]{let img=image::DynamicImage::ImageRgb8(image::RgbImage::new(8,8));let mut out=std::io::Cursor::new(Vec::new());img.write_to(&mut out,format).unwrap();let bytes=out.into_inner();assert!(validate_image(&bytes,mime).is_ok(),"{mime}");assert!(validate_image(&bytes[..bytes.len()/2],mime).is_err(),"{mime}");}} #[test] fn oversized_input_is_rejected(){assert!(validate_image(&vec![0;32*1024*1024+1],"image/png").is_err());} }

#[cfg(test)] mod image_cost_benchmark {#[test] #[ignore] fn synthetic_png_decode(){use image::{DynamicImage,RgbImage,ImageFormat};let mut data=Vec::new();DynamicImage::ImageRgb8(RgbImage::from_fn(2048,2048,|x,y|image::Rgb([(x%251) as u8,(y%251) as u8,((x*y)%251) as u8]))).write_to(&mut std::io::Cursor::new(&mut data),ImageFormat::Png).unwrap();let start=std::time::Instant::now();for _ in 0..5 {super::validate_image(&data,"image/png").unwrap()}eprintln!("PNG bytes {} total {:?} count 5",data.len(),start.elapsed());}}

#[cfg(test)] mod hidden_image_read_tests {
 #[test] fn skips_unindexed_deleted_image_before_read(){let trash=vec!["deleted".to_owned(),"cached".to_owned()];let cached=std::collections::HashSet::from(["cached".to_owned()]);let mut read=Vec::new();for id in ["deleted","cached","active"]{if super::should_read_index_image(id,&trash,Some(&cached)){read.push(id)}}assert_eq!(read,["cached","active"]);assert!(super::should_read_index_image("deleted",&trash,None));}
}

#[cfg(test)] mod fingerprint_snapshot_tests {use super::*;
 #[test] #[ignore = "requires local model and llama-server"] fn mutation_before_publish_retries_without_stale_results(){let exe=std::env::var("ATLAS_TEST_LLAMA_SERVER").unwrap();let model=std::env::var("ATLAS_TEST_EMBEDDING_MODEL").unwrap();let root=std::env::temp_dir().join(format!("atlas-semantic-publish-{}",uuid::Uuid::new_v4()));atlas_native_storage_contract::create_workspace(&root).unwrap();let id=atlas_native_storage_contract::execute(&["atlas".into(),"create-note".into(),root.to_string_lossy().into_owned(),"title".into(),"начальный материал о погоде".into()]).unwrap()["id"].as_str().unwrap().to_owned();let(ready_tx,ready_rx)=mpsc::channel();let(resume_tx,resume_rx)=mpsc::channel();let service=SemanticService::start_with_hook(&exe,&model,ready_tx,resume_rx).unwrap();service.enqueue(&root,None).unwrap();ready_rx.recv_timeout(std::time::Duration::from_secs(120)).unwrap();{let _lock=atlas_native_storage_contract::workspace_lock(&root).unwrap();atlas_native_storage_contract::execute(&["atlas".into(),"update-note".into(),root.to_string_lossy().into_owned(),id,"title".into(),"новое содержимое про уникального енота".into()]).unwrap();}resume_tx.send(()).unwrap();let until=std::time::Instant::now()+std::time::Duration::from_secs(120);while service.status(&root)["available"]!=true{assert!(std::time::Instant::now()<until,"{:?}",service.status(&root));std::thread::sleep(std::time::Duration::from_millis(100));}let result=service.search(&root,"уникального енота",None).unwrap();assert!(result.iter().any(|r|r.to_string().contains("енот")),"{result:?}");assert!(!result.iter().any(|r|r.to_string().contains("погод")));service.close(&root).unwrap();drop(service);std::fs::remove_dir_all(root).unwrap();}

 #[test] fn commit_between_source_queries_is_rejected(){let root=std::env::temp_dir().join(format!("atlas-semantic-race-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let path=root.join("atlas.sqlite3");let writer=Connection::open(&path).unwrap();writer.execute_batch("CREATE TABLE objects(id TEXT,title TEXT,kind TEXT,path TEXT,description TEXT);CREATE TABLE search_index(object_id TEXT,body TEXT);CREATE TABLE trash(id TEXT,deleted_at REAL);INSERT INTO objects VALUES('a','title','note','notes/a.md','');INSERT INTO search_index VALUES('a','text');").unwrap();let(db,_,fingerprint,_)=fingerprint_snapshot_with(&root,|query|{if query==0{writer.execute("UPDATE search_index SET body='new'",[]).unwrap();}}).unwrap();assert_eq!(fingerprint,"");drop(db);drop(writer);std::fs::remove_dir_all(root).unwrap();}

 #[test] fn detects_commits_and_database_replacement(){let root=std::env::temp_dir().join(format!("atlas-semantic-snapshot-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let path=root.join("atlas.sqlite3");let writer=Connection::open(&path).unwrap();writer.execute_batch("CREATE TABLE objects(id TEXT,title TEXT,kind TEXT,path TEXT,description TEXT);CREATE TABLE search_index(object_id TEXT,body TEXT);CREATE TABLE trash(id TEXT,deleted_at REAL);INSERT INTO objects VALUES('a','title','note','notes/a.md','');INSERT INTO search_index VALUES('a','text');").unwrap();let(db,version,fingerprint,identity)=fingerprint_snapshot(&root).unwrap();assert!(!fingerprint.is_empty());assert!(fingerprint_snapshot_current(&root,&db,version,identity).unwrap());writer.execute("UPDATE search_index SET body='changed'",[]).unwrap();assert!(!fingerprint_snapshot_current(&root,&db,version,identity).unwrap());drop(db);let(db,version,_,identity)=fingerprint_snapshot(&root).unwrap();std::fs::rename(&path,root.join("old.sqlite3")).unwrap();let replacement=Connection::open(&path).unwrap();assert!(!fingerprint_snapshot_current(&root,&db,version,identity).unwrap());drop(replacement);drop(db);drop(writer);std::fs::remove_dir_all(root).unwrap();}
}
