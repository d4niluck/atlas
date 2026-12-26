//! Local trash recovery in a child pinned to the selected workspace.
#[path="native_purge.rs"] mod native_purge;
#[path="fd_index_store.rs"] mod fd_index_store;
use std::{fs,io::{self,Read,Write},os::fd::AsRawFd,path::Path};

use serde_json::{json,Value};use sha2::{Digest,Sha256};
type R<T>=Result<T,Box<dyn std::error::Error>>;

pub fn run()->R<Value>{
 let _guard=atlas_native_storage_contract::workspace_lock(Path::new("."))?;
 if crate::legacy::marked(Path::new(".")){return Err(crate::legacy::MESSAGE.into())}
 atlas_native_storage_contract::validate_database_files(Path::new("."))?;
 let tracker=&mut RevisionTracker::new()?;

  if !tracker.purge_stages_cleaned{cleanup_purge_stages()?;tracker.purge_stages_cleaned=true;}
  let cutoff=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs_f64()-86400.0;
  let expired:bool=tracker.db.query_row("SELECT EXISTS(SELECT 1 FROM trash WHERE deleted_at <= ?)",[cutoff],|r|r.get(0))?;
  let pending=purge_pending()?;let had_pending=pending.is_some();
  if expired||had_pending {
   let data=match pending{Some(data)=>data,None=>begin_purge(tracker,cutoff)?};
   let saved_cutoff=data["cutoff"].as_f64().ok_or("invalid purge cutoff")?;
   let initial_counter=purge_version(&tracker.db)?;
   drop(_guard);
   #[cfg(feature="test-hook")] if let Some(path)=std::env::var_os("ATLAS_TEST_PURGE_REVISION_BARRIER") {let dir=Path::new(&path);if std::env::var_os("ATLAS_TEST_PURGE_REVISION_REQUIRE_ENABLED").is_none()||dir.join("enabled").exists(){fs::write(dir.join("ready"),b"ready")?;let started=std::time::Instant::now();while !dir.join("go").exists()&&started.elapsed()<std::time::Duration::from_secs(30){std::thread::sleep(std::time::Duration::from_millis(10));}}}
   let before=tracker.revision()?;
   let _purge_guard=purge_commit_guard(initial_counter,&tracker.db)?;
   if let Some(id)=data["purge_id"].as_str(){atlas_native_storage_contract::purge_trash_rows_before_with_proof(Path::new("."),saved_cutoff,id,&before,initial_counter.0)?;}else{atlas_native_storage_contract::purge_trash_rows_before(Path::new("."),saved_cutoff)?;}
   recover_purged_files(tracker,&data)?;
   let purge_counter=purge_version(&tracker.db)?;
   drop(_purge_guard);
   let after=tracker.revision()?;
   let _proof_guard=purge_commit_guard(purge_counter,&tracker.db)?;
   if let Some(id)=data["purge_id"].as_str(){
    if let Some((original,counter))=load_purge_proof(&tracker.db,id)? {
     let original_hash=original.split_once(':').map(|v|v.1);let after_parts=after.split_once(':');
     if counter==purge_counter.0&&after_parts.is_some_and(|(n,h)|n.parse::<i64>().ok()==Some(counter)&&Some(h)==original_hash){tracker.purge_revision=Some((original,after.clone()));}
    }
   }else if before!=after{let original=tracker.purge_revision.as_ref().filter(|(_,previous)|*previous==before).map(|(original,_)|original.clone()).unwrap_or(before);tracker.purge_revision=Some((original,after));}
   drop(_proof_guard);
   #[cfg(feature="test-hook")] if let Some(path)=std::env::var_os("ATLAS_TEST_PURGE_COMPACTION_BARRIER") {let dir=Path::new(&path);fs::write(dir.join("ready"),b"ready")?;let started=std::time::Instant::now();while !dir.join("go").exists()&&started.elapsed()<std::time::Duration::from_secs(30){std::thread::sleep(std::time::Duration::from_millis(10));}}

   compact_native_orphans(tracker,purge_counter)?;
   let _finish_guard=purge_commit_guard(purge_counter,&tracker.db)?;
   finish_purge()?;
  }
  return Ok(json!({"purged":expired||had_pending}))
 }

