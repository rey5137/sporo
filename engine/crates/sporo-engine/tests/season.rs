//! AC-M1-05, AC-M1-17, AC-M1-35.
use sporo_conformance::Memory;
use sporo_core::{
    genome::{GeneValue, Genome},
    hash::*,
    input::{Case, Unit},
    measure::{MeasureSet, Value},
    plan::Plan,
    season::*,
    store::{
        self, Action, BlobStore, Decision, DecisionLog, Fact, Job, JobQueue, Key, Kind, MetaStore,
        Row, Split, Status, Transition,
    },
    streams::{Stream, StreamKey},
    wire::{canonical, json},
};
use sporo_engine::{Engine, Error, Result, Store};
use sporo_queue_mem::Queue;
use sporo_store_fs::Folder;
use sporo_store_sqlite::{
    Sqlite,
    inputs::{InputBatch, InputRow},
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
};

fn plan(weight: u32) -> Plan {
    let data = json!({
    "format":1,"manifest_hash":"0".repeat(64),"baseline_hash":Sha256::digest(b"6").to_string(),
    "habitat":{"name":"example","input":"units","simulate":"example","cases_per_season":7},
    "seed":{"name":"example","genes":[{"name":"x","each":"item","min":0,"max":12}]},
    "thrive":{"must":[{"check":"safe"},{"measure":"limit","kind":"records","scope":"all","at_least":1}],
    "less":[],"more":[{"measure":"mean","weight":weight,"kind":"records","scope":"niche","tag":"group"}],"population":3},
    "breed":{"parents_top_pct":20,"mutate_pct":20,"mix_from_parents":2},
    "niches":{"by":"group","values":["a","b"]},"run":{"project_seed":"42","seasons":3,"mode":"fast"},"fossil":{"every":"patch"}
    });
    Plan::read(&canonical(&data).unwrap()).unwrap()
}
fn import(m: &mut Sqlite, b: &mut dyn BlobStore, count: usize) {
    let mut batch = InputBatch::new(Split::Train);
    let mut hashes = vec![];
    for i in (1..=count).rev() {
        let v = json!({"case":format!("{i:064x}"),"seed":"7","input":i,"units":[
 {"id":format!("u{i}"),"tags":{"group":"a"}},{"id":format!("v{i}"),"tags":{"group":"b"}}]});
        let bytes = canonical(&v).unwrap();
        batch.add(InputRow::new(i, &bytes).unwrap()).unwrap();
        hashes.push(InputHash(
            hash_tuple("sporo/input/v1", &[Field::Bytes(&bytes)]).unwrap(),
        ));
    }
    hashes.reverse();
    m.import_inputs(b, &batch).unwrap();
    sporo_conformance::train(m, &hashes);
}
#[derive(Default)]
struct Spy {
    race: Option<Arc<Barrier>>,
    disagree: bool,
    exceptional: Option<f64>,
    growth_error: Cell<Option<GrowthError>>,
    large: bool,
    sim: u8,
    measure: u8,
    fail: Cell<bool>,
    fail_child_b: Cell<bool>,
    reject: bool,
    reject_child: bool,
    bad_growth: bool,
    grows: RefCell<Vec<GenomeHash>>,
    checked: RefCell<Vec<i64>>,
    batches: RefCell<Vec<(i64, Vec<u64>)>>,
    selections: RefCell<Vec<Vec<usize>>>,
}
impl Grower for Spy {
    fn settings(&self) -> SandboxSettings {
        SandboxSettings::new(500, 1)
    }
    fn template(&self) -> TemplateHash {
        TemplateHash(Sha256([1; 32]))
    }
    fn seed(&self, _: &Plan, _: &Value) -> std::result::Result<Seed, String> {
        let path = "items.1.x".to_string();
        Ok(Seed {
            genome: Genome::new([(path.clone(), GeneValue::Int(6))]).unwrap(),
            bounds: BTreeMap::from([(path, 0..=12)]),
        })
    }
    fn grow(&self, _: &Plan, raw: &Value, g: &Genome) -> std::result::Result<Growth, GrowthError> {
        if self.large {
            assert_eq!(raw, &json!(9007199254740993_i64));
        }
        if let Some(err) = self.growth_error.take() {
            return Err(err);
        }
        self.grows.borrow_mut().push(g.hash());
        let GeneValue::Int(n) = g.genes()["items.1.x"] else {
            unreachable!()
        };
        Ok(Growth {
            output: if self.bad_growth && n != 6 {
                Err("bounds".into())
            } else {
                Ok(canonical(&json!(n)).map_err(GrowthError::InvalidInput)?)
            },
            trace: vec![Sha256([9; 32])],
            fuel: 41,
        })
    }
}
struct Sim<'a> {
    spy: &'a Spy,
    n: i64,
    count: usize,
}
impl Simulator for Spy {
    type Error = String;
    type Session<'a> = Sim<'a>;
    fn identity(&self, baseline: &Value, _: &str) -> std::result::Result<Identity, String> {
        if self.large {
            assert_eq!(baseline, &json!("9007199254740993"));
        }
        Ok(Identity {
            simulator: vec![self.sim],
            settings: vec![99],
            measures: MeasureId(Sha256([self.measure; 32])),
        })
    }
    fn start(
        &self,
        tuned: &Value,
        _: &str,
        expected: &Identity,
    ) -> std::result::Result<Sim<'_>, String> {
        assert_eq!(expected.simulator, [self.sim]);
        assert_eq!(expected.settings, [99]);
        assert_eq!(expected.measures, MeasureId(Sha256([self.measure; 32])));
        Ok(Sim {
            spy: self,
            n: tuned.as_i64().unwrap(),
            count: 0,
        })
    }
}
impl MeasureSet for Sim<'_> {
    type Error = String;
    fn check(
        &mut self,
        name: &str,
        _: &Value,
        baseline: &Value,
    ) -> std::result::Result<Option<String>, String> {
        assert_eq!(name, "safe");
        if self.spy.large {
            assert_eq!(baseline, &json!("9007199254740993"));
        }
        self.spy.checked.borrow_mut().push(self.n);
        Ok((self.spy.reject || self.spy.reject_child && self.n != 6).then(|| "denied".into()))
    }
    fn measure(
        &mut self,
        name: &str,
        selections: &[Vec<usize>],
    ) -> std::result::Result<Vec<f64>, String> {
        assert!(self.count > 0);
        if name == "limit" {
            assert_eq!(selections[0].len(), self.count)
        }
        self.spy
            .selections
            .borrow_mut()
            .extend_from_slice(selections);
        if let Some(x) = self.spy.exceptional {
            let value = if self.n == 6 || name == "limit" && x.is_finite() && x >= 1. {
                1.
            } else {
                x
            };
            return Ok(vec![value; selections.len()]);
        }
        Ok(vec![self.n as f64 + 1.; selections.len()])
    }
    fn measure_output(&mut self, _: &str, _: &Value) -> std::result::Result<f64, String> {
        unreachable!()
    }
}
impl Session for Sim<'_> {
    fn simulate(&mut self, cases: &[Case]) -> std::result::Result<Vec<Value>, String> {
        if self.spy.fail.replace(false)
            || (self.n != 6 && cases[0].input == 6 && self.spy.fail_child_b.replace(false))
        {
            return Err(format!("exhausted {}", cases[0].case));
        }
        if let Some(barrier) = &self.spy.race {
            barrier.wait();
            return Ok(vec![json!(self.spy.disagree)]);
        }
        self.spy.batches.borrow_mut().push((
            self.n,
            cases.iter().map(|c| c.input.as_u64().unwrap()).collect(),
        ));
        Ok(cases.iter().map(|c| c.input.clone()).collect())
    }
    fn summarize(
        &mut self,
        cases: &[Case],
        results: &[Value],
    ) -> std::result::Result<Vec<Unit>, String> {
        if self.spy.race.is_none() {
            assert_eq!(
                cases.iter().map(|c| &c.input).collect::<Vec<_>>(),
                results.iter().collect::<Vec<_>>()
            );
        }
        let units = cases
            .iter()
            .flat_map(|c| c.units.clone())
            .collect::<Vec<_>>();
        self.count = units.len();
        Ok(units)
    }
    fn finish(self) -> std::result::Result<(), String> {
        Ok(())
    }
}
fn drive(
    m: &mut dyn Store,
    b: &mut dyn BlobStore,
    q: &mut dyn JobQueue,
    spy: &Spy,
    w: u32,
    order: u8,
) -> Result<Sha256> {
    let mut engine = Engine {
        meta: m,
        blobs: b,
        queue: q,
        grower: spy,
        simulator: spy,
        now: 0,
    };
    let p = plan(w);
    let run = engine.prepare(&p, b"6", "1")?;
    if order == 0 {
        engine.run(&run)?
    } else {
        let mut stream = Stream::new(StreamKey(Sha256([4; 32])));
        for n in 0..3 {
            for _ in 0..7 {
                engine.step_ordered(&run, n, |jobs| {
                    if order == 1 {
                        jobs.reverse()
                    } else {
                        stream.shuffle(jobs)
                    }
                })?;
            }
        }
    }
    Ok(run.id())
}

