#[cfg(target_os="macos")]
#[path="folder_events.rs"]
mod events;
use super::ModelState;
use rusqlite::{Connection,params};
use serde_json::{json,Value};
use sha2::{Sha256,Digest};
use std::{fs,io::Read,path::{Path,PathBuf},os::unix::fs::{MetadataExt,OpenOptionsExt},sync::{Mutex,Arc,OnceLock},collections::{HashMap,BTreeMap},time::{Duration}};
use atlas_native_storage_contract as storage;
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
const MAX:usize=50000;
const TEXT:u64=8*1024*1024;
type State=Mutex<HashMap<PathBuf,Value>>;
fn jobs()->&'static State {static J:OnceLock<State>=OnceLock::new();J.get_or_init(Default::default)}
fn report(dir:&Path,v:Value){jobs().lock().unwrap().insert(dir.into(),v);}
fn marker(dir:&Path)->PathBuf{dir.join(".folder-source")}
pub fn linked(dir:&Path)->bool{marker(dir).exists()}
fn identify(m:&fs::Metadata)->String{format!("{}-{}",m.dev(),m.ino())}
fn signature(m:&fs::Metadata)->String{format!("{}-{}-{}-{}-{}-{}",identify(m),m.len(),m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec())}
fn open(path:&Path)->std::io::Result<fs::File>{
 #[cfg(target_os="macos")] let flags=libc::O_NOFOLLOW_ANY|libc::O_NONBLOCK;
 #[cfg(not(target_os="macos"))] let flags=libc::O_NOFOLLOW|libc::O_NONBLOCK;
 fs::OpenOptions::new().read(true).custom_flags(flags).open(path)
}
fn config(dir:&Path)->Result<Value>{
 // Never trust a marker from a portable import. Bind it to this private index.
 let mut raw=Vec::new();
 open(&marker(dir))?.take(16384).read_to_end(&mut raw)?;
 let value:Value=serde_json::from_slice(&raw)?;
 if dir.is_symlink()||value["index"]!=identify(&fs::metadata(dir)?)||value["id"]!=dir.file_name().unwrap().to_string_lossy().as_ref(){return Err("invalid registration".into())}
 Ok(value)
}
fn source(c:&Value)->Result<PathBuf>{
 let root=PathBuf::from(c["path"].as_str().ok_or("missing path")?);
 let m=open(&root)?.metadata()?;
 if !m.is_dir()||identify(&m)!=c["identity"]{return Err("folder unavailable".into())}
 Ok(root)
}
fn secret(name:&str)->bool{
 let n=name.to_ascii_lowercase();
 n.starts_with('.')||matches!(n.as_str(),"target"|"node_modules"|"build"|"dist"|"venv"|"__pycache__"|"deriveddata"|"id_rsa"|"id_ed25519"|"credentials"|"vendor"|"library"|"keychains"|"secrets")||
 ["pem","p12","pfx","key","keystore","kdbx","app","bundle","photoslibrary","icloud"].contains(&n.rsplit('.').next().unwrap_or(""))||
 ["credentials.","secrets.","service-account","private_key"].iter().any(|s|n.starts_with(s))
}
fn ext(name:&str)->String{Path::new(name).extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase()}
fn readable(name:&str,size:u64)->bool{
 match ext(name).as_str(){
 "pdf"=>size<=128*1024*1024,
 "docx"=>size<=32*1024*1024,
 "md"|"markdown"|"mdx"|"txt"|"rs"|"ts"|"tsx"|"js"|"jsx"|"mjs"|"py"|"swift"|"sh"|"c"|"h"|"cpp"|"go"|"java"|"kt"|"sql"|"rb"|"toml"|"yml"|"yaml"|"json"|"jsonl"|"csv"|"tsv"|"xml"|"html"|"css"|"ipynb"|"rst"|"tex"|"log"=>size<=TEXT,
 _=>false
 }
}
struct Entry{stamp:String,size:u64}
#[derive(Default)]
struct Scan{files:BTreeMap<String,Entry>,skipped:usize,bytes:u64,text:u64,count:usize}
fn matches(pattern:&str,name:&str)->bool{
 use std::ffi::CString;
 fn component(pattern:&str,name:&str)->bool{
  let (Ok(p),Ok(n))=(CString::new(pattern),CString::new(name))else{return false};
  unsafe{libc::fnmatch(p.as_ptr(),n.as_ptr(),0)==0}
 }
 if !pattern.contains('/') {return component(pattern,name)}
 // Globstar consumes any number of directory components, including zero.
 let parts:Vec<_>=name.split('/').collect();
 let mut accepted=vec![false;parts.len()+1];
 accepted[0]=true;
 for p in pattern.split('/'){
  if p=="**"{
   for i in 1..accepted.len(){accepted[i]|=accepted[i-1]}
  }else{
   for i in (0..parts.len()).rev(){accepted[i+1]=accepted[i]&&component(p,parts[i])}
   accepted[0]=false;
  }
 }
 accepted[parts.len()]
}
fn walk(root:&Path,rel:&Path,out:&mut Scan,rules:&mut Vec<(PathBuf,String)>,depth:usize)->Result<()>{
 if depth>64{return Err("Слишком глубокое дерево".into())}
 let dir=root.join(rel);
 let before=rules.len();
 let pinned=open(&dir)?;
 let meta=pinned.metadata()?;let key=identify(&meta);
 let ignore=match open(&dir.join(".gitignore")){
  Ok(f)=>Some(f),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>None,Err(e)=>return Err(e.into())
 };
 if let Some(f)=ignore{
  if !f.metadata()?.is_file(){return Err("Проверьте .gitignore".into())}
  {
   let mut data=String::new();f.take(131073).read_to_string(&mut data)?;
   if data.len()>131072{return Err("Слишком большой .gitignore".into())}
   for line in data.lines().map(str::trim).filter(|s|!s.is_empty()&&!s.starts_with(['#','!'])){
    rules.push((rel.into(),line.trim_matches('/').into()));
   }
  }
 }
 for entry in fs::read_dir(&dir)?{
  let entry=entry?;
  let Some(name)=entry.file_name().to_str().map(str::to_owned) else{out.skipped+=1;continue};
  let path=rel.join(&name);
  if name=="atlas.sqlite3"||secret(&name)||name.chars().any(char::is_control)||rules.iter().any(|(base,p)|matches(p,&name)||matches(p,&path.strip_prefix(base).unwrap().to_string_lossy())){out.skipped+=1;continue}
  let Ok(m)=entry.metadata() else{out.skipped+=1;continue};
  if m.is_symlink()||m.dev()!=meta.dev(){out.skipped+=1;continue}
  #[cfg(target_os="macos")] {
   use std::os::macos::fs::MetadataExt as Mac;
   if Mac::st_flags(&m)&0x40000000!=0 {out.skipped+=1;continue}
  }
  if m.is_dir(){
   if entry.path().join(".atlas-owned").exists()||entry.path().join("atlas.sqlite3").exists(){out.skipped+=1;continue}
   walk(root,&path,out,rules,depth+1)?;continue
  }
  if !m.is_file()||m.nlink()!=1{out.skipped+=1;continue}
  if out.files.len()>=MAX{return Err("Более 50 000 файлов. Выберите вложенную папку.".into())}
  if readable(&name,m.len()){out.text+=m.len();out.count+=1}
  out.bytes+=m.len();
  out.files.insert(path.to_string_lossy().into(),Entry{stamp:signature(&m),size:m.len()});
 }
 if identify(&open(&dir)?.metadata()?)!=key{return Err("Папка изменилась".into())}
 rules.truncate(before);Ok(())
}
fn scan(c:&Value)->Result<Scan>{
 let root=source(c)?;
 let mut out=Scan::default();
 let mut rules=c["exclude"].as_str().unwrap_or("").split(',').map(str::trim).filter(|s|!s.is_empty()).map(|s|(PathBuf::new(),s.into())).collect();
 walk(&root,Path::new(""),&mut out,&mut rules,0)?;
 source(c)?;
 Ok(out)
}
pub fn select(registry:&Path,b:&Value,connect:bool,semantic:bool)->Result<Value>{
 let (path,fd)=super::capability::consume("folder",b["capability"].as_str().ok_or("Выберите папку")?)?;
 let atlas=registry.canonicalize()?;
 let private=atlas.parent().ok_or("registry")?;
 if path.parent().is_none()||path.starts_with(private)||private.starts_with(&path)||path.join("atlas.sqlite3").exists()||path.join(".atlas-owned").exists(){return Err("Выберите папку вне данных Atlas".into())}
 let identity=identify(&fd.metadata()?);
 let name=path.file_name().unwrap().to_string_lossy();
 if b["exclude"].as_str().unwrap_or("").len()>4096{return Err("Слишком много исключений".into())}
 let mut c=json!({"path":path,"identity":identity,"exclude":b["exclude"].as_str().unwrap_or("")});
 if !connect{
  let s=scan(&c)?;
  let batch=s.files.iter().filter(|(p,e)|readable(p,e.size)).map(|(_,e)|e.size).max().unwrap_or(0).min(32*1024*1024);
  let ram=8+(batch*3)/1048576+(s.files.len() as u64)/512;
  let text=s.text as f64/1048576.;
  let files=s.files.len() as f64;
  let docs=s.files.keys().filter(|p|matches!(p.to_ascii_lowercase().rsplit('.').next(),Some("pdf"|"docx"))).count();
  let units=text*0.07+files*0.00055+docs as f64*0.12;
  let extra=semantic.then(||(text*8.+s.count as f64*0.04).ceil() as u64).filter(|n|*n>0);
  let disk=text*1.6+files*0.001+if semantic{text*2.+s.count as f64*0.003}else{0.};
  return Ok(json!({"name":name,"path":path,"files":s.files.len(),"content":s.count,"bytes":s.bytes,"skipped":s.skipped,"seconds":units.ceil().max(1.) as u64,"semanticSeconds":extra,"ram":ram,"disk":disk.ceil().max(1.) as u64,"capability":super::capability::issue("folder",&path)?}))
 }
 for entry in fs::read_dir(registry)?{
  let dir=entry?.path();
  if dir.is_symlink()||!dir.is_dir()||!linked(&dir){continue}
  if let Ok(other)=config(&dir){if other["identity"]==identity{return Err("Папка уже подключена".into())}}
 }
 let id=uuid::Uuid::new_v4().simple().to_string();
 let dir=registry.join(&id);
 storage::create_workspace(&dir).map_err(|e|e.to_string())?;
 c["id"]=json!(id);c["index"]=json!(identify(&fs::metadata(&dir)?));
 c["temporary"]=json!(b["temporary"]==true);
 let db=Connection::open(dir.join("atlas.sqlite3"))?;
 db.execute_batch("CREATE TABLE folder_files(id TEXT PRIMARY KEY,stamp TEXT NOT NULL,size INTEGER NOT NULL);")?;
 fs::write(marker(&dir),c.to_string())?;
 let item=json!({"id":id,"name":name,"folder":true,"temporary":c["temporary"]});
 fs::write(dir.join(".workspace.json"),item.to_string())?;
 report(&dir,json!({"busy":true}));
 Ok(item)
}
fn extract(path:&Path,entry:&Entry)->Result<String>{
 let name=path.file_name().unwrap().to_string_lossy();
 if !readable(&name,entry.size){return Ok(String::new())}
 let f=open(path)?;
 let meta=f.metadata()?;
 if !meta.is_file()||signature(&meta)!=entry.stamp{return Err("file changed".into())}
 let mut text=String::new();
 match ext(&name).as_str(){
 "pdf"|"docx"=>text=storage::folder_document(f,&ext(&name)).unwrap_or_default(),
 _=>{
  if let Err(err)=f.take(TEXT+1).read_to_string(&mut text){
   if err.kind()==std::io::ErrorKind::InvalidData{return Ok(String::new())}
   return Err(err.into())
  }
  if text.contains('\0'){return Ok(String::new())}
  if ext(&name)=="ipynb"{
   let v:Value=serde_json::from_str(&text)?;
   text=v["cells"].as_array().ok_or("cells")?.iter().enumerate().map(|(i,cell)|{
    let code=&cell["source"];let body=code.as_str().map(str::to_owned).unwrap_or_else(||code.as_array().into_iter().flatten().filter_map(Value::as_str).collect());
    format!("## Cell {}\n{}",i+1,body)
   }).collect::<Vec<_>>().join("\n");
  }
 }
 }
 if text.len()>32*1024*1024{return Ok(String::new())}
 Ok(text)
}
fn db(dir:&Path)->Result<Connection>{
 let db=Connection::open_with_flags(dir.join("atlas.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
 db.busy_timeout(Duration::from_secs(2))?;
 Ok(db)
}
fn catalog(dir:&Path)->Result<HashMap<String,(String,String)>>{
 let conn=db(dir)?;
 let mut q=conn.prepare("SELECT o.title,o.id,f.stamp FROM objects o JOIN folder_files f ON f.id=o.id")?;
 let rows=q.query_map([],|r|Ok((r.get(0)?,(r.get(1)?,r.get(2)?))))?;
 Ok(rows.collect::<rusqlite::Result<_>>()?)
}
fn version_of(s:&Scan)->String{
 let mut digest=Sha256::new();
 for (file,e) in &s.files{digest.update(file);digest.update([0]);digest.update(&e.stamp);digest.update([0]);}
 let version=format!("{:x}",digest.finalize());
 version
}
// File events may arrive after an agent's next request. Compare against a
// completed scan and let the existing single writer reconcile differences.
pub fn fresh(dir:&Path)->Result<bool>{
 let start=std::time::Instant::now();
 let mut expected=version_of(&scan(&config(dir)?)?);
 let mut waiting=false;
 loop{
  let ready=jobs().lock().unwrap().get(dir).is_some_and(|v|
   v["checked"]==true && v["busy"]!=true && v["version"]==expected);
  if ready{
   if !waiting{return Ok(true)}
   let now=version_of(&scan(&config(dir)?)?);
   if now==expected{return Ok(true)}
   expected=now;
   waiting=false;
  }
  if start.elapsed()>=Duration::from_secs(2){return Ok(false)}
  if !waiting{wake();waiting=true;}
  std::thread::sleep(Duration::from_millis(20));
 }
}
fn sync(dir:&Path,model:&Mutex<ModelState>)->Result<()>{
 let c=config(dir)?;let root=source(&c)?;
 let mut s=scan(&c)?;
 let version=version_of(&s);
 let old=catalog(dir)?;
 let mut remove=Vec::new();
 for (name,(id,stamp)) in old{
  if s.files.get(&name).is_some_and(|e|e.stamp==stamp){s.files.remove(&name);}
  else{remove.push(id)}
 }
 let pending=s.files.len();
 let changed=pending!=0||!remove.is_empty();
 if changed{
  report(dir,json!({"busy":true,"pending":pending}));
  let _lock=storage::workspace_lock(dir).map_err(|e|e.to_string())?;
  super::mark_agent_dirty(dir)?;
  let mut conn=db(dir)?;
  let tx=conn.transaction()?;
  for id in remove{
   tx.execute("DELETE FROM search_chunks WHERE object_id=?",[&id])?;
   tx.execute("DELETE FROM search_index WHERE object_id=?",[&id])?;
   tx.execute("DELETE FROM objects WHERE id=?",[&id])?;
   tx.execute("DELETE FROM folder_files WHERE id=?",[&id])?;
  }
  tx.commit()?;
 }
 let mut errors=0;
 let mut raced=false;
 let mut iter=s.files.into_iter();
 let mut done=0;
 loop{
  let mut batch=Vec::new();let mut size=0;
  for (name,entry) in iter.by_ref(){
   if !linked(dir){return Err("Папка отключена".into())}
   let file=root.join(&name);
   let (text,failed)=match extract(&file,&entry).or_else(|_|extract(&file,&entry)){
    Ok(t)=>(t,false),Err(_)=>{errors+=1;(String::new(),true)}
   };
   size+=text.len();batch.push((name,entry,text,failed));
   if size>=1024*1024||batch.len()>=64{break}
  }
  if batch.is_empty(){break}
  let _lock=storage::workspace_lock(dir).map_err(|e|e.to_string())?;
  source(&c)?;
  let mut conn=db(dir)?;
  let tx=conn.transaction()?;
  for (name,e,text,failed) in batch{
   done+=1;
   if !fs::symlink_metadata(root.join(&name)).is_ok_and(|m|m.is_file()&&signature(&m)==e.stamp){errors+=1;raced=true;continue}
   let id=format!("{:x}",Sha256::digest(format!("{}:{}",name,e.stamp).as_bytes()))[..32].to_owned();
   let status=if text.trim().is_empty(){"unavailable"}else{"available"};
   tx.execute("INSERT INTO objects(id,kind,title,path,text_status) VALUES(?,'file',?,?,?)",params![id,name,format!("files/{id}/index"),status])?;
   tx.execute("INSERT INTO folder_files VALUES(?,?,?)",params![id,if failed{String::new()}else{e.stamp},e.size as i64])?;
   storage::index_file(&tx,&id,&name,&text,"").map_err(|e|e.to_string())?;
  }
  tx.commit()?;
  report(dir,json!({"busy":true,"checked":true,"pending":pending-done}));
 }
 if let Ok(state)=model.lock(){
  if let ModelState::Ready(service)=&*state{
   if changed{service.enqueue(dir,None)?}
   else if dir.join(".atlas-agent-index-dirty").exists(){service.ensure(dir)?}
  }
 }
 if raced{
  report(dir,json!({"busy":true}));
  wake();
  return Ok(())
 }
 report(dir,json!({"busy":false,"checked":true,"errors":errors,"skipped":s.skipped,"version":version}));
 Ok(())
}
static WAKE:OnceLock<std::thread::Thread>=OnceLock::new();
pub fn wake(){if let Some(t)=WAKE.get(){t.unpark()}}
pub fn start(registry:PathBuf,model:Arc<Mutex<ModelState>>){
 expire(&registry);
 std::thread::spawn(move||{
  let _=WAKE.set(std::thread::current());
  #[cfg(target_os="macos")] let mut watches=HashMap::new();
  loop{
   let mut delay=8;
   #[cfg(target_os="macos")] {
    delay=120;
    watches.retain(|d:&PathBuf,_|linked(d));
   }
   jobs().lock().unwrap().retain(|d,_|linked(d));
   if let Ok(entries)=fs::read_dir(&registry){
    for entry in entries.flatten(){
     let dir=entry.path();
     if !entry.file_type().is_ok_and(|t|t.is_dir())||!linked(&dir)||!dir.join(".workspace.json").is_file(){continue}
     #[cfg(target_os="macos")]
     if !watches.contains_key(&dir){
      if let Some(watch)=config(&dir).and_then(|c|source(&c)).ok().and_then(|p|events::Watch::start(&p)){
       watches.insert(dir.clone(),watch);
      }else{delay=8}
     }
     if dir.join(".atlas-agent-index-dirty").exists()&&model.lock().is_ok_and(|m|matches!(*m,ModelState::Loading)){delay=8}
     if std::panic::catch_unwind(std::panic::AssertUnwindSafe(||sync(&dir,&model))).map_or(true,|r|r.is_err()){
      report(&dir,json!({"offline":true}));
      delay=8;
      #[cfg(target_os="macos")] watches.remove(&dir);
     }
    }
   }
   std::thread::park_timeout(Duration::from_secs(delay));
  }
 });
}
pub fn available(dir:&Path)->bool{
 config(dir).and_then(|c|source(&c)).is_ok()&&jobs().lock().unwrap().get(dir).is_some_and(|v|v["checked"]==true&&v["offline"]!=true)
}
pub fn view(dir:&Path,known:Option<&str>)->Result<Value>{
 let c=config(dir)?;
 let mut status=jobs().lock().unwrap().get(dir).cloned().unwrap_or(json!({"busy":true}));
 status["temporary"]=c["temporary"].clone();
 if source(&c).is_err()||status["offline"]==true{status["offline"]=json!(true);return Ok(status)}
 if status["checked"]!=true{return Ok(status)}
 if known.is_some()&&known==status["version"].as_str(){return Ok(json!({"unchanged":true}))}
 let conn=db(dir)?;
 let mut q=conn.prepare("SELECT o.id,o.title,f.size,o.text_status FROM objects o JOIN folder_files f ON f.id=o.id ORDER BY o.title")?;
 let rows=q.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"path":r.get::<_,String>(1)?,"size":r.get::<_,i64>(2)?,"text":r.get::<_,String>(3)?=="available"})))?;
 status["files"]=Value::Array(rows.collect::<rusqlite::Result<_>>()?);
 Ok(status)
}
pub fn reveal(dir:&Path,b:&Value)->Result<Value>{
 let root=source(&config(dir)?)?;
 let (name,stamp):(String,String)=db(dir)?.query_row("SELECT title,stamp FROM objects JOIN folder_files USING(id) WHERE id=?",[b["id"].as_str().ok_or("file")?],|r|Ok((r.get(0)?,r.get(1)?)))?;
 let path=root.join(&name);
 if !path.starts_with(&root)||path.canonicalize()?!=path||signature(&open(&path)?.metadata()?)!=stamp{return Err("Файл изменился".into())}
 if b["copy"]==true{return Ok(json!({"path":path}))}
 if b["open"]==true{
  if !matches!(ext(&name).as_str(),"pdf"|"docx"|"txt"|"md"|"png"|"jpg"|"jpeg"|"webp"|"gif"){return Err("Покажите файл в Finder".into())}
  if !std::process::Command::new("/usr/bin/open").arg(&path).status()?.success(){return Err("Не удалось открыть файл".into())}
  return Ok(json!({}))
 }
 if !std::process::Command::new("/usr/bin/open").arg("-R").arg(path).status()?.success(){return Err("Finder недоступен".into())}
 Ok(json!({}))
}
pub fn describe(dir:&Path,item:&mut Value){
 if let Ok(c)=config(dir){
  item["folder"]=json!(true);
  item["temporary"]=c["temporary"].clone();
  item["directory"]=c["path"].clone();
  item["available"]=json!(source(&c).is_ok());
 }
}

