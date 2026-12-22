//! `.sporo/vault/`: promotion rows and test outputs (INV-2, R-SEC-04, D-79).
use super::*;
use sporo_promotion_cap::PromotionCap;

/// The name covers a vault that no command has filled yet, the marker one reached by another name.
const NAME: &str = "vault";
const MARKER: &str = ".vault";

/// Compare names without letter case on every disk. No blob folder needs the name.
pub(super) fn refuse(path: &std::path::Path) -> Result<()> {
    let named = |p: &std::path::Path| {
        p.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(NAME))
    };
    let real = match path.canonicalize() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        real => Some(real.map_err(backend)?),
    };
    let marked = |p: &PathBuf| p.join(MARKER).symlink_metadata().is_ok();
    if named(path) || real.is_some_and(|p| named(&p) || marked(&p)) {
        return Err(Error::Backend("the vault is not a blob folder".into()));
    }
    Ok(())
}

fn prepare(path: PathBuf) -> Result<Folder> {
    let folder = Folder::prepare(path)?;
    match fs::File::create_new(folder.0.join(MARKER)) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(backend(e)),
        Ok(_) => sync_directory(&folder.0).map_err(backend)?,
        Err(_) => (),
    }
    Ok(folder)
}

/// The import side. It adds rows and undoes its own last batch, but reads and lists nothing.
/// [`Folder`] has the same example with `get` allowed.
///
/// ```compile_fail,E0599
/// use sporo_core::{hash::Sha256, store::BlobStore};
/// fn read(inbox: &sporo_store_fs::VaultInbox, h: Sha256) { let _ = inbox.get(h); }
/// ```
pub struct VaultInbox {
    path: PathBuf,
    created: Vec<Sha256>,
}

impl VaultInbox {
    /// The directory appears with the first row, so a refused import leaves none.
    /// Its parent also holds the store.
    pub fn open(path: PathBuf) -> Result<Self> {
        let path = std::path::absolute(path).map_err(backend)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(backend)?;
        }
        Ok(Self {
            path,
            created: vec![],
        })
    }
}

impl VaultWriter for VaultInbox {
    fn put_batch(&mut self, rows: &[&[u8]]) -> Result<Vec<Sha256>> {
        self.created.clear();
        prepare(self.path.clone())?.publish(rows, &mut self.created)
    }
    fn rollback(&mut self) {
        let mut folder = Folder(self.path.clone());
        for row in self.created.drain(..) {
            let _ = folder.remove(row);
        }
    }
}

/// The runner's side. The directory appears with the first write.
pub struct Vault(PathBuf);

impl Vault {
    pub fn open(_: &PromotionCap, path: PathBuf) -> Result<Self> {
        std::path::absolute(path).map(Self).map_err(backend)
    }
    pub fn get(&self, _: &PromotionCap, key: Sha256) -> Result<Vec<u8>> {
        Folder(self.0.clone()).get(key)
    }
    pub fn put(&mut self, _: &PromotionCap, files: &[&[u8]]) -> Result<Vec<Sha256>> {
        prepare(self.0.clone())?.put_batch(files)
    }
}

impl VaultSweep for Vault {
    fn remove(&mut self, row: Sha256) -> Result<()> {
        match Folder(self.0.clone()).remove(row) {
            Err(Error::Missing) => Ok(()),
            result => result,
        }
    }
}

/// AC-M1-29, D-79. A failed import removes only the files it added. A repeat repairs a damaged row.
#[test]
fn inbox_rollback_and_repair() {
    let path = std::env::temp_dir().join(format!("sporo-inbox-{}", std::process::id()));
    let mut inbox = VaultInbox::open(path.clone()).unwrap();
    let old = inbox.put_batch(&[b"old"]).unwrap()[0];
    let new = inbox.put_batch(&[b"old", b"new"]).unwrap()[1];
    assert!(path.join(new.to_string()).is_file());
    inbox.rollback();
    inbox.rollback();
    assert!(!path.join(new.to_string()).exists());
    let file = path.join(old.to_string());
    fs::write(&file, b"damaged").unwrap();
    inbox.put_batch(&[b"old"]).unwrap();
    assert_eq!(fs::read(file).unwrap(), b"old");

    let blocked = path.join(Sha256::digest(b"blocked").to_string());
    fs::create_dir(blocked).unwrap();
    assert!(inbox.put_batch(&[b"first", b"blocked"]).is_err());
    inbox.rollback();
    // The old row, the blocking directory and the marker.
    assert_eq!(fs::read_dir(&path).unwrap().count(), 3);
    fs::remove_dir_all(path).unwrap();
}

/// AC-M1-19, INV-2, D-79. No spelling of the vault's path opens it as a blob folder, before or after the first row.
#[test]
fn folder_refuses_the_vault() {
    let root = std::env::temp_dir().join(format!("sporo-wall-{}", std::process::id()));
    let vault = root.join(".sporo").join(NAME);
    let refused = |path: PathBuf| {
        let opened = Folder::open(path.clone()).map(drop);
        assert!(
            matches!(&opened, Err(Error::Backend(e)) if e.contains("vault")),
            "{path:?} {opened:?}"
        );
    };
    refused(vault.clone());
    assert!(!root.exists(), "a refusal creates nothing");
    // The second round links .sporo/vault to another folder, as on a separate volume.
    let volume = root.join("volume");
    for real in [vault.clone(), volume.clone()] {
        fs::create_dir_all(root.join(".sporo/blobs")).unwrap();
        #[cfg(unix)]
        if real == volume {
            fs::create_dir(&volume).unwrap();
            std::os::unix::fs::symlink(&volume, &vault).unwrap();
        }
        let row = VaultInbox::open(vault.clone())
            .unwrap()
            .put_batch(&[b"row"])
            .unwrap()[0];
        assert!(vault.join(row.to_string()).is_file());
        refused(vault.clone());
        refused(root.join(".sporo/blobs/../vault"));
        refused(root.join(".sporo/vault/../vault/."));
        refused(root.join(".sporo/VAULT"));
        #[cfg(unix)]
        {
            let link = root.join("link");
            std::os::unix::fs::symlink(&vault, &link).unwrap();
            refused(link);
            refused(real);
        }
        Folder::open(root.join(".sporo/blobs"))
            .unwrap()
            .put(b"shared")
            .unwrap();
        fs::remove_dir_all(&root).unwrap();
    }
}
