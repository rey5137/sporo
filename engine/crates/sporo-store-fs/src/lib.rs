//! Local content-addressed blobs (R-STO-03, R-ARC-01).
use sporo_core::{hash::Sha256, store::*};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

mod vault;
pub use vault::{Vault, VaultInbox};

/// Shared blobs. It never opens the vault, so reading that always takes the cap (INV-2, L-9).
///
/// ```
/// use sporo_core::{hash::Sha256, store::BlobStore};
/// fn read(folder: &sporo_store_fs::Folder, h: Sha256) { let _ = folder.get(h); }
/// ```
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
        vault::refuse(&path)?;
        let folder = Self::prepare(path)?;
        // A new directory has a resolved name only now.
        vault::refuse(&folder.0)?;
        Ok(folder)
    }
    /// Read an existing folder. Nothing is created, swept or synced.
    pub fn existing(path: PathBuf) -> Result<Self> {
        vault::refuse(&path)?;
        let path = path.canonicalize().map_err(backend)?;
        if !path.is_dir() {
            return Err(Error::Missing);
        }
        Ok(Self(path))
    }
    fn prepare(path: PathBuf) -> Result<Self> {
        let path = std::path::absolute(path).map_err(backend)?;
        fs::create_dir_all(&path).map_err(backend)?;
        // A failed earlier open can leave existing entries that were never synced.
        let parents: Vec<_> = path.ancestors().skip(1).collect();
        for parent in parents.into_iter().rev() {
            sync_directory(parent).map_err(backend)?;
        }
        // A killed writer can leave unpublished files. Never sweep a live writer's staging area.
        #[cfg(unix)]
        {
            let dir = fs::File::open(&path).map_err(backend)?;
            if dir.try_lock().is_ok() {
                for entry in fs::read_dir(&path).map_err(backend)? {
                    let entry = entry.map_err(backend)?;
                    if let Some(name) = entry.file_name().to_str()
                        && let Some((pid, n)) =
                            name.strip_prefix(".tmp-").and_then(|s| s.split_once('-'))
                        && pid.parse::<u32>().is_ok()
                        && n.parse::<u64>().is_ok()
                    {
                        fs::remove_file(entry.path()).map_err(backend)?;
                    }
                }
            }
        }
        Ok(Self(path))
    }
    fn stage(&self, data: &[u8]) -> Result<PathBuf> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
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
        if let Err(e) = file.write_all(data).and_then(|_| sync_file(&file)) {
            let _ = fs::remove_file(tmp);
            return Err(backend(e));
        }
        Ok(tmp)
    }
    /// Record each file this call created, even when a later one fails.
    fn publish(&mut self, data: &[&[u8]], created: &mut Vec<Sha256>) -> Result<Vec<Sha256>> {
        if data.is_empty() {
            return Ok(vec![]);
        }
        #[cfg(unix)]
        let dir = fs::File::open(&self.0).map_err(backend)?;
        #[cfg(unix)]
        dir.lock_shared().map_err(backend)?;
        let hashes: Vec<_> = data.iter().map(|bytes| Sha256::digest(bytes)).collect();
        let mut seen = BTreeSet::new();
        let unique: Vec<_> = hashes
            .iter()
            .copied()
            .zip(data.iter().copied())
            .filter(|(h, _)| seen.insert(*h))
            .collect();
        let staged = map_files(&unique, |&(hash, bytes)| {
            match self.get(hash) {
                Ok(_) => return Ok(None),
                Err(Error::Missing | Error::Corrupt) => (),
                Err(e) => return Err(e),
            }
            Ok(Some(Staged {
                hash,
                tmp: self.stage(bytes)?,
                dest: self.0.join(hash.to_string()),
                published: false,
            }))
        })?;
        for mut file in staged.into_iter().flatten() {
            fs::rename(&file.tmp, &file.dest).map_err(backend)?;
            file.published = true;
            created.push(file.hash);
        }
        // Also sync on repeat: a prior rename may have survived a failed directory sync.
        sync_directory(&self.0).map_err(backend)?;
        Ok(hashes)
    }
}

// macOS sync_all requests a full drive flush. Plain fsync submits each file first,
// then sync_all on the directory flushes those writes and all renames before SQLite.
#[cfg(target_os = "macos")]
fn sync_file(file: &fs::File) -> io::Result<()> {
    rustix::fs::fsync(file).map_err(|e| io::Error::from_raw_os_error(e.raw_os_error()))
}
#[cfg(not(target_os = "macos"))]
fn sync_file(file: &fs::File) -> io::Result<()> {
    file.sync_all()
}

struct Staged {
    hash: Sha256,
    tmp: PathBuf,
    dest: PathBuf,
    published: bool,
}
impl Drop for Staged {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_file(&self.tmp);
        }
    }
}

