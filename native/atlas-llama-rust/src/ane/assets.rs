// The signed bundle is always the authority. Cache the graph and its executable
// separately: replacing either one can invalidate Core ML's compilation cache.
use sha2::{Digest, Sha256};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const MODEL: &str = include_str!("../../../atlas-ane/model.sha256");
const WORKER: &[&str] = &[
    "atlas-ane", "libllama.0.dylib", "libggml.0.dylib", "libggml-base.0.dylib",
    "libggml-cpu.0.dylib", "libggml-metal.0.dylib", "libggml-blas.0.dylib", "libggml-rpc.0.dylib",
];
type Manifest = Vec<(&'static str, String)>;

fn require(ok: bool) -> io::Result<()> {
    if ok { Ok(()) } else { Err(io::ErrorKind::InvalidData.into()) }
}

fn digest(path: &Path) -> io::Result<String> {
    let mut file = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path)?;
    require(file.metadata()?.is_file())?;
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        crate::remaining_search_time().map_err(io::Error::other)?;
        let n = file.read(&mut buf)?;
        if n == 0 { break; }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn owned(path: &Path, directory: bool) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    require(m.uid() == unsafe {libc::geteuid()} && m.mode() & 0o022 == 0 &&
        if directory { m.is_dir() } else { m.is_file() && m.nlink()==1 })
}

fn private_dir(path: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind()==io::ErrorKind::AlreadyExists => {
            owned(path,true)?;
            require(fs::symlink_metadata(path)?.mode() & 0o077 == 0)
        }
        Err(e) => Err(e),
    }
}

// Verify exact directory contents before using a cached executable, including
// the @rpath dependencies. Never follow links inside the writable cache.
fn verify(root: &Path, dirs: &[&str], files: &Manifest) -> io::Result<()> {
    let mut count=0;
    for dir in std::iter::once("").chain(dirs.iter().copied()) {
        let path=if dir.is_empty(){root.to_owned()}else{root.join(dir)};
        owned(&path,true)?;
        for entry in fs::read_dir(path)? {
            let item=entry?.path();
            let relative=item.strip_prefix(root).map_err(|_|io::ErrorKind::InvalidData)?;
            if dirs.iter().any(|d|relative==Path::new(d)) {
                owned(&item,true)?;
            } else {
                let (name,expected)=files.iter().find(|(n,_)|relative==Path::new(n)).ok_or(io::ErrorKind::InvalidData)?;
                owned(&item,false)?;
                if *name=="atlas-ane" { require(fs::symlink_metadata(&item)?.mode() & 0o100 != 0)?; }
                require(digest(&item)?==*expected)?;
            }
            count+=1;
        }
    }
    require(count==dirs.len()+files.len())
}

fn publish(parent:&Path,kind:&str,src:&Path,dirs:&[&str],files:&Manifest) -> io::Result<PathBuf> {
    let mut hash=Sha256::new();
    for (name,checksum) in files {
        hash.update(name.as_bytes());
        hash.update([0]);
        hash.update(checksum.as_bytes());
    }
    let dest=parent.join(format!("{kind}-{:x}",hash.finalize()));
    match fs::symlink_metadata(&dest) {
        Ok(_) => { verify(&dest,dirs,files)?; return Ok(dest); }
        Err(e) if e.kind()==io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    let mut nonce=[0u8;16];
    File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    let tmp=parent.join(format!(".stage-{:032x}",u128::from_ne_bytes(nonce)));
    DirBuilder::new().mode(0o700).create(&tmp)?;
    let result=(|| {
        for dir in dirs {DirBuilder::new().mode(0o700).create(tmp.join(dir))?;}
        for (name,_) in files {
            let to=tmp.join(name);
            fs::copy(src.join(name),&to)?;
            let mode=if *name=="atlas-ane" {0o700} else {0o600};
            fs::set_permissions(to,fs::Permissions::from_mode(mode))?;
        }
        verify(&tmp,dirs,files)?;
        // RENAME_EXCL never overwrites a previous release or a concurrent winner.
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let from=CString::new(tmp.as_os_str().as_bytes())?;
        let to=CString::new(dest.as_os_str().as_bytes())?;
        if unsafe {libc::renamex_np(from.as_ptr(),to.as_ptr(),libc::RENAME_EXCL)} != 0 {
            let err=io::Error::last_os_error();
            if err.kind()!=io::ErrorKind::AlreadyExists {return Err(err);}
            verify(&dest,dirs,files)?;
        }
        Ok(dest)
    })();
    let _=fs::remove_dir_all(&tmp);
    result
}

pub(super) fn resolve(bundle:&Path,model:&Path)->io::Result<(PathBuf,PathBuf)> {
    let models=model.parent().ok_or(io::ErrorKind::InvalidInput)?;
    require(models.is_absolute() && models.canonicalize()? == models)?;
    for dir in models.ancestors() {
        let m = fs::symlink_metadata(dir)?;
        require(m.is_dir() && m.mode() & 0o022 == 0 &&
            (m.uid() == 0 || m.uid() == unsafe {libc::geteuid()}))?;
    }
    owned(models,true)?;
    let cache=models.join("ane");
    private_dir(&cache)?;
    let bundle=bundle.canonicalize()?;
    let worker=WORKER.iter().map(|&name| {
        let src=bundle.join(name).canonicalize()?;
        require(src.parent()==Some(&bundle))?;
        Ok((name,digest(&src)?))
    }).collect::<io::Result<Manifest>>()?;
    let graphs=MODEL.lines().map(|line| {
        let (h,name)=line.split_once("  ").ok_or(io::ErrorKind::InvalidData)?;
        Ok((name,h.to_string()))
    }).collect::<io::Result<Manifest>>()?;
    let runtime=publish(&cache,"worker",&bundle,&[],&worker)?;
    let package=publish(&cache,"model",&bundle,&["AtlasANE.mlmodelc","AtlasANE.mlmodelc/analytics","AtlasANE.mlmodelc/weights"],&graphs)?;
    Ok((runtime.join("atlas-ane"),package))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn updates_preserve_verified_versions_and_reject_tampering() {
        let tmp = std::env::temp_dir().join(format!("atlas-ane-fixture-{}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&tmp).unwrap();
        let source = tmp.join("source");
        private_dir(&source).unwrap();
        let path = source.join("atlas-ane");
        fs::write(&path, b"first").unwrap();
        let first = vec![("atlas-ane", digest(&path).unwrap())];
        let install = |files:&Manifest| publish(&tmp, "worker", &source, &[], files);
        let dir = install(&first).unwrap();
        let file = dir.join("atlas-ane");
        let inode = fs::metadata(&file).unwrap().ino();
        assert_eq!(install(&first).unwrap(),dir);
        assert_eq!(fs::metadata(&file).unwrap().ino(),inode);
        fs::write(&path,b"second").unwrap();
        let second = vec![("atlas-ane",digest(&path).unwrap())];
        assert_ne!(install(&second).unwrap(),dir);
        assert_eq!(fs::read(&file).unwrap(),b"first");
        fs::write(dir.join("extra.dylib"),b"x").unwrap();
        assert!(install(&first).is_err());
        fs::remove_file(dir.join("extra.dylib")).unwrap();
        fs::write(&file,b"wrong").unwrap();
        assert!(install(&first).is_err());
        fs::remove_file(&file).unwrap();
        symlink(&path,&file).unwrap();
        assert!(install(&first).is_err());
        assert_eq!(fs::read(path).unwrap(),b"second");
        fs::remove_dir_all(tmp).unwrap();
    }
}
