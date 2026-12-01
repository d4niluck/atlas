//! Bounded encrypted-index staging. Publication switches one pointer only after
//! every segment has been checked; incomplete generations never become visible.
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

const MAX_SEGMENT: usize = 8 * 1024 * 1024;
const MAX_METADATA: usize = 4 * 1024 * 1024;
const MAX_SEGMENTS: usize = 262_144;

pub(crate) fn initialize(db: &Connection) -> Result<(), String> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS semantic_generations (generation TEXT PRIMARY KEY, source_hash TEXT NOT NULL, model TEXT NOT NULL, segment_count INTEGER NOT NULL, published INTEGER NOT NULL DEFAULT 0); CREATE TABLE IF NOT EXISTS semantic_segments (generation TEXT NOT NULL, n INTEGER NOT NULL, bytes BLOB NOT NULL, metadata BLOB NOT NULL, checksum TEXT NOT NULL, PRIMARY KEY (generation,n)); CREATE TABLE IF NOT EXISTS semantic_generation_current (singleton INTEGER PRIMARY KEY CHECK(singleton=1), generation TEXT NOT NULL); CREATE TABLE IF NOT EXISTS semantic_vector_lookup (generation TEXT NOT NULL, hash TEXT NOT NULL, segment INTEGER NOT NULL, position INTEGER NOT NULL, PRIMARY KEY(generation,hash));").map_err(|e| e.to_string())
}

pub(crate) fn begin(db: &Connection, generation: &str, source_hash: &str, model: &str, segments: usize) -> Result<(), String> {
    if generation.is_empty() || generation.len() > 128 || source_hash.len() != 64 || model.is_empty() || model.len() > 256 || segments > MAX_SEGMENTS { return Err("invalid semantic generation".into()); }
    db.execute("INSERT INTO semantic_generations(generation,source_hash,model,segment_count) VALUES (?1,?2,?3,?4)", params![generation,source_hash,model,segments as i64]).map_err(|e|e.to_string())?;
    Ok(())
}

fn checksum(bytes: &[u8], metadata: &[u8]) -> String {
    let mut sha = Sha256::new();
    sha.update((bytes.len() as u64).to_le_bytes());
    sha.update(bytes);
    sha.update(metadata);
    format!("{:x}", sha.finalize())
}

pub(crate) fn append(db: &Connection, generation: &str, n: usize, bytes: &[u8], metadata: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_SEGMENT || metadata.len() > MAX_METADATA || n >= MAX_SEGMENTS { return Err("semantic segment too large".into()); }
    let tx=db.unchecked_transaction().map_err(|e|e.to_string())?;
    let inserted=tx.execute("INSERT INTO semantic_segments SELECT ?1,?2,?3,?4,?5 WHERE EXISTS(SELECT 1 FROM semantic_generations WHERE generation=?1 AND published=0 AND ?2 < segment_count) AND NOT EXISTS(SELECT 1 FROM semantic_generation_current WHERE singleton=1 AND generation=?1)",params![generation,n as i64,bytes,metadata,checksum(bytes,metadata)]).map_err(|e|e.to_string())?;
    if inserted != 1 { return Err("unknown or already published semantic generation".into()); }
    if let Ok(value)=serde_json::from_slice::<serde_json::Value>(metadata){if let Some(records)=value["records"].as_array(){let mut stmt=tx.prepare("INSERT OR IGNORE INTO semantic_vector_lookup VALUES (?1,?2,?3,?4)").map_err(|e|e.to_string())?;for(position,row)in records.iter().enumerate(){if let Some(hash)=row["input_hash"].as_str().filter(|h|h.len()<=80){stmt.execute(params![generation,hash,n as i64,position as i64]).map_err(|e|e.to_string())?;}}}}
    tx.commit().map_err(|e|e.to_string())
}

