//! SQLite metadata and decision history (R-STO-01..07, R-IFC-09).
use rusqlite::{Connection, OptionalExtension, TransactionBehavior::Immediate, params};
use sporo_core::{
    hash::{JobKey, SettingsHash, Sha256, SimId},
    store::*,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
mod batches;
pub mod claims;
mod facts;
pub mod inputs;
pub mod promotion;
#[cfg(test)]
mod tests;

pub struct Sqlite(Connection);
fn db(e: rusqlite::Error) -> Error {
    Error::Backend(e.to_string())
}
fn version(c: &Connection) -> Result<Layout> {
    let mut stmt = c.prepare("SELECT version FROM layout").map_err(db)?;
    let mut rows = stmt.query([]).map_err(db)?;
    let v: i64 = rows
        .next()
        .map_err(db)?
        .ok_or(Error::Corrupt)?
        .get(0)
        .map_err(db)?;
    if rows.next().map_err(db)?.is_some() {
        return Err(Error::Corrupt);
    }
    Layout::try_from(v)
}
impl Sqlite {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::connect(Connection::open(path).map_err(db)?)
    }
    pub fn memory() -> Result<Self> {
        Self::connect(Connection::open_in_memory().map_err(db)?)
    }
    /// Read a store without creating or changing a file. Every write fails.
    pub fn read_only(path: impl AsRef<Path>) -> Result<Self> {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY;
        let c = Connection::open_with_flags(path, flags).map_err(db)?;
        version(&c)?;
        Ok(Self(c))
    }
    fn connect(mut c: Connection) -> Result<Self> {
        let tx = c.transaction_with_behavior(Immediate).map_err(db)?;
        let empty: bool = tx
            .query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table')",
                [],
                |r| r.get(0),
            )
            .map_err(db)?;
        if empty {
            tx.execute_batch(include_str!("layout.sql")).map_err(db)?;
            tx.execute("INSERT INTO layout VALUES(1,?)", [Layout::V2 as i64])
                .map_err(db)?;
            let mut stmt = tx
                .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
                .map_err(db)?;
            for table in stmt.query_map([], |r| r.get::<_, String>(0)).map_err(db)? {
                let t = table.map_err(db)?;
                if matches!(t.as_str(), "layout" | "orphans" | "result_index") {
                    continue;
                }
                // REPLACE can bypass DELETE triggers on other connections. Guard every
                // unique key in addition to rowid (also the INTEGER PRIMARY KEY).
                let extra = match t.as_str() {
                    "facts" => "OR (kind=NEW.kind AND digest=NEW.digest)",
                    "edges" => "OR (source=NEW.source AND kind=NEW.kind AND digest=NEW.digest)",
                    "blob_references" => "OR (fact=NEW.fact AND hash=NEW.hash)",
                    "result_runs" => "OR (fact=NEW.fact AND run_key=NEW.run_key)",
                    "unit_sources" => "OR (fact=NEW.fact AND result_set=NEW.result_set)",
                    "result_groups" => {
                        "OR (output_hash=NEW.output_hash AND simulator_id=NEW.simulator_id
                             AND settings_hash=NEW.settings_hash)"
                    }
                    "input_cases" => "OR case_id=NEW.case_id",
                    "input_units" => "OR unit_id=NEW.unit_id",
                    "decisions" => "OR id=NEW.id",
                    "jobs" => "OR job_key=NEW.job_key",
                    "devices" => "OR device_key=NEW.device_key",
                    _ => "",
                };
                tx.execute_batch(&format!(
                    "CREATE TRIGGER guard_{t}_insert BEFORE INSERT ON {t}
                     WHEN EXISTS(SELECT 1 FROM {t} WHERE rowid=NEW.rowid {extra})
                     BEGIN SELECT RAISE(ABORT,'immutable fact'); END;"
                ))
                .map_err(db)?;
                for action in ["UPDATE", "DELETE"] {
                    if action == "UPDATE" && matches!(t.as_str(), "facts" | "season_progress") {
                        continue;
                    }
                    tx.execute_batch(&format!(
                        "CREATE TRIGGER guard_{t}_{action} BEFORE {action} ON {t}
                         BEGIN SELECT RAISE(ABORT,'immutable fact'); END;"
                    ))
                    .map_err(db)?;
                }
            }
        }
        version(&tx)?;
        tx.execute_batch(include_str!("promotion_claims.sql"))
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(Self(c))
    }
}

