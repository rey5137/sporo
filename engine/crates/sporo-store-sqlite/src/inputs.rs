//! Atomic ownership checks and the train-only input reader (R-STO-06, INV-2, D-70).
use super::*;
use sporo_core::{
    hash::{Field, InputHash, hash_tuple},
    input::Case,
    wire::{canonical, decode},
};
use std::collections::BTreeSet;

struct Payload {
    line: usize,
    hash: InputHash,
    bytes: Vec<u8>,
}

type Tags = BTreeMap<Sha256, BTreeMap<String, String>>;

pub struct InputRow {
    id: String,
    payload: Payload,
    explicit: Option<serde_json::Value>,
    units: BTreeMap<String, Sha256>,
    tags: Tags,
}

impl InputRow {
    /// Derive every ownership claim from the same payload that will be published (D-70).
    pub fn new(line: usize, bytes: &[u8]) -> std::result::Result<Self, ImportError> {
        let invalid = |e| ImportError::Invalid(line, e);
        let mut data = decode(bytes).map_err(invalid)?;
        let (case, explicit) = Case::parse_row(&mut data).map_err(invalid)?;
        let encode =
            |v: &serde_json::Value| canonical(v).map_err(|e| invalid(format!("{} {e}", case.case)));
        let payload = encode(&data)?;
        let hash = InputHash(
            hash_tuple("sporo/input/v1", &[Field::Bytes(&payload)]).expect("fixed input tag"),
        );
        let mut units = BTreeMap::new();
        let mut by_hash = Tags::new();
        for unit in case.units {
            let tags = encode(&serde_json::json!(unit.tags))?;
            let digest = Sha256::digest(&tags);
            by_hash.insert(digest, unit.tags);
            units.insert(unit.id, digest);
        }
        let bytes = if let Some(value) = &explicit {
            data["split"] = value.clone();
            encode(&data)?
        } else {
            payload
        };
        Ok(Self {
            id: case.case,
            payload: Payload { line, hash, bytes },
            explicit,
            units,
            tags: by_hash,
        })
    }
}

#[derive(Debug)]
pub enum ImportError {
    Invalid(usize, String),
    RowSplit(usize, String, serde_json::Value),
    Changed(usize, String),
    CaseSplit(usize, String),
    UnitSplit(usize, String),
    UnitTags(usize, String),
    Store(Error),
}

impl From<Error> for ImportError {
    fn from(e: Error) -> Self {
        Self::Store(e)
    }
}

/// Track the first occurrence in file order, independently of the order of case ids.
pub struct InputBatch {
    split: Split,
    cases: BTreeMap<String, Payload>,
    units: BTreeMap<String, (usize, Sha256)>,
    tags: Tags,
}

impl InputBatch {
    pub fn new(split: Split) -> Self {
        Self {
            split,
            cases: BTreeMap::new(),
            units: BTreeMap::new(),
            tags: Tags::new(),
        }
    }

    pub fn add(&mut self, input: InputRow) -> std::result::Result<(), ImportError> {
        let InputRow {
            id,
            payload: row,
            explicit,
            units,
            tags,
        } = input;
        if let Some(value) = explicit
            && value != serde_json::json!(self.split)
        {
            return Err(ImportError::RowSplit(row.line, id, value));
        }
        if let Some(old) = self.cases.get(&id) {
            if old.hash != row.hash {
                return Err(ImportError::Changed(row.line, id));
            }
            return Ok(());
        }
        for (unit, digest) in &units {
            if self.units.get(unit).is_some_and(|(_, old)| old != digest) {
                return Err(ImportError::UnitTags(row.line, unit.clone()));
            }
        }
        self.tags.extend(tags);
        for (unit, digest) in units {
            self.units.entry(unit).or_insert((row.line, digest));
        }
        self.cases.insert(id, row);
        Ok(())
    }
}