/// The caller checks source version in `before_commit` using the same transaction.
#[cfg(test)]
pub(crate) fn publish(db: &mut Connection, generation: &str, before_commit: impl FnOnce(&Connection)->Result<(),String>) -> Result<(), String> {publish_cancellable(db,generation,before_commit,||true)}
fn publish_cancellable(db: &mut Connection, generation: &str, before_commit: impl FnOnce(&Connection)->Result<(),String>,should_continue:impl Fn()->bool) -> Result<(), String> {
    if !should_continue(){return Err("indexing cancelled".into())}
    // Freeze first: append and cleanup must not modify a generation under review.
    let frozen=db.execute("UPDATE semantic_generations SET published=2 WHERE generation=?1 AND published IN (0,2)",[generation]).map_err(|e|e.to_string())?;
    if frozen!=1{return Err("unknown or busy semantic generation".into())}
    let checked=(||->Result<(),String>{
        let expected:i64=db.query_row("SELECT segment_count FROM semantic_generations WHERE generation=?1 AND published=2",[generation],|r|r.get(0)).map_err(|_|"unknown semantic generation")?;
        let actual:i64=db.query_row("SELECT count(*) FROM semantic_segments WHERE generation=?1",[generation],|r|r.get(0)).map_err(|e|e.to_string())?;
        if actual!=expected{return Err("incomplete semantic generation".into())}
        // Each read statement finishes before the next, releasing the SQLite read lock.
        for n in 0..expected {
            if !should_continue(){return Err("indexing cancelled".into())}
            let segment:Option<(i64,i64)>=db.query_row("SELECT length(bytes),length(metadata) FROM semantic_segments WHERE generation=?1 AND n=?2",params![generation,n],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
            let (byte_len,meta_len)=segment.ok_or("missing semantic segment")?;
            if !(0..=MAX_SEGMENT as i64).contains(&byte_len) || !(0..=MAX_METADATA as i64).contains(&meta_len) {return Err("invalid semantic segment size".into())}
            let (bytes,metadata,hash):(Vec<u8>,Vec<u8>,String)=db.query_row("SELECT bytes,metadata,checksum FROM semantic_segments WHERE generation=?1 AND n=?2 AND length(bytes)<=8388608 AND length(metadata)<=4194304",params![generation,n],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(|e|e.to_string())?;
            if checksum(&bytes,&metadata)!=hash{return Err("invalid semantic segment".into())}
        }
        Ok(())
    })();
    checked?;
    if !should_continue(){return Err("indexing cancelled".into())}
    let tx=db.unchecked_transaction().map_err(|e|e.to_string())?;
    let result=(||->Result<(),String>{before_commit(&tx)?;let changed=tx.execute("UPDATE semantic_generations SET published=1 WHERE generation=?1 AND published=2",[generation]).map_err(|e|e.to_string())?;if changed!=1{return Err("semantic generation changed".into())}tx.execute("INSERT OR REPLACE INTO semantic_generation_current VALUES (1,?1)",[generation]).map_err(|e|e.to_string())?;Ok(())})();
    match result {Ok(())=>tx.commit().map_err(|e|e.to_string()),Err(error)=>{drop(tx);Err(error)}}
}

/// Call only at exclusive startup, before accepting builders or searches.
/// A crash during validation can leave state 2 even though no worker owns it.
pub(crate) fn recover_interrupted(db:&Connection)->Result<(),String>{db.execute("UPDATE semantic_generations SET published=0 WHERE published=2",[]).map_err(|e|e.to_string())?;Ok(())}

/// Removes a no-longer-used generation in short transactions. Caller must ensure
/// that no builder owns an unpublished generation before starting cleanup.
pub(crate) fn discard_batch(db:&Connection,generation:&str,limit:usize)->Result<bool,String>{
 if limit==0||limit>64{return Err("invalid semantic cleanup batch".into())}
 let active:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM semantic_generation_current WHERE singleton=1 AND generation=?1)",[generation],|r|r.get(0)).map_err(|e|e.to_string())?;
 if active{return Err("cannot discard active semantic index".into())}
 let state:Option<i64>=db.query_row("SELECT published FROM semantic_generations WHERE generation=?1",[generation],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
 if state==Some(2){return Err("semantic generation is being verified".into())}
 let tx=db.unchecked_transaction().map_err(|e|e.to_string())?;
 tx.execute("DELETE FROM semantic_vector_lookup WHERE generation=?1 AND segment IN (SELECT n FROM semantic_segments WHERE generation=?1 ORDER BY n LIMIT ?2) AND NOT EXISTS(SELECT 1 FROM semantic_generation_current WHERE singleton=1 AND generation=?1) AND NOT EXISTS(SELECT 1 FROM semantic_generations WHERE generation=?1 AND published=2)",params![generation,limit as i64]).map_err(|e|e.to_string())?;
 tx.execute("DELETE FROM semantic_segments WHERE rowid IN (SELECT rowid FROM semantic_segments WHERE generation=?1 ORDER BY n LIMIT ?2) AND NOT EXISTS(SELECT 1 FROM semantic_generation_current WHERE singleton=1 AND generation=?1) AND NOT EXISTS(SELECT 1 FROM semantic_generations WHERE generation=?1 AND published=2)",params![generation,limit as i64]).map_err(|e|e.to_string())?;tx.commit().map_err(|e|e.to_string())?;
 let remaining:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM semantic_segments WHERE generation=?1)",[generation],|r|r.get(0)).map_err(|e|e.to_string())?;
 if !remaining{db.execute("DELETE FROM semantic_generations WHERE generation=?1 AND published!=2 AND NOT EXISTS(SELECT 1 FROM semantic_generation_current WHERE singleton=1 AND generation=?1)",[generation]).map_err(|e|e.to_string())?;}
 Ok(!remaining)
}

/// Segments of a published generation are immutable. Each read is short; if
/// publication or cleanup races with the search, discard the whole result.
pub(crate) fn read_current(db: &Connection, expected_source: &str, expected_model: &str, mut visit: impl FnMut(&[u8],&[u8])->Result<(),String>) -> Result<(),String> {
    let (generation,count):(String,i64)=db.query_row("SELECT g.generation,g.segment_count FROM semantic_generations g JOIN semantic_generation_current c ON c.generation=g.generation WHERE c.singleton=1 AND g.published=1 AND g.source_hash=?1 AND g.model=?2",params![expected_source,expected_model],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|_|"semantic index unavailable or stale")?;
    if !(0..=MAX_SEGMENTS as i64).contains(&count){return Err("invalid segment count".into())}
    for n in 0..count {
        let sizes:Option<(i64,i64)>=db.query_row("SELECT length(bytes),length(metadata) FROM semantic_segments WHERE generation=?1 AND n=?2",params![generation,n],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
        let(byte_len,meta_len)=sizes.ok_or("missing semantic segment")?;
        if !(0..=MAX_SEGMENT as i64).contains(&byte_len) || !(0..=MAX_METADATA as i64).contains(&meta_len) {return Err("invalid semantic segment size".into())}
        let(bytes,metadata,hash):(Vec<u8>,Vec<u8>,String)=db.query_row("SELECT bytes,metadata,checksum FROM semantic_segments WHERE generation=?1 AND n=?2 AND length(bytes)<=8388608 AND length(metadata)<=4194304",params![generation,n],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(|_|"semantic index changed during search")?;
        if checksum(&bytes,&metadata)!=hash{return Err("invalid semantic segment".into())}
        visit(&bytes,&metadata)?;
    }
    let still_current:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM semantic_generation_current c JOIN semantic_generations g ON g.generation=c.generation WHERE c.singleton=1 AND c.generation=?1 AND g.published=1 AND g.source_hash=?2 AND g.model=?3)",params![generation,expected_source,expected_model],|r|r.get(0)).map_err(|e|e.to_string())?;
    if !still_current{return Err("semantic index changed during search".into())}Ok(())
}

/// Merge a bounded top-k from each independently authenticated index segment.
pub(crate) fn search_current(db:&Connection, source:&str, model:&str, query:&[f32;512], filter:Option<&[String]>, k:usize, should_continue:impl Fn()->bool)->Result<Vec<serde_json::Value>,String>{
    if !should_continue(){return Err("search cancelled".into())}let k=k.min(128);if k==0{return Ok(Vec::new())}
    let allowed=filter.map(|ids|ids.iter().map(String::as_str).collect::<std::collections::HashSet<_>>());
    let mut best:Vec<serde_json::Value>=Vec::new();
    read_current(db,source,model,|bytes,metadata|{
        if !should_continue(){return Err("search cancelled".into())}
        let data:serde_json::Value=serde_json::from_slice(metadata).map_err(|_|"invalid semantic segment metadata")?;
        let records=data["records"].as_array().ok_or("invalid semantic segment metadata")?;
        let index=atlas_faiss_probe::Index::from_memory(bytes).map_err(str::to_string)?;
        if index.count()!=records.len() as i64{return Err("semantic segment count mismatch".into())}
        let ids=records.iter().enumerate().filter(|(_,r)|r["hidden"]!=true && allowed.as_ref().is_none_or(|a|r["id"].as_str().is_some_and(|id|a.contains(id)))).map(|(i,_)|i as i64).collect::<Vec<_>>();
        for (i,score) in index.search(query,&ids,k).map_err(str::to_string)? {let mut row=records.get(i as usize).ok_or("semantic segment result mismatch")?.clone();row["score"]=serde_json::json!(score);best.push(row);}
        best.sort_unstable_by(|a,b|b["score"].as_f64().unwrap_or(f64::NEG_INFINITY).total_cmp(&a["score"].as_f64().unwrap_or(f64::NEG_INFINITY)));best.truncate(k);Ok(())
    })?;Ok(best)
}

#[cfg(test)] mod tests {
 use super::*;
 #[test] fn interrupted_and_rejected_publish_preserves_current_generation(){let mut db=Connection::open_in_memory().unwrap();initialize(&db).unwrap();let hash="a".repeat(64);begin(&db,"old",&hash,"model",1).unwrap();append(&db,"old",0,b"old",b"meta").unwrap();publish(&mut db,"old",|_|Ok(())).unwrap();begin(&db,"new",&hash,"model",2).unwrap();append(&db,"new",0,b"new1",b"meta").unwrap();assert!(publish(&mut db,"new",|_|Ok(())).is_err());recover_interrupted(&db).unwrap();append(&db,"new",1,b"new2",b"meta").unwrap();assert!(publish(&mut db,"new",|_|Err("source changed".into())).is_err());let active:String=db.query_row("SELECT generation FROM semantic_generation_current",[],|r|r.get(0)).unwrap();assert_eq!(active,"old");publish(&mut db,"new",|_|Ok(())).unwrap();let active:String=db.query_row("SELECT generation FROM semantic_generation_current",[],|r|r.get(0)).unwrap();assert_eq!(active,"new");assert!(append(&db,"new",0,b"replace",b"meta").is_err());}
 #[test] fn current_segments_stream_and_reject_wrong_source(){let mut db=Connection::open_in_memory().unwrap();initialize(&db).unwrap();let hash="b".repeat(64);begin(&db,"new",&hash,"model",2).unwrap();append(&db,"new",0,b"one",b"one-meta").unwrap();append(&db,"new",1,b"two",b"two-meta").unwrap();publish(&mut db,"new",|_|Ok(())).unwrap();let mut found=Vec::new();read_current(&db,&hash,"model",|b,_|{found.push(b.to_vec());Ok(())}).unwrap();assert_eq!(found,vec![b"one".to_vec(),b"two".to_vec()]);assert!(read_current(&db,&"c".repeat(64),"model",|_,_|Ok(())).is_err());}
 #[test] #[ignore="100 MiB encrypted staged index benchmark"] fn hundred_mib_is_published_and_streamed(){let root=std::env::temp_dir().join(format!("atlas-semantic-shards-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();initialize(&vault.db).unwrap();let hash="a".repeat(64);begin(&vault.db,"large",&hash,"model",100).unwrap();let data=vec![42u8;1024*1024];let started=std::time::Instant::now();for n in 0..100{append(&vault.db,"large",n,&data,b"metadata").unwrap();}publish(&mut vault.db,"large",|_|Ok(())).unwrap();let mut total=0;read_current(&vault.db,&hash,"model",|b,_|{total+=b.len();Ok(())}).unwrap();assert_eq!(total,100*1024*1024);println!("bytes={total} elapsed={:?}",started.elapsed());drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn merges_search_results_across_segments_and_applies_filter(){let mut db=Connection::open_in_memory().unwrap();initialize(&db).unwrap();let hash="b".repeat(64);begin(&db,"new",&hash,"model",2).unwrap();let mut query=[0f32;512];query[0]=1.;let mut lower=[0f32;512];lower[0]=0.5;for (n,(id,vec)) in [("low",lower),("high",query)].into_iter().enumerate(){let mut index=atlas_faiss_probe::Index::new().unwrap();index.add(&[vec]).unwrap();let metadata=serde_json::to_vec(&serde_json::json!({"records":[{"id":id,"text":id}]})).unwrap();append(&db,"new",n,&index.to_memory().unwrap(),&metadata).unwrap();}publish(&mut db,"new",|_|Ok(())).unwrap();let results=search_current(&db,&hash,"model",&query,None,2,||true).unwrap();assert_eq!(results[0]["id"],"high");assert_eq!(results[1]["id"],"low");let results=search_current(&db,&hash,"model",&query,Some(&["low".into()]),1,||true).unwrap();assert_eq!(results.len(),1);assert_eq!(results[0]["id"],"low");}
 #[test] #[ignore="large simulated protected semantic index"] fn large_segmented_search_stays_bounded(){let root=std::env::temp_dir().join(format!("atlas-semantic-search-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();initialize(&vault.db).unwrap();let hash="a".repeat(64);begin(&vault.db,"large",&hash,"model",100).unwrap();let started=std::time::Instant::now();let mut query=[0f32;512];query[0]=1.;for n in 0..100 {let mut idx=atlas_faiss_probe::Index::new().unwrap();let mut v=vec![[0f32;512];1024];v[1023][0]=if n==99{1.}else{0.5};idx.add(&v).unwrap();let records=(0..1024).map(|i|serde_json::json!({"id":"note","text":format!("{n}-{i}")})).collect::<Vec<_>>();let meta=serde_json::to_vec(&serde_json::json!({"records":records})).unwrap();append(&vault.db,"large",n,&idx.to_memory().unwrap(),&meta).unwrap();}publish(&mut vault.db,"large",|_|Ok(())).unwrap();let built=started.elapsed();let results=search_current(&vault.db,&hash,"model",&query,None,3,||true).unwrap();assert_eq!(results[0]["text"],"99-1023");println!("vectors=102400 build={built:?} build_and_search={:?}",started.elapsed());drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] #[ignore="100 MiB protected semantic integration benchmark"] fn hundred_mib_note_builds_and_searches(){use atlas_joined_probe::{IndexEncoder,Source,semantic_segments::{build_segments,segment_count}};struct Fake;impl IndexEncoder for Fake{fn identity(&self)->&str{"fake"}fn alternate_identity(&self)->&str{"fake"}fn diagnostic(&self)->&str{"test"}fn matches_identity(&self,v:&str)->bool{v=="fake"}fn supports_images(&self)->bool{false}fn encode(&self,_:&str,_:bool)->Result<Vec<f32>,String>{let mut v=vec![0.;512];v[0]=1.;Ok(v)}fn encode_image(&self,_:&[u8],_:&str)->Result<Vec<f32>,String>{Err("unsupported".into())}}let root=std::env::temp_dir().join(format!("atlas-semantic-pipeline-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();vault.enable_search_journal().unwrap();let token=vault.semantic_visible_token().unwrap();let block=format!("{}\n\n","x".repeat(1022));let text=block.repeat(102400);assert_eq!(text.len(),100*1024*1024);let docs=[Source{id:"note",title:"test",body:&text,description:""}];let started=std::time::Instant::now();let count=segment_count(&docs,||true).unwrap();let hash="a".repeat(64);vault.semantic_segments_begin("large",&hash,"fake",crate::Vault::semantic_segments_max_count()).unwrap();let mut n=0;let built=build_segments(&Fake,&docs,|bytes,meta|{vault.semantic_segments_append("large",n,&bytes,&serde_json::to_vec(&meta).unwrap())?;n+=1;Ok(())},||true).unwrap();assert_eq!(built,count);vault.semantic_segments_seal("large",built).unwrap();vault.semantic_segments_publish("large",token,||Ok(())).unwrap();let mut q=[0f32;512];q[0]=1.;let results=vault.semantic_segments_search(&hash,"fake",&q,None,3).unwrap();assert_eq!(results.len(),3);assert_eq!(results[0]["id"],"note");let mut usage=unsafe{std::mem::zeroed::<libc::rusage>()};assert_eq!(unsafe{libc::getrusage(libc::RUSAGE_SELF,&mut usage)},0);println!("bytes={} segments={count} elapsed={:?} peak_rss={}",text.len(),started.elapsed(),usage.ru_maxrss);drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn cleanup_is_bounded_and_never_deletes_active_or_verifying_generation(){let mut db=Connection::open_in_memory().unwrap();initialize(&db).unwrap();let hash="a".repeat(64);begin(&db,"old",&hash,"m",3).unwrap();for i in 0..3{append(&db,"old",i,b"segment",b"meta").unwrap();}publish(&mut db,"old",|_|Ok(())).unwrap();assert!(discard_batch(&db,"old",1).is_err());begin(&db,"new",&hash,"m",0).unwrap();publish(&mut db,"new",|_|Ok(())).unwrap();assert!(!discard_batch(&db,"old",1).unwrap());assert!(!discard_batch(&db,"old",1).unwrap());assert!(discard_batch(&db,"old",1).unwrap());begin(&db,"busy",&hash,"m",0).unwrap();db.execute("UPDATE semantic_generations SET published=2 WHERE generation='busy'",[]).unwrap();assert!(discard_batch(&db,"busy",1).is_err());assert!(append(&db,"busy",0,b"x",b"y").is_err());recover_interrupted(&db).unwrap();assert!(discard_batch(&db,"busy",1).unwrap());}
 #[test] fn search_rejects_results_if_generation_changes_during_read(){let mut db=Connection::open_in_memory().unwrap();initialize(&db).unwrap();let hash="a".repeat(64);begin(&db,"old",&hash,"m",1).unwrap();append(&db,"old",0,b"index",b"metadata").unwrap();publish(&mut db,"old",|_|Ok(())).unwrap();begin(&db,"new",&hash,"m",0).unwrap();db.execute("UPDATE semantic_generations SET published=1 WHERE generation='new'",[]).unwrap();let result=read_current(&db,&hash,"m",|_,_|{db.execute("UPDATE semantic_generation_current SET generation='new'",[]).unwrap();Ok(())});assert!(result.unwrap_err().contains("changed"));}
 #[test] fn streaming_generation_is_sealed_before_publication(){let root=std::env::temp_dir().join(format!("atlas-semantic-seal-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();vault.enable_search_journal().unwrap();let token=vault.semantic_visible_token().unwrap();vault.semantic_segments_begin("g",&"a".repeat(64),"m",crate::Vault::semantic_segments_max_count()).unwrap();vault.semantic_segments_append("g",0,b"segment",b"meta").unwrap();assert!(vault.semantic_segments_seal("g",0).is_err());vault.semantic_segments_seal("g",1).unwrap();vault.semantic_segments_publish("g",token,||Ok(())).unwrap();assert!(vault.semantic_segments_seal("g",1).is_err());drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] #[ignore="large protected source benchmark"] fn reads_large_source_in_parts(){let root=std::env::temp_dir().join(format!("atlas-semantic-source-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();let text="текст ".repeat(4_000_000);assert!(text.len()>32*1024*1024);vault.put_note("n","title",&text).unwrap();let source=vault.semantic_segments_source_after(None).unwrap().unwrap();assert_eq!(source.0,"n");assert_eq!(source.2,text);drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn vault_rejects_publication_after_source_change(){let root=std::env::temp_dir().join(format!("atlas-semantic-token-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();vault.put_note("n","title","original").unwrap();vault.enable_search_journal().unwrap();let token=vault.semantic_visible_token().unwrap();assert_eq!(token.0,-1);vault.semantic_segments_begin("g",&"a".repeat(64),"m",1).unwrap();vault.semantic_segments_append("g",0,b"segment",b"meta").unwrap();vault.put_note("n","title","changed").unwrap();assert!(vault.semantic_segments_publish("g",token,||Ok(())).unwrap_err().contains("changed"));let active:bool=vault.db.query_row("SELECT EXISTS(SELECT 1 FROM semantic_generation_current)",[],|r|r.get(0)).unwrap();assert!(!active);drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn search_checks_cancellation_between_segments(){use std::cell::Cell;let mut db=Connection::open_in_memory().unwrap();initialize(&db).unwrap();let hash="b".repeat(64);begin(&db,"new",&hash,"model",2).unwrap();let mut index=atlas_faiss_probe::Index::new().unwrap();let vector=[1f32;512];index.add(&[vector]).unwrap();let bytes=index.to_memory().unwrap();let meta=serde_json::to_vec(&serde_json::json!({"records":[{"id":"a"}]})).unwrap();for n in 0..2{append(&db,"new",n,&bytes,&meta).unwrap();}publish(&mut db,"new",|_|Ok(())).unwrap();let calls=Cell::new(0);let result=search_current(&db,&hash,"model",&vector,None,2,||{let n=calls.get();calls.set(n+1);n<2});assert!(result.unwrap_err().contains("cancel"));}
 #[test] fn busy_writer_during_publish_can_retry_after_lock_is_released(){let root=std::env::temp_dir().join(format!("atlas-semantic-busy-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let path=root.join("test.sqlite");let mut db=Connection::open(&path).unwrap();initialize(&db).unwrap();db.busy_timeout(std::time::Duration::from_millis(10)).unwrap();let other=Connection::open(&path).unwrap();begin(&db,"new",&"a".repeat(64),"m",1).unwrap();append(&db,"new",0,b"segment",b"meta").unwrap();let error=publish(&mut db,"new",|_|{other.execute_batch("BEGIN IMMEDIATE").unwrap();Ok(())}).unwrap_err();assert!(error.contains("locked")||error.contains("busy"),"{error}");other.execute_batch("ROLLBACK").unwrap();assert!(append(&db,"new",0,b"replace",b"meta").is_err());publish(&mut db,"new",|_|Ok(())).unwrap();let active:String=db.query_row("SELECT generation FROM semantic_generation_current",[],|r|r.get(0)).unwrap();assert_eq!(active,"new");drop(other);drop(db);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn hidden_vectors_are_retained_but_never_returned(){let mut db=Connection::open_in_memory().unwrap();initialize(&db).unwrap();let hash="b".repeat(64);begin(&db,"new",&hash,"model",1).unwrap();let mut index=atlas_faiss_probe::Index::new().unwrap();let mut q=[0f32;512];q[0]=1.;let mut less=q;less[0]=0.5;index.add(&[q,less]).unwrap();let meta=serde_json::to_vec(&serde_json::json!({"records":[{"id":"trash","hidden":true},{"id":"live","hidden":false}]})).unwrap();append(&db,"new",0,&index.to_memory().unwrap(),&meta).unwrap();publish(&mut db,"new",|_|Ok(())).unwrap();let result=search_current(&db,&hash,"model",&q,None,10,||true).unwrap();assert_eq!(result.len(),1);assert_eq!(result[0]["id"],"live");let filtered=search_current(&db,&hash,"model",&q,Some(&["trash".into()]),10,||true).unwrap();assert!(filtered.is_empty());}
 #[test] fn source_enumeration_keeps_hidden_objects(){let root=std::env::temp_dir().join(format!("atlas-semantic-hidden-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();vault.put_note("a","live","one").unwrap();vault.put_note("b","trash","two").unwrap();vault.trash_many(&["b".into()],i64::MAX).unwrap();let a=vault.semantic_segments_source_with_hidden_after(None).unwrap().unwrap();assert_eq!(a.0,"a");assert!(!a.4);let b=vault.semantic_segments_source_with_hidden_after(Some("a")).unwrap().unwrap();assert_eq!(b.0,"b");assert_eq!(b.2,"two");assert!(b.4);drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn published_vector_is_reusable_by_hash(){let root=std::env::temp_dir().join(format!("atlas-semantic-reuse-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();vault.enable_search_journal().unwrap();let token=vault.semantic_visible_token().unwrap();vault.semantic_segments_begin("g",&"a".repeat(64),"m",1).unwrap();let mut idx=atlas_faiss_probe::Index::new().unwrap();let mut vector=[0f32;512];vector[11]=0.75;idx.add(&[vector]).unwrap();let meta=serde_json::to_vec(&serde_json::json!({"records":[{"id":"n","input_hash":"hash"}]})).unwrap();vault.semantic_segments_append("g",0,&idx.to_memory().unwrap(),&meta).unwrap();vault.semantic_segments_publish("g",token,||Ok(())).unwrap();let(generation,model,map)=vault.semantic_segments_reuse_catalog().unwrap().unwrap();assert_eq!(model,"m");let(n,pos)=map["hash"];let(index,metadata)=vault.semantic_segments_reuse_segment(&generation,n).unwrap();assert_eq!(metadata["records"][pos]["input_hash"],"hash");assert_eq!(index.reconstruct(pos as i64).unwrap(),vector);drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn editing_one_chunk_reuses_unchanged_vectors(){use atlas_joined_probe::{IndexEncoder,Source,semantic_segments::{build_segments,ReuseEncoder}};use std::cell::Cell;struct Counting(Cell<usize>);impl IndexEncoder for Counting{fn identity(&self)->&str{"m"}fn alternate_identity(&self)->&str{"m"}fn diagnostic(&self)->&str{"test"}fn matches_identity(&self,v:&str)->bool{v=="m"}fn supports_images(&self)->bool{false}fn encode(&self,_:&str,_:bool)->Result<Vec<f32>,String>{self.0.set(self.0.get()+1);Ok(vec![0.5;512])}fn encode_image(&self,_:&[u8],_:&str)->Result<Vec<f32>,String>{Err("unsupported".into())}}let root=std::env::temp_dir().join(format!("atlas-semantic-edit-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();let mut vault=crate::Vault::create(&root.join("workspace.atlas"),"test-pass").unwrap();vault.enable_search_journal().unwrap();let token=vault.semantic_visible_token().unwrap();vault.semantic_segments_begin("g",&"a".repeat(64),"m",crate::Vault::semantic_segments_max_count()).unwrap();let first=format!("{}\n\n{}\n\n{}","a".repeat(1000),"b".repeat(1000),"c".repeat(1000));let model=Counting(Cell::new(0));let mut n=0;let count=build_segments(&model,&[Source{id:"n",title:"test",body:&first,description:""}],|bytes,meta|{vault.semantic_segments_append("g",n,&bytes,&serde_json::to_vec(&meta).unwrap())?;n+=1;Ok(())},||true).unwrap();let initial=model.0.get();assert!(initial>=3);vault.semantic_segments_seal("g",count).unwrap();vault.semantic_segments_publish("g",token,||Ok(())).unwrap();let(generation,_,map)=vault.semantic_segments_reuse_catalog().unwrap().unwrap();let changed=format!("{}\n\n{}\n\n{}","a".repeat(1000),"d".repeat(1000),"c".repeat(1000));let reuse=ReuseEncoder::new(&model,|key|{let Some((segment,position))=map.get(key) else{return Ok(None)};let(index,metadata)=vault.semantic_segments_reuse_segment(&generation,*segment)?;if metadata["records"][*position]["input_hash"]!=key{return Err("bad hash".into())}Ok(Some(index.reconstruct(*position as i64).map_err(str::to_string)?))});model.0.set(0);build_segments(&reuse,&[Source{id:"n",title:"test",body:&changed,description:""}],|_,_|Ok(()),||true).unwrap();assert!(model.0.get()>0&&model.0.get()<initial,"unchanged chunks should reuse their vectors");drop(reuse);drop(vault);std::fs::remove_dir_all(root).unwrap();}
 #[test] fn corrupt_segment_never_publishes(){let mut db=Connection::open_in_memory().unwrap();initialize(&db).unwrap();begin(&db,"new",&"a".repeat(64),"model",1).unwrap();append(&db,"new",0,b"source",b"meta").unwrap();db.execute("UPDATE semantic_segments SET bytes=x'00'",[]).unwrap();assert!(publish(&mut db,"new",|_|Ok(())).is_err());assert!(db.query_row("SELECT generation FROM semantic_generation_current",[],|r|r.get::<_,String>(0)).optional().unwrap().is_none());}
}

impl crate::Vault {
 /// Stage data in the encrypted vault; no new generation is visible until publish.
 pub fn semantic_segments_begin(&self,generation:&str,source:&str,model:&str,segments:usize)->Result<(),String>{initialize(&self.db)?;begin(&self.db,generation,source,model,segments)}
 pub fn semantic_segments_append(&self,generation:&str,n:usize,bytes:&[u8],metadata:&[u8])->Result<(),String>{append(&self.db,generation,n,bytes,metadata)}
 /// Streaming builders can seal the final count once all documents are read.
 pub fn semantic_segments_seal(&self,generation:&str,count:usize)->Result<(),String>{if count>MAX_SEGMENTS{return Err("too many semantic segments".into())}let changed=self.db.execute("UPDATE semantic_generations SET segment_count=?2 WHERE generation=?1 AND published=0 AND NOT EXISTS(SELECT 1 FROM semantic_segments WHERE generation=?1 AND n>=?2)",params![generation,count as i64]).map_err(|e|e.to_string())?;if changed!=1{return Err("cannot seal semantic generation".into())}Ok(())}
 pub fn semantic_segments_max_count()->usize{MAX_SEGMENTS}
 /// The journal sequence is checked inside the pointer-switch transaction.
 pub fn semantic_segments_publish(&mut self,generation:&str,token:(i64,i64),verify:impl FnOnce()->Result<(),String>)->Result<(),String>{self.semantic_segments_publish_cancellable(generation,token,verify,||true)}
 pub fn semantic_segments_publish_cancellable(&mut self,generation:&str,token:(i64,i64),verify:impl FnOnce()->Result<(),String>,should_continue:impl Fn()->bool)->Result<(),String>{
  if token.0 != -1 {return Err("semantic journal required".into())}
  publish_cancellable(&mut self.db,generation,|db|{
   let triggers:i64=db.query_row("SELECT count(*) FROM sqlite_master WHERE type='trigger' AND name IN ('atlas_fts_index_insert','atlas_fts_index_update','atlas_fts_index_delete','atlas_fts_object_insert','atlas_fts_object_update','atlas_fts_object_delete','atlas_fts_block_insert','atlas_fts_block_update','atlas_fts_block_delete','atlas_fts_trash_insert','atlas_fts_trash_update','atlas_fts_trash_delete')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
   let seq:i64=db.query_row("SELECT seq FROM atlas_fts_sequence WHERE id=1",[],|r|r.get(0)).map_err(|e|e.to_string())?;
   if triggers!=12||seq!=token.1{return Err("workspace changed".into())}verify()
  },should_continue)
 }
 pub fn semantic_segments_search(&self,source:&str,model:&str,query:&[f32;512],filter:Option<&[String]>,k:usize)->Result<Vec<serde_json::Value>,String>{search_current(&self.db,source,model,query,filter,k,||true)}
 pub fn semantic_segments_search_cancellable(&self,source:&str,model:&str,query:&[f32;512],filter:Option<&[String]>,k:usize,should_continue:impl Fn()->bool)->Result<Vec<serde_json::Value>,String>{search_current(&self.db,source,model,query,filter,k,should_continue)}
 /// Only call recovery at startup, before any indexing or search jobs exist.
 pub fn semantic_segments_recover(&self)->Result<(),String>{initialize(&self.db)?;recover_interrupted(&self.db)}
 pub fn semantic_segments_discard_batch(&self,generation:&str,limit:usize)->Result<bool,String>{discard_batch(&self.db,generation,limit)}
}

impl crate::Vault {
 /// Reads one live document through bounded encrypted-blob reads.  Callers must
 /// perform this on a background Vault and validate the source token at publish.
 pub fn semantic_segments_source_after(&self,after:Option<&str>)->Result<Option<(String,String,String,String)>,String>{
  let Some((id,title,size,description,rowid))=self.semantic_source_header_after(after)? else{return Ok(None)};
  if !(0..=100*1024*1024).contains(&size){return Err("Текст заметки превышает 100 МиБ".into())}
  let mut bytes=Vec::with_capacity(size as usize);let mut offset=0i64;
  while offset<size {let part=self.semantic_source_body_part(rowid,offset,(size-offset).min(4*1024*1024))?;if part.is_empty(){return Err("workspace changed".into())}offset+=part.len() as i64;bytes.extend_from_slice(&part);}
  let body=String::from_utf8(bytes).map_err(|_|"Текст заметки повреждён")?;Ok(Some((id,title,body,description)))
 }
}

impl crate::Vault {
 pub fn semantic_segments_model_for_source(&self,source:&str)->Result<Option<String>,String>{
  let exists:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='semantic_generation_current')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists{return Ok(None)}
  self.db.query_row("SELECT g.model FROM semantic_generations g JOIN semantic_generation_current c ON c.generation=g.generation WHERE c.singleton=1 AND g.published=1 AND g.source_hash=?1",[source],|r|r.get(0)).optional().map_err(|e|e.to_string())
 }
}

impl crate::Vault {
 pub fn semantic_segments_has_current(&self)->Result<bool,String>{let exists:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='semantic_generation_current')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists{return Ok(false)}self.db.query_row("SELECT EXISTS(SELECT 1 FROM semantic_generation_current WHERE singleton=1)",[],|r|r.get(0)).map_err(|e|e.to_string())}
}