fn kind(i: usize) -> Result<Kind> {
    Kind::ALL.get(i).copied().ok_or(Error::Corrupt)
}
fn retained(c: &Connection, now: i64) -> Result<BTreeSet<Sha256>> {
    let mut query = c.prepare("SELECT f.digest FROM season_progress p JOIN facts f ON f.id=p.fact WHERE f.collected=0 AND p.stage<?").map_err(db)?;
    let open = query
        .query_map([Stage::Closed as u8], |row| row.get::<_, String>(0))
        .map_err(db)?
        .map(|digest| reference(&digest.map_err(db)?))
        .collect::<Result<_>>()?;
    let mut keep = reachable(&snapshot(c)?, now, &open);
    let mut records = c
        .prepare(
            "SELECT f.blob_hash,d.result FROM decisions d JOIN seasons s ON d.season=s.season_id
        JOIN facts f ON f.id=s.fact WHERE d.kind='simulator diverged' AND f.collected=0",
        )
        .map_err(db)?;
    let mut rows = records.query([]).map_err(db)?;
    while let Some(row) = rows.next().map_err(db)? {
        if keep.contains(&reference(&row.get::<_, String>(0).map_err(db)?)?) {
            keep.insert(reference(&row.get::<_, String>(1).map_err(db)?)?);
        }
    }
    Ok(keep)
}

