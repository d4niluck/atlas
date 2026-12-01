use std::io::{self, Read};

// Scan once to preserve the total character count while keeping only one page.
#[cfg(test)]
pub(crate) fn read_note_page(reader:impl Read,offset:usize,limit:usize)->io::Result<(String,usize)>{let (text,total,_)=read_note_page_context(reader,offset,limit)?;Ok((text,total))}
pub(crate) fn read_note_page_context(mut reader:impl Read,offset:usize,limit:usize)->io::Result<(String,usize,serde_json::Value)>{
    let mut context=crate::markdown_context::Scanner::new(offset);
    let mut bytes=Vec::with_capacity(65540);
    let mut block=[0u8;65536];
    let mut text=String::new();
    let mut total=0usize;
    let end=offset.saturating_add(limit);
    loop {
        let n=match reader.read(&mut block){Err(error) if error.kind()==io::ErrorKind::Interrupted=>continue,result=>result?};
        bytes.extend_from_slice(&block[..n]);
        let valid=match std::str::from_utf8(&bytes) {
            Ok(_)=>bytes.len(),
            Err(error) if error.error_len().is_none()&&n>0=>error.valid_up_to(),
            Err(error)=>return Err(io::Error::new(io::ErrorKind::InvalidData,error)),
        };
        let chunk=std::str::from_utf8(&bytes[..valid]).expect("validated UTF-8 prefix");
        context.push(chunk);
        for character in chunk.chars(){if total>=offset&&total<end{text.push(character)}total+=1;}
        if n==0{return Ok((text,total,context.finish()))}
        bytes.drain(..valid);
    }
}

#[cfg(test)]
mod tests {
    use super::read_note_page;
    use std::io::{self, Read};
    struct Chunked<'a>{bytes:&'a [u8],chunk:usize}
    impl Read for Chunked<'_>{fn read(&mut self,buf:&mut [u8])->io::Result<usize>{let n=self.bytes.len().min(self.chunk).min(buf.len());buf[..n].copy_from_slice(&self.bytes[..n]);self.bytes=&self.bytes[n..];Ok(n)}}
    #[test]
    fn pages_preserve_codepoint_offsets_across_all_utf8_boundaries(){
        let input="aПривет😀𐍈\n尾z";let chars:Vec<char>=input.chars().collect();
        for chunk in 1..=9 {for offset in 0..=chars.len()+1 {for limit in 1..=5 {
            let (page,total)=read_note_page(Chunked{bytes:input.as_bytes(),chunk},offset,limit).unwrap();
            assert_eq!(page,chars.iter().skip(offset).take(limit).collect::<String>());assert_eq!(total,chars.len());
        }}}
    }
    #[test]
    fn rejects_invalid_utf8_anywhere_in_file(){
        for bytes in [&b"ok\xff"[..],&b"ok\xf0\x9f"[..],&b"\xf0\x28\x8c\xbc"[..]] {for chunk in 1..=5 {assert!(read_note_page(Chunked{bytes,chunk},0,1).is_err());}}
    }
    #[test]
    fn page_near_end_of_large_note_preserves_total(){
        let content="x".repeat(3_000_000)+"🙂end";let offset=3_000_000;let (page,total)=read_note_page(content.as_bytes(),offset,2).unwrap();assert_eq!(page,"🙂e");assert_eq!(total,3_000_004);
    }
}
