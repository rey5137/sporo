//! Hash-only work and cached execution (R-SCL-01, R-SCL-04).
use super::*;
use measures::{Recorder, Replay};
use sporo_core::pool::{Event, Pool, Serial};
use sporo_core::store::{Action, State};
use sporo_judge::VERSION as JUDGE;
use sporo_judge::{Baseline, Error as JudgeError};
use std::collections::BTreeSet;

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
pub(super) struct Evaluation {
    run: Key,
    output: Sha256,
    sources: BTreeSet<Key>,
    set: Vec<u8>,
    score: ScoreKey,
}
impl Evaluation {
    pub(super) fn fact(&self, r: &Basis, gates: String, vector: String) -> Fact {
        Fact::Score {
            score_key: self.score,
            run_set_hash: Sha256::digest(&self.set),
            judge_version: JUDGE.to_string(),
            score_plan_hash: r.score_plan,
            gates,
            vector,
        }
    }
}
/// A stored score and what its recording gives now.
pub(super) struct Judged {
    pub evaluation: Evaluation,
    pub row: Row,
    pub survivor: Option<Survivor>,
}
fn judge_error(e: JudgeError<Error>) -> Error {
    match e {
        JudgeError::Infra(e) => e,
        JudgeError::Gate(reason) | JudgeError::Setup(reason) => Error::Baseline(reason),
        other => Error::Invalid(format!("{other:?}")),
    }
}
pub(super) fn vector(s: &Survivor) -> Result<String> {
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
pub(super) fn gate(row: &Row) -> Result<Option<String>> {
    match &row.fact {
        Fact::Score { gates, .. } => Ok((gates != "pass").then(|| gates.clone())),
        _ => Err(store::Error::Corrupt.into()),
    }
}

/// D-77. The set behind a score, from both output hashes.
pub(super) fn run_set(
    baseline: Sha256,
    candidate: Sha256,
    inputs: InputSetHash,
    sim: SimId,
    settings: SettingsHash,
) -> Result<Vec<u8>> {
    Ok(canonical(&json!({
        "baseline":baseline.to_string(),"candidate":candidate.to_string(),
        "inputs":inputs.0.to_string(),"sim":sim.0.to_string(),"settings":settings.0.to_string()
    }))?)
}

/// Judge a saved recording again. It must hold exactly the calls the judge makes now.
pub(super) fn rejudge_baseline<'a>(
    plan: &'a Plan,
    document: &'a Value,
    genome: &'a Genome,
    recording: &[u8],
) -> Result<Baseline<'a>> {
    let mut port = Replay::new(recording)?;
    let base =
        Baseline::new(plan, document, genome, &mut port, Replay::summary).map_err(judge_error)?;
    port.end()?;
    Ok(base)
}
/// None if the saved gate refused the candidate for the same reason.
pub(super) fn rejudge(
    base: &Baseline,
    genome: &Genome,
    recording: &[u8],
    gate: Option<String>,
) -> Result<Option<Survivor>> {
    let mut port = Replay::new(recording)?;
    let judged = base.judge(genome, &mut port, Replay::summary);
    port.end()?;
    match (judged, gate) {
        (Ok(survivor), None) => Ok(Some(survivor)),
        (Err(JudgeError::Gate(reason)), Some(saved)) if reason == saved => Ok(None),
        _ => Err(Error::Recording),
    }
}

type Outcome = (Sha256, Option<String>);
struct Claim {
    key: JobKey,
    attempt: u64,
    baseline: bool,
}

struct Test<'a> {
    tuned: Value,
    base: Option<Baseline<'a>>,
    cached: Vec<Option<Value>>,
}
enum Task<'a> {
    Cached(Outcome),
    Grow,
    Test(Box<Test<'a>>),
}
enum Reply {
    Cached(Outcome),
    Grown(Growth),
    Judged {
        gates: String,
        vector: String,
        calls: Vec<Value>,
    },
}
type Batch = Vec<(usize, Value)>;

fn grow(grower: &impl Grower, r: &Run, g: &Genome) -> Result<Growth> {
    grower.grow(r.plan, &r.raw, g).map_err(|err| match err {
        GrowthError::InvalidInput(s) => Error::Invalid(s),
        GrowthError::Infrastructure(s) => Error::Infra(s),
    })
}

