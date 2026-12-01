//! Atomic streamed publication into the encrypted, migrated workspace format.
use super::Vault;
use rusqlite::{params,OptionalExtension};
use sha2::{Digest,Sha256};
use std::io::{Read,Write};

const NOTE_LIMIT:u64=100*1024*1024;
const LEGACY_LIMIT:u64=1_000_000;

impl Vault {
 #[cfg(any(feature="test-hook",feature="agent-write"))]
 pub fn agent_create_note_stream<G>(&mut self,actor:&str,request_id:&str,title:&str,expected_sha256:&str,size:u64,mut reader:impl Read,before_commit:impl Fn()->Result<G,String>)->Result<serde_json::Value,String>{
  if actor.is_empty()||request_id.is_empty()||request_id.len()>128||title.trim().is_empty()||title.len()>1000||size>NOTE_LIMIT||expected_sha256.len()!=64||!expected_sha256.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()){return Err("Некорректный запрос или размер заметки превышает 100 МиБ".into())}
  // Legacy FTS5 needs full-text indexing under the vault lock; do not silently
  // publish a large object that would make its search index inconsistent.
  if !self.search_content_is_plain()? {
   if size>LEGACY_LIMIT{return Err("Для больших заметок сначала обновите формат поиска защищённого пространства".into())}
   let mut bytes=Vec::new();(&mut reader).take(LEGACY_LIMIT+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
   if bytes.len() as u64!=size||format!("{:x}",Sha256::digest(&bytes))!=expected_sha256{return Err("Заметка передана не полностью или повреждена".into())}
   let text=std::str::from_utf8(&bytes).map_err(|_|"Неверный формат UTF-8")?;
   let guard=std::cell::RefCell::new(None);let result=self.agent_create_note(actor,request_id,title,text,||{guard.replace(Some(before_commit()?));Ok(())})?;let replay=guard.borrow().is_none();if replay{guard.replace(Some(before_commit()?));}return Ok(result)
  }
  let ready:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='atlas_fts_dirty') AND EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='atlas_fts_active') AND EXISTS(SELECT 1 FROM sqlite_master WHERE type='trigger' AND name='atlas_fts_index_insert')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
  if !ready||self.secondary.is_none(){return Err("Поисковый индекс защищённого пространства не готов; откройте пространство заново".into())}
  let tx=self.db.transaction().map_err(|e|e.to_string())?;
  tx.execute_batch("CREATE TABLE IF NOT EXISTS agent_create_receipts(actor TEXT NOT NULL,request_id TEXT NOT NULL,fingerprint TEXT NOT NULL,object_id TEXT NOT NULL,PRIMARY KEY(actor,request_id));CREATE TABLE IF NOT EXISTS agent_create_cancelled(actor TEXT NOT NULL,request_id TEXT NOT NULL,PRIMARY KEY(actor,request_id))").map_err(|e|e.to_string())?;
  let cancelled:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM agent_create_cancelled WHERE actor=? AND request_id=?)",params![actor,request_id],|r|r.get(0)).map_err(|e|e.to_string())?;if cancelled{return Err("request was cancelled".into())}
  let prior:Option<(String,String)>=tx.query_row("SELECT fingerprint,object_id FROM agent_create_receipts WHERE actor=? AND request_id=?",params![actor,request_id],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
  let id=format!("{:x}",Sha256::digest(serde_json::to_vec(&[actor,request_id]).map_err(|e|e.to_string())?))[..32].to_owned();
  let mut board=None;let mut coords=(0.0,0.0);
  if prior.is_none(){
   let raw:String=tx.query_row("SELECT value FROM board WHERE singleton=1",[],|r|r.get(0)).map_err(|e|e.to_string())?;
   let mut value:serde_json::Value=serde_json::from_str(&raw).map_err(|e|e.to_string())?;coords=atlas_native_storage_contract::agent_grid_position(&value).map_err(|e|e.to_string())?;
   value["objects"].as_array_mut().ok_or("invalid board")?.push(serde_json::json!({"id":id,"title":title,"kind":"note","x":coords.0,"y":coords.1}));board=Some(value);
   tx.execute("INSERT INTO objects(id,title,kind) VALUES (?,?,'note')",params![id,title]).map_err(|e|e.to_string())?;
   tx.execute("INSERT INTO search_index(id,title,body,description) VALUES (?1,?2,CAST(zeroblob(?3) AS TEXT),'')",params![id,title,size as i64]).map_err(|e|e.to_string())?;
  }
  let rowid=if prior.is_none(){Some(tx.query_row("SELECT rowid FROM search_index WHERE id=?",[&id],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())?)}else{None};
  let mut blob=match rowid {Some(row) if size>0=>Some(tx.blob_open("main","search_index","body",row,false).map_err(|e|e.to_string())?),_=>None};
  let mut raw_hash=Sha256::new();let mut fingerprint=Sha256::new();fingerprint.update(b"[");fingerprint.update(serde_json::to_vec(title).map_err(|e|e.to_string())?);fingerprint.update(b",\"");
  let mut pending=Vec::new();let mut block=vec![0u8;65536];let mut total=0u64;let mut number=0i64;
  loop {let n=reader.read(&mut block).map_err(|e|e.to_string())?;if n==0{break}total=total.checked_add(n as u64).ok_or("Размер заметки превышен")?;if total>size{return Err("Размер заметки превышен".into())}raw_hash.update(&block[..n]);
   if prior.is_none(){tx.execute("INSERT INTO blocks(id,n,offset,data) VALUES (?1,?2,?3,?4)",params![id,number,(total-n as u64) as i64,&block[..n]]).map_err(|e|e.to_string())?;if let Some(out)=blob.as_mut(){out.write_all(&block[..n]).map_err(|e|e.to_string())?;}number+=1;}
   pending.extend_from_slice(&block[..n]);let valid=match std::str::from_utf8(&pending){Ok(_)=>pending.len(),Err(e) if e.error_len().is_none()=>e.valid_up_to(),Err(_)=>return Err("Неверный формат UTF-8".into())};let text=std::str::from_utf8(&pending[..valid]).map_err(|_|"Неверный формат UTF-8")?;let escaped=serde_json::to_string(text).map_err(|e|e.to_string())?;fingerprint.update(&escaped.as_bytes()[1..escaped.len()-1]);pending.drain(..valid);
  }
  drop(blob);if total!=size||!pending.is_empty()||format!("{:x}",raw_hash.finalize())!=expected_sha256{return Err("Заметка передана не полностью, повреждена или содержит неверный UTF-8".into())}fingerprint.update(b"\"]");let fp=format!("{:x}",fingerprint.finalize());
  if let Some((old,existing))=prior{if old!=fp{return Err("request id reused with different content".into())}let _guard=before_commit()?;return Ok(serde_json::json!({"id":existing,"replayed":true}))}
  tx.execute("UPDATE board SET value=? WHERE singleton=1",[board.ok_or("invalid board")?.to_string()]).map_err(|e|e.to_string())?;tx.execute("INSERT INTO agent_create_receipts VALUES(?,?,?,?)",params![actor,request_id,fp,id]).map_err(|e|e.to_string())?;let _guard=before_commit()?;tx.commit().map_err(|e|e.to_string())?;Ok(serde_json::json!({"id":id,"x":coords.0,"y":coords.1,"replayed":false}))
 }
}

