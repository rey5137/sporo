//! Hash-only work and cached execution (R-SCL-01, R-SCL-04).
use super::*;
use measures::{Recorder, Replay};
use sporo_core::store::{Action, State};
use sporo_judge::{Baseline, Error as JudgeError};
const JUDGE: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Baseline(Sha256),
    Grow(Sha256),
    Test(Sha256),
}
impl Work {
    pub fn key(self, season: Sha256) -> Result<JobKey> {
        let (kind, subject) = match self {
            Self::Baseline(h) => ("baseline", h),
            Self::Grow(h) => ("grow", h),
            Self::Test(h) => ("test", h),
        };
        Ok(job_key(kind, season, subject)?)
    }
}
pub fn plan(stage: Stage, baseline: GenomeHash, slots: &[Sha256]) -> Option<(Stage, Vec<Work>)> {
    Some((
        stage.next()?,
        match stage {
            Stage::Planned => vec![Work::Baseline(baseline.0)],
            Stage::Born => slots.iter().copied().map(Work::Grow).collect(),
            Stage::Grown => slots.iter().copied().map(Work::Test).collect(),
            _ => vec![],
        },
    ))
}
struct Evaluation {
    run: Key,
    output: Sha256,
    results: Vec<ResultKey>,
    set: Vec<u8>,
    score: ScoreKey,
}
fn judge_error(e: JudgeError<Error>) -> Error {
    match e {
        JudgeError::Infra(e) => e,
        JudgeError::Gate(reason) | JudgeError::Setup(reason) => Error::Baseline(reason),
        other => Error::Invalid(format!("{other:?}")),
    }
}
fn vector(s: &Survivor) -> Result<String> {
    let encode = |values: &[f64]| {
        values
            .iter()
            .copied()
            .map(measures::number)
            .collect::<Vec<_>>()
    };
    let scores = s
        .niches()
        .iter()
        .map(|(n, s)| (n, encode(&s.normalized)))
        .collect::<BTreeMap<_, _>>();
    Ok(String::from_utf8(canonical(
        &json!({"overall":encode(&s.overall().normalized),"niches":scores}),
    )?)
    .expect("JSON"))
}
fn gate(row: &Row) -> Result<Option<String>> {
    match &row.fact {
        Fact::Score { gates, .. } => Ok((gates != "pass").then(|| gates.clone())),
        _ => Err(store::Error::Corrupt.into()),
    }
}
impl<G: Grower, S: Simulator> Engine<'_, G, S> {
    fn run_key(&self, r: &Run, g: GenomeHash) -> RunKey {
        self.grower
            .settings()
            .run_key(r.body(g), no_input(), r.senses)
    }
    fn grown(&self, r: &Run, g: GenomeHash) -> Result<Row> {
        self.read(Key(Kind::Run, self.run_key(r, g).0))
    }
    fn grow(&mut self, r: &Run, g: &Genome) -> Result<Row> {
        let run_key = self.run_key(r, g.hash());
        if let Some(row) = self.cached(Key(Kind::Run, run_key.0))? {
            return Ok(row);
        }
        self.blobs
            .put(&BodyHash::bytes(r.search.template, r.baseline, g.hash()))?;
        let growth = self
            .grower
            .grow(r.plan, &r.raw, g)
            .map_err(|err| match err {
                GrowthError::InvalidInput(s) => Error::Invalid(s),
                GrowthError::Infrastructure(s) => Error::Infra(s),
            })?;
        let trace_hash = self.put(json!(
            growth
                .trace
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        ))?;
        let (kind, bytes) = match growth.output {
            Ok(bytes) => ("ok", bytes),
            Err(reason) => ("gate", canonical(&json!(reason))?),
        };
        let key = self.save(
            Fact::Run {
                run_key,
                trace_hash,
                fuel: growth.fuel.try_into().map_err(|_| store::Error::Corrupt)?,
                result_kind: kind.into(),
            },
            &bytes,
            &[],
        )?;
        self.read(key)
    }
    fn evaluation(&self, r: &Run, row: &Row) -> Result<Evaluation> {
        let side = |output| {
            let results: Vec<_> = r
                .rows
                .iter()
                .map(|&case| ResultKey::derive(output, case, r.search.sim, r.search.settings))
                .collect();
            let data = json!({
                "output": Sha256::to_string(&output),
                "results": results.iter().map(|k| k.0.to_string()).collect::<Vec<_>>()
            });
            (results, data)
        };
        let (_, baseline) = side(self.grown(r, r.seed.genome.hash())?.blob);
        let (results, candidate) = side(row.blob);
        let set = canonical(&json!({"baseline":baseline,"candidate":candidate}))?;
        let score = score_key(Sha256::digest(&set), r.search.measures, r.score_plan, JUDGE);
        Ok(Evaluation {
            run: row.fact.key(),
            output: row.blob,
            results,
            set,
            score,
        })
    }
    fn simulate<T: Session>(
        &mut self,
        r: &Run,
        e: &Evaluation,
        port: &mut Recorder<T>,
    ) -> Result<Vec<sporo_core::input::Unit>>
    where
        T::Error: std::fmt::Display,
    {
        let mut results = vec![Value::Null; r.cases.len()];
        let split = r.cases.len().min(5);
        for stage in [0..split, split..r.cases.len()] {
            let mut pending = vec![];
            for i in stage {
                if let Some(row) = self.cached(Key(Kind::Result, e.results[i].0))? {
                    results[i] = decode(&self.blobs.get(row.blob)?)?;
                } else {
                    pending.push(i)
                }
            }
            if pending.is_empty() {
                continue;
            }
            self.blobs.put(&r.identity.simulator)?;
            self.blobs.put(&r.identity.settings)?;
            let cases = pending
                .iter()
                .map(|&i| r.cases[i].clone())
                .collect::<Vec<_>>();
            port.case = cases[0].case.clone();
            let replies = port
                .session
                .simulate(&cases)
                .map_err(|err| port.infra(err))?;
            if replies.len() != pending.len() {
                return Err(Error::Infra(format!("{}: result count", port.case)));
            }
            for (i, value) in pending.into_iter().zip(replies) {
                let fact = Fact::Result {
                    result_key: e.results[i],
                    case_hash: r.rows[i],
                    simulator_id: r.search.sim,
                    settings_hash: r.search.settings,
                };
                self.save(fact, &canonical(&value)?, &[e.run])?;
                results[i] = value;
            }
        }
        port.summary(&r.cases, &results)
    }
    fn replay_baseline<'a>(&self, r: &'a Run) -> Result<Baseline<'a>> {
        let e = self.evaluation(r, &self.grown(r, r.seed.genome.hash())?)?;
        let row = self.read(Key(Kind::Score, e.score.0))?;
        let mut port = Replay::new(&self.blobs.get(row.blob)?)?;
        let base = Baseline::new(
            r.plan,
            &r.document,
            &r.seed.genome,
            &mut port,
            Replay::summary,
        )
        .map_err(judge_error)?;
        port.end()?;
        Ok(base)
    }
    fn test(&mut self, r: &Run, g: &Genome, row: &Row, baseline: bool) -> Result<Row> {
        let e = self.evaluation(r, row)?;
        if let Some(saved) = self.cached(Key(Kind::Score, e.score.0))? {
            return Ok(saved);
        }
        let case = r.cases[0].case.clone();
        let tuned = decode(&self.blobs.get(e.output)?)?;
        let session = self
            .simulator
            .start(&tuned, &case, &r.identity)
            .map_err(|err| Error::Infra(format!("{case}: {err}")))?;
        let mut port = Recorder {
            session,
            calls: vec![],
            case,
        };
        let judged = if baseline {
            Baseline::new(r.plan, &r.document, g, &mut port, |p| {
                self.simulate(r, &e, p)
            })
            .map(|b| vector(b.survivor()))
        } else {
            self.replay_baseline(r)?
                .judge(g, &mut port, |p| self.simulate(r, &e, p))
                .map(|s| vector(&s))
        };
        let finished = port.session.finish();
        let (gates, vector) = match judged {
            Ok(v) => ("pass".into(), v?),
            Err(JudgeError::Gate(reason)) => (reason, "[]".into()),
            Err(e) => return Err(judge_error(e)),
        };
        finished.map_err(|err| Error::Infra(format!("{}: {err}", port.case)))?;
        let run_set_hash = self.blobs.put(&e.set)?;
        let key = self.save(
            Fact::Score {
                score_key: e.score,
                run_set_hash,
                judge_version: JUDGE.to_string(),
                score_plan_hash: r.score_plan,
                gates,
                vector,
            },
            &canonical(&Value::Array(port.calls))?,
            &[],
        )?;
        self.read(key)
    }
    fn replay(&self, r: &Run, children: &[Child]) -> Result<Vec<Option<Survivor>>> {
        let base = self.replay_baseline(r)?;
        children
            .iter()
            .map(|c| {
                let row = self.grown(r, c.genome.hash())?;
                if matches!(row.fact,Fact::Run{ref result_kind,..} if result_kind=="gate") {
                    return Ok(None);
                }
                let e = self.evaluation(r, &row)?;
                let score = self.read(Key(Kind::Score, e.score.0))?;
                let mut port = Replay::new(&self.blobs.get(score.blob)?)?;
                let judged = base.judge(&c.genome, &mut port, Replay::summary);
                port.end()?;
                match judged {
                    Ok(s) if gate(&score)?.is_none() => Ok(Some(s)),
                    Err(JudgeError::Gate(reason)) if gate(&score)?.as_ref() == Some(&reason) => {
                        Ok(None)
                    }
                    _ => Err(Error::Recording),
                }
            })
            .collect()
    }
    fn genome(&self, season: Sha256, id: Sha256) -> Result<Genome> {
        let row = self.read(Key(Kind::Candidate, id))?;
        let Fact::Candidate {
            genome_hash,
            season: owner,
            ..
        } = row.fact
        else {
            return Err(store::Error::Corrupt.into());
        };
        let value = decode(&self.blobs.get(row.blob)?)?;
        let genes = value
            .as_object()
            .ok_or(store::Error::Corrupt)?
            .iter()
            .map(|(k, v)| {
                let n = v
                    .as_str()
                    .and_then(|s| s.parse().ok())
                    .ok_or(store::Error::Corrupt)?;
                Ok((k.clone(), GeneValue::Int(n)))
            })
            .collect::<Result<Vec<_>>>()?;
        let genome = Genome::new(genes).map_err(|_| store::Error::Corrupt)?;
        if owner != season || genome.hash() != genome_hash {
            return Err(store::Error::Corrupt.into());
        }
        Ok(genome)
    }
    fn perform(&mut self, r: &Run, season: Sha256, work: Work) -> Result<(Sha256, Option<String>)> {
        let baseline = matches!(work, Work::Baseline(_));
        let g = match work {
            Work::Baseline(h) if h == r.seed.genome.hash().0 => r.seed.genome.clone(),
            Work::Baseline(_) => return Err(store::Error::Corrupt.into()),
            Work::Grow(id) | Work::Test(id) => self.genome(season, id)?,
        };
        let row = if matches!(work, Work::Test(_)) {
            self.grown(r, g.hash())?
        } else {
            self.grow(r, &g)?
        };
        if matches!(row.fact,Fact::Run{ref result_kind,..} if result_kind=="gate") {
            let reason = decode(&self.blobs.get(row.blob)?)?;
            return Ok((
                row.blob,
                Some(reason.as_str().ok_or(store::Error::Corrupt)?.into()),
            ));
        }
        if matches!(work, Work::Grow(_)) {
            return Ok((row.blob, None));
        }
        let score = self.test(r, &g, &row, baseline)?;
        Ok((score.blob, gate(&score)?))
    }

    pub fn execute(&mut self, r: &Run, season: Sha256, work: Work) -> Result<()> {
        let key = work.key(season)?;
        let job = self.queue.enqueue(season, key)?;
        if matches!(job.state, State::Done(_)) {
            return Ok(());
        }
        if job.state == State::GateFailure {
            if matches!(work, Work::Baseline(_)) {
                return Err(Error::Baseline(
                    self.perform(r, season, work)?
                        .1
                        .ok_or(store::Error::Corrupt)?,
                ));
            }
            return Ok(());
        }
        if job.state == State::Failed {
            self.queue
                .apply(season, key, job.attempt, self.now, Action::Requeue)?;
        }
        let attempt =
            match self
                .queue
                .apply(season, key, job.attempt, self.now, Action::Claim(i64::MAX))
            {
                Ok(claim) => claim.job.attempt,
                Err(store::Error::ClaimInterrupted { attempt, cause }) => {
                    self.queue
                        .apply(season, key, attempt, self.now, Action::Requeue)?;
                    return Err((*cause).into());
                }
                Err(err) => return Err(err.into()),
            };
        let result = self.perform(r, season, work);
        let action = match &result {
            Ok((hash, None)) => Action::Finish(*hash),
            Ok((_, Some(_))) => Action::CandidateFault,
            Err(Error::Infra(_)) => Action::InfraExhausted,
            Err(_) => Action::Requeue,
        };
        let done = self
            .queue
            .apply(season, key, attempt, self.now, action)
            .inspect_err(|_| {
                let _ = self
                    .queue
                    .apply(season, key, attempt, self.now, Action::Requeue);
            })?;
        if let Some(d) = done.obligation {
            self.meta.append(&d)?
        }
        let (_, failure) = result?;
        if let Some(reason) = failure
            && matches!(work, Work::Baseline(_))
        {
            return Err(Error::Baseline(reason));
        }
        Ok(())
    }
    pub fn step(&mut self, r: &Run, n: u32) -> Result<Stage> {
        self.step_ordered(r, n, |_| {})
    }
    pub fn step_ordered(
        &mut self,
        r: &Run,
        n: u32,
        order: impl FnOnce(&mut [Work]),
    ) -> Result<Stage> {
        if self.finished(r)? {
            return Ok(Stage::Closed);
        }
        let season = season_id(r.id, n);
        let stage = self.meta.stage(season)?;
        let slots = if matches!(stage, Stage::Born | Stage::Grown) {
            r.slots(season)?
        } else {
            vec![]
        };
        let Some((next, mut jobs)) = plan(stage, r.seed.genome.hash(), &slots) else {
            return Ok(Stage::Closed);
        };
        order(&mut jobs);
        for job in jobs {
            self.execute(r, season, job)?
        }
        match next {
            Stage::Born | Stage::Scored | Stage::Observed => {
                let Fact::Season {
                    organ_state_hash, ..
                } = self.read(Key(Kind::Season, season))?.fact
                else {
                    return Err(store::Error::Corrupt.into());
                };
                let frozen = self.archives(r, organ_state_hash)?;
                if next == Stage::Born {
                    self.birth(r, n, &frozen)?
                } else {
                    let children = self.children(r, n, &frozen)?;
                    let scores = self.replay(r, &children)?;
                    if next == Stage::Observed {
                        self.observe(r, n, &frozen, &children, &scores)?
                    }
                }
            }
            Stage::Closed if u64::from(n) + 1 < r.plan.seasons() => {
                let row = self.read(Key(Kind::After, season))?;
                let Fact::After { state, .. } = row.fact else {
                    return Err(store::Error::Corrupt.into());
                };
                self.freeze(r, n + 1, state)?;
            }
            _ => {}
        }
        if self.meta.advance(season, stage, next)? {
            Ok(next)
        } else {
            Ok(self.meta.stage(season)?)
        }
    }
    pub fn run(&mut self, r: &Run) -> Result<()> {
        if self.finished(r)? {
            return Ok(());
        }
        for n in 0..r.plan.seasons() {
            while self.step(r, n as u32)? != Stage::Closed {}
        }
        Ok(())
    }
}