struct RevisionTracker {db:rusqlite::Connection,data_version:i64,revision:String,native_ready:Option<(String,String)>,native_check:Option<NativeCheck>,purge_revision:Option<(String,String)>,purge_stages_cleaned:bool}
impl RevisionTracker {
 fn new()->R<Self>{let db=rusqlite::Connection::open_with_flags("atlas.sqlite3",rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW)?;db.execute_batch("BEGIN IMMEDIATE; CREATE TABLE IF NOT EXISTS atlas_content_revision(id INTEGER PRIMARY KEY CHECK(id=1),revision INTEGER NOT NULL); INSERT OR IGNORE INTO atlas_content_revision VALUES(1,0); CREATE TRIGGER IF NOT EXISTS atlas_revision_objects_insert AFTER INSERT ON objects BEGIN UPDATE atlas_content_revision SET revision=revision+1 WHERE id=1; END; CREATE TRIGGER IF NOT EXISTS atlas_revision_objects_update AFTER UPDATE ON objects BEGIN UPDATE atlas_content_revision SET revision=revision+1 WHERE id=1; END; CREATE TRIGGER IF NOT EXISTS atlas_revision_objects_delete AFTER DELETE ON objects BEGIN UPDATE atlas_content_revision SET revision=revision+1 WHERE id=1; END; CREATE TRIGGER IF NOT EXISTS atlas_revision_trash_insert AFTER INSERT ON trash BEGIN UPDATE atlas_content_revision SET revision=revision+1 WHERE id=1; END; CREATE TRIGGER IF NOT EXISTS atlas_revision_trash_update AFTER UPDATE ON trash BEGIN UPDATE atlas_content_revision SET revision=revision+1 WHERE id=1; END; CREATE TRIGGER IF NOT EXISTS atlas_revision_trash_delete AFTER DELETE ON trash BEGIN UPDATE atlas_content_revision SET revision=revision+1 WHERE id=1; END; COMMIT;")?;Ok(Self{db,data_version:-1,revision:String::new(),native_ready:None,native_check:None,purge_revision:None,purge_stages_cleaned:false})}
 fn revision(&mut self)->R<String>{let dv:i64=self.db.query_row("PRAGMA data_version",[],|r|r.get(0))?;if dv!=self.data_version{#[cfg(feature="test-hook")] SCAN_COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed);let counter:i64=self.db.query_row("SELECT revision FROM atlas_content_revision WHERE id=1",[],|r|r.get(0))?;let mut stmt=self.db.prepare("SELECT objects.id,objects.title,COALESCE(search_index.body,''),objects.description,length(CAST(COALESCE(search_index.body,'') AS BLOB))+length(CAST(objects.description AS BLOB)) FROM objects JOIN search_index ON objects.id=search_index.object_id WHERE objects.id NOT IN (SELECT id FROM trash) ORDER BY objects.id")?;let mut rows=stmt.query([])?;let mut hash=Sha256::new();while let Some(row)=rows.next()?{if row.get::<_,i64>(4)?>document_limit(){return Err("document exceeds worker memory limit".into())}let item=json!({"id":row.get::<_,String>(0)?,"title":row.get::<_,String>(1)?,"body":row.get::<_,String>(2)?,"description":row.get::<_,String>(3)?});let value=serde_json::to_vec(&item)?;hash.update((value.len() as u64).to_be_bytes());hash.update(value)}self.revision=format!("{counter}:{:x}",hash.finalize());self.data_version=dv;}Ok(self.revision.clone())}
}
#[cfg(feature="test-hook")] static SCAN_COUNT:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
thread_local! { static READY_CANCEL:std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>=const {std::cell::RefCell::new(None)}; static READY_GATE:std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>=const {std::cell::RefCell::new(None)}; }
impl Drop for PurgeGuard {fn drop(&mut self){if let Some(gate)=&self.gate{gate.store(false,std::sync::atomic::Ordering::SeqCst)}}}
impl NativeCache {
 fn load(model:&str,alternate:Option<&str>)->R<Self>{
  let root=Path::new(".atlas-semantic-native");
  let generation=String::from_utf8(read_worker_bytes(&root.join("current"),256)?)?;
  if !valid_worker_generation(&generation){return Err("invalid native index generation".into())}
  let active=root.join(&generation);
  let manifest_path=active.join("overlay.json");
  let manifest=match fs::symlink_metadata(&manifest_path){
   Err(e) if e.kind()==io::ErrorKind::NotFound=>None,
   Err(e)=>return Err(e.into()),
   Ok(_)=>{
    let bytes=read_worker_bytes(&manifest_path,100_000_000)?;
    let expected=String::from_utf8(read_worker_bytes(&active.join("overlay.sha256"),256)?)?;
    if hash_bytes(&bytes)!=expected{return Err("native overlay checksum mismatch".into())}
    Some(serde_json::from_slice::<Value>(&bytes)?)
   }
  };
  let base_dir=if let Some(ref m)=manifest{
   let name=m["base_generation"].as_str().filter(|s|valid_worker_generation(s)).ok_or("invalid native base generation")?;
   let path=root.join(name);
   match fs::symlink_metadata(&path){
    Err(e) if e.kind()==io::ErrorKind::NotFound=>active.clone(),
    Err(e)=>return Err(e.into()),
    Ok(meta) if meta.is_dir()&&!meta.file_type().is_symlink()=>path,
    Ok(_)=>return Err("invalid native base directory".into())
   }
  }else{active.clone()};
  let meta_bytes=read_worker_bytes(&base_dir.join("metadata.json"),200_000_000)?;
  let meta:Value=serde_json::from_slice(&meta_bytes)?;
  let key=meta["key"].as_str().ok_or("invalid native index identity")?;
  if !atlas_llama_probe::index_keys_compatible(key,model)&&!alternate.is_some_and(|a|atlas_llama_probe::index_keys_compatible(key,a)){return Err("incompatible native index".into())}
  let rows=meta["records"].as_array().ok_or("invalid native index records")?;
  let mut file=open_relative_file(&base_dir.join("index.faiss"))?;
  let index_hash=file_hash(&mut file)?;
  if meta["index_sha256"].as_str()!=Some(index_hash.as_str()){return Err("native index checksum mismatch".into())}
  #[cfg(target_os="macos")] let path=format!("/dev/fd/{}",file.as_raw_fd());

  let base=atlas_faiss_probe::Index::load(Path::new(&path))?;
  if base.count()!=rows.len() as i64{return Err("native index count mismatch".into())}
  let mut locations=std::collections::HashMap::new();
  for (i,row) in rows.iter().enumerate(){if let Some(key)=row["input_hash"].as_str(){locations.insert(key.to_owned(),(false,i as i64));}}
  let mut saved_rows=Vec::new();let mut snapshot=None;
  let delta=match manifest{
   None=>None,
   Some(m)=>{
    if m["key"]!=key||m["base_metadata_sha256"]!=hash_bytes(&meta_bytes)||m["base_index_sha256"]!=index_hash{return Err("native overlay base mismatch".into())}
    let mut delta_file=open_relative_file(&active.join("delta.faiss"))?;
    if m["delta_sha256"]!=file_hash(&mut delta_file)?{return Err("native overlay index checksum mismatch".into())}
    #[cfg(target_os="macos")] let delta_path=format!("/dev/fd/{}",delta_file.as_raw_fd());

    let delta=atlas_faiss_probe::Index::load(Path::new(&delta_path))?;
    let delta_rows=m["delta_metadata"].as_array().ok_or("invalid native overlay records")?;
    let positions=m["delta_records"].as_array().ok_or("invalid native overlay positions")?;
    if delta.count()!=delta_rows.len() as i64||positions.len()!=delta_rows.len(){return Err("native overlay count mismatch".into())}
    for (i,(row,pos)) in delta_rows.iter().zip(positions).enumerate(){
     if row["id"]!=pos[0]{return Err("native overlay record mismatch".into())}
     if let Some(key)=row["input_hash"].as_str(){locations.insert(key.to_owned(),(true,i as i64));}
    }
    saved_rows=delta_rows.clone();snapshot=Some(atlas_faiss_probe::overlay::DeltaSnapshot{index:Vec::new(),changed_keys:serde_json::from_value(m["changed_keys"].clone())?,records:serde_json::from_value(m["delta_records"].clone())?,removed:serde_json::from_value(m["removed"].clone())?,hidden:serde_json::from_value(m["hidden"].clone())?});
    Some(delta)
   }
  };
  Ok(Self{key:key.to_owned(),base,delta,locations,base_rows:rows.clone(),delta_rows:saved_rows,snapshot})
 }

}
fn grouped(rows:&[Value])->R<std::collections::BTreeMap<String,std::sync::Arc<Vec<Value>>>>{let mut m=std::collections::BTreeMap::<String,Vec<Value>>::new();for row in rows {let id=row["id"].as_str().ok_or("invalid record id")?;m.entry(id.to_owned()).or_default().push(row.clone());}Ok(m.into_iter().map(|(id,v)|(id,std::sync::Arc::new(v))).collect())}
struct NativeCache {key:String,base:atlas_faiss_probe::Index,delta:Option<atlas_faiss_probe::Index>,locations:std::collections::HashMap<String,(bool,i64)>,base_rows:Vec<Value>,delta_rows:Vec<Value>,snapshot:Option<atlas_faiss_probe::overlay::DeltaSnapshot>}
struct NativeCheck {generation:String,data_version:i64,counter:i64,hash:Sha256,verifier:atlas_joined_probe::overlay_gen::ContentVerifier,vision:bool,after:String}
struct PurgeGuard { _file:fs::File, gate:Option<std::sync::Arc<std::sync::atomic::AtomicBool>> }
fn begin_purge(tracker:&RevisionTracker,cutoff:f64)->R<Value>{
 if let Some(data)=purge_pending()?{return Ok(data)}
 let mut stmt=tracker.db.prepare("SELECT objects.id,objects.kind,objects.path FROM objects JOIN trash ON objects.id=trash.id WHERE trash.deleted_at <= ? ORDER BY objects.id")?;
 let items=stmt.query_map([cutoff],|r|Ok(json!({"id":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,"path":r.get::<_,String>(2)?})))?.collect::<Result<Vec<_>,_>>()?;for item in &items{validate_purge_item(item)?;}
 let data=json!({"version":1,"purge_id":uuid::Uuid::new_v4().simple().to_string(),"cutoff":cutoff,"items":items});let bytes=serde_json::to_vec(&data)?;if bytes.len()>4*1024*1024{return Err("purge marker too large".into())}
 use std::ffi::OsStr;
 let name=format!(".atlas-purge-stage-{}",uuid::Uuid::new_v4().simple());let workspace=fs::File::open(".")?;let stage=crate::direct_export::mkdirat(&workspace,OsStr::new(&name))?;
 let mut owner=crate::direct_export::openat(&stage,OsStr::new(".owner"),libc::O_WRONLY|libc::O_CREAT|libc::O_EXCL,0o600)?;owner.write_all(b"atlas-purge-stage-v1")?;owner.sync_all()?;stage.sync_all()?;workspace.sync_all()?;
 let mut file=crate::direct_export::openat(&stage,OsStr::new("plan"),libc::O_WRONLY|libc::O_CREAT|libc::O_EXCL,0o600)?;file.write_all(&bytes)?;file.sync_all()?;stage.sync_all()?;
 #[cfg(feature="test-hook")] if let Some(path)=std::env::var_os("ATLAS_TEST_PURGE_MARKER_BEFORE_PUBLISH"){let dir=Path::new(&path);fs::write(dir.join("ready"),b"ready")?;let started=std::time::Instant::now();while !dir.join("go").exists()&&started.elapsed()<std::time::Duration::from_secs(30){std::thread::sleep(std::time::Duration::from_millis(10));}}
 publish_purge_stage(&stage,&workspace)?;fd_index_store::remove_dir(&workspace,OsStr::new(&name))?;workspace.sync_all()?;Ok(data)
}
fn cleanup_purge_stages()->R<()> {
 use std::ffi::OsStr;let workspace=fs::File::open(".")?;
 for name in crate::direct_export::entries(&workspace)?{
  let Some(name_str)=name.to_str() else{continue};let Some(id)=name_str.strip_prefix(".atlas-purge-stage-") else{continue};if id.len()!=32||!id.bytes().all(|b|b.is_ascii_hexdigit()){continue}
  let dir=match crate::direct_export::openat(&workspace,&name,libc::O_RDONLY|libc::O_DIRECTORY,0){Ok(dir)=>dir,Err(_)=>continue};
  let mut owner=match crate::direct_export::openat(&dir,OsStr::new(".owner"),libc::O_RDONLY|libc::O_NONBLOCK,0){Ok(file)=>file,Err(_)=>continue};if !owner.metadata()?.is_file()||owner.metadata()?.len()>64{continue}let mut value=Vec::new();owner.read_to_end(&mut value)?;if value!=b"atlas-purge-stage-v1"{continue}
  let entries=crate::direct_export::entries(&dir)?;if entries.iter().any(|v|v!=OsStr::new(".owner")&&v!=OsStr::new("plan")){continue}
  if entries.iter().any(|v|v==OsStr::new("plan")){let file=match crate::direct_export::openat(&dir,OsStr::new("plan"),libc::O_RDONLY|libc::O_NONBLOCK,0){Ok(file)=>file,Err(_)=>continue};if !file.metadata()?.is_file(){continue}}
  fd_index_store::remove_dir(&workspace,&name)?;
 }
 workspace.sync_all()?;Ok(())
}
fn compact_native_orphans(tracker:&RevisionTracker, expected:(i64,i64))->R<()> {
 let root=Path::new(".atlas-semantic-native");
 let current=match read_worker_bytes(&root.join("current"),256){Ok(v)=>String::from_utf8(v)?,Err(e) if e.downcast_ref::<io::Error>().is_some_and(|e|e.kind()==io::ErrorKind::NotFound)=>return Ok(()),Err(e)=>return Err(e)};
 if !valid_worker_generation(&current){return Err("invalid native generation".into())}let dir=root.join(&current);
 let key=match fs::symlink_metadata(dir.join("overlay.json")){
  Ok(_)=>{let v:Value=serde_json::from_slice(&read_worker_bytes(&dir.join("overlay.json"),100_000_000)?)?;v["key"].as_str().ok_or("invalid model identity")?.to_owned()},
  Err(e) if e.kind()==io::ErrorKind::NotFound=>{let v:Value=serde_json::from_slice(&read_worker_bytes(&dir.join("metadata.json"),200_000_000)?)?;v["key"].as_str().ok_or("invalid model identity")?.to_owned()},Err(e)=>return Err(e.into())};
 let cache=NativeCache::load(&key,None)?;let existing={let mut stmt=tracker.db.prepare("SELECT id FROM objects")?;let rows=stmt.query_map([],|row|row.get::<_,String>(0))?;rows.collect::<Result<std::collections::HashSet<_>,_>>()?};
 let _=native_purge::compact_with_guard(cache,&existing,&current,||purge_commit_guard(expected,&tracker.db))?;Ok(())
}
fn document_limit()->i64{100_000_000}
fn file_hash(file:&mut fs::File)->R<String>{use std::io::Seek;file.rewind()?;let before=file.metadata()?;let mut hash=Sha256::new();let mut buf=[0u8;65536];loop{let n=file.read(&mut buf)?;if n==0{break}hash.update(&buf[..n]);}let after=file.metadata()?;use std::os::unix::fs::MetadataExt;if (before.dev(),before.ino(),before.len(),before.mtime(),before.mtime_nsec(),before.ctime(),before.ctime_nsec())!=(after.dev(),after.ino(),after.len(),after.mtime(),after.mtime_nsec(),after.ctime(),after.ctime_nsec()){return Err("index changed while verifying".into())}file.rewind()?;Ok(format!("{:x}",hash.finalize()))}
fn finish_purge()->R<()>{fs::remove_file(PURGE_PENDING)?;fs::File::open(".")?.sync_all()?;Ok(())}
fn hash_bytes(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn load_purge_proof(db:&rusqlite::Connection,id:&str)->R<Option<(String,i64)>> {
 use rusqlite::OptionalExtension;
 let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='atlas_purge_proof')",[],|r|r.get(0))?;
 if !exists{return Ok(None)}
 Ok(db.query_row("SELECT before_revision,after_counter FROM atlas_purge_proof WHERE id=?",[id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
}
fn open_relative_file(path:&Path)->R<fs::File>{use std::{ffi::CString,os::{fd::{AsRawFd,FromRawFd},unix::ffi::OsStrExt}};let mut current=fs::File::open(".")?;let parts:Vec<_>=path.components().collect();if parts.is_empty(){return Err("invalid path".into())}for(index,part)in parts.iter().enumerate(){let std::path::Component::Normal(name)=part else{return Err("invalid path".into())};let name=CString::new(name.as_bytes())?;let directory=index+1<parts.len();let fd=unsafe{libc::openat(current.as_raw_fd(),name.as_ptr(),libc::O_RDONLY|libc::O_NOFOLLOW|libc::O_NONBLOCK|libc::O_CLOEXEC|if directory{libc::O_DIRECTORY}else{0})};if fd<0{return Err(io::Error::last_os_error().into())}current=unsafe{fs::File::from_raw_fd(fd)}}if !current.metadata()?.is_file(){return Err("invalid file".into())}Ok(current)}
fn purge_commit_guard(expected:(i64,i64),db:&rusqlite::Connection)->R<PurgeGuard> {
 #[cfg(feature="test-hook")] if READY_GATE.with(|v|v.borrow().is_some()){if let Some(path)=std::env::var_os("ATLAS_TEST_READY_COMMIT_BARRIER"){let dir=Path::new(&path);if dir.join("enabled").exists(){fs::write(dir.join("ready"),b"ready")?;let started=std::time::Instant::now();while !dir.join("go").exists()&&started.elapsed()<std::time::Duration::from_secs(30){check_ready_cancel()?;std::thread::sleep(std::time::Duration::from_millis(10));}}}}
 check_ready_cancel()?;
 let guard=atlas_native_storage_contract::workspace_lock(Path::new("."))?;
 check_ready_cancel()?;
 if purge_version(db)?!=expected{return Err("workspace changed during cleanup".into())}
 let gate=READY_GATE.with(|v|v.borrow().clone());
 if let Some(g)=&gate{g.store(true,std::sync::atomic::Ordering::SeqCst);#[cfg(feature="test-hook")] if let Some(path)=std::env::var_os("ATLAS_TEST_READY_GATE_BARRIER"){let dir=Path::new(&path);if dir.join("enabled").exists(){fs::write(dir.join("ready"),b"ready")?;let started=std::time::Instant::now();while !dir.join("go").exists()&&started.elapsed()<std::time::Duration::from_secs(30){std::thread::sleep(std::time::Duration::from_millis(10));}}}if let Err(e)=check_ready_cancel(){g.store(false,std::sync::atomic::Ordering::SeqCst);return Err(e)}}
 Ok(PurgeGuard{_file:guard,gate})
}
fn purge_pending()->R<Option<Value>>{
 let file=match open_relative_file(Path::new(PURGE_PENDING)){Ok(file)=>file,Err(e) if e.downcast_ref::<io::Error>().is_some_and(|e|e.kind()==io::ErrorKind::NotFound)=>return Ok(None),Err(e)=>return Err(e)};
 if !file.metadata()?.is_file()||file.metadata()?.len()>4*1024*1024{return Err("invalid purge marker".into())}let mut bytes=Vec::new();file.take(4*1024*1024+1).read_to_end(&mut bytes)?;let data:Value=serde_json::from_slice(&bytes)?;
 if data["version"]!=1||!data["cutoff"].as_f64().is_some_and(|n|n.is_finite()&&n>=0.0&&n<=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t|t.as_secs_f64()-86400.0).unwrap_or(-1.0)){return Err("invalid purge marker".into())}
 if let Some(id)=data.get("purge_id"){let id=id.as_str().ok_or("invalid purge marker")?;if id.len()!=32||!id.bytes().all(|v|v.is_ascii_hexdigit()){return Err("invalid purge marker".into())}}
 let items=data["items"].as_array().ok_or("invalid purge marker")?;let mut ids=std::collections::HashSet::new();for item in items{let(id,_,_)=validate_purge_item(item)?;if !ids.insert(id){return Err("duplicate purge id".into())}}Ok(Some(data))
}
fn purge_version(db:&rusqlite::Connection)->R<(i64,i64)> {
 let revision=db.query_row("SELECT revision FROM atlas_content_revision WHERE id=1",[],|r|r.get(0))?;
 let data_version=db.query_row("PRAGMA data_version",[],|r|r.get(0))?;
 Ok((revision,data_version))
}
fn read_worker_bytes(path:&Path,limit:u64)->R<Vec<u8>>{let mut file=open_relative_file(path)?;if file.metadata()?.len()>limit{return Err("index file exceeds limit".into())}let mut data=Vec::new();file.read_to_end(&mut data)?;Ok(data)}
fn recover_purged_files(tracker:&RevisionTracker,data:&Value)->R<()> {
 use std::{ffi::OsStr,os::unix::fs::MetadataExt};
 let workspace=fs::File::open(".")?;
 for item in data["items"].as_array().ok_or("invalid purge marker")?{
  let(id,kind,path)=validate_purge_item(item)?;let exists:bool=tracker.db.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE id=?)",[&id],|r|r.get(0))?;if exists{continue}
  let folder=if kind=="note"{"notes"}else{"files"};
  let parent=match crate::direct_export::openat(&workspace,OsStr::new(folder),libc::O_RDONLY|libc::O_DIRECTORY,0){Ok(dir)=>dir,Err(e) if e.downcast_ref::<io::Error>().is_some_and(|e|e.kind()==io::ErrorKind::NotFound)=>continue,Err(e)=>return Err(e)};
  let used:bool=if kind=="note"{tracker.db.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE path=?)",[&path],|r|r.get(0))?}else{tracker.db.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE substr(path,1,?)=?)",rusqlite::params![format!("files/{id}/").len() as i64,format!("files/{id}/")],|r|r.get(0))?};if used{return Err("purge path is in use".into())}
  let reopened=crate::direct_export::openat(&workspace,OsStr::new(folder),libc::O_RDONLY|libc::O_DIRECTORY,0)?;let a=parent.metadata()?;let b=reopened.metadata()?;if (a.dev(),a.ino())!=(b.dev(),b.ino()){return Err("purge directory changed".into())}
  if kind=="note"{
   let name=format!("{id}.md");let file=match crate::direct_export::openat(&parent,OsStr::new(&name),libc::O_RDONLY|libc::O_NONBLOCK,0){Ok(file)=>file,Err(e) if e.downcast_ref::<io::Error>().is_some_and(|e|e.kind()==io::ErrorKind::NotFound)=>continue,Err(e)=>return Err(e)};if !file.metadata()?.is_file(){return Err("invalid purge target".into())}fd_index_store::unlink(&parent,OsStr::new(&name),0)?;
  }else{
   match crate::direct_export::openat(&parent,OsStr::new(&id),libc::O_RDONLY|libc::O_DIRECTORY,0){Ok(_)=>fd_index_store::remove_dir(&parent,OsStr::new(&id))?,Err(e) if e.downcast_ref::<io::Error>().is_some_and(|e|e.kind()==io::ErrorKind::NotFound)=>continue,Err(e)=>return Err(e)}
  }
  parent.sync_all()?;
 }
 Ok(())
}
fn valid_worker_generation(g:&str)->bool{g.starts_with("gen-")&&g.chars().all(|c|c.is_ascii_alphanumeric()||c=='-')}

const PURGE_PENDING:&str=".atlas-purge-pending";
fn check_ready_cancel()->R<()> {if READY_CANCEL.with(|v|v.borrow().as_ref().is_some_and(|t|t.load(std::sync::atomic::Ordering::SeqCst))){return Err("index check cancelled".into())}Ok(())}
fn publish_purge_stage(stage:&fs::File,workspace:&fs::File)->R<()> {
 use std::{ffi::CString,os::fd::AsRawFd};let source=CString::new("plan")?;let target=CString::new(PURGE_PENDING)?;

 #[cfg(target_os="macos")] let result={unsafe extern "C"{fn renameatx_np(fromfd:libc::c_int,from:*const libc::c_char,tofd:libc::c_int,to:*const libc::c_char,flags:libc::c_uint)->libc::c_int;}unsafe{renameatx_np(stage.as_raw_fd(),source.as_ptr(),workspace.as_raw_fd(),target.as_ptr(),4)}};
 if result!=0{return Err(io::Error::last_os_error().into())}workspace.sync_all()?;Ok(())
}
fn validate_purge_item(item:&Value)->R<(String,String,String)>{
 let id=item["id"].as_str().filter(|v|!v.is_empty()&&v.len()<=255&&*v!="."&&*v!=".."&&!v.contains(['/', '\\', '\0'])).ok_or("invalid purge id")?;
 let kind=item["kind"].as_str().ok_or("invalid purge kind")?;let path=item["path"].as_str().ok_or("invalid purge path")?;
 match kind {"note" if path==format!("notes/{id}.md")=>{},"file" if path.starts_with(&format!("files/{id}/"))&&Path::new(path).components().all(|c|matches!(c,std::path::Component::Normal(_)))=>{},_=>return Err("invalid purge path".into())}
 Ok((id.to_owned(),kind.to_owned(),path.to_owned()))
}