fn simulate<T: Session>(
    r: &Run,
    mut cached: Vec<Option<Value>>,
    port: &mut Recorder<T>,
    emit: &mut dyn FnMut(Batch),
) -> Result<Vec<sporo_core::input::Unit>>
where
    T::Error: std::fmt::Display,
{
    let split = r.cases.len().min(5);
    for stage in [0..split, split..r.cases.len()] {
        let pending = stage.filter(|&i| cached[i].is_none()).collect::<Vec<_>>();
        if pending.is_empty() {
            continue;
        }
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

        let batch: Batch = pending.into_iter().zip(replies).collect();
        for (i, value) in &batch {
            cached[*i] = Some(value.clone());
        }
        emit(batch);
    }
    let results = cached
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(Error::Recording)?;
    port.summary(&r.cases, &results)
}

fn work<G: Grower, S: Simulator>(
    (grower, simulator): (&G, &S),
    r: &Run,
    g: &Genome,
    task: Task,
    emit: &mut dyn FnMut(Batch),
) -> Result<Reply> {
    let Test {
        tuned,
        base,
        cached,
    } = match task {
        Task::Cached(value) => return Ok(Reply::Cached(value)),
        Task::Grow => return grow(grower, r, g).map(Reply::Grown),
        Task::Test(test) => *test,
    };
    let case = r.cases[0].case.clone();
    let session = simulator
        .start(&tuned, &case, &r.identity)
        .map_err(|err| Error::Infra(format!("{case}: {err}")))?;
    let mut port = Recorder {
        session,
        calls: vec![],
        case,
    };
    let run_cases = |p: &mut Recorder<_>| simulate(r, cached, p, emit);
    let judged = match base {
        None => Baseline::new(r.plan, &r.document, g, &mut port, run_cases)
            .map(|b| vector(b.survivor())),
        Some(base) => base.judge(g, &mut port, run_cases).map(|s| vector(&s)),
    };
    let finished = port.session.finish();
    let (gates, vector) = match judged {
        Ok(v) => ("pass".into(), v?),
        Err(JudgeError::Gate(reason)) => (reason, "[]".into()),
        Err(e) => return Err(judge_error(e)),
    };
    finished.map_err(|err| Error::Infra(format!("{}: {err}", port.case)))?;

    Ok(Reply::Judged {
        gates,
        vector,
        calls: port.calls,
    })
}

impl View<'_> {
    pub(super) fn grown(&self, r: &Basis, g: GenomeHash) -> Result<Row> {
        self.read(Key(Kind::Run, r.run_key(g).0))
    }
    pub(super) fn growth_result(&self, row: &Row) -> Result<Outcome> {
        let gate = matches!(&row.fact,Fact::Run{result_kind,..} if result_kind=="gate");
        let reason = if gate {
            Some(
                decode(&self.get(row.blob)?)?
                    .as_str()
                    .ok_or(store::Error::Corrupt)?
                    .into(),
            )
        } else {
            None
        };
        Ok((row.blob, reason))
    }
    pub(super) fn evaluation(&self, r: &Basis, row: &Row) -> Result<Evaluation> {
        let baseline = self.grown(r, r.seed.genome.hash())?;
        let s = &r.search;
        let set = run_set(baseline.blob, row.blob, s.inputs, s.sim, s.settings)?;
        let score = score_key(Sha256::digest(&set), s.measures, r.score_plan, JUDGE);
        Ok(Evaluation {
            run: row.fact.key(),
            output: row.blob,
            sources: [baseline.fact.key(), row.fact.key()].into(),
            set,
            score,
        })
    }
    pub(super) fn replay_baseline<'a>(&self, r: &'a Basis) -> Result<Baseline<'a>> {
        let e = self.evaluation(r, &self.grown(r, r.seed.genome.hash())?)?;
        let row = self.read(Key(Kind::Score, e.score.0))?;
        let recording = self.get(row.blob)?;
        rejudge_baseline(r.plan, &r.document, &r.seed.genome, &recording)
            .map_err(|e| self.within(row.fact.key(), e))
    }
    /// The body run of a genome and its score, if it has an output (D-82).
    pub(super) fn judged(&self, r: &Basis, g: GenomeHash) -> Result<Vec<Key>> {
        let row = self.grown(r, g)?;
        let mut keys = vec![row.fact.key()];
        if self.growth_result(&row)?.1.is_none() {
            keys.push(Key(Kind::Score, self.evaluation(r, &row)?.score.0));
        }
        Ok(keys)
    }
    /// Judge a genome's recording again. None if it has no output, and so no score.
    pub(super) fn judge_again(
        &self,
        r: &Basis,
        base: &Baseline,
        genome: &Genome,
    ) -> Result<Option<Judged>> {
        let row = self.grown(r, genome.hash())?;
        if matches!(row.fact,Fact::Run{ref result_kind,..} if result_kind=="gate") {
            return Ok(None);
        }
        let evaluation = self.evaluation(r, &row)?;
        let row = self.read(Key(Kind::Score, evaluation.score.0))?;
        let recording = self.get(row.blob)?;
        let survivor = gate(&row)
            .and_then(|gate| rejudge(base, genome, &recording, gate))
            .map_err(|e| self.within(Key(Kind::Score, evaluation.score.0), e))?;
        Ok(Some(Judged {
            evaluation,
            row,
            survivor,
        }))
    }
    fn replay(&self, r: &Basis, children: &[Child]) -> Result<Vec<Option<Survivor>>> {
        let base = self.replay_baseline(r)?;
        children
            .iter()
            .map(|c| {
                Ok(self
                    .judge_again(r, &base, &c.genome)?
                    .and_then(|j| j.survivor))
            })
            .collect()
    }
}

