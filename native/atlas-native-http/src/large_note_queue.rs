//! Resume durable local lexical jobs without monopolizing the workspace lock.
use std::{collections::HashSet,path::PathBuf,sync::{Mutex,OnceLock},time::Duration};
static RUNNING:OnceLock<Mutex<HashSet<PathBuf>>>=OnceLock::new();
#[derive(Default)] struct BoardCache{boards:std::collections::HashMap<PathBuf,((u64,u64,u64,u64),serde_json::Value)>,epochs:std::collections::HashMap<PathBuf,u64>,bindings:std::collections::HashMap<String,PathBuf>}
static BOARDS:OnceLock<Mutex<BoardCache>>=OnceLock::new();
fn cache()->&'static Mutex<BoardCache>{BOARDS.get_or_init(||Mutex::new(BoardCache::default()))}
fn identity(path:&std::path::Path)->Option<(u64,u64,u64,u64)>{use std::os::unix::fs::MetadataExt;let m=std::fs::symlink_metadata(path).ok()?;if !m.is_dir()||m.file_type().is_symlink(){return None}let d=std::fs::symlink_metadata(path.join("atlas.sqlite3")).ok()?;if !d.is_file()||d.file_type().is_symlink(){return None}Some((m.dev(),m.ino(),d.dev(),d.ino()))}
pub fn running(path:&std::path::Path)->bool{RUNNING.get().and_then(|v|v.lock().ok()).is_some_and(|v|v.contains(path))}
pub fn bind(wid:&str,path:&std::path::Path){if let Ok(mut c)=cache().lock(){if c.bindings.get(wid).is_some_and(|old|old!=path){if let Some(old)=c.bindings.remove(wid){c.boards.remove(&old);}}c.bindings.insert(wid.to_owned(),path.to_owned());}}
fn epoch(path:&std::path::Path)->u64{cache().lock().ok().and_then(|c|c.epochs.get(path).copied()).unwrap_or(0)}
fn remember_at(path:&std::path::Path,board:serde_json::Value,observed:u64,stamp:(u64,u64,u64,u64))->bool{if identity(path)!=Some(stamp){return false}if let Ok(mut c)=cache().lock(){if c.epochs.get(path).copied().unwrap_or(0)!=observed{return false}if c.boards.len()>=64&&!c.boards.contains_key(path){c.boards.clear()}c.boards.insert(path.to_owned(),(stamp,board));return true}false}
/// The caller must still hold the workspace lock after committing this board.
pub fn record_committed(path:&std::path::Path,_board:serde_json::Value){invalidate(path);let _=board(path);}
pub fn invalidate(path:&std::path::Path){if let Ok(mut c)=cache().lock(){let next=c.epochs.entry(path.to_owned()).or_default();*next=next.wrapping_add(1);c.boards.remove(path);}}
#[derive(Default)] struct GateState{mutations:usize,indexing:bool}
fn gates()->&'static (Mutex<std::collections::HashMap<PathBuf,GateState>>,std::sync::Condvar){static G:OnceLock<(Mutex<std::collections::HashMap<PathBuf,GateState>>,std::sync::Condvar)>=OnceLock::new();G.get_or_init(||(Mutex::new(std::collections::HashMap::new()),std::sync::Condvar::new()))}
pub struct BoardMutation(PathBuf);
pub fn mutation(path:PathBuf)->BoardMutation{let(lock,ready)=gates();if let Ok(mut state)=lock.lock(){state.entry(path.clone()).or_default().mutations+=1;while state.get(&path).is_some_and(|s|s.indexing){match ready.wait(state){Ok(next)=>state=next,Err(_)=>return BoardMutation(path)}}}invalidate(&path);BoardMutation(path)}
impl Drop for BoardMutation{fn drop(&mut self){invalidate(&self.0);let _=board(&self.0);let(lock,ready)=gates();if let Ok(mut state)=lock.lock(){if let Some(gate)=state.get_mut(&self.0){gate.mutations=gate.mutations.saturating_sub(1);}ready.notify_all();}}}
struct IndexBatch(PathBuf);
fn index_batch(path:&std::path::Path)->Option<IndexBatch>{let(lock,ready)=gates();let mut state=lock.lock().ok()?;while state.get(path).is_some_and(|s|s.mutations>0||s.indexing){state=ready.wait(state).ok()?;}state.entry(path.to_owned()).or_default().indexing=true;Some(IndexBatch(path.to_owned()))}
impl Drop for IndexBatch{fn drop(&mut self){let(lock,ready)=gates();if let Ok(mut state)=lock.lock(){if let Some(gate)=state.get_mut(&self.0){gate.indexing=false;}ready.notify_all();}}}

