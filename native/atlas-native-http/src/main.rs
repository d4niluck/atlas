mod agent_search_cache;
mod agent_activity;
fn agent_board_signals()->&'static std::sync::Mutex<std::collections::HashMap<String,u64>>{static S:std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String,u64>>>=std::sync::OnceLock::new();S.get_or_init(||std::sync::Mutex::new(std::collections::HashMap::new()))}
fn signal_agent_board(wid:&str){#[cfg(any(feature="agent-write",feature="test-hook"))] large_note_queue::agent_changed(wid);if let Ok(mut state)=agent_board_signals().lock(){let value=state.entry(wid.to_owned()).or_default();*value=value.wrapping_add(1)}}

#[cfg(any(feature="agent-write",feature="test-hook"))]
fn board_mutation_route(method:&str,parts:&[&str])->bool{if method=="GET"||parts.len()<4{return false}match parts[3]{"board"|"objects"|"trash"|"files"|"stacks"=>true,"notes"=>parts.len()==4||(parts.len()==5&&method=="PUT")||(parts.len()==6&&parts[5]=="title"),_=>false}}
#[cfg(all(test,any(feature="agent-write",feature="test-hook")))] #[test] fn board_cache_ignores_page_rescue_and_search(){assert!(!board_mutation_route("POST",&["api","w","default","notes","n","page-rescue"]));assert!(!board_mutation_route("POST",&["api","w","default","search"]));assert!(board_mutation_route("PUT",&["api","w","default","board"]));assert!(board_mutation_route("POST",&["api","w","default","notes","n","title"]));}

mod agent_socket;
static AGENT_SOCKET_AVAILABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
mod model_queue;
mod note_edit_lock;
#[cfg(any(feature="test-hook",feature="owner-leases"))] fn rescue_hash(secret:&str)->String {use sha2::{Digest,Sha256};format!("{:x}",Sha256::digest(secret.as_bytes()))}
#[cfg(feature="test-hook")] fn edit_ttl()->std::time::Duration {std::env::var("ATLAS_TEST_EDIT_TTL_MS").ok().and_then(|v|v.parse::<u64>().ok()).map(std::time::Duration::from_millis).unwrap_or(std::time::Duration::from_secs(120))}
#[cfg(all(feature="owner-leases",not(feature="test-hook")))] fn edit_ttl()->std::time::Duration {std::time::Duration::from_secs(120)}
#[cfg(all(feature="owner-leases",not(feature="test-hook")))] fn edit_commit_barrier(){}
#[cfg(any(feature="test-hook",feature="owner-leases"))] pub(crate) fn leases_enabled()->bool {
 #[cfg(feature="test-hook")] {return std::env::var_os("ATLAS_TEST_REQUIRE_NOTE_LEASE").is_some()}
 #[cfg(all(feature="owner-leases",not(feature="test-hook")))] {true}
}
#[cfg(feature="test-hook")] fn edit_commit_barrier(){if let Some(dir)=std::env::var_os("ATLAS_TEST_EDIT_COMMIT_BARRIER"){let path=std::path::Path::new(&dir);let _=std::fs::write(path.join("ready"),b"ready");let until=std::time::Instant::now()+std::time::Duration::from_secs(5);while !path.join("go").exists()&&std::time::Instant::now()<until{std::thread::sleep(std::time::Duration::from_millis(10))}}}
#[cfg(any(feature="test-hook",feature="owner-leases"))] pub(crate) fn board_revision(board:&Value)->String {use sha2::{Digest,Sha256};format!("{:x}",Sha256::digest(serde_json::to_vec(board).expect("board JSON serializes")))}
#[cfg(any(feature="test-hook",feature="owner-leases"))] pub(crate) fn board_tag(mut board:Value)->Value {let revision=board_revision(&board);board["_atlasRevision"]=json!(revision);board}
#[cfg(any(feature="test-hook",feature="owner-leases"))] pub(crate) fn board_without_revision(next:&Value)->Option<(Value,String)> {let mut clean=next.clone();let revision=clean.as_object_mut()?.remove("_atlasRevision")?.as_str()?.to_owned();if revision.len()!=64||!revision.bytes().all(|b|b.is_ascii_hexdigit()){return None}Some((clean,revision))}
#[cfg(any(feature="test-hook",feature="owner-leases"))] fn board_preserves_leased(old:&Value,new:&Value,ids:&[String])->bool {let (Some(before),Some(after))=(old["objects"].as_array(),new["objects"].as_array())else{return false};ids.iter().all(|id|{let mut a=before.iter().filter(|v|v["id"].as_str()==Some(id));let mut b=after.iter().filter(|v|v["id"].as_str()==Some(id));let first=(a.next(),b.next());if a.next().is_some()||b.next().is_some(){return false}match first{(Some(a),Some(b))=>a["title"]==b["title"]&&a["kind"]==b["kind"],(None,None)=>true,_=>false}})}
#[cfg(any(feature="test-hook",feature="owner-leases"))] fn note_locks()->&'static note_edit_lock::NoteEditLocks { static LOCKS:std::sync::OnceLock<note_edit_lock::NoteEditLocks>=std::sync::OnceLock::new(); LOCKS.get_or_init(Default::default) }
mod agent_profiles;
mod rag_stream;
#[cfg(any(feature="test-hook",feature="agent-upload"))] fn agent_upload_enabled()->bool {
 #[cfg(feature="test-hook")] {return std::env::var_os("ATLAS_TEST_AGENT_UPLOAD").is_some()}
 #[cfg(all(feature="agent-upload",not(feature="test-hook")))] {true}
}
#[cfg(any(feature="test-hook",feature="agent-upload"))] mod agent_upload;
#[cfg(any(feature="test-hook",feature="agent-write"))] mod large_note_queue;
#[cfg(any(feature="test-hook",feature="agent-upload"))] mod agent_encrypted_spool;
#[cfg(any(feature="test-hook",feature="agent-upload"))] mod agent_upload_lifecycle;
mod chat;
mod local_chat;
mod local_trash;
mod local_purge;

mod history;

mod stream_metadata;

mod rag_model;
mod direct_export;
mod legacy;

mod workspace_paths;
mod portable_worker;
mod capability;
mod folders;
#[cfg(any(feature="agent-search",feature="test-hook"))]
mod agent_rank;
mod device;

mod semantic;
use std::{env, io::{self, BufRead, Read}};
use tiny_http::{Header, Response, Server, StatusCode, Request};
use serde_json::{json,Value};