fn snapshot(c: &Connection) -> Result<BTreeMap<Key, Row>> {
    select_rows(c, None)
}
fn select_rows(c: &Connection, key: Option<Key>) -> Result<BTreeMap<Key, Row>> {
    use Status::*;
    let mut out = BTreeMap::new();
    let filter = if key.is_some() {
        " AND f.kind=? AND f.digest=?"
    } else {
        ""
    };
    let mut stmt = c
        .prepare(&format!(
            "SELECT f.kind,f.digest,blob_hash,status,expires_at,e.kind,e.digest,f.payload
         FROM facts f LEFT JOIN edges e ON e.source=f.id
         AND (f.kind NOT IN ({units},{score}) OR NOT EXISTS(
            SELECT 1 FROM facts t WHERE t.kind=e.kind AND t.digest=e.digest AND t.collected=1)) WHERE f.collected=0{filter} ORDER BY f.kind,f.digest,e.kind,e.digest",units=Kind::Units as u8,score=Kind::Score as u8
        ))
        .map_err(db)?;
    let mut rows = match key {
        Some(Key(k, h)) => stmt.query(params![k as u8, h.to_string()]),
        None => stmt.query([]),
    }
    .map_err(db)?;
    while let Some(r) = rows.next().map_err(db)? {
        let hash = |i: usize| reference(&r.get::<_, String>(i).map_err(db)?);
        let k = kind(r.get(0).map_err(db)?)?;
        let status = *[Saved, Live, Proposed, Confirmed, Current, Pinned, Retired]
            .get(r.get::<_, usize>(3).map_err(db)?)
            .ok_or(Error::Corrupt)?;
        let row = out.entry(Key(k, hash(1)?)).or_insert(Row {
            fact: batches::decode(Key(k, hash(1)?), &r.get::<_, Vec<u8>>(7).map_err(db)?)?,
            kind: k,
            blob: hash(2)?,
            status,
            expires_at: r.get(4).map_err(db)?,
            links: vec![],
        });
        if let Some(target) = r.get::<_, Option<usize>>(5).map_err(db)? {
            row.links.push(Key(kind(target)?, hash(6)?))
        }
    }
    // Only live sources participate in reachability. Historical provenance survives collection.
    if key.is_none_or(|k| k.0 == Kind::Run) {
        let mut sources = c
            .prepare(
                "SELECT r.run_key,f.digest FROM result_runs r JOIN facts f ON f.id=r.fact
            WHERE f.collected=0 AND (?1 IS NULL OR r.run_key=?1) ORDER BY r.run_key,f.digest",
            )
            .map_err(db)?;
        let mut links = sources.query([key.map(|k| k.1.to_string())]).map_err(db)?;
        while let Some(row) = links.next().map_err(db)? {
            let hash = |i: usize| reference(&row.get::<_, String>(i).map_err(db)?);
            if let Some(run) = out.get_mut(&Key(Kind::Run, hash(0)?)) {
                run.links.push(Key(Kind::Result, hash(1)?));
            }
        }
    }
    Ok(out)
}
// Equal content can come back from other producers, so each save adds its own sources (R-STO-04).
fn record_sources(c: &Connection, id: i64, fact: &Fact, links: &[Key]) -> Result<()> {
    match fact {
        Fact::Units { .. } => {
            if links.iter().any(|link| link.0 != Kind::Result) {
                return Err(Error::Corrupt);
            }
            let mut set: Vec<_> = links.iter().map(|key| key.1.to_string()).collect();
            set.sort();
            set.dedup();
            c.execute(
                "INSERT INTO unit_sources SELECT ?1,?2 WHERE NOT EXISTS
                 (SELECT 1 FROM unit_sources WHERE fact=?1 AND result_set=?2)",
                params![id, set.join(",")],
            )
            .map_err(db)?;
        }
        Fact::Score { .. } => (),
        _ => return Ok(()),
    }
    for &Key(kind, hash) in links {
        c.execute(
            "INSERT INTO edges SELECT ?1,?2,?3 WHERE NOT EXISTS
              (SELECT 1 FROM edges WHERE source=?1 AND kind=?2 AND digest=?3)",
            params![id, kind as u8, hash.to_string()],
        )
        .map_err(db)?;
    }
    Ok(())
}

// Verify under the writer lock before exposing a root or one of its live calls.
fn check_publication(c: &Connection, b: &dyn BlobStore, key: Key, now: i64) -> Result<()> {
    let rows = snapshot(c)?;
    for hash in validate_publication(&rows, key, now)? {
        b.get(hash)?;
        c.execute("DELETE FROM orphans WHERE blob_hash=?", [hash.to_string()])
            .map_err(db)?;
    }
    Ok(())
}

enum PrimaryBlob<'a> {
    Batch(Sha256, &'a [u8]),
    Existing(Sha256),
    Written(Sha256),
}

