//! Bounded-memory reading of UTF-8 note blocks from an encrypted vault.
use rusqlite::Connection;

#[cfg(test)]
pub(crate) fn page(db:&Connection,id:&str,offset:usize,limit:usize)->Result<(String,usize),String>{let (text,total,_)=page_context(db,id,offset,limit)?;Ok((text,total))}
pub(crate) fn page_context(db:&Connection,id:&str,offset:usize,limit:usize)->Result<(String,usize,serde_json::Value),String>{
 let mut context=atlas_native_storage_contract::markdown_context::Scanner::new(offset);
 let mut stmt=db.prepare("SELECT data FROM blocks WHERE id=?1 ORDER BY n").map_err(|e|e.to_string())?;
 let mut rows=stmt.query([id]).map_err(|e|e.to_string())?;
 let mut pending=Vec::<u8>::new();let mut result=String::new();let mut total=0usize;
 while let Some(row)=rows.next().map_err(|e|e.to_string())?{
  let bytes:Vec<u8>=row.get(0).map_err(|e|e.to_string())?;pending.extend_from_slice(&bytes);
  let end=match std::str::from_utf8(&pending){Ok(_)=>pending.len(),Err(e) if e.error_len().is_none()=>e.valid_up_to(),Err(_)=>return Err("Неверный формат заметки".into())};
  let text=std::str::from_utf8(&pending[..end]).map_err(|_|"Неверный формат заметки")?;
  context.push(text);
  let count=text.chars().count();let local_start=offset.saturating_sub(total).min(count);let local_end=offset.saturating_add(limit).saturating_sub(total).min(count);
  if local_start<local_end{result.extend(text.chars().skip(local_start).take(local_end-local_start));}
  total=total.checked_add(count).ok_or("Некорректный размер заметки")?;pending.drain(..end);
 }
 if !pending.is_empty(){return Err("Неверный формат заметки".into())}Ok((result,total,context.finish()))
}
#[cfg(test)] mod tests {
 use super::*;
 #[test] fn utf8_boundaries_and_out_of_range(){let db=Connection::open_in_memory().unwrap();db.execute_batch("CREATE TABLE blocks(id TEXT,n INTEGER,data BLOB)").unwrap();let text="Привет😀мир";for(i,chunk)in text.as_bytes().chunks(3).enumerate(){db.execute("INSERT INTO blocks VALUES('id',?,?)",rusqlite::params![i as i64,chunk]).unwrap();}assert_eq!(page(&db,"id",3,5).unwrap(),("вет😀м".into(),10));assert_eq!(page(&db,"id",999,3).unwrap(),("".into(),10));}
 #[test] fn rejects_truncated_utf8(){let db=Connection::open_in_memory().unwrap();db.execute_batch("CREATE TABLE blocks(id TEXT,n INTEGER,data BLOB); INSERT INTO blocks VALUES('id',0,x'F09F');").unwrap();assert!(page(&db,"id",0,10).is_err());}
}
