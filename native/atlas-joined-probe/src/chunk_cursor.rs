use std::collections::VecDeque;
use serde_json::{json, Value};

#[derive(Clone)]
struct Line<'a> { text: &'a str, heading: bool, fence: bool, blank: bool, setext: bool, eligible: bool, next_fence: Option<(char, usize)> }
fn line<'a>(text: &'a str, fence: Option<(char,usize)>) -> Line<'a> {
 let end=text.find('\n').map_or(text.len(),|i|i+1);
 let full=&text[..end]; let content=full.strip_suffix('\n').unwrap_or(full).trim_end_matches('\r');
 let indent=content.chars().take_while(|&c|c==' ').count(); let trimmed=&content[indent..];
 let marker=trimmed.chars().next().filter(|c|*c=='`'||*c=='~');
 let count=marker.map_or(0,|m|trimmed.chars().take_while(|&c|c==m).count());
 let remainder=if count>0 {&trimmed[count..]} else {trimmed}; let valid=indent<=3 && count>=3;
 let mut after=fence;
 if let Some((kind,len))=fence {if valid&&marker==Some(kind)&&count>=len&&remainder.trim().is_empty(){after=None;}}
 else if valid && !(marker==Some('`')&&remainder.contains('`')){after=Some((marker.unwrap(),count));}
 let is_fence=fence.is_some()||after.is_some()||indent>=4||content.starts_with('\t');
 let n=trimmed.chars().take_while(|&c|c=='#').count();
 Line{text:full,heading:!is_fence&&indent<=3&&trimmed.starts_with('#')&&n<=6&&trimmed.chars().nth(n).is_some_and(char::is_whitespace),fence:is_fence,blank:!is_fence&&trimmed.trim().is_empty(),setext:!is_fence&&indent<=3&&!trimmed.is_empty()&&trimmed.chars().all(|c|c=='='||c=='-'),eligible:!is_fence&&!trimmed.is_empty(),next_fence:after}
}

pub struct Cursor<'a>{rest:&'a str, current:Option<Line<'a>>, pos:usize, chars:VecDeque<(char,u8)>, previous_blank:bool, start:usize, utf16:usize, target:usize}
impl<'a> Cursor<'a>{
 pub fn new(text:&'a str,target:usize)->Self{Self{rest:text,current:None,pos:0,chars:VecDeque::new(),previous_blank:false,start:0,utf16:0,target:target.clamp(1,1200)}}
 fn fill(&mut self, keep:&impl Fn()->bool)->Result<(),String>{
  while self.chars.len()<=self.target {
   if !keep(){return Err("indexing cancelled".into())}
   if self.current.is_none(){if self.rest.is_empty(){break}self.current=Some(line(self.rest,None));}
   let current=self.current.as_ref().unwrap();
   if self.pos>=current.text.len(){let len=current.text.len();let blank=current.blank;let state=current.next_fence;self.rest=&self.rest[len..];self.current=if self.rest.is_empty(){None}else{Some(line(self.rest,state))};self.previous_blank=blank;self.pos=0;continue}
   let c=current.text[self.pos..].chars().next().unwrap(); let mut flag=if current.fence{2}else{0};
   if self.pos==0 {let next=&self.rest[current.text.len()..];let setext=current.eligible&&!next.is_empty()&&line(next,current.next_fence).setext;if current.heading||setext{flag|=1}if self.previous_blank{flag|=4}}
   self.pos+=c.len_utf8();self.chars.push_back((c,flag));
  }
  Ok(())
 }
 pub fn next(&mut self, keep:impl Fn()->bool)->Result<Option<Value>,String>{
  self.fill(&keep)?;if self.chars.is_empty(){return Ok(None)}
  let limit=self.target.min(self.chars.len());let mut end=limit;
  if self.chars.len()>limit {let floor=self.target/2;let(mut section,mut para,mut sentence,mut space)=(None,None,None,None);for i in floor.max(1)..limit{let(c,f)=self.chars[i];if f&1!=0{section=Some(i)}if f&4!=0{para=Some(i)}if f&2==0&&matches!(self.chars[i-1].0,'.'|'!'|'?')&&c.is_whitespace(){sentence=Some(i+1)}if c.is_whitespace(){space=Some(i+1)}}end=section.or(para).or(sentence).or(space).unwrap_or(limit).min(limit)}
  if end<self.chars.len()&&self.chars[end-1].0=='\r'&&self.chars[end].0=='\n'{end-=1}if end==0{end=2.min(self.chars.len())}
  let mut s=String::new();let begin=self.start;let begin16=self.utf16;for _ in 0..end{let(c,_)=self.chars.pop_front().unwrap();s.push(c);self.utf16+=c.len_utf16();}self.start+=end;
  Ok(Some(json!({"start":begin,"end":self.start,"start_utf16":begin16,"end_utf16":self.utf16,"text":s})))
 }
}
#[cfg(test)] mod tests {use crate::chunk as reference; use super::*;
 #[test] fn compatibility(){let samples=["😀 начало\r\n# Заголовок\r\nтекст. да\n\nподвал","один\nзаголовок\n======\nдва\n\nконец","abc\n```rust\nfoo. bar\n```\n# итог\nтекст","a\r\nb\r\n🦊💻 конец","    код. пробел\n\tдругой? тест\nпосле","\n\nfoo\n---\n\n# x\n~~foo\n~~~\n~~~\n","abc"];for s in samples {for t in 1..=20{let mut c=Cursor::new(s,t);let mut v=vec![];while let Some(x)=c.next(||true).unwrap(){v.push(x)}assert_eq!(v,reference::chunks(s,t),"input {s:?}, target {t}");}}}
 #[test] fn cancellation(){let mut c=Cursor::new("abc",10);assert!(c.next(||false).is_err())}
 #[test] fn randomized_equivalence(){let atoms=["a"," ","\n","\r","#","=","-","`","~","😀","ж","\t",".","!","?","́"];let mut seed=137u64;for _ in 0..2000{let mut s=String::new();for _ in 0..300{seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);s.push_str(atoms[(seed>>32) as usize%atoms.len()]);}let t=1+(seed as usize%100);let mut c=Cursor::new(&s,t);let mut v=vec![];while let Some(x)=c.next(||true).unwrap(){v.push(x)}assert_eq!(v,reference::chunks(&s,t),"input {s:?}, target {t}");}}

}
