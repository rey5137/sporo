//! D-77. One immutable fact per batch, with a disposable index for case reuse.
use super::*;
use sporo_core::hash::{SettingsHash, SimId};

// Store the ordered hashes once, in binary. The fact digest already carries the batch id.
pub(super) fn payload(fact: &Fact) -> Result<Vec<u8>> {
    let Fact::Result {
        simulator_id,
        settings_hash,
        cases,
        ..
    } = fact
    else {
        return serde_json::to_vec(fact).map_err(|_| Error::Corrupt);
    };
    let mut bytes = Vec::with_capacity((cases.len() + 2) * 32);
    for h in [simulator_id.0, settings_hash.0].iter().chain(cases) {
        bytes.extend(h.0);
    }
    Ok(bytes)
}

pub(super) fn decode(key: Key, data: &[u8]) -> Result<Fact> {
    if key.0 != Kind::Result {
        return serde_json::from_slice(data).map_err(|_| Error::Corrupt);
    }
    let (hashes, rest) = data.as_chunks::<32>();
    let [sim, settings, cases @ ..] = hashes else {
        return Err(Error::Corrupt);
    };
    if !rest.is_empty() || cases.is_empty() {
        return Err(Error::Corrupt);
    }
    Ok(Fact::Result {
        batch_hash: key.1,
        simulator_id: SimId(Sha256(*sim)),
        settings_hash: SettingsHash(Sha256(*settings)),
        cases: cases.iter().copied().map(Sha256).collect(),
    })
}

fn group(
    c: &Connection,
    output: Sha256,
    sim: SimId,
    settings: SettingsHash,
) -> Result<Option<i64>> {
    c.prepare_cached(
        "SELECT id FROM result_groups WHERE output_hash=? AND simulator_id=? AND settings_hash=?",
    )
    .map_err(db)?
    .query_row([output, sim.0, settings.0].map(|h| h.to_string()), |r| {
        r.get(0)
    })
    .optional()
    .map_err(db)
}

pub(super) fn lookup(
    c: &Connection,
    b: &dyn BlobStore,
    output: Sha256,
    sim: SimId,
    settings: SettingsHash,
    cases: &[Sha256],
) -> Result<Vec<Option<StoredResult>>> {
    let mut out = vec![None; cases.len()];
    let Some(group) = group(c, output, sim, settings)? else {
        return Ok(out);
    };
    let mut find = c
        .prepare_cached(
            "SELECT f.digest,f.blob_hash,i.position FROM result_index i
        JOIN facts f ON f.id=i.batch WHERE group_id=? AND case_hash=? ORDER BY i.batch LIMIT 1",
        )
        .map_err(db)?;
    let mut batches = BTreeMap::new();
    for (i, case) in cases.iter().enumerate() {
        let hit = find
            .query_row(params![group, case.0.as_slice()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, usize>(2)?,
                ))
            })
            .optional()
            .map_err(db)?;
        if let Some((id, blob, pos)) = hit {
            batches
                .entry((id, blob))
                .or_insert_with(Vec::new)
                .push((i, pos));
        }
    }
    for ((id, blob), hits) in batches {
        let batch = Key(Kind::Result, reference(&id)?);
        let data = b.get(reference(&blob)?)?;
        let values = batch_values(&data, batch.1)?;
        for (i, pos) in hits {
            out[i] = Some(StoredResult {
                batch,
                bytes: values.get(pos).ok_or(Error::Corrupt)?.to_vec(),
            });
        }
    }
    Ok(out)
}