impl<'p, G: Grower, S: Simulator> Engine<'p, G, S> {
    fn save_growth(&mut self, r: &Run, g: &Genome, growth: Growth) -> Result<Row> {
        let run_key = r.run_key(g.hash());
        self.blobs
            .put(&BodyHash::bytes(r.search.template, r.baseline, g.hash()))?;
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
    fn save_score(
        &mut self,
        r: &Run,
        e: &Evaluation,
        gates: String,
        vector: String,
        calls: Vec<Value>,
    ) -> Result<Outcome> {
        self.blobs.put(&e.set)?;
        let key = self.save(
            e.fact(r, gates, vector),
            &canonical(&Value::Array(calls))?,
            &e.sources.iter().copied().collect::<Vec<_>>(),
        )?;
        let row = self.read(key)?;
        Ok((row.blob, gate(&row)?))
    }
    pub(super) fn genome(&self, season: Sha256, id: Sha256) -> Result<Genome> {
        let row = self.read(Key(Kind::Candidate, id))?;
        let Fact::Candidate {
            genome_hash,
            season: owner,
            ..
        } = row.fact
        else {
            return Err(store::Error::Corrupt.into());
        };
        let genome = read_genes(&self.blobs.get(row.blob)?)?;
        if owner != season || genome.hash() != genome_hash {
            return Err(store::Error::Corrupt.into());
        }
        Ok(genome)
    }

    fn claim(&mut self, season: Sha256, work: Work, last: u64) -> Result<Option<Claim>> {
        let key = work.key(season)?;
        let baseline = matches!(work, Work::Baseline(_));
        let mut job = self.queue.enqueue(season, key)?;
        if matches!(job.state, State::Done(_)) || (job.state == State::GateFailure && !baseline) {
            return Ok(None);
        }
        if job.state == State::GateFailure {
            return Err(Error::Baseline("baseline gate".into()));
        }
        if job.state == State::Failed {
            job = self
                .queue
                .apply(season, key, job.attempt, self.now, Action::Requeue)?
                .job;
        }
        if job.attempt < last {
            job = self
                .queue
                .apply(season, key, job.attempt, self.now, Action::Resume(last))?
                .job;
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

        Ok(Some(Claim {
            key,
            attempt,
            baseline,
        }))
    }
    fn finish(&mut self, season: Sha256, claim: Claim, result: Result<Outcome>) -> Result<()> {
        let Claim {
            key,
            attempt,
            baseline,
        } = claim;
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
            match self.meta.append(&d) {
                Err(store::Error::Conflict) if matches!(result, Err(Error::Infra(_))) => (),
                logged => logged?,
            }
        }
        let (_, failure) = result?;
        if let Some(reason) = failure
            && baseline
        {
            return Err(Error::Baseline(reason));
        }
        Ok(())
    }

    fn load<'a>(
        &mut self,
        r: &'a Run,
        g: &Genome,
        job: Work,
        pool: &impl Pool<(&'p G, &'p S)>,
        precheck: bool,
    ) -> Result<(Task<'a>, Option<Evaluation>)> {
        let baseline = matches!(job, Work::Baseline(_));
        let row = match self.cached(Key(Kind::Run, r.run_key(g.hash()).0))? {
            Some(row) => row,
            None if baseline => {
                let mut result = Err(Error::Worker);
                pool.run(
                    (self.grower, self.simulator),
                    vec![g],
                    |(grower, _), g, _: &mut dyn FnMut(())| grow(grower, r, g),
                    |_, event| {
                        if let Event::Finished(Some(value)) = event {
                            result = value;
                        }
                    },
                );
                self.save_growth(r, g, result?)?
            }
            None if matches!(job, Work::Grow(_)) => return Ok((Task::Grow, None)),
            None => return Err(store::Error::Missing.into()),
        };
        let output = self.view().growth_result(&row)?;
        if matches!(job, Work::Grow(_)) || output.1.is_some() {
            return Ok((Task::Cached(output), None));
        }
        let mut e = self.view().evaluation(r, &row)?;
        if baseline && precheck {
            self.precheck(r, e.output, pool)?;
        }
        if let Some(score) = self.cached(Key(Kind::Score, e.score.0))? {
            return Ok((Task::Cached((score.blob, gate(&score)?)), None));
        }
        let mut cached = Vec::with_capacity(r.rows.len());
        let (sim, settings) = (r.search.sim, r.search.settings);
        for saved in self
            .meta
            .results(self.blobs, e.output, sim, settings, &r.rows)?
        {
            cached.push(if let Some(result) = saved {
                e.sources.insert(result.batch);
                Some(decode(&result.bytes)?)
            } else {
                None
            });
        }
        let tuned = decode(&self.blobs.get(e.output)?)?;
        let base = if baseline {
            None
        } else {
            Some(self.view().replay_baseline(r)?)
        };
        Ok((
            Task::Test(Box::new(Test {
                tuned,
                base,
                cached,
            })),
            Some(e),
        ))
    }
    fn batch(&mut self, r: &Run, e: &mut Evaluation, batch: Batch) -> Result<()> {
        let mut rows = Vec::with_capacity(batch.len());
        for (i, value) in batch {
            rows.push((r.rows[i], canonical(&value)?));
        }
        let packed = store::result_batch(e.output, r.search.sim, r.search.settings, &rows);
        e.sources.insert(packed.0.key());
        self.meta.save_batch(
            self.blobs,
            &[packed],
            &[&r.identity.simulator, &r.identity.settings],
            &[e.run],
            self.now,
        )?;
        Ok(())
    }
    fn dispatch(
        &mut self,
        r: &Run,
        season: Sha256,
        jobs: Vec<Work>,
        pool: &impl Pool<(&'p G, &'p S)>,
        precheck: bool,
    ) -> Result<()> {
        if jobs.is_empty() {
            return Ok(());
        }
        let mut last = BTreeMap::new();
        for d in self.meta.decisions(season)? {
            let n = last.entry(d.job).or_insert(0);
            *n = (*n).max(d.attempt);
        }
        pool.scope(
            (self.grower, self.simulator),
            jobs.len(),
            |ctx, (g, task), emit| work(ctx, r, &g, task, emit),
            |wave| {
                let mut pending = jobs.into_iter().peekable();
                while pending.peek().is_some() {
                    let mut seen = BTreeSet::new();
                    let mut active = vec![];
                    let mut tasks = vec![];
                    let mut errors = BTreeMap::new();
                    while tasks.len() < pool.width() {
                        let Some(&job) = pending.peek() else { break };
                        let genome = match job {
                            Work::Baseline(h) if h == r.seed.genome.hash().0 => {
                                Ok(r.seed.genome.clone())
                            }
                            Work::Baseline(_) => Err(store::Error::Corrupt.into()),
                            Work::Grow(id) | Work::Test(id) => self.genome(season, id),
                        };
                        // A duplicate waits for the preceding wave's durable result.
                        if let Ok(g) = &genome
                            && !seen.insert(g.hash().0)
                        {
                            break;
                        }
                        pending.next();
                        let loaded = (|| {
                            let g = genome?;
                            let Some(claim) = self.claim(
                                season,
                                job,
                                *last.get(&job.key(season)?).unwrap_or(&0),
                            )?
                            else {
                                return Ok(());
                            };
                            match self.load(r, &g, job, pool, precheck) {
                                Ok((task, e)) => {
                                    active.push((Some(claim), g.clone(), e));
                                    tasks.push((g, task));
                                    Ok(())
                                }
                                Err(err) => self.finish(season, claim, Err(err)),
                            }
                        })();
                        if let Err(err) = loaded {
                            errors.insert(tasks.len(), err);
                            break;
                        }
                    }
                    // A failed load still leaves a prefix of earlier jobs to commit.
                    wave.submit(tasks, &mut |i, event| {
                        let (claim, g, e) = &mut active[i];
                        match event {
                            Event::Batch(batch) => {
                                if !errors.contains_key(&i)
                                    && let Err(err) = self.batch(r, e.as_mut().unwrap(), batch)
                                {
                                    errors.insert(i, err);
                                }
                            }
                            Event::Finished(reply) => {
                                let result = match errors.remove(&i) {
                                    Some(err) => Err(err),
                                    None => {
                                        reply.unwrap_or(Err(Error::Worker)).and_then(
                                            |out| match out {
                                                Reply::Cached(result) => Ok(result),
                                                Reply::Grown(growth) => {
                                                    let row = self.save_growth(r, g, growth)?;
                                                    self.view().growth_result(&row)
                                                }
                                                Reply::Judged {
                                                    gates,
                                                    vector,
                                                    calls,
                                                } => self.save_score(
                                                    r,
                                                    e.as_ref().unwrap(),
                                                    gates,
                                                    vector,
                                                    calls,
                                                ),
                                            },
                                        )
                                    }
                                };
                                if let Err(err) = self.finish(season, claim.take().unwrap(), result)
                                {
                                    errors.insert(i, err);
                                }
                            }
                        }
                    });
                    if let Some((_, err)) = errors.pop_first() {
                        return Err(err);
                    }
                }
                Ok(())
            },
        )
    }