impl Sqlite {
    pub fn import_inputs(
        &mut self,
        blobs: &mut dyn BlobStore,
        batch: &InputBatch,
    ) -> std::result::Result<usize, ImportError> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        let owner = match batch.split {
            Split::Train => "train",
            Split::Promotion => "promotion",
        };
        let mut new_cases = Vec::new();
        let mut new_units = Vec::new();
        // Hold the writer lock across preflight and publication. A conflict must
        // not leave even a blob behind or fetch another split's payload.
        for (id, row) in &batch.cases {
            let old: Option<(String, String)> = tx
                .query_row(
                    "SELECT input_hash,split FROM input_cases WHERE case_id=?",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db)?;
            if let Some((hash, stored)) = old {
                if hash != row.hash.0.to_string() {
                    return Err(ImportError::Changed(row.line, id.clone()));
                }
                if stored != owner {
                    return Err(ImportError::CaseSplit(row.line, id.clone()));
                }
                continue;
            }
            new_cases.push((id, row));
        }
        for (unit, &(line, digest)) in &batch.units {
            let stored: Option<(String, String)> = tx
                .query_row(
                    "SELECT split,tags_hash FROM input_units WHERE unit_id=?",
                    [unit],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db)?;
            if let Some((other, tags)) = stored {
                if other != owner {
                    return Err(ImportError::UnitSplit(line, unit.clone()));
                }
                if tags != digest.to_string() {
                    return Err(ImportError::UnitTags(line, unit.clone()));
                }
            } else {
                new_units.push((unit, digest));
            }
        }
        // Index tag combinations once, without storing any case or unit ids.
        // Reimporting an earlier V1 split also fills the index.
        if batch.split == Split::Promotion {
            tx.execute_batch(include_str!("promotion_tags.sql"))
                .map_err(db)?;
            let mut insert = tx
                .prepare(
                    "INSERT INTO promotion_tags SELECT ?1,?2,?3
                 WHERE NOT EXISTS (SELECT 1 FROM promotion_tags WHERE tags_hash=?1 AND name=?2)",
                )
                .map_err(db)?;
            for (digest, tags) in &batch.tags {
                for (name, value) in tags {
                    insert
                        .execute(params![digest.to_string(), name, value])
                        .map_err(db)?;
                }
            }
        }
        if new_cases.is_empty() {
            tx.commit().map_err(db)?;
            return Ok(0);
        }
        for (unit, digest) in new_units {
            tx.execute(
                "INSERT INTO input_units VALUES(?,?,?)",
                params![unit, digest.to_string(), owner],
            )
            .map_err(db)?;
        }
        for (id, row) in &new_cases {
            tx.execute(
                "INSERT INTO input_cases VALUES(?,?,?)",
                params![id, row.hash.0.to_string(), owner],
            )
            .map_err(db)?;
        }
        // A digest may already belong to a different fact. Roll back only our
        // new blobs, under the same writer lock. Crash leftovers use R-STO-04.
        let existing: BTreeSet<_> = blobs.list()?.into_iter().collect();
        let mut created = Vec::new();
        let result = new_cases.iter().try_for_each(|(_, row)| {
            let row_hash = Sha256::digest(&row.bytes);
            if !existing.contains(&row_hash) {
                created.push(row_hash);
            }
            if blobs.put(&row.bytes)? != row_hash {
                return Err(Error::Corrupt);
            }
            let fact = Fact::Input {
                input_hash: row.hash,
                row_hash,
                origin: "import".into(),
                day: String::new(),
                niche: String::new(),
                split: batch.split.clone(),
            };
            Self::insert_in(
                &tx,
                blobs,
                &fact,
                PrimaryBlob::Written(row_hash),
                &[],
                Some(i64::MAX),
                0,
            )
        });
        if let Err(e) = result {
            for hash in created {
                let _ = blobs.remove(hash);
            }
            return Err(e.into());
        }
        tx.commit().map_err(db)?;
        Ok(new_cases.len())
    }

    /// INV-2. Explicit fixtures need only ownership, never a stored input or its blob.
    pub fn promotion_case(&self, id: &str) -> Result<bool> {
        self.0
            .prepare_cached("SELECT 1 FROM input_cases WHERE case_id=? AND split='promotion'")
            .map_err(db)?
            .exists([id])
            .map_err(db)
    }

    pub fn promotion_unit(&self, id: &str) -> Result<bool> {
        self.0
            .prepare_cached("SELECT 1 FROM input_units WHERE unit_id=? AND split='promotion'")
            .map_err(db)?
            .exists([id])
            .map_err(db)
    }

    /// Filter in SQL, before opening any blob or deserializing a fact (INV-2).
    pub fn train_inputs(&self, blobs: &dyn BlobStore) -> Result<Vec<Vec<u8>>> {
        let mut stmt = self
            .0
            .prepare(
                "SELECT f.blob_hash FROM input_cases c JOIN inputs i ON i.input_hash=c.input_hash
             JOIN facts f ON f.id=i.fact
             WHERE c.split='train' AND i.split='train' AND f.collected=0 AND f.expires_at>0
             ORDER BY c.case_id",
            )
            .map_err(db)?;
        stmt.query_map([], |r| r.get::<_, String>(0))
            .map_err(db)?
            .map(|hash| blobs.get(reference(&hash.map_err(db)?)?))
            .collect()
    }
}

