//! Historical promotion attempts (D-60).
use super::*;

pub const PUBLIC: &str = "2bc7eac266fa3c924eebd6a0ac4dc9e1cdfbaa5f1e4b9909168ad0150ab2b71b";

pub struct Attempt {
    pub candidate: String,
    pub hash: String,
    pub settings: Sha256,
    pub verdict: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GuardError {
    Spent,
    /// Another test holds this run or changed the set.
    Claimed,
    /// The run is unknown, unfinished or abandoned.
    Run,
    Store(Error),
}
impl GuardError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Spent => "SP0059",
            Self::Run => "SP0076",
            Self::Claimed => "SP0080",
            Self::Store(_) => "SP0004",
        }
    }
}

impl From<Error> for GuardError {
    fn from(e: Error) -> Self {
        Self::Store(e)
    }
}

pub(super) fn spent(c: &Connection, hash: &str) -> Result<bool> {
    if hash == PUBLIC {
        return Ok(true);
    }
    c.prepare_cached("SELECT 1 FROM promotion_tests WHERE promotion_set_hash=?1")
        .map_err(db)?
        .exists([hash])
        .map_err(db)
}

impl Sqlite {
    pub fn import_history(&mut self, rows: &[Attempt]) -> Result<()> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        const SOURCE_MVP: u8 = 0;
        let origin = format!("mvp{SOURCE_MVP}");
        for row in rows {
            let candidate = format!("{origin}/{}", row.candidate);
            let settings = row.settings.to_string();
            tx.execute(
                "INSERT INTO promotion_tests SELECT ?1,?2,?3,?4 WHERE NOT EXISTS (
                SELECT 1 FROM promotion_tests WHERE candidate=?1 AND promotion_set_hash=?2
                AND test_settings_hash=?3 AND verdict=?4)",
                params![candidate, row.hash, settings, row.verdict],
            )
            .map_err(db)?;
        }
        tx.execute(
            "INSERT INTO promotion_tests SELECT ?2,?1,NULL,'public' WHERE NOT EXISTS
            (SELECT 1 FROM promotion_tests WHERE promotion_set_hash=?1 AND candidate=?2)",
            params![PUBLIC, origin],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn promotion_set_spent(&self, hash: &str) -> Result<bool> {
        spent(&self.0, hash)
    }

    pub fn guard_new_promotion(&self, hash: &str) -> std::result::Result<(), GuardError> {
        if self.promotion_set_spent(hash)? {
            return Err(GuardError::Spent);
        }
        Ok(())
    }
}

#[test]
fn duplicate_history() {
    let mut store = Sqlite::memory().unwrap();
    let row = Attempt {
        candidate: "a".repeat(64),
        hash: PUBLIC.into(),
        settings: Sha256::digest(b"settings"),
        verdict: "fail".into(),
    };
    store.import_history(&[]).unwrap();
    for _ in 0..2 {
        store.import_history(std::slice::from_ref(&row)).unwrap();
        let count: i64 = store
            .0
            .query_row("SELECT count(*) FROM promotion_tests", [], |r| r.get(0))
            .unwrap();
        // One public marker and one historical test, both immutable.
        assert_eq!(count, 2);
    }
}
