//! Bounded encrypted staging outside the protected worker's request loop.
use std::{io::Read,sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},thread::{self,JoinHandle},time::Duration};
use atlas_sqlcipher_proof::{Vault,agent_note_stage::AgentNoteStage};
use super::AgentSpool;
type Guard=crate::protected_external_guard::ProtectedExternalGuard;
pub(super) fn retry_vault_busy<T>(vault:&Arc<Mutex<Vault>>,guard:&Arc<Guard>,cancel:Option<&AtomicBool>,mut action:impl FnMut(&mut Vault)->Result<T,String>)->Result<T,String>{
 let deadline=std::time::Instant::now()+Duration::from_secs(30);
 loop{guard.verify()?;if cancel.is_some_and(|c|c.load(Ordering::Acquire)){return Err("cancelled".into())}let result={let mut v=vault.lock().map_err(|_|"Workspace unavailable")?;guard.verify()?;if cancel.is_some_and(|c|c.load(Ordering::Acquire)){return Err("cancelled".into())}v.with_short_busy_timeout(&mut action)};match result{Err(error) if (error.contains("database is locked")||error.contains("database is busy"))&&std::time::Instant::now()<deadline=>thread::sleep(Duration::from_millis(25)),other=>return other}}
}
fn cleanup(vault:&Arc<Mutex<Vault>>,guard:&Arc<Guard>,stage:&AgentNoteStage){loop{if guard.verify().is_err(){break}let more=retry_vault_busy(vault,guard,None,|v|v.agent_note_stage_abort_step(stage)).unwrap_or(false);if !more{break}thread::yield_now();}}
struct Ready{stage:AgentNoteStage,edit:bool}
pub(super) struct Job{stream:String,cancel:Arc<AtomicBool>,result:Arc<Mutex<Option<Result<Ready,String>>>>,task:Option<JoinHandle<()>>,cleanup_task:Option<JoinHandle<()>>,vault:Arc<Mutex<Vault>>,guard:Arc<Guard>}
impl Job{
 pub(super) fn start(a:AgentSpool,vault:Arc<Mutex<Vault>>,guard:Arc<Guard>)->Self{
  let stream=a.stream.clone();let cancel=Arc::new(AtomicBool::new(false));let cancelled=cancel.clone();let result=Arc::new(Mutex::new(None));let state=result.clone();let worker_vault=vault.clone();let worker_guard=guard.clone();
  let task=thread::spawn(move||{let work=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->Result<Ready,String>{
   #[cfg(feature="test-hook")] if let Some(dir)=std::env::var_os("ATLAS_TEST_PROTECTED_EXTERNAL_STAGE_BARRIER"){let dir=std::path::Path::new(&dir);if dir.join("enabled").exists(){let _=std::fs::write(dir.join("ready"),b"ready");let until=std::time::Instant::now()+Duration::from_secs(30);while !dir.join("resume").exists()&&!cancelled.load(Ordering::Acquire)&&std::time::Instant::now()<until{thread::sleep(Duration::from_millis(10));}}}
   if cancelled.load(Ordering::Acquire){return Err("Upload cancelled".into())}worker_guard.verify()?;let mut reader=a.spool.reader()?;
   let mut stage=retry_vault_busy(&worker_vault,&worker_guard,Some(&cancelled),|v|if let Some((id,revision))=&a.edit{v.agent_note_edit_stage_begin(&a.actor,&a.request,id,&a.title,revision,&a.digest,a.expected)}else{v.agent_note_stage_begin(&a.actor,&a.request,&a.title,&a.digest,a.expected)})?;
   let result=(||->Result<(),String>{let mut buf=vec![0u8;256*1024];loop{if cancelled.load(Ordering::Acquire){return Err("Upload cancelled".into())}worker_guard.verify()?;let n=reader.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}retry_vault_busy(&worker_vault,&worker_guard,Some(&cancelled),|v|v.agent_note_stage_append(&mut stage,&buf[..n]))?;#[cfg(feature="test-hook")] if let Some(dir)=std::env::var_os("ATLAS_TEST_PROTECTED_EXTERNAL_APPEND_BARRIER"){let dir=std::path::Path::new(&dir);if dir.join("enabled").exists()&&!dir.join("ready").exists(){let _=std::fs::write(dir.join("ready"),b"ready");let until=std::time::Instant::now()+Duration::from_secs(30);while !dir.join("resume").exists()&&!cancelled.load(Ordering::Acquire)&&std::time::Instant::now()<until{thread::sleep(Duration::from_millis(10));}}}thread::sleep(Duration::from_millis(2));}Ok(())})();
   if let Err(e)=result{cleanup(&worker_vault,&worker_guard,&stage);return Err(e)}Ok(Ready{stage,edit:a.edit.is_some()})
  })).unwrap_or_else(|_|Err("Note preparation failed".into()));if let Ok(mut slot)=state.lock(){match work{Ok(ready) if cancelled.load(Ordering::Acquire)=>{drop(slot);cleanup(&worker_vault,&worker_guard,&ready.stage)},other=>*slot=Some(other)}}});
  Self{stream,cancel,result,task:Some(task),cleanup_task:None,vault,guard}
 }
 pub(super) fn matches(&self,stream:&str)->bool{self.stream==stream}
 pub(super) fn ready(&self)->Result<bool,String>{let state=self.result.lock().map_err(|_|"Workspace unavailable")?;match state.as_ref(){None=>Ok(false),Some(Ok(_))=>Ok(true),Some(Err(e))=>Err(e.clone())}}
 pub(super) fn finish(&mut self,confirm:&mut dyn FnMut()->Result<(),String>)->Result<serde_json::Value,String>{
  if self.cancel.load(Ordering::Acquire){return Err("Upload cancelled".into())}let ready=self.result.lock().map_err(|_|"Workspace unavailable")?.take().ok_or("Note preparation incomplete")??;let mut stage=ready.stage;
  let mut confirmed=false;let result=retry_vault_busy(&self.vault,&self.guard,Some(&self.cancel),|vault|{if confirmed{return Err("Publication outcome unknown".into())}let mut authorize=||{self.guard.verify()?;confirmed=true;confirm()};if ready.edit{vault.agent_note_edit_stage_finish(&mut stage,&mut authorize)}else{vault.agent_note_stage_finish(&mut stage,&mut authorize)}});
  if stage.cleanup_token().is_some(){let vault=self.vault.clone();let guard=self.guard.clone();self.cleanup_task=Some(thread::spawn(move||cleanup(&vault,&guard,&stage)));}result
 }
 pub(super) fn cancel(&mut self){self.cancel.store(true,Ordering::Release);if let Ok(mut state)=self.result.lock(){if let Some(Ok(ready))=state.take(){let vault=self.vault.clone();let guard=self.guard.clone();self.cleanup_task=Some(thread::spawn(move||cleanup(&vault,&guard,&ready.stage)));}}}
 pub(super) fn finished(&self)->bool{self.task.as_ref().is_none_or(|t|t.is_finished())&&self.cleanup_task.as_ref().is_none_or(|t|t.is_finished())}
}
impl Drop for Job{fn drop(&mut self){self.cancel();if let Some(task)=self.task.take(){let _=task.join();}self.cancel();if let Some(task)=self.cleanup_task.take(){let _=task.join();}}}
#[cfg(test)] mod tests {
 use super::*;
 #[test] fn sqlite_lock_does_not_block_board_or_cancellation(){
  let root=std::env::temp_dir().join(format!("atlas-external-lock-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();std::fs::write(root.join(".atlas-protected"),b"atlas-protected-v1").unwrap();let path=root.join("workspace.atlas");let vault=Arc::new(Mutex::new(Vault::create(&path,"secret").unwrap()));let guard=Arc::new(Guard::acquire(std::fs::File::open(&root).unwrap(),&root).unwrap());let db=rusqlite::Connection::open(path).unwrap();db.pragma_update(None,"key","secret").unwrap();db.execute_batch("BEGIN IMMEDIATE").unwrap();let cancel=Arc::new(AtomicBool::new(false));let(tx,rx)=std::sync::mpsc::channel();let(done_tx,done_rx)=std::sync::mpsc::channel();let(v,g,c)=(vault.clone(),guard.clone(),cancel.clone());let task=thread::spawn(move||{let mut start=Some(tx);let result=retry_vault_busy(&v,&g,Some(&c),|v|{if let Some(tx)=start.take(){tx.send(()).unwrap();}v.put_note("blocked","title","text")});done_tx.send(result).unwrap();});rx.recv_timeout(Duration::from_secs(3)).unwrap();let begin=std::time::Instant::now();assert!(vault.lock().unwrap().board().is_ok());assert!(begin.elapsed()<Duration::from_millis(500));cancel.store(true,Ordering::Release);assert!(done_rx.recv_timeout(Duration::from_millis(500)).unwrap().is_err());task.join().unwrap();db.execute_batch("ROLLBACK").unwrap();drop(db);drop(guard);drop(vault);std::fs::remove_dir_all(root).unwrap();
 }
 #[test] fn retry_busy_releases_lock_and_obeys_cancellation(){
  let root=std::env::temp_dir().join(format!("atlas-external-retry-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();std::fs::write(root.join(".atlas-protected"),b"atlas-protected-v1").unwrap();let vault=Arc::new(Mutex::new(Vault::create(&root.join("workspace.atlas"),"secret").unwrap()));let guard=Arc::new(Guard::acquire(std::fs::File::open(&root).unwrap(),&root).unwrap());
  let count=std::cell::Cell::new(0);assert_eq!(retry_vault_busy(&vault,&guard,None,|_|{let n=count.get();count.set(n+1);if n<2{Err("database is locked".into())}else{Ok(42)}}).unwrap(),42);assert_eq!(count.get(),3);
  let cancel=AtomicBool::new(false);let result=retry_vault_busy(&vault,&guard,Some(&cancel),|_|->Result<(),String>{cancel.store(true,Ordering::Release);Err("database is locked".into())});assert!(result.is_err());assert!(vault.try_lock().is_ok());drop(guard);drop(vault);std::fs::remove_dir_all(root).unwrap();
 }
}
