//! Fresh-process checks and deterministic failure order (D-75, R-CORE-16, R-CORE-20).
use super::*;
use sporo_core::{
    pool::{Event, Pool},
    store::Decision,
    streams::{Purpose, precheck_key},
};
use std::collections::BTreeSet;

fn fresh(sim: &impl Simulator, r: &Run, tuned: &Value, cases: &[Case]) -> Result<Vec<Value>> {
    let case = &cases[0].case;
    let infra = |e| Error::Infra(format!("{case}: {e}"));
    let mut session = sim.start(tuned, case, &r.identity).map_err(infra)?;
    let values = session.simulate(cases).map_err(infra)?;
    session.finish().map_err(infra)?;
    if values.len() != cases.len() {
        return Err(Error::Infra(format!("{case}: result count")));
    }
    Ok(values)
}

/// Run one task on the pool.
pub(super) fn alone<C: Copy, R: Send>(
    pool: &impl Pool<C>,
    context: C,
    work: impl Fn(C) -> Result<R> + Sync,
) -> Result<R> {
    let mut result = Err(Error::Worker);
    pool.run(
        context,
        vec![()],
        |context, (), _: &mut dyn FnMut(())| work(context),
        |_, event| {
            if let Event::Finished(Some(value)) = event {
                result = value;
            }
        },
    );
    result
}

struct Sample {
    output: Sha256,
    index: usize,
    key: ResultKey,
    saved: Vec<u8>,
}

fn sample<T>(items: &mut Vec<T>, seed: u64, n: u32) -> Result<()> {
    let count = items.len().div_ceil(100).max(20);
    let key = stream_key(season_seed(seed, n), Purpose::Recheck, "", 0)?;
    Stream::new(key).shuffle(items);
    items.truncate(count);
    Ok(())
}

pub(super) const DIVERGED: &str = "simulator diverged";

impl View<'_> {
    /// The error a logged divergence stops its run with.
    pub(super) fn divergence(&self, d: &Decision, run: Sha256, season: u32) -> Result<Error> {
        let record = decode(&self.get(d.result)?)?;
        let case = record["case"].as_str().ok_or(store::Error::Corrupt)?.into();
        Ok(Error::Diverged { run, season, case })
    }
}

impl<'p, G: Grower, S: Simulator> Engine<'p, G, S> {
    pub(super) fn precheck(
        &self,
        r: &Run,
        output: Sha256,
        pool: &impl Pool<(&'p G, &'p S)>,
    ) -> Result<()> {
        let mut cases = r.cases.clone();
        Stream::new(precheck_key(r.plan.project_seed())).shuffle(&mut cases);
        cases.truncate(20);
        let tuned = decode(&self.blobs.get(output)?)?;
        alone(pool, (self.grower, self.simulator), |(_, sim)| {
            let a = fresh(sim, r, &tuned, &cases)?;
            let b = fresh(sim, r, &tuned, &cases)?;
            for ((left, right), case) in a.iter().zip(&b).zip(&cases) {
                if canonical(left)? != canonical(right)? {
                    return Err(Error::Precheck(case.case.clone()));
                }
            }
            Ok(())
        })
    }

    pub(super) fn refuse_divergence(&self, run: Sha256, season: Sha256, n: u32) -> Result<()> {
        for d in self.meta.decisions(season)? {
            if d.kind == DIVERGED {
                return Err(self.view().divergence(&d, run, n)?);
            }
        }
        Ok(())
    }

    fn samples(&self, r: &Run, n: u32) -> Result<Vec<Sample>> {
        let season = season_id(r.id, n);
        let mut seen = BTreeSet::new();
        let mut items = vec![];
        for id in r.slots(season)? {
            let g = self.genome(season, id)?;
            let row = self.view().grown(r, g.hash())?;
            if !matches!(row.fact,Fact::Run{ref result_kind,..} if result_kind=="ok") {
                continue;
            }
            let (sim, settings) = (r.search.sim, r.search.settings);
            let mut found = vec![];
            let mut cases = vec![];
            for (index, &case) in r.rows.iter().enumerate() {
                let key = ResultKey::derive(row.blob, case, sim, settings);
                if seen.insert(key.0) {
                    found.push((index, key));
                    cases.push(case);
                }
            }
            let results = self
                .meta
                .results(self.blobs, row.blob, sim, settings, &cases)?;
            for ((index, key), saved) in found.into_iter().zip(results) {
                if let Some(saved) = saved {
                    items.push(Sample {
                        output: row.blob,
                        index,
                        key,
                        saved: saved.bytes,
                    });
                }
            }
        }
        sample(&mut items, r.plan.project_seed(), n)?;
        Ok(items)
    }

