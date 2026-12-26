use super::*;
use std::os::unix::fs::DirBuilderExt;

pub(super) fn check_device(device:&str)->Result<(),String>{
 match device {"cpu"|"gpu"|"ane"=>Ok(()),_=>Err("Неизвестный режим Whisper".into())}
}

pub(super) struct Recognizer { executable:PathBuf, device:String }
impl Recognizer {
 pub(super) fn new(resources:PathBuf,device:String)->Result<Self,String>{
  check_device(&device)?;
  let binary="whisper-cli";
  Ok(Self{executable:resources.join("resources/whisper").join(binary),device})
 }
}
pub(super) trait VoiceCommand {
 fn command(&self)->Command;
 fn device(&self)->&str;
}
impl VoiceCommand for Recognizer {
 fn command(&self)->Command{
  let mut c=Command::new(&self.executable);
  if self.device!="gpu"{c.arg("--no-gpu");}
  c
 }
 fn device(&self)->&str{&self.device}
}
#[cfg(test)]
impl VoiceCommand for PathBuf {
 fn command(&self)->Command{Command::new(self)}
 fn device(&self)->&str{"gpu"}
}

pub(super) const FOLDER: &str = "whisperkit-v1";
const MANIFEST: &str = include_str!("whisperkit.tsv");

fn files(key: &str) -> impl Iterator<Item=(&'static str, u64, &'static str)> + '_ {
    MANIFEST.lines().filter_map(move |line| {
        let mut fields = line.split('\t');
        if fields.next()? != key { return None; }
        Some((fields.next()?, fields.next()?.parse().unwrap(), fields.next()?))
    })
}

fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

// Check the complete tree before Core ML opens it, including intermediate directories.
fn valid(path: &Path, key: &str) -> Result<bool, String> {
    let mut expected = std::collections::HashSet::new();
    for (name, _, _) in files(key) {
        expected.extend(Path::new(name).ancestors().skip(1));
    }
    if expected.is_empty() || !directory(path) { return Ok(false); }
    let mut stack = vec![path.to_owned()];
    let mut count = 0;
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let item = entry.map_err(|e| e.to_string())?.path();
            let relative = item.strip_prefix(path).unwrap();
            if directory(&item) && expected.contains(relative) {
                stack.push(item);
            } else if fs::symlink_metadata(&item).is_ok_and(|m| m.is_file()) {
                let Some((_, size, sha)) = files(key).find(|(name,_,_)| Path::new(name)==relative) else {return Ok(false)};
                if model_status(&item, sha, size)? != "installed" { return Ok(false); }
                count += 1;
            } else { return Ok(false); }
        }
    }
    Ok(count == files(key).count())
}

pub(super) fn installed(dir: &Path, q: &str) -> Result<bool, String> {
    model(q)?;
    let root = dir.join(FOLDER);
    Ok(directory(&root) && valid(&root.join(q), q)? && valid(&root.join("tokenizer"), "tokenizer")?)
}

pub(super) fn install(dir: &Path, q: &str) -> Result<(), String> {
    model(q)?;
    let root = dir.join(FOLDER);
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    if !directory(&root) { return Err("Недоступен каталог WhisperKit".into()); }
    for key in ["tokenizer", q] {
        let dest = root.join(key);
        if valid(&dest, key)? { continue; }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let stage = root.join(format!(".{key}-{stamp}.partial"));
        fs::DirBuilder::new().mode(0o700).create(&stage).map_err(|e| e.to_string())?;
        let result = (|| {
            for (file, size, sha) in files(key) {
                let url = if key == "tokenizer" {
                    format!("https://huggingface.co/openai/whisper-small/resolve/973afd24965f72e36ca33b3055d56a652f456b4d/{file}")
                } else {
                    format!("https://huggingface.co/argmaxinc/whisperkit-coreml/resolve/0f63a7800b00dd0226abd051b906c246e1907482/openai_whisper-{key}/{file}")
                };
                let target = stage.join(file);
                download_file(target.parent().unwrap(), target.file_name().unwrap().to_str().unwrap(), sha, size, &url)?;
            }
            if !valid(&stage,key)? || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) {
                return Err("Установка WhisperKit прервана".into());
            }
            let backup = root.join(format!(".{key}-{stamp}.backup"));
            let replace = fs::symlink_metadata(&dest).is_ok();
            if replace { fs::rename(&dest, &backup).map_err(|e| e.to_string())?; }
            if let Err(e) = fs::rename(&stage, &dest) {
                if replace { let _ = fs::rename(&backup, &dest); }
                return Err(e.to_string());
            }
            Ok(())
        })();
        if result.is_err() { let _ = fs::remove_dir_all(&stage); }
        result?;
    }
    Ok(())
}