/// The event is emitted only after the agent mutation commits. Refresh this
/// workspace alone so SQLite EXCLUSIVE never exposes the old cached board.
pub fn agent_changed(wid:&str){let path=cache().lock().ok().and_then(|c|c.bindings.get(wid).cloned());if let Some(path)=path{invalidate(&path);let _=board(&path);}}
fn board_with(path:&std::path::Path,mut after_read:impl FnMut())->Result<serde_json::Value,String>{let deadline=std::time::Instant::now()+Duration::from_secs(3);loop{let observed=epoch(path);let observed_identity=identity(path);match atlas_native_storage_contract::read_board_snapshot(path){Ok(value)=>{after_read();if observed_identity.is_some_and(|stamp|remember_at(path,value.clone(),observed,stamp)){return Ok(value)}},Err(error)=>{if running(path){if let Some(stamp)=identity(path){if let Some(value)=cache().lock().ok().and_then(|c|c.boards.get(path).filter(|(i,_)|*i==stamp).map(|(_,b)|b.clone())){return Ok(value)}}if std::time::Instant::now()<deadline{std::thread::sleep(Duration::from_millis(10));continue}}return Err(error.to_string())}}if std::time::Instant::now()>=deadline{return Err("Board changed during read".into())}}}
/// A cached snapshot is served only for the same workspace while indexing.
pub fn board(path:&std::path::Path)->Result<serde_json::Value,String>{board_with(path,||{})}

/// Call on workspace open and immediately after an agent publishes a note.
pub fn start(path:PathBuf,service:Option<crate::semantic::SemanticService>){
 if running(&path){return}
 let _=board(&path);
 if !atlas_native_storage_contract::agent_index_queue::pending(&path).unwrap_or(false){return}
 let running=RUNNING.get_or_init(||Mutex::new(HashSet::new()));
 if !running.lock().is_ok_and(|mut active|active.insert(path.clone())){return}
 std::thread::spawn(move||{
  let result=(||->Result<(),Box<dyn std::error::Error>>{loop{let active={let _batch=index_batch(&path).ok_or("index gate unavailable")?;atlas_native_storage_contract::agent_index_queue::process_one(&path)?};if !active{break}std::thread::sleep(Duration::from_millis(2));}Ok(())})();
  if let Err(e)=&result{eprintln!("Atlas: cannot finish large note indexing: {e}");}
  if let Ok(mut active)=RUNNING.get_or_init(||Mutex::new(HashSet::new())).lock(){active.remove(&path);}
  // New jobs may have arrived after the last check; start() rechecks atomically.
  if atlas_native_storage_contract::agent_index_queue::pending(&path).unwrap_or(false){if result.is_ok(){start(path,service);}return}
  if result.is_ok(){if let Some(service)=service{let _=service.enqueue(&path,None);}}
 });
}