impl Sqlite {
    fn existing(
        tx: &Connection,
        Key(k, h): Key,
        blob: Sha256,
        payload: &[u8],
    ) -> Result<Option<(i64, bool)>> {
        let old: Option<(i64, String, bool, Vec<u8>)> = tx
            .prepare_cached(
                "SELECT id,blob_hash,collected,payload FROM facts WHERE kind=? AND digest=?",
            )
            .map_err(db)?
            .query_row(params![k as u8, h.to_string()], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()
            .map_err(db)?;
        if let Some((_, original, _, saved)) = &old
            && (*original != blob.to_string() || *saved != payload)
        {
            return Err(Error::Conflict);
        }
        Ok(old.map(|(id, _, collected, _)| (id, collected)))
    }

    fn insert_in(
        tx: &Connection,
        b: &dyn BlobStore,
        fact: &Fact,
        primary: PrimaryBlob<'_>,
        links: &[Key],
        expiry: Option<i64>,
        now: i64,
    ) -> Result<()> {
        let Key(k, h) = fact.key();
        let (PrimaryBlob::Existing(blob)
        | PrimaryBlob::Written(blob)
        | PrimaryBlob::Batch(blob, _)) = primary;
        let payload = batches::payload(fact)?;
        let old = Self::existing(tx, fact.key(), blob, &payload)?;
        if matches!(k, Kind::Input | Kind::Pain | Kind::Call) != expiry.is_some() {
            return Err(Error::Corrupt);
        }
        let indefinite = matches!(fact, Fact::Input {origin,..} if matches!(origin.as_str(), "import" | "simulator"));
        if indefinite != (expiry == Some(i64::MAX)) {
            return Err(Error::Corrupt);
        }
        if let Fact::Input {
            row_hash, origin, ..
        } = fact
            && (*row_hash != blob || (origin != "import" && h != blob))
        {
            return Err(Error::Corrupt);
        }
        if k == Kind::Units && h != blob {
            return Err(Error::Corrupt);
        }
        let (mut blobs, mut dependencies) = references(fact);
        blobs.push(blob);
        blobs.sort();
        blobs.dedup();
        for &hash in &blobs {
            // Import verified the digest returned by put. Never reopen promotion bytes (INV-2).
            match primary {
                PrimaryBlob::Batch(..) => continue, // Verified together under this writer lock.
                PrimaryBlob::Written(_) if hash == blob => continue,
                _ if k == Kind::Result && hash == blob => continue,
                _ => {
                    b.get(hash)?;
                }
            }
        }
        if let Fact::Season { run_id, .. } = fact
            && (abandoned(tx, *run_id)? || claims::closed(tx, &run_id.to_string())?)
        {
            return Err(Error::InvalidTransition);
        }
        let result_data = if k == Kind::Result {
            batches::clear_timers(tx, &blobs)?;
            Some(match primary {
                PrimaryBlob::Batch(_, bytes) => std::borrow::Cow::Borrowed(bytes),
                _ => std::borrow::Cow::Owned(b.get(blob)?),
            })
        } else {
            None
        };
        let restoring = old.is_some_and(|(_, collected)| collected);
        let id = if let Some((id, collected)) = old {
            if collected {
                tx.execute("UPDATE facts SET collected=0 WHERE id=?", [id])
                    .map_err(db)?;
            }
            id
        } else {
            tx.prepare_cached("INSERT INTO facts(kind,digest,blob_hash,status,expires_at,payload) VALUES(?,?,?,0,?,?)").map_err(db)?.execute(
                params![k as u8, h.to_string(), blob.to_string(), expiry, payload],
            ).map_err(db)?;
            let id = tx.last_insert_rowid();
            facts::project(tx, id, blob, fact)?;
            if k == Kind::Season {
                tx.execute("INSERT INTO season_progress(fact) VALUES (?)", [id])
                    .map_err(db)?;
            }
            if let Fact::Result {
                simulator_id,
                settings_hash,
                ..
            } = fact
            {
                // Case hashes are packed in the payload and traversed by references().
                blobs.retain(|h| *h == blob || *h == simulator_id.0 || *h == settings_hash.0);
            }
            for hash in blobs {
                tx.prepare_cached("INSERT INTO blob_references VALUES(?,?)")
                    .map_err(db)?
                    .execute(params![id, hash.to_string()])
                    .map_err(db)?;
            }
            if !matches!(k, Kind::Result | Kind::Units | Kind::Score) {
                dependencies.extend(links);
            }
            dependencies.sort();
            dependencies.dedup();
            for Key(target, digest) in dependencies {
                tx.execute(
                    "INSERT INTO edges VALUES(?,?,?)",
                    params![id, target as u8, digest.to_string()],
                )
                .map_err(db)?;
            }
            id
        };
        if let Some(data) = result_data {
            batches::publish(tx, b, id, fact, &data, links, old.is_some() && !restoring)?;
        } else {
            record_sources(tx, id, fact, links)?;
        }
        // An interrupted unlink can leave a timer from a different fact sharing these bytes.
        tx.prepare_cached("DELETE FROM orphans WHERE blob_hash IN (SELECT hash FROM blob_references WHERE fact=?)").map_err(db)?.execute(
            [id]).map_err(db)?;
        // Restoring a result cannot publish a root or a live fossil's call.
        // Avoid a full retention scan for every such row.
        if (restoring && k != Kind::Result) || k == Kind::Call {
            check_publication(tx, b, fact.key(), now)?;
        }
        Ok(())
    }
}
impl MetaStore for Sqlite {
    fn results(
        &self,
        b: &dyn BlobStore,
        output: Sha256,
        sim: SimId,
        settings: SettingsHash,
        cases: &[Sha256],
    ) -> Result<Vec<Option<StoredResult>>> {
        let tx = self.0.unchecked_transaction().map_err(db)?;
        let results = batches::lookup(&tx, b, output, sim, settings, cases)?;
        tx.commit().map_err(db)?;
        Ok(results)
    }
    fn save_batch(
        &mut self,
        b: &mut dyn BlobStore,
        rows: &[(Fact, Vec<u8>)],
        shared: &[&[u8]],
        links: &[Key],
        now: i64,
    ) -> Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        if rows.iter().any(|(fact, _)| fact.import_only()) {
            return Err(Error::Corrupt);
        }
        let mut data = Vec::with_capacity(rows.len() + shared.len());
        data.extend(rows.iter().map(|(_, bytes)| bytes.as_slice()));
        data.extend_from_slice(shared);
        let hashes = b.put_batch(&data)?;
        if hashes.len() != data.len() {
            return Err(Error::Corrupt);
        }
        let mut needed = hashes.clone();
        needed.extend(rows.iter().flat_map(|(fact, _)| references(fact).0));
        needed.sort_unstable();
        needed.dedup();
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        // Collection can sweep even a just-reused blob between put_batch and this lock.
        if let Err(error) = b.verify(&needed) {
            // A changed reference can itself be missing. As for a single insert,
            // report a conflicting immutable row before a missing blob.
            for ((fact, _), &hash) in rows.iter().zip(&hashes) {
                let payload = batches::payload(fact)?;
                Self::existing(&tx, fact.key(), hash, &payload)?;
            }
            return Err(error);
        }
        for ((fact, bytes), hash) in rows.iter().zip(hashes) {
            Self::insert_in(
                &tx,
                b,
                fact,
                PrimaryBlob::Batch(hash, bytes),
                links,
                None,
                now,
            )?;
        }
        tx.commit().map_err(db)
    }

