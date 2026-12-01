use atlas_sqlcipher_proof::Vault;
#[test]
fn protected_note_page_revision_rejects_stale_pages(){
 let root=std::env::temp_dir().join(format!("atlas-owner-page-protected-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();
 let mut vault=Vault::create(&root.join("vault"),"test-password").unwrap();vault.put_note("note","title","a🙂бcd").unwrap();
 let first=vault.agent_read_page_versioned("note",1,2,None).unwrap();assert_eq!(first["text"],"🙂б");let revision=first["revision"].as_str().unwrap().to_string();assert_eq!(vault.agent_read_page_versioned("note",1,2,Some(&revision)).unwrap()["text"],"🙂б");
 vault.put_note("note","title","изменено").unwrap();assert!(vault.agent_read_page_versioned("note",1,2,Some(&revision)).is_err());drop(vault);std::fs::remove_dir_all(root).unwrap();
}
