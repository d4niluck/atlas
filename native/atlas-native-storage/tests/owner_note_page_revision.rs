use atlas_native_storage_contract::{create_workspace,execute};
#[test]
fn note_page_revision_rejects_stale_pages() {
 let root=std::env::temp_dir().join(format!("atlas-owner-page-{}",uuid::Uuid::new_v4()));
 create_workspace(&root).unwrap();
 let args=|action:&str, tail:Vec<String>| {let mut a=vec!["atlas".to_string(),action.into(),root.to_string_lossy().into_owned()];a.extend(tail);a};
 let id=execute(&args("create-note",vec!["title".into(),"a🙂бcd".into()])).unwrap()["id"].as_str().unwrap().to_string();
 let get=|revision:Option<&str>| {let mut tail=vec![id.clone(),"1".into(),"2".into()];if let Some(r)=revision{tail.push(r.to_string())}execute(&args("agent-read-page",tail))};
 let first=get(None).unwrap();assert_eq!(first["text"],"🙂б");let revision=first["revision"].as_str().unwrap().to_owned();assert_eq!(get(Some(&revision)).unwrap()["text"],"🙂б");
 execute(&args("update-note",vec![id.clone(),"title".into(),"изменено".into()])).unwrap();assert!(get(Some(&revision)).is_err());
 std::fs::remove_dir_all(root).unwrap();
}
