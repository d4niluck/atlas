//! Bounded agent note creation using the same transactional publication as small notes.
use std::{io::{Read,Write},path::Path};
use sha2::{Digest,Sha256};
use serde_json::Value;
use crate::R;

pub const MAX_NOTE_BYTES:u64=100*1024*1024;

// Preserve the existing JSON fingerprint byte-for-byte without allocating a second copy.
struct HashWriter(Sha256);
impl Write for HashWriter {
 fn write(&mut self,bytes:&[u8])->std::io::Result<usize>{self.0.update(bytes);Ok(bytes.len())}
 fn flush(&mut self)->std::io::Result<()>{Ok(())}
}
pub(crate) fn fingerprint(title:&str,text:&str)->R<String>{let mut writer=HashWriter(Sha256::new());serde_json::to_writer(&mut writer,&[title,text])?;Ok(format!("{:x}",writer.0.finalize()))}

/// Caller must hold the workspace lock. UTF-8 and digest are checked before publication.
/// FTS5 currently requires an in-memory text value, bounded to MAX_NOTE_BYTES.
pub fn create_locked<G>(root:&Path,actor:&str,request_id:&str,title:&str,expected_digest:&str,reader:impl Read,before_publish:impl FnOnce(bool)->R<G>)->R<Value>{
 create_with_mode(root,actor,request_id,title,expected_digest,reader,false,before_publish)
}
pub fn create_deferred_locked<G>(root:&Path,actor:&str,request_id:&str,title:&str,expected_digest:&str,reader:impl Read,before_publish:impl FnOnce(bool)->R<G>)->R<Value>{
 create_with_mode(root,actor,request_id,title,expected_digest,reader,true,before_publish)
}
/// Validate and decode before taking the workspace lock; the source is private to the upload.
pub fn prepare(mut reader:impl Read,expected_digest:&str)->R<String>{
 let mut bytes=Vec::new();(&mut reader).take(MAX_NOTE_BYTES+1).read_to_end(&mut bytes)?;
 if bytes.len() as u64>MAX_NOTE_BYTES{return Err("Текст заметки превышает 100 МиБ".into())}
 let digest=format!("{:x}",Sha256::digest(&bytes));if digest!=expected_digest{return Err("Содержимое заметки изменилось при передаче".into())}
 Ok(String::from_utf8(bytes).map_err(|_|"Текст заметки должен быть в UTF-8")?)
}
/// Caller must hold the workspace lock and recheck access in before_publish.
pub fn create_prepared_deferred_locked<G>(root:&Path,actor:&str,request_id:&str,title:&str,text:&str,digest:&str,before_publish:impl FnOnce(bool)->R<G>)->R<Value>{crate::agent_create_note_deferred_with_digest_locked(root,actor,request_id,title,text,digest,before_publish)}
fn create_with_mode<G>(root:&Path,actor:&str,request_id:&str,title:&str,expected_digest:&str,reader:impl Read,deferred:bool,before_publish:impl FnOnce(bool)->R<G>)->R<Value>{
 let text=prepare(reader,expected_digest)?;
 if deferred {create_prepared_deferred_locked(root,actor,request_id,title,&text,expected_digest,before_publish)} else {crate::agent_create_note_inner(root,actor,request_id,title,&text,before_publish)}
}

