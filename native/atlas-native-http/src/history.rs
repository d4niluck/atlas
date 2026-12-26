use rusqlite::{Connection, OptionalExtension};
use serde_json::{json,Value};

/// Compare saved excerpts and reuse identical reads within the page.
pub(crate) fn enrich_chat_page_with(mut page:Value,mut load:impl FnMut(&str,&str,i64,i64)->Result<Option<String>,String>)->Result<Value,String>{
 let messages=page["messages"].as_array_mut().ok_or("invalid chat page")?;let mut cache:std::collections::HashMap<(String,String,i64,i64),Option<String>>=std::collections::HashMap::new();
 for message in messages {for key in ["sources","found_sources"] {if let Some(items)=message.get_mut(key){if items.is_null(){continue}let items=items.as_array_mut().ok_or("invalid chat sources")?;for source in items {let id=source["id"].as_str().ok_or("invalid source id")?;let field=if source["field"]=="description"{"description"}else{"body"};let start=source["start"].as_i64().filter(|v|*v>=0).ok_or("invalid source start")?;let end=source["end"].as_i64().filter(|v|*v>=start && *v-start<=65536).ok_or("invalid source end")?;let key=(id.to_owned(),field.to_owned(),start,end-start);let current=if let Some(value)=cache.get(&key){value.clone()}else{let value=load(id,field,start,end-start)?;cache.insert(key,value.clone());value};let stale=current.as_deref()!=source["text"].as_str();source["missing"]=json!(current.is_none());source["stale"]=json!(stale);}}}}
 Ok(page)
}
pub(crate) fn enrich_chat_page(db:&Connection,page:Value)->Result<Value,String>{enrich_chat_page_with(page,|id,field,start,len|db.query_row("SELECT substr(CASE WHEN ?2='description' THEN objects.description ELSE COALESCE(search_index.body,'') END,?3+1,?4) FROM objects JOIN search_index ON objects.id=search_index.object_id WHERE objects.id=?1 AND objects.id NOT IN (SELECT id FROM trash)",rusqlite::params![id,field,start,len],|r|r.get(0)).optional().map_err(|e|e.to_string()))}

