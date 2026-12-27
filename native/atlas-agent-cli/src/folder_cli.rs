use super::*;

pub fn resolve(input:&str,key:&str)->Result<(String,String),String>{
 if !matches!(input,"."|"..")&&!input.starts_with("./")&&!input.starts_with("../")&&!input.starts_with('/'){
  return Ok((resolve_workspace(input,key)?,String::new()))
 }
 let path=std::path::Path::new(input).canonicalize().map_err(|_|"Путь недоступен")?;
 let (status,v)=request("GET","/api/agent/workspaces",None,key,Duration::from_secs(30))?;
 if status!=200{return Err(agent_error(status,&v))}
 let mut choices=Vec::new();
 for entry in v["workspaces"].as_array().ok_or("Недоступен список пространств")?{
  if let (Some(dir),Some(id))=(entry["directory"].as_str(),entry["id"].as_str()){
   if let Ok(rel)=path.strip_prefix(dir){
    choices.push((dir.len(),id.to_owned(),rel.to_str().ok_or("Неподдерживаемое имя")?.to_owned()));
   }
  }
 }
 let (_,id,rel)=choices.into_iter().max().ok_or("Подключите папку в Atlas и разрешите этому ключу чтение.")?;
 Ok((id,rel))
}
pub fn scope(key:&str,wid:&str,sub:&str,paths:&[String],command:&str,wait:bool,json_output:bool,offset:usize,limit:usize)->Result<Option<Vec<String>>,String>{
 let mut filters=Vec::new();
 for p in paths{
  if p.is_empty()||p.starts_with('/')||p.split('/').any(|s|s==".."){return Err("Укажите относительный путь внутри папки".into())}
  filters.push([sub,p.trim_start_matches("./").trim_end_matches('/')].into_iter().filter(|s|!s.is_empty()).collect::<Vec<_>>().join("/"));
 }
 if filters.is_empty(){filters.push(sub.to_owned())}
 let start=std::time::Instant::now();
 let mut first=true;
 let data=loop{
  let action=if !first&&command=="index"{"status"}else{command};
  let body=json!({"filters":filters,"command":action,"offset":offset,"limit":limit}).to_string();
  let send=||request("POST",&format!("/api/agent/{wid}/folder"),Some(body.clone()),key,Duration::from_secs(30));
  let (status,v)=if action=="index"{send()?}else{search_retry::query(wait,send)?};
  if status!=200{return Err(agent_error(status,&v))}
  first=false;
  if v["offline"]==true{return Err("Папка недоступна".into())}
  if v["busy"]!=true||!wait{break v}
  if start.elapsed()>Duration::from_secs(120){return Err("Индексация продолжается".into())}
  std::thread::sleep(Duration::from_secs(1));
 };
 let label=if data["busy"]==true{"indexing"}else{"ready"};
 if command=="status"||command=="tree"||command=="index"{
  if json_output{println!("{data}")}
  else{
   println!("{} · файлов {}",label,data["files"]);
   if let Some(rows)=data["entries"].as_array(){
    for row in rows{
     let name=row["name"].as_str().unwrap_or("");
     if let Some(id)=row["id"].as_str(){println!("{name}  [{id}]")}else{println!("{name}  {}",row["count"])}
    }
    if data["total"].as_u64().unwrap_or(0) as usize>offset+limit{println!("Далее: --offset {}",offset+limit)}
   }
  }
  return Ok(None)
 }
 if filters.len()==1&&filters[0].is_empty(){return Ok(None)}
 let ids=data["ids"].as_array().ok_or("Уточните --in, в области больше 2400 файлов")?;
 if ids.is_empty(){return Err("В выбранной области нет проиндексированных файлов".into())}
 Ok(Some(ids.iter().map(|id|id.as_str().unwrap().to_owned()).collect()))
}