    fn layout(&self) -> Result<Layout> {
        version(&self.0)
    }
    fn insert(
        &mut self,
        b: &dyn BlobStore,
        fact: &Fact,
        blob: Sha256,
        links: &[Key],
        expiry: Option<i64>,
        now: i64,
    ) -> Result<()> {
        if fact.import_only() {
            return Err(Error::Corrupt);
        }
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        Self::insert_in(
            &tx,
            b,
            fact,
            PrimaryBlob::Existing(blob),
            links,
            expiry,
            now,
        )?;
        tx.commit().map_err(db)
    }
    fn propose(
        &mut self,
        b: &dyn BlobStore,
        fact: &Fact,
        blob: Sha256,
        links: &[Key],
        now: i64,
    ) -> Result<()> {
        if !matches!(fact, Fact::Fossil { .. }) {
            return Err(Error::Corrupt);
        }
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        let primary = PrimaryBlob::Existing(blob);
        Self::insert_in(&tx, b, fact, primary, links, None, now)?;
        let Key(kind, id) = fact.key();
        let new = tx
            .execute(
                "UPDATE facts SET status=? WHERE kind=? AND digest=? AND status=? AND collected=0",
                params![
                    Status::Proposed as u8,
                    kind as u8,
                    id.to_string(),
                    Status::Saved as u8
                ],
            )
            .map_err(db)?;
        if new == 1 {
            check_publication(&tx, b, fact.key(), now)?;
        }
        tx.commit().map_err(db)
    }
    fn read(&self, key: Key, now: i64) -> Result<Row> {
        let rows = if key.0 == Kind::Call {
            snapshot(&self.0)?
        } else {
            select_rows(&self.0, Some(key))?
        };
        if let Some(row) = rows.get(&key) {
            if expired(&rows, now).contains(&key) {
                return Err(Error::Expired(key.1));
            }
            return Ok(row.clone());
        }
        let past_deadline: bool = self
            .0
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM facts WHERE kind=? AND digest=? AND expires_at<=?)",
                params![key.0 as u8, key.1.to_string(), now],
                |r| r.get(0),
            )
            .map_err(db)?;
        Err(if past_deadline {
            Error::Expired(key.1)
        } else {
            Error::Missing
        })
    }
    fn keys(&self) -> Result<Vec<Key>> {
        Ok(snapshot(&self.0)?.into_keys().collect())
    }
    fn status(
        &mut self,
        b: &dyn BlobStore,
        key: Key,
        expected: Status,
        next: Status,
        now: i64,
    ) -> Result<()> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        if next == Status::Current
            && tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM elites e JOIN seasons s ON s.season_id=e.season
             JOIN seasons t ON t.run_id=s.run_id JOIN season_progress p ON p.fact=t.fact
             WHERE e.elite_id=? AND p.stage=?)",
                    params![key.1.to_string(), Stage::Abandoned as u8],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(db)?
        {
            return Err(Error::InvalidTransition);
        }
        if tx
            .execute(
                "UPDATE facts SET status=? WHERE kind=? AND digest=? AND status=? AND collected=0",
                params![next as u8, key.0 as u8, key.1.to_string(), expected as u8],
            )
            .map_err(db)?
            != 1
        {
            return Err(Error::InvalidTransition);
        }
        check_publication(&tx, b, key, now)?;
        tx.commit().map_err(db)
    }
    fn collect(&mut self, b: &mut dyn BlobStore, now: i64, grace: u64) -> Result<()> {
        let mut keys = b.list()?;
        keys.sort();
        let mark = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        let initial = retained(&mark, now)?;
        // A crash after unlink can leave only the orphan timer behind.
        {
            let mut stmt = mark
                .prepare("SELECT blob_hash FROM orphans ORDER BY blob_hash")
                .map_err(db)?;
            let timers = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(db)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db)?;
            for key in timers {
                let h = reference(&key)?;
                if initial.contains(&h)
                    || (keys.binary_search(&h).is_err() && b.get(h) == Err(Error::Missing))
                {
                    mark.execute("DELETE FROM orphans WHERE blob_hash=?", [key])
                        .map_err(db)?;
                }
            }
        }
        mark.commit().map_err(db)?;
        #[cfg(test)]
        tests::after_snapshot(b, now);
        for h in keys {
            if initial.contains(&h) {
                continue;
            }
            // R-STO-04. Publication takes the same writer lock, including its blob check.
            let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
            let key = h.to_string();
            if retained(&tx, now)?.contains(&h) {
                tx.execute("DELETE FROM orphans WHERE blob_hash=?", [key])
                    .map_err(db)?;
            } else {
                tx.execute(
                    "INSERT OR IGNORE INTO orphans VALUES(?,?)",
                    params![key, now],
                )
                .map_err(db)?;
                let since: i64 = tx
                    .query_row(
                        "SELECT first_seen FROM orphans WHERE blob_hash=?",
                        [&key],
                        |r| r.get(0),
                    )
                    .map_err(db)?;
                if now >= since && now.abs_diff(since) >= grace {
                    // A shared dependency may be swept before the primary blob. A promotion row
                    // lives in the vault, so an old shared copy goes without its fact (D-79).
                    tx.execute(
                        "UPDATE facts SET collected=1 WHERE id IN
                        (SELECT fact FROM blob_references WHERE hash=?)
                        AND id NOT IN (SELECT fact FROM inputs WHERE split='promotion')",
                        [&key],
                    )
                    .map_err(db)?;
                    // A case can be swept before its unrooted result file. Its raw hash
                    // is packed into the batch payload instead of a reference per case.
                    for id in batches::referencing_cases(&tx, h)? {
                        tx.execute("UPDATE facts SET collected=1 WHERE id=?", [id])
                            .map_err(db)?;
                    }
                    // Commit the tombstone before unlink. A surviving file is retried on the next scan.
                    tx.commit().map_err(db)?;
                    let guard = self.0.transaction_with_behavior(Immediate).map_err(db)?;
                    let restored: bool = guard
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM blob_references JOIN facts ON id=fact
                             WHERE hash=? AND collected=0
                             AND fact NOT IN (SELECT fact FROM inputs WHERE split='promotion'))",
                            [&key],
                            |r| r.get(0),
                        )
                        .map_err(db)?;
                    if !restored
                        && batches::referencing_cases(&guard, h)?.is_empty()
                        && !retained(&guard, now)?.contains(&h)
                    {
                        b.remove(h)?;
                    }
                    guard
                        .execute("DELETE FROM orphans WHERE blob_hash=?", [key])
                        .map_err(db)?;
                    guard.commit().map_err(db)?;
                    continue;
                }
            }
            tx.commit().map_err(db)?;
        }
        Ok(())
    }
}
fn insert_decision(c: &Connection, d: &Decision) -> Result<()> {
    let fields = params![
        d.id.to_string(),
        d.season.to_string(),
        d.job.0.to_string(),
        d.attempt,
        d.seq,
        d.kind,
        d.result.to_string()
    ];
    let inserted = c.execute(
        "INSERT INTO decisions SELECT ?1,?2,?3,?4,?5,?6,?7 WHERE NOT EXISTS (SELECT 1 FROM decisions WHERE id=?1)",
        fields,
    ).map_err(db)?;
    if inserted == 0 {
        let same: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM decisions WHERE id=?1 AND season=?2 AND job_key=?3
             AND attempt=?4 AND seq=?5 AND kind=?6 AND result=?7)",
                fields,
                |r| r.get(0),
            )
            .map_err(db)?;
        if !same {
            return Err(Error::Conflict);
        }
    }
    Ok(())
}

