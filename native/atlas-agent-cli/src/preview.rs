use serde_json::Value;
pub fn compact(result:&mut Value,query:&str,lexical:bool){
 let Some(rows)=result["results"].as_array_mut()else{return};
 let mut seen=std::collections::HashSet::new();
 let mut previous=None;
 let mut best_hits=0;
 let mut keep=0;
 let terms:Vec<_>=query.split_whitespace().map(str::to_lowercase).take(16).collect();
 rows.retain_mut(|r|{
  if keep==3||!seen.insert(r["id"].clone()){return false}
  if let Some(chunks)=r["chunks"].as_array_mut(){chunks.truncate(1)}
  let score=r["score"].as_f64();
  let text=r["chunks"][0]["text"].as_str().unwrap_or("");
  let lower=text.to_lowercase();
  // For a multi-word lexical query, avoid filling the preview with
  // documents matching only one common word. Keep the full page accessible.
  if lexical {
   let title=r["title"].as_str().unwrap_or("").to_lowercase();
   let hits=terms.iter().filter(|s|s.chars().count()>=3).filter(|s|{
    let prefix=s.chars().take(4).collect::<String>();
    title.contains(&prefix)||lower.contains(&prefix)
   }).count();
   if best_hits>=2&&hits<2{return false}
   best_hits=best_hits.max(hits);
  }
  let pos=terms.iter().filter(|s|s.chars().count()>=3).filter_map(|s|lower.find(s)).min();
  if let (Some(a),Some(b))=(previous,score){
   if a-b>0.055&&pos.is_none(){return false}
  }
  previous=score;
  keep+=1;
  if text.chars().count()>480{
   let from=pos.map(|p|lower[..p].chars().count().saturating_sub(120)).unwrap_or(0).min(text.chars().count()-480);
   let snippet:String=text.chars().skip(from).take(480).collect();
   r["chunks"][0]["text"]=Value::String(format!("{}{}{}",if from>0{"…"}else{""},snippet,if from+480<text.chars().count(){"…"}else{""}));
  }
  true
 });
}
