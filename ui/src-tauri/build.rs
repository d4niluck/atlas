fn main() {
 if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("macos"){
  println!("cargo:rerun-if-changed=src/finder.m");
  let out=std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
  let obj=out.join("finder.o");
  assert!(std::process::Command::new("clang").args(["-fobjc-arc","-mmacosx-version-min=14.0","-c","src/finder.m","-o"]).arg(&obj).status().unwrap().success());
  assert!(std::process::Command::new("ar").arg("rcs").arg(out.join("libatlasfinder.a")).arg(&obj).status().unwrap().success());
  println!("cargo:rustc-link-search=native={}",out.display());
  println!("cargo:rustc-link-lib=static=atlasfinder");
 }
 static COMMANDS:&[&str]=&["voice_microphone_prompt","voice_get_quality","voice_get_device","voice_set_device","voice_set_quality","voice_model_status","voice_repair_model","voice_download_model","voice_prepare","voice_transcribe","voice_cancel","models_intro_seen","dismiss_models_intro","download_vision_model","vision_model_download_status","pending_folder","select_workspace_directory","save_workspace_file","save_board_recovery_copy","open_external_url","download_model","model_download_status","download_q8_model","q8_model_download_status","download_rag_model","rag_model_download_status","download_rag_e4b_model","rag_e4b_model_download_status","download_nemotron_model","nemotron_model_download_status","prepare_restart","restart_atlas","set_quick_search_mode","show_main_window","hide_quick_search","open_quick_result","take_quick_result","request_atlas_exit","take_atlas_exit_request","finish_atlas_exit","open_search_settings","take_search_settings_request"];
 tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS))).expect("failed to configure Atlas permissions");
}