/// Read each source once, even if it appears in many saved searches.
pub(crate) fn read(db:&Connection)->Result<Vec<Value>,String>{
 let mut stmt=db.prepare("SELECT query,mode,results,created_at,object_ids,scope_known,answer,sources,error,agentic FROM search_history ORDER BY id DESC").map_err(|e|e.to_string())?;
 let mut rows=stmt.query([]).map_err(|e|e.to_string())?;let mut items=Vec::new();
 while let Some(row)=rows.next().map_err(|e|e.to_string())?{
  let raw:String=row.get(2).map_err(|e|e.to_string())?;let scope:Option<String>=row.get(4).map_err(|e|e.to_string())?;let sources:Option<String>=row.get(7).map_err(|e|e.to_string())?;
  let results:Vec<Value>=serde_json::from_str(&raw).map_err(|e|e.to_string())?;
  items.push(json!({"query":row.get::<_,String>(0).map_err(|e|e.to_string())?,"mode":row.get::<_,String>(1).map_err(|e|e.to_string())?,"results":results,"created_at":row.get::<_,f64>(3).map_err(|e|e.to_string())?,"object_ids":scope.map(|v|serde_json::from_str::<Value>(&v)).transpose().map_err(|e|e.to_string())?,"scope_known":row.get::<_,bool>(5).map_err(|e|e.to_string())?,"answer":row.get::<_,Option<String>>(6).map_err(|e|e.to_string())?,"sources":sources.map(|v|serde_json::from_str::<Value>(&v)).transpose().map_err(|e|e.to_string())?,"error":row.get::<_,Option<String>>(8).map_err(|e|e.to_string())?,"agentic":row.get::<_,Option<bool>>(9).map_err(|e|e.to_string())?,"order_exact":true}));
 }
 drop(rows);drop(stmt);
 crate::history::enrich_history_with(items,|id|db.query_row("SELECT objects.title, COALESCE(search_index.body,''),objects.description FROM objects JOIN search_index ON objects.id=search_index.object_id WHERE objects.id=? AND objects.id NOT IN (SELECT id FROM trash)",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(|e|e.to_string()))
}

#[cfg(test)] mod tests {
 use super::*;
 #[test] fn corrupt_history_results_are_errors_not_panics(){
  for entry in [json!({"results":[42]}),json!({"results":[{"id":"a","chunks":[42]}]}),json!({"sources":[42]})] {
   assert!(crate::history::enrich_history_with(vec![entry],|_|Ok(None)).is_err());
  }
 }
 #[test] fn each_source_is_loaded_once_and_stale_results_are_preserved(){
  let (title,text,description)=("Book","ёж📘 text","");let hash=crate::source_hash(title,text,description);
  let matching=json!({"id":"a","title":title,"_source_hash":hash,"chunks":[{"field":"body","start":0,"end":3,"text":"ёж📘"}]});
  let old=json!({"id":"a","title":title,"_source_hash":"old","chunks":[{"field":"body","start":0,"end":3,"text":"ёж📘"}]});
  let missing=json!({"id":"missing","title":"gone","chunks":[{"field":"body","start":0,"end":1,"text":"x"}]});
  let mut calls=std::collections::HashMap::<String,usize>::new();
  let entries=crate::history::enrich_history_with(vec![json!({"results":[matching,old,missing],"sources":[{"id":"a","field":"body","start":0,"end":3,"text":"ёж📘"}]})],|id|{*calls.entry(id.to_string()).or_default()+=1;Ok(if id=="a"{Some((title.into(),text.into(),description.into()))}else{None})}).unwrap();
  assert_eq!(calls.get("a"),Some(&1));assert_eq!(calls.get("missing"),Some(&1));
  assert_eq!(entries[0]["results"][0]["stale"],false);assert_eq!(entries[0]["results"][0]["chunks"][0]["stale"],false);
  assert_eq!(entries[0]["results"][1]["stale"],true);assert_eq!(entries[0]["results"][2]["missing"],true);assert_eq!(entries[0]["sources"][0]["stale"],false);
  assert!(entries[0]["results"][0].get("_source_hash").is_none());
 }
 #[test] fn chat_sources_and_found_sources_track_changes_and_deletion(){let page=json!({"messages":[{"role":"assistant","content":"answer","sources":[{"id":"a","field":"body","start":0,"end":3,"text":"ёж📘"}],"found_sources":[{"id":"a","field":"body","start":0,"end":3,"text":"ёж📘"},{"id":"gone","field":"body","start":0,"end":1,"text":"x"}]}],"next_before":null});let mut calls=0;let checked=super::enrich_chat_page_with(page.clone(),|id,_,_,_|{calls+=1;Ok(if id=="a"{Some("ёж📘".into())}else{None})}).unwrap();assert_eq!(calls,2);assert_eq!(checked["messages"][0]["sources"][0]["stale"],false);assert_eq!(checked["messages"][0]["found_sources"][0]["stale"],false);assert_eq!(checked["messages"][0]["found_sources"][1]["missing"],true);let changed=super::enrich_chat_page_with(page,|id,_,_,_|Ok(if id=="a"{Some("cha".into())}else{None})).unwrap();assert_eq!(changed["messages"][0]["sources"][0]["stale"],true);assert_eq!(changed["messages"][0]["found_sources"][0]["stale"],true);}
}

