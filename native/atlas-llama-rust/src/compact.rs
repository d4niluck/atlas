use super::{ane::Channel, normalize, prompt};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const LIMIT: usize = 416;

// Exclude only the encoded bytes of explicitly typed inline images.
// Offsets in both coordinate systems refer to the unchanged source.
fn images(text: &str, keep: &dyn Fn()->bool) -> Result<Vec<(usize,usize)>,String> {
    let mut ranges=Vec::new();
    for (at,_) in text.match_indices("data:image/") {
        if !keep(){return Err("indexing cancelled".into())}
        let suffix=&text[at+11..];
        let (png,b)=if let Some(b)=suffix.strip_prefix("png;base64,"){(true,b)}
            else if let Some(b)=suffix.strip_prefix("webp;base64,"){(false,b)}
            else {continue};
        let n=b.bytes().take_while(|c|c.is_ascii_alphanumeric() || matches!(c,b'+'|b'/'|b'=')).count();
        if n<4096 || b.as_bytes().get(n).is_some_and(|c| !c.is_ascii_whitespace() && !matches!(c,b')'|b'"'|b'\'')){continue}
        let Ok(raw)=STANDARD.decode(&b[..n]) else {continue};
        let valid=if png {raw.starts_with(b"\x89PNG\r\n\x1a\n") && raw.ends_with(b"IEND\xaeB\x60\x82")}
        else {raw.starts_with(b"RIFF") && raw.get(8..12)==Some(b"WEBP") && u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize+8==raw.len()};
        if valid {let start=text.len()-b.len();ranges.push((start,start+n));}
    }
    Ok(ranges)
}

fn next(ch:&Channel,s:&str,query:bool,keep:&dyn Fn()->bool)->Result<usize,String>{
    let offsets:Vec<_>=s.char_indices().map(|(i,c)|i+c.len_utf8()).take(2400).collect();
    let fits=|n:usize| ch.count(&prompt(&s[..offsets[n-1]],query),keep).map(|v|v<=LIMIT);
    let mut hi=offsets.len();
    if offsets[hi-1]==s.len() && fits(hi)? {return Ok(s.len())}
    let mut lo=0;
    while lo<hi {
        let mid=(lo+hi+1)/2;
        if fits(mid)? {lo=mid} else {hi=mid-1}
    }
    if lo==0{return Err("Не удалось разбить текст для ANE".into())}
    let mut choices=[0;4];
    let mut prev=' ';
    for (i,c) in s[..offsets[lo-1]].chars().enumerate(){
        let n=i+1;
        if c=='\n' && prev=='\n' {choices[0]=n}
        if ".!?。！？".contains(c) && s[offsets[i]..].starts_with(char::is_whitespace){choices[1]=n}
        if c=='\n' {choices[2]=n}
        if c.is_whitespace(){choices[3]=n}
        prev=c;
    }
    for (n,pct) in choices.into_iter().zip([70,70,80,88]){
        if n*100>=lo*pct && fits(n)? {return Ok(offsets[n-1])}
    }
    Ok(offsets[lo-1])
}

pub(super) fn chunks(ch:&Channel,s:&str,keep:&dyn Fn()->bool)->Result<Vec<Value>,String>{
    let mut rows=Vec::new();
    let (mut pos,mut start,mut utf)=(0,0usize,0usize);
    for (end,after) in images(s,keep)?.into_iter().chain([(s.len(),s.len())]){
        while pos<end {
            let z=pos+next(ch,&s[pos..end],false,keep)?;
            let piece=&s[pos..z];
            let finish=start+piece.chars().count();
            let utf_end=utf+piece.encode_utf16().count();
            rows.push(json!({"text":piece,"start":start,"end":finish,"start_utf16":utf,"end_utf16":utf_end}));
            (pos,start,utf)=(z,finish,utf_end);
        }
        // The excluded base64 is ASCII.
        start+=after-end;utf+=after-end;pos=after;
    }
    Ok(rows)
}

pub(super) fn query(ch:&Channel,mut s:&str)->Result<Vec<f32>,String>{
    let mut sum=[0.0;512];
    if s.is_empty(){return ch.encode(prompt(s,true))}
    while !s.is_empty(){
        let n=next(ch,s,true,&||true)?;
        let v=ch.encode(prompt(&s[..n],true))?;
        let weight=s[..n].chars().count() as f64;
        for (total,value) in sum.iter_mut().zip(v){*total+=value as f64*weight}
        s=&s[n..];
    }
    normalize(&sum)
}