pub(super) fn publish(
    c: &Connection,
    b: &dyn BlobStore,
    id: i64,
    fact: &Fact,
    data: &[u8],
    links: &[Key],
    active: bool,
) -> Result<()> {
    let Fact::Result {
        batch_hash,
        cases,
        simulator_id,
        settings_hash,
    } = fact
    else {
        return Err(Error::Corrupt);
    };
    if links.is_empty() || cases.is_empty() {
        return Err(Error::Corrupt);
    }
    let mut output = None;
    for Key(kind, run) in links {
        if *kind != Kind::Run {
            return Err(Error::Corrupt);
        }
        let hash: String = c
            .query_row(
                "SELECT output_hash FROM runs WHERE run_key=?",
                [run.to_string()],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?
            .ok_or(Error::Missing)?;
        let hash = reference(&hash)?;
        if batch_id(hash, *simulator_id, *settings_hash, cases) != *batch_hash {
            return Err(Error::Corrupt);
        }
        output = Some(hash);
    }
    let output = output.ok_or(Error::Corrupt)?;
    if !active {
        let values = batch_values(data, *batch_hash)?;
        if values.len() != cases.len() {
            return Err(Error::Corrupt);
        }
        let mut positions = BTreeMap::new();
        for (pos, &case) in cases.iter().enumerate() {
            let first = *positions.entry(case).or_insert(pos);
            if values[first] != values[pos] {
                return Err(Error::Conflict);
            }
        }
        // Check other batches before publishing even one position, under BEGIN IMMEDIATE.
        let distinct = positions.keys().copied().collect::<Vec<_>>();
        let old = lookup(c, b, output, *simulator_id, *settings_hash, &distinct)?;
        let group = match group(c, output, *simulator_id, *settings_hash)? {
            Some(group) => group,
            None => {
                c.execute(
                    "INSERT INTO result_groups(output_hash,simulator_id,settings_hash) VALUES(?,?,?)",
                    [output, simulator_id.0, settings_hash.0].map(|h| h.to_string()),
                )
                .map_err(db)?;
                c.last_insert_rowid()
            }
        };
        c.execute(
            "INSERT INTO results SELECT ?1,?2 WHERE NOT EXISTS (SELECT 1 FROM results WHERE fact=?1)",
            [id, group],
        )
        .map_err(db)?;
        let mut insert = c
            .prepare_cached("INSERT INTO result_index VALUES(?,?,?,?)")
            .map_err(db)?;
        for ((case, pos), prior) in positions.into_iter().zip(old) {
            if prior.is_some_and(|r| r.bytes != values[pos]) {
                return Err(Error::Conflict);
            }
            insert
                .execute(params![group, case.0.as_slice(), id, pos])
                .map_err(db)?;
        }
    }
    for Key(_, run) in links {
        c.execute(
            "INSERT INTO result_runs SELECT ?1,?2 WHERE NOT EXISTS
            (SELECT 1 FROM result_runs WHERE fact=?1 AND run_key=?2)",
            params![id, run.to_string()],
        )
        .map_err(db)?;
    }
    Ok(())
}

// Packed cases have no individual blob_references rows. Reset any earlier grace period
// on publication, including a retry after collection. Usually there are no timers.
pub(super) fn clear_timers(c: &Connection, sorted: &[Sha256]) -> Result<()> {
    let mut query = c
        .prepare_cached("SELECT blob_hash FROM orphans")
        .map_err(db)?;
    let mut expired = Vec::new();
    for row in query.query_map([], |r| r.get::<_, String>(0)).map_err(db)? {
        let hash = row.map_err(db)?;
        if sorted.binary_search(&reference(&hash)?).is_ok() {
            expired.push(hash);
        }
    }
    for hash in expired {
        c.execute("DELETE FROM orphans WHERE blob_hash=?", [hash])
            .map_err(db)?;
    }
    Ok(())
}

pub(super) fn referencing_cases(c: &Connection, hash: Sha256) -> Result<Vec<i64>> {
    let mut ids = Vec::new();
    // instr can also match across two adjacent hashes. Only aligned matches count.
    let mut stmt = c
        .prepare_cached(
            "SELECT id,payload FROM facts WHERE kind=? AND collected=0 AND instr(payload,?)>0",
        )
        .map_err(db)?;
    let mut rows = stmt
        .query(params![Kind::Result as u8, hash.0.as_slice()])
        .map_err(db)?;
    while let Some(row) = rows.next().map_err(db)? {
        let payload: Vec<u8> = row.get(1).map_err(db)?;
        let (_, cases) = payload.split_at_checked(64).ok_or(Error::Corrupt)?;
        if cases.as_chunks::<32>().0.contains(&hash.0) {
            ids.push(row.get(0).map_err(db)?);
        }
    }
    Ok(ids)
}
