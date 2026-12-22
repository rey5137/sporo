//! Fresh promotion sets, the claim before a test and its result (R-STO-08, D-60, D-79).
use super::*;
use crate::promotion::{GuardError, spent};
use sporo_core::{
    hash::{InputHash, InputSetHash, TestKey},
    input::Case,
};
use sporo_promotion_cap::PromotionCap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claim {
    pub key: TestKey,
    pub run: Sha256,
    pub candidate: Sha256,
    pub set: InputSetHash,
    pub settings: SettingsHash,
}

/// What a test would use up. `names` holds the identities its rows carry from earlier formats.
pub struct Contents {
    /// Every unclaimed input this set was chosen from, spent ones included.
    pub unclaimed: Vec<InputHash>,
    pub inputs: Vec<InputHash>,
    pub units: BTreeSet<String>,
    pub names: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claimed {
    pub claim: Claim,
    /// Input and row hashes in case id order, frozen at the claim.
    pub inputs: Vec<(InputHash, Sha256)>,
    /// The first end date among them (R-STO-05). Imports have none and count as the largest.
    pub expires_at: i64,
    /// The verdict and the vault hash of its record.
    pub result: Option<(String, Sha256)>,
}

type Guarded<T> = std::result::Result<T, GuardError>;

fn inputs(c: &Connection, filter: &str, value: &dyn rusqlite::ToSql) -> Result<Vec<Input>> {
    c.prepare(&format!(
        "SELECT c.input_hash,f.blob_hash FROM input_cases c JOIN inputs i ON i.input_hash=c.input_hash
         JOIN facts f ON f.id=i.fact WHERE c.split='promotion' AND i.split='promotion' AND {filter} ORDER BY c.case_id"
    ))
    .map_err(db)?
    .query_map([value], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
    .map_err(db)?
    .map(|row| {
        let (input, blob) = row.map_err(db)?;
        Ok((InputHash(reference(&input)?), reference(&blob)?))
    })
    .collect()
}
type Input = (InputHash, Sha256);

fn fresh(c: &Connection, now: i64) -> Result<Vec<Input>> {
    let filter = "f.collected=0 AND (f.expires_at>? OR f.expires_at=9223372036854775807)
        AND NOT EXISTS(SELECT 1 FROM promotion_claimed_inputs p WHERE p.input_hash=c.input_hash)";
    inputs(c, filter, &now)
}

/// A tested set identity or a unit of a claimed input spends what carries it.
pub(super) fn used<'a>(
    c: &Connection,
    names: impl IntoIterator<Item = &'a str>,
    units: impl IntoIterator<Item = &'a str>,
) -> Result<bool> {
    for name in names {
        if spent(c, name)? {
            return Ok(true);
        }
    }
    let mut claimed = c
        .prepare_cached("SELECT 1 FROM promotion_claimed_units WHERE unit_id=?")
        .map_err(db)?;
    for unit in units {
        if claimed.exists([unit]).map_err(db)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn guard(c: &Connection, contents: &Contents) -> Guarded<()> {
    let set = InputSetHash::derive(&contents.inputs).0.to_string();
    let names = contents.names.iter().chain([&set]).map(String::as_str);
    if used(c, names, contents.units.iter().map(String::as_str))? {
        return Err(GuardError::Spent);
    }
    Ok(())
}

fn find(c: &Connection, run: Sha256) -> Result<Option<Claimed>> {
    let row: Option<[String; 4]> = c
        .query_row(
            "SELECT test_key,candidate,promotion_set_hash,test_settings_hash FROM promotion_claims WHERE run_id=?",
            [run.to_string()],
            |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
        )
        .optional()
        .map_err(db)?;
    let Some([key, candidate, set, settings]) = row else {
        return Ok(None);
    };
    let claim = Claim {
        key: TestKey(reference(&key)?),
        run,
        candidate: reference(&candidate)?,
        set: InputSetHash(reference(&set)?),
        settings: SettingsHash(reference(&settings)?),
    };
    let filter = "EXISTS(SELECT 1 FROM promotion_claimed_inputs p WHERE p.input_hash=c.input_hash AND p.test_key=?)";
    let inputs = inputs(c, filter, &key)?;
    let end: Option<i64> = c
        .query_row(
            "SELECT min(f.expires_at) FROM promotion_claimed_inputs p JOIN inputs i USING(input_hash)
             JOIN facts f ON f.id=i.fact WHERE p.test_key=? AND i.split='promotion'",
            [&key],
            |r| r.get(0),
        )
        .map_err(db)?;
    let result: Option<(String, String)> = c
        .query_row(
            "SELECT t.verdict,r.record_hash FROM promotion_results r JOIN promotion_tests t
             WHERE r.test_key=?1 AND t.candidate=?2 AND t.promotion_set_hash=?3 AND t.test_settings_hash=?4",
            params![key, candidate, set, settings],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db)?;
    let result = result
        .map(|(verdict, record)| Ok((verdict, reference(&record)?)))
        .transpose()?;
    Ok(Some(Claimed {
        claim,
        inputs,
        expires_at: end.unwrap_or(i64::MAX),
        result,
    }))
}

/// D-79. A claimed run accepts no season, stage or abandonment. Fence it under the writer's lock.
pub(super) fn closed(c: &Connection, run: &str) -> Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM promotion_claims WHERE run_id=?)",
        [run],
        |r| r.get(0),
    )
    .map_err(db)
}