#[cfg(test)] mod tests {
 use super::*;
 fn digest(text:&[u8])->String{format!("{:x}",Sha256::digest(text))}
 #[test] fn authorization_guard_survives_commit_in_both_formats(){
  use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
  struct Guard { path:std::path::PathBuf, observed:Arc<AtomicBool> }
  impl Drop for Guard { fn drop(&mut self) { let db=Vault::connect_existing(&self.path,"test-password").unwrap();let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM objects)",[],|r|r.get(0)).unwrap();self.observed.store(exists,Ordering::SeqCst); } }
  for migrated in [false,true] {
   let dir=std::env::temp_dir().join(format!("atlas-protected-guard-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let path=dir.join("vault");let mut vault=Vault::create(&path,"test-password").unwrap();
   if migrated { vault.db.execute_batch("DROP TABLE search_index; DROP TABLE search_chunks; CREATE TABLE search_index(id TEXT PRIMARY KEY,title TEXT NOT NULL,body TEXT NOT NULL,description TEXT NOT NULL); CREATE TABLE atlas_fts_dirty(id TEXT PRIMARY KEY); CREATE TABLE atlas_fts_active(singleton INTEGER PRIMARY KEY); CREATE TRIGGER atlas_fts_index_insert AFTER INSERT ON search_index BEGIN INSERT OR REPLACE INTO atlas_fts_dirty VALUES(new.id); END;").unwrap();vault.secondary=Some(rusqlite::Connection::open_in_memory().unwrap()); }
   let observed=Arc::new(AtomicBool::new(false));let data=b"sample";vault.agent_create_note_stream("agent","req","Title",&digest(data),data.len() as u64,&data[..],||Ok(Guard{path:path.clone(),observed:observed.clone()})).unwrap();assert!(observed.load(Ordering::SeqCst),"guard dropped before commit, migrated={migrated}");drop(vault);std::fs::remove_dir_all(dir).unwrap();
  }
 }
 #[test] fn legacy_fts_accepts_248kb_and_rejects_unsafe_large_note(){
  let dir=std::env::temp_dir().join(format!("atlas-protected-legacy-note-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let mut vault=Vault::create(&dir.join("vault"),"test-password").unwrap();
  let text="Тестовый текст. ".repeat(8000);assert!(text.len()>200_000);let sha=digest(text.as_bytes());let created=vault.agent_create_note_stream("agent","r","Title",&sha,text.len() as u64,text.as_bytes(),||Ok(())).unwrap();assert_eq!(vault.get_note(created["id"].as_str().unwrap()).unwrap(),text);
  assert!(vault.agent_create_note_stream("agent","r","Title",&sha,text.len() as u64,text.as_bytes(),||Err::<(),_>("revoked".into())).is_err());
  let oversized=b"x";let error=vault.agent_create_note_stream("agent","large","Title",&digest(oversized),LEGACY_LIMIT+1,&oversized[..],||Ok(())).unwrap_err();assert!(error.contains("обновите формат"));assert_eq!(vault.db.query_row("SELECT count(*) FROM objects",[],|r|r.get::<_,i64>(0)).unwrap(),1);drop(vault);std::fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn atomic_stream_keeps_fingerprint_and_utf8_boundaries(){
  let dir=std::env::temp_dir().join(format!("atlas-protected-note-stream-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let path=dir.join("vault");let mut vault=Vault::create(&path,"test-password").unwrap();
  vault.db.execute_batch("DROP TABLE search_index; DROP TABLE search_chunks; CREATE TABLE search_index(id TEXT PRIMARY KEY,title TEXT NOT NULL,body TEXT NOT NULL,description TEXT NOT NULL); CREATE TABLE atlas_fts_dirty(id TEXT PRIMARY KEY); CREATE TABLE atlas_fts_active(singleton INTEGER PRIMARY KEY); CREATE TRIGGER atlas_fts_index_insert AFTER INSERT ON search_index BEGIN INSERT OR REPLACE INTO atlas_fts_dirty VALUES(new.id); END;").unwrap();
  let err=vault.agent_create_note_stream("agent","no-index","X",&digest(b"x"),1,&b"x"[..],||Ok(())).unwrap_err();assert!(err.contains("индекс"));assert_eq!(vault.db.query_row("SELECT count(*) FROM objects",[],|r|r.get::<_,i64>(0)).unwrap(),0);
  vault.secondary=Some(rusqlite::Connection::open_in_memory().unwrap());
  let text=format!("{}😀мир\n\\\"", "a".repeat(65535));let sha=digest(text.as_bytes());
  let one=vault.agent_create_note_stream("agent","req","Заголовок",&sha,text.len() as u64,text.as_bytes(),||Ok(())).unwrap();let id=one["id"].as_str().unwrap();assert_eq!(vault.get_note(id).unwrap(),text);let stored:String=vault.db.query_row("SELECT body FROM search_index WHERE id=?",[id],|r|r.get(0)).unwrap();assert_eq!(stored,text);assert_eq!(vault.agent_create_note("agent","req","Заголовок",&text,||Ok(())).unwrap()["replayed"],true);
  assert!(vault.agent_create_note_stream("agent","req","Заголовок",&sha,text.len() as u64,text.as_bytes(),||Err::<(),_>("revoked".into())).is_err());
  let bad=vault.agent_create_note_stream("agent","bad","X",&sha,text.len() as u64,text.as_bytes(),||Err::<(),_>("abort".into()));assert!(bad.is_err());assert_eq!(vault.db.query_row("SELECT count(*) FROM objects",[],|r|r.get::<_,i64>(0)).unwrap(),1);
  assert!(vault.agent_create_note_stream("agent","invalid","X",&digest(b"\xf0\x9f"),2,&b"\xf0\x9f"[..],||Ok(())).is_err());assert!(vault.agent_create_note_stream("agent","too-large","X",&sha,NOTE_LIMIT+1,text.as_bytes(),||Ok(())).is_err());
  drop(vault);let disk=std::fs::read(path).unwrap();let marker="😀мир\n".as_bytes();assert!(!disk.windows(marker.len()).any(|v|v==marker));std::fs::remove_dir_all(dir).unwrap();
 }
}
