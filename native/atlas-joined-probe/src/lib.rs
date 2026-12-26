mod chunk_cursor;
pub mod semantic_segments;
pub mod protected_overlay;
mod chunk;
pub fn worker_chunks(text:&str)->Vec<serde_json::Value>{chunk::chunks(text,1000)}
use atlas_faiss_probe::Index;
use atlas_llama_probe::Encoder;
pub const INDEX_ABORT_PREFIX:&str = "atlas-index-abort: ";
pub fn index_abort_error(error:&str)->bool { error.starts_with(INDEX_ABORT_PREFIX) }
pub trait IndexEncoder {
 fn pipelined(&self)->bool {false}
 fn encode_window(&self, texts:&[&str])->Result<Vec<Vec<f32>>,String>{
    texts.iter().map(|text|self.encode(text,false)).collect()
 }
 fn identity(&self)->&str; fn alternate_identity(&self)->&str; fn diagnostic(&self)->&str; fn matches_identity(&self,value:&str)->bool;
 fn supports_images(&self)->bool; fn encode(&self,text:&str,query:bool)->Result<Vec<f32>,String>;
 fn encode_image(&self,bytes:&[u8],mime:&str)->Result<Vec<f32>,String>;
 /// Hidden objects may retain an existing vector but must not start new inference.
 fn reuse_only(&self,_text:&str)->Result<Option<Vec<f32>>,String>{Ok(None)}
 fn reuse_image_only(&self,_bytes:&[u8],_mime:&str)->Result<Option<Vec<f32>>,String>{Ok(None)}
}
impl IndexEncoder for Encoder {
 fn identity(&self)->&str {Encoder::identity(self)} fn alternate_identity(&self)->&str {Encoder::alternate_identity(self)} fn diagnostic(&self)->&str {Encoder::diagnostic(self)}
 fn matches_identity(&self,v:&str)->bool {Encoder::matches_identity(self,v)} fn supports_images(&self)->bool {Encoder::supports_images(self)}
 fn encode(&self,t:&str,q:bool)->Result<Vec<f32>,String>{Encoder::encode(self,t,q)}
 fn encode_image(&self,b:&[u8],m:&str)->Result<Vec<f32>,String>{Encoder::encode_image(self,b,m)}
}

use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{io::Read,path::Path};

fn digest(path:&Path)->Result<String,String>{let mut file=std::fs::File::open(path).map_err(|e|e.to_string())?;let mut h=Sha256::new();let mut buf=[0u8;65536];loop{let n=file.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}h.update(&buf[..n]);}Ok(format!("{:x}",h.finalize()))}


/// Only document text and descriptions are embedded; titles remain metadata.
pub fn embedding_text<'a>(_field:&str,_title:&str,text:&'a str)->&'a str{text}
fn input_hash(text:&str)->String{format!("{:x}",Sha256::digest(text.as_bytes()))}
fn reusable(dir:&Path,model:&impl IndexEncoder)->(std::collections::HashMap<String,Box<[f32;512]>>,std::collections::HashSet<String>){overlay_gen::reusable_vectors(dir,model).unwrap_or_default()}

// Keep each model permit short and stage only a bounded window. The caller
// still publishes rows in their original order, including repeated fragments.
const WINDOW: usize = 4;
fn missing_vectors<'a>(
    model: &impl IndexEncoder,
    texts: impl Iterator<Item=&'a str>,
    cached: impl Fn(&str)->bool,
    keep: &impl Fn()->bool,
) -> Result<Vec<(String,[f32;512])>,String> {
    let mut keys = Vec::new();
    let mut inputs = Vec::new();
    for text in texts.take(WINDOW) {
        let key = input_hash(text);
        if !cached(&key) && !keys.contains(&key) {
            keys.push(key);
            inputs.push(text);
        }
    }
    if inputs.is_empty() {return Ok(Vec::new())}
    if !keep() {return Err("indexing cancelled".into())}
    let vectors = model.encode_window(&inputs)?;
    if !keep() {return Err("indexing cancelled".into())}
    if vectors.len() != keys.len() {return Err("invalid ANE response length".into())}
    keys.into_iter().zip(vectors).map(|(key,v)|{
        Ok((key,v.try_into().map_err(|_|"invalid dimensions")?))
    }).collect()
}