#[cfg(test)] mod tests {use super::*;
 #[test] fn agent_signal_refreshes_only_changed_workspace_before_busy_read(){let path=std::env::temp_dir().join(format!("atlas-board-agent-{}",uuid::Uuid::new_v4()));atlas_native_storage_contract::create_workspace(&path).unwrap();bind("test-agent-board",&path);let initial=board(&path).unwrap();assert!(initial["objects"].as_array().unwrap().is_empty());RUNNING.get_or_init(||Mutex::new(HashSet::new())).lock().unwrap().insert(path.clone());atlas_native_storage_contract::execute(&["atlas".into(),"create-note".into(),path.to_string_lossy().into_owned(),"new".into(),"body".into()]).unwrap();crate::signal_agent_board("test-agent-board");let db=rusqlite::Connection::open(path.join("atlas.sqlite3")).unwrap();db.execute_batch("BEGIN EXCLUSIVE").unwrap();assert_eq!(board(&path).unwrap()["objects"].as_array().unwrap().len(),1);db.execute_batch("ROLLBACK").unwrap();RUNNING.get().unwrap().lock().unwrap().remove(&path);drop(db);std::fs::remove_dir_all(path).unwrap();}
 #[test] fn snapshot_started_before_agent_commit_is_not_cached_after_signal(){let path=std::env::temp_dir().join(format!("atlas-board-race-{}",uuid::Uuid::new_v4()));atlas_native_storage_contract::create_workspace(&path).unwrap();bind("test-agent-race",&path);let mut once=true;let output=board_with(&path,||{if once{once=false;atlas_native_storage_contract::execute(&["atlas".into(),"create-note".into(),path.to_string_lossy().into_owned(),"new".into(),"body".into()]).unwrap();crate::signal_agent_board("test-agent-race");}}).unwrap();assert_eq!(output["objects"].as_array().unwrap().len(),1);std::fs::remove_dir_all(path).unwrap();}
 #[test] fn concurrent_user_mutation_cannot_leave_precommit_cache(){let path=std::env::temp_dir().join(format!("atlas-board-http-race-{}",uuid::Uuid::new_v4()));atlas_native_storage_contract::create_workspace(&path).unwrap();let mut guard=Some(mutation(path.clone()));let mut once=true;let output=board_with(&path,||{if once{once=false;atlas_native_storage_contract::execute(&["atlas".into(),"create-note".into(),path.to_string_lossy().into_owned(),"new".into(),"body".into()]).unwrap();drop(guard.take());}}).unwrap();assert_eq!(output["objects"].as_array().unwrap().len(),1);std::fs::remove_dir_all(path).unwrap();}
 #[test] fn agent_signal_does_not_invalidate_other_workspace(){let a=std::env::temp_dir().join(format!("atlas-board-a-{}",uuid::Uuid::new_v4()));let b=std::env::temp_dir().join(format!("atlas-board-b-{}",uuid::Uuid::new_v4()));atlas_native_storage_contract::create_workspace(&a).unwrap();atlas_native_storage_contract::create_workspace(&b).unwrap();bind("a-unique",&a);bind("b-unique",&b);let _=board(&a).unwrap();let expected=board(&b).unwrap();RUNNING.get_or_init(||Mutex::new(HashSet::new())).lock().unwrap().insert(b.clone());crate::signal_agent_board("a-unique");let db=rusqlite::Connection::open(b.join("atlas.sqlite3")).unwrap();db.execute_batch("BEGIN EXCLUSIVE").unwrap();assert_eq!(board(&b).unwrap(),expected);db.execute_batch("ROLLBACK").unwrap();RUNNING.get().unwrap().lock().unwrap().remove(&b);drop(db);std::fs::remove_dir_all(a).unwrap();std::fs::remove_dir_all(b).unwrap();}
 #[test] fn mutation_and_index_batch_keep_fresh_cache_during_exclusive(){let path=std::env::temp_dir().join(format!("atlas-board-coord-{}",uuid::Uuid::new_v4()));atlas_native_storage_contract::create_workspace(&path).unwrap();let _=board(&path).unwrap();RUNNING.get_or_init(||Mutex::new(HashSet::new())).lock().unwrap().insert(path.clone());let batch=index_batch(&path).unwrap();let db=rusqlite::Connection::open(path.join("atlas.sqlite3")).unwrap();db.execute_batch("BEGIN EXCLUSIVE").unwrap();let (ready_tx,ready_rx)=std::sync::mpsc::channel();let p=path.clone();let writer=std::thread::spawn(move||{let _mutation=mutation(p.clone());atlas_native_storage_contract::execute(&["atlas".into(),"create-note".into(),p.to_string_lossy().into_owned(),"new".into(),"body".into()]).unwrap();drop(_mutation);ready_tx.send(()).unwrap();});assert_eq!(board(&path).unwrap()["objects"].as_array().unwrap().len(),0);assert!(ready_rx.recv_timeout(Duration::from_millis(50)).is_err());db.execute_batch("ROLLBACK").unwrap();drop(batch);ready_rx.recv_timeout(Duration::from_secs(3)).unwrap();writer.join().unwrap();let batch=index_batch(&path).unwrap();db.execute_batch("BEGIN EXCLUSIVE").unwrap();assert_eq!(board(&path).unwrap()["objects"].as_array().unwrap().len(),1);db.execute_batch("ROLLBACK").unwrap();drop(batch);RUNNING.get().unwrap().lock().unwrap().remove(&path);drop(db);std::fs::remove_dir_all(path).unwrap();}
 #[test] fn snapshot_is_retried_if_workspace_is_replaced_during_read(){let path=std::env::temp_dir().join(format!("atlas-board-replaced-{}",uuid::Uuid::new_v4()));let other=path.with_extension("new");let old=path.with_extension("old");atlas_native_storage_contract::create_workspace(&path).unwrap();atlas_native_storage_contract::create_workspace(&other).unwrap();atlas_native_storage_contract::execute(&["atlas".into(),"create-note".into(),other.to_string_lossy().into_owned(),"new".into(),"body".into()]).unwrap();let mut once=true;let output=board_with(&path,||{if once{once=false;std::fs::rename(&path,&old).unwrap();std::fs::rename(&other,&path).unwrap();}}).unwrap();assert_eq!(output["objects"].as_array().unwrap().len(),1);std::fs::remove_dir_all(path).unwrap();std::fs::remove_dir_all(old).unwrap();}
 #[test] fn exclusive_database_uses_current_workspace_cache_without_waiting(){let path=std::env::temp_dir().join(format!("atlas-board-busy-{}",uuid::Uuid::new_v4()));atlas_native_storage_contract::create_workspace(&path).unwrap();let initial=atlas_native_storage_contract::read_board_snapshot(&path).unwrap();record_committed(&path,initial.clone());RUNNING.get_or_init(||Mutex::new(HashSet::new())).lock().unwrap().insert(path.clone());let db=rusqlite::Connection::open(path.join("atlas.sqlite3")).unwrap();db.execute_batch("BEGIN EXCLUSIVE").unwrap();let now=std::time::Instant::now();assert_eq!(board(&path).unwrap(),initial);assert!(now.elapsed()<Duration::from_secs(1),"cache fallback waited too long");invalidate(&path);assert!(board(&path).is_err(),"invalidated cache must not expose stale board");db.execute_batch("ROLLBACK").unwrap();RUNNING.get().unwrap().lock().unwrap().remove(&path);drop(db);std::fs::remove_dir_all(path).unwrap();}
}
