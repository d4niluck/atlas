use std::io::{self, Read, Write};

// Write only to a private staging file: on error the output is incomplete.
pub fn replace(mut source: impl Read, output: impl Write, from: usize, to: usize, replacement: &[u8], max_bytes: usize) -> io::Result<usize> {
    if from > to { return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid range")); }
    let replacement_text = std::str::from_utf8(replacement).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut writer = io::BufWriter::new(output);
    let mut buffer = [0u8; 65536];
    let mut pending = Vec::with_capacity(65540);
    let mut position = 0usize;
    let mut bytes_written = 0usize;
    let mut inserted = false;
    let mut write = |bytes: &[u8]| -> io::Result<()> {
        bytes_written = bytes_written.checked_add(bytes.len()).filter(|&n| n <= max_bytes)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "note too large"))?;
        writer.write_all(bytes)
    };
    loop {
        let n = match source.read(&mut buffer) { Err(e) if e.kind() == io::ErrorKind::Interrupted => continue, result => result? };
        pending.extend_from_slice(&buffer[..n]);
        let valid = match std::str::from_utf8(&pending) {
            Ok(_) => pending.len(),
            Err(e) if e.error_len().is_none() && n > 0 => e.valid_up_to(),
            Err(e) => return Err(io::Error::new(io::ErrorKind::InvalidData, e)),
        };
        let text = std::str::from_utf8(&pending[..valid]).expect("validated UTF-8");
        let start = position;
        let count = text.chars().count();
        position = position.checked_add(count).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "note too large"))?;
        let boundary = |target: usize| -> usize {
            if target <= start { 0 } else if target >= position { text.len() }
            else { text.char_indices().nth(target - start).expect("character boundary").0 }
        };
        if start < from { write(&text.as_bytes()[..boundary(from)])?; }
        if !inserted && from >= start && from <= position { write(replacement)?; inserted = true; }
        if position > to { write(&text.as_bytes()[boundary(to)..])?; }
        if n == 0 { break; }
        pending.drain(..valid);
    }
    if to > position { return Err(io::Error::new(io::ErrorKind::InvalidInput,"range exceeds note")); }
    if !inserted { write(replacement)?; }
    drop(write);
    writer.flush()?;
    Ok(position - (to-from) + replacement_text.chars().count())
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test]
 fn replaces_unicode_character_range_without_touching_neighbors(){
  let mut output=Vec::new();
  let result=replace("aПривет😀z".as_bytes(), &mut output, 2, 7, "новое".as_bytes(), 1000).unwrap();
  assert_eq!(String::from_utf8(output).unwrap(),"aПновое😀z");
  assert_eq!(result, 9);
 }
 struct ShortReads<'a>(&'a [u8],usize);
 impl std::io::Read for ShortReads<'_> {
  fn read(&mut self, output:&mut [u8])->std::io::Result<usize>{let n=self.0.len().min(output.len()).min(self.1);output[..n].copy_from_slice(&self.0[..n]);self.0=&self.0[n..];Ok(n)}
 }
 #[test]
 fn range_replacement_handles_arbitrary_utf8_boundaries(){
  let source="a😀Привет𐍈z";let chars:Vec<char>=source.chars().collect();
  for chunk in 1..10 {for from in 0..=chars.len() {for to in from..=chars.len() {
   let mut output=Vec::new();let total=replace(ShortReads(source.as_bytes(),chunk),&mut output,from,to,"€!".as_bytes(),1000).unwrap();
   let expected=chars[..from].iter().collect::<String>()+"€!"+&chars[to..].iter().collect::<String>();
   assert_eq!(std::str::from_utf8(&output).unwrap(),expected);assert_eq!(total,expected.chars().count());
  }}}
 }
 #[test]
 fn large_note_is_processed_without_a_full_input_buffer(){
  use std::io::Read;
  let size=100*1024*1024;
  let reader=std::io::repeat(b'x').take(size as u64);
  let chars=replace(reader,std::io::sink(),size/2,size/2+1,b"y",size).unwrap();
  assert_eq!(chars,size);
 }
 #[test]
 fn rejects_invalid_ranges_and_overflow(){
  for (from,to) in [(3,2),(0,8)] {assert!(replace("abc".as_bytes(), &mut Vec::new(),from,to,b"",100).is_err());}
  assert!(replace("abc".as_bytes(), &mut Vec::new(),1,1,b"abcd",6).is_err());
  assert!(replace("abc".as_bytes(), &mut Vec::new(),0,1,b"\xff",100).is_err());
 }
}
