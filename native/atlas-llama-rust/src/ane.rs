// Private socket pair inherited as stdin/stdout. Only one request may be outstanding.
// A partial reply after cancellation poisons this channel, never the next embedding.
mod assets;
use crate::{clear_model_environment,remaining_search_time};
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child,Command,Stdio};
use std::sync::Mutex;
use std::time::{Duration,Instant};

pub struct Channel(Mutex<Option<UnixStream>>);
const UNAVAILABLE:&str="Не удалось выполнить поиск на ANE. Выберите GPU или CPU в настройках поиска.";

pub fn available(exe:&str)->bool {
    if !cfg!(all(target_os="macos",target_arch="aarch64")) || exe.is_empty(){return false}
    let Some(dir)=Path::new(exe).parent() else{return false};
    static SUPPORTED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    dir.join("atlas-ane").is_file() && dir.join("AtlasANE.mlmodelc/weights/weight.bin").is_file()
        && *SUPPORTED.get_or_init(||Command::new("/usr/bin/sw_vers").arg("-productVersion").output().ok()
         .and_then(|o|String::from_utf8(o.stdout).ok()).and_then(|s|s.split('.').next()?.parse::<u32>().ok()).is_some_and(|v|v>=15))
}

pub fn start(exe:&str,model:&str,warm_search:bool)->Result<(Child,Channel),String>{
    if !available(exe){return Err(UNAVAILABLE.into())}
    let dir=Path::new(exe).parent().ok_or(UNAVAILABLE)?;
    if let Ok((worker,graphs))=assets::resolve(dir,Path::new(model)) {
        if let Ok(result)=spawn(&worker,&graphs,model,warm_search) {return Ok(result)}
    }
    spawn(&dir.join("atlas-ane"),dir,model,warm_search)
}

fn spawn(executable:&Path,dir:&Path,model:&str,warm_search:bool)->Result<(Child,Channel),String>{
    remaining_search_time()?;
    let (parent,worker)=UnixStream::pair().map_err(|e|e.to_string())?;
    let timeout=Some(Duration::from_millis(100));
    parent.set_read_timeout(timeout).map_err(|e|e.to_string())?;
    parent.set_write_timeout(timeout).map_err(|e|e.to_string())?;
    let input=OwnedFd::from(worker.try_clone().map_err(|e|e.to_string())?);
    let mut command=Command::new(executable);
    clear_model_environment(&mut command);
    command.arg(dir).arg(model);
    if warm_search {command.arg("--warm-search");}
    let child=command.stdin(input).stdout(OwnedFd::from(worker))
      .stderr(Stdio::null()).spawn().map_err(|_|UNAVAILABLE.to_owned())?;
    Ok((child,Channel(Mutex::new(Some(parent)))))
}

fn transfer(mut bytes:&mut [u8],end:Instant, keep:&dyn Fn()->bool, mut step:impl FnMut(&mut [u8])->io::Result<usize>)->Result<(),String>{
    while !bytes.is_empty(){
        if !keep() {return Err("indexing cancelled".into())}
        remaining_search_time()?;
        if Instant::now()>=end{return Err(UNAVAILABLE.into())}
        match step(bytes){
            Ok(0)=>return Err(UNAVAILABLE.into()),
            Ok(n)=>bytes=&mut bytes[n..],
            Err(e) if matches!(e.kind(),io::ErrorKind::Interrupted|io::ErrorKind::WouldBlock|io::ErrorKind::TimedOut)=>continue,
            Err(_)=>return Err(UNAVAILABLE.into()),
        }
    }
    Ok(())
}

impl Channel {
 pub fn count(&self,text:&str,keep:&dyn Fn()->bool)->Result<usize,String>{
    if !keep(){return Err("indexing cancelled".into())}
    let mut data=serde_json::to_vec(&serde_json::json!({"count":text})).map_err(|e|e.to_string())?;
    data.push(10);
    let mut state=self.0.lock().map_err(|_|UNAVAILABLE)?;
    let mut stream=state.take().ok_or(UNAVAILABLE)?;
    let end=Instant::now()+Duration::from_secs(120);
    transfer(&mut data,end,keep,|b|stream.write(b))?;
    let mut reply=[0;4];
    transfer(&mut reply,end,keep,|b|stream.read(b))?;
    let count=u32::from_le_bytes(reply) as usize;
    if !(1..=417).contains(&count){return Err(UNAVAILABLE.into())}
    *state=Some(stream);
    Ok(count)
 }
 pub fn broken(&self)->bool {self.0.lock().map_or(true,|s|s.is_none())}
 pub fn encode(&self,text:String)->Result<Vec<f32>,String>{
    self.request(serde_json::to_vec(&text), 1, &||true)?.pop().ok_or_else(||UNAVAILABLE.to_owned())
 }
 pub fn documents(&self,texts:&[String],keep:&dyn Fn()->bool)->Result<Vec<Vec<f32>>,String>{
    if !(1..=4).contains(&texts.len()) {return Err("invalid ANE window".into())}
    self.request(serde_json::to_vec(texts), texts.len(), keep)
 }
 fn request(&self, input:serde_json::Result<Vec<u8>>, count:usize,keep:&dyn Fn()->bool)->Result<Vec<Vec<f32>>,String>{
    let mut data=input.map_err(|e|e.to_string())?;
    if data.len()>4194304 {return Err("Слишком длинный текст для ANE".into())}
    data.push(b'\n');
    let mut state=self.0.lock().map_err(|_|UNAVAILABLE)?;
    let mut stream=state.take().ok_or(UNAVAILABLE)?;
    let deadline=|| Instant::now()+Duration::from_secs(120);
    transfer(&mut data,deadline(),keep,|b|stream.write(b))?;
    let mut vectors=Vec::with_capacity(count);
    for _ in 0..count {
        let end=deadline();
        let mut status=[0];
        transfer(&mut status,end,keep,|b|stream.read(b))?;
        // A length error terminates the remaining inputs on the Swift side.
        if status[0]==1 {
            *state=Some(stream);
            return Err("Текст превышает лимит ANE в 416 токенов".into())
        }
        if status[0]!=0 {return Err(UNAVAILABLE.into())}
        let mut bytes=[0u8;2048];
        transfer(&mut bytes,end,keep,|b|stream.read(b))?;
        let v:Vec<_>=bytes.chunks_exact(4).map(|b|f32::from_le_bytes(b.try_into().unwrap())).collect();
        let norm=v.iter().map(|x|x*x).sum::<f32>();
        if !norm.is_finite()||(norm-1.).abs()>0.001{return Err(UNAVAILABLE.into())}
        vectors.push(v);
    }
    *state=Some(stream);
    Ok(vectors)
 }
}
