//! Bounded Markdown heading index, with offsets measured in Unicode characters.
use serde_json::{json,Value};

pub struct Scanner {line:String, chars:usize, start:usize, fence:Option<(char,usize)>, comment:bool, previous:Option<(String,usize,bool)>, headings:Vec<Value>, truncated:bool, long:bool, long_fence_close:bool, long_tail:String}
impl Scanner {
 pub fn new()->Self{Self{line:String::new(),chars:0,start:0,fence:None,comment:false,previous:None,headings:Vec::new(),truncated:false,long:false,long_fence_close:false,long_tail:String::new()}}
 pub fn push(&mut self,text:&str){for c in text.chars(){self.chars+=1;if c=='\n'{self.end_line();self.start=self.chars}else if !self.long{if self.line.len()+c.len_utf8()<=8192{self.line.push(c)}else{self.long=true;let indent=self.line.bytes().take_while(|b|*b==b' ').count();let line=self.line.trim_start_matches(' ');if let Some((marker,min))=self.fence{let n=line.chars().take_while(|v|*v==marker).count();self.long_fence_close=indent<=3&&n>=min&&line[n..].trim().is_empty();}else{if self.comment||line.starts_with('#')||line.starts_with("```")||line.starts_with("~~~")||line.contains("<!--")||line.contains("-->"){self.truncated=true}self.long_tail=self.line.chars().rev().take(3).collect::<String>().chars().rev().collect()}self.long_char(c)}}else{self.long_char(c)}}}
 fn long_char(&mut self,c:char){if let Some((marker,_))=self.fence{if self.long_fence_close&&c==marker{self.truncated=true}if !c.is_ascii_whitespace(){self.long_fence_close=false}}else{self.long_tail.push(c);if self.long_tail.contains("<!--")||self.long_tail.contains("-->"){self.truncated=true}while self.long_tail.chars().count()>4{let n=self.long_tail.chars().next().unwrap().len_utf8();self.long_tail.drain(..n);}}}

 fn heading(&mut self,title:&str,level:usize,offset:usize){if title.is_empty(){return}if self.headings.len()>=1000||title.len()>512{self.truncated=true;return}self.headings.push(json!({"title":title,"level":level,"offset":offset}));}
 fn end_line(&mut self){
  if self.long{if self.fence.is_some(){if self.long_fence_close{self.fence=None}self.previous=None}else{self.previous=Some((String::new(),self.start,true))}self.line.clear();self.long=false;self.long_fence_close=false;self.long_tail.clear();return}
  let line=self.line.trim_end_matches('\r').to_owned();let spaces=line.bytes().take_while(|c|*c==b' ').count();if spaces>3{self.previous=None;self.line.clear();return}let text=&line[spaces..];
  if !self.comment{if let Some(c @ ('`'|'~'))=text.chars().next(){let n=text.chars().take_while(|v|*v==c).count();if n>=3{if let Some((open,len))=self.fence{if c==open&&n>=len&&text[n..].trim().is_empty(){self.fence=None}}else{self.fence=Some((c,n))}self.previous=None;self.line.clear();return}}}
  if self.fence.is_some(){self.previous=None;self.line.clear();return}
  let was_comment=self.comment;let mut tail=text;let mut visible=String::new();loop{if self.comment{if let Some(pos)=tail.find("-->"){self.comment=false;tail=&tail[pos+3..]}else{break}}else if let Some(pos)=tail.find("<!--"){visible.push_str(&tail[..pos]);self.comment=true;tail=&tail[pos+4..]}else{visible.push_str(tail);break}}
  if was_comment{self.previous=None;self.line.clear();return}let text=visible.as_str();
  let level=text.bytes().take_while(|b|*b==b'#').count();if (1..=6).contains(&level)&&(text.len()==level||text.as_bytes().get(level).is_some_and(|b|b.is_ascii_whitespace())){let mut title=text[level..].trim();let trimmed=title.trim_end_matches('#');if trimmed.len()!=title.len()&&trimmed.ends_with(char::is_whitespace){title=trimmed.trim_end()}self.heading(title,level,self.start);self.previous=None;self.line.clear();return}
  let trimmed=text.trim();let underline=if !trimmed.is_empty()&&trimmed.bytes().all(|c|c==b'='){Some(1)}else if !trimmed.is_empty()&&trimmed.bytes().all(|c|c==b'-'){Some(2)}else{None};if let Some(level)=underline{if let Some((title,offset,too_long))=self.previous.take(){if too_long{self.truncated=true}else{self.heading(&title,level,offset)}self.line.clear();return}}
  if trimmed.is_empty()||trimmed.starts_with(['#','>','-','*','+']){self.previous=None}else if let Some((title,_,too_long))=&mut self.previous{if title.len()+trimmed.len()+1>512{*too_long=true}else{title.push(' ');title.push_str(trimmed)}}else{self.previous=Some((trimmed.chars().take(512).collect(),self.start,trimmed.len()>512))}self.line.clear();
 }
 pub fn finish(mut self)->Value{if !self.line.is_empty()||self.long{self.end_line()}json!({"headings":self.headings,"total_chars":self.chars,"truncated":self.truncated})}
}
pub fn scan_reader(mut input:impl std::io::Read)->std::io::Result<Value>{
 let mut scanner=Scanner::new();let mut pending=Vec::with_capacity(65540);let mut buffer=[0;65536];
 loop{let n=input.read(&mut buffer)?;pending.extend_from_slice(&buffer[..n]);let end=match std::str::from_utf8(&pending){Ok(_)=>pending.len(),Err(e) if e.error_len().is_none()&&n>0=>e.valid_up_to(),Err(e)=>return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,e))};scanner.push(std::str::from_utf8(&pending[..end]).expect("valid UTF-8"));pending.drain(..end);if n==0{break}}Ok(scanner.finish())
}