fn encode_cached(model:&impl IndexEncoder,text:&str,cache:&mut std::collections::HashMap<String,Box<[f32;512]>>,count:&mut usize,should_continue:&impl Fn()->bool)->Result<([f32;512],String),String>{let key=input_hash(text);if let Some(v)=cache.get(&key){return Ok((**v,key))}if !should_continue(){return Err("indexing cancelled".into())}let v:[f32;512]=model.encode(text,false)?.try_into().map_err(|_|"invalid dimensions")?;*count+=1;cache.insert(key.clone(),Box::new(v));Ok((v,key))}
pub struct Source<'a> { pub id: &'a str, pub title: &'a str, pub body: &'a str, pub description: &'a str }
fn memory_limits()->(usize,usize){
 #[cfg(feature="test-hook")]
 {let vectors=std::env::var("ATLAS_TEST_PROTECTED_MAX_VECTORS").ok().and_then(|v|v.parse::<usize>().ok()).unwrap_or(16000).min(16000);let metadata=std::env::var("ATLAS_TEST_PROTECTED_MAX_METADATA").ok().and_then(|v|v.parse::<usize>().ok()).unwrap_or(32*1024*1024).min(32*1024*1024);(vectors,metadata)}
 #[cfg(not(feature="test-hook"))]
 {(16000,32*1024*1024)}
}
/// Keep FAISS and result metadata bounded while processing one source at a time.
pub struct MemoryBuilder {index:Index,records:Vec<Value>,cache:std::collections::HashMap<String,Box<[f32;512]>>,encoded_count:usize,metadata_bytes:usize}
impl MemoryBuilder {
 pub fn new(model:&impl IndexEncoder,previous:Option<(&Index,&Value)>)->Result<Self,String>{let mut cache=std::collections::HashMap::new();if let Some((old,meta))=previous {if meta["key"].as_str().is_some_and(|x|model.matches_identity(x)){if let Some(rows)=meta["records"].as_array(){if old.count()==rows.len() as i64&&rows.len()<=16000 {for (i,row) in rows.iter().enumerate(){if let Some(hash)=row["input_hash"].as_str(){cache.insert(hash.to_owned(),Box::new(old.reconstruct(i as i64).map_err(str::to_string)?));}}}}}}Ok(Self{index:Index::new().map_err(str::to_string)?,records:Vec::new(),cache,encoded_count:0,metadata_bytes:0})}
 fn add(&mut self,model:&impl IndexEncoder,text:&str,row:Value,should_continue:&impl Fn()->bool)->Result<(),String>{let(vector_limit,metadata_limit)=memory_limits();if self.records.len()>=vector_limit{return Err("Смысловой поиск ограничен 16 000 фрагментов".into())}let n=serde_json::to_vec(&row).map_err(|_|"invalid record")?.len();if self.metadata_bytes.saturating_add(n).saturating_add(80)>metadata_limit{return Err("Метаданные смыслового поиска превышают 32 МиБ".into())}let(vector,key)=encode_cached(model,text,&mut self.cache,&mut self.encoded_count,should_continue)?;let mut row=row;row["input_hash"]=json!(key);self.index.add(&[vector]).map_err(str::to_string)?;self.metadata_bytes+=n+80;self.records.push(row);Ok(())}
 pub fn push(&mut self,model:&impl IndexEncoder,doc:&Source<'_>,should_continue:&impl Fn()->bool)->Result<(),String>{self.push_progress(model,doc,should_continue,&|_,_,_|{})}
 pub fn push_progress(&mut self,model:&impl IndexEncoder,doc:&Source<'_>,should_continue:&impl Fn()->bool,progress:&impl Fn(&str,usize,usize))->Result<(),String>{for(field,text)in [("body",doc.body),("description",doc.description)]{if text.trim().is_empty(){continue}let mut count=chunk_cursor::Cursor::new(text,1000);let mut total=0;let(vector_limit,_)=memory_limits();while count.next(should_continue)?.is_some(){total+=1;if self.records.len().saturating_add(total)>vector_limit{return Err("Смысловой поиск ограничен 16 000 фрагментов".into())}}progress(doc.title,0,total);let mut pieces=chunk_cursor::Cursor::new(text,1000);let mut completed=0;while let Some(c)=pieces.next(should_continue)?{if !should_continue(){return Err("indexing cancelled".into())}let fragment=c["text"].as_str().ok_or("missing text")?;self.add(model,embedding_text(field,doc.title,fragment),json!({"id":doc.id,"title":doc.title,"field":field,"text":fragment,"start":c["start"],"end":c["end"],"start_utf16":c["start_utf16"],"end_utf16":c["end_utf16"]}),should_continue)?;completed+=1;progress(doc.title,completed,total);}}Ok(())}
 pub fn push_image(&mut self,model:&impl IndexEncoder,id:&str,title:&str,bytes:&[u8],mime:&str)->Result<(),String>{
  let(vector_limit,metadata_limit)=memory_limits();
  if self.records.len()>=vector_limit{return Err("Смысловой поиск ограничен 16 000 фрагментов".into())}
  let row=json!({"id":id,"title":title,"field":"image","text":"","start":null,"end":null});
  let n=serde_json::to_vec(&row).map_err(|_|"invalid record")?.len();
  if self.metadata_bytes.saturating_add(n).saturating_add(80)>metadata_limit{return Err("Метаданные смыслового поиска превышают 32 МиБ".into())}
  let key=format!("image:{:x}",Sha256::digest(bytes));let vector=if let Some(v)=self.cache.get(&key){**v}else{let v:[f32;512]=model.encode_image(bytes,mime)?.try_into().map_err(|_|"invalid dimensions")?;self.cache.insert(key.clone(),Box::new(v));self.encoded_count+=1;v};
  let mut row=row;row["input_hash"]=json!(key);self.index.add(&[vector]).map_err(str::to_string)?;self.metadata_bytes+=n+80;self.records.push(row);Ok(())
 }
 pub fn finish(self,model:&impl IndexEncoder)->Result<(Vec<u8>,Value),String>{let bytes=self.index.to_memory().map_err(str::to_string)?;let hash=format!("{:x}",Sha256::digest(&bytes));Ok((bytes,json!({"key":model.identity(),"binary_diagnostic":model.diagnostic(),"index_sha256":hash,"encoded_count":self.encoded_count,"records":self.records})))}
}
pub fn search_memory(model:&Encoder,index:&Index,data:&Value,q:&str,filter:Option<&[String]>,k:usize)->Result<Vec<Value>,String>{if !data["key"].as_str().is_some_and(|x|model.matches_identity(x)){return Err("model key mismatch".into())}let records=data["records"].as_array().ok_or("invalid records")?;if index.count()!=records.len() as i64{return Err("index and records count mismatch".into())}let allowed=filter.map(|ids|ids.iter().map(String::as_str).collect::<std::collections::HashSet<_>>());let ids:Vec<i64>=records.iter().enumerate().filter(|(_,x)|allowed.as_ref().is_none_or(|ids|x["id"].as_str().is_some_and(|id|ids.contains(id)))).map(|(i,_)|i as i64).collect();let vector:[f32;512]=model.encode(q,true)?.try_into().map_err(|_|"invalid dimensions")?;index.search(&vector,&ids,k).map_err(str::to_string)?.into_iter().map(|(id,score)|{let mut row=records.get(id as usize).ok_or("index mismatch")?.clone();row["score"]=json!(score);Ok(row)}).collect()}
pub fn build(model:&Encoder,docs:&[(&str,&str,&str)],dir:&Path)->Result<(),String>{
 let converted:Vec<Source> = docs.iter().map(|&(id,title,body)|Source{id,title,body,description:""}).collect();
 build_sources(model,&converted,dir)
}
pub fn build_sources(model:&Encoder,docs:&[Source<'_>],dir:&Path)->Result<(),String>{
 let generation=prepare_sources(model,docs,dir)?;publish_sources(dir,&generation)
}
pub fn prepare_sources(model:&impl IndexEncoder,docs:&[Source<'_>],dir:&Path)->Result<String,String>{prepare_sources_cancellable(model,docs,dir,||true)}
pub fn prepare_sources_cancellable(model:&impl IndexEncoder,docs:&[Source<'_>],dir:&Path,should_continue:impl Fn()->bool)->Result<String,String>{prepare_sources_with_images(model,docs,std::iter::empty(),dir,should_continue)}
pub fn prepare_sources_with_images(model:&impl IndexEncoder,docs:&[Source<'_>],images:impl Iterator<Item=Result<(String,String,Vec<u8>,String),String>>,dir:&Path,should_continue:impl Fn()->bool)->Result<String,String>{prepare_sources_with_progress(model,docs,images,dir,should_continue,|_,_,_|{})}
pub fn prepare_sources_with_progress(model:&impl IndexEncoder,docs:&[Source<'_>],images:impl Iterator<Item=Result<(String,String,Vec<u8>,String),String>>,dir:&Path,should_continue:impl Fn()->bool,progress:impl Fn(&str,usize,usize))->Result<String,String>{prepare_sources_with_progress_mode(model,docs,images,dir,should_continue,progress,true,&[])}
fn prepare_sources_with_progress_mode(model:&impl IndexEncoder,docs:&[Source<'_>],images:impl Iterator<Item=Result<(String,String,Vec<u8>,String),String>>,dir:&Path,should_continue:impl Fn()->bool,progress:impl Fn(&str,usize,usize),reuse_existing:bool,hidden:&[String])->Result<String,String>{
 if !dir.is_dir(){std::fs::create_dir(dir).map_err(|e|e.to_string())?;}let mut index=Index::new().map_err(str::to_string)?;let mut meta=vec![];let (mut cache,indexed_ids)=if !hidden.is_empty()&&dir.join("current").is_file(){match overlay_gen::reusable_vectors(dir,model){Ok(v)=>v,Err(e) if e=="model mismatch"=>Default::default(),Err(e)=>return Err(e)}}else if reuse_existing{reusable(dir,model)}else{Default::default()};let mut encoded_count=0usize;
 let hidden_set:std::collections::HashSet<&str>=hidden.iter().map(String::as_str).collect();
 for doc in docs {
  if hidden_set.contains(doc.id)&&!indexed_ids.contains(doc.id){continue}
  for (field,text) in [("body",doc.body),("description",doc.description)] {
   if text.trim().is_empty(){continue}
   let pieces=chunk::chunks_cancellable(text,1000,&should_continue)?;let total=pieces.len();progress(doc.title,0,total);
   let mut pieces = pieces.into_iter();
   let mut completed = 0;
   let mut pending = std::collections::HashMap::new();
   while !pieces.as_slice().is_empty() {
       if model.pipelined() && !hidden_set.contains(doc.id) {
           pending.clear();
           let inputs = pieces.as_slice().iter().take(WINDOW)
               .filter_map(|row|row["text"].as_str())
               .map(|s|embedding_text(field,doc.title,s));
           let fresh = missing_vectors(model,inputs,|k|reuse_existing && cache.contains_key(k),&should_continue)?;
           encoded_count += fresh.len();
           for (key,v) in fresh {
               if reuse_existing {cache.insert(key,Box::new(v));}
               else {pending.insert(key,v);}
           }
       }
       for c in pieces.by_ref().take(WINDOW) {
           completed += 1;
           if !should_continue() {return Err("indexing cancelled".into())}
           let fragment = c["text"].as_str().ok_or("missing text")?;
           let input = embedding_text(field,doc.title,fragment);
           let (vector,key) = if hidden_set.contains(doc.id) {
               let key = input_hash(input);
               match cache.get(&key) {Some(v)=>(**v,key), None=>continue}
           } else if model.pipelined() {
               let key = input_hash(input);
               let vector = if reuse_existing {cache.get(&key).map(|v|**v)} else {pending.get(&key).copied()};
               (vector.ok_or("missing ANE vector")?,key)
           } else if reuse_existing {
               encode_cached(model,input,&mut cache,&mut encoded_count,&should_continue)?
           } else {
               if !should_continue() {return Err("indexing cancelled".into())}
               let key = input_hash(input);
               let vector:[f32;512] = model.encode(input,false)?.try_into().map_err(|_|"invalid dimensions")?;
               encoded_count+=1;
               (vector,key)
           };
           index.add(&[vector]).map_err(str::to_string)?;
           meta.push(json!({"id":doc.id,"title":doc.title,"field":field,"input_hash":key,"text":fragment,
               "start":c["start"],"end":c["end"],"start_utf16":c["start_utf16"],"end_utf16":c["end_utf16"]}));
           progress(doc.title,completed,total);
       }
   }
  }
 }
 for image in images {let (id,title,bytes,mime)=match image{Ok(v)=>v,Err(e)=>{if !reuse_existing||index_abort_error(&e){return Err(e)}eprintln!("Atlas: image indexing skipped: {e}");continue}};if !should_continue(){return Err("indexing cancelled".into())}let key=format!("image:{:x}",Sha256::digest(&bytes));let vector=if hidden_set.contains(id.as_str()){match cache.get(&key){Some(v)=>**v,None=>continue}}else if let Some(v)=cache.get(&key).filter(|_|reuse_existing){**v}else{let v:[f32;512]=match model.encode_image(&bytes,&mime).and_then(|v|v.try_into().map_err(|_|"invalid dimensions".into())){Ok(v)=>v,Err(e)=>{if index_abort_error(&e){return Err(format!("{e} ({title})"))} eprintln!("Atlas: image indexing skipped: {e}");continue}};cache.insert(key.clone(),Box::new(v));encoded_count+=1;v};index.add(&[vector]).map_err(str::to_string)?;meta.push(json!({"id":id,"title":title,"field":"image","input_hash":key,"text":"","start":null,"end":null}));}
 if !should_continue(){return Err("indexing cancelled".into())}
 let generation=format!("gen-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());let stage=dir.join(&generation);std::fs::create_dir(&stage).map_err(|e|e.to_string())?;
 index.save(&stage.join("index.faiss")).map_err(str::to_string)?;std::fs::File::open(stage.join("index.faiss")).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;
 let index_digest=digest(&stage.join("index.faiss"))?;
 let meta_path=stage.join("metadata.json");{use std::io::Write;let mut writer=std::io::BufWriter::new(std::fs::File::create(&meta_path).map_err(|e|e.to_string())?);serde_json::to_writer(&mut writer,&json!({"key":model.identity(),"binary_diagnostic":model.diagnostic(),"index_sha256":index_digest,"encoded_count":encoded_count,"records":meta})).map_err(|e|e.to_string())?;writer.flush().map_err(|e|e.to_string())?;}std::fs::File::open(meta_path).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;
 std::fs::File::open(&stage).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;
 Ok(generation)
}
pub fn publish_sources(dir:&Path,generation:&str)->Result<(),String>{
 if !generation.starts_with("gen-")||!generation.chars().all(|c|c.is_ascii_alphanumeric()||c=='-')||!dir.join(generation).is_dir(){return Err("invalid generation".into())}
 let pointer=dir.join(format!("{generation}.tmp"));std::fs::write(&pointer,generation).map_err(|e|e.to_string())?;std::fs::File::open(&pointer).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;
 std::fs::rename(pointer,dir.join("current")).map_err(|e|e.to_string())?;std::fs::File::open(dir).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;Ok(())
}

pub fn search(model:&Encoder,dir:&Path,q:&str,filter:Option<&[&str]>,k:usize)->Result<Vec<Value>,String>{
 let generation=std::fs::read_to_string(dir.join("current")).map_err(|e|e.to_string())?;if !generation.starts_with("gen-")||!generation.chars().all(|c|c.is_ascii_alphanumeric()||c=='-'){return Err("invalid generation".into())}let dir=dir.join(generation);
 let data:Value=serde_json::from_slice(&std::fs::read(dir.join("metadata.json")).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
 if !data["key"].as_str().is_some_and(|x|model.matches_identity(x)) {return Err("model key mismatch; rebuild required".into())} let records=data["records"].as_array().ok_or("invalid records")?;
 let allowed=filter.map(|ids|ids.iter().copied().collect::<std::collections::HashSet<_>>());let ids:Vec<i64>=records.iter().enumerate().filter(|(_,x)|allowed.as_ref().is_none_or(|ids|x["id"].as_str().is_some_and(|id|ids.contains(id)))).map(|(i,_)|i as i64).collect();
 if data["index_sha256"]!=digest(&dir.join("index.faiss"))?{return Err("index checksum mismatch".into())}
 let index=Index::load(&dir.join("index.faiss")).map_err(str::to_string)?;
 if index.count()!=records.len() as i64{return Err("index and records count mismatch".into())}
 let v:[f32;512]=model.encode(q,true)?.try_into().map_err(|_|"invalid dimensions")?;
 index.search(&v,&ids,k).map_err(str::to_string)?.into_iter().map(|(id,score)| {let mut x=records.get(id as usize).ok_or("index and records mismatch")?.clone();x["score"]=json!(score);Ok(x)}).collect()
}
#[cfg(test)] mod tests {use super::*;
 #[test] fn end_to_end_real_model(){if std::env::var_os("ATLAS_JOINED_REAL").is_none(){return} let dir=std::env::temp_dir().join(format!("atlas-joined-{}",std::process::id()));let model=Encoder::start("/private/tmp/atlas-llama-bin/llama-b12001/llama-server","/private/tmp/atlas-embeddinggemma-bf16.gguf").unwrap();let docs=[("a","Огород","# Помидоры\n\nПоливайте томаты под корень по утрам."),("b","Багаж","# Поездка\n\nПаспорт храните в ручной клади.")];build(&model,&docs,&dir).unwrap();std::fs::create_dir(dir.join("gen-interrupted")).unwrap();std::fs::write(dir.join("gen-interrupted/index.faiss"),b"incomplete").unwrap();drop(model);let model=Encoder::start("/private/tmp/atlas-llama-bin/llama-b12001/llama-server","/private/tmp/atlas-embeddinggemma-bf16.gguf").unwrap();let result=search(&model,&dir,"Как поливать томаты?",Some(&["b"]),1).unwrap();assert_eq!(result[0]["id"],"b");let result=search(&model,&dir,"Как поливать томаты?",Some(&["a","b"]),2).unwrap();assert_eq!(result[0]["id"],"a");for r in result {let doc=docs.iter().find(|d|d.0==r["id"].as_str().unwrap()).unwrap();let chars:Vec<char>=doc.2.chars().collect();let slice:String=chars[r["start"].as_u64().unwrap() as usize..r["end"].as_u64().unwrap() as usize].iter().collect();assert_eq!(slice,r["text"].as_str().unwrap());}let generation=std::fs::read_to_string(dir.join("current")).unwrap();let idxpath=dir.join(&generation).join("index.faiss");let original=std::fs::read(&idxpath).unwrap();let mut changed=original.clone();let n=changed.len();changed[n-1]^=1;std::fs::write(&idxpath,&changed).unwrap();assert!(search(&model,&dir,"тест",Some(&["a"]),1).unwrap_err().contains("checksum"));std::fs::write(&idxpath,&original).unwrap();let path=dir.join(generation).join("metadata.json");let mut data:Value=serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();let original_data=data.clone();data["records"].as_array_mut().unwrap().push(json!({"id":"c"}));std::fs::write(&path,serde_json::to_vec(&data).unwrap()).unwrap();assert!(search(&model,&dir,"тест",Some(&["a"]),1).unwrap_err().contains("count"));data=original_data;data["key"]=json!("wrong");std::fs::write(&path,serde_json::to_vec(&data).unwrap()).unwrap();assert!(search(&model,&dir,"тест",Some(&["a"]),1).is_err());std::fs::remove_dir_all(dir).unwrap();}
 #[test] fn cache_reuse_actual_model(){if std::env::var_os("ATLAS_JOINED_REAL").is_none(){return}let dir=std::env::temp_dir().join(format!("atlas-vector-cache-{}",std::process::id()));let model=Encoder::start("/private/tmp/atlas-llama-bin/llama-b12001/llama-server","/private/tmp/atlas-embeddinggemma-bf16.gguf").unwrap();let docs=[("a","Title","Текст о помидорах."),("b","Title","Текст о помидорах.")];build(&model,&docs,&dir).unwrap();let meta=||{let g=std::fs::read_to_string(dir.join("current")).unwrap();serde_json::from_slice::<Value>(&std::fs::read(dir.join(g).join("metadata.json")).unwrap()).unwrap()};let first=meta();assert_eq!(first["encoded_count"],1);build(&model,&docs,&dir).unwrap();let second=meta();assert_eq!(second["encoded_count"],0);assert_eq!(first["records"],second["records"]);let rows=search(&model,&dir,"помидоры",None,5).unwrap();assert_eq!(rows.len(),2);let generation=std::fs::read_to_string(dir.join("current")).unwrap();let path=dir.join(&generation).join("index.faiss");let saved=std::fs::read(&path).unwrap();std::fs::write(&path,b"broken").unwrap();assert!(reusable(&dir,&model).0.is_empty());std::fs::write(&path,saved).unwrap();let mut cache=reusable(&dir,&model).0;let mut count=0;assert!(encode_cached(&model,"uncached text",&mut cache,&mut count,&||false).unwrap_err().contains("cancelled"));assert_eq!(count,0);std::fs::remove_dir_all(dir).unwrap();}


}

pub mod overlay_gen;

#[cfg(test)] mod index_encoder_contract_tests {
 use super::*;
 use std::sync::atomic::{AtomicUsize,Ordering};
 struct Fake(AtomicUsize);
 impl IndexEncoder for Fake {
  fn identity(&self)->&str{"fake"} fn alternate_identity(&self)->&str{"fake"} fn diagnostic(&self)->&str{"test"}
  fn matches_identity(&self,v:&str)->bool{v=="fake"} fn supports_images(&self)->bool{false}
  fn encode(&self,_:&str,_:bool)->Result<Vec<f32>,String>{self.0.fetch_add(1,Ordering::SeqCst);Ok(vec![0.5;512])}
  fn encode_image(&self,_:&[u8],_:&str)->Result<Vec<f32>,String>{Err("queue full".into())}
 }
 struct FailingImage;
 impl IndexEncoder for FailingImage {
 fn identity(&self)->&str{"fake"} fn alternate_identity(&self)->&str{"fake"} fn diagnostic(&self)->&str{"test"} fn matches_identity(&self,v:&str)->bool{v=="fake"} fn supports_images(&self)->bool{true} fn encode(&self,_:&str,_:bool)->Result<Vec<f32>,String>{Ok(vec![0.5;512])} fn encode_image(&self,_:&[u8],_:&str)->Result<Vec<f32>,String>{Err(format!("{}queue full",INDEX_ABORT_PREFIX))}
 }
 struct BadImage;
 impl IndexEncoder for BadImage {
 fn identity(&self)->&str{"fake"} fn alternate_identity(&self)->&str{"fake"} fn diagnostic(&self)->&str{"test"} fn matches_identity(&self,v:&str)->bool{v=="fake"} fn supports_images(&self)->bool{true} fn encode(&self,_:&str,_:bool)->Result<Vec<f32>,String>{Ok(vec![0.5;512])} fn encode_image(&self,_:&[u8],_:&str)->Result<Vec<f32>,String>{Err("bad image".into())}
 }
 #[test] fn bad_image_is_skipped_in_protected_index(){let base=Index::new().unwrap();let meta=json!({"key":"fake","records":[],"index_sha256":"base"});let mut docs=vec![("id".to_string(),"photo.png".to_string(),String::new(),String::new())].into_iter();assert!(protected_overlay::prepare(&BadImage,base,&meta,None,||Ok(docs.next()),|_|Ok(Some(vec![1,2])),&[],||true,|_,_,_|{}).is_ok());}
 #[test] fn image_queue_error_aborts_protected_index(){let base=Index::new().unwrap();let meta=json!({"key":"fake","records":[],"index_sha256":"base"});let mut docs=vec![("id".to_string(),"photo.png".to_string(),String::new(),String::new())].into_iter();let e=protected_overlay::prepare(&FailingImage,base,&meta,None,||Ok(docs.next()),|_|Ok(Some(vec![1,2])),&[],||true,|_,_,_|{}).err();assert_eq!(e.as_deref(),Some("atlas-index-abort: queue full (photo.png)"));}

 #[test] fn marked_image_read_failure_stops_protected_index(){let base=Index::new().unwrap();let meta=json!({"key":"fake","records":[],"index_sha256":"base"});let mut docs=vec![("id".to_string(),"photo.png".to_string(),String::new(),String::new())].into_iter();let e=protected_overlay::prepare(&BadImage,base,&meta,None,||Ok(docs.next()),|_|Err(format!("{}too large",INDEX_ABORT_PREFIX)),&[],||true,|_,_,_|{}).err().unwrap();assert!(index_abort_error(&e));}
 #[test] fn marked_image_read_failure_stops_local_index(){let dir=std::env::temp_dir().join(format!("atlas-limit-{}",std::process::id()));let _=std::fs::remove_dir_all(&dir);let e=overlay_gen::prepare(&BadImage,&[],std::iter::once(Err(format!("{}too large: photo.png",INDEX_ABORT_PREFIX))),&dir,||true,|_,_,_|{}).err().unwrap();assert!(index_abort_error(&e));assert!(e.contains("photo.png"));let _=std::fs::remove_dir_all(dir);}
 #[test] fn damaged_index_with_hidden_objects_fails_closed(){
  let dir=std::env::temp_dir().join(format!("atlas-hidden-corrupt-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));let f=Fake(AtomicUsize::new(0));let docs=[Source{id:"note",title:"note",body:"data",description:""}];let generation=prepare_sources(&f,&docs,&dir).unwrap();publish_sources(&dir,&generation).unwrap();std::fs::write(dir.join(&generation).join("index.faiss"),b"corrupted").unwrap();let result=overlay_gen::prepare_fresh_with_trash(&f,&docs,std::iter::empty(),&["note".to_owned()],&dir,||true,|_,_,_|{});assert!(result.is_err(),"a corrupt index must not silently discard retained hidden vectors");std::fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn encoder_is_called_per_distinct_chunk(){let f=Fake(AtomicUsize::new(0));let mut b=MemoryBuilder::new(&f,None).unwrap();let text=format!("{}\n\n{}","a".repeat(1100),"b".repeat(1100));b.push(&f,&Source{id:"1",title:"test",body:&text,description:""},&||true).unwrap();let (_,meta)=b.finish(&f).unwrap();assert!(f.0.load(Ordering::SeqCst)>1);assert_eq!(meta["key"],"fake");}
}