impl Sqlite {
    /// Every unexpired promotion input that no test claimed, in case id order. The set skips the spent ones.
    pub fn fresh_promotion(&self, _: &PromotionCap, now: i64) -> Result<Vec<Input>> {
        fresh(&self.0, now)
    }

    /// The set skips a row of a tested set and a row that measures a claimed unit again.
    pub fn promotion_spent(&self, _: &PromotionCap, case: &Case) -> Result<bool> {
        let units = case.units.iter().map(|u| u.id.as_str());
        used(&self.0, case.set_hash(), units)
    }

    /// Whether a test closed the run. It names no input.
    pub fn run_claimed(&self, run: Sha256) -> Result<bool> {
        closed(&self.0, &run.to_string())
    }

    /// All that `sporo debug` may say of a test of this candidate: the verdict, none for a claim
    /// that crashed, and the number of units (INV-2, D-84). It names and reads no input.
    pub fn tested_category(
        &self,
        run: Sha256,
        candidate: Sha256,
    ) -> Result<Option<(Option<String>, u64)>> {
        self.0
            .query_row(
                "SELECT t.verdict,(SELECT count(*) FROM promotion_claimed_units u WHERE u.test_key=c.test_key)
                 FROM promotion_claims c
                 LEFT JOIN promotion_results r ON r.test_key=c.test_key
                 LEFT JOIN promotion_tests t ON r.test_key IS NOT NULL AND t.candidate=c.candidate
                  AND t.promotion_set_hash=c.promotion_set_hash AND t.test_settings_hash=c.test_settings_hash
                 WHERE c.run_id=? AND c.candidate=?",
                [run.to_string(), candidate.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)
    }

    /// Refuse a tested set, an imported historical set or a unit of a claimed input.
    pub fn guard_promotion(&self, _: &PromotionCap, contents: &Contents) -> Guarded<()> {
        guard(&self.0, contents)
    }

    pub fn promotion_claim(&self, _: &PromotionCap, run: Sha256) -> Result<Option<Claimed>> {
        let tx = self.0.unchecked_transaction().map_err(db)?;
        find(&tx, run)
    }

    /// Spend the set and close the run before any promotion case is played.
    /// The same key may claim again, so a crashed test can finish.
    pub fn claim_promotion(
        &mut self,
        _: &PromotionCap,
        claim: &Claim,
        contents: &Contents,
        now: i64,
    ) -> Guarded<()> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        if let Some(old) = find(&tx, claim.run)? {
            return if old.claim == *claim {
                Ok(())
            } else {
                Err(GuardError::Claimed)
            };
        }
        let run = claim.run.to_string();
        let finished: bool = tx
            .query_row(
                "SELECT count(*)>0 AND total(p.stage<>?2)=0 FROM seasons s
                 JOIN season_progress p USING(fact) WHERE s.run_id=?1",
                params![run, Stage::Closed as u8],
                |r| r.get(0),
            )
            .map_err(db)?;
        if !finished {
            return Err(GuardError::Run);
        }
        // Another test or import may have changed the set since it was read.
        let current: Vec<_> = fresh(&tx, now)?
            .into_iter()
            .map(|(input, _)| input)
            .collect();
        if current != contents.unclaimed || InputSetHash::derive(&contents.inputs) != claim.set {
            return Err(GuardError::Claimed);
        }
        guard(&tx, contents)?;
        let key = claim.key.0.to_string();
        tx.execute(
            "INSERT INTO promotion_claims VALUES(?,?,?,?,?)",
            params![
                key,
                run,
                claim.candidate.to_string(),
                claim.set.0.to_string(),
                claim.settings.0.to_string()
            ],
        )
        .map_err(db)?;
        {
            let mut insert = tx
                .prepare("INSERT INTO promotion_claimed_inputs VALUES(?,?)")
                .map_err(db)?;
            for input in &contents.inputs {
                insert
                    .execute(params![input.0.to_string(), key])
                    .map_err(db)?;
            }
            let mut insert = tx
                .prepare("INSERT INTO promotion_claimed_units VALUES(?,?)")
                .map_err(db)?;
            for unit in &contents.units {
                insert.execute(params![unit, key]).map_err(db)?;
            }
        }
        Ok(tx.commit().map_err(db)?)
    }

