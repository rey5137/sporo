//! Driver-free public constructors (AC-M1-36, L-6).
use sporo_core::store::{Layout, MetaStore};
use sporo_store_sqlite::Sqlite;

#[test]
fn open_without_driver() {
    assert_eq!(Sqlite::memory().unwrap().layout(), Ok(Layout::V1));
    let path = std::env::temp_dir().join(format!("sporo-open-{}.db", std::process::id()));
    assert_eq!(Sqlite::open(&path).unwrap().layout(), Ok(Layout::V1));
    std::fs::remove_file(path).unwrap();
}