#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    sources: Vec<(String, String)>,
    rows: Vec<Row>,
    blobs: BTreeMap<Sha256, Vec<u8>>,
    progress: Vec<(Sha256, Stage, Vec<Decision>)>,
}
impl Snapshot {
    fn new(m: &Sqlite, b: &dyn BlobStore) -> Self {
        let keys = m.keys().unwrap();
        let rows = keys.iter().map(|k| m.read(*k, 0).unwrap()).collect();
        let blobs = b
            .list()
            .unwrap()
            .into_iter()
            .map(|h| (h, b.get(h).unwrap()))
            .collect();
        let progress = keys
            .iter()
            .filter(|k| k.0 == Kind::Season)
            .map(|k| (k.1, m.stage(k.1).unwrap(), m.decisions(k.1).unwrap()))
            .collect();
        Self {
            sources: m.test_result_runs().unwrap(),
            rows,
            blobs,
            progress,
        }
    }
    fn compare(&self, other: &Self) {
        assert_eq!(self.rows.len(), other.rows.len());
        for (a, b) in self.rows.iter().zip(&other.rows) {
            assert_eq!(a, b)
        }
        assert_eq!(self.progress, other.progress);
        assert!(!self.sources.is_empty());
        assert_eq!(self.sources, other.sources);
        assert_eq!(self.blobs.len(), other.blobs.len());
        for (k, v) in &self.blobs {
            assert_eq!(other.blobs.get(k), Some(v))
        }
    }
}
fn calm(order: u8) -> Snapshot {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    import(&mut m, &mut b, 1);
    drive(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &Spy::default(),
        1,
        order,
    )
    .unwrap();
    Snapshot::new(&m, &b)
}
/// AC-M1-17. Repeat the project seed with three job schedules.
#[test]
fn completion_order() {
    let expected = calm(0);
    assert_eq!(expected.progress.len(), 3);
    assert!(
        expected
            .progress
            .iter()
            .all(|(_, s, d)| *s == Stage::Closed && d.is_empty())
    );
    for order in [0, 1, 2] {
        expected.compare(&calm(order))
    }
}
/// AC-M1-05, AC-M1-17. Stages, gate order, selection by tag and cache boundaries.
#[test]
fn stages_and_rescore() {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    import(&mut m, &mut b, 7);
    let mut spy = Spy::default();
    let counts = |m: &Sqlite| {
        let keys = m.keys().unwrap();
        [Kind::Run, Kind::Result, Kind::Score].map(|k| keys.iter().filter(|key| key.0 == k).count())
    };
    let id = drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap();
    let [runs, results, scores] = counts(&m);
    assert!(runs > 1);
    assert_eq!(results, runs * 7);
    assert_eq!(scores, runs);
    assert_eq!(spy.grows.borrow().len(), runs);
    assert_eq!(spy.checked.borrow().len(), runs);
    assert_eq!(spy.batches.borrow().len(), runs * 2);
    for batches in spy.batches.borrow().as_chunks::<2>().0 {
        assert_eq!(batches[0].0, batches[1].0);
        assert_eq!(batches[0].1, [1, 2, 3, 4, 5]);
        assert_eq!(batches[1].1, [6, 7]);
    }
    for start in [0, 1] {
        assert!(
            spy.selections
                .borrow()
                .contains(&(start..14).step_by(2).collect::<Vec<_>>())
        )
    }
    let mut snapshot = Snapshot::new(&m, &b);
    assert_eq!(
        drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap(),
        id
    );
    snapshot.compare(&Snapshot::new(&m, &b));
    assert_eq!(spy.checked.borrow().len(), runs);
    spy.measure = 1;
    assert_ne!(
        drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap(),
        id
    );
    assert_eq!(counts(&m), [runs, results, scores * 2]);
    drive(&mut m, &mut b, &mut Queue::default(), &spy, 2, 0).unwrap();
    assert_eq!(counts(&m), [runs, results, scores * 3]);
    assert_eq!(spy.batches.borrow().len(), runs * 2);
    spy.sim = 2;
    drive(&mut m, &mut b, &mut Queue::default(), &spy, 2, 0).unwrap();
    assert_eq!(counts(&m), [runs, results * 2, scores * 4]);
    assert_eq!(spy.grows.borrow().len(), runs);
    assert_eq!(spy.batches.borrow().len(), runs * 4);
    snapshot = Snapshot::new(&m, &b);
    assert!(snapshot.rows.iter().any(|r| r.status == Status::Retired));
}
/// AC-M1-17. Store a refusal once and never run cases for it.
#[test]
fn gates_stop_before_cases() {
    for (reject, reject_child, bad_growth) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
        import(&mut m, &mut b, 1);
        let spy = Spy {
            reject,
            reject_child,
            bad_growth,
            ..Spy::default()
        };
        for _ in 0..2 {
            let result = drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0);
            if reject {
                assert_eq!(result, Err(Error::Baseline("safe: denied".into())));
                assert!(!m.keys().unwrap().iter().any(|k| k.0 == Kind::Candidate));
                assert!(spy.batches.borrow().is_empty());
            } else {
                result.unwrap();
                assert_eq!(*spy.batches.borrow(), [(6, vec![1])]);
            }
        }
        let checked = spy.checked.borrow();
        assert_eq!(checked.iter().collect::<BTreeSet<_>>().len(), checked.len());
        assert_eq!(checked.len() > 1, reject_child);
        let rows = Snapshot::new(&m, &b).rows;
        assert_eq!(
            rows.iter()
                .any(|r| matches!(&r.fact,Fact::Run{result_kind,..} if result_kind=="gate")),
            bad_growth
        );
    }
}
/// AC-M1-17. Exhaustion leaves the stage in place, with just the audit decision after recovery.
#[test]
fn exhausted() {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    import(&mut m, &mut b, 1);
    let spy = Spy::default();
    spy.fail.set(true);
    assert!(
        matches!(drive(&mut m,&mut b,&mut Queue::default(),&spy,1,0),Err(Error::Infra(s)) if s.contains(&format!("{:064x}",1)))
    );
    let stopped = Snapshot::new(&m, &b);
    assert_eq!(stopped.progress[0].1, Stage::Planned);
    assert!(!stopped.rows.iter().any(|r| r.kind == Kind::Score));
    let decisions = &stopped.progress[0].2;
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].kind, "infra failed");
    assert_eq!(decisions[0].attempt, 1);
    drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap();
    let mut recovered = Snapshot::new(&m, &b);
    assert_eq!(
        recovered
            .progress
            .iter()
            .flat_map(|(_, _, d)| d)
            .collect::<Vec<_>>(),
        decisions.iter().collect::<Vec<_>>()
    );
    for (_, _, d) in &mut recovered.progress {
        d.clear()
    }
    calm(0).compare(&recovered);
}

