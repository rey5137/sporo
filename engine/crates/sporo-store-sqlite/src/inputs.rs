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
    units: Vec<String>,
    /// The identity the row's set had before import (D-60).
    set: Option<String>,
}

impl Payload {
    /// The stored row may differ from this one only in its optional split (D-70).
    fn stored_as(&self, row: Sha256) -> Result<Vec<u8>> {
        if Sha256::digest(&self.bytes) == row {
            return Ok(self.bytes.clone());
        }
        let mut data = decode(&self.bytes).map_err(|_| Error::Corrupt)?;
        let fields = data.as_object_mut().ok_or(Error::Corrupt)?;
        if fields.remove("split").is_none() {
            fields.insert("split".into(), serde_json::json!(Split::Promotion));
        }
        let bytes = canonical(&data).map_err(|_| Error::Corrupt)?;
        if Sha256::digest(&bytes) != row {
            return Err(Error::Corrupt);
        }
        Ok(bytes)
    }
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
        let set = case.set_hash().map(str::to_owned);
        let ids = case.units.iter().map(|u| u.id.clone()).collect();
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
            payload: Payload {
                line,
                hash,
                bytes,
                units: ids,
                set,
            },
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
    /// A new promotion row of a tested set, or one that measures a claimed unit again (D-79).
    Spent(usize, String),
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

enum Sink<'a> {
    Shared(&'a mut dyn BlobStore),
    Vault(&'a mut dyn VaultWriter),
}

/// The insert of a vault row must not reach any blob store (INV-2).
struct NoBlobs;
impl BlobStore for NoBlobs {
    fn put(&mut self, _: &[u8]) -> Result<Sha256> {
        Err(Error::Corrupt)
    }
    fn get(&self, _: Sha256) -> Result<Vec<u8>> {
        Err(Error::Corrupt)
    }
    fn list(&self) -> Result<Vec<Sha256>> {
        Err(Error::Corrupt)
    }
    fn remove(&mut self, _: Sha256) -> Result<()> {
        Err(Error::Corrupt)
    }
}

impl Sqlite {
    /// Import train rows into the shared blob store.
    pub fn import_inputs(
        &mut self,
        blobs: &mut dyn BlobStore,
        batch: &InputBatch,
    ) -> std::result::Result<usize, ImportError> {
        if batch.split != Split::Train {
            return Err(Error::Corrupt.into());
        }
        self.import(Sink::Shared(blobs), batch)
    }

    /// Import promotion rows into the vault only (D-79). A repeat also restores missing rows.
    pub fn import_promotion(
        &mut self,
        vault: &mut dyn VaultWriter,
        batch: &InputBatch,
    ) -> std::result::Result<usize, ImportError> {
        if batch.split != Split::Promotion {
            return Err(Error::Corrupt.into());
        }
        self.import(Sink::Vault(vault), batch)
    }

    fn import(
        &mut self,
        sink: Sink,
        batch: &InputBatch,
    ) -> std::result::Result<usize, ImportError> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        let owner = match batch.split {
            Split::Train => "train",
            Split::Promotion => "promotion",
        };
        let mut new_cases = Vec::new();
        let mut new_units = Vec::new();
        let mut present = Vec::new();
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
                present.push(row);
                continue;
            }
            // A row already stored stays a no-op. Its set may have become spent since.
            if batch.split == Split::Promotion
                && claims::used(
                    &tx,
                    row.set.as_deref(),
                    row.units.iter().map(String::as_str),
                )?
            {
                return Err(ImportError::Spent(row.line, id.clone()));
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
            let mut insert = tx
                .prepare(
                    "INSERT INTO promotion_rows SELECT ?1,?2,?3
                 WHERE NOT EXISTS (SELECT 1 FROM promotion_rows WHERE unit_id=?1 AND input_hash=?2)",
                )
                .map_err(db)?;
            for row in batch.cases.values() {
                let hash = row.hash.0.to_string();
                for unit in &row.units {
                    insert.execute(params![unit, hash, row.set]).map_err(db)?;
                }
            }
        }
        if new_cases.is_empty() && batch.split == Split::Train {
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
        match sink {
            Sink::Shared(blobs) => Self::save_shared(&tx, blobs, &new_cases)?,
            Sink::Vault(vault) => {
                if let Err(e) = Self::save_vault(&tx, vault, &new_cases, &present) {
                    vault.rollback();
                    return Err(e.into());
                }
            }
        }
        tx.commit().map_err(db)?;
        Ok(new_cases.len())
    }

    fn save_shared(
        tx: &Connection,
        blobs: &mut dyn BlobStore,
        rows: &[(&String, &Payload)],
    ) -> Result<()> {
        // A digest may already belong to a different fact. Roll back only our
        // new blobs, under the same writer lock. Crash leftovers use R-STO-04.
        let existing: BTreeSet<_> = blobs.list()?.into_iter().collect();
        let mut created = Vec::new();
        let result = rows.iter().try_for_each(|(_, row)| {
            let row_hash = Sha256::digest(&row.bytes);
            if !existing.contains(&row_hash) {
                created.push(row_hash);
            }
            if blobs.put(&row.bytes)? != row_hash {
                return Err(Error::Corrupt);
            }
            Self::insert_row(tx, blobs, row, row_hash, Split::Train)
        });
        if result.is_err() {
            for hash in created {
                let _ = blobs.remove(hash);
            }
        }
        result
    }

    fn save_vault(
        tx: &Connection,
        vault: &mut dyn VaultWriter,
        rows: &[(&String, &Payload)],
        present: &[&Payload],
    ) -> Result<()> {
        let mut stored = tx
            .prepare(
                "SELECT f.blob_hash FROM inputs i JOIN facts f ON f.id=i.fact
                 WHERE i.input_hash=? AND f.collected=0",
            )
            .map_err(db)?;
        let mut repairs = Vec::new();
        for row in present {
            let hash: Option<String> = stored
                .query_row([row.hash.0.to_string()], |r| r.get(0))
                .optional()
                .map_err(db)?;
            if let Some(hash) = hash {
                repairs.push(row.stored_as(reference(&hash)?)?);
            }
        }
        let mut data: Vec<&[u8]> = rows.iter().map(|(_, row)| row.bytes.as_slice()).collect();
        data.extend(repairs.iter().map(Vec::as_slice));
        let hashes = vault.put_batch(&data)?;
        if hashes.len() != data.len()
            || hashes
                .iter()
                .zip(&data)
                .any(|(&hash, bytes)| hash != Sha256::digest(bytes))
        {
            return Err(Error::Corrupt);
        }
        for ((_, row), hash) in rows.iter().zip(hashes) {
            Self::insert_row(tx, &NoBlobs, row, hash, Split::Promotion)?;
        }
        Ok(())
    }

    fn insert_row(
        tx: &Connection,
        blobs: &dyn BlobStore,
        row: &Payload,
        row_hash: Sha256,
        split: Split,
    ) -> Result<()> {
        let fact = Fact::Input {
            input_hash: row.hash,
            row_hash,
            origin: "import".into(),
            day: String::new(),
            niche: String::new(),
            split,
        };
        Self::insert_in(
            tx,
            blobs,
            &fact,
            PrimaryBlob::Written(row_hash),
            &[],
            Some(i64::MAX),
            0,
        )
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
    /// Give a stored promotion input an end date. Imports have none (D-70).
    pub fn test_expire(&self, input: InputHash, end: i64) -> Result<()> {
        let changed = self
            .0
            .execute_batch("DROP TRIGGER immutable_facts")
            .and_then(|_| {
                self.0.execute(
                    "UPDATE facts SET expires_at=?2 WHERE id=(SELECT fact FROM inputs
                     WHERE input_hash=?1 AND split='promotion')",
                    params![input.0.to_string(), end],
                )
            })
            .map_err(db)?;
        if changed == 1 {
            Ok(())
        } else {
            Err(Error::Missing)
        }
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
    let table = |name: &str| -> Result<bool> {
        tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?)",
            [name],
            |r| r.get(0),
        )
        .map_err(db)
    };
    // D-79. Skip a claimed unit and one whose rows are all spent. A store opened before claims
    // existed has neither, and a unit from then counts until a reimport records its rows.
    let fresh = if table("promotion_rows")? {
        &format!(
            "split='promotion' AND unit_id NOT IN (SELECT unit_id FROM promotion_claimed_units)
             AND (unit_id NOT IN (SELECT unit_id FROM promotion_rows)
               OR unit_id IN (SELECT unit_id FROM promotion_rows WHERE input_hash NOT IN (
                 SELECT input_hash FROM promotion_rows WHERE set_hash='{}'
                   OR set_hash IN (SELECT promotion_set_hash FROM promotion_tests)
                   OR unit_id IN (SELECT unit_id FROM promotion_claimed_units))))",
            crate::promotion::PUBLIC
        )
    } else {
        "split='promotion'"
    };
    let total: usize = tx
        .query_row(
            &format!("SELECT count(*) FROM input_units WHERE {fresh}"),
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
    if !table("promotion_tags")? {
        return Err(reimport());
    }
    let mut query = tx
        .prepare(&format!(
            "SELECT count(*) FROM input_units JOIN promotion_tags USING(tags_hash)
        WHERE {fresh} AND name=? AND value=?"
        ))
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
                &format!(
                    "SELECT count(*) FROM input_units u WHERE {fresh}
             AND NOT EXISTS (SELECT 1 FROM promotion_tags t WHERE t.tags_hash=u.tags_hash)"
                ),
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
