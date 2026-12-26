use std::sync::{Mutex,OnceLock};
use tauri::{AppHandle,Emitter};

static APP:OnceLock<AppHandle>=OnceLock::new();
static PENDING:Mutex<Option<String>>=Mutex::new(None);

extern "C" {
    fn atlas_install_folder_service(receive:extern "C" fn(*const std::ffi::c_char));
}

pub fn install(app:AppHandle){
    let _=APP.set(app);
    unsafe{atlas_install_folder_service(receive)}
}

extern "C" fn receive(ptr:*const std::ffi::c_char){
    if ptr.is_null(){return}
    // AppKit owns this UTF-8 string for the duration of the callback.
    let Ok(path)=unsafe{std::ffi::CStr::from_ptr(ptr)}.to_str()else{return};
    if let Some(app)=APP.get(){
        if let Ok(mut pending)=PENDING.lock(){*pending=Some(path.to_owned())}
        let _=super::menu_search::show_main_window(app.clone());
        let _=app.emit_to("main","atlas-finder-folder",());
    }
}

#[tauri::command]
pub fn pending_folder()->Option<String>{
    PENDING.lock().ok()?.clone()
}
pub fn take(expected:Option<String>)->Result<Option<String>,String>{
    let mut pending=PENDING.lock().map_err(|_|"Повторите выбор папки")?;
    if pending.is_none()||*pending!=expected{return Err("Повторите выбор папки в Finder".into())}
    Ok(pending.take())
}
