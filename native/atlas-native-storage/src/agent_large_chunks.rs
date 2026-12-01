//! Bounded-memory lexical chunking for UTF-8 note streams.
use std::io::{self, Read};

/// Emits character offsets and contiguous chunks. Normal text follows the
/// existing 400-character word-boundary contract, including uninterrupted words.
/// A single long word is retained in memory to preserve exact FTS semantics.
pub fn lexical_chunks<R:Read>(mut input:R, mut emit:impl FnMut(usize,&str)->io::Result<()>) -> io::Result<()> {
 let mut pending=Vec::with_capacity(65540);let mut bytes=[0u8;65536];let mut chunk=String::new();let mut count=0usize;let mut start=0usize;let mut last_break:Option<(usize,usize)>=None;let mut last_word=false;
 loop {
  let n=input.read(&mut bytes)?;if n>0{pending.extend_from_slice(&bytes[..n]);}
  let valid=match std::str::from_utf8(&pending){Ok(_)=>pending.len(),Err(e)=>{if e.error_len().is_some(){return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid UTF-8"))}if n==0{return Err(io::Error::new(io::ErrorKind::InvalidData,"incomplete UTF-8"))}e.valid_up_to()}};
  let text=std::str::from_utf8(&pending[..valid]).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"invalid UTF-8"))?;
  for c in text.chars(){let word=c.is_alphanumeric()||c=='_';
   if count>=400 {if count==400&&last_word&&word {if let Some((byte_end,char_end))=last_break {emit(start,&chunk[..byte_end])?;start+=char_end;chunk.drain(..byte_end);count-=char_end;last_break=None;}}else if count==400||!word {emit(start,&chunk)?;start+=count;chunk.clear();count=0;last_break=None;}}
   chunk.push(c);count+=1;last_word=word;if !word{last_break=Some((chunk.len(),count));}
  }
  pending.drain(..valid);if n==0{break}
 }
 if !chunk.is_empty(){emit(start,&chunk)?}Ok(())
}

#[cfg(test)] mod tests {
 use super::*;
 fn run(bytes:&[u8])->io::Result<Vec<(usize,String)>>{let mut out=Vec::new();lexical_chunks(bytes,|offset,text|{out.push((offset,text.to_owned()));Ok(())})?;Ok(out)}
 #[test] fn same_as_normal_chunker_for_structured_unicode(){let input=format!("{}\r\n# Заголовок 🦊\n{} {}", "слово ".repeat(220),"a".repeat(600),"конец");let expected=super::super::chunks(&input).map(|(offset,text)|(offset,text.to_owned())).collect::<Vec<_>>();assert_eq!(run(input.as_bytes()).unwrap(),expected);}
 #[test] fn preserves_reference_boundaries_for_normal_words(){for n in 0..810 {let input=format!("{} {}!{}", "ж".repeat(n), "a".repeat((n*7)%810), " z".repeat((n*13)%210));let expected=super::super::chunks(&input).map(|(offset,text)|(offset,text.to_owned())).collect::<Vec<_>>();assert_eq!(run(input.as_bytes()).unwrap(),expected,"n={n}");}}
 #[test] fn streams_across_read_boundaries_and_limits_long_words(){struct Small<'a>(&'a [u8]);impl Read for Small<'_>{fn read(&mut self,out:&mut[u8])->io::Result<usize>{let n=self.0.len().min(out.len()).min(7);out[..n].copy_from_slice(&self.0[..n]);self.0=&self.0[n..];Ok(n)}}let input=format!("{}! 🦊 конец", "ж".repeat(3000));let mut parts=Vec::new();lexical_chunks(Small(input.as_bytes()),|offset,text|{parts.push((offset,text.to_owned()));Ok(())}).unwrap();assert_eq!(parts.iter().map(|(_,s)|s.as_str()).collect::<String>(),input);assert!(parts.iter().any(|(_,s)|s.chars().count()>=3000));let mut offset=0;for (start,text) in parts{assert_eq!(start,offset);offset+=text.chars().count();}}
 #[test] fn phrase_and_long_token_boundaries_are_explicit(){
  let db=rusqlite::Connection::open_in_memory().unwrap();db.execute_batch("CREATE TABLE objects(id TEXT,title TEXT);CREATE TABLE trash(id TEXT);CREATE VIRTUAL TABLE search_index USING fts5(body);CREATE VIRTUAL TABLE search_chunks USING fts5(object_id UNINDEXED,start UNINDEXED,field UNINDEXED,content);INSERT INTO objects VALUES('n','note');").unwrap();
  let token="z".repeat(1200);let input=format!("{}alpha beta {}", "w ".repeat(197),token);db.execute("INSERT INTO search_index VALUES(?1)",[&input]).unwrap();lexical_chunks(input.as_bytes(),|offset,part|{db.execute("INSERT INTO search_chunks VALUES('n',?1,'body',?2)",rusqlite::params![offset as i64,part]).unwrap();Ok(())}).unwrap();
  let phrase:i64=db.query_row("SELECT count(*) FROM search_index WHERE search_index MATCH ?1",["\"alpha beta\""],|r|r.get(0)).unwrap();assert_eq!(phrase,1);let chunk_phrase:i64=db.query_row("SELECT count(*) FROM search_chunks WHERE search_chunks MATCH ?1",["\"alpha beta\""],|r|r.get(0)).unwrap();assert_eq!(chunk_phrase,0);
  assert!(!super::super::search::lexical(&db,&token,None,10).unwrap().is_empty());
  let prefix="z".repeat(1000);let original:i64=db.query_row("SELECT count(*) FROM search_index WHERE search_index MATCH ?1",[&prefix],|r|r.get(0)).unwrap();assert_eq!(original,0);assert!(super::super::search::lexical(&db,&prefix,None,10).unwrap().is_empty());
 }
 #[test] fn extremely_long_word_roundtrips(){let input="z".repeat(1_000_001);let parts=run(input.as_bytes()).unwrap();assert_eq!(parts.len(),1);assert_eq!(parts[0].1,input);}
 #[test] fn long_unicode_words_do_not_match_truncated_queries(){
  for unit in ["a","é","İ","ß","Ａ","𐐀","β","ü","K","ᾼ","Ⅷ","①"] {
   let db=rusqlite::Connection::open_in_memory().unwrap();db.execute_batch("CREATE VIRTUAL TABLE original USING fts5(content); CREATE VIRTUAL TABLE chunked USING fts5(content);").unwrap();let word=unit.repeat(9001);db.execute("INSERT INTO original VALUES(?1)",[&word]).unwrap();lexical_chunks(word.as_bytes(),|_,part|{db.execute("INSERT INTO chunked VALUES(?1)",[part]).unwrap();Ok(())}).unwrap();
   for n in [1,10,100,300,500,1000] {let q=unit.repeat(n);if q.len()>1000{continue}let original:i64=db.query_row("SELECT count(*) FROM original WHERE original MATCH ?1",[&q],|r|r.get(0)).unwrap();let chunks:i64=db.query_row("SELECT count(*) FROM chunked WHERE chunked MATCH ?1",[&q],|r|r.get(0)).unwrap();assert_eq!(original>0,chunks>0,"unit={unit:?} n={n}");}
  }
 }
 #[test] fn mixed_unicode_token_boundaries_match_original(){
  for unit in ["é","İ","ß","Ａ","𐐀","β","ü","K","ᾼ","Ⅷ","①","ᦰ"] {let db=rusqlite::Connection::open_in_memory().unwrap();db.execute_batch("CREATE VIRTUAL TABLE original USING fts5(content); CREATE VIRTUAL TABLE chunked USING fts5(content);").unwrap();let word=format!("{}{}{}","z".repeat(1500),unit,"z".repeat(7000));db.execute("INSERT INTO original VALUES(?1)",[&word]).unwrap();lexical_chunks(word.as_bytes(),|_,part|{db.execute("INSERT INTO chunked VALUES(?1)",[part]).unwrap();Ok(())}).unwrap();for n in [1,499,500,999,1000]{let q="z".repeat(n);let a:i64=db.query_row("SELECT count(*) FROM original WHERE original MATCH ?1",[&q],|r|r.get(0)).unwrap();let b:i64=db.query_row("SELECT count(*) FROM chunked WHERE chunked MATCH ?1",[&q],|r|r.get(0)).unwrap();assert_eq!(a>0,b>0,"unit={unit:?}, n={n}");}}
 }
 #[test] fn invalid_and_truncated_utf8_are_rejected(){for value in [&[0xff][..],&[0xf0,0x9f,0xa6][..]]{assert_eq!(run(value).unwrap_err().kind(),io::ErrorKind::InvalidData);}}
}