    pub(super) fn recheck(
        &mut self,
        r: &Run,
        n: u32,
        pool: &impl Pool<(&'p G, &'p S)>,
    ) -> Result<()> {
        let season = season_id(r.id, n);
        let samples = self.samples(r, n)?;
        let mut groups: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (i, s) in samples.iter().enumerate() {
            groups.entry(s.output).or_default().push(i);
        }
        let mut groups = groups.into_values().collect::<Vec<_>>();
        groups.sort_by_key(|g| g[0]);
        // Preserve draw order across outputs even if an earlier process reports a later mismatch.
        let mut failures = BTreeMap::new();
        for wave in groups.chunks(pool.width()) {
            if failures
                .first_key_value()
                .is_some_and(|(&i, _)| i < wave[0][0])
            {
                break;
            }
            let mut tasks = vec![];
            for group in wave {
                let tuned = decode(&self.blobs.get(samples[group[0]].output)?)?;
                let cases = group
                    .iter()
                    .map(|&i| r.cases[samples[i].index].clone())
                    .collect::<Vec<_>>();
                tasks.push((tuned, cases));
            }
            pool.run(
                (self.grower, self.simulator),
                tasks,
                |(_, sim), (tuned, cases), _: &mut dyn FnMut(())| fresh(sim, r, &tuned, &cases),
                |j, event| {
                    let Event::Finished(result) = event else {
                        return;
                    };
                    let group = &wave[j];
                    match result.unwrap_or(Err(Error::Worker)) {
                        Err(e) => {
                            failures.insert(group[0], Err(e));
                        }
                        Ok(values) => {
                            for (&i, value) in group.iter().zip(values) {
                                let compared = (|| -> Result<bool> {
                                    Ok(canonical(&value)? == samples[i].saved)
                                })();
                                match compared {
                                    Ok(true) => (),
                                    Ok(false) => {
                                        failures.insert(i, Ok(value));
                                    }
                                    Err(e) => {
                                        failures.insert(i, Err(e));
                                    }
                                }
                            }
                        }
                    }
                },
            );
        }
        let Some((i, result)) = failures.pop_first() else {
            return Ok(());
        };
        let s = &samples[i];
        let case = r.cases[s.index].case.clone();
        let key = job_key("recheck", season, s.key.0)?;
        let (kind, hash, err) = match result {
            Ok(value) => {
                let saved = decode(&s.saved)?;
                let hash = self.put(json!({
                    "case":case,"result_key":s.key.0.to_string(),"stored":saved,"fresh":value
                }))?;
                (
                    DIVERGED,
                    hash,
                    Error::Diverged {
                        run: r.id,
                        season: n,
                        case,
                    },
                )
            }
            Err(e @ Error::Infra(_)) => ("infra failed", Sha256::digest(b"infra failed"), e),
            Err(e) => return Err(e),
        };
        // A competing driver may have logged a different outcome for this attempt.
        let mut previous = 0;
        loop {
            let attempt = self
                .meta
                .decisions(season)?
                .iter()
                .filter(|d| d.job == key)
                .map(|d| d.attempt)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or(store::Error::Corrupt)?;
            if attempt <= previous {
                return Err(store::Error::Conflict.into());
            }
            match self
                .meta
                .append(&Decision::new(season, key, attempt, kind, hash)?)
            {
                Ok(()) => return Err(err),
                Err(store::Error::Conflict) => previous = attempt,
                Err(e) => return Err(e.into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// AC-M1-18. Seeded sampling without replacement at both size thresholds.
    #[test]
    fn sample_edges() {
        for (len, count) in [
            (0, 0),
            (19, 19),
            (20, 20),
            (21, 20),
            (2000, 20),
            (2001, 21),
            (2200, 22),
        ] {
            let draw = || {
                let mut items = (0..len).collect();
                sample(&mut items, 42, 3).unwrap();
                items
            };
            let items = draw();
            assert_eq!(items, draw());
            assert_eq!(items.len(), count);
            assert_eq!(items.iter().collect::<BTreeSet<_>>().len(), count);
        }
    }
}
