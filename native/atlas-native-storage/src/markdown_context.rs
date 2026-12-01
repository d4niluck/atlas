//! Conservative Markdown block state at a character boundary in a UTF-8 stream.
//! Ambiguous constructs return `unknown`, so clients can show source text.
use serde_json::{json,Value};

#[derive(Clone,Debug)]
enum Block { Plain, Fence{opener:String,marker:char,width:usize}, Math, Table{header:String,delimiter:String}, Complex{blank:bool}, Unknown }

pub struct Scanner {target:usize,position:usize,line:String,state:Block,previous:Option<String>,answer:Option<Value>}
impl Scanner {
 pub fn new(target:usize)->Self{Self{target,position:0,line:String::new(),state:Block::Plain,previous:None,answer:None}}
 pub fn push(&mut self,text:&str){for c in text.chars(){if self.answer.is_some(){return}if self.position==self.target{self.capture();return}if self.line.len()>=65536{self.state=Block::Unknown;self.line.clear()}if c=='\n'{let line=std::mem::take(&mut self.line);self.line_end(&line)}else if c!='\r'{self.line.push(c)}self.position+=1;}}
 pub fn finish(mut self)->Value{if self.answer.is_none()&&self.position==self.target{self.capture()}self.answer.unwrap_or_else(||json!({"kind":"unknown"}))}
 fn capture(&mut self){if !self.line.is_empty(){self.answer=Some(json!({"kind":"unknown"}));return}self.answer=Some(match &self.state{Block::Plain=>json!({"kind":"plain","previous":self.previous}),Block::Fence{opener,..}=>json!({"kind":"fence","opener":opener}),Block::Math=>json!({"kind":"math"}),Block::Table{header,delimiter}=>json!({"kind":"table","header":header,"delimiter":delimiter}),Block::Complex{..}|Block::Unknown=>json!({"kind":"unknown"})});}
 fn line_end(&mut self,line:&str){
  if matches!(self.state,Block::Unknown){return}
  if let Block::Complex{blank}=&mut self.state {if *blank&&!line.trim().is_empty()&&!line.starts_with(char::is_whitespace)&&!line.starts_with('>')&&!is_list(line){self.state=Block::Plain;self.previous=None;self.line_end(line);return}*blank=line.trim().is_empty();return}
  if let Block::Fence{marker,width,..}=&self.state {if fence(line).is_some_and(|(m,n,tail)|m==*marker&&n>=*width&&tail.trim().is_empty()){self.state=Block::Plain}return}
  if matches!(self.state,Block::Math){if line.trim()=="$$"{self.state=Block::Plain}return}
  if line.trim_start().starts_with('>')||is_list(line){self.state=Block::Complex{blank:false};return}if line.trim_start().starts_with('<')||(!line.trim().is_empty()&&line.starts_with("    ")){self.state=Block::Unknown;return}
  if let Some((marker,width,_))=fence(line){self.state=Block::Fence{opener:line.to_owned(),marker,width};self.previous=None;return}
  if line.trim()=="$$"{self.state=Block::Math;self.previous=None;return}
  if line.contains("$$") {self.state=Block::Unknown;return}
  if matches!(self.state,Block::Table{..}){if line.contains('|')&&!line.trim().is_empty(){return}self.state=Block::Plain;}
  if is_delimiter(line){if let Some(header)=self.previous.take(){self.state=Block::Table{header,delimiter:line.to_owned()};return}else{self.state=Block::Unknown;return}}
  self.previous=if line.contains('|')&&!line.trim().is_empty(){Some(line.to_owned())}else{None};
 }
}
fn fence(line:&str)->Option<(char,usize,&str)>{let indent=line.bytes().take_while(|&b|b==b' ').count();if indent>3{return None}let rest=&line[indent..];let m=rest.chars().next()?;if m!='`'&&m!='~'{return None}let n=rest.chars().take_while(|&c|c==m).count();if n<3{return None}Some((m,n,&rest[n..]))}
fn is_list(line:&str)->bool{let s=line.trim_start();if s.len()!=line.len()&&line.len()-s.len()>3{return false}let bytes=s.as_bytes();if bytes.len()>1&&matches!(bytes[0],b'-'|b'+'|b'*')&&bytes[1].is_ascii_whitespace(){return true}let n=bytes.iter().take_while(|b|b.is_ascii_digit()).count();n>0&&n<=9&&bytes.get(n).is_some_and(|c|*c==b'.'||*c==b')')&&bytes.get(n+1).is_some_and(|c|c.is_ascii_whitespace())}
fn is_delimiter(line:&str)->bool{let s=line.trim().trim_matches('|');if !s.contains('-'){return false}let cells:Vec<_>=s.split('|').collect();!cells.is_empty()&&cells.iter().all(|cell|{let v=cell.trim().trim_matches(':');v.len()>=3&&v.bytes().all(|b|b==b'-')})}

#[cfg(test)] mod tests {use super::*;
 fn context(s:&str,at:usize)->Value{let mut p=Scanner::new(at);for c in s.chars(){p.push(&c.to_string())}p.finish()}
 #[test] fn fenced_blocks_math_and_tables(){for (s,pos,kind) in [("```python\nprint(1)\n```\n",10,"fence"),("$$\nx^2\n$$\n",3,"math"),("|a|b|\n|---|---|\n|1|2|\n",16,"table")]{assert_eq!(context(s,pos)["kind"],kind)} }
 #[test] fn uncertain_line_and_list_are_not_guessed(){assert_eq!(context("alpha\nbeta\n",2)["kind"],"unknown");assert_eq!(context("- list\n\nmore\n",8)["kind"],"unknown")}
 #[test] fn list_and_quote_recover_at_top_level_heading(){for s in ["- item\n\n# Next\nbody\n","> quote\n\n# Next\nbody\n"]{let offset=s.chars().position(|c|c=='b').unwrap();assert_eq!(context(s,offset)["kind"],"plain");}let s="- item\n\nParagraph\nnext\n";let offset=s.chars().position(|c|c=='n').unwrap();assert_eq!(context(s,offset)["kind"],"plain");assert_eq!(context("<div>\n\n# Not a real heading\nbody\n",28)["kind"],"unknown");}
 #[test] fn arbitrary_unicode_offsets(){let s="😀\n```\nтекст\n```\n";assert_eq!(context(s,6)["kind"],"fence");}
}