    pub fn execute(&mut self, r: &Run, season: Sha256, work: Work) -> Result<()> {
        self.dispatch(r, season, vec![work], &Serial, false)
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
        self.drive_step(r, n, &Serial, false, order)
    }
    pub fn step_with(
        &mut self,
        r: &Run,
        n: u32,
        pool: &impl Pool<(&'p G, &'p S)>,
    ) -> Result<Stage> {
        self.drive_step(r, n, pool, true, |_| {})
    }
    fn drive_step(
        &mut self,
        r: &Run,
        n: u32,
        pool: &impl Pool<(&'p G, &'p S)>,
        checked: bool,
        order: impl FnOnce(&mut [Work]),
    ) -> Result<Stage> {
        match self.try_step(r, n, pool, checked, order) {
            Err(Error::Store(store::Error::InvalidTransition)) if self.meta.abandoned(r.id)? => {
                Err(Error::Abandoned(r.id))
            }
            result => result,
        }
    }

    fn try_step(
        &mut self,
        r: &Run,
        n: u32,
        pool: &impl Pool<(&'p G, &'p S)>,
        checked: bool,
        order: impl FnOnce(&mut [Work]),
    ) -> Result<Stage> {
        if self.finished(r)? {
            return Ok(Stage::Closed);
        }
        let season = season_id(r.id, n);
        let stage = self.meta.stage(season)?;
        if stage == Stage::Abandoned {
            return Err(Error::Abandoned(r.id));
        }
        self.refuse_divergence(r.id, season, n)?;
        let slots = if matches!(stage, Stage::Born | Stage::Grown) {
            r.slots(season)?
        } else {
            vec![]
        };
        let Some((next, mut jobs)) = plan(stage, r.seed.genome.hash(), &slots) else {
            return Ok(Stage::Closed);
        };
        order(&mut jobs);
        self.dispatch(r, season, jobs, pool, checked && n == 0)?;
        if checked && stage == Stage::Tested {
            self.recheck(r, n, pool)?;
        }
        match next {
            Stage::Born | Stage::Scored | Stage::Observed => {
                let frozen = self.view().frozen(r, n)?;
                if next == Stage::Born {
                    self.birth(r, n, &frozen)?
                } else {
                    let children = r.children(n, &frozen)?;
                    let scores = self.view().replay(r, &children)?;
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
            match self.meta.stage(season)? {
                Stage::Abandoned => Err(Error::Abandoned(r.id)),
                current => Ok(current),
            }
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