fn valid(headers: &[Header], token: &str) -> bool {
    fn one<'a>(headers: &'a [Header], name: &'static str) -> Result<Option<&'a str>, ()> {
        let mut values = headers.iter().filter(|h| h.field.equiv(name)).map(|h| h.value.as_str());
        let first = values.next();
        if values.next().is_some() { Err(()) } else { Ok(first) }
    }
    let host = match one(headers, "Host") { Ok(Some(h)) => h.split(':').next().unwrap_or(""), _ => return false };
    let origin = match one(headers, "Origin") { Ok(v) => v, Err(_) => return false };
    let actual = match one(headers, "X-Atlas-Token") { Ok(Some(v)) => v, _ => return false };
    let mut difference = actual.len() ^ token.len();
    for (a, b) in actual.bytes().zip(token.bytes()) { difference |= (a ^ b) as usize; }
    (host == "localhost" || host == "127.0.0.1") && origin.map_or(true, |o| o == "http://localhost:5173" || o == "http://127.0.0.1:5173") && difference == 0
}
fn answer(req: Request, status: u16, value: Value) { rag_stream::finish(status,&value); let mut response = Response::from_string(value.to_string()).with_status_code(StatusCode(status)); response.add_header(Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap()); let _=req.respond(response); }
fn body(req: &mut Request) -> Result<Value,()> {
 let c=req.headers().iter().find(|h|h.field.equiv("Content-Type")).map(|h|h.value.as_str());
 if !c.is_some_and(|s|s.split(';').next()==Some("application/json")) {return Err(())}
 let mut buf=Vec::new();req.as_reader().take(10_000_001).read_to_end(&mut buf).map_err(|_|())?;
 if buf.len()>10_000_000{return Err(())} let v:Value=serde_json::from_slice(&buf).map_err(|_|())?; if !v.is_object(){return Err(())} rag_stream::register_if_prepared(&v)?; if rag_stream::cancelled(){return Err(())} Ok(v)
}
fn call(action:&str, root:&std::path::Path, args:&[&str])->Result<Value,Box<dyn std::error::Error>> {
 let mut argv=vec!["atlas".to_owned(),action.to_owned(),root.to_string_lossy().to_string()];argv.extend(args.iter().map(|s|s.to_string()));atlas_native_storage_contract::execute(&argv)
}
struct ExactReader<'a>{source:&'a mut dyn Read,remaining:u64}
impl Read for ExactReader<'_>{fn read(&mut self,buf:&mut [u8])->io::Result<usize>{if self.remaining==0{return Ok(0)}let limit=buf.len().min(self.remaining as usize);let n=self.source.read(&mut buf[..limit])?;if n==0{return Err(io::Error::new(io::ErrorKind::UnexpectedEof,"incomplete upload"))}self.remaining-=n as u64;Ok(n)}}
fn mime(title:&str)->(&'static str,bool){let ext=title.rsplit_once('.').map(|(_,e)|e.to_ascii_lowercase()).unwrap_or_default();match ext.as_str(){"pdf"=>("application/pdf",true),"png"=>("image/png",true),"jpg"|"jpeg"=>("image/jpeg",true),"gif"=>("image/gif",true),"webp"=>("image/webp",true),"txt"=>("text/plain",true),"md"|"markdown"=>("text/markdown",true),"mp3"=>("audio/mpeg",true),"wav"=>("audio/wav",true),"ogg"=>("audio/ogg",true),_=>("application/octet-stream",false)}}
fn valid_workspace(path:&std::path::Path)->bool {
 if legacy::marked(path){return false}
 if path.is_symlink() || !path.is_dir() || atlas_native_storage_contract::validate_database_files(path).is_err(){return false}
 let db=path.join("atlas.sqlite3");if db.is_symlink() || !db.is_file(){return false}
 let conn=match rusqlite::Connection::open_with_flags(db,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW){Ok(c)=>c,Err(_)=>return false};
 ["objects","board","search_index"].iter().all(|name|conn.query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?",[name],|r|r.get::<_,i32>(0)).is_ok())
}
#[cfg(feature="test-hook")] fn portable_barrier(){if let Ok(path)=std::env::var("ATLAS_TEST_PORTABLE_BARRIER"){let dir=std::path::Path::new(&path);let _=std::fs::write(dir.join("ready"),b"ready");let start=std::time::Instant::now();while !dir.join("resume").exists()&&start.elapsed()<std::time::Duration::from_secs(10){std::thread::sleep(std::time::Duration::from_millis(10));}}}
#[cfg(not(feature="test-hook"))] fn portable_barrier(){}
#[cfg(feature="test-hook")] fn ngram_startup_barrier(){if let Ok(path)=std::env::var("ATLAS_NGRAM_STARTUP_BARRIER"){let dir=std::path::Path::new(&path);let _=std::fs::write(dir.join(".ready"),b"ready");let start=std::time::Instant::now();while !dir.join(".go").exists()&&start.elapsed()<std::time::Duration::from_secs(30){std::thread::sleep(std::time::Duration::from_millis(10));}}}
fn source_hash(title:&str,body:&str,description:&str)->String {use sha2::{Digest,Sha256};let mut values=vec![title,body];if !description.is_empty(){values.push(description)}let parts:Vec<String>=values.into_iter().map(|v|serde_json::to_string(v).unwrap()).collect();format!("{:x}",Sha256::digest(format!("[{}]",parts.join(", ")).as_bytes()))}
struct Staged(std::path::PathBuf);
impl Drop for Staged { fn drop(&mut self) { let _=std::fs::remove_file(&self.0); } }

fn orchestrate_rag(generator:&atlas_llama_probe::Generator,query:&str,results:&mut Vec<Value>,agentic:bool,mut search:impl FnMut(&str)->Result<Vec<Value>,String>)->(Option<String>,Vec<Value>,Option<String>){
 let mut rag_answer=None;let mut rag_sources=Vec::new();let mut rag_error=None;
     let mut candidates=results.clone();
     let select=|rows:&Vec<Value>,limit:usize,threshold:f64| -> Vec<Value> {
      let mut out=Vec::new();let mut remaining=24000usize;
      for result in rows {if result["score"].as_f64().is_none_or(|score|!score.is_finite()||score<threshold){continue}
       let title=result["title"].as_str().unwrap_or("");
       for chunk in result["chunks"].as_array().into_iter().flatten(){let text=chunk["text"].as_str().unwrap_or("");let overhead=title.chars().take(150).collect::<String>().len()+40;if text.trim().is_empty()||remaining<=overhead+100{continue}remaining-=overhead;let mut end=text.len().min(remaining);while !text.is_char_boundary(end){end-=1}let excerpt=&text[..end];if excerpt.trim().is_empty(){continue}if let Some(start)=chunk["start"].as_u64(){out.push(json!({"id":result["id"],"title":title,"text":excerpt,"start":start,"end":start+excerpt.chars().count() as u64,"field":chunk["field"]}));remaining-=end;}if out.len()>=limit{return out}}
      }out
     };

      if !agentic {let first=select(&candidates,5,0.70);if !first.is_empty(){let generated=generator.answer(query,&first);if !accept_answer(&mut rag_answer,&mut rag_sources,first,generated){rag_error=Some("Не удалось сформировать ответ. Найденные фрагменты доступны ниже.".into())}}}
      let mut retry=agentic||rag_sources.is_empty();if !retry {if let Some(a)=rag_answer.as_ref(){retry=match generator.answer_quality(query,a,&rag_sources){Ok(v)=>v!="sufficient",Err(_)=>{rag_error=Some("Не удалось проверить полноту ответа".into());false}}}}
      if retry && !agentic {let expanded=select(&candidates,8,0.65);if expanded.len()>rag_sources.len(){let generated=generator.answer(query,&expanded);if accept_answer(&mut rag_answer,&mut rag_sources,expanded,generated){if let Some(a)=rag_answer.as_ref(){retry=match generator.answer_quality(query,a,&rag_sources){Ok(v)=>v!="sufficient",Err(_)=>{rag_error=Some("Не удалось проверить полноту ответа".into());false}}}}else{rag_error=Some("Не удалось расширить ответ; показан предыдущий результат".into());retry=false}}}
      #[cfg(feature="test-hook")] if rag_answer.is_some() && std::env::var_os("ATLAS_TEST_FAIL_RETRY").is_some(){retry=true;}
      let rewrite=retry;
      if rewrite {
       #[cfg(feature="test-hook")] if rag_answer.is_some() && std::env::var_os("ATLAS_TEST_FAIL_RETRY").is_some(){rag_error=Some("Не удалось выполнить дополнительный поиск".into());}
       let questions=if rag_error.is_some(){Vec::new()}else{match generator.search_questions(query,agentic){Ok(q)=>q,Err(_)=>{rag_error=Some("Не удалось подготовить дополнительные поисковые запросы".into());Vec::new()}}};
       let mut groups=Vec::new();
       for q in questions.iter().take(if agentic{3}else{2}) {let more=match search(q){Ok(v)=>v,Err(_)=>{rag_error=Some("Не удалось выполнить дополнительный поиск".into());break}};groups.push(exclude_image_chunks(more).into_iter().filter(|r|r["score"].as_f64().is_some_and(|v|v.is_finite()&&v>=0.65)).take(4).collect::<Vec<_>>());}
       candidates=merge_agentic(&groups,candidates);
       // Preserve all original ranked results and append newly discovered spans.
       let mut visible=std::collections::HashSet::new();for r in results.iter() {for c in r["chunks"].as_array().into_iter().flatten(){visible.insert((r["id"].to_string(),c["field"].to_string(),c["start"].to_string(),c["end"].to_string()));}}
       let original_count=results.len();for r in &candidates{if results.len()>=original_count+12{break}let fresh=r["chunks"].as_array().is_some_and(|chunks|chunks.iter().any(|c|visible.insert((r["id"].to_string(),c["field"].to_string(),c["start"].to_string(),c["end"].to_string()))));if fresh{results.push(r.clone())}}
       let proposed=select(&candidates,8,0.65);if !proposed.is_empty() && rag_error.is_none(){let generated=generator.answer(query,&proposed);if !accept_answer(&mut rag_answer,&mut rag_sources,proposed,generated){rag_error=Some("Не удалось улучшить ответ; показан предыдущий результат".into());}else if let Some(a)=rag_answer.as_ref(){match generator.answer_quality(query,a,&rag_sources){Ok(v) if v!="sufficient"=>rag_error=Some("Ответ может быть неполным: проверьте найденные фрагменты".into()),Err(_)=>rag_error=Some("Не удалось проверить полноту ответа".into()),_=>{}}}}
      }
      if rag_sources.is_empty() && rag_error.is_none(){rag_answer=Some("Не найдено достаточно близких фрагментов".into())}

 (rag_answer,rag_sources,rag_error)
}
fn semantic_unavailable(service:&semantic::SemanticService,dir:&std::path::Path)->(u16,Value){let status=service.status(dir);if status["cancelled"]==true||status["stopping"]==true{(409,json!({"error":"Смысловая индексация остановлена"}))}else{(503,json!({"error":"Подготавливаем индекс поиска. Попробуйте ещё раз через несколько секунд."}))}}
fn agent_upload_capability_enabled()->bool {
 #[cfg(any(feature="test-hook",feature="agent-upload"))] {return agent_upload_enabled()}
 #[cfg(not(any(feature="test-hook",feature="agent-upload")))] {false}
}
fn app_capabilities()->Value {
 #[cfg(any(feature="test-hook",feature="owner-leases"))] let version=if leases_enabled(){1}else{0};
 #[cfg(not(any(feature="test-hook",feature="owner-leases")))] let version=0;
 json!({"owner_edit_protocol":version,"agent_search_protocol":if cfg!(any(feature="test-hook",feature="agent-search")){1}else{0},"agent_write_protocol":if cfg!(any(feature="test-hook",feature="agent-write")) && version==1 {1}else{0},"agent_upload_protocol":if cfg!(any(feature="test-hook",feature="agent-upload")) && agent_upload_capability_enabled(){1}else{0}})
}
#[cfg(all(test,not(feature="test-hook")))]
#[test] fn capabilities_reflect_compiled_features() {let c=app_capabilities();assert_eq!(c["owner_edit_protocol"],if cfg!(feature="owner-leases"){1}else{0});assert_eq!(c["agent_search_protocol"],if cfg!(feature="agent-search"){1}else{0});assert_eq!(c["agent_write_protocol"],if cfg!(feature="agent-write"){1}else{0});assert_eq!(c["agent_upload_protocol"],if cfg!(feature="agent-upload"){1}else{0});}
fn default_workspace_visible(root:&std::path::Path,default:&std::path::Path)->bool {!root.join(".default-deleted").exists()&&default.exists()}
#[cfg(test)] #[test] fn default_workspace_visibility_requires_existing_path(){let root=std::env::temp_dir().join(format!("atlas-default-visibility-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let default=root.join("default");assert!(!default_workspace_visible(&root,&default));std::fs::create_dir(&default).unwrap();assert!(default_workspace_visible(&root,&default));std::fs::write(root.join(".default-deleted"),"").unwrap();assert!(!default_workspace_visible(&root,&default));std::fs::remove_dir_all(root).unwrap();}
fn agent_search_mode(value:&Value)->Result<&str,u16>{match value.get("mode"){None=>Ok("lexical"),Some(Value::String(v)) if v=="lexical"=>Ok("lexical"),Some(Value::String(v)) if v=="semantic"||v=="hybrid"=>if cfg!(any(feature="test-hook",feature="agent-search")){Ok(v)}else{Err(501)},_=>Err(400)}}
fn agent_object_filter(body:&Value)->Result<Option<Vec<String>>,()>{match body.get("object_ids"){None|Some(Value::Null)=>Ok(None),Some(Value::Array(v)) if v.len()<=4096=>v.iter().map(|v|v.as_str().filter(|id|!id.is_empty()&&id.len()<=64&&id.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-')).map(str::to_owned).ok_or(())).collect::<Result<Vec<_>,_>>().map(Some),_=>Err(())}}
fn activity_rag_action(method:&str,segments:&[&str])->Option<&'static str>{if method=="POST"&&segments.len()==5&&segments[3..]==["rag","search"]{Some("rag")}else{None}}
fn activity_workspace_filter(value:&str)->String{value.replace("%2C",",").replace("%2c",",")}
#[test] fn activity_rag_only_records_search(){assert_eq!(activity_rag_action("POST",&["api","agent","default","rag","search"]),Some("rag"));assert_eq!(activity_rag_action("GET",&["api","agent","default","rag","events","id"]),None);assert_eq!(activity_rag_action("POST",&["api","agent","default","rag","cancel","id"]),None);}
#[test] fn activity_filter_accepts_encoded_commas(){assert_eq!(activity_workspace_filter("default%2Cabcd%2cef"),"default,abcd,ef");}

fn prune_agent_activity(root:&std::path::Path,default:&std::path::Path){
 let Ok((owner,current))=agent_activity::identity(root) else{return};let Ok(pending)=agent_activity::pending_prune(root) else{return};let deadline=std::time::Instant::now()+std::time::Duration::from_secs(2);
 for (wid,epoch) in pending {if std::time::Instant::now()>=deadline{break}if epoch!=current{continue}

  let Ok(_gate)=agent_activity::gate().lock() else{return};if agent_activity::identity(root).ok().as_ref()!=Some(&(owner.clone(),epoch)){continue}
  if legacy::unsupported(root,default,&wid){continue}
  let synced={let path=workspace_paths::resolve(root,default,&wid);match atlas_native_storage_contract::workspace_lock(&path){Ok(_guard) if !legacy::unsupported(root,default,&wid)&&valid_workspace(&path)=>rusqlite::Connection::open_with_flags(path.join("atlas.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW).is_ok_and(|db|atlas_native_storage_contract::agent_activity_details::sync_epoch(&db,&owner,epoch).is_ok()),_=>false}};if synced{let _=agent_activity::prune_done(root,&wid,epoch);}
 }
}
fn enrich_agent_activity(root:&std::path::Path,default:&std::path::Path,events:&mut [Value]){
 let Ok((owner,epoch))=agent_activity::identity(root) else{return};let deadline=std::time::Instant::now()+std::time::Duration::from_secs(2);
 for event in events {if std::time::Instant::now()>=deadline{break}let Some(wid)=event["workspace_id"].as_str() else{continue};let Some(id)=event["event_uuid"].as_str() else{continue};
  let Ok(_gate)=agent_activity::gate().lock() else{return};if agent_activity::identity(root).ok().as_ref()!=Some(&(owner.clone(),epoch)){return}

  if legacy::unsupported(root,default,wid){continue}
  let path=workspace_paths::resolve(root,default,wid);let Ok(_guard)=atlas_native_storage_contract::workspace_lock(&path) else{continue};if legacy::unsupported(root,default,wid)||!valid_workspace(&path){continue}
  let Ok(db)=rusqlite::Connection::open_with_flags(path.join("atlas.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW) else{continue};
  if atlas_native_storage_contract::agent_activity_details::sync_epoch(&db,&owner,epoch).is_err(){continue}
  if let Ok(Some(details))=atlas_native_storage_contract::agent_activity_details::get(&db,&owner,epoch,id){event["request"]=details["request"].clone();event["response"]=details["response"].clone();}
 }
}
// Called only after the agent handler returns and releases workspace locks.
fn flush_agent_activity(root:&std::path::Path,default:&std::path::Path){
 let Some(detail)=agent_socket::take_pending_detail() else{return};
 #[cfg(feature="test-hook")] if let Some(dir)=std::env::var_os("ATLAS_TEST_ACTIVITY_FLUSH_BARRIER"){let dir=std::path::Path::new(&dir);if dir.join("enabled").exists(){let _=std::fs::write(dir.join("ready"),b"ready");let until=std::time::Instant::now()+std::time::Duration::from_secs(10);while !dir.join("resume").exists()&&std::time::Instant::now()<until{std::thread::sleep(std::time::Duration::from_millis(10));}}}
 let Some(session)=detail.session.as_deref() else{return};
 if agent_activity::identity(root).ok().as_ref()!=Some(&(detail.owner.clone(),detail.epoch))||workspace_paths::current_session(root,default,&detail.workspace).as_deref()!=Some(session){return}

 let Ok(_activity_gate)=agent_activity::gate().lock() else{return};
 if agent_activity::identity(root).ok().as_ref()!=Some(&(detail.owner.clone(),detail.epoch)){return}

 if legacy::unsupported(root,default,&detail.workspace){return}
 let path=workspace_paths::resolve(root,default,&detail.workspace);
 let Ok(_guard)=atlas_native_storage_contract::workspace_lock(&path) else{return};
 if workspace_paths::current_session(root,default,&detail.workspace).as_deref()!=Some(session)||legacy::marked(&path)||!valid_workspace(&path){return}
 let Ok(db)=rusqlite::Connection::open_with_flags(path.join("atlas.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW) else{return};
 if atlas_native_storage_contract::agent_activity_details::sync_epoch(&db,&detail.owner,detail.epoch).and_then(|_|atlas_native_storage_contract::agent_activity_details::save_summary(&db,&detail.owner,detail.epoch,&detail.uuid,&detail.action,&detail.request,&detail.response)).is_err(){agent_activity::record_failure()}
}
fn agent_catalog(mut req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,wid:&str,credential:&str){
 let input=match agent_socket::body(&mut req){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid request"}))};
 let offset=match input["offset"].as_u64().filter(|n|*n<=i64::MAX as u64).and_then(|n|usize::try_from(n).ok()){Some(n)=>n,None=>return agent_socket::answer(req,400,json!({"error":"Некорректный диапазон"}))};
 let limit=match input["limit"].as_u64().filter(|n|(1..=128).contains(n)){Some(n)=>n as usize,None=>return agent_socket::answer(req,400,json!({"error":"Некорректный диапазон"}))};
 let query=match input.get("query"){Some(Value::Null)=>None,Some(Value::String(s)) if !s.trim().is_empty()&&s.len()<=1000&&s.chars().any(|c|c.is_alphanumeric()||c=='_')=>Some(s.as_str()),_=>return agent_socket::answer(req,400,json!({"error":"Некорректный запрос"}))};
 let allowed=||agent_profiles::authorized(root,credential,wid,"read")&&(query.is_none()||agent_profiles::authorized(root,credential,wid,"lexical"));
 if !allowed(){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
 let external=match legacy::entries(root){Ok(v)=>v.iter().any(|e|e["id"]==wid),Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};let path=workspace_paths::resolve(root,default,wid);
 if external&&(path.exists()||path.is_symlink()){return agent_socket::answer(req,409,json!({"error":"Ambiguous workspace"}))}

 if external||!valid_workspace(&path){return agent_socket::answer(req,404,json!({"error":"Workspace unavailable"}))}let lock=match atlas_native_storage_contract::workspace_lock(&path){Ok(g)=>g,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};
 let result=(||->Result<Value,String>{let allowed_ids=if query.is_some(){atlas_native_storage_contract::search_scope(&path,None).map_err(|e|e.to_string())?.map(|ids|ids.into_iter().collect())}else{None};let db=rusqlite::Connection::open_with_flags(path.join("atlas.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW).map_err(|e|e.to_string())?;atlas_native_storage_contract::agent_catalog::catalog(&db,query,offset,limit,allowed_ids.as_ref())})();
 let gate=match agent_profiles::publication_gate().lock(){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};if !allowed(){drop(gate);drop(lock);return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}drop(gate);drop(lock);match result{Ok(v)=>agent_socket::answer(req,200,v),Err(_)=>agent_socket::answer(req,503,json!({"error":"Workspace unavailable"}))}
}
fn secure_file_revision(file:&mut std::fs::File,prefix:&str)->Result<String,Box<dyn std::error::Error>>{use std::{io::{Read,Seek,SeekFrom},os::unix::fs::MetadataExt};use sha2::{Digest,Sha256};let before=file.metadata()?;let mut hash=Sha256::new();hash.update(prefix.as_bytes());let mut buf=[0u8;65536];loop{let n=file.read(&mut buf)?;if n==0{break}hash.update(&buf[..n]);}let after=file.metadata()?;if (before.dev(),before.ino(),before.len(),before.mtime(),before.mtime_nsec(),before.ctime(),before.ctime_nsec())!=(after.dev(),after.ino(),after.len(),after.mtime(),after.mtime_nsec(),after.ctime(),after.ctime_nsec()){return Err("File changed".into())}file.seek(SeekFrom::Start(0))?;Ok(format!("{:x}",hash.finalize()))}
fn secure_local_file(path:&std::path::Path,object:&str)->Result<(std::fs::File,u64,String,String),Box<dyn std::error::Error>>{let db=rusqlite::Connection::open_with_flags(path.join("atlas.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW)?;let (relative,title,description):(String,String,String)=db.query_row("SELECT path,title,description FROM objects WHERE id=? AND kind='file' AND id NOT IN (SELECT id FROM trash)",[object],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;let prefix=atlas_native_storage_contract::revision_prefix(object,"file",&title,&description);let mut file=open_file_at_root(path,std::path::Path::new(&relative))?;let revision=secure_file_revision(&mut file,&prefix)?;let size=file.metadata()?.len();Ok((file,size,revision,prefix))}
fn agent_download(req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,wid:&str,object:&str,credential:&str){
 if object.is_empty()||object.len()>64||!object.bytes().all(|c|c.is_ascii_hexdigit()||c==b'-'){return agent_socket::answer(req,404,json!({"error":"Not found"}))}
 if !agent_profiles::authorized(root,credential,wid,"read"){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
 let external=match legacy::entries(root){Ok(v)=>v.iter().any(|e|e["id"]==wid),Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};let path=workspace_paths::resolve(root,default,wid);if external&&(path.exists()||path.is_symlink()){return agent_socket::answer(req,409,json!({"error":"Ambiguous workspace"}))}

 if external||!valid_workspace(&path){return agent_socket::answer(req,404,json!({"error":"Workspace unavailable"}))}let lock=match atlas_native_storage_contract::workspace_lock(&path){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Workspace unavailable"}))};
 let opened=secure_local_file(&path,object);drop(lock);let Ok((file,size,revision,prefix))=opened else{return agent_socket::answer(req,404,json!({"error":"File unavailable"}))};
 agent_socket::answer_file(req,file,size,&revision,&prefix,||agent_profiles::authorized(root,credential,wid,"read"),||secure_local_file(&path,object).ok().is_some_and(|(_,_,current,_)|current==revision))
}
fn agent_request(mut req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,model:&std::sync::Mutex<ModelState>,choice:&ModelChoice,device:&device::DeviceSettings,rag:&std::sync::Mutex<RagState>) {
 let headers=req.headers();let mut tokens=headers.iter().filter(|h|h.field.equiv("X-Atlas-Agent-Token"));let Some(credential)=tokens.next().map(|h|h.value.as_str().to_owned()) else{return agent_socket::answer(req,403,json!({"error":"Forbidden"}))};if tokens.next().is_some(){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
 let host=headers.iter().filter(|h|h.field.equiv("Host")).collect::<Vec<_>>();if host.len()!=1||!matches!(host[0].value.as_str().split(':').next(),Some("localhost"|"127.0.0.1"))||headers.iter().any(|h|h.field.equiv("Origin")){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
 let method=req.method().as_str().to_owned();let url=req.url().split('?').next().unwrap_or("").to_owned();let segments:Vec<&str>=url.trim_matches('/').split('/').collect();
 #[cfg(any(feature="test-hook",feature="agent-search",feature="agent-upload"))] if segments.len()>=4 && segments[0..2]==["api","agent"] && (segments[2]=="default" || (segments[2].len()==32 && segments[2].bytes().all(|c|c.is_ascii_hexdigit()))) { if let Some(id)=agent_profiles::identity(root,&credential) { let action=match segments[3] { "notes" if method=="GET"=>Some("read"), "notes" if method=="DELETE"=>Some("delete"), "objects" if method=="POST"&&segments.len()==6&&segments[5]=="delete"=>Some("delete"), "objects" if method=="POST"&&segments.len()==5&&segments[4]=="list"=>req.catalog_activity(), "notes" if method=="POST"&&segments.len()==4=>Some("create"), "notes"=>Some("edit"), "search"=>Some("search"), "rag"=>activity_rag_action(&method,&segments), "uploads" if method=="POST" && matches!(req.activity_step().as_deref(),Some("begin"|"finish"|"cancel"))=>Some("upload"), _=>None }; if let Some(action)=action { let session=workspace_paths::current_session(root,default,segments[2]);req.activity=Some((root.to_path_buf(),id,segments[2].to_owned(),action.to_owned(),session)); } } }
 if segments==["api","agent","workspaces"] && method=="GET" {
  let Some(principal)=agent_profiles::identity(root,&credential)else{return agent_socket::answer(req,403,json!({"error":"Forbidden"}))};
  let mut items=Vec::new();
  if !root.join(".default-deleted").exists(){let path=default;let name=std::fs::read_to_string(path.join(".atlas-workspace.json")).ok().and_then(|s|serde_json::from_str::<Value>(&s).ok()).and_then(|v|v["name"].as_str().map(str::to_owned)).unwrap_or_else(||"Рабочее пространство".into());items.push(json!({"id":"default","name":name,"available":valid_workspace(path)}));}
  if let Ok(entries)=std::fs::read_dir(root){for e in entries.flatten(){let id=e.file_name().to_string_lossy().to_string();let p=e.path();if id.len()!=32||!id.bytes().all(|b|b.is_ascii_hexdigit())||p.is_symlink()||!p.is_dir(){continue}if let Ok(raw)=std::fs::read_to_string(p.join(".workspace.json")){if let Ok(v)=serde_json::from_str::<Value>(&raw){if let Some(name)=v["name"].as_str(){items.push(json!({"id":id,"name":name,"available":valid_workspace(&p)}));}}}}}
  let mut batches=Vec::new();workspace_paths::append(root,&mut batches);for mut item in batches {if let Some(id)=item["id"].as_str().map(str::to_owned){let p=workspace_paths::resolve(root,default,&id);item["available"]=json!(valid_workspace(&p));items.push(item);}}

  #[cfg(feature="test-hook")]
  if let Ok(p)=std::env::var("ATLAS_TEST_AGENT_LIST_BARRIER"){let dir=std::path::Path::new(&p);let _=std::fs::write(dir.join("ready"),b"ready");let until=std::time::Instant::now()+std::time::Duration::from_secs(10);while !dir.join("resume").exists()&&std::time::Instant::now()<until{std::thread::sleep(std::time::Duration::from_millis(10));}}
  items.retain(|v|v["id"].as_str().is_some_and(|id|!legacy::unsupported(root,default,id)));
  let _final_gate=match agent_profiles::publication_gate().lock(){Ok(g)=>g,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};items.retain(|v|v["id"].as_str().is_some_and(|id|agent_profiles::authorized(root,&credential,id,"read")));for item in &mut items {if let Some(id)=item["id"].as_str().map(str::to_owned){let rights=["read","add","edit","lexical","semantic","smart"];let mut allowed=serde_json::Map::new();for right in rights {allowed.insert(right.to_owned(),json!(agent_profiles::authorized(root,&credential,&id,right)));}item["permissions"]=Value::Object(allowed);folders::describe(&root.join(&id),item);}}drop(_final_gate);let config=app_settings(choice,device);let embedding=choice.dir.join(if config["embedding_variant"]=="q8"{"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});let model_ready=model.lock().ok().is_some_and(|m|matches!(&*m,ModelState::Ready(_))||(matches!(&*m,ModelState::Disabled)&&embedding.is_file()&&!choice.exe.is_empty()));let answer_installed=choice.selected.lock().ok().and_then(|v|answer_model_filename(&v)).is_some_and(|name|choice.dir.join(name).is_file()&&!choice.exe.is_empty());let answer_ready=rag.lock().ok().is_some_and(|r|matches!(&*r,RagState::Ready(_))||(matches!(&*r,RagState::Disabled)&&answer_installed));let mut features=app_capabilities();features["semantic_available"]=json!(model_ready&&config["semantic_enabled"]==true);features["rag_available"]=json!(model_ready&&answer_ready&&config["semantic_enabled"]==true&&config["rag_enabled"]==true);let grants:Vec<(String,Vec<&str>)>=items.iter().filter_map(|item|{let id=item["id"].as_str()?.to_owned();let rights=["read","add","edit","lexical","semantic","smart"].into_iter().filter(|right|item["permissions"][*right]==true).collect();Some((id,rights))}).collect();return agent_socket::answer_guarded(req,json!({"workspaces":items,"features":features}),||agent_profiles::identity(root,&credential).as_deref()==Some(principal.as_str())&&grants.iter().all(|(id,rights)|rights.iter().all(|right|agent_profiles::authorized(root,&credential,id,right))))
 }
 if segments.len()<4||segments[0..2]!=["api","agent"] {return agent_socket::answer(req,404,json!({"error":"Not found"}))}let wid=segments[2];if wid!="default"&&(wid.len()!=32||!wid.bytes().all(|b|b.is_ascii_hexdigit())){return agent_socket::answer(req,404,json!({"error":"Not found"}))}
 if legacy::unsupported(root,default,wid){return agent_socket::answer(req,404,json!({"error":"Workspace unavailable"}))}
 let folder=root.join(wid);
 if folders::linked(&folder){
  if !agent_profiles::authorized(root,&credential,wid,"read"){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
  let freshness_error=||match folders::fresh(&folder){
   Ok(true)=>None,
   Ok(false)=>Some((503,"Index not ready")),
   Err(_)=>Some((503,"Folder unavailable")),
  };
  if segments[3..]==["folder"] && method=="POST"{
   let Ok(input)=agent_socket::body(&mut req)else{return agent_socket::answer(req,400,json!({"error":"Invalid request"}))};
   if matches!(input["command"].as_str(),Some("tree"|"search"|"rag")){
    if let Some((status,error))=freshness_error(){return agent_socket::answer(req,status,json!({"error":error}))}
   }
   let Ok(value)=folders::agent(&folder,&input)else{return agent_socket::answer(req,503,json!({"error":"Folder unavailable"}))};
   return agent_socket::answer_guarded(req,value,||agent_profiles::authorized(root,&credential,wid,"read"))
  }
  if method=="GET"||matches!(segments[3],"search"|"rag")||segments[3..]==["objects","list"]{
   if let Some((status,error))=freshness_error(){return agent_socket::answer(req,status,json!({"error":error}))}
  }
  if !folders::available(&folder){return agent_socket::answer(req,409,json!({"error":"Folder offline"}))}
 }
 if method=="GET"&&segments.len()==6&&segments[3]=="files"&&segments[5]=="download"{return agent_download(req,root,default,wid,segments[4],&credential)}
 if method=="POST"&&segments.len()==5&&segments[3]=="objects"&&segments[4]=="list"{return agent_catalog(req,root,default,wid,&credential)}
 #[cfg(any(feature="test-hook",feature="agent-upload"))]
 if agent_upload_enabled()&&method=="POST"&&segments.len()==4&&segments[3]=="uploads" {return agent_upload::handle(req,root,default,wid,&credential,model)}
 #[cfg(any(feature="test-hook",feature="agent-search"))]
 if segments.len()==5&&segments[3..5]==["rag","search"]&&method=="POST" {return agent_rag_search(req,root,default,wid,&credential,model,rag,choice,device)}
 #[cfg(any(feature="test-hook",feature="agent-search"))]
 if segments.len()==6&&segments[3]=="rag"&&matches!(segments[4],"events"|"cancel") {return agent_rag_control(req,root,default,wid,segments[4],segments[5],&credential)}
 #[cfg(any(feature="test-hook",feature="agent-write"))]
 if leases_enabled()&&method=="POST"&&segments.len()==6&&segments[3]=="objects"&&segments[5]=="delete" {return agent_delete_object(req,root,default,wid,segments[4],&credential,model)}
 #[cfg(any(feature="test-hook",feature="agent-write"))]
 if leases_enabled()&&method=="POST"&&segments.len()==4&&segments[3]=="notes" {return agent_create_note_test(req,root,default,wid,&credential,model)}
 #[cfg(any(feature="test-hook",feature="agent-write"))]
 if leases_enabled() && segments.len()==6 && segments[3]=="notes" && segments[5]=="edit" && method=="POST" { return agent_edit_test(req,root,default,wid,segments[4],&credential,model); }
 if method=="POST"&&segments.len()==4&&segments[3]=="search" {let value=match agent_socket::body(&mut req){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid request"}))};if value.get("offset").is_some_and(|v|v.as_u64().is_none_or(|n|n>10000))||value.get("limit").is_some_and(|v|v.as_u64().is_none_or(|n|n==0||n>128)){return agent_socket::answer(req,400,json!({"error":"Invalid search page"}))}if agent_object_filter(&value).is_err(){return agent_socket::answer(req,400,json!({"error":"Invalid object filter"}))}let mode=match agent_search_mode(&value){Ok(v)=>v,Err(status)=>return agent_socket::answer(req,status,json!({"error":"Unsupported search mode"}))};
  #[cfg(any(feature="test-hook",feature="agent-search"))]
  if matches!(mode,"semantic"|"hybrid"){return agent_semantic_test(req,root,default,wid,&credential,&value,model,choice,device)}
  let _=mode;
 }
 let outline=method=="GET"&&segments.len()==6&&segments[3]=="notes"&&segments[5]=="outline";
 let right=if method=="GET"&&segments[3]=="notes"&&(segments.len()==5||outline) {"read"}else if method=="POST"&&segments.len()==4&&segments[3]=="search" {"lexical"}else{return agent_socket::answer(req,404,json!({"error":"Not found"}))};
 let mut read_offset=0usize;let mut read_limit=4000usize;if right=="read"&&!outline {let mut seen=std::collections::HashSet::new();if let Some(query)=req.url().split_once('?').map(|v|v.1){for pair in query.split('&'){let Some((k,v))=pair.split_once('=')else{return agent_socket::answer(req,400,json!({"error":"Некорректный диапазон"}))};if !seen.insert(k){return agent_socket::answer(req,400,json!({"error":"Некорректный диапазон"}))}let Ok(n)=v.parse::<usize>()else{return agent_socket::answer(req,400,json!({"error":"Некорректный диапазон"}))};match k{"offset" if n<=100*1024*1024=>read_offset=n,"limit" if (1..=10000).contains(&n)=>read_limit=n,_=>return agent_socket::answer(req,400,json!({"error":"Некорректный диапазон"}))}}}}
 if !agent_profiles::authorized(root,&credential,wid,right)||!agent_profiles::authorized(root,&credential,wid,"read"){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
 let (search_query,selected)=if right=="lexical" {let b=match agent_socket::body(&mut req){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid request"}))};let ids=match agent_object_filter(&b){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid object filter"}))};let Some(q)=b["query"].as_str().filter(|q|q.len()<=1000)else{return agent_socket::answer(req,400,json!({"error":"Invalid query"}))};(Some(q.to_owned()),ids)}else{(None,None)};
 let external=match legacy::entries(root){Ok(entries)=>entries.iter().any(|entry|entry["id"]==wid),Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};
 let local=workspace_paths::resolve(root,default,wid);if external && (local.exists()||local.is_symlink()){return agent_socket::answer(req,409,json!({"error":"Ambiguous workspace"}))}

 // The lexical indexer takes the same lock while writing each batch.
 // Wait for that batch before inspecting sqlite_master during a large upload.
 let path=workspace_paths::resolve(root,default,wid);
 #[cfg(any(feature="agent-write",feature="test-hook"))]
 let indexing=large_note_queue::running(&path);
 #[cfg(not(any(feature="agent-write",feature="test-hook")))]
 let indexing=false;
 if !indexing && !valid_workspace(&path){return agent_socket::answer(req,404,json!({"error":"Workspace unavailable"}))}
 let _workspace=match atlas_native_storage_contract::workspace_lock(&path){Ok(g)=>g,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};
 if legacy::unsupported(root,default,wid)||!valid_workspace(&path){return agent_socket::answer(req,503,json!({"error":"Workspace unavailable"}))}
 let result=if right=="read"{let id=segments[4];if id.is_empty()||!id.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return agent_socket::answer(req,404,json!({"error":"Not found"}))}if outline{call("agent-outline",&path,&[id]).map_err(|_|())}else{call("agent-read-page",&path,&[id,&read_offset.to_string(),&read_limit.to_string()]).map_err(|_|())}}else{let q=search_query.as_deref().unwrap_or("");let ids=match atlas_native_storage_contract::search_scope(&path,selected.clone()){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,500,json!({"error":"Unavailable"}))};agent_profiles::identity(root,&credential).ok_or(()).and_then(|actor|agent_search_cache::lexical(&path,&actor,q,ids.as_deref()))};
 let _publication=match agent_profiles::publication_gate().lock(){Ok(g)=>g,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};
 if !agent_profiles::authorized(root,&credential,wid,right)||!agent_profiles::authorized(root,&credential,wid,"read"){drop(_publication);drop(_workspace);return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}drop(_publication);drop(_workspace);match result{Ok(v)=>agent_socket::answer(req,200,v),Err(_) if right=="read"=>agent_socket::answer(req,404,json!({"error":"Объект не найден или его текст недоступен для чтения"})),Err(_)=>agent_socket::answer(req,404,json!({"error":"Not found"}))}
}
#[cfg(any(feature="test-hook",feature="agent-write"))]
fn agent_delete_object(req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,wid:&str,id:&str,credential:&str,model:&std::sync::Mutex<ModelState>){
 if id.is_empty()||id.len()>64||!id.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return agent_socket::answer(req,400,json!({"error":"Invalid object"}))}
 if !agent_profiles::authorized(root,credential,wid,"edit"){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
 let path=workspace_paths::resolve(root,default,wid);let external=match legacy::entries(root){Ok(v)=>v.iter().any(|v|v["id"]==wid),Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};if external&&(path.exists()||path.is_symlink()){return agent_socket::answer(req,409,json!({"error":"Ambiguous workspace"}))}
 let ids=vec![id.to_owned()];let _board_mutation={Some(large_note_queue::mutation(path.clone()))};
 let local_guard={if external||!valid_workspace(&path){return agent_socket::answer(req,404,json!({"error":"Workspace unavailable"}))}match atlas_native_storage_contract::workspace_lock(&path){Ok(g)=>Some(g),Err(_)=>return agent_socket::answer(req,409,json!({"error":"Workspace unavailable"}))}};
 let result=note_locks().with_unleased(wid,&ids,||->Result<(),String>{let gate=agent_profiles::publication_gate().lock().map_err(|_|"Unavailable")?;if !agent_profiles::authorized(root,credential,wid,"edit"){return Err("Forbidden".into())}{atlas_native_storage_contract::delete_objects(&path,&ids).map_err(|e|e.to_string())?;}drop(gate);Ok(())});drop(local_guard);
 match result{Ok(Ok(()))=>{signal_agent_board(wid);let service=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None});if let Some(service)=service{let _=service.enqueue(&path,None);}agent_socket::answer(req,200,json!({"ok":true}))},Ok(Err(e)) if e=="Forbidden"=>agent_socket::answer(req,403,json!({"error":"Forbidden"})),_=>agent_socket::answer(req,409,json!({"error":"Удаление не выполнено: объект занят или недоступен"}))}
}
#[cfg(any(feature="test-hook",feature="agent-write"))]
fn agent_create_note_test(mut req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,wid:&str,credential:&str,model:&std::sync::Mutex<ModelState>){
 let b=match agent_socket::body(&mut req){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid request"}))};let Some(title)=b["title"].as_str().filter(|s|!s.trim().is_empty()&&s.len()<=1000) else{return agent_socket::answer(req,400,json!({"error":"Invalid title"}))};let Some(text)=b["text"].as_str().filter(|s|s.len()<=64000)else{return agent_socket::answer(req,400,json!({"error":"Invalid text"}))};let Some(request_id)=b["request_id"].as_str().filter(|s|!s.is_empty()&&s.len()<=128)else{return agent_socket::answer(req,400,json!({"error":"Invalid request id"}))};
 let Some(id)=agent_profiles::identity(root,credential)else{return agent_socket::answer(req,403,json!({"error":"Forbidden"}))};let actor=format!("agent:{id}");let path=workspace_paths::resolve(root,default,wid);let external=match legacy::entries(root){Ok(v)=>v.iter().any(|v|v["id"]==wid),Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};if external&&(path.exists()||path.is_symlink()){return agent_socket::answer(req,409,json!({"error":"Ambiguous workspace"}))}
 let _board_mutation={Some(large_note_queue::mutation(path.clone()))};let note=format!("#agent-create:{request_id}");let lease=match note_locks().acquire_checked_with_auth(wid,&note,&actor,false,std::time::Duration::from_secs(120),||Ok(false),||{let gate=agent_profiles::publication_gate().lock().map_err(|_|note_edit_lock::Error::Poisoned)?;if agent_profiles::authorized(root,credential,wid,"add"){Ok(gate)}else{Err(note_edit_lock::Error::Expired)}}){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,403,json!({"error":"Forbidden or busy"}))};
 let result=note_locks().with_lease(&lease,||->Result<Value,String>{

  let value=if !external&&valid_workspace(&path){atlas_native_storage_contract::agent_create_note_guarded(&path,&actor,request_id,title,text,||{mark_agent_dirty(&path)?;Ok(())}).map_err(|e|e.to_string())?}else{return Err("Workspace unavailable".into())};
  let service=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None});if let Some(service)=service{let _=service.enqueue(&path,value["id"].as_str());}Ok(value)
 }).map_err(|e|format!("{e:?}")).and_then(|v|v);let _=note_locks().release(&lease);
 match result{Ok(value)=>{signal_agent_board(wid);agent_socket::answer(req,201,value)},Err(_)=>agent_socket::answer(req,409,json!({"error":"Create failed"}))}
}
#[cfg(any(feature="test-hook",feature="agent-search"))]
fn agent_rag_search(mut req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,wid:&str,credential:&str,model:&std::sync::Mutex<ModelState>,rag:&std::sync::Mutex<RagState>,choice:&ModelChoice,device:&device::DeviceSettings){
 let allowed=||agent_profiles::authorized(root,credential,wid,"read")&&agent_profiles::authorized(root,credential,wid,"semantic")&&agent_profiles::authorized(root,credential,wid,"smart");if !allowed(){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
 let body=match agent_socket::body(&mut req){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid request"}))};let selected=match agent_object_filter(&body){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid object filter"}))};let Some(query)=body["query"].as_str().filter(|q|!q.trim().is_empty()&&q.len()<=1000)else{return agent_socket::answer(req,400,json!({"error":"Invalid query"}))};let Some(id)=body["request_id"].as_str().filter(|id|uuid::Uuid::parse_str(id).is_ok())else{return agent_socket::answer(req,400,json!({"error":"Invalid request id"}))};
 let path=workspace_paths::resolve(root,default,wid);let external=legacy::entries(root).map_or(true,|e|e.iter().any(|v|v["id"]==wid));if external&&(path.exists()||path.is_symlink()){return agent_socket::answer(req,409,json!({"error":"Ambiguous workspace"}))}if external||!valid_workspace(&path){return agent_socket::answer(req,501,json!({"error":"Workspace not supported"}))}let Some(cookie)=agent_rag_cookie(root,default,wid,credential)else{return agent_socket::answer(req,403,json!({"error":"Forbidden"}))};
 let config=app_settings(choice,device);if config["semantic_enabled"]!=true||config["rag_enabled"]!=true{return agent_socket::answer(req,503,json!({"error":"Search mode disabled"}))}
 {let path=choice.dir.join(if config["embedding_variant"]=="q8"{"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});if path.is_file()&&!choice.exe.is_empty(){if let Ok(mut slot)=model.lock(){if matches!(*slot,ModelState::Disabled){let selected=device.selected_pair().0;*slot=match semantic::SemanticService::start_lazy(&choice.exe,&path.to_string_lossy(),&selected){Ok(service)=>match service.set_images(config["image_enabled"]==true){Ok(())=>ModelState::Ready(service),Err(e)=>ModelState::Failed(e)},Err(e)=>ModelState::Failed(e)}}}}}
 {let selected=choice.selected.lock().map(|s|s.clone()).unwrap_or_else(|_|"e2b".into());if let Some(filename)=answer_model_filename(&selected){let path=choice.dir.join(filename);if path.is_file()&&!choice.exe.is_empty(){if let Ok(mut slot)=rag.lock(){if matches!(*slot,RagState::Disabled){*slot=RagState::Ready(std::sync::Arc::new(rag_model::RagModel::lazy_with_ngram(choice.exe.clone(),path.to_string_lossy().into_owned(),device.selected_pair().1,config["ngram_enabled"]==true)));}}}}}
 let service=match model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None}){Some(s)=>s,None=>return agent_socket::answer(req,503,json!({"error":"Model unavailable"}))};let generator=match rag.lock().ok().and_then(|r|if let RagState::Ready(g)=&*r{Some(g.clone())}else{None}){Some(g)=>g,None=>return agent_socket::answer(req,503,json!({"error":"Model unavailable"}))};

 let gate=match agent_profiles::publication_gate().lock(){Ok(g)=>g,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};if !allowed()||agent_rag_cookie(root,default,wid,credential).as_deref()!=Some(cookie.as_str()){drop(gate);return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}rag_stream::prepare(wid,Some(cookie.clone()));if rag_stream::register_if_prepared(&json!({"request_id":id})).is_err(){drop(gate);return agent_socket::answer(req,409,json!({"error":"Request already exists"}))}drop(gate);atlas_llama_probe::set_search_deadline(std::time::Instant::now()+std::time::Duration::from_secs(150));
 let outcome=(||->Result<Value,String>{let revision=service.wait_ready(&path,rag_stream::cancelled,||rag_stream::progress("indexing","Подготавливаем индекс поиска…"))?;let scope=atlas_native_storage_contract::search_scope(&path,selected.clone()).map_err(|e|e.to_string())?;let mut results=exclude_image_chunks(service.search(&path,query,scope.as_deref())?);rag_stream::results(&results);if rag_stream::cancelled(){return Err("Поиск остановлен".into())}let generator=generator.acquire()?;let (answer,sources,error)=orchestrate_rag(&generator,query,&mut results,false,|q|service.search(&path,q,scope.as_deref()));drop(generator);if rag_stream::cancelled(){return Err("Поиск остановлен".into())}let _guard=atlas_native_storage_contract::workspace_lock(&path).map_err(|e|e.to_string())?;if service.revision(&path)!=Some(revision)||atlas_native_storage_contract::search_scope(&path,selected.clone()).map_err(|e|e.to_string())?!=scope{return Err("Workspace changed".into())}if !allowed(){return Err("Forbidden".into())}Ok(json!({"answer":answer,"sources":sources,"results":results,"error":error}))})();
 let (status,value)=match outcome{Ok(v)=>(200,v),Err(e) if rag_stream::cancelled()=>(499,json!({"error":"Поиск остановлен"})),Err(e)=>(503,json!({"error":e}))};rag_stream::finish(status,&value);agent_socket::answer(req,status,value)
}

#[cfg(any(feature="test-hook",feature="agent-search"))]
fn agent_workspace_epochs()->&'static std::sync::Mutex<std::collections::HashMap<String,u64>> {static E:std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String,u64>>>=std::sync::OnceLock::new();E.get_or_init(||std::sync::Mutex::new(std::collections::HashMap::new()))}
#[cfg(any(feature="test-hook",feature="agent-search"))]
fn agent_rag_cookie(root:&std::path::Path,default:&std::path::Path,wid:&str,credential:&str)->Option<String>{let profile=agent_profiles::identity(root,credential)?;let session=if legacy::entries(root).ok()?.iter().any(|e|e["id"]==wid){return None}else{let epoch=*agent_workspace_epochs().lock().ok()?.get(wid).unwrap_or(&0);format!("local:{epoch}")};Some(format!("agent:{profile}:{session}"))}
#[cfg(any(feature="test-hook",feature="agent-search"))]
fn agent_rag_control(req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,wid:&str,action:&str,id:&str,credential:&str){
 let allowed=||agent_profiles::authorized(root,credential,wid,"read")&&agent_profiles::authorized(root,credential,wid,"semantic")&&agent_profiles::authorized(root,credential,wid,"smart");if !allowed(){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}let Some(cookie)=agent_rag_cookie(root,default,wid,credential)else{return agent_socket::answer(req,403,json!({"error":"Forbidden"}))};let method=req.method().as_str();let value=if action=="events"&&method=="GET"{let after=req.url().split_once('?').and_then(|(_,q)|url::form_urlencoded::parse(q.as_bytes()).find(|(k,_)|k=="after").and_then(|(_,v)|v.parse().ok())).unwrap_or(0);rag_stream::events(wid,id,Some(cookie.clone()),after)}else if action=="cancel"&&method=="POST"{Some(json!({"ok":rag_stream::cancel(wid,id,Some(cookie.clone()))}))}else{None};let gate=match agent_profiles::publication_gate().lock(){Ok(g)=>g,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};if !allowed()||agent_rag_cookie(root,default,wid,credential).as_deref()!=Some(cookie.as_str()){drop(gate);return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}drop(gate);match value{Some(v)=>agent_socket::answer(req,200,v),None=>agent_socket::answer(req,404,json!({"error":"Not found"}))}
}

#[cfg(any(feature="test-hook",feature="agent-search"))]
fn agent_semantic_test(req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,wid:&str,credential:&str,value:&Value,model:&std::sync::Mutex<ModelState>,choice:&ModelChoice,device:&device::DeviceSettings){
 let selected=match agent_object_filter(value){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid object filter"}))};let hybrid=value["mode"]=="hybrid";let allowed=||agent_profiles::authorized(root,credential,wid,"read")&&agent_profiles::authorized(root,credential,wid,"semantic")&&(!hybrid||agent_profiles::authorized(root,credential,wid,"lexical"));if !allowed(){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}let Some(query)=value["query"].as_str().filter(|q|!q.is_empty()&&q.len()<=1000)else{return agent_socket::answer(req,400,json!({"error":"Invalid query"}))};
 let path=workspace_paths::resolve(root,default,wid);let external=legacy::entries(root).map_or(true,|e|e.iter().any(|v|v["id"]==wid));if external&&(path.exists()||path.is_symlink()){return agent_socket::answer(req,409,json!({"error":"Ambiguous workspace"}))}
 {let config=app_settings(choice,device);if config["semantic_enabled"]!=true{return agent_socket::answer(req,503,json!({"error":"Semantic search disabled"}))}let path=choice.dir.join(if config["embedding_variant"]=="q8"{"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});if path.is_file()&&!choice.exe.is_empty(){if let Ok(mut slot)=model.lock(){if matches!(*slot,ModelState::Disabled){let selected=device.selected_pair().0;*slot=match semantic::SemanticService::start_lazy(&choice.exe,&path.to_string_lossy(),&selected){Ok(service)=>match service.set_images(config["image_enabled"]==true){Ok(())=>ModelState::Ready(service),Err(e)=>ModelState::Failed(e)},Err(e)=>ModelState::Failed(e)};}}}}
 let service=match model.lock().as_deref(){
  Ok(ModelState::Ready(service))=>service.clone(),
  Ok(ModelState::Loading)=>return agent_socket::answer(req,503,json!({"error":"Model loading"})),
  _=>return agent_socket::answer(req,503,json!({"error":"Model unavailable"})),
 };

 if external||!valid_workspace(&path){return agent_socket::answer(req,501,json!({"error":"Workspace not supported"}))}if service.ensure(&path).is_err(){return agent_socket::answer(req,503,json!({"error":"Index unavailable"}))}let Some(revision)=service.revision(&path)else{let gate=match agent_profiles::publication_gate().lock(){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};if !allowed(){drop(gate);return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}let status=service.status(&path);let progress=json!({"phase":status["progress"]["phase"],"completed":status["progress"]["completed"],"total":status["progress"]["total"]});drop(gate);return agent_socket::answer(req,503,json!({"error":"Index not ready","progress":progress}))};
 let ids=match atlas_native_storage_contract::search_scope(&path,selected.clone()){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Workspace unavailable"}))};let namespace=format!("semantic:{}:{revision}",service.cache_identity());let Some(actor)=agent_profiles::identity(root,credential) else{return agent_socket::answer(req,403,json!({"error":"Forbidden"}))};let semantic=match agent_search_cache::semantic(&path,&actor,query,ids.as_deref(),&namespace,||service.search(&path,query,ids.as_deref()).map(|v|json!(v))){Ok(Value::Array(v))=>v,_=>return agent_socket::answer(req,503,json!({"error":"Search unavailable"}))};let result=if hybrid{let db=match rusqlite::Connection::open_with_flags(path.join("atlas.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Workspace unavailable"}))};let lexical=match atlas_native_storage_contract::search::lexical(&db,query,ids.as_deref(),128){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Search unavailable"}))};agent_rank::hybrid(query,atlas_native_storage_contract::search::fuse(lexical,semantic))}else{semantic};
 let _guard=match atlas_native_storage_contract::workspace_lock(&path){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Workspace unavailable"}))};if format!("semantic:{}:{revision}",service.cache_identity())!=namespace||service.revision(&path)!=Some(revision)||atlas_native_storage_contract::search_scope(&path,selected.clone()).ok()!=Some(ids){return agent_socket::answer(req,409,json!({"error":"Workspace changed"}))}let gate=match agent_profiles::publication_gate().lock(){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,503,json!({"error":"Unavailable"}))};if !allowed(){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}drop(gate);drop(_guard);agent_socket::answer(req,200,json!({"results":result}))
}
fn mark_agent_dirty(dir:&std::path::Path)->std::io::Result<()> {
 use std::io::Write;use std::os::unix::fs::{OpenOptionsExt,MetadataExt};
 let path=dir.join(".atlas-agent-index-dirty");
 match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(&path){
  Ok(mut file)=>{file.write_all(b"pending")?;file.sync_all()?;std::fs::File::open(dir)?.sync_all()},
  Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{let m=std::fs::symlink_metadata(path)?;if !m.is_file()||m.file_type().is_symlink()||m.nlink()!=1||m.uid()!=unsafe{libc::geteuid()}{return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied,"unsafe indexing marker"))}Ok(())},Err(e)=>Err(e)
 }
}
#[cfg(any(feature="test-hook",feature="agent-write"))]
fn agent_edit_test(mut req:agent_socket::AgentRequest,root:&std::path::Path,default:&std::path::Path,wid:&str,nid:&str,credential:&str,model:&std::sync::Mutex<ModelState>){
 if nid.is_empty()||!nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-') {return agent_socket::answer(req,400,json!({"error":"Invalid note"}))}
 let input=match agent_socket::body(&mut req){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,400,json!({"error":"Invalid request"}))};
 let Some(profile)=agent_profiles::identity(root,credential)else{return agent_socket::answer(req,403,json!({"error":"Forbidden"}))};let actor=format!("agent:{profile}");
 if !agent_profiles::authorized(root,credential,wid,"edit")||!agent_profiles::authorized(root,credential,wid,"read"){return agent_socket::answer(req,403,json!({"error":"Forbidden"}))}
 let dir=workspace_paths::resolve(root,default,wid);let external=match legacy::entries(root){Ok(v)=>v.iter().any(|x|x["id"]==wid),Err(_)=>return agent_socket::answer(req,503,json!({"error":"Workspace unavailable"}))};if external&&(dir.exists()||dir.is_symlink()){return agent_socket::answer(req,409,json!({"error":"Ambiguous workspace"}))}

 if external||!valid_workspace(&dir){return agent_socket::answer(req,501,json!({"error":"Workspace not supported"}))}
 let _board_mutation=if input["action"]=="commit"{Some(large_note_queue::mutation(dir.clone()))}else{None};let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return agent_socket::answer(req,409,json!({"error":"Workspace unavailable"}))};let ttl=std::time::Duration::from_secs(120);
 let output=match input["action"].as_str(){
  Some("acquire")=>note_locks().acquire_checked_with_auth(wid,nid,&actor,true,ttl,||{call("note-exists",&dir,&[nid]).map_err(|_|note_edit_lock::Error::DraftCheckFailed)?;call("get-note-draft",&dir,&[nid]).map(|v|!v["draft"].is_null()).map_err(|_|note_edit_lock::Error::DraftCheckFailed)},||{let gate=agent_profiles::publication_gate().lock().map_err(|_|note_edit_lock::Error::DraftCheckFailed)?;if !agent_profiles::authorized(root,credential,wid,"edit")||!agent_profiles::authorized(root,credential,wid,"read"){return Err(note_edit_lock::Error::DraftCheckFailed)}Ok(gate)}).map(|l|json!({"lease":l.id,"ttl_seconds":120})),
  Some(action @ ("renew"|"release"|"commit"))=>{let Some(id)=input["lease"].as_str()else{return agent_socket::answer(req,400,json!({"error":"Missing lease"}))};let lease=note_edit_lock::Lease{workspace:wid.into(),note:nid.into(),actor,id:id.into()};match action{"renew"=>note_locks().renew(&lease,ttl).map(|()|json!({"ok":true})),"release"=>note_locks().release(&lease).map(|()|json!({"ok":true})),_=>{let (Some(title),Some(text))=(input["title"].as_str(),input["text"].as_str())else{return agent_socket::answer(req,400,json!({"error":"Missing content"}))};note_locks().with_lease(&lease,||{let _gate=agent_profiles::publication_gate().lock().map_err(|_|())?;if !agent_profiles::authorized(root,credential,wid,"edit")||!agent_profiles::authorized(root,credential,wid,"read"){return Err(())}drop(_gate);mark_agent_dirty(&dir).map_err(|_|())?;#[cfg(feature="test-hook")] if let Some(p)=std::env::var_os("ATLAS_TEST_AGENT_COMMIT_BARRIER"){let d=std::path::Path::new(&p);let _=std::fs::write(d.join("ready"),b"ready");let until=std::time::Instant::now()+std::time::Duration::from_secs(15);while !d.join("resume").exists()&&std::time::Instant::now()<until{std::thread::sleep(std::time::Duration::from_millis(10));}}call("save-note-draft",&dir,&[nid,title,text]).map_err(|_|())?;#[cfg(feature="test-hook")] if std::env::var_os("ATLAS_TEST_AGENT_FAIL_AFTER_DRAFT").is_some_and(|p|std::path::Path::new(&p).exists()){return Err(())}call("update-note",&dir,&[nid,title,text]).map_err(|_|())?;#[cfg(feature="test-hook")] if std::env::var_os("ATLAS_TEST_AGENT_FAIL_AFTER_UPDATE").is_some_and(|p|std::path::Path::new(&p).exists()){return Err(())}call("clear-note-draft",&dir,&[nid,title,text]).map_err(|_|())?;Ok::<_,()>(json!({"ok":true}))}).and_then(|v|v.map_err(|_|note_edit_lock::Error::DraftCheckFailed))}}},
  _=>return agent_socket::answer(req,400,json!({"error":"Invalid action"}))};drop(guard);if input["action"]=="commit" && output.is_ok(){signal_agent_board(wid);if let Some(service)=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None}){let _=service.enqueue(&dir,Some(nid));}}match output{Ok(v)=>agent_socket::answer(req,200,v),Err(_)=>agent_socket::answer(req,409,json!({"error":"Edit unavailable"}))}
}

#[cfg(any(feature="test-hook",feature="agent-upload"))]
fn agent_pending()->&'static std::sync::Mutex<std::collections::HashSet<String>> {static P:std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>>=std::sync::OnceLock::new();P.get_or_init(||std::sync::Mutex::new(std::collections::HashSet::new()))}

#[cfg(any(feature="agent-write",feature="test-hook"))]
fn note_size_error(error:&str)->bool{error.contains("note too large")||error.contains("Размер заметки превышен")||error.contains("Размер заметки превышает 100 МиБ")}
#[cfg(all(test,any(feature="agent-write",feature="test-hook")))] mod note_size_error_tests {#[test] fn recognizes_only_size_failures(){assert!(super::note_size_error("note too large"));assert!(super::note_size_error("Размер заметки превышен"));assert!(!super::note_size_error("Note revision changed"));}}
fn handle(mut req: Request, root:&std::path::Path, default:&std::path::Path, token:&str, serial:&std::sync::Mutex<()>, model: &std::sync::Mutex<ModelState>, rag: &std::sync::Arc<std::sync::Mutex<RagState>>, choice: &std::sync::Arc<ModelChoice>, device: &std::sync::Arc<device::DeviceSettings>) {
 if req.url().starts_with("/api/agent/") { return answer(req,404,json!({"error":"Not found"})); }
 if !valid(req.headers(),token){return answer(req,403,json!({"error":"Forbidden"}))}
 {
 let parts:Vec<_>=req.url().split('?').next().unwrap_or("").trim_matches('/').split('/').collect();
 if parts.len()>=3 && matches!(parts[1],"w"|"workspaces") {
  let id=parts[2];
  if (id=="default" || id.len()==32 && id.bytes().all(|c|c.is_ascii_hexdigit())) && legacy::unsupported(root,default,id) {
   return answer(req,409,json!({"error":legacy::MESSAGE}))
  }
 }
 }
 #[cfg(any(feature="test-hook",feature="agent-upload"))] if req.method().as_str()=="GET"&&req.url().split('?').next()==Some("/api/agent-operations"){return match agent_upload::active_upload_count(){Ok(n)=>answer(req,200,json!({"uploads":n})),Err(_)=>answer(req,503,json!({"error":"Operations unavailable"}))}}
 {let path=req.url().split('?').next().unwrap_or("");let parts:Vec<_>=path.trim_matches('/').split('/').collect();if req.method().as_str()=="GET"&&parts.len()==4&&parts[0..2]==["api","w"]&&parts[3]=="agent-board-signal"{let wid=parts[2];if wid!="default"&&(wid.len()!=32||!wid.bytes().all(|b|b.is_ascii_hexdigit())){return answer(req,404,json!({"error":"Not found"}))}let Some(value)=agent_board_signals().lock().ok().map(|s|s.get(wid).copied().unwrap_or(0)) else{return answer(req,503,json!({"error":"Unavailable"}))};return answer(req,200,json!({"signal":value}))}}
 #[cfg(any(feature="test-hook",feature="agent-write"))] let _board_mutation={let path=req.url().split('?').next().unwrap_or("");let parts:Vec<_>=path.trim_matches('/').split('/').collect();if parts.len()>=4&&parts[0..2]==["api","w"]&&board_mutation_route(req.method().as_str(),&parts)&&(parts[2]=="default"||(parts[2].len()==32&&parts[2].bytes().all(|b|b.is_ascii_hexdigit()))){let wid=parts[2];{Some(large_note_queue::mutation(workspace_paths::resolve(root,default,wid)))}}else{None}};
 // During a queued large-note build, use a consistent read-only snapshot so indexing does not block the board.
 #[cfg(any(feature="test-hook",feature="agent-write"))] {let path=req.url().split('?').next().unwrap_or("");let parts:Vec<_>=path.trim_matches('/').split('/').collect();if req.method().as_str()=="GET"&&parts.len()==4&&parts[0..2]==["api","w"]&&parts[3]=="board" {let wid=parts[2];if (wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))){let dir=workspace_paths::resolve(root,default,wid);large_note_queue::bind(wid,&dir);if large_note_queue::running(&dir){return match large_note_queue::board(&dir){Ok(board)=>answer(req,200,board_tag(board)),Err(_)=>answer(req,503,json!({"error":"Пространство занято, повторите запрос"}))}}if valid_workspace(&dir){if atlas_native_storage_contract::agent_index_queue::pending(&dir).unwrap_or(false){let service=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None});large_note_queue::start(dir.clone(),service);}if let Ok(board)=large_note_queue::board(&dir){return answer(req,200,board_tag(board))}}}}}
 // Retry deferred history cleanup when a workspace is opened.
 {let path=req.url().split('?').next().unwrap_or("");let parts:Vec<_>=path.trim_matches('/').split('/').collect();if req.method().as_str()=="GET"&&parts.len()==4&&parts[0..2]==["api","w"]&&parts[3]=="board"{prune_agent_activity(root,default)}}
 if req.url().split('?').next()==Some("/api/agent-activity-settings") { let method=req.method().as_str().to_owned(); if method=="GET" { return match agent_activity::settings(root){Ok(settings)=>answer(req,200,json!({"settings":settings})),Err(_)=>answer(req,500,json!({"error":"Activity settings unavailable"}))} } if method=="PUT" { let input=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid body"}))}; let Some(wid)=input["workspace_id"].as_str() else{return answer(req,400,json!({"error":"Invalid workspace"}))};let Some(enabled)=input["enabled"].as_bool() else{return answer(req,400,json!({"error":"Invalid setting"}))};return match agent_activity::set_enabled(root,wid,enabled){Ok(())=>answer(req,200,json!({"ok":true})),Err(_)=>answer(req,400,json!({"error":"Unable to save activity setting"}))} } return answer(req,404,json!({"error":"Not found"})); }
 if req.url().split('?').next()==Some("/api/agent-activity") { return match req.method().as_str() { "GET" => {let query=req.url().split_once('?').map(|(_,q)|q).unwrap_or("");let mut before=None;let mut workspaces=Vec::new();for pair in query.split('&').filter(|p|!p.is_empty()){let Some((k,v))=pair.split_once('=') else{return answer(req,400,json!({"error":"Invalid activity filter"}))};match k{"before"=>{let Ok(n)=v.parse::<i64>() else{return answer(req,400,json!({"error":"Invalid cursor"}))};if n<=0{return answer(req,400,json!({"error":"Invalid cursor"}))}before=Some(n)},"limit" if v=="200"=>{},"workspaces"=>{let decoded=activity_workspace_filter(v);for id in decoded.split(','){if id!="default"&&(id.len()!=32||!id.bytes().all(|b|b.is_ascii_hexdigit())){return answer(req,400,json!({"error":"Invalid workspace"}))}workspaces.push(id.to_owned())}},_=>return answer(req,400,json!({"error":"Invalid activity filter"}))}}prune_agent_activity(root,default);match agent_activity::page(root,before,&workspaces){Ok((mut events,next_before))=>{enrich_agent_activity(root,default,&mut events);answer(req,200,json!({"events":events,"next_before":next_before,"failed":agent_activity::failed()}))},Err(_)=>answer(req,500,json!({"error":"Activity unavailable"}))}}, "DELETE"=>match agent_activity::clear(root){Ok(())=>{prune_agent_activity(root,default);answer(req,200,json!({"ok":true}))},Err(_)=>answer(req,500,json!({"error":"Activity unavailable"}))}, _=>answer(req,404,json!({"error":"Not found"})) }; }
 if req.url().split('?').next()==Some("/api/capabilities") && req.method().as_str()=="GET" { return answer(req,200,app_capabilities()); }
 let agent_path=req.url().split('?').next().unwrap_or("").to_owned();
 if agent_path=="/api/agents" || agent_path.starts_with("/api/agents/") {
  let _guard=match serial.lock(){Ok(g)=>g,Err(_)=>return answer(req,500,json!({"error":"Server unavailable"}))};
  let method=req.method().as_str().to_owned();let id=agent_path.strip_prefix("/api/agents/");
  let input=if method=="POST"||method=="PUT"{match body(&mut req){Ok(v)=>Some(v),Err(_)=>return answer(req,400,json!({"error":"Invalid body"}))}}else{None};
  let _publication=match agent_profiles::publication_gate().lock(){Ok(g)=>g,Err(_)=>return answer(req,503,json!({"error":"Unavailable"}))};
  #[cfg(any(feature="test-hook",feature="agent-upload"))]
  if matches!(method.as_str(),"PUT"|"DELETE"){if let Some(id)=id{let Ok(mut pending)=agent_pending().lock()else{return answer(req,503,json!({"error":"Unavailable"}))};if !pending.insert(id.to_owned()){return answer(req,409,json!({"error":"Agent update pending"}))}}}
  let mut outcome=agent_profiles::dispatch(root,&method,id,input);#[cfg(any(feature="test-hook",feature="agent-search"))] if matches!(method.as_str(),"PUT"|"DELETE")&&outcome.as_ref().is_ok_and(|(status,_)|*status==200){if let Some(id)=id{rag_stream::drop_agent(id)}}if method=="GET"&&id.is_none(){if let Ok((_,v))=&mut outcome {v["socket_available"]=json!(AGENT_SOCKET_AVAILABLE.load(std::sync::atomic::Ordering::Acquire));#[cfg(any(feature="test-hook",feature="agent-upload"))] {let pending=match agent_pending().lock(){Ok(v)=>v.iter().cloned().collect::<Vec<_>>(),Err(_)=>return answer(req,503,json!({"error":"Unavailable"}))};v["pending_ids"]=json!(pending);}#[cfg(not(any(feature="test-hook",feature="agent-upload")))] {v["pending_ids"]=json!([]);}}}drop(_publication);drop(_guard);
  #[cfg(any(feature="test-hook",feature="agent-upload"))] if matches!(method.as_str(),"PUT"|"DELETE")&&outcome.as_ref().is_ok_and(|(code,_)|*code==200){if let Some(id)=id{if agent_upload_enabled(){agent_upload::cancel_actor(id)}}}
  #[cfg(any(feature="test-hook",feature="agent-upload"))]
  if matches!(method.as_str(),"PUT"|"DELETE"){if let Some(id)=id{if outcome.as_ref().is_ok_and(|(code,_)|*code==200){let actor=format!("agent:{id}");match note_locks().invalidate_actor_bounded(&actor,std::time::Duration::from_secs(2)){Ok(true)=>{},Ok(false)=>{let id=id.to_owned();std::thread::spawn(move||{if note_locks().invalidate_actor(&actor).is_ok(){if let Ok(mut pending)=agent_pending().lock(){pending.remove(&id);}}});return answer(req,202,json!({"ok":false,"pending":true,"message":"Доступ отозван, ожидаем завершения активного сохранения"}))},Err(_)=>return answer(req,503,json!({"error":"Edit locks unavailable"}))}}if let Ok(mut pending)=agent_pending().lock(){pending.remove(id);}}}
  return match outcome{Ok((status,value))=>answer(req,status,value),Err(_)=>answer(req,400,json!({"error":"Invalid agent request"}))};
 }
 #[cfg(any(feature="test-hook",feature="agent-upload"))]
 {let path=req.url().split('?').next().unwrap_or("").to_owned();let parts=path.trim_matches('/').split('/').collect::<Vec<_>>();let method=req.method().as_str().to_owned();#[cfg(any(feature="test-hook",feature="agent-write"))] if (parts.len()==4||parts.len()==5)&&parts[0..2]==["api","w"]&&parts[3]=="agent-create-recovered"&&((parts.len()==4&&method=="GET")||(parts.len()==5&&matches!(parts[4],"read"|"restore")&&method=="POST")){
  let wid=parts[2];if wid!="default"&&(wid.len()!=32||!wid.bytes().all(|b|b.is_ascii_hexdigit())){return answer(req,404,json!({"error":"Not found"}))}let read=method=="POST";let restore=read&&parts[4]=="restore";let input=if read{match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))}}else{json!({})};let actor=if read{match input["actor"].as_str(){Some(v) if !v.is_empty()&&v.len()<=200=>v,_=>return answer(req,400,json!({"error":"Invalid actor"}))}}else{""};let request_id=if read{match input["request_id"].as_str(){Some(v) if !v.is_empty()&&v.len()<=128=>v,_=>return answer(req,400,json!({"error":"Invalid request"}))}}else{""};
  let path=workspace_paths::resolve(root,default,wid);let external=match legacy::entries(root){Ok(v)=>v.iter().any(|e|e["id"]==wid),Err(_)=>return answer(req,503,json!({"error":"Unavailable"}))};if external&&(path.exists()||path.is_symlink()){return answer(req,409,json!({"error":"Ambiguous workspace"}))}
  let result:Result<Value,String>=if !external&&valid_workspace(&path){if restore{atlas_native_storage_contract::restore_agent_recovery_guarded(&path,actor,request_id,||{mark_agent_dirty(&path)?;Ok(())}).map_err(|e|e.to_string())}else if read{atlas_native_storage_contract::read_agent_recovery(&path,actor,request_id).map_err(|e|e.to_string())}else{atlas_native_storage_contract::list_agent_recoveries(&path).map(|v|json!({"recovered":v})).map_err(|e|e.to_string())}}else{Err("Workspace unavailable".into())};return match result{Ok(v)=>{if restore{let service=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None});if let Some(service)=service{let _=service.enqueue(&path,v["id"].as_str());}}answer(req,200,v)},Err(_)=>answer(req,409,json!({"error":"Не удалось прочитать восстановленный файл"}))}
 }#[cfg(any(feature="test-hook",feature="agent-upload"))] if parts.len()==4&&parts[0..2]==["api","w"]&&((parts[3]=="agent-file-pending"&&method=="GET")||(parts[3]=="agent-file-cancel"&&method=="POST")){
  let wid=parts[2];if wid!="default"&&(wid.len()!=32||!wid.bytes().all(|b|b.is_ascii_hexdigit())){return answer(req,404,json!({"error":"Not found"}))}let cancel=method=="POST";let input=if cancel{match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))}}else{json!({})};let actor=if cancel{match input["actor"].as_str(){Some(v) if !v.is_empty()&&v.len()<=200=>v,_=>return answer(req,400,json!({"error":"Invalid actor"}))}}else{""};let request_id=if cancel{match input["request_id"].as_str(){Some(v) if !v.is_empty()&&v.len()<=128=>v,_=>return answer(req,400,json!({"error":"Invalid request"}))}}else{""};
  let path=workspace_paths::resolve(root,default,wid);let external=match legacy::entries(root){Ok(v)=>v.iter().any(|e|e["id"]==wid),Err(_)=>return answer(req,503,json!({"error":"Unavailable"}))};if external&&(path.exists()||path.is_symlink()){return answer(req,409,json!({"error":"Ambiguous workspace"}))}
  let result:Result<Value,String>=if !external&&valid_workspace(&path){(||{let _lock=atlas_native_storage_contract::workspace_lock(&path).map_err(|e|e.to_string())?;if cancel{atlas_native_storage_contract::agent_file_upload::cancel_pending_locked(&path,actor,request_id).map_err(|e|e.to_string())}else{atlas_native_storage_contract::agent_file_upload::list_pending_locked(&path).map(|v|json!({"pending":v})).map_err(|e|e.to_string())}})()}else{Err("Workspace unavailable".into())};return match result{Ok(v)=>answer(req,200,v),Err(_)=>answer(req,409,json!({"error":"Не удалось обработать незавершённую загрузку"}))}
 }#[cfg(any(feature="test-hook",feature="agent-write"))] if parts.len()==4&&parts[0..2]==["api","w"]&&((parts[3]=="agent-create-pending"&&method=="GET")||(parts[3]=="agent-create-cancel"&&method=="POST")){
  let wid=parts[2];if wid!="default"&&(wid.len()!=32||!wid.bytes().all(|b|b.is_ascii_hexdigit())){return answer(req,404,json!({"error":"Not found"}))}let cancel=method=="POST";let input=if cancel{match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))}}else{json!({})};let actor=if cancel{match input["actor"].as_str(){Some(v) if !v.is_empty()&&v.len()<=200=>v,_=>return answer(req,400,json!({"error":"Invalid actor"}))}}else{""};let request_id=if cancel{match input["request_id"].as_str(){Some(v) if !v.is_empty()&&v.len()<=128=>v,_=>return answer(req,400,json!({"error":"Invalid request"}))}}else{""};
  let path=workspace_paths::resolve(root,default,wid);let external=match legacy::entries(root){Ok(v)=>v.iter().any(|e|e["id"]==wid),Err(_)=>return answer(req,503,json!({"error":"Unavailable"}))};if external&&(path.exists()||path.is_symlink()){return answer(req,409,json!({"error":"Ambiguous workspace"}))}
  let result:Result<Value,String>=if !external&&valid_workspace(&path){if cancel{atlas_native_storage_contract::cancel_pending_agent_creation(&path,actor,request_id).map_err(|e|e.to_string())}else{atlas_native_storage_contract::list_pending_agent_creations(&path).map(|v|json!({"pending":v})).map_err(|e|e.to_string())}}else{Err("Workspace unavailable".into())};return match result{Ok(v)=>answer(req,200,v),Err(_)=>{if cancel{use sha2::{Digest,Sha256};let key=format!("{:x}",Sha256::digest(serde_json::to_vec(&[actor,request_id]).unwrap_or_default()));answer(req,409,json!({"error":format!("Не удалось завершить отмену; проверьте notes/.atlas-agent-recovered-{}.md",&key[..32])}))}else{answer(req,409,json!({"error":"Не удалось получить незавершённые операции"}))}}}
 }}
 let method=req.method().as_str().to_string();let url=req.url().to_string();let path=url.split('?').next().unwrap_or("");let routed=if path.starts_with("/api/") && !path.starts_with("/api/w/") && path!="/api/settings/device" && path!="/api/settings/app" && path!="/api/settings/preview-text-size" && path!="/api/workspaces" && !path.starts_with("/api/workspaces/") { format!("/api/w/default/{}",&path[5..]) } else {path.to_owned()};let parts:Vec<&str>=routed.trim_matches('/').split('/').collect();
 if method=="POST" && matches!(path,"/api/workspaces/estimate-folder"|"/api/workspaces/connect-folder"){
  let Ok(b)=body(&mut req)else{return answer(req,400,json!({"error":"Неверный запрос"}))};
  let connect=path.ends_with("/connect-folder");
  let _serial=if connect{serial.lock().ok()}else{None};
  let settings=app_settings(choice,device);
  let weights=choice.dir.join(if settings["embedding_variant"]=="q8"{"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});
  let semantic=settings["semantic_enabled"]==true && (weights.is_file() || model.lock().is_ok_and(|m|matches!(&*m,ModelState::Ready(_))));
  return match folders::select(root,&b,connect,semantic){
   Ok(v)=>{if connect{folders::wake()}answer(req,200,v)},
   Err(e)=>answer(req,400,json!({"error":e.to_string()}))
  }
 }
 if parts.len()>=3 && parts[2].len()==32&&parts[2].bytes().all(|b|b.is_ascii_hexdigit()) {
  let index=root.join(parts[2]);
  if folders::linked(&index){
   if parts[1]=="workspaces"&&parts.get(3)==Some(&"duplicate"){return answer(req,403,json!({"error":"Папка доступна только для чтения"}))}
   if parts[1]=="w"&&parts.len()>3{
    let resource=&parts[3..];
    if resource==["folder"]&&method=="GET"{return match folders::view(&index,url.split_once("?version=").map(|v|v.1)){Ok(v)=>answer(req,200,v),Err(_)=>answer(req,409,json!({"error":"Папка недоступна"}))}}
    if resource==["folder","refresh"]&&method=="POST"{folders::wake();return answer(req,200,json!({}))}
    if !folders::available(&index){return answer(req,409,json!({"error":"Папка недоступна"}))}
    if resource==["folder","reveal"]&&method=="POST"{
     let Ok(b)=body(&mut req)else{return answer(req,400,json!({}))};
     return match folders::reveal(&index,&b){Ok(v)=>answer(req,200,v),Err(_)=>answer(req,409,json!({"error":"Файл недоступен"}))}
    }
    if !matches!(resource[0],"search"|"rag"|"chat"|"semantic"|"search-history")&&!(method=="GET"&&resource.len()==3&&resource[0]=="objects"&&resource[2]=="search-text"){
     return answer(req,403,json!({"error":"Папка доступна только для чтения"}))
    }
   }
  }
 }

 #[cfg(any(feature="agent-write",feature="test-hook"))]
 if method=="PATCH" && parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="notes" && parts[5]=="page" {
  let wid=parts[2];let nid=parts[4];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit())))||nid.is_empty()||!nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return answer(req,400,json!({"error":"Invalid identifier"}))}
  if !leases_enabled(){return answer(req,409,json!({"error":"Edit locking unavailable"}))}let input=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};
  let Some(lease_id)=input["lease"].as_str()else{return answer(req,400,json!({"error":"Missing lease"}))};let Some(request)=input["request_id"].as_str()else{return answer(req,400,json!({"error":"Missing request id"}))};let Some(revision)=input["revision"].as_str().filter(|v|v.len()==64&&v.bytes().all(|b|b.is_ascii_hexdigit()))else{return answer(req,400,json!({"error":"Invalid revision"}))};let Some(start)=input["start"].as_u64().and_then(|v|usize::try_from(v).ok())else{return answer(req,400,json!({"error":"Invalid start"}))};let Some(end)=input["end"].as_u64().and_then(|v|usize::try_from(v).ok())else{return answer(req,400,json!({"error":"Invalid end"}))};let Some(text)=input["text"].as_str()else{return answer(req,400,json!({"error":"Invalid text"}))};
  let dir=workspace_paths::resolve(root,default,wid);let result:Result<Value,String>;
  if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){return answer(req,404,json!({"error":"Workspace unavailable"}))}
  else{let lease=note_edit_lock::Lease{workspace:wid.into(),note:nid.into(),actor:"human".into(),id:lease_id.into()};result=(||->Result<Value,String>{let begin={let _guard=atlas_native_storage_contract::workspace_lock(&dir).map_err(|e|e.to_string())?;note_locks().with_lease(&lease,||atlas_native_storage_contract::owner_patch_async::begin_locked(&dir,nid,request,revision,start,end,text)).map_err(|_|"Edit lease unavailable".to_owned())?.map_err(|e|e.to_string())?};let prepared=match begin{atlas_native_storage_contract::owner_patch_async::PatchStart::Replayed(v)=>return Ok(v),atlas_native_storage_contract::owner_patch_async::PatchStart::Prepared(p)=>{#[cfg(feature="test-hook")] if let Some(dir)=std::env::var_os("ATLAS_TEST_OWNER_PATCH_BARRIER"){let dir=std::path::Path::new(&dir);if dir.join("enabled").exists(){let _=std::fs::write(dir.join("ready"),b"ready");let deadline=std::time::Instant::now()+std::time::Duration::from_secs(10);while !dir.join("resume").exists()&&std::time::Instant::now()<deadline{std::thread::sleep(std::time::Duration::from_millis(10));}}}p.prepare().map_err(|e|e.to_string())?}};let _guard=atlas_native_storage_contract::workspace_lock(&dir).map_err(|e|e.to_string())?;note_locks().with_lease(&lease,||prepared.commit_locked()).map_err(|_|"Edit lease unavailable".to_owned())?.map_err(|e|e.to_string())})();if result.is_ok(){let service=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None});large_note_queue::start(dir,service)}}
  return match result{Ok(value)=>answer(req,200,value),Err(e) if note_size_error(&e)=>answer(req,413,json!({"error":"Размер заметки превышает 100 МиБ. Сократите текст; введённые изменения сохранены в редакторе."})),Err(_)=>answer(req,409,json!({"error":"Не удалось сохранить: заметка изменилась или пространство недоступно. Текст остаётся в редакторе."}))}
 }
 #[cfg(any(feature="agent-write",feature="test-hook"))]
 if method=="POST" && parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="notes" && parts[5]=="page-rescue" {
  let wid=parts[2];let nid=parts[4];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit())))||nid.is_empty()||!nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return answer(req,400,json!({"error":"Invalid identifier"}))}let input=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};let action=match input["action"].as_str(){Some(v @ ("save"|"get"|"list"|"delete"))=>v,_=>return answer(req,400,json!({"error":"Invalid action"}))};
  let hash=if action=="list"{"0".repeat(64)}else if action=="delete"{match input["id"].as_str().filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())){Some(v)=>v.to_owned(),None=>return answer(req,400,json!({"error":"Invalid id"}))}}else{match input["session"].as_str().filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())){Some(v)=>rescue_hash(v),None=>return answer(req,400,json!({"error":"Invalid session"}))}};let draft=if action=="delete"{&input["draft"]}else{&input};let dir=workspace_paths::resolve(root,default,wid);
  let result:Result<Value,String>=if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){Err("Workspace unavailable".into())}else{(||{let _guard=atlas_native_storage_contract::workspace_lock(&dir).map_err(|e|e.to_string())?;let db=rusqlite::Connection::open_with_flags(dir.join("atlas.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE|rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW).map_err(|e|e.to_string())?;atlas_native_storage_contract::owner_page_rescue::dispatch(&db,nid,&hash,action,draft).map_err(|e|e.to_string())})()};return match result{Ok(mut value)=>{if action=="save"{value["id"]=json!(hash)}answer(req,200,value)},Err(_)=>answer(req,409,json!({"error":"Не удалось сохранить или получить черновик"}))}
 }
 #[cfg(any(feature="agent-write",feature="test-hook"))]
 if method=="POST" && parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="notes" && parts[5]=="title" {
  let wid=parts[2];let nid=parts[4];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit())))||nid.is_empty()||!nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return answer(req,400,json!({"error":"Invalid identifier"}))}if !leases_enabled(){return answer(req,409,json!({"error":"Edit locking unavailable"}))}let input=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};let Some(lease_id)=input["lease"].as_str()else{return answer(req,400,json!({"error":"Missing lease"}))};let Some(request)=input["request_id"].as_str()else{return answer(req,400,json!({"error":"Missing request id"}))};let Some(revision)=input["revision"].as_str().filter(|v|v.len()==64&&v.bytes().all(|b|b.is_ascii_hexdigit()))else{return answer(req,400,json!({"error":"Invalid revision"}))};let Some(title)=input["title"].as_str()else{return answer(req,400,json!({"error":"Invalid title"}))};let dir=workspace_paths::resolve(root,default,wid);
  let result:Result<Value,String>=if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){Err("Workspace unavailable".into())}else{let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let lease=note_edit_lock::Lease{workspace:wid.into(),note:nid.into(),actor:"human".into(),id:lease_id.into()};let result=note_locks().with_lease(&lease,||atlas_native_storage_contract::owner_note_title::rename_locked(&dir,nid,request,revision,title)).map_err(|_|"Edit lease unavailable".to_owned()).and_then(|v|v.map_err(|e|e.to_string()));drop(guard);if result.is_ok(){large_note_queue::start(dir,None)}result};return match result{Ok(value)=>answer(req,200,value),Err(_)=>answer(req,409,json!({"error":"Не удалось изменить название: заметка изменилась или недоступна"}))}
 }
 // The owner reads bounded pages and pins subsequent pages to the same revision.
 if method=="GET" && parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="notes" && parts[5]=="page" {
  let wid=parts[2];let nid=parts[4];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit())))||nid.is_empty()||!nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return answer(req,400,json!({"error":"Invalid identifier"}))}
  let mut offset=0usize;let mut limit=10000usize;let mut revision=None;for (key,value) in url.split_once('?').map(|(_,q)|url::form_urlencoded::parse(q.as_bytes()).collect::<Vec<_>>()).unwrap_or_default(){match key.as_ref(){"offset"=>match value.parse::<usize>(){Ok(n)=>offset=n,Err(_)=>return answer(req,400,json!({"error":"Invalid offset"}))},"limit"=>match value.parse::<usize>(){Ok(n) if (1..=10000).contains(&n)=>limit=n,_=>return answer(req,400,json!({"error":"Invalid limit"}))},"revision"=>{if value.len()!=64||!value.bytes().all(|b|b.is_ascii_hexdigit()){return answer(req,400,json!({"error":"Invalid revision"}))}revision=Some(value.into_owned())},_=>return answer(req,400,json!({"error":"Invalid parameter"}))}}
  let expected=revision.as_deref();let dir=workspace_paths::resolve(root,default,wid);
  let result:Result<Value,String>=if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){Err("Workspace unavailable".into())}else{(||{let snapshot={let _guard=atlas_native_storage_contract::workspace_lock(&dir).map_err(|e|e.to_string())?;atlas_native_storage_contract::owner_note_snapshot::open_locked(&dir,nid).map_err(|e|e.to_string())?};#[cfg(feature="test-hook")] if let Some(dir)=std::env::var_os("ATLAS_TEST_OWNER_PAGE_BARRIER"){let dir=std::path::Path::new(&dir);if dir.join("enabled").exists(){let _=std::fs::write(dir.join("ready"),b"ready");let deadline=std::time::Instant::now()+std::time::Duration::from_secs(10);while !dir.join("resume").exists()&&std::time::Instant::now()<deadline{std::thread::sleep(std::time::Duration::from_millis(10));}}}snapshot.page(offset,limit,expected).map_err(|e|e.to_string())})()};
  return match result{Ok(v)=>answer(req,200,v),Err(_)=>answer(req,409,json!({"error":"Заметка изменилась или недоступна; обновите её"}))}
 }
 #[cfg(any(feature="test-hook",feature="agent-upload"))] if agent_upload_enabled()&&parts.len()==4&&parts[0..2]==["api","workspaces"]&&parts[3]=="close"&&method=="POST"{agent_upload::cancel_workspace(parts[2]);}
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if leases_enabled() && parts.len()==5 && parts[0..2]==["api","w"] && parts[3..5]==["note-drafts","recover"] && method=="POST" {
  let wid=parts[2];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))){return answer(req,400,json!({"error":"Invalid workspace"}))}if body(&mut req).is_err(){return answer(req,400,json!({"error":"Invalid request"}))}

  let dir=workspace_paths::resolve(root,default,wid);if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){return answer(req,404,json!({"error":"Workspace unavailable"}))}let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let result=note_locks().recover(wid,||call("recover-note-drafts",&dir,&[]));drop(guard);if matches!(&result,Ok(Ok(v)) if v["count"].as_u64().unwrap_or(0)>0){if let Some(service)=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None}){let _=service.enqueue(&dir,None);}}return match result{Ok(Ok(v))=>answer(req,200,v),Ok(Err(_))=>answer(req,500,json!({"error":"Recovery failed"})),Err(_)=>answer(req,409,json!({"error":"Notes are being edited"}))};
 }
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if leases_enabled() && parts.len()==5 && parts[0..2]==["api","w"] && parts[3]=="objects" && ((method=="DELETE" && parts[4]!="delete-many")||(method=="POST"&&parts[4]=="delete-many")) {let wid=parts[2];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))){return answer(req,400,json!({"error":"Invalid workspace"}))}let single=method=="DELETE";let ids=if single {vec![parts[4].to_owned()]}else{let b=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};match b["ids"].as_array().and_then(|v|v.iter().map(|v|v.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>()){Some(v)=>v,None=>return answer(req,400,json!({"error":"Invalid ids"}))}};if ids.is_empty()||ids.iter().any(|id|id.is_empty()||!id.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-')){return answer(req,400,json!({"error":"Invalid ids"}))}

  let dir=workspace_paths::resolve(root,default,wid);if !valid_workspace(&dir)||legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid)){return answer(req,404,json!({"error":"Workspace unavailable"}))}let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let result=note_locks().with_unleased(wid,&ids,||atlas_native_storage_contract::delete_objects(&dir,&ids));drop(guard);if matches!(&result,Ok(Ok(_))){if let Some(service)=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None}){let _=service.enqueue(&dir,None);}}return match result{Ok(Ok(v))=>{let board=board_tag(v);answer(req,200,if single{json!({"ok":true,"board":board})}else{board})},Ok(Err(_))=>answer(req,409,json!({"error":"Delete failed"})),Err(_)=>answer(req,409,json!({"error":"Note is being edited"}))};
 }
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if leases_enabled() && parts.len()==4 && parts[0..2]==["api","w"] && parts[3]=="board" && method=="GET" {let wid=parts[2];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))){return answer(req,400,json!({"error":"Invalid workspace"}))}let dir=workspace_paths::resolve(root,default,wid);if !valid_workspace(&dir){return answer(req,404,json!({"error":"Workspace unavailable"}))}let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let result=call("get-board",&dir,&[]);drop(guard);return match result{Ok(v)=>answer(req,200,board_tag(v)),Err(_)=>answer(req,409,json!({"error":"Workspace unavailable"}))};}
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if leases_enabled() && parts.len()==4 && parts[0..2]==["api","w"] && parts[3]=="board" && method=="PUT" {let wid=parts[2];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))){return answer(req,400,json!({"error":"Invalid workspace"}))}let next=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid board"}))};

  let dir=workspace_paths::resolve(root,default,wid);if !valid_workspace(&dir)||legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid)){return answer(req,404,json!({"error":"Workspace unavailable"}))}let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let result=note_locks().with_board(wid,|ids|->Result<Value,Box<dyn std::error::Error>>{let old=call("get-board",&dir,&[])?;let(clean,revision)=board_without_revision(&next).ok_or("Invalid board revision")?;if board_revision(&old)!=revision||!board_preserves_leased(&old,&clean,ids){return Err("Board revision conflict".into())}call("put-board",&dir,&[&clean.to_string()])?;Ok(board_tag(call("get-board",&dir,&[])?))});#[cfg(any(feature="test-hook",feature="agent-write"))] if let Ok(Ok(v))=&result {if let Some((clean,_))=board_without_revision(v){large_note_queue::record_committed(&dir,clean);}}drop(guard);return match result{Ok(Ok(v))=>answer(req,200,v),_=>answer(req,409,json!({"error":"Board changed during editing"}))};
 }
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if leases_enabled() && parts.len()==4 && parts[0..2]==["api","w"] && parts[3]=="board-rescue" && method=="POST" {let wid=parts[2];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))){return answer(req,400,json!({"error":"Invalid workspace"}))}let b=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};let action=match b["action"].as_str(){Some(v @ ("open"|"save"|"list"|"delete"|"close"))=>v,_=>return answer(req,400,json!({"error":"Invalid action"}))};let secret=if action=="open"{format!("{}{}",uuid::Uuid::new_v4().simple(),uuid::Uuid::new_v4().simple())}else if action=="save"||action=="close"{match b["session"].as_str().filter(|v|v.len()==64&&v.bytes().all(|c|c.is_ascii_hexdigit())){Some(v)=>v.to_owned(),None=>return answer(req,400,json!({"error":"Invalid session"}))}}else{String::new()};let hash=if action=="delete"{match b["id"].as_str().filter(|v|v.len()==64&&v.bytes().all(|c|c.is_ascii_hexdigit())){Some(v)=>v.to_owned(),None=>return answer(req,400,json!({"error":"Invalid id"}))}}else{rescue_hash(&secret)};let board=if action=="save"||action=="delete"{if !b["board"].is_object(){return answer(req,400,json!({"error":"Invalid board"}))}b["board"].to_string()}else{String::new()};
 let result:Result<Value,String>={let dir=workspace_paths::resolve(root,default,wid);if !valid_workspace(&dir)||legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid)){Err("Workspace unavailable".into())}else{match atlas_native_storage_contract::workspace_lock(&dir){Ok(_guard)=>atlas_native_storage_contract::board_rescue(&dir,action,&hash,&board).map_err(|e|e.to_string()),Err(_)=>Err("Workspace unavailable".into())}}};return match result{Ok(mut v)=>{if action=="open"{v["session"]=json!(secret)}answer(req,200,v)},Err(_)=>answer(req,409,json!({"error":"Board rescue unavailable"}))};}
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if leases_enabled() && method=="POST" && parts.len()>=5 && parts[0..2]==["api","w"] && ((parts.len()==6&&parts[3]=="objects"&&parts[5]=="undo-create")||(parts.len()==6&&parts[3]=="trash"&&parts[5]=="restore")||(parts.len()==5&&parts[3..5]==["trash","restore-many"])) {let wid=parts[2];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))){return answer(req,400,json!({"error":"Invalid workspace"}))}let input=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};let action=if parts[3]=="objects"{"undo"}else if parts.len()==6{"restore-one"}else{"restore-many"};let ids=if parts.len()==6{vec![parts[4].to_owned()]}else{match input["ids"].as_array().and_then(|v|v.iter().map(|v|v.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>()){Some(v)=>v,None=>return answer(req,400,json!({"error":"Invalid ids"}))}};if ids.is_empty()||ids.iter().any(|id|id.is_empty()||!id.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-')){return answer(req,400,json!({"error":"Invalid ids"}))}let expected=if action=="undo"{match input["expected_revision"].as_str().filter(|v|v.len()==64){Some(v)=>v,None=>return answer(req,400,json!({"error":"Invalid revision"}))}}else{""};

 let dir=workspace_paths::resolve(root,default,wid);if !valid_workspace(&dir)||legacy::entries(root).map_or(true,|e|e.iter().any(|x|x["id"]==wid)){return answer(req,404,json!({"error":"Workspace unavailable"}))}let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let result=note_locks().with_unleased(wid,&ids,||->Result<Value,Box<dyn std::error::Error>>{if action=="undo"{atlas_native_storage_contract::undo_created(&dir,&ids[0],expected)?;return Ok(json!({"ok":true}))}let board=atlas_native_storage_contract::restore_objects(&dir,&ids)?;if action=="restore-one"{Ok(board["objects"].as_array().and_then(|a|a.iter().find(|o|o["id"]==ids[0])).cloned().ok_or("Object unavailable")?)}else{Ok(board)}});drop(guard);if matches!(&result,Ok(Ok(_))){let service=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None});#[cfg(any(feature="test-hook",feature="agent-write"))] if atlas_native_storage_contract::agent_index_queue::pending(&dir).unwrap_or(false){large_note_queue::start(dir.clone(),service);}else if let Some(service)=service{let _=service.enqueue(&dir,None);}#[cfg(not(any(feature="test-hook",feature="agent-write")))] if let Some(service)=service{let _=service.enqueue(&dir,None);}}return match result{Ok(Ok(v))=>answer(req,200,v),_=>answer(req,409,json!({"error":"Operation unavailable"}))};}
 // Exercise the production-shaped mutation paths before making leases mandatory.
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if leases_enabled() && parts.len()>=5 && parts.len()<=6 && parts[0..2]==["api","w"] && parts[3]=="notes" && ((parts.len()==5 && method=="PUT") || (parts.len()==6 && parts[5]=="draft" && (method=="PUT"||method=="DELETE"))) {
  let wid=parts[2];let nid=parts[4];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))) || nid.is_empty() || !nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return answer(req,400,json!({"error":"Invalid identifier"}))}
  let token=req.headers().iter().filter(|h|h.field.equiv("X-Atlas-Edit-Lease")).map(|h|h.value.as_str().to_owned()).collect::<Vec<_>>();if token.len()!=1{return answer(req,409,json!({"error":"Edit lease required"}))}
  let b=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};let (Some(title),Some(text))=(b["title"].as_str(),b["text"].as_str())else{return answer(req,400,json!({"error":"Invalid content"}))};let dir=workspace_paths::resolve(root,default,wid);

  if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){return answer(req,501,json!({"error":"Workspace not supported"}))}
  let lease=note_edit_lock::Lease{workspace:wid.into(),note:nid.into(),actor:"human".into(),id:token[0].clone()};let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let action=if parts.len()==5 {"update-note"}else if method=="PUT" {"save-note-draft"}else{"clear-note-draft"};let result=note_locks().with_lease(&lease,||call(action,&dir,&[nid,title,text]));drop(guard);if action=="update-note" && matches!(&result,Ok(Ok(_))){if let Some(service)=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None}){let _=service.enqueue(&dir,Some(nid));}}
  return match result{Ok(Ok(v))=>answer(req,200,v),Ok(Err(_))=>answer(req,500,json!({"error":"Save failed"})),Err(_)=>answer(req,409,json!({"error":"Edit lease unavailable"}))};
 }
 // Experimental atomic commit; ordinary edit routes do not enforce leases yet.
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="notes" && parts[5]=="edit-commit" && method=="POST" {
  let wid=parts[2];let nid=parts[4];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))) || nid.is_empty() || !nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return answer(req,400,json!({"error":"Invalid identifier"}))}
  let b=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};let Some(id)=b["lease"].as_str() else{return answer(req,400,json!({"error":"Missing lease"}))};let (Some(title),Some(text))=(b["title"].as_str(),b["text"].as_str())else{return answer(req,400,json!({"error":"Invalid content"}))};let dir=workspace_paths::resolve(root,default,wid);

  if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){return answer(req,501,json!({"error":"Workspace not supported"}))}
  let lease=note_edit_lock::Lease{workspace:wid.into(),note:nid.into(),actor:"human".into(),id:id.into()};let _guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let result=note_locks().with_lease(&lease,||->Result<Value,Box<dyn std::error::Error>>{call("save-note-draft",&dir,&[nid,title,text])?;edit_commit_barrier();call("update-note",&dir,&[nid,title,text])?;call("clear-note-draft",&dir,&[nid,title,text])?;call("get-note",&dir,&[nid])});drop(_guard);if matches!(&result,Ok(Ok(_))){if let Some(service)=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None}){let _=service.enqueue(&dir,Some(nid));}}
  return match result{Ok(Ok(v))=>answer(req,200,v),Ok(Err(_))=>answer(req,500,json!({"error":"Save failed"})),Err(_)=>answer(req,409,json!({"error":"Edit lease unavailable"}))};
 }
 // Rescue copies are session-scoped; the secret remains valid after lease expiry.
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="notes" && parts[5]=="rescue-draft" && method=="POST" {
  let wid=parts[2];let nid=parts[4];if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))) || nid.is_empty() || !nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-'){return answer(req,400,json!({"error":"Invalid identifier"}))}let b=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};let action=match b["action"].as_str(){Some("save")=>"save",Some("get")=>"get",Some("list")=>"list",Some("delete")=>"delete",_=>return answer(req,400,json!({"error":"Invalid action"}))};let secret=if action=="list"||action=="delete"{""}else{match b["session"].as_str().filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())){Some(v)=>v,None=>return answer(req,400,json!({"error":"Invalid session"}))}};let (title,text)=if action=="save"||action=="delete" {match (b["title"].as_str(),b["text"].as_str()){(Some(a),Some(b))=>(a,b),_=>return answer(req,400,json!({"error":"Invalid content"}))}}else{("","")};let hash=if action=="delete"{match b["id"].as_str().filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())){Some(v)=>v.to_owned(),None=>return answer(req,400,json!({"error":"Invalid id"}))}}else{rescue_hash(secret)};

  let dir=workspace_paths::resolve(root,default,wid);if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){return answer(req,404,json!({"error":"Workspace unavailable"}))}let guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let result=if action=="save"{atlas_native_storage_contract::save_rescue_draft(&dir,nid,&hash,title,text).map(|()|json!({"ok":true}))}else if action=="delete"{atlas_native_storage_contract::delete_rescue_draft(&dir,nid,&hash,title,text).map(|deleted|json!({"deleted":deleted}))}else if action=="list"{atlas_native_storage_contract::list_rescue_drafts(&dir,nid).map(|drafts|json!({"drafts":drafts.into_iter().map(|(id,title,text)|json!({"id":id,"title":title,"text":text})).collect::<Vec<_>>()}))}else{atlas_native_storage_contract::get_rescue_draft(&dir,nid,&hash).map(|v|json!({"draft":v.map(|(title,text)|json!({"title":title,"text":text}))}))};drop(guard);return match result{Ok(v)=>answer(req,200,v),Err(_)=>answer(req,409,json!({"error":"Rescue unavailable"}))};
 }
 // Not shipped until mutations enforce leases.
 #[cfg(any(feature="test-hook",feature="owner-leases"))]
 if parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="notes" && parts[5]=="edit-lease" && method=="POST" {
  let wid=parts[2];let nid=parts[4];
  if !(wid=="default"||(wid.len()==32&&wid.bytes().all(|b|b.is_ascii_hexdigit()))) || nid.is_empty() || !nid.bytes().all(|b|b.is_ascii_hexdigit()||b==b'-') {return answer(req,400,json!({"error":"Invalid identifier"}))}
  let b=match body(&mut req){Ok(v)=>v,Err(_)=>return answer(req,400,json!({"error":"Invalid request"}))};

  let dir=workspace_paths::resolve(root,default,wid);
  if legacy::entries(root).map_or(true,|entries|entries.iter().any(|e|e["id"]==wid))||!valid_workspace(&dir){return answer(req,501,json!({"error":"Workspace not supported"}))}
  let _guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(v)=>v,Err(_)=>return answer(req,409,json!({"error":"Workspace unavailable"}))};let locks=note_locks();let ttl=edit_ttl();
  let result=match b["action"].as_str(){
   Some("acquire")=>locks.acquire_checked(wid,nid,"human",false,ttl,||{call("note-exists",&dir,&[nid]).map_err(|_|note_edit_lock::Error::DraftCheckFailed)?;atlas_native_storage_contract::get_note_draft(&dir,nid).map(|x|x.is_some()).map_err(|_|note_edit_lock::Error::DraftCheckFailed)}).and_then(|v|{let hash=rescue_hash(&v.id);let registered=locks.with_lease(&v,||atlas_native_storage_contract::register_rescue_session(&dir,nid,&hash)).map_err(|_|note_edit_lock::Error::DraftCheckFailed).and_then(|r|r.map_err(|_|note_edit_lock::Error::DraftCheckFailed));if registered.is_err(){let _=locks.release(&v);}registered.map(|_|json!({"lease":v.id,"ttl_seconds":120}))}),
   Some(action @ ("renew"|"release"))=>{let Some(id)=b["lease"].as_str() else{return answer(req,400,json!({"error":"Missing lease"}))};let lease=note_edit_lock::Lease{workspace:wid.to_owned(),note:nid.to_owned(),actor:"human".into(),id:id.into()};if action=="renew"{locks.renew(&lease,ttl)}else{let released=locks.release(&lease);if released.is_ok(){let _=atlas_native_storage_contract::clear_empty_rescue_session(&dir,nid,&rescue_hash(id));}released}.map(|()|json!({"ok":true,"ttl_seconds":120}))},
   _=>return answer(req,400,json!({"error":"Invalid action"})),
  };drop(_guard);return match result{Ok(v)=>answer(req,200,v),Err(e)=>answer(req,409,json!({"error":format!("{e:?}")}))};
 }
 if parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="rag" && (parts[4]=="events"||parts[4]=="cancel") {
  let wid=parts[2];let id=parts[5];let cookie=None;
  if parts[4]=="events" && method=="GET" {let after=url.split_once('?').map(|(_,q)|url::form_urlencoded::parse(q.as_bytes()).find(|(k,_)|k=="after").and_then(|(_,v)|v.parse::<u64>().ok()).unwrap_or(0)).unwrap_or(0);return match rag_stream::events(wid,id,cookie,after){Some(v)=>answer(req,200,v),None=>answer(req,404,json!({"error":"Not found"}))}}
  if parts[4]=="cancel" && method=="POST" {return if rag_stream::cancel(wid,id,cookie){answer(req,200,json!({"ok":true}))}else{answer(req,400,json!({"error":"Invalid request"}))}}
  return answer(req,404,json!({"error":"Not found"}));
 }
 if method=="POST" && parts.len()==5 && parts[0..2]==["api","w"] && (parts[3..5]==["rag","search"]||parts[3..5]==["chat","send"]) {let wid=parts[2];rag_stream::prepare(wid,None);}

 // The test-only barrier reproduces a slow unrelated workspace operation.
 #[cfg(feature="test-hook")]
 if path=="/api/test/hold-serial"&&method=="POST" {let Some(dir)=std::env::var_os("ATLAS_TEST_SETTINGS_SERIAL_BARRIER") else{return answer(req,404,json!({"error":"Not found"}))};let _guard=match serial.lock(){Ok(g)=>g,Err(_)=>return answer(req,500,json!({"error":"Server unavailable"}))};let path=std::path::Path::new(&dir);let _=std::fs::write(path.join("ready"),b"ready");let until=std::time::Instant::now()+std::time::Duration::from_secs(10);while !path.join("resume").exists()&&std::time::Instant::now()<until{std::thread::sleep(std::time::Duration::from_millis(10));}return answer(req,200,json!({"ok":true}))}
 // Settings are independent of workspace I/O and must remain readable while it is busy.
 if path=="/api/settings/app"&&method=="GET" {return answer(req,200,app_settings(choice,device))}
 if parts.len()==5&&parts[0..2]==["api","w"]&&parts[3..5]==["chat","send"]&&method=="POST"&&app_settings(choice,device)["chat_enabled"]==false{return answer(req,403,json!({"error":"Чат выключен в настройках поиска"}))}
 // Status must stay observable while the index worker holds the workspace lock.
 if parts.len()==5 && parts[0..2]==["api","w"] && parts[3..]==["semantic","status"] && method=="GET" {
  let wid=parts[2];if portable_worker::busy(wid){return answer(req,409,json!({"error":"Идёт копирование пространства"}))}let dir=workspace_paths::resolve(root,default,wid);
  if (wid=="default" && root.join(".default-deleted").exists()) || (wid!="default" && (wid.len()!=32 || !wid.chars().all(|c|c.is_ascii_hexdigit()))) || !valid_workspace(&dir) {return answer(req,404,json!({"error":"Not found"}))}
  let state=model.lock().map(|v|v.clone()).unwrap_or(ModelState::Failed("Состояние модели недоступно".to_owned()));
  return match state {ModelState::Ready(service)=>answer(req,200,service.status(&dir)),other=>{let message=match other{ModelState::Loading=>"Загрузка модели".to_string(),ModelState::Failed(e)=>format!("Ошибка загрузки модели: {e}"),_=>"Модель не загружена".to_string()};answer(req,200,json!({"available":false,"message":message,"processing_ids":[],"failed_ids":[]}))}};
 }
 // Cancellation must not wait for a workspace lock held by indexing.
 if parts.len()==5 && parts[0..2]==["api","w"] && parts[3..]==["semantic","cancel"] && method=="POST" {
  let wid=parts[2];if portable_worker::busy(wid){return answer(req,409,json!({"error":"Идёт копирование пространства"}))}let dir=workspace_paths::resolve(root,default,wid);
  if (wid=="default" && root.join(".default-deleted").exists()) || (wid!="default" && (wid.len()!=32 || !wid.chars().all(|c|c.is_ascii_hexdigit()))) || !valid_workspace(&dir) {return answer(req,404,json!({"error":"Not found"}))}
  if body(&mut req).is_err(){return answer(req,400,json!({"error":"Invalid request"}))}
  let service=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None});
  return match service {Some(service)=>{service.cancel(&dir);answer(req,200,json!({"ok":true}))},None=>answer(req,503,json!({"error":"Модель не загружена"}))};
 }
 // Models downloaded after launch become available without starting their processes.
 {let _creation_guard=match serial.lock(){Ok(g)=>g,Err(_)=>return answer(req,500,json!({"error":"Server unavailable"}))};
 if parts.len()>=4 && parts[0..2]==["api","w"] && (parts[3]=="semantic" || (method=="POST" && (parts[3]=="search" || parts[3]=="rag" || (parts[3]=="chat"&&parts.get(4)==Some(&"send"))))) {
  let config=app_settings(choice,device);let path=choice.dir.join(if config["embedding_variant"]=="q8" {"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});
  if config["semantic_enabled"]==true && path.is_file() && !choice.exe.is_empty() {
   if let Ok(mut slot)=model.lock(){if matches!(*slot,ModelState::Disabled){let selected=device.selected_pair().0;match semantic::SemanticService::start_lazy(&choice.exe,&path.to_string_lossy(),&selected){Ok(service)=>{*slot=match service.set_images(config["image_enabled"]==true){Ok(())=>ModelState::Ready(service),Err(e)=>ModelState::Failed(e)}},Err(e)=>*slot=ModelState::Failed(e)}}}
  }
 }
 if parts.len()>=4 && parts[0..2]==["api","w"] && (parts[3]=="rag" || (parts[3]=="chat" && method=="POST" && parts.get(4)==Some(&"send"))) {
  let config=app_settings(choice,device);let selected=choice.selected.lock().map(|v|v.clone()).unwrap_or_else(|_|"e2b".into());let path=choice.dir.join(answer_model_filename(&selected).unwrap_or("gemma-4-e2b-it-q4.gguf"));
  if config["rag_enabled"]==true && path.is_file() && !choice.exe.is_empty() {if let Ok(mut slot)=rag.lock(){if matches!(*slot,RagState::Disabled){*slot=RagState::Ready(std::sync::Arc::new(rag_model::RagModel::lazy_with_ngram(choice.exe.clone(),path.to_string_lossy().into_owned(),device.selected_pair().1,config["ngram_enabled"]==true)));}}}
 }
 }

 #[cfg(any(feature="test-hook",feature="agent-search"))]
 if parts.len()>=3&&parts[0..2]==["api","workspaces"]&&((parts.len()==4&&parts[3]=="close"&&method=="POST")||(parts.len()==3&&method=="DELETE")){let _gate=match agent_profiles::publication_gate().lock(){Ok(g)=>g,Err(_)=>return answer(req,503,json!({"error":"Unavailable"}))};if let Ok(mut e)=agent_workspace_epochs().lock(){let n=e.entry(parts[2].to_owned()).or_default();*n=n.wrapping_add(1);}rag_stream::drop_workspace(parts[2]);}
 if parts.len()==4&&parts[0..2]==["api","workspaces"]&&parts[3]=="close"&&method=="POST"{rag_stream::drop_workspace(parts[2]);}
 if parts.len()==3&&parts[0..2]==["api","workspaces"]&&method=="DELETE"{rag_stream::drop_workspace(parts[2]);}

 if parts.len()==5&&parts[0..2]==["api","w"]&&parts[3]=="chat" {let wid=parts[2];if wid!="default"&&(wid.len()!=32||!wid.bytes().all(|b|b.is_ascii_hexdigit())){return answer(req,404,json!({"error":"Пространство недоступно"}))}let dir=workspace_paths::resolve(root,default,wid);let semantic=model.lock().ok().and_then(|m|if let ModelState::Ready(s)=&*m{Some(s.clone())}else{None});let limit=app_settings(choice,device)["chat_context_limit"].as_u64().unwrap_or(8192) as usize;return local_chat::handle(req,&dir,&parts[3..],&method,semantic.as_ref(),rag,limit)}
 if parts.len()==6 && parts[0..2]==["api","w"] && parts[3]=="files" && parts[5]=="content" && method=="GET" {
   let wid=parts[2];let id=parts[4];let valid_id=|s:&str|!s.is_empty()&&s.chars().all(|c|c.is_ascii_hexdigit()||c=='-');
   if (wid=="default" && root.join(".default-deleted").exists()) || (wid!="default" && (wid.len()!=32||!valid_id(wid)))||!valid_id(id){return answer(req,404,json!({"error":"Not found"}))}
   let dir=workspace_paths::resolve(root,default,wid);let _serial=match serial.lock(){Ok(g)=>g,Err(_)=>return answer(req,500,json!({"error":"Server unavailable"}))};if portable_worker::busy(wid){return answer(req,409,json!({"error":"Идёт копирование пространства"}))}let _guard=match atlas_native_storage_contract::workspace_lock(&dir){Ok(g)=>g,Err(_)=>return answer(req,404,json!({"error":"Not found"}))};let found=(|| -> Result<(std::fs::File,String),Box<dyn std::error::Error>> {if !valid_workspace(&dir){return Err("unsafe".into())}let db=rusqlite::Connection::open(dir.join("atlas.sqlite3"))?;let (path,title):(String,String)=db.query_row("SELECT path,title FROM objects WHERE id=? AND kind='file' AND id NOT IN (SELECT id FROM trash)",[id],|r|Ok((r.get(0)?,r.get(1)?)))?;let target=dir.join(path).canonicalize()?;if !target.starts_with(dir.canonicalize()?){return Err("unsafe".into())}Ok((std::fs::File::open(target)?,title))} )();
   drop(_guard);drop(_serial);match found {Ok((file,title))=>{let (content_type,safe)=mime(&title);let encoded=percent_encoding::utf8_percent_encode(&title,percent_encoding::NON_ALPHANUMERIC).to_string();let disposition=format!("{}; filename*=UTF-8''{}",if safe {"inline"}else{"attachment"},encoded);let range=req.headers().iter().find(|h|h.field.equiv("Range")).map(|h|h.value.as_str().to_owned());let size=match file.metadata(){Ok(m)=>m.len(),Err(_)=>return answer(req,500,json!({"error":"Файл недоступен"}))};let (start,end,status)=match range {None=>(0,size,200),Some(value)=>match parse_range(&value,size){Some((a,b))=>(a,b,206),None=>return answer(req,416,json!({"error":"Неверный диапазон"}))}};let mut file=file;if std::io::Seek::seek(&mut file,std::io::SeekFrom::Start(start)).is_err(){return answer(req,500,json!({"error":"Файл недоступен"}))}let mut headers=vec![Header::from_bytes("Accept-Ranges","bytes").unwrap()];if status==206{headers.push(Header::from_bytes("Content-Range",format!("bytes {}-{}/{}",start,end-1,size)).unwrap())}let mut response=Response::new(StatusCode(status),headers,std::io::Read::take(file,end-start),Some((end-start) as usize),None);response.add_header(Header::from_bytes("Content-Type",content_type).unwrap());response.add_header(Header::from_bytes("Content-Disposition",disposition).unwrap());response.add_header(Header::from_bytes("X-Content-Type-Options","nosniff").unwrap());response.add_header(Header::from_bytes("Content-Security-Policy","sandbox; default-src 'none'").unwrap());let _=req.respond(response);return},Err(_)=>return answer(req,404,json!({"error":"Not found"}))}
 }
 if parts.len()>=3 && ((parts[0..2]==["api","w"])||(parts[0..2]==["api","workspaces"]&&parts.len()==4&&parts[3]=="close")||(parts[0..2]==["api","workspaces"]&&parts.len()==3&&matches!(method.as_str(),"PATCH"|"DELETE"))) && portable_worker::busy(parts[2]) {return answer(req,409,json!({"error":"Идёт копирование пространства"}))}
 let upload=(method=="POST" && parts.len()==4 && parts[3]=="files") || (method=="PUT" && parts.len()==5 && parts[3]=="files");
 let staged=if upload {let size=match req.body_length(){Some(n) if n <= 10usize*1024*1024*1024=>n as u64,_=>return answer(req,400,json!({"error":"Invalid file size"}))}; let wid=parts[2];if (wid=="default" && root.join(".default-deleted").exists()) || (wid!="default" && (wid.len()!=32 || !wid.chars().all(|c|c.is_ascii_hexdigit()))) {return answer(req,404,json!({"error":"Not found"}))} let upload_dir=workspace_paths::resolve(root,default,wid);if upload_dir.is_symlink() || !upload_dir.is_dir() {return answer(req,404,json!({"error":"Not found"}))} let p=upload_dir.join(format!(".atlas-upload-{}",uuid::Uuid::new_v4())); let staged=Staged(p); let mut options=std::fs::OpenOptions::new(); options.write(true).create_new(true); #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt; options.mode(0o600);} let mut f=match options.open(&staged.0){Ok(f)=>f,Err(_)=>return answer(req,400,json!({"error":"Upload failed"}))}; let mut reader=ExactReader{source:req.as_reader(),remaining:size}; if std::io::copy(&mut reader,&mut f).is_err(){return answer(req,400,json!({"error":"Incomplete upload"}))} Some(staged)} else {None};
 let bodyless_close=method=="POST" && parts.len()==4 && parts[0..2]==["api","workspaces"] && parts[3]=="close";
 let prepared=if !upload && !bodyless_close && (matches!(method.as_str(),"POST"|"PUT"|"PATCH")||(method=="DELETE"&&path.ends_with("/draft"))) {Some(body(&mut req))} else {None};
 let mut request_serial=Some(match serial.lock(){Ok(g)=>g,Err(_)=>return answer(req,500,json!({"error":"Server unavailable"}))});
 let model_state=model.lock().map(|v|v.clone()).unwrap_or(ModelState::Failed("Состояние модели недоступно".to_owned()));
 let semantic=if let ModelState::Ready(ref service)=model_state {Some(service)} else {None};
 let run=(|| -> Result<(u16,Value),Box<dyn std::error::Error>> {
  if parts.len()>=3 && ((parts[0..2]==["api","w"])||(parts[0..2]==["api","workspaces"]&&parts.len()==4&&parts[3]=="close")||(parts[0..2]==["api","workspaces"]&&parts.len()==3&&matches!(method.as_str(),"PATCH"|"DELETE"))) && portable_worker::busy(parts[2]) {return Ok((409,json!({"error":"Идёт копирование пространства"})))}
  if parts==["api","settings","preview-text-size"]&&method=="GET" {return Ok((200,json!({"size":read_preview_text_size(&choice.dir)})))}
  if parts==["api","settings","preview-text-size"]&&method=="PUT" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let size=match b["size"].as_u64(){Some(size) if (10..=32).contains(&size)=>size,_=>return Ok((400,json!({"error":"Неверный размер текста"})))};write_preview_text_size(&choice.dir,size)?;return Ok((200,json!({"size":size})))}
  // A ready device with a loading model indicates an explicit asynchronous model switch.
  if parts==["api","settings","app"]&&method=="PUT" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let old=app_settings(&choice,&device);if old["embedding"]=="ane" && semantic.is_some_and(|s|s.active_device().is_err()){
   return Ok((409,json!({"error":"ANE готовит модель или обрабатывает текст. Повторите применение настроек через несколько секунд."})))
  }
  let requested_ngram=b["ngram_enabled"].as_bool().unwrap_or(old["ngram_enabled"]==true)&&b["llm"]=="metal"&&cfg!(target_os="macos");let requested_rag=b["semantic_enabled"]==true&&b["rag_enabled"]==true;let changes_llm=old["model"]!=b["model"] || old["llm"]!=b["llm"] || old["semantic_enabled"]!=b["semantic_enabled"] || (old["rag_enabled"]==true)!=requested_rag || (old["ngram_enabled"]==true)!=requested_ngram;{let state=rag.lock().map_err(|_|"model unavailable")?;if matches!(*state,RagState::Loading) && (changes_llm || device.is_ready()){return Ok((409,json!({"error":"Дождитесь завершения загрузки модели и повторите применение настроек"})))}}if let Err(e)=save_app_settings(&choice,&device,&b){return Ok((400,json!({"error":e})))}let embedding=b["embedding"].as_str().ok_or("invalid embedding")?;let llm=b["llm"].as_str().ok_or("invalid llm")?;let enabled=b["semantic_enabled"]==true;let rag_enabled=enabled&&b["rag_enabled"]==true;let ngram_enabled=b["ngram_enabled"].as_bool().unwrap_or(old["ngram_enabled"]==true)&&llm=="metal"&&cfg!(target_os="macos");let new_path=choice.dir.join(if b["embedding_variant"]=="q8" {"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});let old_path=choice.dir.join(if old["embedding_variant"]=="q8" {"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});if let Some(service)=semantic {if let Err(e)=service.reconfigure_model(Some(&new_path.to_string_lossy()),embedding,enabled).and_then(|_|service.set_images(b["image_enabled"]==true)){let restore=service.reconfigure_model(Some(&old_path.to_string_lossy()),old["embedding"].as_str().unwrap_or("cpu"),old["semantic_enabled"]==true).and_then(|_|service.set_images(old["image_enabled"]==true));if restore.is_err()||save_app_settings(&choice,&device,&old).is_err(){return Err("Не удалось восстановить настройки после ошибки. Перезапустите Atlas.".into())}return Err(e.into())}}let name=b["model"].as_str().ok_or("invalid model")?;let path=choice.dir.join(answer_model_filename(name).ok_or("Неизвестная модель")?);{let mut state=rag.lock().map_err(|_|"model unavailable")?;if let RagState::Ready(model)=&*state {if let Err(e)=model.reconfigure_with_ngram(path.to_string_lossy().as_ref(),llm,rag_enabled,ngram_enabled){if let Some(service)=semantic {if service.reconfigure_model(Some(&old_path.to_string_lossy()),old["embedding"].as_str().unwrap_or("cpu"),old["semantic_enabled"]==true).and_then(|_|service.set_images(old["image_enabled"]==true)).is_err(){return Err("Не удалось восстановить настройки после ошибки. Перезапустите Atlas.".into())}}if save_app_settings(&choice,&device,&old).is_err(){return Err("Не удалось восстановить настройки после ошибки. Перезапустите Atlas.".into())}return Err(e.into())}}if matches!(*state,RagState::Failed(_)) && ((old["ngram_enabled"]==true)!=ngram_enabled || old["llm"]!=llm || old["model"]!=name || (old["rag_enabled"]==true)!=rag_enabled){*state=RagState::Disabled;}}*choice.selected.lock().map_err(|_|"model unavailable")?=name.to_owned();device.apply_selected(embedding,llm);if embedding=="ane" && enabled && (old["embedding"]!="ane"||old["semantic_enabled"]!=true) {if let Some(s)=semantic{s.prepare_ane()}}return Ok((200,app_settings(&choice,&device)));}
  if parts==["api","settings","device"]&&method=="GET" {let mut status=device.status();if let Some(service)=semantic {match service.active_device(){Ok(v)=>status["embedding"]["active_device"]=json!(v),Err(())=>status["embedding"]["message"]=json!("Модель занята")}}if let Ok(state)=rag.lock(){if let RagState::Ready(m)=&*state {match m.active_device(){Ok(v)=>status["llm"]["active_device"]=json!(v),Err(())=>status["llm"]["message"]=json!("Модель занята")}}}return Ok((200,status))}
  if parts==["api","settings","device"]&&method=="PUT" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let e=b["embedding"].as_str().ok_or("invalid embedding device")?;let l=b["llm"].as_str().ok_or("invalid llm device")?;return match device.select(e,l) {Ok(())=>Ok((200,device.status())),Err(e)=>Ok((400,json!({"error":e})))};}
  if parts==["api","workspaces","revoke"]&&method=="POST" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;capability::revoke(b["capability"].as_str().unwrap_or(""));return Ok((200,json!({"ok":true})))}

  if parts==["api","workspaces","authorize"]&&method=="POST" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let operation=b["operation"].as_str().ok_or("invalid operation")?;let path=std::path::Path::new(b["path"].as_str().ok_or("invalid path")?);return match capability::issue(operation,path){Ok(value)=>Ok((200,json!({"capability":value}))),Err(e)=>Ok((400,json!({"error":e})))};}
  if parts==["api","workspaces","export"]&&method=="POST" {use std::os::unix::fs::OpenOptionsExt;let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let (selected,destination)=match capability::consume("export",b["capability"].as_str().unwrap_or("")){Ok(v)=>v,Err(_)=>return Ok((403,json!({"error":"Выберите папку заново"})))};let ids=b["ids"].as_array().ok_or("invalid ids")?;if b["move"]==true{return Ok((400,json!({"error":"Доступно только сохранение копии"})))}if ids.is_empty()||ids.len()>100{return Ok((400,json!({"error":"Выберите пространства"})))}let mut unique=std::collections::HashSet::new();for item in ids{let id=item.as_str().ok_or("invalid id")?;if !unique.insert(id.to_owned())||id!="default"&&(id.len()!=32||!id.chars().all(|c|c.is_ascii_hexdigit())){return Ok((400,json!({"error":"Некорректное пространство"})))}}let _reservation=match portable_worker::reserve(unique.into_iter().collect()){Ok(v)=>v,Err(_)=>return Ok((409,json!({"error":"Идёт копирование пространства"})))};drop(request_serial.take());let mut sources=Vec::new();let mut names=Vec::new();let mut local_sessions=Vec::new();
 for item in ids{
 let id=item.as_str().ok_or("invalid id")?;
 if folders::linked(&root.join(id)){return Ok((403,json!({"error":"Подключённые папки не экспортируются"})))}
 if legacy::unsupported(root,default,id){return Ok((409,json!({"error":legacy::MESSAGE})))}
 let path=workspace_paths::resolve(root,default,id);
 if !valid_workspace(&path){return Ok((404,json!({"error":"Пространство недоступно"})))}

local_sessions.push(atlas_native_storage_contract::workspace_session_lock(&path)?);for marker in [".atlas-protected","workspace.atlas"]{match std::fs::symlink_metadata(path.join(marker)){Ok(_)=>return Ok((409,json!({"error":"Формат пространства не поддерживается"}))),Err(error) if error.kind()==std::io::ErrorKind::NotFound=>{},Err(error)=>return Err(error.into())}}if !valid_workspace(&path)||(id=="default"&&root.join(".default-deleted").exists()){return Ok((404,json!({"error":"Пространство недоступно"})))}let title=[".workspace.json",".atlas-workspace.json"].iter().find_map(|name|std::fs::read(path.join(name)).ok().and_then(|raw|serde_json::from_slice::<Value>(&raw).ok()).and_then(|v|v["name"].as_str().map(str::to_owned))).unwrap_or_else(||"Рабочее пространство".to_owned());names.push(title);sources.push(std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_DIRECTORY).open(path)?);}
portable_barrier();
 let (status,mut response)=direct_export::run(&destination,&sources,&names,||{
 use std::os::unix::fs::MetadataExt;
 for (id,source) in ids.iter().zip(&sources){
 let path=workspace_paths::resolve(root,default,id.as_str().unwrap());
 let a=std::fs::symlink_metadata(&path).map_err(|e|e.to_string())?;
 let b=source.metadata().map_err(|e|e.to_string())?;
 if (a.dev(),a.ino())!=(b.dev(),b.ino())||legacy::marked(&path){return Err("Источник изменился".into())}
 }
 Ok(())})?;
 if status==200{if let Some(folder)=response["folder"].as_str(){response["path"]=json!(selected.join(folder).to_string_lossy());}use std::os::unix::fs::MetadataExt;let stable=std::fs::metadata(&selected).ok().zip(destination.metadata().ok()).is_some_and(|(a,b)|a.dev()==b.dev()&&a.ino()==b.ino());if !stable{response["warning"]=json!("Копия создана в выбранной папке, но её расположение изменилось. Проверьте выбранную папку.")}}return Ok((status,response))}
  if parts.len()==4&&parts[0..2]==["api","workspaces"]&&parts[3]=="duplicate"&&method=="POST" {use std::os::unix::fs::OpenOptionsExt;let id=parts[2];if id!="default"&&(id.len()!=32||!id.bytes().all(|c|c.is_ascii_hexdigit())){return Ok((404,json!({"error":"Пространство не найдено"})))}let source=workspace_paths::resolve(root,default,id);if !valid_workspace(&source){return Ok((404,json!({"error":"Пространство не найдено"})))}let fd=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_DIRECTORY).open(source)?;let registry=root.canonicalize()?;drop(request_serial.take());portable_barrier();return portable_worker::run(&fd,&json!({"operation":"import","root":registry.to_string_lossy(),"default":default.to_string_lossy(),"force_copy":true}));}
  if parts==["api","workspaces","import"]&&method=="POST" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let (_selected,fd)=match capability::consume("import",b["capability"].as_str().unwrap_or("")){Ok(v)=>v,Err(_)=>return Ok((403,json!({"error":"Выберите папку заново"})))};let registry=root.canonicalize()?;drop(request_serial.take());portable_barrier();return portable_worker::run(&fd,&json!({"operation":"import","root":registry.to_string_lossy(),"default":default.to_string_lossy()}));}
  if parts==["api","workspaces"]&&method=="GET" {let default_name=std::fs::read_to_string(default.join(".atlas-workspace.json")).ok().and_then(|s|serde_json::from_str::<Value>(&s).ok()).and_then(|v|v["name"].as_str().map(str::to_owned)).unwrap_or_else(||"Рабочее пространство".to_owned());let mut items=if !default_workspace_visible(root,default){vec![]}else{vec![json!({"id":"default","name":default_name})]};let mut paths=std::fs::read_dir(root)?.collect::<Result<Vec<_>,_>>()?;paths.sort_by_key(|e|e.file_name());for entry in paths {let id=entry.file_name().to_string_lossy().to_string();let p=entry.path();if id.len()!=32||!id.chars().all(|c|c.is_ascii_digit()||('a'..='f').contains(&c))||p.is_symlink()||!p.is_dir(){continue}if let Ok(raw)=std::fs::read_to_string(p.join(".workspace.json")){if let Ok(value)=serde_json::from_str::<Value>(&raw){if let Some(name)=value["name"].as_str(){items.push(json!({"id":id,"name":name,"folder":folders::linked(&p),"temporary":folders::linked(&p)&&folders::temporary(&p)}))}}}}workspace_paths::append(root,&mut items);let before=items.len();
  items.retain(|v|v["id"].as_str().is_some_and(|id|!legacy::unsupported(root,default,id)));
  let skipped=items.len()!=before||legacy::entries(root).map_or(true,|v|!v.is_empty())||workspace_paths::has_legacy(root);
  return Ok((200,json!({"workspaces":items,"legacy_skipped":skipped})))}
  if parts==["api","workspaces"]&&method=="POST" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let name=b["name"].as_str().ok_or("invalid name")?.trim();if name.is_empty()||name.chars().count()>100{return Err("invalid name".into())}if b["protected"]==true||b.get("password").is_some()||b["external"]==true{return Ok((400,json!({"error":legacy::MESSAGE})))}let wid=uuid::Uuid::new_v4().simple().to_string();let dir=root.join(&wid);call("create-workspace",&dir,&[])?;std::fs::write(dir.join(".workspace.json"),json!({"name":name}).to_string())?;return Ok((201,json!({"id":wid,"name":name})))}

  if parts.len()>=3&&parts[0..2]==["api","workspaces"] {let wid=parts[2];if wid!="default"&&(wid.len()!=32||!wid.chars().all(|c|c.is_ascii_hexdigit())){return Ok((404,json!({"error":"Not found"})))}let dir=workspace_paths::resolve(root,default,wid);if (wid=="default" && root.join(".default-deleted").exists()) || !valid_workspace(&dir){return Ok((404,json!({"error":"Not found"})))}let _workspace_guard=atlas_native_storage_contract::workspace_lock(&dir)?;if method=="PATCH"&&parts.len()==3 {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let name=b["name"].as_str().ok_or("invalid name")?.trim();if name.is_empty()||name.chars().count()>100{return Err("invalid name".into())}let tmp=dir.join(format!(".workspace-{}.tmp",uuid::Uuid::new_v4()));std::fs::write(&tmp,json!({"name":name}).to_string())?;std::fs::rename(tmp,dir.join(if wid=="default" {".atlas-workspace.json"} else {".workspace.json"}))?;return Ok((200,json!({"id":wid,"name":name})))}if (method=="DELETE"&&parts.len()==3)||(method=="POST"&&parts.len()==4&&parts[3]=="close"&&folders::linked(&dir)&&folders::temporary(&dir)) {if wid=="default" {let owner=dir.join(".atlas-owned");if owner.is_symlink() || !owner.is_file() || std::fs::read_to_string(owner).ok().as_deref()!=Some("atlas-workspace-v1") {return Ok((403,json!({"error":"Папка не подтверждена как пространство Atlas"})))}}if root.is_symlink(){return Err("workspace deletion unavailable".into())}if wid!="default" {let marker=dir.join(".workspace.json");if marker.is_symlink()||!marker.is_file(){return Err("workspace is not registered".into())}let metadata:Value=serde_json::from_slice(&std::fs::read(&marker)?)?;if !metadata["name"].is_string()||!workspace_paths::parent_allowed(root,&dir){return Err("workspace is not registered".into())}}if let Some(service)=semantic {service.close(&dir)?;}let tombstone=dir.parent().ok_or("no parent")?.join(format!(".atlas-deleted-{}",uuid::Uuid::new_v4().simple()));let marker=root.join(".default-deleted");if wid=="default" {std::fs::OpenOptions::new().write(true).create_new(true).open(&marker)?;}if let Err(e)=std::fs::rename(&dir,&tombstone) {if wid=="default" {let _=std::fs::remove_file(&marker);}return Err(e.into())}std::fs::remove_dir_all(tombstone)?;folders::wake();return Ok((200,json!({"ok":true})))}if method=="POST"&&parts.len()==4&&parts[3]=="close" {
   #[cfg(any(feature="test-hook",feature="owner-leases"))] if leases_enabled(){let result=note_locks().close_workspace(wid,||->Result<(),String>{if let Some(service)=semantic{service.close(&dir).map_err(|e|e.to_string())?;}Ok(())}).map_err(|_|"Close failed")?;result.map_err(|_|"Close failed")?;return Ok((200,json!({"ok":true})))}
   if let Some(service)=semantic {service.close(&dir)?;}return Ok((200,json!({"ok":true})))}}
  if parts.len()<4||parts[0..2]!=["api","w"]{return Ok((404,json!({"error":"Not found"})))}let wid=parts[2];if wid!="default"&&(wid.len()!=32||!wid.chars().all(|c|c.is_ascii_hexdigit())){return Ok((404,json!({"error":"Not found"})))}let dir=workspace_paths::resolve(root,default,wid);if (wid=="default" && root.join(".default-deleted").exists()) || !valid_workspace(&dir){return Ok((404,json!({"error":"Not found"})))}let resource=&parts[3..];if resource==["trash"] && method=="GET" {
   // Cleanup may prepare large indexes; unrelated requests must not wait for it.
   use std::os::unix::fs::{MetadataExt,OpenOptionsExt};
   let pinned=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY|libc::O_NOFOLLOW|libc::O_CLOEXEC).open(&dir)?;let original=pinned.metadata()?;
   drop(request_serial.take());
   #[cfg(feature="test-hook")] if let Some(path)=std::env::var_os("ATLAS_TEST_TRASH_PIN_BARRIER") {let path=std::path::Path::new(&path);let _=std::fs::write(path.join("ready"),b"ready");let until=std::time::Instant::now()+std::time::Duration::from_secs(10);while !path.join("go").exists()&&std::time::Instant::now()<until{std::thread::sleep(std::time::Duration::from_millis(10));}}
   let cleanup=local_trash::cleanup(&pinned);
   request_serial=Some(serial.lock().map_err(|_|"Server unavailable")?);
   // Workspace routing or availability may have changed while unlocked.
   let current=std::fs::metadata(&dir).ok();
   if !current.is_some_and(|m|(m.dev(),m.ino())==(original.dev(),original.ino())) || portable_worker::busy(wid) || (wid=="default" && root.join(".default-deleted").exists()) || workspace_paths::resolve(root,default,wid)!=dir || !valid_workspace(&dir) {return Ok((409,json!({"error":"Workspace unavailable"})))}
   match cleanup{Ok(true)=>{if let Some(service)=semantic{let _=service.enqueue(&dir,None);}},Ok(false)=>{},Err(e)=>eprintln!("Atlas: trash cleanup deferred: {e}")}
  }let _workspace_guard=if resource==["files","copy"] {None} else {Some(match atlas_native_storage_contract::workspace_lock(&dir){Ok(g)=>g,Err(_)=>return Ok((409,json!({"error":"Workspace unavailable"})))})};
  if resource==["files","copy"] && method=="POST" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let wid=b["source_workspace"].as_str().ok_or("invalid workspace")?;if wid!="default"&&(wid.len()!=32||!wid.chars().all(|c|c.is_ascii_hexdigit())){return Err("invalid source".into())}if legacy::unsupported(root,default,wid){return Ok((409,json!({"error":legacy::MESSAGE})))}if portable_worker::busy(wid){return Ok((409,json!({"error":"Идёт копирование пространства"})))}let id=b["source_id"].as_str().ok_or("invalid id")?;let expected=b["expected_revision"].as_str().ok_or("invalid revision")?;if (wid!="default" && (wid.len()!=32 || !wid.chars().all(|c|c.is_ascii_hexdigit()))) || id.is_empty() || !id.chars().all(|c|c.is_ascii_hexdigit() || c=='-') || expected.len()!=64 {return Err("invalid source".into())}let source=workspace_paths::resolve(root,default,wid);if !valid_workspace(&source){return Ok((404,json!({"error":"Not found"})))}let d=dir.canonicalize()?;let src=source.canonicalize()?;let mut locks=Vec::new();if d==src {locks.push(atlas_native_storage_contract::workspace_lock(&d)?);} else {let (first,second)=if d<src {(&d,&src)} else {(&src,&d)};locks.push(atlas_native_storage_contract::workspace_lock(first)?);locks.push(atlas_native_storage_contract::workspace_lock(second)?);}if legacy::unsupported(root,default,wid){return Ok((409,json!({"error":legacy::MESSAGE})))}let id=match atlas_native_storage_contract::copy_file_from(&dir,&source,id,expected){Ok(id)=>id,Err(_)=>return Ok((409,json!({"error":"Исходный файл изменился во время копирования"})))};let board=call("get-board",&dir,&[])?;let mut obj=board["objects"].as_array().ok_or("board")?.iter().find(|o|o["id"]==id).ok_or("missing file")?.clone();obj["revision"]=json!(atlas_native_storage_contract::object_revision(&dir,&id)?);return Ok((201,obj))}
  if resource.len()==3 && resource[0]=="objects" && resource[2]=="undo-create" && method=="POST" {let id=resource[1];if id.is_empty() || !id.chars().all(|c|c.is_ascii_hexdigit() || c=='-'){return Ok((404,json!({"error":"Not found"})))}let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let expected=b["expected_revision"].as_str().ok_or("invalid revision")?;if expected.len()!=64{return Err("invalid revision".into())}return match atlas_native_storage_contract::undo_created(&dir,id,expected) {Ok(())=>Ok((200,json!({"ok":true}))),Err(_)=>Ok((409,json!({"error":"Объект изменился; отмена невозможна"})))}}
  if (resource==["files"]&&method=="POST") || (resource.len()==2 && resource[0]=="files" && method=="PUT") {
   let c=req.headers().iter().find(|h|h.field.equiv("Content-Type")).map(|h|h.value.as_str());if c!=Some("application/octet-stream"){return Err("invalid content type".into())}
   let query=url.split_once('?').map(|x|x.1).unwrap_or("");let names:Vec<String>=url::form_urlencoded::parse(query.as_bytes()).filter(|(k,_)|k=="filename").map(|(_,v)|v.into_owned()).collect();if names.len()!=1||names[0].is_empty()||names[0]=="."||names[0]==".."||names[0].contains(['/', '\\', '\0']){return Err("invalid filename".into())}
   let mut reader=std::fs::File::open(&staged.as_ref().ok_or("missing staged upload")?.0)?;
   let id=if method=="POST" { atlas_native_storage_contract::add_file_stream(&dir,&names[0],&mut reader)? } else { let id=resource[1]; if id.is_empty() || !id.chars().all(|c|c.is_ascii_hexdigit() || c=='-') { return Ok((404,json!({"error":"Not found"}))) } atlas_native_storage_contract::replace_file_stream(&dir,id,&names[0],&mut reader)?; id.to_string() };let board=call("get-board",&dir,&[])?;let mut obj=board["objects"].as_array().ok_or("board")?.iter().find(|o|o["id"]==id).ok_or("missing file")?.clone();if method=="POST" { obj["revision"]=json!(atlas_native_storage_contract::object_revision(&dir,&id)?); #[cfg(any(feature="test-hook",feature="owner-leases"))] if leases_enabled(){obj["board"]=board_tag(board.clone());} }return Ok((200,obj))
  }
  if resource.len()==2&&resource[0]=="files"&&method=="PATCH" {let id=resource[1];if id.is_empty()||!id.chars().all(|c|c.is_ascii_hexdigit()||c=='-'){return Ok((404,json!({"error":"Not found"})))}let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let title=b["title"].as_str().ok_or("invalid title")?;atlas_native_storage_contract::rename_file(&dir,id,title)?;return Ok((200,json!({"id":id,"title":title})))}
  if resource.len()==3&&resource[0]=="trash"&&resource[2]=="restore"&&method=="POST" {prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let id=resource[1];let board=atlas_native_storage_contract::restore_objects(&dir,&[id.to_string()])?;let object=board["objects"].as_array().ok_or("board")?.iter().find(|o|o["id"]==id).ok_or("object")?.clone();return Ok((200,object))}
  if resource.len()==2 && resource[0]=="objects" && method=="DELETE" {let id=resource[1]; if id.is_empty() || !id.chars().all(|c|c.is_ascii_hexdigit() || c=='-') {return Ok((404,json!({"error":"Not found"})))} atlas_native_storage_contract::delete_objects(&dir,&[id.to_string()])?; return Ok((200,json!({"ok":true})))}
  if resource==["trash"]&&method=="GET" {return Ok((200,json!({"objects":atlas_native_storage_contract::list_trash(&dir)?})))}
  if method=="POST"&&(resource==["objects","delete-many"]||resource==["trash","restore-many"]) {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let ids=b["ids"].as_array().ok_or("invalid ids")?.iter().map(|v|v.as_str().map(str::to_owned).ok_or("invalid id")).collect::<Result<Vec<_>,_>>()?;let result=if resource==["objects","delete-many"]{atlas_native_storage_contract::delete_objects(&dir,&ids)?}else{atlas_native_storage_contract::restore_objects(&dir,&ids)?};return Ok((200,result))}
  if resource==["board"]&&method=="GET" {return Ok((200,call("get-board",&dir,&[])?))}
  if resource==["board"]&&method=="PUT" {let v=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;call("put-board",&dir,&[&v.to_string()])?;return Ok((200,call("get-board",&dir,&[])?))}
  if resource==["notes"]&&method=="POST" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let title=b["title"].as_str().ok_or("title")?;let text=b["text"].as_str().ok_or("text")?;let v=call("create-note",&dir,&[title,text])?;let id=v["id"].as_str().ok_or("id")?;let revision=atlas_native_storage_contract::object_revision(&dir,id)?;let mut output=json!({"id":id,"title":title,"kind":"note","x":0,"y":0,"revision":revision});#[cfg(any(feature="test-hook",feature="owner-leases"))] if leases_enabled(){output["board"]=board_tag(call("get-board",&dir,&[])?);}return Ok((201,output))}
  if resource==["note-drafts","recover"]&&method=="POST"{let result=call("recover-note-drafts",&dir,&[]);if result.is_err(){if let Some(service)=semantic{let _=service.enqueue(&dir,None);}}return Ok((200,result?))}
  if resource.len()==3&&resource[0]=="notes"&&resource[2]=="draft" {let nid=resource[1];if !nid.chars().all(|c|c.is_ascii_hexdigit()||c=='-'){return Ok((404,json!({"error":"Not found"})))}if method=="GET"{return Ok((200,call("get-note-draft",&dir,&[nid])?))}if method=="PUT"||method=="DELETE"{let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let title=b["title"].as_str().ok_or("title")?;let text=b["text"].as_str().ok_or("text")?;return Ok((200,call(if method=="PUT"{"save-note-draft"}else{"clear-note-draft"},&dir,&[nid,title,text])?))}}
  if resource.len()==2&&resource[0]=="notes" {let nid=resource[1];if !nid.chars().all(|c|c.is_ascii_hexdigit()||c=='-'){return Ok((404,json!({"error":"Not found"})))}if method=="GET" {return Ok((200,call("get-note",&dir,&[nid])?))}if method=="PUT"{let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let title=b["title"].as_str().ok_or("title")?;let text=b["text"].as_str().ok_or("text")?;call("update-note",&dir,&[nid,title,text])?;return Ok((200,call("get-note",&dir,&[nid])?))}}
  if resource.len()==3&&resource[0]=="objects"&&resource[2]=="revision"&&method=="GET" {let id=resource[1];let revision=atlas_native_storage_contract::file_revision(&dir,id)?;return Ok((200,json!({"revision":revision})))}
  if resource.len()==3&&resource[0]=="objects"&&resource[2]=="search-visibility"&&(method=="GET"||method=="PUT") {let id=resource[1];if id.is_empty()||!id.chars().all(|c|c.is_ascii_hexdigit()||c=='-'){return Ok((404,json!({"error":"Not found"})))}let excluded=if method=="PUT"{Some(prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?["excluded"].as_bool().ok_or("invalid flag")?)}else{None};return Ok((200,json!({"excluded":atlas_native_storage_contract::search_visibility(&dir,id,excluded)?})))}
  if resource.len()==3&&resource[0]=="objects"&&(resource[2]=="description"||resource[2]=="search-text") {let id=resource[1];if !id.chars().all(|c|c.is_ascii_hexdigit()||c=='-'){return Ok((404,json!({"error":"Not found"})))}let db=rusqlite::Connection::open(dir.join("atlas.sqlite3"))?;
   if resource[2]=="description"&&method=="PUT" {let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let value=b["description"].as_str().ok_or("invalid description")?;atlas_native_storage_contract::set_file_description(&dir,id,value)?;return Ok((200,json!({"id":id,"description":value})))}
   if resource[2]=="description"&&method=="GET" {let value:String=db.query_row("SELECT description FROM objects WHERE id=? AND kind='file' AND id NOT IN (SELECT id FROM trash)",[id],|r|r.get(0))?;return Ok((200,json!({"id":id,"description":value})))}
   if resource[2]=="search-text"&&method=="GET" {let value:Option<String>=db.query_row("SELECT search_index.body FROM search_index JOIN objects ON objects.id=search_index.object_id WHERE objects.id=? AND objects.id NOT IN (SELECT id FROM trash)",[id],|r|r.get(0))?;return Ok((200,json!({"id":id,"text":value.unwrap_or_default()})))}
  }
  if resource==["history"]&&method=="GET" {
   let db=rusqlite::Connection::open(dir.join("atlas.sqlite3"))?;
   return Ok((200,json!({"items":history::read(&db)?})))
  }
  if resource==["rag","model"]&&method=="POST" {
   if device.restart_only(){return Ok((409,json!({"error":"Не удалось завершить работу модели. Перезапустите Atlas, чтобы повторить загрузку."})))}
   if !device.is_ready(){return Ok((409,json!({"error":"Дождитесь завершения загрузки моделей"})))}
   let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;
   let name=b["model"].as_str().ok_or("invalid model")?;
   let filename=match answer_model_filename(name){Some(v)=>v,None=>return Ok((400,json!({"error":"Неизвестная модель"})))};
   let path=choice.dir.join(filename);if !path.is_file(){return Ok((404,json!({"error":"Модель не загружена"})))}
   let mut state=rag.lock().map_err(|_|"generator unavailable")?;
   if matches!(*state,RagState::Loading){return Ok((409,json!({"error":"Дождитесь загрузки модели"})))}
   let old=std::mem::replace(&mut *state,RagState::Loading);drop(state);if let Ok(mut warning)=choice.warning.lock(){*warning=None;}
   // Requests hold serial here: capture chosen and active mode as one snapshot before spawning.
   let previous_device=device.active_llm();let requested_mode=device.llm_requested();let ngram_enabled=app_settings(&choice,&device)["ngram_enabled"]==true;
   let rag=rag.clone();let choice=choice.clone();let device=device.clone();let name=name.to_owned();
   std::thread::spawn(move||{
    let previous=choice.selected.lock().ok().map(|s|s.clone());
    let had_old=if let RagState::Ready(old)=old {while std::sync::Arc::strong_count(&old)>1 {std::thread::sleep(std::time::Duration::from_millis(25));}drop(old);true}else{false};
    let requested_device=if requested_mode=="legacy" {"metal".to_string()} else {requested_mode.clone()};
    let mut active_device=requested_device.clone();
    let mut warning=String::new();
    let mut started=atlas_llama_probe::Generator::start_device_with_ngram(&choice.exe,path.to_string_lossy().as_ref(),&requested_device,ngram_enabled).map_err(|e|if ngram_enabled&&requested_device=="metal"{format!("Не удалось запустить модель с ускорением. Выключите ускорение в настройках. {e}")}else{e});
    if started.is_err() && requested_device=="metal" && previous_device.is_none() && !ngram_enabled {started=atlas_llama_probe::Generator::start_device(&choice.exe,path.to_string_lossy().as_ref(),"cpu");active_device="cpu".into();warning="GPU Apple недоступен, используется CPU".into();}
    let result=started.and_then(|g|{let tmp=choice.dir.join(".rag-choice.tmp");match std::fs::write(&tmp,&name).and_then(|_|std::fs::rename(&tmp,choice.dir.join("rag-choice"))){Ok(())=>Ok(g),Err(_)=>{drop(g);Err("Не удалось сохранить выбор модели".into())}}});
    let state=match result {Ok(g)=>{if previous_device.is_none() {device.set_llm(Some(&active_device),&warning);}if let Ok(mut selected)=choice.selected.lock(){*selected=name;}RagState::Ready(std::sync::Arc::new(rag_model::RagModel::new_with_ngram(g,choice.exe.clone(),path.to_string_lossy().into_owned(),active_device.clone(),ngram_enabled)))},Err(e)=>{let fallback=previous.filter(|_|had_old).map(|n|choice.dir.join(answer_model_filename(&n).unwrap_or("gemma-4-e2b-it-q4.gguf")));match fallback.and_then(|p|atlas_llama_probe::Generator::start_device_with_ngram(&choice.exe,p.to_string_lossy().as_ref(),&device.llm_requested(),ngram_enabled).ok()){Some(g)=>{if let Ok(mut warning)=choice.warning.lock(){*warning=Some("Не удалось загрузить выбранную модель; восстановлена предыдущая".into());}RagState::Ready(std::sync::Arc::new(rag_model::RagModel::new_with_ngram(g,choice.exe.clone(),choice.dir.join(answer_model_filename(choice.selected.lock().ok().as_deref().map(|s|s.as_str()).unwrap_or("e2b")).unwrap_or("gemma-4-e2b-it-q4.gguf")).to_string_lossy().into_owned(),device.llm_requested(),ngram_enabled)))},None=>{device.set_llm(None,"Не удалось загрузить модель ответа");RagState::Failed(e)}}}};
    if let Ok(mut slot)=rag.lock(){*slot=state}
   });return Ok((202,json!({"ok":true})))
  }
  if resource==["rag","status"]&&method=="GET" {return Ok((200,rag_status(rag,choice)?))}
  if resource==["semantic","status"]&&method=="GET" {return if let Some(service)=semantic {Ok((200,service.status(&dir)))}else{let message=match &model_state {ModelState::Loading=>"Загрузка модели".to_string(),ModelState::Failed(e)=>format!("Ошибка загрузки модели: {e}"),_=>"Модель не загружена".to_string()};Ok((200,json!({"available":false,"message":message,"processing_ids":[],"failed_ids":[]})))}}
  if resource==["semantic","cancel"]&&method=="POST" {prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;return if let Some(service)=semantic {service.cancel(&dir);Ok((200,json!({"ok":true})))}else{Ok((503,json!({"error":"Модель не загружена"})))}}
  if resource==["semantic","rebuild"]&&method=="POST" {let body=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;return if let Some(service)=semantic {if body["force"]==true{service.rebuild_fresh(&dir)?}else{service.resume(&dir)?};Ok((202,json!({"ok":true})))}else{Ok((503,json!({"error":"Модель не загружена"})))}}
  if (resource==["search"] || resource==["rag","search"])&&method=="POST" {
   let b=prepared.clone().ok_or("invalid body")?.map_err(|_|"invalid body")?;let query=b["query"].as_str().ok_or("query")?;
   let is_rag=resource==["rag","search"];
   if b.get("agentic").is_some_and(|v| !v.is_boolean()) {return Err("invalid agentic mode".into())}
   let agentic=b.get("agentic").and_then(Value::as_bool).unwrap_or(false);
   if is_rag {
    #[cfg(feature="test-hook")] let budget=std::env::var("ATLAS_TEST_RAG_DEADLINE_MS").ok().and_then(|v|v.parse::<u64>().ok()).map(std::time::Duration::from_millis).unwrap_or(std::time::Duration::from_secs(150));
    #[cfg(not(feature="test-hook"))] let budget=std::time::Duration::from_secs(150);
    atlas_llama_probe::set_search_deadline(std::time::Instant::now()+budget);
   }
   if !is_rag && b.get("mode").and_then(Value::as_str)==Some("rag") {return Ok((400,json!({"error":"Используйте поиск с ответом"})))}
   if is_rag && (query.is_empty() || query.len()>1000) {return Err("invalid question".into())}
   let is_hybrid=!is_rag && b.get("mode").and_then(Value::as_str)==Some("hybrid");let is_semantic=is_rag || is_hybrid || b.get("mode").and_then(Value::as_str)==Some("semantic");
   let mut rag_answer:Option<String>=None;let mut rag_error:Option<String>=None;let mut rag_sources:Vec<Value>=Vec::new();
   let ids:Option<Vec<String>>=match b.get("object_ids"){None|Some(Value::Null)=>None,Some(Value::Array(v))=>Some(v.iter().map(|x|x.as_str().map(str::to_owned).ok_or("invalid id")).collect::<Result<Vec<_>,_>>()?),_=>return Err("invalid ids".into())};let scope_ids=ids.clone();let ids=atlas_native_storage_contract::search_scope(&dir,ids)?;
   let mut results=Vec::new();
   let _serial_after; let _workspace_after;
   if is_semantic {let service=match semantic {Some(s)=>s,None=>return Ok((503,json!({"error":"Модель не загружена"})))};service.ensure(&dir)?;let revision=match service.revision(&dir){Some(v)=>v,None=>return Ok(semantic_unavailable(&service,&dir))};
    drop(_workspace_guard);drop(request_serial.take());
    results=match service.search(&dir,query,ids.as_deref()){Ok(v)=>v,Err(_)=>{let status=service.status(&dir);if status["cancelled"]==true||status["stopping"]==true{return Ok(semantic_unavailable(&service,&dir))}return Ok((503,json!({"error":if is_rag && atlas_llama_probe::remaining_search_time().is_err(){"Превышено время ожидания поиска"}else{"Семантический поиск недоступен"}}))) }};
    if is_rag {
     results=exclude_image_chunks(results);
     rag_stream::results(&results);
     if rag_stream::cancelled(){return Ok((499,json!({"error":"Поиск остановлен"})))}
     let generator={let guard=rag.lock().map_err(|_|"generator unavailable")?;match &*guard{RagState::Ready(g)=>Some(g.clone()),_=>None}};
     if let Some(generator)=generator {
      let generator=match generator.acquire(){Ok(g)=>g,Err(_) if app_settings(&choice,&device)["ngram_enabled"]==true && !rag_stream::cancelled() && atlas_llama_probe::remaining_search_time().is_ok()=>return Ok((503,json!({"error":"Не удалось запустить модель с ускорением. Выключите ускорение в настройках и попробуйте снова.","results":results}))),Err(e)=>return Err(e.into())};
      (rag_answer,rag_sources,rag_error)=orchestrate_rag(&generator,query,&mut results,agentic,|q|service.search(&dir,q,ids.as_deref()));
     } else if results.is_empty(){rag_answer=Some("Не найдено достаточно близких фрагментов".into())}else{return Ok((503,json!({"error":"Модель ответа не загружена"})))}
    }
    _serial_after=Some(serial.lock().map_err(|_|"server unavailable")?);
    if portable_worker::busy(wid){return Ok((409,json!({"error":"Идёт копирование пространства"})))}
    if !valid_workspace(&dir){return Ok((404,json!({"error":"Not found"})))}
    _workspace_after=Some(atlas_native_storage_contract::workspace_lock(&dir)?);
    if service.revision(&dir)!=Some(revision){return Ok((409,json!({"error":"Рабочее пространство изменилось; повторите поиск"})))}if atlas_native_storage_contract::search_scope(&dir,scope_ids.clone())?!=ids{return Ok((409,json!({"error":"Область поиска изменилась; повторите поиск"})))}
   } else {_serial_after=None;_workspace_after=None;}
   if is_rag && rag_stream::cancelled(){return Ok((499,json!({"error":"Поиск остановлен"})))}
   let db=rusqlite::Connection::open(dir.join("atlas.sqlite3"))?;
   if !is_semantic || is_hybrid {let lexical=atlas_native_storage_contract::search::lexical(&db,query,ids.as_deref(),128)?;results=if is_hybrid {atlas_native_storage_contract::search::fuse(lexical,results)}else{lexical};}
   if !query.trim().is_empty() && (rag_error.is_none() || rag_answer.is_some()){let mut snapshot=results.clone();let mut hashes=std::collections::HashMap::<String,String>::new();for result in &mut snapshot {let id=result["id"].as_str().ok_or("invalid id")?;let hash=if let Some(hash)=hashes.get(id){hash.clone()}else{let (title,text,description):(String,String,String)=db.query_row("SELECT objects.title,COALESCE(search_index.body,''),objects.description FROM objects JOIN search_index ON objects.id=search_index.object_id WHERE objects.id=?",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;let hash=source_hash(&title,&text,&description);hashes.insert(id.to_owned(),hash.clone());hash};result["_source_hash"]=json!(hash);}let mode=if is_rag{"rag"}else if is_hybrid{"hybrid"}else if is_semantic{"semantic"}else{"lexical"};let scope=b.get("object_ids").filter(|x|!x.is_null()).map(|x|x.to_string());let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs_f64();let inserted=rag_stream::commit(||->Result<(),Box<dyn std::error::Error>>{db.execute("INSERT INTO search_history(query,mode,results,created_at,object_ids,scope_known,answer,sources,error,agentic) VALUES(?,?,?,?,?,1,?,?,?,?)",rusqlite::params![query,mode,serde_json::to_string(&snapshot)?,now,scope,rag_answer,if is_rag {Some(serde_json::to_string(&rag_sources)?)} else {None},rag_error,if is_rag {Some(agentic)} else {None}])?;db.execute("DELETE FROM search_history WHERE id NOT IN (SELECT id FROM search_history ORDER BY id DESC LIMIT 100)",[])?;Ok(())});match inserted {Ok(result)=>result?,Err(_)=>return Ok((499,json!({"error":"Поиск остановлен"})))};}
   return Ok((200,if is_rag {json!({"answer":rag_answer,"error":rag_error,"results":results,"sources":rag_sources})} else {json!({"results":results})}))
  }
  Ok((404,json!({"error":"Not found"})))
 })();match run{Ok((status,value))=>{
 if status<300 && method!="GET" && parts.len()>=4 && parts[0..2]==["api","w"] && !(method=="POST" && parts[3]=="notes" && prepared.as_ref().and_then(|v|v.as_ref().ok()).is_some_and(|v|v["title"]=="Новая заметка" && v["text"].as_str().is_some_and(|text|text.chars().all(|c|matches!(c,' '| '\t' | '\r' | '\n'))))) && !parts.ends_with(&["draft"]) && !parts.ends_with(&["search-visibility"]) && !(parts[3]=="note-drafts"&&value["count"].as_u64()==Some(0)) && matches!(parts[3],"notes"|"files"|"objects"|"trash"|"note-drafts") {
  if let Some(service)=semantic {let wid=parts[2];let dir=workspace_paths::resolve(root,default,wid);let id=value.get("id").and_then(Value::as_str).or_else(||if parts.len()>=5 && parts[3]!="note-drafts" && !matches!(parts[4],"delete-many"|"restore-many"|"copy"){Some(parts[4])}else{None});let _=service.enqueue(&dir,id);}
 }
 answer(req,status,value)},Err(e) if e.to_string()=="duplicate edge"=>answer(req,409,json!({"error":"Эти карточки уже связаны"})),Err(_)=>answer(req,400,json!({"error":"Invalid request"}))}
}
struct ModelChoice {exe:String,dir:std::path::PathBuf,selected:std::sync::Mutex<String>,warning:std::sync::Mutex<Option<String>>,default_embedding_variant:std::sync::OnceLock<&'static str>}
fn exclude_image_chunks(mut rows:Vec<Value>)->Vec<Value>{
 rows.retain_mut(|row|{let title=row["title"].as_str().unwrap_or("").to_ascii_lowercase();let image=[".png",".jpg",".jpeg",".gif",".webp",".bmp",".tif",".tiff"].iter().any(|suffix|title.ends_with(suffix));if let Some(chunks)=row["chunks"].as_array_mut(){let had_image=chunks.iter().any(|c|c["field"]=="image");chunks.retain(|c|c["field"]!="image");if image {chunks.iter().any(|c|c["field"]=="description"&&c["text"].as_str().is_some_and(|s|!s.trim().is_empty()))}else{!had_image||!chunks.is_empty()}}else{!image}});rows
}
fn accept_answer(answer:&mut Option<String>,sources:&mut Vec<Value>,proposed:Vec<Value>,generated:Result<String,String>)->bool{match generated{Ok(value)=>{*answer=Some(value);*sources=proposed;true},Err(_)=>false}}
fn merge_agentic(groups:&[Vec<Value>],candidates:Vec<Value>)->Vec<Value>{
 let mut out=Vec::new();let mut unique=std::collections::HashSet::new();
 let mut add=|r:&Value|{let fresh=r["chunks"].as_array().is_some_and(|chunks|chunks.iter().any(|c|unique.insert((r["id"].to_string(),c["field"].to_string(),c["start"].to_string(),c["end"].to_string()))));if fresh{out.push(r.clone())}};
 for rank in 0..4 {for group in groups {if let Some(r)=group.get(rank){add(r)}}}
 for r in &candidates {add(r)} out
}
#[cfg(test)] mod agentic_tests;
#[derive(Clone)]
enum RagState { Disabled, Loading, Ready(std::sync::Arc<rag_model::RagModel>), Failed(String) }
#[derive(Clone)]
enum ModelState { Disabled, Loading, Ready(semantic::SemanticService), Failed(String) }
fn read_preview_text_size(dir:&std::path::Path)->u64 {std::fs::read_to_string(dir.join("preview-text-size")).ok().and_then(|v|v.parse::<u64>().ok()).filter(|v|(10..=32).contains(v)).unwrap_or(16)}
fn write_preview_text_size(dir:&std::path::Path,size:u64)->std::io::Result<()> {
 std::fs::create_dir_all(dir)?;let tmp=dir.join(format!(".preview-text-size-{}",uuid::Uuid::new_v4()));
 let result=(||{use std::io::Write;let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;write!(file,"{size}")?;file.sync_all()?;std::fs::rename(&tmp,dir.join("preview-text-size"))})();
 if result.is_err(){let _=std::fs::remove_file(tmp);}result
}
fn rag_status(rag:&std::sync::Mutex<RagState>,choice:&ModelChoice)->Result<Value,String>{
 let state=rag.lock().map_err(|_|"Модель недоступна")?;
 let name=choice.selected.lock().map_err(|_|"Модель недоступна")?.clone();
 let mut result=match &*state{RagState::Ready(_)=>json!({"available":true,"message":""}),RagState::Loading=>json!({"available":false,"message":"Загрузка модели ответа"}),RagState::Failed(e) if e.starts_with("Не удалось запустить модель с ускорением.")=>json!({"available":false,"message":"Не удалось запустить модель с ускорением. Выключите ускорение в настройках и попробуйте снова."}),RagState::Failed(_)=>json!({"available":false,"message":"Не удалось загрузить модель ответа"}),RagState::Disabled=>json!({"available":false,"message":"Модель ответа не загружена"})};
 result["model"]=json!(name);result["warning"]=json!(choice.warning.lock().ok().and_then(|v|v.clone()));
 for model in ["e2b","e4b","nemotron"] { result[format!("installed_{model}")]=json!(choice.dir.join(answer_model_filename(model).unwrap()).is_file()); }
 Ok(result)
}
fn answer_model_filename(name:&str)->Option<&'static str>{match name{"e2b"=>Some("gemma-4-e2b-it-q4.gguf"),"e4b"=>Some("gemma-4-e4b-it-q4.gguf"),"nemotron"=>Some("nemotron-3.5-bolt-e4b-q4.gguf"),_=>None}}
fn chat_limit(choice:&ModelChoice)->usize{std::fs::read(choice.dir.join("settings.json")).ok().and_then(|raw|serde_json::from_slice::<Value>(&raw).ok()).and_then(|v|v["chat_context_limit"].as_u64()).filter(|v|(2048..=31744).contains(v)).unwrap_or(8192) as usize}
fn app_settings(choice:&ModelChoice,device:&device::DeviceSettings)->Value {
 let selected=device.selected_pair();let model=choice.selected.lock().map(|s|s.clone()).unwrap_or_else(|_|"e2b".into());
 // Downloads must not silently change the running model before settings are applied.
 let default_variant=choice.default_embedding_variant.get_or_init(||if choice.dir.join("embeddinggemma-2.gguf").is_file() && !choice.dir.join("embeddinggemma-2-q8.gguf").is_file(){"bf16"}else{"q8"});
 let mut v=json!({"agentic":false,"model":model,"embedding_variant":*default_variant,"embedding":selected.0,"llm":selected.1,"lexical_enabled":true,"semantic_enabled":true,"rag_enabled":false,"image_enabled":false,"ngram_enabled":false,"idle_enabled":true,"idle_minutes":15,"chat_context_limit":8192,"chat_enabled":true});
 if let Ok(raw)=std::fs::read(choice.dir.join("settings.json")){if let Ok(saved)=serde_json::from_slice::<Value>(&raw){for key in ["agentic","lexical_enabled","semantic_enabled","rag_enabled","image_enabled","idle_enabled","ngram_enabled","chat_enabled"] {if saved[key].is_boolean(){v[key]=saved[key].clone();}} if saved["idle_minutes"].as_u64().is_some_and(|n|(1..=1440).contains(&n)){v["idle_minutes"]=saved["idle_minutes"].clone();}if saved["chat_context_limit"].as_u64().is_some_and(|n|(2048..=31744).contains(&n)){v["chat_context_limit"]=saved["chat_context_limit"].clone();}if matches!(saved["embedding_variant"].as_str(),Some("bf16"|"q8")){v["embedding_variant"]=saved["embedding_variant"].clone();}if matches!(saved["model"].as_str(),Some("e2b"|"e4b"|"nemotron")){v["model"]=saved["model"].clone();}if matches!(saved["embedding"].as_str(),Some("cpu"|"metal")){v["embedding"]=saved["embedding"].clone();}if matches!(saved["llm"].as_str(),Some("cpu"|"metal")){v["llm"]=saved["llm"].clone();}}}v["lexical_enabled"]=json!(true);if v["semantic_enabled"]==false {v["rag_enabled"]=json!(false);}if !cfg!(target_os="macos"){v["embedding"]=json!("cpu");v["llm"]=json!("cpu");}if v["llm"]!="metal" {v["ngram_enabled"]=json!(false);}v
}
fn save_app_settings(choice:&ModelChoice,device:&device::DeviceSettings,b:&Value)->Result<(),String>{
 if !b["chat_context_limit"].is_null()&&!b["chat_context_limit"].as_u64().is_some_and(|n|(2048..=31744).contains(&n)){return Err("Лимит контекста должен быть от 2048 до 31744".into())}
 if !matches!(b["embedding_variant"].as_str(),Some("bf16"|"q8")){return Err("Неизвестная модель поиска".into())}
 for key in ["agentic","lexical_enabled","semantic_enabled","rag_enabled","idle_enabled"] {if !b[key].is_boolean(){return Err("Неизвестный режим поиска".into())}} if !b["idle_minutes"].as_u64().is_some_and(|n|(1..=1440).contains(&n)){return Err("Время ожидания должно быть от 1 до 1440 минут".into())}let model=b["model"].as_str().filter(|s|answer_model_filename(s).is_some()).ok_or("Неизвестная модель")?;let embedding=b["embedding"].as_str().ok_or("Неизвестное устройство")?;let llm=b["llm"].as_str().ok_or("Неизвестное устройство")?;
 if embedding=="ane" {
    if !atlas_llama_probe::ane_available(&choice.exe){return Err("ANE недоступен в этой сборке".into())}
    if b["image_enabled"]!=false || b["embedding_variant"]!="bf16"{return Err("ANE поддерживает только текст с моделью BF16".into())}
    let path=choice.dir.join("embeddinggemma-2.gguf");
    if !path.is_file(){return Err("Загрузите модель BF16 перед включением ANE".into())}
    if device.selected_pair().0!="ane" {atlas_llama_probe::Encoder::model_identities(&path.to_string_lossy(),"ane")?;}
 }
 if !b["ngram_enabled"].is_null() && !b["ngram_enabled"].is_boolean(){return Err("Неизвестный режим ускорения".into())} if !b["image_enabled"].is_boolean(){return Err("Неизвестный режим поиска изображений".into())} if b["image_enabled"]==true && !choice.dir.join("embeddinggemma-2-mmproj-q8.gguf").is_file(){return Err("Загрузите модель для поиска изображений".into())}
 if !b["chat_enabled"].is_null()&&!b["chat_enabled"].is_boolean(){return Err("Неизвестный режим чата".into())}
 let old=app_settings(choice,device);let mut normalized=b.clone();if normalized["chat_enabled"].is_null(){normalized["chat_enabled"]=old["chat_enabled"].clone();}if normalized["chat_context_limit"].is_null(){normalized["chat_context_limit"]=old["chat_context_limit"].clone();}normalized["lexical_enabled"]=json!(true);if normalized["semantic_enabled"]==false {normalized["rag_enabled"]=json!(false);}normalized["ngram_enabled"]=json!(b["ngram_enabled"].as_bool().unwrap_or(old["ngram_enabled"]==true)&&llm=="metal"&&cfg!(target_os="macos"));let b=&normalized;
 let selected_search=choice.dir.join(if b["embedding_variant"]=="q8" {"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});let any_search=choice.dir.join("embeddinggemma-2.gguf").is_file()||choice.dir.join("embeddinggemma-2-q8.gguf").is_file();if old["embedding_variant"]!=b["embedding_variant"]&&any_search&&!selected_search.is_file(){return Err("Загрузите выбранную модель поиска".into())}if old["model"]!=model && !choice.dir.join(answer_model_filename(model).ok_or("Неизвестная модель")?).is_file(){return Err("Выбранная модель ответа не загружена".into())}
 if old["embedding"]!=embedding || old["llm"]!=llm {device.validate(embedding,llm)?;}
 std::fs::create_dir_all(&choice.dir).map_err(|e|e.to_string())?;let tmp=choice.dir.join(format!(".settings-{}",uuid::Uuid::new_v4()));let result=(|| -> Result<(),String>{let f=std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e|e.to_string())?;serde_json::to_writer(&f,b).map_err(|e|e.to_string())?;f.sync_all().map_err(|e|e.to_string())?;std::fs::rename(&tmp,choice.dir.join("settings.json")).map_err(|e|e.to_string())?;Ok(())})();if result.is_err(){let _=std::fs::remove_file(tmp);}result
}

fn reserve_request(active:&std::sync::atomic::AtomicUsize, control:bool)->bool {
 let limit=if control {32} else {28};
 active.fetch_update(std::sync::atomic::Ordering::SeqCst,std::sync::atomic::Ordering::SeqCst,|n|if n<limit {Some(n+1)}else{None}).is_ok()
}
fn model_request(method:&str,url:&str)->bool {
 let path=url.split('?').next().unwrap_or("");let p:Vec<_>=path.trim_matches('/').split('/').collect();
 method=="POST" && ((p.len()>=4 && p[0..2]==["api","w"] && (p[3]=="search" || p[3]=="semantic" || (p[3]=="rag" && p.get(4)==Some(&"search")) || (p[3]=="chat" && p.get(4)==Some(&"send")))) || (p.len()>=2 && p[0]=="api" && (p[1]=="search" || p[1]=="semantic" || (p[1]=="rag" && p.get(2)==Some(&"search")) || (p[1]=="chat" && p.get(2)==Some(&"send")))))
}
fn control_request(method:&str,url:&str)->bool {
 let path=url.split('?').next().unwrap_or(""); let p:Vec<_>=path.trim_matches('/').split('/').collect();
 p.len()==6 && p[0..2]==["api","w"] && p[3]=="rag" && ((p[4]=="events"&&method=="GET") || (p[4]=="cancel"&&method=="POST"))
}
#[cfg(test)] mod admission_tests {
 use super::*;
 #[test] fn reserves_capacity_for_control_requests(){let a=std::sync::atomic::AtomicUsize::new(0);for _ in 0..28 {assert!(reserve_request(&a,false));}assert!(!reserve_request(&a,false));for _ in 0..4 {assert!(reserve_request(&a,true));}assert!(!reserve_request(&a,true));}
 #[test] fn model_routes_are_bounded(){assert!(model_request("POST","/api/w/default/rag/search"));assert!(model_request("POST","/api/w/default/chat/send"));assert!(!model_request("GET","/api/w/default/notes/id"));}
 #[test] fn only_stream_controls_are_reserved(){assert!(control_request("GET","/api/w/default/rag/events/123?after=2"));assert!(control_request("POST","/api/w/default/rag/cancel/123"));assert!(!control_request("GET","/api/w/default/rag/cancel/123"));assert!(!control_request("POST","/api/w/default/rag/search"));}
}
struct RequestSlot(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl Drop for RequestSlot {fn drop(&mut self){self.0.fetch_sub(1,std::sync::atomic::Ordering::SeqCst);}}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
 #[cfg(feature="test-hook")] if std::env::args().nth(1).as_deref()==Some("--workspace-session-lock-probe"){let path=std::env::args().nth(2).ok_or("missing path")?;let locked=atlas_native_storage_contract::workspace_session_lock(std::path::Path::new(&path)).is_ok();println!("{}",json!({"locked":locked}));return Ok(())}

 if std::env::args().nth(1).as_deref()==Some("--direct-export"){return direct_export::child(&std::env::args().skip(2).collect::<Vec<_>>()).map_err(|e|std::io::Error::other(e.to_string()).into())}
 if std::env::args().nth(1).as_deref()==Some("--portable-worker"){return portable_worker::child().map_err(|e|std::io::Error::other(e.to_string()).into())}
 let args: Vec<String> = env::args().skip(1).collect();
 let root = args.iter().position(|v| v == "--root").and_then(|i| args.get(i+1)).or_else(|| args.first()).ok_or("temporary registry directory required")?;
 let port: u16 = args.iter().position(|v| v == "--port").and_then(|i| args.get(i+1)).map(|s| s.parse()).transpose()?.unwrap_or(8765);
 let dir=std::path::PathBuf::from(root);if dir.is_symlink(){return Err("workspace registry cannot be a symbolic link".into())}std::fs::create_dir_all(&dir)?;let dir=dir.canonicalize()?;let default=args.iter().position(|v|v=="--default-workspace").and_then(|i|args.get(i+1)).map(std::path::PathBuf::from).unwrap_or_else(||dir.join(".default"));if default.is_symlink(){return Err("workspace cannot be a symbolic link".into())}let default=default.parent().ok_or("invalid workspace path")?.canonicalize()?.join(default.file_name().ok_or("invalid workspace name")?);if let Err(error)=legacy::check_startup(&dir,&default){println!("ATLAS_LEGACY_WORKSPACE");return Err(error.into())}let new_default=!default.exists() || (default.is_dir() && std::fs::read_dir(&default)?.next().is_none());if !new_default && !valid_workspace(&default){return Err("invalid existing workspace".into())}// Migrate the original Atlas demo workspace only; do not claim arbitrary folders.
 if !new_default && !dir.join(".default-deleted").exists() && dir.file_name().is_some_and(|n|n==".demo-workspace-workspaces") && default.file_name().is_some_and(|n|n=="demo-workspace") && dir.parent()==default.parent() && valid_workspace(&default) && !default.join(".atlas-workspace.json").is_symlink() && default.join(".atlas-workspace.json").is_file() && std::fs::read_to_string(default.join(".atlas-workspace.json")).ok().and_then(|raw|serde_json::from_str::<Value>(&raw).ok()).is_some_and(|v|v["name"].as_str().is_some_and(|n|!n.trim().is_empty())) {
  use std::io::Write; use std::os::unix::fs::OpenOptionsExt;
  let path=default.join(".atlas-owned");
  match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(path) {Ok(mut f)=>{f.write_all(b"atlas-workspace-v1")?;f.sync_all()?;},Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},Err(e)=>return Err(e.into())}
 }
 if dir.join(".default-deleted").exists() && default.is_dir() && !default.is_symlink() {let owner=default.join(".atlas-owned");if owner.is_file() && !owner.is_symlink() && std::fs::read_to_string(owner).ok().as_deref()==Some("atlas-workspace-v1") {std::fs::remove_file(dir.join(".default-deleted"))?;}}if new_default && !dir.join(".default-deleted").exists(){atlas_native_storage_contract::create_workspace(&default).map_err(|e|e.to_string())?;std::fs::write(default.join(".atlas-owned"),"atlas-workspace-v1")?;}
 let token=io::stdin().lock().lines().next().ok_or("missing token")??;if token.is_empty(){return Err("empty token".into())}
 let semantic=std::sync::Arc::new(std::sync::Mutex::new(ModelState::Disabled));
 let rag=std::sync::Arc::new(std::sync::Mutex::new(RagState::Disabled));
 let initial=args.iter().position(|v|v=="--rag-model-path").and_then(|i|args.get(i+1)).map(std::path::PathBuf::from).or_else(||args.iter().position(|v|v=="--model-path").and_then(|i|args.get(i+1)).map(std::path::PathBuf::from)).unwrap_or_default();let model_dir=args.iter().position(|v|v=="--rag-model-dir").and_then(|i|args.get(i+1)).map(std::path::PathBuf::from).unwrap_or_else(||initial.parent().unwrap_or(std::path::Path::new(".")).to_path_buf());let exe=args.iter().position(|v|v=="--llama-server").and_then(|i|args.get(i+1)).cloned().unwrap_or_default();let selected=std::fs::read_to_string(model_dir.join("settings.json")).ok().and_then(|s|serde_json::from_str::<Value>(&s).ok()).and_then(|v|v["model"].as_str().map(str::to_owned)).or_else(||std::fs::read_to_string(model_dir.join("rag-choice")).ok()).filter(|v|answer_model_filename(v).is_some()).unwrap_or_else(||"e2b".to_owned());let startup=model_dir.join(answer_model_filename(&selected).unwrap_or("gemma-4-e2b-it-q4.gguf"));let choice=std::sync::Arc::new(ModelChoice{exe,dir:model_dir,selected:std::sync::Mutex::new(selected),warning:std::sync::Mutex::new(None),default_embedding_variant:std::sync::OnceLock::new()});
 let device=std::sync::Arc::new(device::DeviceSettings::new(choice.dir.clone(),choice.exe.clone()));
 let startup_device=device.selected_pair();
 let search_config=app_settings(&choice,&device);let use_embedding=search_config["semantic_enabled"]==true||search_config["rag_enabled"]==true;let use_rag=search_config["rag_enabled"]==true;
 folders::start(dir.clone(),semantic.clone());
 let serial=std::sync::Arc::new(std::sync::Mutex::new(()));
 let selected_embedding=choice.dir.join(if search_config["embedding_variant"]=="q8" {"embeddinggemma-2-q8.gguf"}else{"embeddinggemma-2.gguf"});let embedding_path=if use_embedding && selected_embedding.is_file() {Some(selected_embedding.to_string_lossy().into_owned())}else if use_embedding && search_config["embedding_variant"]=="bf16" {args.iter().position(|v|v=="--model-path").and_then(|i|args.get(i+1)).cloned()}else{None};
 let executable=args.iter().position(|v|v=="--llama-server").and_then(|i|args.get(i+1)).cloned();
 if executable.is_none() || (embedding_path.is_none() && !(use_rag && startup.is_file())) {device.set_embedding(None,"Модель поиска не загружена");device.set_llm(None,"Модель ответа не загружена");device.mark_ready();}
 if embedding_path.is_some() && executable.is_none(){return Err("model and llama-server paths are both required".into())}
 if let Some(exe)=executable {if embedding_path.is_some() || (use_rag && startup.is_file()){
  if embedding_path.is_some(){*semantic.lock().map_err(|_|"model state unavailable")?=ModelState::Loading;}
  if (use_rag && startup.is_file()){*rag.lock().map_err(|_|"generator state unavailable")?=RagState::Loading;}
  let state=semantic.clone();let rag_state=rag.clone();let device=device.clone();let startup_serial=serial.clone();let startup_default=default.clone();let startup_registry=dir.clone();let startup_choice=choice.clone();
  std::thread::spawn(move || {
   let (requested_embedding,requested_llm)=startup_device;
   let mut embedding_device=requested_embedding.clone();let mut llm_device=requested_llm.clone();
   // ANE is warmed immediately. Use its already verified identity instead of
   // reading the entire BF16 file twice. Other devices remain lazy.
   let mut embedding=embedding_path.as_ref().map(|p| {
       if embedding_device=="ane" {
           semantic::SemanticService::start_device(&exe,p,&embedding_device)
               // A temporary worker launch failure must not disable later retries
               // or device changes. The lazy path still validates the weights.
               .or_else(|_|semantic::SemanticService::start_lazy(&exe,p,&embedding_device))
       } else {
           semantic::SemanticService::start_lazy(&exe,p,&embedding_device)
       }
   });
   let mut embedding_message=String::new();
   if embedding_device=="metal" && embedding.as_ref().is_some_and(|r|r.is_err()) {embedding_device="cpu".into();embedding_message="GPU Apple недоступен для поиска, используется CPU".into();embedding=embedding_path.as_ref().map(|p|semantic::SemanticService::start_lazy(&exe,p,&embedding_device));}
   let mut generator:Option<Result<rag_model::RagModel,String>>=if use_rag && startup.is_file(){Some(Ok(rag_model::RagModel::lazy_with_ngram(exe.clone(),startup.to_string_lossy().into_owned(),llm_device.clone(),search_config["ngram_enabled"]==true)))}else{None};
   let mut llm_message=String::new();
   if llm_device=="metal" && generator.as_ref().is_some_and(|r|r.is_err()) {llm_device="cpu".into();llm_message="GPU Apple недоступен для модели ответа, используется CPU".into();generator=Some(Ok(rag_model::RagModel::lazy_with_ngram(exe.clone(),startup.to_string_lossy().into_owned(),llm_device.clone(),false)));}
   device.set_embedding(None,if embedding.is_none(){"Модель поиска не загружена"}else if embedding.as_ref().is_some_and(|r|r.is_err()){"Не удалось загрузить модель поиска"}else{&embedding_message});
   device.set_llm(None,if generator.is_none(){"Модель ответа не загружена"}else if generator.as_ref().is_some_and(|r|r.is_err()){"Не удалось загрузить модель ответа"}else{&llm_message});
   if let Some(result)=embedding {if let Ok(_guard)=startup_serial.lock(){if let Ok(mut slot)=state.lock(){let current=app_settings(&startup_choice,&device);*slot=if current["embedding_variant"]!=search_config["embedding_variant"] || current["embedding"]!=search_config["embedding"] || current["semantic_enabled"]!=true {ModelState::Disabled}else{match result {Ok(service)=>{let _=(&startup_registry,&startup_default);match service.set_images(current["image_enabled"]==true){Ok(())=>{if current["embedding"]=="ane"{service.prepare_ane()}ModelState::Ready(service)},Err(e)=>ModelState::Failed(e)}},Err(e)=>ModelState::Failed(e)}}}}}
   #[cfg(feature="test-hook")] if generator.is_some(){ngram_startup_barrier();}
   if let Some(result)=generator {if let Ok(_guard)=startup_serial.lock(){if let Ok(mut slot)=rag_state.lock(){if matches!(*slot,RagState::Loading|RagState::Disabled){let current=app_settings(&startup_choice,&device);let path=current["model"].as_str().and_then(answer_model_filename).map(|name|startup_choice.dir.join(name));*slot=if current["rag_enabled"]!=true || path.as_ref().is_none_or(|p|!p.is_file()){RagState::Disabled}else{match result {Ok(g)=>{let path=path.as_ref().unwrap().to_string_lossy();match g.reconfigure_with_ngram(&path,current["llm"].as_str().unwrap_or("cpu"),true,current["ngram_enabled"]==true){Ok(())=>RagState::Ready(std::sync::Arc::new(g)),Err(e)=>RagState::Failed(e)}},Err(e)=>RagState::Failed(e)}};}}}}
   device.mark_ready();
  });
 }}