impl crate::Vault {
 /// Includes recoverable trash so its vectors survive index replacement.
 pub fn semantic_segments_header_with_hidden_after(&self,after:Option<&str>)->Result<Option<(String,String,i64,String,i64,bool)>,String>{
  let plain=self.search_content_is_plain()?;let mut cursor=after.map(str::to_owned);
  loop {
   let sql=if plain{"SELECT objects.id,objects.title,COALESCE(octet_length(search_index.body),0),objects.description,search_index.rowid,EXISTS(SELECT 1 FROM trash WHERE trash.id=objects.id) FROM objects JOIN search_index ON objects.id=search_index.id WHERE NOT (objects.kind='note' AND objects.title='Новая заметка' AND trim(COALESCE(search_index.body,''), char(9)||char(10)||char(13)||' ')='') AND (?1 IS NULL OR objects.id>?1) ORDER BY objects.id LIMIT 1"}else{"SELECT objects.id,objects.title,COALESCE(octet_length(search_index_content.c2),0),objects.description,search_index_content.id,EXISTS(SELECT 1 FROM trash WHERE trash.id=objects.id) FROM objects JOIN search_index_content ON objects.id=search_index_content.c0 WHERE NOT (objects.kind='note' AND objects.title='Новая заметка' AND trim(COALESCE(search_index_content.c2,''), char(9)||char(10)||char(13)||' ')='') AND (?1 IS NULL OR objects.id>?1) ORDER BY objects.id LIMIT 1"};
   let item:Option<(String,String,i64,String,i64,bool)>=self.db.query_row(sql,[cursor.as_deref()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional().map_err(|e|e.to_string())?;let Some((id,title,size,description,rowid,hidden))=item else{return Ok(None)};
   if hidden&&crate::is_in_purge_queue(&self.db,&id)?{cursor=Some(id);continue}
   if !(0..=100*1024*1024).contains(&size){return Err("Текст заметки превышает 100 МиБ".into())}return Ok(Some((id,title,size,description,rowid,hidden)))
  }
 }
 pub fn semantic_segments_source_with_hidden_after(&self,after:Option<&str>)->Result<Option<(String,String,String,String,bool)>,String>{let Some((id,title,size,description,rowid,hidden))=self.semantic_segments_header_with_hidden_after(after)? else{return Ok(None)};let mut bytes=Vec::with_capacity(size as usize);let mut offset=0i64;while offset<size{let part=self.semantic_source_body_part(rowid,offset,(size-offset).min(4*1024*1024))?;if part.is_empty(){return Err("workspace changed".into())}offset+=part.len() as i64;bytes.extend_from_slice(&part);}let body=String::from_utf8(bytes).map_err(|_|"Текст заметки повреждён")?;Ok(Some((id,title,body,description,hidden)))}
}

impl crate::Vault {
 /// Catalogue contains only hashes and offsets, not embeddings or document text.
 pub fn semantic_segments_reuse_catalog(&self)->Result<Option<(String,String,std::collections::HashMap<String,(i64,usize)>)>,String>{
  let exists:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='semantic_vector_lookup')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists{return Ok(None)}
  let current:Option<(String,String)>=self.db.query_row("SELECT g.generation,g.model FROM semantic_generation_current c JOIN semantic_generations g ON g.generation=c.generation WHERE c.singleton=1 AND g.published=1",[],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;let Some((generation,model))=current else{return Ok(None)};
  let mut stmt=self.db.prepare("SELECT hash,segment,position FROM semantic_vector_lookup WHERE generation=?1").map_err(|e|e.to_string())?;let mut rows=stmt.query([&generation]).map_err(|e|e.to_string())?;let mut map=std::collections::HashMap::new();while let Some(row)=rows.next().map_err(|e|e.to_string())?{if map.len()>=250_000{map.clear();break}let hash:String=row.get(0).map_err(|e|e.to_string())?;let n:i64=row.get(1).map_err(|e|e.to_string())?;let pos:i64=row.get(2).map_err(|e|e.to_string())?;if hash.len()>80||n<0||pos<0{return Err("Повреждён каталог векторов".into())}map.insert(hash,(n,pos as usize));}Ok(Some((generation,model,map)))
 }
 pub fn semantic_segments_reuse_location(&self,generation:&str,hash:&str)->Result<Option<(i64,usize)>,String>{let row:Option<(i64,i64)>=self.db.query_row("SELECT segment,position FROM semantic_vector_lookup WHERE generation=?1 AND hash=?2",params![generation,hash],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;match row{Some((segment,position)) if segment>=0&&position>=0=>Ok(Some((segment,position as usize))),Some(_)=>Err("Повреждён каталог векторов".into()),None=>Ok(None)}}
 pub fn semantic_segments_reuse_segment(&self,generation:&str,n:i64)->Result<(atlas_faiss_probe::Index,serde_json::Value),String>{
  let(bytes,metadata,hash):(Vec<u8>,Vec<u8>,String)=self.db.query_row("SELECT s.bytes,s.metadata,s.checksum FROM semantic_segments s JOIN semantic_generations g ON g.generation=s.generation WHERE s.generation=?1 AND s.n=?2 AND g.published=1 AND length(s.bytes)<=8388608 AND length(s.metadata)<=4194304",params![generation,n],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(|_|"Векторный сегмент недоступен")?;
  if checksum(&bytes,&metadata)!=hash{return Err("Повреждён векторный сегмент".into())}let meta:serde_json::Value=serde_json::from_slice(&metadata).map_err(|_|"Повреждены метаданные")?;let index=atlas_faiss_probe::Index::from_memory(&bytes).map_err(str::to_string)?;if meta["records"].as_array().is_none_or(|rows|rows.len()!=index.count() as usize){return Err("Повреждены метаданные векторов".into())}Ok((index,meta))
 }
}

impl crate::Vault {
 /// Snapshot only; callers must not delete a generation that an active builder owns.
 pub fn semantic_segments_stale_generations(&self)->Result<Vec<String>,String>{let exists:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='semantic_generations')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists{return Ok(Vec::new())}let mut stmt=self.db.prepare("SELECT generation FROM semantic_generations WHERE generation NOT IN (SELECT generation FROM semantic_generation_current) AND published!=2 ORDER BY generation").map_err(|e|e.to_string())?;let mut rows=stmt.query([]).map_err(|e|e.to_string())?;let mut out=Vec::new();while let Some(row)=rows.next().map_err(|e|e.to_string())?{out.push(row.get(0).map_err(|e|e.to_string())?)}Ok(out)}
}

impl crate::Vault {
 pub fn semantic_segments_has_schema(&self)->Result<bool,String>{self.db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='semantic_generations')",[],|r|r.get(0)).map_err(|e|e.to_string())}
}

impl crate::Vault {
 pub fn semantic_is_file_including_trash(&self,id:&str)->Result<bool,String>{if crate::is_in_purge_queue(&self.db,id)?{return Ok(false)}let kind:Option<String>=self.db.query_row("SELECT kind FROM objects WHERE id=?1",[id],|r|r.get(0)).optional().map_err(|e|e.to_string())?;Ok(kind.as_deref()==Some("file"))}
}
