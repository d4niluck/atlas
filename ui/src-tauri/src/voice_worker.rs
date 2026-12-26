use super::*;
use std::io::{BufRead, BufReader};
use std::time::Instant;

const IDLE: Duration = Duration::from_secs(60);
const LIMIT: Duration = Duration::from_secs(180);
const ERROR: &str = "Сбой WhisperKit. Повторите запись или выберите GPU в настройках.";
const BUSY: &str = "Распознавание уже выполняется";
static SLOT: Mutex<Option<Worker>> = Mutex::new(None);

struct Worker {
    child: Child,
    model: PathBuf,
    owner: Option<String>,
    deadline: Instant,
    generation: u64,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(super) fn busy() -> bool {
    SLOT.lock().map(|s| s.as_ref().is_some_and(|w| w.owner.is_some())).unwrap_or(true)
}

pub(super) fn cancel(id: &str) {
    if let Ok(mut slot) = SLOT.lock() {
        if slot.as_ref().is_some_and(|w| w.owner.as_deref() == Some(id)) {
            slot.take();
        }
    }
}

pub(super) fn shutdown() {
    if let Ok(mut slot) = SLOT.lock() { slot.take(); }
}

// Killing the child also unblocks a stalled pipe during model compilation.
fn supervise(generation: u64) {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let Ok(mut slot) = SLOT.lock() else { return };
        let Some(w) = slot.as_mut().filter(|w| w.generation == generation) else { return };
        if Instant::now() >= w.deadline || !matches!(w.child.try_wait(), Ok(None)) {
            slot.take();
            return;
        }
    }
}

pub(super) async fn run(app: tauri::AppHandle, quality: String, id: String, audio: Option<Vec<u8>>) -> Result<String,String> {
    let result = run_inner(app, quality, id.clone(), audio).await;
    if result.is_err() { cancel(&id); }
    result
}

async fn run_inner(app: tauri::AppHandle, quality: String, id: String, audio: Option<Vec<u8>>) -> Result<String,String> {
    let root = dir(&app)?;
    let executable = app.path().resource_dir().map_err(|e| e.to_string())?.join("resources/whisper/atlas-whisperkit");
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = VoiceWorker::start()?;
        if !ane::installed(&root, &quality)? {
            return Err("Загрузите модель WhisperKit в настройках голосового ввода.".into());
        }
        let kit = root.join(ane::FOLDER);
        process(executable, kit.join(&quality), kit.join("tokenizer"), id, audio)
    }).await.map_err(|e| e.to_string())?
}

fn process(executable: PathBuf, model: PathBuf, tokenizer: PathBuf, id: String, audio: Option<Vec<u8>>) -> Result<String,String> {
    let active = ACTIVE.lock().map_err(|_| ERROR)?;
    let warm = PREWARM.lock().map_err(|_| ERROR)?;
    let mut slot = SLOT.lock().map_err(|_| ERROR)?;
    if SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) ||
        CANCELLED.lock().map_err(|_| ERROR)?.contains(&id) {
        return Err("Распознавание остановлено".into());
    }
    if active.is_some() || warm.is_some() { return Err(BUSY.into()); }
    if let Some(w) = slot.as_mut() {
        if let Some(owner) = &w.owner {
            if owner != &id || w.child.stdin.is_none() || audio.is_none() { return Err(BUSY.into()); }
        }
        if w.model != model || !matches!(w.child.try_wait(), Ok(None)) { slot.take(); }
    }
    if slot.is_none() {
        let child = Command::new(executable).arg(&model).arg(tokenizer)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
            .spawn().map_err(|e| format!("Не удалось открыть WhisperKit: {e}"))?;
        let generation = QUALITY_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *slot = Some(Worker { child, model, owner: None, deadline: Instant::now()+LIMIT, generation });
        std::thread::spawn(move || supervise(generation));
    }
    let w = slot.as_mut().ok_or(ERROR)?;
    w.owner = Some(id.clone());
    w.deadline = Instant::now()+LIMIT;
    let Some(wav) = audio else { return Ok(String::new()) };
    let (generation, deadline) = (w.generation, w.deadline);
    let mut input = w.child.stdin.take().ok_or(ERROR)?;
    let mut output = w.child.stdout.take().ok_or(ERROR)?;
    drop(slot);
    drop(warm);
    drop(active);

    let mut exchange = || -> std::io::Result<String> {
        let pcm = &wav[44..];
        input.write_all(&(pcm.len() as u32).to_le_bytes())?;
        input.write_all(pcm)?;
        input.flush()?;
        let mut line = Vec::new();
        BufReader::new((&mut output).take(65537)).read_until(b'\n', &mut line)?;
        if line.len() > 65536 || line.last() != Some(&b'\n') {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(serde_json::from_slice::<String>(&line)?)
    };
    let response = exchange();
    let mut slot = SLOT.lock().map_err(|_| ERROR)?;
    if Instant::now() >= deadline {
        if slot.as_ref().is_some_and(|w| w.generation == generation) { slot.take(); }
        return Err(VOICE_TIMEOUT.into());
    }
    let Some(w) = slot.as_mut().filter(|w| w.generation == generation) else {
        return Err(if CANCELLED.lock().map_err(|_| ERROR)?.contains(&id) {"Распознавание остановлено"} else {ERROR}.into());
    };
    let Ok(text) = response else { slot.take(); return Err(ERROR.into()); };
    w.child.stdin = Some(input);
    w.child.stdout = Some(output);
    w.owner = None;
    w.deadline = Instant::now()+IDLE;
    Ok(clean_voice_output(&text))
}