 let timer_semantic=semantic.clone();let timer_rag=rag.clone();let timer_choice=choice.clone();let timer_device=device.clone();
 std::thread::spawn(move || loop {
  std::thread::sleep(std::time::Duration::from_secs(5));
  let config=app_settings(&timer_choice,&timer_device);
  if config["idle_enabled"]!=true {continue}
  let age=std::time::Duration::from_secs(config["idle_minutes"].as_u64().unwrap_or(15)*60);
  if let Ok(state)=timer_semantic.lock(){if let ModelState::Ready(model)=&*state{model.unload_if_idle(age);}}
  if let Ok(state)=timer_rag.lock(){if let RagState::Ready(model)=&*state{model.unload_if_idle(age);}}
 });

 if args.iter().any(|v|v=="--enable-agent-socket") {
  match agent_socket::AgentSocket::start() {Ok(socket)=>{AGENT_SOCKET_AVAILABLE.store(true,std::sync::atomic::Ordering::Release);let socket_dir=dir.clone();let socket_default=default.clone();let socket_model=semantic.clone();let socket_rag=rag.clone();let socket_choice=choice.clone();let socket_device=device.clone();std::thread::spawn(move||{agent_socket::serve(socket,move|req|{agent_request(req,&socket_dir,&socket_default,&socket_model,&socket_choice,&socket_device,&socket_rag);flush_agent_activity(&socket_dir,&socket_default);#[cfg(feature="test-hook")] if let Some(dir)=std::env::var_os("ATLAS_TEST_ACTIVITY_FLUSH_BARRIER"){let dir=std::path::Path::new(&dir);if dir.join("enabled").exists(){let _=std::fs::write(dir.join("done"),b"done");}}});AGENT_SOCKET_AVAILABLE.store(false,std::sync::atomic::Ordering::Release);});},Err(e)=>eprintln!("Atlas: доступ агентов недоступен: {e}")}
 }
 let server=Server::http(format!("127.0.0.1:{port}"))?;println!("{}",server.server_addr().to_ip().ok_or("invalid address")?.port()); let active=std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));let model_active=std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));for req in server.incoming_requests(){let is_model=model_request(req.method().as_str(),req.url());let model_slot=if is_model {if model_active.fetch_update(std::sync::atomic::Ordering::SeqCst,std::sync::atomic::Ordering::SeqCst,|n|if n<18{Some(n+1)}else{None}).is_err(){answer(req,503,json!({"error":"Model queue busy"}));continue}Some(RequestSlot(model_active.clone()))}else{None};if !reserve_request(&active,control_request(req.method().as_str(),req.url())){answer(req,503,json!({"error":"Server busy"}));continue}let slot=RequestSlot(active.clone());let dir=dir.clone();let default=default.clone();let token=token.clone();let serial=serial.clone();let semantic=semantic.clone();let rag=rag.clone();let choice=choice.clone();let device=device.clone();std::thread::spawn(move || {let _slot=slot;let _model_slot=model_slot;handle(req,&dir,&default,&token,&serial,&semantic,&rag,&choice,&device)});} Ok(())
}
#[cfg(test)] mod tests {use super::*;fn h(k:&str,v:&str)->Header{Header::from_bytes(k,v).unwrap()} #[test]fn authorization(){assert!(valid(&[h("Host","127.0.0.1:18765"),h("Origin","http://localhost:5173"),h("X-Atlas-Token","secret")],"secret"));assert!(!valid(&[h("Host","evil.test"),h("X-Atlas-Token","secret")],"secret"));assert!(!valid(&[h("Host","localhost"),h("Host","evil.test"),h("X-Atlas-Token","secret")],"secret"));}}

#[cfg(test)] mod image_rag_filter_tests {
 use super::*;
 #[test] fn excludes_visual_matches_but_keeps_descriptions(){
  let rows=vec![json!({"id":"a","chunks":[{"field":"image","text":""}]}),json!({"id":"b","chunks":[{"field":"image","text":""},{"field":"description","text":"кот"}]}),json!({"id":"c","chunks":[{"field":"body","text":"текст"}]})];
  let filtered=exclude_image_chunks(rows);assert_eq!(filtered.len(),2);assert_eq!(filtered[0]["chunks"].as_array().unwrap().len(),1);assert_eq!(filtered[0]["chunks"][0]["field"],"description");let titles=exclude_image_chunks(vec![json!({"id":"x","title":"cat.png","chunks":[]}),json!({"id":"y","title":"cat.png","chunks":[{"field":"description","text":"кот"}]})]);assert_eq!(titles.len(),1);assert_eq!(titles[0]["id"],"y");
 }
}