pub fn agent(dir:&Path,b:&Value)->Result<Value>{
 let c=config(dir)?;source(&c)?;
 let mut status=jobs().lock().unwrap().get(dir).cloned().unwrap_or(json!({"busy":true}));
 if b["command"]=="index"{
  // A refresh request never authorizes reading a previous snapshot.
  if let Some(state)=jobs().lock().unwrap().get_mut(dir){state["busy"]=json!(true);}
  wake();
  status["busy"]=json!(true);
 }
 if status["offline"]==true{return Err("offline".into())}
 if status["checked"]!=true{return Ok(json!({"busy":true,"files":0,"entries":[],"ids":[]}))}
 let paths=b["filters"].as_array().filter(|v|!v.is_empty()&&v.len()<=64).ok_or("scope")?;
 let mut filters=Vec::new();
 for p in paths{
  let path=Path::new(p.as_str().ok_or("filter")?);
  if path.components().any(|c|!matches!(c,std::path::Component::Normal(_))){return Err("scope".into())}
  filters.push(path);
 }
 let mut entries=BTreeMap::new();
 let mut ids=Vec::new();
 let tree=b["command"]=="tree";
 let selection=b["command"]=="search"||b["command"]=="rag";
 for (path,(id,_)) in catalog(dir)?{
  let Some(rest)=filters.iter().find_map(|prefix|Path::new(&path).strip_prefix(prefix).ok())else{continue};
  if tree{
   let rel=rest.to_str().filter(|s|!s.is_empty()).unwrap_or(&path);
   let (name,file)=if let Some((n,_))=rel.split_once('/'){(format!("{n}/"),None)}else{(rel.to_owned(),Some(id.clone()))};
   entries.entry(name).or_insert((0usize,file)).0+=1;
  }
  ids.push(id);
 }
 let offset=b["offset"].as_u64().unwrap_or(0) as usize;
 let limit=b["limit"].as_u64().unwrap_or(40).min(128) as usize;
 status["files"]=json!(ids.len());
 status["total"]=json!(entries.len());
 if tree{status["entries"]=json!(entries.into_iter().skip(offset).take(limit).map(|(name,(count,id))|json!({"name":name,"count":count,"id":id})).collect::<Vec<_>>())}
 if selection&&ids.len()<=2400{status["ids"]=json!(ids)}
 Ok(status)
}

pub fn temporary(dir:&Path)->bool{
 config(dir).is_ok_and(|c|c["temporary"]==true)
}
fn expire(registry:&Path){
 let Ok(entries)=fs::read_dir(registry)else{return};
 for entry in entries.flatten(){
  let dir=entry.path();
  let id=entry.file_name().to_string_lossy().to_string();
  if id.len()!=32||!id.bytes().all(|b|b.is_ascii_hexdigit())||!entry.file_type().is_ok_and(|t|t.is_dir())||!linked(&dir)||!temporary(&dir){continue}
  let Ok(_guard)=storage::workspace_lock(&dir)else{continue};
  if !temporary(&dir)||catalog(&dir).is_err(){continue}
  let tombstone=registry.join(format!(".expired-{}",uuid::Uuid::new_v4()));
  if fs::rename(&dir,&tombstone).is_ok(){let _=fs::remove_dir_all(tombstone);}
 }
}
