//! Read only compatibility checks. Never follow a registered external path.
use std::{fs, path::Path};
use serde_json::Value;

pub const MESSAGE: &str = "Формат пространства не поддерживается. Откройте его в Atlas 0.0.47.";

pub fn entries(root:&Path)->Result<Vec<Value>,Box<dyn std::error::Error>> {
    let path=root.join(".atlas-external-workspaces.json");
    if path.is_symlink() {return Err(MESSAGE.into())}
    match fs::read(path) {
        Ok(v)=>Ok(serde_json::from_slice(&v)?),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(vec![]),
        Err(e)=>Err(e.into())
    }
}

pub fn marked(path:&Path)->bool {
    [".atlas-protected","workspace.atlas"].iter().any(|name| {
        !matches!(fs::symlink_metadata(path.join(name)),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
    })
}

pub fn unsupported(root:&Path,default:&Path,id:&str)->bool {
    // APFS may resolve an upper-case alias to the same directory.
    if id!="default" && !crate::workspace_paths::id_valid(id) {return true}
    let path=crate::workspace_paths::resolve(root,default,id);
    path.is_symlink() || marked(&path) || entries(root).map_or(true,|v| v.iter().any(|e|e["id"].as_str().is_some_and(|other|other.eq_ignore_ascii_case(id))))
}

pub fn check_startup(root:&Path,default:&Path)->std::io::Result<()> {
    for base in [root,default.parent().unwrap_or(root)] {
        for entry in fs::read_dir(base)? {
            let name=entry?.file_name();
            if [".atlas-move-",".atlas-protected-",".atlas-unprotected-"].iter().any(|prefix|name.to_string_lossy().starts_with(prefix)) {
                return Err(std::io::Error::other(MESSAGE))
            }
        }
    }
    if unsupported(root,default,"default"){return Err(std::io::Error::other(MESSAGE))}
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn old_markers_and_registry_fail_closed_before_locking() {
        let root=std::env::temp_dir().join(format!("atlas-legacy-{}",uuid::Uuid::new_v4().simple()));
        let default=root.join(".default");
        fs::create_dir_all(&default).unwrap();
        assert!(check_startup(&root,&default).is_ok());
        for marker in [".atlas-protected","workspace.atlas"] {
            let path=default.join(marker);
            symlink("missing",&path).unwrap();
            assert!(check_startup(&root,&default).is_err());
            assert!(!crate::valid_workspace(&default));
            fs::remove_file(path).unwrap();
        }
        let registry=root.join(".atlas-external-workspaces.json");
        fs::write(&registry,b"broken").unwrap();
        assert!(unsupported(&root,&default,"default"));
        fs::write(&registry,br#"[{"id":"default"}]"#).unwrap();
        assert!(check_startup(&root,&default).is_err());
        assert_eq!(fs::read_dir(default).unwrap().count(),0);
        fs::remove_dir_all(root).unwrap();
    }
}
