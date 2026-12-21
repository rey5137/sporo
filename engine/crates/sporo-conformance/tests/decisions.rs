//! Queue and log integration (AC-M1-12, L-4).
use sporo_store_sqlite::Sqlite;

/// AC-M1-12
#[test]
fn decision_log_first_write_wins() {
    sporo_conformance::decisions(
        || Sqlite::memory().unwrap(),
        sporo_queue_mem::Queue::default(),
    );
}