impl Sqlite {
    /// D-75. Use the same writer lock as planning, advancing and publishing.
    pub fn abandon(&mut self, run: Sha256) -> Result<()> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        if claims::closed(&tx, &run.to_string())? {
            return Err(Error::InvalidTransition);
        }
        let seasons = tx
            .prepare(
                "SELECT s.season_id,p.stage FROM seasons s JOIN season_progress p USING(fact)
            WHERE s.run_id=? ORDER BY s.season_no",
            )
            .map_err(db)?
            .query_map([run.to_string()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, u8>(1)?))
            })
            .map_err(db)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db)?;
        if seasons.is_empty() {
            return Err(Error::Missing);
        }
        if seasons
            .iter()
            .any(|(_, stage)| *stage == Stage::Abandoned as u8)
        {
            return Ok(());
        }
        let (first, _) = seasons
            .iter()
            .find(|(_, s)| *s < Stage::Closed as u8)
            .ok_or(Error::InvalidTransition)?;
        let season = reference(first)?;
        let key =
            sporo_core::season::job_key("abandon", season, run).map_err(|_| Error::Corrupt)?;
        insert_decision(&tx, &Decision::new(season, key, 1, "run abandoned", run)?)?;
        tx.execute(
            "UPDATE season_progress SET stage=? WHERE stage<? AND fact IN
            (SELECT fact FROM seasons WHERE run_id=?)",
            params![Stage::Abandoned as u8, Stage::Closed as u8, run.to_string()],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE facts SET status=? WHERE status=? AND id IN
            (SELECT e.fact FROM elites e JOIN seasons s ON s.season_id=e.season WHERE s.run_id=?)",
            params![
                Status::Retired as u8,
                Status::Current as u8,
                run.to_string()
            ],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }
}
impl DecisionLog for Sqlite {
    fn append(&mut self, d: &Decision) -> Result<()> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        insert_decision(&tx, d)?;
        tx.commit().map_err(db)
    }
    fn decisions(&self, season: Sha256) -> Result<Vec<Decision>> {
        let mut stmt = self
            .0
            .prepare(
                "SELECT id,job_key,attempt,seq,kind,result FROM decisions
             WHERE season=? ORDER BY job_key,attempt,seq,id",
            )
            .map_err(db)?;
        let mut rows = stmt.query([season.to_string()]).map_err(db)?;
        let mut out = vec![];
        while let Some(r) = rows.next().map_err(db)? {
            let hash = |i: usize| reference(&r.get::<_, String>(i).map_err(db)?);
            out.push(Decision {
                id: hash(0)?,
                season,
                job: JobKey(hash(1)?),
                attempt: r.get(2).map_err(db)?,
                seq: r.get(3).map_err(db)?,
                kind: r.get(4).map_err(db)?,
                result: hash(5)?,
            });
        }
        Ok(out)
    }
}