#[cfg(feature = "test-support")]
impl Sqlite {
    pub fn test_promotion_input(&self, blobs: &dyn BlobStore, case: &str) -> Result<Vec<u8>> {
        let hash:String=self.0.query_row(
            "SELECT f.blob_hash FROM input_cases c JOIN inputs i ON i.input_hash=c.input_hash
             JOIN facts f ON f.id=i.fact WHERE c.case_id=?1 AND c.split='promotion' AND i.split='promotion'",
            [case], |r|r.get(0)).map_err(db)?;
        blobs.get(reference(&hash)?)
    }
    pub fn test_settings_hash(&self, hash: &str) -> Result<String> {
        self.0
            .query_row(
                "SELECT test_settings_hash FROM promotion_tests WHERE promotion_set_hash=?1",
                [hash],
                |r| r.get(0),
            )
            .map_err(db)
    }
}

/// R-M1-03. Return only counts for the plan's declared strata. No store creation,
/// layout initialization, case access or blob store handle.
pub fn promotion_counts(
    path: &Path,
    tag: Option<&str>,
    names: &[String],
) -> Result<Option<BTreeMap<String, usize>>> {
    if !path
        .try_exists()
        .map_err(|e| Error::Backend(e.to_string()))?
    {
        return Ok(None);
    }
    let mut db_conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(db)?;
    let tx = db_conn.transaction().map_err(db)?;
    version(&tx)?;
    let total: usize = tx
        .query_row(
            "SELECT count(*) FROM input_units WHERE split='promotion'",
            [],
            |r| r.get(0),
        )
        .map_err(db)?;
    if total == 0 {
        return Ok(None);
    }
    let Some(tag) = tag else {
        return Ok(Some(BTreeMap::from([("all".into(), total)])));
    };
    let reimport = || {
        Error::Backend(format!(
            "reimport promotion inputs with declared {tag} tags"
        ))
    };
    let indexed: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='promotion_tags')",
        [], |r| r.get(0),
    ).map_err(db)?;
    if !indexed {
        return Err(reimport());
    }
    let mut query = tx
        .prepare(
            "SELECT count(*) FROM input_units JOIN promotion_tags USING(tags_hash)
        WHERE split='promotion' AND name=? AND value=?",
        )
        .map_err(db)?;
    let mut counts = BTreeMap::new();
    for name in names {
        let n: usize = query
            .query_row(params![tag, name], |r| r.get(0))
            .map_err(db)?;
        counts.insert(name.clone(), n);
    }
    let declared = counts.values().sum::<usize>();
    if declared < total {
        // Only an absent index entry can be repaired by reimporting immutable tags.
        let missing: usize = tx
            .query_row(
                "SELECT count(*) FROM input_units u WHERE split='promotion'
             AND NOT EXISTS (SELECT 1 FROM promotion_tags t WHERE t.tags_hash=u.tags_hash)",
                [],
                |r| r.get(0),
            )
            .map_err(db)?;
        if missing > 0 {
            return Err(reimport());
        }
        return Err(Error::Backend(format!(
            "{} promotion units have an undeclared {tag} value",
            total - declared
        )));
    }
    Ok(Some(counts))
}

impl sporo_core::season::TrainInputs for Sqlite {
    fn train_hashes(&self, now: i64) -> Result<Vec<InputHash>> {
        let mut stmt = self
            .0
            .prepare(
                "SELECT c.input_hash FROM input_cases c JOIN inputs i ON i.input_hash=c.input_hash
 JOIN facts f ON f.id=i.fact WHERE c.split='train' AND i.split='train' AND f.collected=0
 AND (f.expires_at>? OR f.expires_at=9223372036854775807) ORDER BY c.case_id",
            )
            .map_err(db)?;
        stmt.query_map([now], |r| r.get::<_, String>(0))
            .map_err(db)?
            .map(|hash| reference(&hash.map_err(db)?).map(InputHash))
            .collect()
    }
}