// Bound concurrent file I/O and preserve input order, including on error.
fn map_files<T: Sync, U: Send>(items: &[T], op: impl Fn(&T) -> Result<U> + Sync) -> Result<Vec<U>> {
    if items.len() < 128 {
        return items.iter().map(op).collect();
    }
    std::thread::scope(|scope| {
        let tasks: Vec<_> = items
            .chunks(items.len().div_ceil(8))
            .map(|chunk| {
                let op = &op;
                scope.spawn(move || chunk.iter().map(op).collect::<Result<Vec<_>>>())
            })
            .collect();
        let mut results = Vec::with_capacity(items.len());
        for task in tasks {
            results.extend(
                task.join()
                    .map_err(|_| Error::Backend("blob I/O failed".into()))??,
            );
        }
        Ok(results)
    })
}

impl BlobStore for Folder {
    fn put(&mut self, data: &[u8]) -> Result<Sha256> {
        Ok(self.put_batch(&[data])?[0])
    }
    fn put_batch(&mut self, data: &[&[u8]]) -> Result<Vec<Sha256>> {
        self.publish(data, &mut vec![])
    }
    fn verify(&self, keys: &[Sha256]) -> Result<()> {
        map_files(keys, |&key| self.get(key).map(drop))?;
        Ok(())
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
#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static FAIL_SYNC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SYNCS: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn sync_directory(path: &std::path::Path) -> io::Result<()> {
    #[cfg(any(test, feature = "test-support"))]
    if FAIL_SYNC.get() {
        return Err(io::Error::other("injected directory sync failure"));
    }
    #[cfg(any(test, feature = "test-support"))]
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

#[cfg(feature = "test-support")]
pub fn test_syncs(fail: bool) -> usize {
    FAIL_SYNC.set(fail);
    SYNCS.with(|dirs| dirs.take().len())
}

/// AC-M1-12. Opening another handle cannot sweep live files. A retry reuses verified files.
#[cfg(unix)]
#[test]
fn staging_and_reuse() {
    use std::os::unix::fs::MetadataExt;
    let path = std::env::temp_dir().join(format!("sporo-stage-{}", std::process::id()));
    let mut folder = Folder::open(path.clone()).unwrap();
    let dir = fs::File::open(&path).unwrap();
    dir.lock_shared().unwrap();
    let tmp = folder.stage(b"pending").unwrap();
    Folder::open(path.clone()).unwrap();
    assert!(tmp.exists());
    drop(dir);
    Folder::open(path.clone()).unwrap();
    assert!(!tmp.exists());

    let hash = folder.put(b"stable").unwrap();
    let file = fs::File::open(path.join(hash.to_string())).unwrap();
    folder.put_batch(&[b"stable", b"new"]).unwrap();
    assert_eq!(
        file.metadata().unwrap().ino(),
        fs::metadata(path.join(hash.to_string())).unwrap().ino()
    );
    let blocked = path.join(Sha256::digest(b"blocked").to_string());
    fs::create_dir(blocked).unwrap();
    assert!(folder.put_batch(&[b"blocked", b"unpublished"]).is_err());
    assert_eq!(fs::read_dir(&path).unwrap().count(), 3);
    fs::remove_dir_all(path).unwrap();
}

/// AC-M1-12. Large batch verification checks each file, including the last chunk.
#[test]
fn verify_case_files() {
    let path = std::env::temp_dir().join(format!("sporo-verify-{}", std::process::id()));
    let mut folder = Folder::open(path.clone()).unwrap();
    let h = folder.put(b"case").unwrap();
    let mut keys = vec![h; 129];
    folder.verify(&keys).unwrap();
    let other = Sha256::digest(b"other");
    keys[128] = other;
    assert_eq!(folder.verify(&keys), Err(Error::Missing));
    let dest = path.join(other.to_string());
    fs::write(&dest, b"changed").unwrap();
    assert_eq!(folder.verify(&keys), Err(Error::Corrupt));
    #[cfg(unix)]
    {
        fs::remove_file(&dest).unwrap();
        fs::write(path.join("target"), b"other").unwrap();
        std::os::unix::fs::symlink("target", dest).unwrap();
        assert_eq!(folder.verify(&keys), Err(Error::Corrupt));
    }
    fs::remove_dir_all(path).unwrap();
}

/// AC-M1-37, D-82. A check opens the blobs without creating, sweeping or syncing anything.
#[test]
fn existing_folder_is_left_alone() {
    let root = std::env::temp_dir().join(format!("sporo-existing-{}", std::process::id()));
    let path = root.join("blobs");
    let missing = Folder::existing(path.clone()).err();
    assert!(!root.exists());
    let key = Folder::open(path.clone()).unwrap().put(b"blob").unwrap();
    fs::write(path.join(".tmp-1-1"), b"left").unwrap();
    SYNCS.with(|dirs| dirs.borrow_mut().clear());
    let folder = Folder::existing(path.clone()).unwrap();
    let read = folder.get(key);
    let left = path.join(".tmp-1-1").exists();
    let vault = root.join("vault");
    fs::create_dir(&vault).unwrap();
    let refused = Folder::existing(vault).is_err();
    fs::remove_dir_all(root).unwrap();
    assert_eq!(missing, Some(Error::Missing));
    assert_eq!(read.as_deref(), Ok(&b"blob"[..]));
    assert!(left && refused);
    assert!(SYNCS.with(|dirs| dirs.take().is_empty()));
}