use sporo_core::season::{Progress, Stage};
fn abandoned(c: &Connection, run: Sha256) -> Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM seasons JOIN season_progress USING(fact) WHERE run_id=? AND stage=?)",
        params![run.to_string(),Stage::Abandoned as u8], |r| r.get(0),
    ).map_err(db)
}
impl Progress for Sqlite {
    fn abandoned(&self, run: Sha256) -> Result<bool> {
        abandoned(&self.0, run)
    }
    fn stage(&self, season: Sha256) -> Result<Stage> {
        let n: usize = self
            .0
            .query_row(
                "SELECT stage FROM season_progress p JOIN facts f ON p.fact=f.id
 WHERE f.kind=? AND f.digest=? AND (f.collected=0 OR p.stage=8)",
                params![Kind::Season as u8, season.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?
            .ok_or(Error::Missing)?;
        if n == Stage::Abandoned as usize {
            return Ok(Stage::Abandoned);
        }
        Stage::ALL.get(n).copied().ok_or(Error::Corrupt)
    }
    fn advance(&mut self, season: Sha256, expected: Stage, next: Stage) -> Result<bool> {
        if expected.next() != Some(next) {
            return Err(Error::InvalidTransition);
        }
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        let run: Option<String> = tx
            .query_row(
                "SELECT run_id FROM seasons WHERE season_id=?",
                [season.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        if let Some(run) = run
            && claims::closed(&tx, &run)?
        {
            return Err(Error::InvalidTransition);
        }
        let changed = tx
            .execute(
                "UPDATE season_progress SET stage=? WHERE stage=?
 AND NOT EXISTS (SELECT 1 FROM decisions d JOIN seasons s ON d.season=s.season_id
   WHERE s.fact=season_progress.fact AND d.kind='simulator diverged') AND fact=
 (SELECT id FROM facts WHERE kind=? AND digest=? AND collected=0)",
                params![
                    next as u8,
                    expected as u8,
                    Kind::Season as u8,
                    season.to_string()
                ],
            )
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(changed == 1)
    }
}

#[cfg(feature = "test-support")]
impl Sqlite {
    pub fn test_commits(&self, counter: std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        self.0.commit_hook(Some(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            false
        }));
    }
    pub fn test_result_runs(&self) -> Result<Vec<(String, String)>> {
        self.0.prepare("SELECT f.digest,r.run_key FROM result_runs r JOIN facts f ON f.id=r.fact ORDER BY f.digest,r.run_key")
            .map_err(db)?.query_map([],|row|Ok((row.get(0)?,row.get(1)?))).map_err(db)?
            .collect::<rusqlite::Result<_>>().map_err(db)
    }
}