#[cfg(test)] mod tests {
 use super::*;
 #[test] fn validation_does_not_hold_workspace_lock(){
  use std::sync::mpsc;let root=std::env::temp_dir().join(format!("atlas-prepare-lock-{}",uuid::Uuid::new_v4()));crate::create_workspace(&root).unwrap();let (started_tx,started_rx)=mpsc::channel();let (resume_tx,resume_rx)=mpsc::channel();struct Slow{sent:Option<mpsc::Sender<()>>,resume:mpsc::Receiver<()>,done:bool}impl Read for Slow{fn read(&mut self,out:&mut [u8])->std::io::Result<usize>{if self.done{return Ok(0)}self.done=true;if let Some(tx)=self.sent.take(){tx.send(()).unwrap();self.resume.recv().unwrap();}out[..4].copy_from_slice(b"body");Ok(4)}}let hash=format!("{:x}",Sha256::digest(b"body"));let worker=std::thread::spawn(move||prepare(Slow{sent:Some(started_tx),resume:resume_rx,done:false},&hash).unwrap());started_rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();let guard=crate::workspace_lock(&root).unwrap();drop(guard);resume_tx.send(()).unwrap();assert_eq!(worker.join().unwrap(),"body");std::fs::remove_dir_all(root).unwrap();
 }
 #[test] fn fingerprint_matches_existing_serialization(){for (title,text) in [("Русский", "Привет\n\u{0}\"\\"),("", ""),("a", "\r\t\u{1f}")] {assert_eq!(fingerprint(title,text).unwrap(),format!("{:x}",Sha256::digest(serde_json::to_vec(&[title,text]).unwrap())));}}
 #[test] fn creates_large_unicode_note_and_reuses_small_request_receipt(){
  let root=std::env::temp_dir().join(format!("atlas-stream-note-{}",uuid::Uuid::new_v4()));crate::create_workspace(&root).unwrap();let _lock=crate::workspace_lock(&root).unwrap();
  let body="Данные и смысл.\n".repeat(15000);assert!(body.len()>200000);let digest=format!("{:x}",Sha256::digest(body.as_bytes()));
  let created=create_locked(&root,"agent","request","Тема",&digest,body.as_bytes(),|_|Ok(())).unwrap();let id=created["id"].as_str().unwrap();let saved=std::fs::read_to_string(root.join("notes").join(format!("{id}.md"))).unwrap();assert_eq!(saved,body);
  let replay=crate::agent_create_note_inner(&root,"agent","request","Тема",&body,|_|Ok(())).unwrap();assert_eq!(replay["id"],id);assert_eq!(replay["replayed"],true);let rejected=create_locked(&root,"agent","request","Тема",&digest,body.as_bytes(),|replayed|->R<()> {assert!(replayed);Err("access revoked".into())});assert!(rejected.is_err());
  let db=crate::file_db(&root).unwrap();let hits=crate::search::lexical(&db,"Данные",None,1).unwrap();assert_eq!(hits[0]["id"],id);drop(db);drop(_lock);std::fs::remove_dir_all(root).unwrap();
 }
 #[test] fn publication_guard_is_held_through_commit(){
  use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
  struct Guard {root:std::path::PathBuf,committed:Arc<AtomicBool>}
  impl Drop for Guard {fn drop(&mut self){let conn=crate::file_db(&self.root).unwrap();let exists:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM objects WHERE title='guarded')",[],|r|r.get(0)).unwrap();self.committed.store(exists,Ordering::SeqCst);}}
  let root=std::env::temp_dir().join(format!("atlas-stream-guard-{}",uuid::Uuid::new_v4()));crate::create_workspace(&root).unwrap();let lock=crate::workspace_lock(&root).unwrap();let done=Arc::new(AtomicBool::new(false));let digest=format!("{:x}",Sha256::digest(b"body"));let guard=Guard{root:root.clone(),committed:done.clone()};
  create_locked(&root,"agent","guard","guarded",&digest,&b"body"[..],|_|Ok(guard)).unwrap();assert!(done.load(Ordering::SeqCst));drop(lock);std::fs::remove_dir_all(root).unwrap();
 }
 #[test] fn revoked_before_commit_never_publishes_card(){let root=std::env::temp_dir().join(format!("atlas-stream-revoke-{}",uuid::Uuid::new_v4()));crate::create_workspace(&root).unwrap();let lock=crate::workspace_lock(&root).unwrap();let digest=format!("{:x}",Sha256::digest(b"body"));assert!(create_locked(&root,"agent","revoked","secret",&digest,&b"body"[..],|_|->R<()> {Err("revoked".into())}).is_err());let db=crate::file_db(&root).unwrap();let count:i64=db.query_row("SELECT count(*) FROM objects",[],|r|r.get(0)).unwrap();assert_eq!(count,0);drop(db);drop(lock);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn large_failed_note_can_be_recovered(){
  let root=std::env::temp_dir().join(format!("atlas-large-recovery-{}",uuid::Uuid::new_v4()));crate::create_workspace(&root).unwrap();let body="слово ".repeat(150_000);assert!(body.len()>1_000_000);let digest=format!("{:x}",Sha256::digest(body.as_bytes()));
  {let _lock=crate::workspace_lock(&root).unwrap();assert!(create_locked(&root,"agent","failed","large",&digest,body.as_bytes(),|_|->R<()> {Err("revoked".into())}).is_err());}
  assert_eq!(crate::cancel_pending_agent_creation(&root,"agent","failed").unwrap()["cancelled"],true);assert_eq!(crate::read_agent_recovery(&root,"agent","failed").unwrap()["text"],body);std::fs::remove_dir_all(root).unwrap();
 }
 #[test] fn rejects_invalid_utf8_and_digest_before_publication(){let dir=std::env::temp_dir();let bad=[0xff];let digest=format!("{:x}",Sha256::digest(bad));assert!(create_locked(&dir,"a","r","t",&digest,&bad[..],|_|->R<()> {panic!("published" )}).unwrap_err().to_string().contains("UTF-8"));assert!(create_locked(&dir,"a","r","t",&"0".repeat(64),&b"ok"[..],|_|->R<()> {panic!("published")}).is_err());}
}