/// AC-M1-17. A failed child resumes from saved smoke results without competing for a rank early.
#[test]
fn resume_stage_b() {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    import(&mut m, &mut b, 7);
    let spy = Spy::default();
    spy.fail_child_b.set(true);
    let result = drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0);
    assert!(matches!(result,Err(Error::Infra(s)) if s.contains(&format!("{:064x}",6))));
    let stopped = Snapshot::new(&m, &b);
    assert_eq!(stopped.progress[0].1, Stage::Grown);
    assert_eq!(
        stopped
            .rows
            .iter()
            .filter(|r| r.kind == Kind::Score)
            .count(),
        1
    );
    assert!(!stopped.rows.iter().any(|r| r.kind == Kind::Elite));
    drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap();
    let mut recovered = Snapshot::new(&m, &b);
    let results = recovered
        .rows
        .iter()
        .filter(|r| r.kind == Kind::Result)
        .count();
    assert_eq!(
        spy.batches
            .borrow()
            .iter()
            .map(|(_, cases)| cases.len())
            .sum::<usize>(),
        results
    );
    for (_, _, d) in &mut recovered.progress {
        d.clear();
    }
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    import(&mut m, &mut b, 7);
    drive(&mut m, &mut b, &mut Queue::default(), &Spy::default(), 1, 0).unwrap();
    Snapshot::new(&m, &b).compare(&recovered);
}