    /// Count the test once its vault files are durable. A racing runner keeps the first record.
    pub fn record_promotion(
        &mut self,
        _: &PromotionCap,
        claim: &Claim,
        verdict: &str,
        record: Sha256,
    ) -> Result<Claimed> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        let old = find(&tx, claim.run)?.ok_or(Error::Missing)?;
        if old.claim != *claim {
            return Err(Error::Conflict);
        }
        if old.result.is_some() {
            return Ok(old);
        }
        tx.execute(
            "INSERT INTO promotion_tests VALUES(?,?,?,?)",
            params![
                claim.candidate.to_string(),
                claim.set.0.to_string(),
                claim.settings.0.to_string(),
                verdict
            ],
        )
        .map_err(db)?;
        tx.execute(
            "INSERT INTO promotion_results VALUES(?,?)",
            params![claim.key.0.to_string(), record.to_string()],
        )
        .map_err(db)?;
        let saved = find(&tx, claim.run)?.ok_or(Error::Corrupt)?;
        tx.commit().map_err(db)?;
        Ok(saved)
    }

    /// R-STO-04, R-STO-05. Sweep rows past their end date and the grace period.
    /// Only stored facts name a row, so test outputs are never candidates.
    pub fn collect_vault(
        &mut self,
        _: &PromotionCap,
        vault: &mut dyn VaultSweep,
        now: i64,
        grace: u64,
    ) -> Result<()> {
        let tx = self.0.transaction_with_behavior(Immediate).map_err(db)?;
        let mut rows = vec![];
        {
            let mut expired = tx
                .prepare(
                    "SELECT f.id,f.blob_hash,f.expires_at FROM facts f JOIN inputs i ON i.fact=f.id
                     WHERE i.split='promotion' AND f.expires_at<=?1 AND f.expires_at<>9223372036854775807
                     ORDER BY f.id",
                )
                .map_err(db)?;
            let mut found = expired.query([now]).map_err(db)?;
            while let Some(r) = found.next().map_err(db)? {
                let end: i64 = r.get(2).map_err(db)?;
                if now.abs_diff(end) >= grace {
                    let row = reference(&r.get::<_, String>(1).map_err(db)?)?;
                    rows.push((r.get::<_, i64>(0).map_err(db)?, row));
                }
            }
        }
        for (id, _) in &rows {
            tx.execute(
                "UPDATE facts SET collected=1 WHERE id=? AND collected=0",
                [id],
            )
            .map_err(db)?;
        }
        // Commit the tombstones before unlinking. The next sweep retries a file that survived a crash.
        tx.commit().map_err(db)?;
        for (_, row) in rows {
            vault.remove(row)?;
        }
        Ok(())
    }

    /// The newest stored season of a run.
    pub fn run_season(&self, run: Sha256) -> Result<Option<Sha256>> {
        self.0
            .query_row(
                "SELECT s.season_id FROM seasons s JOIN facts f ON f.id=s.fact
                 WHERE s.run_id=? AND f.collected=0 ORDER BY s.season_no DESC LIMIT 1",
                [run.to_string()],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(db)?
            .map(|id| reference(&id))
            .transpose()
    }
}