pub(crate) fn enrich_history_with(mut entries:Vec<Value>,mut load:impl FnMut(&str)->Result<Option<(String,String,String)>,String>)->Result<Vec<Value>,String>{
 // Visit each source once and hold at most one extracted document at a time.
 let mut refs=std::collections::HashMap::<String,Vec<(usize,bool,usize)>>::new();
 for (entry_idx,entry) in entries.iter().enumerate(){
  for (index,result) in entry["results"].as_array().into_iter().flatten().enumerate(){if !result.is_object()||result["chunks"].as_array().is_some_and(|chunks|chunks.iter().any(|chunk|!chunk.is_object())){return Err("invalid history result".into())}refs.entry(result["id"].as_str().unwrap_or("").to_owned()).or_default().push((entry_idx,false,index));}
  for (index,source) in entry["sources"].as_array().into_iter().flatten().enumerate(){if !source.is_object(){return Err("invalid history source".into())}refs.entry(source["id"].as_str().unwrap_or("").to_owned()).or_default().push((entry_idx,true,index));}
 }
 for (id,positions) in refs {
  let current=load(&id)?;let hash=current.as_ref().map(|(title,body,description)|super::source_hash(title,body,description));
  let (body,description)=current.as_ref().map(|(_,body,description)|(body.as_str(),description.as_str())).unwrap_or(("",""));
  let mut body_points=Vec::new();let mut description_points=Vec::new();
  let mut collect=|span:&Value|{let points=if span["field"]=="description"{&mut description_points}else{&mut body_points};for field in ["start","end"]{if let Some(v)=span[field].as_u64().and_then(|v|usize::try_from(v).ok()){points.push(v)}}};
  for &(entry_idx,is_source,index) in &positions {if is_source{collect(&entries[entry_idx]["sources"][index])}else{for chunk in entries[entry_idx]["results"][index]["chunks"].as_array().into_iter().flatten(){collect(chunk)}}}
  let body_offsets=history_offsets(body,body_points);let description_offsets=history_offsets(description,description_points);
  for (entry_idx,is_source,index) in positions {if is_source{
    let source=&mut entries[entry_idx]["sources"][index];let (text,offsets)=if source["field"]=="description"{(description,&description_offsets)}else{(body,&body_offsets)};
    let matches=history_span_matches(text,offsets,source);source["missing"]=json!(current.is_none());source["stale"]=json!(!matches);
   }else{
    let result=&mut entries[entry_idx]["results"][index];let saved=result.get("_source_hash").and_then(Value::as_str);let stale=current.as_ref().is_none_or(|(title,_,_)|saved!=hash.as_deref()||result["title"].as_str()!=Some(title));
    if let Some(object)=result.as_object_mut(){object.remove("_source_hash");object.insert("missing".into(),json!(current.is_none()));object.insert("stale".into(),json!(stale));}
    if let Some(chunks)=result["chunks"].as_array_mut(){for chunk in chunks{let (text,offsets)=if chunk["field"]=="description"{(description,&description_offsets)}else{(body,&body_offsets)};let matches=history_span_matches(text,offsets,chunk);chunk["stale"]=json!(stale||!matches);}}
   }}
 }
 Ok(entries)
}

fn history_offsets(text:&str,mut wanted:Vec<usize>)->std::collections::HashMap<usize,usize>{
 wanted.sort_unstable();wanted.dedup();let mut found=std::collections::HashMap::with_capacity(wanted.len());if wanted.is_empty(){return found}
 let mut next=0;let mut count=0;
 for (i,(byte,_)) in text.char_indices().enumerate(){count=i+1;if wanted[next]==i{found.insert(i,byte);next+=1;if next==wanted.len(){return found}}}
 if next<wanted.len()&&wanted[next]==count{found.insert(count,text.len());}found
}
fn history_span_matches(text:&str,offsets:&std::collections::HashMap<usize,usize>,span:&Value)->bool{
 let (Some(start),Some(end))=(span["start"].as_u64().and_then(|v|usize::try_from(v).ok()),span["end"].as_u64().and_then(|v|usize::try_from(v).ok()))else{return false};
 if start>end{return false}let (Some(&a),Some(&b))=(offsets.get(&start),offsets.get(&end))else{return false};text.get(a..b)==span["text"].as_str()
}