#[derive(Default)]
struct Hooks {
    count: AtomicUsize,
    cut: usize,
    after: bool,
    barrier: Option<Barrier>,
    wins: AtomicUsize,
    stages: std::sync::Mutex<BTreeSet<Stage>>,
    reads: std::sync::Mutex<BTreeSet<Key>>,
    jobs: std::sync::Mutex<Vec<(Sha256, JobKey)>>,
}
impl Hooks {
    fn write<T>(&self, op: impl FnOnce() -> store::Result<T>) -> store::Result<T> {
        let stop = self.count.fetch_add(1, Ordering::SeqCst) + 1 == self.cut;
        let killed = || store::Error::Backend("killed".into());
        if stop && !self.after {
            return Err(killed());
        }
        let value = op()?;
        if stop {
            return Err(killed());
        }
        Ok(value)
    }
}
struct Watch<'a, T>(T, &'a Hooks);
impl<B: BlobStore> BlobStore for Watch<'_, B> {
    fn put(&mut self, data: &[u8]) -> store::Result<Sha256> {
        self.1.write(|| {
            let h = self.0.put(data)?;
            assert_eq!(h, Sha256::digest(data));
            Ok(h)
        })
    }
    fn get(&self, h: Sha256) -> store::Result<Vec<u8>> {
        let bytes = self.0.get(h)?;
        assert_eq!(Sha256::digest(&bytes), h);
        Ok(bytes)
    }
    fn list(&self) -> store::Result<Vec<Sha256>> {
        unreachable!()
    }
    fn remove(&mut self, _: Sha256) -> store::Result<()> {
        unreachable!()
    }
}
impl JobQueue for Watch<'_, Queue> {
    fn enqueue(&mut self, season: Sha256, key: JobKey) -> store::Result<Job> {
        self.1.jobs.lock().unwrap().push((season, key));
        self.1.write(|| self.0.enqueue(season, key))
    }
    fn apply(
        &mut self,
        season: Sha256,
        key: JobKey,
        attempt: u64,
        now: i64,
        action: Action,
    ) -> store::Result<Transition> {
        let mut owned = None;
        let result = self.1.write(|| {
            let change = self.0.apply(season, key, attempt, now, action)?;
            if matches!(action, Action::Claim(_)) {
                owned = Some(change.job.attempt);
            }
            Ok(change)
        });
        match (result, owned) {
            (Err(cause), Some(attempt)) => Err(store::Error::ClaimInterrupted {
                attempt,
                cause: Box::new(cause),
            }),
            (result, _) => result,
        }
    }
}
impl TrainInputs for Watch<'_, Sqlite> {
    fn train_hashes(&self, now: i64) -> store::Result<Vec<InputHash>> {
        self.0.train_hashes(now)
    }
}
impl DecisionLog for Watch<'_, Sqlite> {
    fn append(&mut self, d: &Decision) -> store::Result<()> {
        self.1.write(|| self.0.append(d))
    }
    fn decisions(&self, s: Sha256) -> store::Result<Vec<Decision>> {
        self.0.decisions(s)
    }
}
impl Progress for Watch<'_, Sqlite> {
    fn stage(&self, s: Sha256) -> store::Result<Stage> {
        let value = self.0.stage(s)?;
        self.1.stages.lock().unwrap().insert(value);
        Ok(value)
    }
    fn advance(&mut self, s: Sha256, old: Stage, next: Stage) -> store::Result<bool> {
        if let Some(barrier) = &self.1.barrier {
            barrier.wait();
        }
        self.1.write(|| {
            let won = self.0.advance(s, old, next)?;
            if won {
                self.1.wins.fetch_add(1, Ordering::SeqCst);
            }
            self.1.stages.lock().unwrap().insert(next);
            Ok(won)
        })
    }
}
impl MetaStore for Watch<'_, Sqlite> {
    fn layout(&self) -> store::Result<store::Layout> {
        self.0.layout()
    }
    fn insert(
        &mut self,
        b: &dyn BlobStore,
        f: &Fact,
        h: Sha256,
        links: &[Key],
        expiry: Option<i64>,
        now: i64,
    ) -> store::Result<()> {
        self.1.write(|| {
            b.get(h)?;
            for blob in store::references(f).0 {
                b.get(blob)?;
            }
            self.0.insert(b, f, h, links, expiry, now)
        })
    }
    fn read(&self, key: Key, now: i64) -> store::Result<Row> {
        self.1.reads.lock().unwrap().insert(key);
        self.0.read(key, now)
    }
    fn status(
        &mut self,
        b: &dyn BlobStore,
        k: Key,
        from: Status,
        to: Status,
        now: i64,
    ) -> store::Result<()> {
        self.1.write(|| {
            self.0.read(k, now)?;
            self.0.status(b, k, from, to, now)
        })
    }
    fn keys(&self) -> store::Result<Vec<Key>> {
        unreachable!()
    }
    fn collect(&mut self, _: &mut dyn BlobStore, _: i64, _: u64) -> store::Result<()> {
        unreachable!()
    }
}
fn interrupted(cut: usize, after: bool) -> (Snapshot, usize) {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    import(&mut m, &mut b, 1);
    let hooks = Hooks {
        cut,
        after,
        ..Hooks::default()
    };
    let mut m = Watch(m, &hooks);
    let mut b = Watch(b, &hooks);
    let result = drive(
        &mut m,
        &mut b,
        &mut Watch(Queue::default(), &hooks),
        &Spy::default(),
        1,
        0,
    );
    if cut > 0 {
        assert_eq!(
            result,
            Err(Error::Store(store::Error::Backend("killed".into()))),
            "cut {cut}, after {after}"
        );
        drive(
            &mut m,
            &mut b,
            &mut Watch(Queue::default(), &hooks),
            &Spy::default(),
            1,
            0,
        )
        .unwrap();
    } else {
        let id = result.unwrap();
        planned_keys(&m.0, id, &hooks.jobs.lock().unwrap());
    }
    let snapshot = Snapshot::new(&m.0, &b.0);
    assert_eq!(
        *hooks.stages.lock().unwrap(),
        Stage::ALL.into_iter().collect()
    );
    let keys = snapshot
        .rows
        .iter()
        .map(|r| r.fact.key())
        .collect::<BTreeSet<_>>();
    assert!(hooks.reads.lock().unwrap().is_subset(&keys));
    (snapshot, hooks.count.load(Ordering::SeqCst))
}
/// AC-M1-17. Lose the queue immediately before and after each port write.
#[test]
fn kill_and_resume() {
    let (expected, writes) = interrupted(0, false);
    assert!(writes > 100);
    std::thread::scope(|scope| {
        for offset in 1..=6 {
            let snapshot = &expected;
            scope.spawn(move || {
                for cut in (offset..=writes).step_by(6) {
                    for after in [false, true] {
                        snapshot.compare(&interrupted(cut, after).0)
                    }
                }
            });
        }
    });
}
fn planned_keys(m: &Sqlite, id: Sha256, actual: &[(Sha256, JobKey)]) {
    let mut jobs = vec![];
    let baseline = Spy::default()
        .seed(&plan(1), &json!(6))
        .unwrap()
        .genome
        .hash();
    for n in 0..3 {
        let season = season_id(id, n);
        jobs.push((season, job_key("baseline", season, baseline.0).unwrap()));
        let mut candidates = vec![];
        for niche in ["a", "b"] {
            let founder = cand_id(season_id(id, 0), niche, 0).unwrap();
            for child in 0..3 {
                let candidate = cand_id(season, niche, child).unwrap();
                candidates.push(candidate);
                let row = m.read(Key(Kind::Candidate, candidate), 0).unwrap();
                let Fact::Candidate {
                    parent_ids,
                    genome_hash,
                    ..
                } = row.fact
                else {
                    panic!()
                };
                if candidate == founder {
                    assert_eq!(genome_hash, baseline);
                    assert!(parent_ids.is_empty());
                } else if n == 0 || child > 0 {
                    assert_eq!(parent_ids, [founder]);
                } else {
                    assert_eq!(parent_ids.len(), 2);
                    for parent in parent_ids {
                        let previous = season_id(id, n - 1);
                        let key = elite_id(previous, niche, parent).unwrap();
                        assert_eq!(
                            m.read(Key(Kind::Elite, key), 0).unwrap().status,
                            Status::Retired
                        );
                    }
                }
            }
        }
        for kind in ["grow", "test"] {
            for &candidate in &candidates {
                jobs.push((season, job_key(kind, season, candidate).unwrap()));
            }
        }
        let after = m.read(Key(Kind::After, season), 0).unwrap();
        if n < 2 {
            let next = m.read(Key(Kind::Season, season_id(id, n + 1)), 0).unwrap();
            assert!(
                matches!(next.fact,Fact::Season{organ_state_hash,..} if organ_state_hash.0==after.blob)
            );
        }
    }
    assert_eq!(actual, jobs);
}

