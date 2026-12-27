use serde_json::Value;

// Tie-break close hybrid hits only. Preserve original scores and all candidates.
pub fn hybrid(query:&str,mut rows:Vec<Value>)->Vec<Value>{
 let terms=|s:&str|s.to_lowercase().split(|c:char|!c.is_alphanumeric()).filter(|w|!w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
 let words=terms(query);
 let historical=|w:&str|matches!(w,"old"|"archive"|"archived"|"deprecated"|"obsolete"|"example"|"demo"|"sample"|"архив"|"пример"|"демо"|"отменено"|"устарело"|"учебный");
 if words.iter().any(|w|historical(w)||w.starts_with("архив")||w.starts_with("устар")||w.starts_with("учеб")||w.starts_with("стар")||w.starts_with("отмен")||w.starts_with("пример")||matches!(w.as_str(),"history"|"examples"|"samples"|"training")){return rows}
 let score=|r:&Value|r["score"].as_f64().unwrap_or_default();
 let mut start=0;
 while start<rows.len(){
  let top=score(&rows[start]);
  let mut end=start+1;
  while end<rows.len()&&(score(&rows[end])-top).abs()<=0.01{end+=1}
  rows[start..end].sort_by_cached_key(|r|{
   let title=terms(r["title"].as_str().unwrap_or(""));
   let heading=r["chunks"][0]["text"].as_str().unwrap_or("").lines().next().filter(|s|s.starts_with('#')).unwrap_or("");
   let flagged=title.iter().chain(terms(heading).iter()).any(|w|historical(w));
   let hits=words.iter().filter(|w|title.contains(w)).count();
   (flagged,std::cmp::Reverse(hits))
  });
  start=end;
 }
 rows
}