#[cfg(test)] mod variant_migration_regression {
 use super::*;
 #[test] fn late_q8_download_does_not_change_active_legacy_selection() {
  let dir=std::env::temp_dir().join(format!("atlas-variant-migration-{}",uuid::Uuid::new_v4())); std::fs::create_dir(&dir).unwrap();
  std::fs::write(dir.join("settings.json"),"{}").unwrap();std::fs::write(dir.join("embeddinggemma-2.gguf"),b"old").unwrap();
  let choice=ModelChoice{exe:String::new(),dir:dir.clone(),selected:std::sync::Mutex::new("e2b".into()),warning:std::sync::Mutex::new(None),default_embedding_variant:std::sync::OnceLock::new()};
  let device=device::DeviceSettings::new(dir.clone(),String::new());
  assert_eq!(app_settings(&choice,&device)["embedding_variant"],"bf16");
  std::fs::write(dir.join("embeddinggemma-2-q8.gguf"),b"new").unwrap();
  assert_eq!(app_settings(&choice,&device)["embedding_variant"],"bf16", "download must not change selection behind running encoder");
  std::fs::remove_dir_all(dir).unwrap();
 }
}
#[cfg(test)] mod fresh_search_settings_regression {
 use super::*;
 #[test] fn chat_toggle_survives_restart_and_old_clients_do_not_reset_it() {
  let dir=std::env::temp_dir().join(format!("atlas-chat-toggle-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();
  let choice=ModelChoice{exe:String::new(),dir:dir.clone(),selected:std::sync::Mutex::new("e2b".into()),warning:std::sync::Mutex::new(None),default_embedding_variant:std::sync::OnceLock::new()};
  let device=device::DeviceSettings::new(dir.clone(),String::new());
  let mut settings=app_settings(&choice,&device);assert_eq!(settings["chat_enabled"],true);settings["chat_enabled"]=json!(false);save_app_settings(&choice,&device,&settings).unwrap();
  assert_eq!(app_settings(&choice,&device)["chat_enabled"],false);settings.as_object_mut().unwrap().remove("chat_enabled");save_app_settings(&choice,&device,&settings).unwrap();assert_eq!(app_settings(&choice,&device)["chat_enabled"],false);
  settings["chat_enabled"]=json!("invalid");assert!(save_app_settings(&choice,&device,&settings).is_err());std::fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn chat_limit_30000_survives_save_and_reload(){let dir=std::env::temp_dir().join(format!("atlas-chat-limit-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let choice=ModelChoice{exe:String::new(),dir:dir.clone(),selected:std::sync::Mutex::new("e2b".into()),warning:std::sync::Mutex::new(None),default_embedding_variant:std::sync::OnceLock::new()};let device=device::DeviceSettings::new(dir.clone(),String::new());let mut value=app_settings(&choice,&device);value["chat_context_limit"]=json!(30000);save_app_settings(&choice,&device,&value).unwrap();assert_eq!(app_settings(&choice,&device)["chat_context_limit"],30000);assert_eq!(chat_limit(&choice),30000);value["chat_context_limit"]=json!(31745);assert!(save_app_settings(&choice,&device,&value).is_err());std::fs::remove_dir_all(dir).unwrap();}
 #[test] fn agentic_is_off_for_new_install_but_preserves_explicit_user_choice() {
  let dir=std::env::temp_dir().join(format!("atlas-fresh-settings-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();
  let choice=ModelChoice{exe:String::new(),dir:dir.clone(),selected:std::sync::Mutex::new("e2b".into()),warning:std::sync::Mutex::new(None),default_embedding_variant:std::sync::OnceLock::new()};
  let device=device::DeviceSettings::new(dir.clone(),String::new());
  assert_eq!(app_settings(&choice,&device)["agentic"],false);
  std::fs::write(dir.join("settings.json"),r#"{"agentic":true}"#).unwrap();
  assert_eq!(app_settings(&choice,&device)["agentic"],true);
  std::fs::remove_dir_all(dir).unwrap();
 }
}

#[cfg(test)] mod preview_text_size_tests {
 use super::*;
 #[test] fn size_survives_reload_and_invalid_data_defaults(){
  let dir=std::env::temp_dir().join(format!("atlas-preview-text-size-{}",uuid::Uuid::new_v4()));
  assert_eq!(read_preview_text_size(&dir),16);
  write_preview_text_size(&dir,23).unwrap();
  assert_eq!(read_preview_text_size(&dir),23);
  write_preview_text_size(&dir,18).unwrap();
  assert_eq!(read_preview_text_size(&dir),18);
  std::fs::write(dir.join("preview-text-size"),"999").unwrap();
  assert_eq!(read_preview_text_size(&dir),16);
  std::fs::remove_dir_all(dir).unwrap();
 }
}
#[cfg(test)] mod nemotron_settings_tests {
 use super::*;
 #[test] fn selecting_and_reloading_nemotron_requires_local_model(){
  let dir=std::env::temp_dir().join(format!("atlas-nemotron-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();
  let choice=ModelChoice{exe:String::new(),dir:dir.clone(),selected:std::sync::Mutex::new("e2b".into()),warning:std::sync::Mutex::new(None),default_embedding_variant:std::sync::OnceLock::new()};let device=device::DeviceSettings::new(dir.clone(),String::new());
  let mut b=app_settings(&choice,&device);b["model"]=json!("nemotron");assert!(save_app_settings(&choice,&device,&b).is_err());
  std::fs::write(dir.join("nemotron-3.5-bolt-e4b-q4.gguf"),b"test").unwrap();assert!(save_app_settings(&choice,&device,&b).is_ok());assert_eq!(app_settings(&choice,&device)["model"],"nemotron");
  *choice.selected.lock().unwrap()="nemotron".into();let status=rag_status(&std::sync::Mutex::new(RagState::Disabled),&choice).unwrap();assert_eq!(status["model"],"nemotron");assert_eq!(status["installed_nemotron"],true);assert_eq!(status["installed_e2b"],false);assert_eq!(status["installed_e4b"],false);
  b["model"]=json!("bogus");assert!(save_app_settings(&choice,&device,&b).is_err());std::fs::remove_dir_all(dir).unwrap();
 }
}

#[cfg(all(test,feature="test-hook"))]
mod agent_marker_tests {
 #[test] fn rejects_link_markers_without_modifying_target(){use std::os::unix::fs::symlink;let dir=std::env::temp_dir().join(format!("atlas-marker-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let target=dir.join("other");std::fs::write(&target,b"preserve").unwrap();let marker=dir.join(".atlas-agent-index-dirty");std::fs::hard_link(&target,&marker).unwrap();assert!(super::mark_agent_dirty(&dir).is_err());assert_eq!(std::fs::read(&target).unwrap(),b"preserve");std::fs::remove_file(&marker).unwrap();symlink(&target,&marker).unwrap();assert!(super::mark_agent_dirty(&dir).is_err());assert_eq!(std::fs::read(&target).unwrap(),b"preserve");std::fs::remove_file(&marker).unwrap();super::mark_agent_dirty(&dir).unwrap();super::mark_agent_dirty(&dir).unwrap();std::fs::remove_dir_all(dir).unwrap();}
}
#[cfg(all(test,feature="test-hook"))]
mod agent_rag_identity_tests {
 #[test]
 fn stream_cookie_is_profile_scoped_and_revoked(){
  let dir=std::env::temp_dir().join(format!("atlas-rag-identity-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let dir=dir.canonicalize().unwrap();
  let a=super::agent_profiles::dispatch(&dir,"POST",None,Some(serde_json::json!({"name":"A"}))).unwrap().1;let b=super::agent_profiles::dispatch(&dir,"POST",None,Some(serde_json::json!({"name":"B"}))).unwrap().1;

  let default=dir.join("default");let one=super::agent_rag_cookie(&dir,&default,"default",a["token"].as_str().unwrap()).unwrap();let two=super::agent_rag_cookie(&dir,&default,"default",b["token"].as_str().unwrap()).unwrap();assert_ne!(one,two);
  super::agent_profiles::dispatch(&dir,"DELETE",a["id"].as_str(),None).unwrap();assert!(super::agent_rag_cookie(&dir,&default,"default",a["token"].as_str().unwrap()).is_none());std::fs::remove_dir_all(dir).unwrap();
 }
}

#[cfg(test)] mod agent_mode_tests {
 #[test] fn mode_never_silently_downgrades(){use super::*;assert_eq!(agent_search_mode(&json!({})),Ok("lexical"));assert_eq!(agent_search_mode(&json!({"mode":"lexical"})),Ok("lexical"));assert_eq!(agent_search_mode(&json!({"mode":"unknown"})),Err(400));assert_eq!(agent_search_mode(&json!({"mode":null})),Err(400));let expected=if cfg!(any(feature="test-hook",feature="agent-search")){Ok("semantic")}else{Err(501)};assert_eq!(agent_search_mode(&json!({"mode":"semantic"})),expected);let expected=if cfg!(any(feature="test-hook",feature="agent-search")){Ok("hybrid")}else{Err(501)};assert_eq!(agent_search_mode(&json!({"mode":"hybrid"})),expected);}
 #[test] fn filters_are_bounded_and_validate_types(){use super::*;assert!(agent_object_filter(&json!({"object_ids":vec!["a";4096]})).is_ok());assert!(agent_object_filter(&json!({"object_ids":vec!["a";4097]})).is_err());assert!(agent_object_filter(&json!({"object_ids":[1]})).is_err());}
}

#[cfg(all(test,feature="agent-write",not(feature="test-hook")))]
mod agent_write_di_tests {
 use super::*;
 use std::io::{Read,Write};
 use std::sync::{Mutex,OnceLock};
 #[test]
 fn isolated_local_create_edit_and_replay() {
  let root=std::env::temp_dir().join(format!("atlas-agent-di-{}",uuid::Uuid::new_v4().simple()));std::fs::create_dir(&root).unwrap();let root=root.canonicalize().unwrap();
  let default=root.join("default");call("create-workspace",&default,&[]).unwrap();

  let profile=agent_profiles::dispatch(&root,"POST",None,Some(json!({"name":"test"}))).unwrap().1;let id=profile["id"].as_str().unwrap();let token=profile["token"].as_str().unwrap().to_owned();
  agent_profiles::dispatch(&root,"PUT",Some(id),Some(json!({"name":"test","permissions":{"default":{"read":true,"add":true,"edit":true}}}))).unwrap();

  let model=Mutex::new(ModelState::Disabled);let choice=ModelChoice{exe:String::new(),dir:root.clone(),selected:Mutex::new("e2b".into()),warning:Mutex::new(None),default_embedding_variant:OnceLock::new()};let device=device::DeviceSettings::new(root.clone(),String::new());let rag=Mutex::new(RagState::Disabled);
  let request=|method:&str,path:&str,credential:&str,value:Option<Value>|->(u16,Value){let (mut client,server)=std::os::unix::net::UnixStream::pair().unwrap();let body=value.map(|v|v.to_string()).unwrap_or_default();write!(client,"{method} {path} HTTP/1.1\r\nHost: localhost\r\nX-Atlas-Agent-Token: {credential}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();let req=agent_socket::parse_test(server).unwrap();agent_request(req,&root,&default,&model,&choice,&device,&rag);let mut response=String::new();client.read_to_string(&mut response).unwrap();let (head,body)=response.split_once("\r\n\r\n").unwrap();(head.split_whitespace().nth(1).unwrap().parse().unwrap(),serde_json::from_str(body).unwrap())};
  for wid in ["default"] {
   let path=format!("/api/agent/{wid}/notes");let input=json!({"title":"Title","text":"body","request_id":"same"});
   assert_eq!(request("POST",&path,"invalid",Some(input.clone())).0,403);
   let (code,first)=request("POST",&path,&token,Some(input.clone()));assert_eq!(code,201,"{first}");let (code,replay)=request("POST",&path,&token,Some(input));assert_eq!(code,201,"{replay}");assert_eq!(replay["id"],first["id"]);assert_eq!(replay["replayed"],true);
   let note=first["id"].as_str().unwrap();let get=format!("{path}/{note}");assert_eq!(request("GET",&get,&token,None).1["text"],"body");
   let edit=format!("{get}/edit");let(code,lease)=request("POST",&edit,&token,Some(json!({"action":"acquire"})));assert_eq!(code,200,"{lease}");let(code,busy)=request("POST",&edit,&token,Some(json!({"action":"acquire"})));assert_eq!(code,409,"{busy}");let secret=lease["lease"].as_str().unwrap();let(code,commit)=request("POST",&edit,&token,Some(json!({"action":"commit","lease":secret,"title":"Changed","text":"updated"})));assert_eq!(code,200,"{commit}");assert_eq!(request("GET",&get,&token,None).1["text"],"updated");assert_eq!(request("POST",&edit,&token,Some(json!({"action":"release","lease":secret}))).0,200);
  }
  agent_profiles::dispatch(&root,"DELETE",Some(id),None).unwrap();assert_eq!(request("GET","/api/agent/default/notes/anything",&token,None).0,403);
  std::fs::remove_dir_all(root).unwrap();

 }
}

#[cfg(test)]
#[test] fn agent_board_signal_is_workspace_scoped_and_persistent_on_read(){
 let id=format!("signal-test-{}",uuid::Uuid::new_v4());let other=format!("signal-other-{}",uuid::Uuid::new_v4());
 signal_agent_board(&id);signal_agent_board(&id);
 let map=agent_board_signals().lock().unwrap();assert_eq!(map.get(&id),Some(&2));assert_eq!(map.get(&other),None);drop(map);
 assert_eq!(agent_board_signals().lock().unwrap().get(&id),Some(&2));
}

pub(crate) fn parse_range(value:&str,size:u64)->Option<(u64,u64)>{if size==0{return None}let v=value.strip_prefix("bytes=")?;if v.contains(','){return None}let (a,b)=v.split_once('-')?;if a.is_empty(){let n=b.parse::<u64>().ok()?;if n==0{return None}return Some((size.saturating_sub(n),size))}let start=a.parse::<u64>().ok()?;if start>=size{return None}let end=if b.is_empty(){size}else{b.parse::<u64>().ok()?.checked_add(1)?.min(size)};if end<=start{return None}Some((start,end))}
pub(crate) fn open_file_at_root(root:&std::path::Path,path:&std::path::Path)->Result<std::fs::File,Box<dyn std::error::Error>>{use std::{fs,io,ffi::CString,os::{fd::{AsRawFd,FromRawFd},unix::ffi::OsStrExt}};let root=if root.is_absolute(){root.to_path_buf()}else{std::env::current_dir()?.join(root)};let mut current=fs::File::open("/")?;let mut parts=Vec::new();for part in root.components(){match part{std::path::Component::RootDir=>{},std::path::Component::Normal(name)=>parts.push(name.to_owned()),_=>return Err("invalid root".into())}}for part in path.components(){if let std::path::Component::Normal(name)=part{parts.push(name.to_owned())}else{return Err("invalid path".into())}}if parts.is_empty(){return Err("invalid path".into())}for(index,part)in parts.iter().enumerate(){let name=CString::new(part.as_bytes())?;let directory=index+1<parts.len();let fd=unsafe{libc::openat(current.as_raw_fd(),name.as_ptr(),libc::O_RDONLY|libc::O_NOFOLLOW|libc::O_NONBLOCK|libc::O_CLOEXEC|if directory{libc::O_DIRECTORY}else{0})};if fd<0{return Err(io::Error::last_os_error().into())}current=unsafe{fs::File::from_raw_fd(fd)}}if !current.metadata()?.is_file(){return Err("invalid file".into())}Ok(current)}