/// AC-M1-35. A miss is allowed only for a derived key, verified against the completed store.
#[test]
fn hash_references() {
    let (snapshot, _) = interrupted(0, false);
    calm(0).compare(&snapshot);
    for s in ["current", "runs/last", "../season"] {
        assert_eq!(store::reference(s), Err(store::Error::Corrupt))
    }
    let mut current = BTreeSet::new();
    for row in &snapshot.rows {
        if let Fact::Elite {
            season,
            ref niche,
            rank,
            cand_id,
            elite_id: id,
        } = row.fact
        {
            assert_eq!(elite_id(season, niche, cand_id).unwrap(), id);
            assert!(row.links.contains(&Key(Kind::After, season)));
            if row.status == Status::Current {
                current.insert((season, niche, rank));
            } else {
                assert_eq!(row.status, Status::Retired);
            }
        }
        if let Fact::Run {
            fuel, trace_hash, ..
        } = row.fact
        {
            assert_eq!(fuel, 41);
            assert_eq!(
                snapshot.blobs[&trace_hash],
                canonical(&json!([Sha256([9; 32]).to_string()])).unwrap()
            );
        }
        let key = row.fact.key();
        assert_eq!(store::reference(&key.1.to_string()), Ok(key.1));
        assert!(snapshot.blobs.contains_key(&row.blob));
        for link in &row.links {
            assert!(snapshot.rows.iter().any(|r| r.fact.key() == *link))
        }
    }
    assert_eq!(current.iter().filter(|(_, _, rank)| *rank == 0).count(), 2);
    assert_eq!(
        current
            .iter()
            .map(|(s, _, _)| s)
            .collect::<BTreeSet<_>>()
            .len(),
        1
    );
}
struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
impl Dir {
    fn open(&self) -> (Sqlite, Folder) {
        (
            Sqlite::open(self.0.join("meta")).unwrap(),
            Folder::open(self.0.join("blobs")).unwrap(),
        )
    }
}
/// AC-M1-17. Both drivers do each step before either may advance. Reopen between steps.
#[test]
fn race_and_reopen() {
    let path = std::env::temp_dir().join(format!("seasons-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let dir = Dir(path);
    {
        let (mut m, mut b) = dir.open();
        import(&mut m, &mut b, 1);
    }
    for n in 0..3 {
        for pair in Stage::ALL.windows(2) {
            let hooks = Arc::new(Hooks {
                barrier: Some(Barrier::new(2)),
                ..Hooks::default()
            });
            std::thread::scope(|scope| {
                for _ in 0..2 {
                    let (m, mut b) = dir.open();
                    let h = hooks.clone();
                    scope.spawn(move || {
                        let mut m = Watch(m, &h);
                        let mut queue = Queue::default();
                        let spy = Spy::default();
                        let mut engine = Engine {
                            meta: &mut m,
                            blobs: &mut b,
                            queue: &mut queue,
                            grower: &spy,
                            simulator: &spy,
                            now: 0,
                        };
                        let p = plan(1);
                        let r = engine.prepare(&p, b"6", "1").unwrap();
                        assert_eq!(engine.meta.stage(season_id(r.id(), n)), Ok(pair[0]));
                        assert_eq!(engine.step(&r, n).unwrap(), pair[1]);
                    });
                }
            });
            assert_eq!(hooks.wins.load(Ordering::SeqCst), 1);
        }
    }
    let (m, b) = dir.open();
    calm(0).compare(&Snapshot::new(&m, &b));
}

fn fixture() -> (Sqlite, Memory) {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    import(&mut m, &mut b, 1);
    (m, b)
}

/// AC-M1-17. Sweep across the grace period at every restart boundary, including handoff.
#[test]
fn sweep_open() {
    let (mut m, mut b) = fixture();
    let p = plan(1);
    let spy = Spy::default();
    for n in 0..3 {
        for stage in Stage::ALL {
            let mut queue = Queue::default();
            let mut driver = Engine {
                meta: &mut m,
                blobs: &mut b,
                queue: &mut queue,
                grower: &spy,
                simulator: &spy,
                now: 0,
            };
            let r = driver.prepare(&p, b"6", "1").unwrap();
            assert_eq!(driver.meta.stage(season_id(r.id(), n)), Ok(stage));
            if stage == Stage::Closed && n == 2 {
                break;
            }
            driver.meta.collect(driver.blobs, 0, 1).unwrap();
            driver.meta.collect(driver.blobs, 1, 1).unwrap();
            if stage != Stage::Closed {
                assert_eq!(driver.step(&r, n).unwrap(), stage.next().unwrap());
            }
        }
    }
    calm(0).compare(&Snapshot::new(&m, &b));
    m.collect(&mut b, 2, 1).unwrap();
    m.collect(&mut b, 3, 1).unwrap();
    assert!(!m.keys().unwrap().iter().any(|k| k.0 == Kind::Score));
    assert!(m.keys().unwrap().iter().any(|k| k.0 == Kind::Elite));
}

/// AC-M1-17. A failing threshold has exactly the same text during replay.
#[test]
fn signed_zero_reason() {
    for value in [
        -0.,
        f64::from_bits(1),
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        let (mut m, mut b) = fixture();
        let spy = Spy {
            exceptional: Some(value),
            ..Spy::default()
        };
        drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap();
        let reason = if value.is_finite() {
            format!("limit {value} failed AtLeast(1.0)")
        } else {
            "limit non-finite in all".into()
        };
        assert!(
            Snapshot::new(&m, &b)
                .rows
                .iter()
                .any(|row| matches!(&row.fact,Fact::Score{gates,..} if gates==&reason)),
            "{reason}"
        );
    }
}

/// AC-M1-17. Large integral binary64 values survive in both recordings and score vectors.
#[test]
fn wide_score() {
    let (mut m, mut b) = fixture();
    let spy = Spy {
        exceptional: Some(1e17),
        ..Spy::default()
    };
    drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap();
    assert!(Snapshot::new(&m, &b).rows.iter().any(
        |row| matches!(&row.fact,Fact::Score{vector,..} if vector.contains("f64:4376345785d8a000"))
    ));
}

/// AC-M1-17. A new drive retains the failed attempt and can use the original queue.
#[test]
fn retry_queue() {
    let (mut m, mut b) = fixture();
    let mut queue = Queue::default();
    let spy = Spy::default();
    spy.growth_error
        .set(Some(GrowthError::Infrastructure("sandbox".into())));
    assert_eq!(
        drive(&mut m, &mut b, &mut queue, &spy, 1, 0),
        Err(Error::Infra("sandbox".into()))
    );
    for _ in 0..2 {
        spy.fail.set(true);
        assert!(matches!(
            drive(&mut m, &mut b, &mut queue, &spy, 1, 0),
            Err(Error::Infra(_))
        ));
    }
    drive(&mut m, &mut b, &mut queue, &spy, 1, 0).unwrap();
    let attempts = Snapshot::new(&m, &b)
        .progress
        .into_iter()
        .flat_map(|(_, _, d)| d)
        .map(|d| d.attempt)
        .collect::<BTreeSet<_>>();
    assert_eq!(attempts, BTreeSet::from([1, 2, 3]));
}

/// AC-M1-17. Invalid grow input leaves no claim or infrastructure decision.
#[test]
fn invalid_growth() {
    let (mut m, mut b) = fixture();
    let mut queue = Queue::default();
    let spy = Spy::default();
    spy.growth_error
        .set(Some(GrowthError::InvalidInput("invalid input".into())));
    assert_eq!(
        drive(&mut m, &mut b, &mut queue, &spy, 1, 0),
        Err(Error::Invalid("invalid input".into()))
    );
    drive(&mut m, &mut b, &mut queue, &spy, 1, 0).unwrap();
    calm(0).compare(&Snapshot::new(&m, &b));
}

/// AC-M1-17. A different answer at the same key stops the loser before it can score.
#[test]
fn conflicting_race() {
    let path = std::env::temp_dir().join(format!("disagree-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let dir = Dir(path);
    let (mut m, mut b) = dir.open();
    import(&mut m, &mut b, 1);
    let barrier = Arc::new(Barrier::new(2));
    let results = std::thread::scope(|scope| {
        [false, true]
            .map(|disagree| {
                let (mut m, mut b) = dir.open();
                let race = Some(barrier.clone());
                scope.spawn(move || {
                    let spy = Spy {
                        race,
                        disagree,
                        ..Spy::default()
                    };
                    let mut queue = Queue::default();
                    let mut driver = Engine {
                        meta: &mut m,
                        blobs: &mut b,
                        queue: &mut queue,
                        grower: &spy,
                        simulator: &spy,
                        now: 0,
                    };
                    let p = plan(1);
                    let r = driver.prepare(&p, b"6", "1").unwrap();
                    driver.step(&r, 0)
                })
            })
            .map(|t| t.join().unwrap())
    });
    assert!(results.contains(&Err(Error::Store(store::Error::Conflict))));
    assert!(results.contains(&Ok(Stage::Started)));
    assert!(Snapshot::new(&m, &b).progress[0].2.is_empty());
}

/// AC-M1-17. Reject stale baseline bytes before publishing a row or starting a session.
#[test]
fn edited_baseline() {
    let (mut m, mut b) = fixture();
    let mut q = Queue::default();
    let spy = Spy::default();
    let mut driver = Engine {
        meta: &mut m,
        blobs: &mut b,
        queue: &mut q,
        grower: &spy,
        simulator: &spy,
        now: 0,
    };
    assert!(matches!(
        driver.prepare(&plan(1), b"7", "1"),
        Err(Error::Invalid(_))
    ));
    assert_eq!(m.keys().unwrap().len(), 1);
}

/// AC-M1-17. Preserve raw integers for growth and use encoded integers across the simulator boundary.
#[test]
fn large_baseline() {
    let (mut m, mut b) = fixture();
    let mut q = Queue::default();
    let spy = Spy {
        large: true,
        ..Spy::default()
    };
    let mut driver = Engine {
        meta: &mut m,
        blobs: &mut b,
        queue: &mut q,
        grower: &spy,
        simulator: &spy,
        now: 0,
    };
    let mut data = sporo_core::wire::decode(plan(1).bytes()).unwrap();
    data["baseline_hash"] = json!(Sha256::digest(b"9007199254740993").to_string());
    let p = Plan::read(&canonical(&data).unwrap()).unwrap();

    let r = driver.prepare(&p, b"9007199254740993", "1").unwrap();
    driver.run(&r).unwrap();
    for sweep in [false, true] {
        if sweep {
            m.collect(&mut b, 0, 1).unwrap();
            m.collect(&mut b, 1, 1).unwrap();
        }
        let mut bodies = 0;
        for key in b.list().unwrap() {
            let bytes = b.get(key).unwrap();
            if let Some(fields) = bytes.strip_prefix(b"sporo/body/v1\0") {
                assert_eq!(fields.len(), 96);
                let doc = Sha256(fields[32..64].try_into().unwrap());
                assert_eq!(b.get(doc).unwrap(), br#""9007199254740993""#);
                bodies += 1;
            }
        }
        assert!(bodies > 0);
    }
}

/// AC-M1-17. An interrupted queue write must not strand a claimed job.
#[test]
fn retry_claim() {
    for (cut, after) in [(2, true), (3, false)] {
        let (mut m, mut b) = fixture();
        let hooks = Hooks {
            cut,
            after,
            ..Hooks::default()
        };
        let mut q = Watch(Queue::default(), &hooks);
        let spy = Spy::default();
        assert!(drive(&mut m, &mut b, &mut q, &spy, 1, 0).is_err());
        drive(&mut m, &mut b, &mut q, &spy, 1, 0).unwrap();
        calm(0).compare(&Snapshot::new(&m, &b));
    }
}

/// AC-M1-05. Shared plans and genomes carry only fields determined by their keys.
#[test]
fn shared_facts() {
    let (mut m, mut b) = fixture();
    let mut q = Queue::default();
    let spy = Spy::default();
    let mut driver = Engine {
        meta: &mut m,
        blobs: &mut b,
        queue: &mut q,
        grower: &spy,
        simulator: &spy,
        now: 0,
    };
    let p = plan(1);
    let mut data = sporo_core::wire::decode(p.bytes()).unwrap();
    data["seed"]["genes"][0]["max"] = json!(13);
    let other = Plan::read(&canonical(&data).unwrap()).unwrap();
    let mut ids = BTreeSet::new();
    for (p, v) in [(&p, "1"), (&p, "2"), (&other, "2")] {
        let r = driver.prepare(p, b"6", v).unwrap();
        assert!(ids.insert(r.id()));
        driver.step(&r, 0).unwrap();
        driver.step(&r, 0).unwrap();
    }
    let rows = Snapshot::new(&m, &b).rows;
    assert_eq!(rows.iter().filter(|r| r.kind == Kind::Plan).count(), 2);
    for row in rows {
        let data = json!(row.fact);
        assert!(data["Plan"].get("sporo_version").is_none());
        assert!(data["Genome"].get("body_plan_hash").is_none());
    }
}

/// AC-M1-17. A losing claimant cannot release the rival's lease.
#[test]
fn rival_claim() {
    #[derive(Default)]
    struct Rival {
        queue: Queue,
        owner: Option<(Sha256, JobKey, u64)>,
    }
    impl JobQueue for Rival {
        fn enqueue(&mut self, season: Sha256, key: JobKey) -> store::Result<Job> {
            let queued = self.queue.enqueue(season, key)?;
            let claimed = self
                .queue
                .apply(season, key, queued.attempt, 0, Action::Claim(10))?;
            self.owner = Some((season, key, claimed.job.attempt));
            Ok(queued)
        }
        fn apply(
            &mut self,
            season: Sha256,
            key: JobKey,
            attempt: u64,
            now: i64,
            action: Action,
        ) -> store::Result<Transition> {
            self.queue.apply(season, key, attempt, now, action)
        }
    }
    let (mut m, mut b) = fixture();
    let mut q = Rival::default();
    assert_eq!(
        drive(&mut m, &mut b, &mut q, &Spy::default(), 1, 0),
        Err(Error::Store(store::Error::InvalidTransition))
    );
    let (season, key, attempt) = q.owner.unwrap();
    q.queue
        .apply(
            season,
            key,
            attempt,
            1,
            Action::Finish(Sha256::digest(b"result")),
        )
        .unwrap();
}

/// AC-M1-17. A completed run stays a read-only no-op after intermediate seasons are swept.
#[test]
fn finished_after_sweep() {
    let (mut m, mut b) = fixture();
    let spy = Spy {
        reject_child: true,
        ..Spy::default()
    };
    let id = drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap();
    m.collect(&mut b, 0, 1).unwrap();
    m.collect(&mut b, 1, 1).unwrap();
    assert_eq!(m.stage(season_id(id, 1)), Err(store::Error::Missing));
    assert_eq!(m.stage(season_id(id, 2)), Ok(Stage::Closed));
    let hooks = Hooks::default();
    let mut driver = Engine {
        meta: &mut Watch(m, &hooks),
        blobs: &mut Watch(b, &hooks),
        queue: &mut Watch(Queue::default(), &hooks),
        grower: &spy,
        simulator: &spy,
        now: 2,
    };
    let p = plan(1);
    let r = driver.prepare(&p, b"6", "1").unwrap();
    assert_eq!(r.id(), id);
    driver.run(&r).unwrap();
    assert_eq!(driver.step(&r, 1), Ok(Stage::Closed));
    assert_eq!(hooks.count.load(Ordering::SeqCst), 0);
}
