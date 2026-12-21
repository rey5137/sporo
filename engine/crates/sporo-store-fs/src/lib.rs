//! Local content-addressed blobs (R-STO-03, R-ARC-01).
use sporo_core::{hash::Sha256, store::*};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

pub struct Folder(PathBuf);
fn backend(e: io::Error) -> Error {
    if e.kind() == io::ErrorKind::NotFound {
        Error::Missing
    } else {
        Error::Backend(e.to_string())
    }
}
impl Folder {
    pub fn open(path: PathBuf) -> Result<Self> {
        let path = std::path::absolute(path).map_err(backend)?;
        fs::create_dir_all(&path).map_err(backend)?;
        // A failed earlier open can leave existing entries that were never synced.
        let parents: Vec<_> = path.ancestors().skip(1).collect();
        for parent in parents.into_iter().rev() {
            sync_directory(parent).map_err(backend)?;
        }
        Ok(Self(path))
    }
}
impl BlobStore for Folder {
    fn put(&mut self, data: &[u8]) -> Result<Sha256> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let hash = Sha256::digest(data);
        let (tmp, mut file) = loop {
            let path = self.0.join(format!(
                ".tmp-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::File::create_new(&path) {
                Ok(f) => break (path, f),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(backend(e)),
            }
        };
        let write = file.write_all(data).and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = write.and_then(|_| fs::rename(&tmp, self.0.join(hash.to_string()))) {
            let _ = fs::remove_file(tmp);
            return Err(backend(e));
        }
        // R-STO-03. The rename must survive a crash before SQLite commits.
        sync_directory(&self.0).map_err(backend)?;
        Ok(hash)
    }
    fn get(&self, key: Sha256) -> Result<Vec<u8>> {
        let path = self.0.join(key.to_string());
        if !path.symlink_metadata().map_err(backend)?.is_file() {
            return Err(Error::Corrupt);
        }
        let bytes = fs::read(path).map_err(backend)?;
        if Sha256::digest(&bytes) != key {
            return Err(Error::Corrupt);
        }
        Ok(bytes)
    }
    fn list(&self) -> Result<Vec<Sha256>> {
        let mut keys = vec![];
        for entry in fs::read_dir(&self.0).map_err(backend)? {
            let name = entry.map_err(backend)?.file_name();
            let s = name.to_str().ok_or(Error::Corrupt)?;
            if s.starts_with(".tmp-") {
                continue;
            }
            keys.push(reference(s)?);
        }
        keys.sort();
        Ok(keys)
    }
    fn remove(&mut self, key: Sha256) -> Result<()> {
        fs::remove_file(self.0.join(key.to_string())).map_err(backend)
    }
}

/// AC-M1-12, AC-M1-35
#[test]
fn blobs_and_corruption() {
    let path = std::env::temp_dir().join(format!("sporo-blobs-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    sporo_conformance::blobs(|| Folder::open(path.clone()).unwrap());
    let mut store = Folder::open(path.clone()).unwrap();
    let key = store.put(b"a").unwrap();
    fs::write(path.join(key.to_string()), b"b").unwrap();
    assert_eq!(store.get(key), Err(Error::Corrupt));
    fs::remove_dir_all(path).unwrap()
}

/// AC-M1-12
#[test]
fn directory_sync_failure_is_reported() {
    let path = std::env::temp_dir().join(format!("sporo-sync-{}", std::process::id()));
    let mut folder = Folder::open(path.clone()).unwrap();
    FAIL_SYNC.set(true);
    let result = folder.put(b"durable");
    FAIL_SYNC.set(false);
    fs::remove_dir_all(path).unwrap();
    assert!(result.is_err());
}
#[cfg(test)]
thread_local! {
    static FAIL_SYNC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SYNCS: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn sync_directory(path: &std::path::Path) -> io::Result<()> {
    #[cfg(test)]
    if FAIL_SYNC.get() {
        return Err(io::Error::other("injected directory sync failure"));
    }
    #[cfg(test)]
    SYNCS.with(|dirs| dirs.borrow_mut().push(path.to_owned()));
    fs::File::open(path)?.sync_all()
}

/// AC-M1-12
#[test]
fn new_parent_sync() {
    let path = std::env::temp_dir().join(format!("sporo-parent-{}", std::process::id()));
    FAIL_SYNC.set(true);
    let r = Folder::open(path.join("nested"));
    FAIL_SYNC.set(false);
    fs::remove_dir_all(path).unwrap();
    assert!(r.is_err());
}

/// AC-M1-12. Each new directory entry needs its containing directory synced.
#[test]
fn nested_directory_sync_order() {
    let base = std::env::temp_dir();
    let parent = base.join(format!("sporo-nested-{}", std::process::id()));
    let path = parent.join("blobs");
    SYNCS.with(|dirs| dirs.borrow_mut().clear());
    Folder::open(path.clone()).unwrap().put(b"first").unwrap();
    fs::remove_dir_all(&parent).unwrap();
    let mut expected: Vec<_> = path.ancestors().map(PathBuf::from).collect();
    expected.reverse();
    SYNCS.with(|dirs| assert_eq!(dirs.take(), expected));
}

/// AC-M1-12
#[test]
fn retry_syncs_existing_parents() {
    let base = std::env::temp_dir();
    let parent = base.join(format!("sporo-retry-{}", std::process::id()));
    let path = parent.join("blobs");
    FAIL_SYNC.set(true);
    let first = Folder::open(path.clone());
    FAIL_SYNC.set(false);
    assert!(first.is_err());
    SYNCS.with(|dirs| dirs.borrow_mut().clear());
    Folder::open(path.clone()).unwrap().put(b"first").unwrap();
    fs::remove_dir_all(&parent).unwrap();
    SYNCS.with(|dirs| assert!(dirs.take().ends_with(&[base, parent, path])));
}
