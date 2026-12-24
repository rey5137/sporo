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
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
    sync::{Mutex, atomic::AtomicBool},
};

#[path = "season/inspect.rs"]
mod inspect;
#[path = "season/replay.rs"]
mod replay;

fn plan(weight: u32) -> Plan {
    sized_plan(weight, 3, 1)
}
fn sized_plan(weight: u32, population: u32, cases: usize) -> Plan {
    let data = json!({
    "format":1,"manifest_hash":"0".repeat(64),"baseline_hash":Sha256::digest(b"6").to_string(),
    "habitat":{"name":"example","input":"units","simulate":"example","cases_per_season":cases},
    "seed":{"name":"example","genes":[{"name":"x","each":"item","min":0,"max":12}]},
    "thrive":{"must":[{"check":"safe"},{"measure":"limit","kind":"records","scope":"all","at_least":1}],
    "less":[],"more":[{"measure":"mean","weight":weight,"kind":"records","scope":"niche","tag":"group"}],"population":population},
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
    growth_error: Mutex<Option<GrowthError>>,
    large: bool,
    template: u8,
    sim: u8,
    measure: u8,
    fail: AtomicBool,
    diverge: AtomicBool,
    change_once: AtomicBool,
    panic: AtomicBool,
    fail_child_b: AtomicBool,
    fail_pair: bool,
    reject: bool,
    reject_child: bool,
    /// Refuse only the children above this value.
    reject_over: Option<i64>,
    bad_growth: bool,
    /// Grow three genes instead of one, and trace them by their rule ids.
    wide: bool,
    grows: Mutex<Vec<GenomeHash>>,
    checked: Mutex<Vec<i64>>,
    batches: Mutex<Vec<(i64, Vec<u64>)>>,
    selections: Mutex<Vec<Vec<usize>>>,
}
impl Template for Spy {
    fn restore(&self, document: &Value) -> std::result::Result<Value, String> {
        Ok(document.clone())
    }
    fn settings(&self) -> SandboxSettings {
        SandboxSettings::new(500, 1)
    }
    fn template(&self) -> TemplateHash {
        TemplateHash(Sha256([1 + self.template; 32]))
    }
    fn seed(&self, _: &Plan, _: &Value) -> std::result::Result<Seed, String> {
        let paths: &[&str] = if self.wide {
            &["items.1.x", "items.1.y", "items.10.x"]
        } else {
            &["items.1.x"]
        };
        Ok(Seed {
            genome: Genome::new(paths.iter().map(|&p| (p, GeneValue::Int(6)))).unwrap(),
            bounds: paths.iter().map(|&p| (p.into(), 0..=12)).collect(),
        })
    }
}
impl Grower for Spy {
    fn grow(&self, _: &Plan, raw: &Value, g: &Genome) -> std::result::Result<Growth, GrowthError> {
        if self.large {
            assert_eq!(raw, &json!(9007199254740993_i64));
        }
        if let Some(err) = self.growth_error.lock().unwrap().take() {
            return Err(err);
        }
        self.grows.lock().unwrap().push(g.hash());
        let GeneValue::Int(n) = g.genes()["items.1.x"] else {
            unreachable!()
        };
        Ok(Growth {
            output: if self.bad_growth && n != 6 {
                Err("bounds".into())
            } else {
                Ok(canonical(&json!(n)).map_err(GrowthError::InvalidInput)?)
            },
            trace: if self.wide {
                g.genes().keys().map(|p| rule_id(p).unwrap()).collect()
            } else {
                vec![Sha256([9; 32])]
            },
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
        self.spy.checked.lock().unwrap().push(self.n);
        let over = self.spy.reject_over.is_some_and(|max| self.n > max);
        let reject = self.spy.reject || over || self.spy.reject_child && self.n != 6;
        Ok(reject.then(|| "denied".into()))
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
            .lock()
            .unwrap()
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
        assert!(
            !self.spy.panic.swap(false, Ordering::SeqCst),
            "worker panic"
        );
        if self.spy.diverge.load(Ordering::SeqCst)
            || self.spy.change_once.swap(false, Ordering::SeqCst)
        {
            return Ok(vec![json!("changed"); cases.len()]);
        }
        if self.spy.fail_pair && matches!(self.n, 4 | 8) {
            return Err(format!("child x={}", self.n));
        }
        if self.spy.fail.swap(false, Ordering::SeqCst)
            || (self.n != 6
                && cases[0].input == 6
                && self.spy.fail_child_b.swap(false, Ordering::SeqCst))
        {
            return Err(format!("exhausted {}", cases[0].case));
        }
        if let Some(barrier) = &self.spy.race {
            barrier.wait();
            return Ok(vec![json!(self.spy.disagree)]);
        }
        self.spy.batches.lock().unwrap().push((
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
    drive_plan(m, b, q, spy, &plan(w), order)
}
fn drive_plan(
    m: &mut dyn Store,
    b: &mut dyn BlobStore,
    q: &mut dyn JobQueue,
    spy: &Spy,
    p: &Plan,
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
    let run = engine.prepare(p, b"6", "1")?;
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
/// AC-M1-05, AC-M1-17. A new input set can reuse a previous smoke batch.
#[test]
fn changed_input_set_reuses_cases() {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    let spy = Spy::default();
    import(&mut m, &mut b, 5);
    drive_plan(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &spy,
        &sized_plan(1, 3, 5),
        0,
    )
    .unwrap();
    let first = std::mem::take(&mut *spy.batches.lock().unwrap());
    import(&mut m, &mut b, 7);
    drive_plan(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &spy,
        &sized_plan(1, 3, 7),
        0,
    )
    .unwrap();
    let later = spy.batches.lock().unwrap();
    let reused: Vec<_> = later
        .iter()
        .filter(|(out, _)| first.iter().any(|(old, _)| old == out))
        .collect();
    assert!(!reused.is_empty());
    for (_, cases) in reused {
        assert_eq!(cases, &[6, 7]);
    }
}

/// AC-M1-12, AC-M1-13. A score key ignores run keys and batch boundaries. A restored score must
/// reach the runs and batches of its latest save, never the collected ones of its first.
#[test]
fn restored_score_sources() {
    for new_template in [true, false] {
        let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
        let mut spy = Spy::default();
        let search = |m: &mut Sqlite, b: &mut Memory, spy: &Spy, version: &str, cases| {
            let mut engine = Engine {
                meta: m,
                blobs: b,
                queue: &mut Queue::default(),
                grower: spy,
                simulator: spy,
                now: 0,
            };
            let p = sized_plan(1, 3, cases);
            let r = engine.prepare(&p, b"6", version).unwrap();
            engine.run(&r).unwrap();
        };
        let version = if new_template {
            import(&mut m, &mut b, 7);
            search(&mut m, &mut b, &spy, "1", 7);
            spy.template = 1;
            "1"
        } else {
            for n in [6, 7] {
                import(&mut m, &mut b, n);
                search(&mut m, &mut b, &spy, "1", n);
            }
            "2"
        };
        let scores = |m: &Sqlite| {
            let keys = m.keys().unwrap().into_iter();
            keys.filter(|k| k.0 == Kind::Score).collect::<Vec<_>>()
        };
        let before = scores(&m);
        // D-82. A current elite keeps its score, so retire them all first.
        for key in m.keys().unwrap() {
            if m.read(key, 1).unwrap().status == Status::Current {
                m.status(&b, key, Status::Current, Status::Retired, 1)
                    .unwrap();
            }
        }
        m.collect(&mut b, 1, 0).unwrap();
        assert_eq!(scores(&m), []);
        search(&mut m, &mut b, &spy, version, 7);

        let restored = scores(&m);
        assert!(restored.iter().any(|k| before.contains(k)));
        let cases = m.train_hashes(1).unwrap();
        let cases = cases
            .iter()
            .map(|h| m.read(Key(Kind::Input, h.0), 1).unwrap().blob)
            .collect::<Vec<_>>();
        let context = Sha256::digest(b"root");
        sporo_conformance::candidate(&mut m, &mut b, context, b"root");
        let mut kept = vec![];
        for key in restored {
            let links = m.read(key, 1).unwrap().links;
            for link in &links {
                assert!(m.read(*link, 1).is_ok(), "{link:?}");
            }
            let elite = Fact::Elite {
                elite_id: key.1,
                niche: "n".into(),
                season: context,
                rank: 0,
                cand_id: context,
            };
            let root = m.save(&mut b, &elite, b"elite", &[key], None, 1).unwrap();
            m.status(&b, root, Status::Saved, Status::Current, 1)
                .unwrap();
            kept.push((key, links));
        }
        m.collect(&mut b, 2, 0).unwrap();
        for (key, links) in kept {
            let row = m.read(key, 2).unwrap();
            assert_eq!(row.links, links);
            let Fact::Score { run_set_hash, .. } = row.fact else {
                unreachable!()
            };
            let set = sporo_core::wire::decode(&b.get(run_set_hash).unwrap()).unwrap();
            let output = store::reference(set["candidate"].as_str().unwrap()).unwrap();
            let sim = SimId(store::reference(set["sim"].as_str().unwrap()).unwrap());
            let settings =
                SettingsHash(store::reference(set["settings"].as_str().unwrap()).unwrap());
            for found in m.results(&b, output, sim, settings, &cases).unwrap() {
                assert!(links.contains(&found.unwrap().batch));
            }
        }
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
        [Kind::Run, Kind::Result, Kind::Score].map(|k| {
            keys.iter()
                .filter(|key| key.0 == k)
                .map(|key| match m.read(*key, 0).unwrap().fact {
                    Fact::Result { cases, .. } => cases.len(),
                    _ => 1,
                })
                .sum::<usize>()
        })
    };
    let id = drive_plan(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &spy,
        &sized_plan(1, 3, 7),
        0,
    )
    .unwrap();
    let [runs, results, scores] = counts(&m);
    assert!(runs > 1);
    assert_eq!(results, runs * 7);
    // AC-M1-17. The input set and two outputs determine both ordered lists of result keys.
    let inputs = m
        .train_hashes(0)
        .unwrap()
        .iter()
        .map(|h| h.0.to_string())
        .collect::<Vec<_>>();
    let input_set = Sha256::digest(&canonical(&json!(inputs)).unwrap());
    let outputs = spy
        .checked
        .lock()
        .unwrap()
        .iter()
        .map(|n| Sha256::digest(&canonical(&json!(n)).unwrap()).to_string())
        .collect::<BTreeSet<_>>();
    let mut scored = BTreeSet::new();
    for key in m.keys().unwrap().into_iter().filter(|k| k.0 == Kind::Score) {
        let row = m.read(key, 0).unwrap();
        let Fact::Score { run_set_hash, .. } = row.fact else {
            unreachable!()
        };
        let bytes = b.get(run_set_hash).unwrap();
        let set = sporo_core::wire::decode(&bytes).unwrap();
        let output = set["candidate"].as_str().unwrap();
        scored.insert(output.to_owned());
        assert_eq!(
            bytes,
            canonical(&json!({
                "baseline":Sha256::digest(b"6").to_string(), "candidate":output,
                "inputs":input_set.to_string(), "sim":Sha256::digest(&[spy.sim]).to_string(),
                "settings":Sha256::digest(&[99]).to_string()
            }))
            .unwrap()
        );
        assert_eq!(row.links.iter().filter(|k| k.0 == Kind::Result).count(), 2);
    }
    assert_eq!(scored, outputs);
    assert_eq!(scores, runs);
    assert_eq!(spy.grows.lock().unwrap().len(), runs);
    assert_eq!(spy.checked.lock().unwrap().len(), runs);
    assert_eq!(spy.batches.lock().unwrap().len(), runs * 2);
    for batches in spy.batches.lock().unwrap().as_chunks::<2>().0 {
        assert_eq!(batches[0].0, batches[1].0);
        assert_eq!(batches[0].1, [1, 2, 3, 4, 5]);
        assert_eq!(batches[1].1, [6, 7]);
    }
    for start in [0, 1] {
        assert!(
            spy.selections
                .lock()
                .unwrap()
                .contains(&(start..14).step_by(2).collect::<Vec<_>>())
        )
    }
    let mut snapshot = Snapshot::new(&m, &b);
    assert_eq!(
        drive_plan(
            &mut m,
            &mut b,
            &mut Queue::default(),
            &spy,
            &sized_plan(1, 3, 7),
            0
        )
        .unwrap(),
        id
    );
    snapshot.compare(&Snapshot::new(&m, &b));
    assert_eq!(spy.checked.lock().unwrap().len(), runs);
    spy.measure = 1;
    assert_ne!(
        drive_plan(
            &mut m,
            &mut b,
            &mut Queue::default(),
            &spy,
            &sized_plan(1, 3, 7),
            0
        )
        .unwrap(),
        id
    );
    assert_eq!(counts(&m), [runs, results, scores * 2]);
    drive_plan(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &spy,
        &sized_plan(2, 3, 7),
        0,
    )
    .unwrap();
    assert_eq!(counts(&m), [runs, results, scores * 3]);
    assert_eq!(spy.batches.lock().unwrap().len(), runs * 2);
    spy.sim = 2;
    drive_plan(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &spy,
        &sized_plan(2, 3, 7),
        0,
    )
    .unwrap();
    assert_eq!(counts(&m), [runs, results * 2, scores * 4]);
    assert_eq!(spy.grows.lock().unwrap().len(), runs);
    assert_eq!(spy.batches.lock().unwrap().len(), runs * 4);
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
                assert!(spy.batches.lock().unwrap().is_empty());
            } else {
                result.unwrap();
                assert_eq!(*spy.batches.lock().unwrap(), [(6, vec![1])]);
            }
        }
        let checked = spy.checked.lock().unwrap();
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
    spy.fail.store(true, Ordering::SeqCst);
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
    spy.fail_child_b.store(true, Ordering::SeqCst);
    let result = drive_plan(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &spy,
        &sized_plan(1, 3, 7),
        0,
    );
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
    drive_plan(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &spy,
        &sized_plan(1, 3, 7),
        0,
    )
    .unwrap();
    let mut recovered = Snapshot::new(&m, &b);
    let results = recovered
        .rows
        .iter()
        .map(|r| {
            if let Fact::Result { cases, .. } = &r.fact {
                cases.len()
            } else {
                0
            }
        })
        .sum::<usize>();
    assert_eq!(
        spy.batches
            .lock()
            .unwrap()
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
    drive_plan(
        &mut m,
        &mut b,
        &mut Queue::default(),
        &Spy::default(),
        &sized_plan(1, 3, 7),
        0,
    )
    .unwrap();
    Snapshot::new(&m, &b).compare(&recovered);
}

type Edit = Box<dyn Fn(store::Result<Row>) -> store::Result<Row> + Send + Sync>;
#[derive(Default)]
struct Hooks {
    /// Alter what one key reads as.
    edit: Option<(Key, Edit)>,
    kill_batch: Option<BatchCut>,
    release: Option<Sha256>,
    fail_read: Option<Key>,
    /// Return no answer but the first for this output.
    lose_answers: Option<Sha256>,
    peer: Option<PathBuf>,
    count: AtomicUsize,
    cut: usize,
    after: bool,
    barrier: Option<Barrier>,
    resume: Option<Barrier>,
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
    fn put_batch(&mut self, data: &[&[u8]]) -> store::Result<Vec<Sha256>> {
        let hashes = self.1.write(|| self.0.put_batch(data))?;
        if matches!(self.1.kill_batch, Some(BatchCut::Blobs)) {
            return Err(store::Error::Backend("killed".into()));
        }
        Ok(hashes)
    }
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
        if d.attempt == 1
            && let Some(path) = &self.1.peer
        {
            // A competing process commits between reading the attempt and appending.
            let peer = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "competing_decisions"])
                .env_clear()
                .env("PEER_STORE", path)
                .env("PEER_SEASON", d.season.to_string())
                .env("PEER_JOB", d.job.0.to_string())
                .output()
                .unwrap();
            assert!(peer.status.success(), "{peer:?}");
        }
        self.1.write(|| self.0.append(d))
    }
    fn decisions(&self, s: Sha256) -> store::Result<Vec<Decision>> {
        self.0.decisions(s)
    }
}
impl Progress for Watch<'_, Sqlite> {
    fn abandoned(&self, run: Sha256) -> store::Result<bool> {
        self.0.abandoned(run)
    }
    fn stage(&self, s: Sha256) -> store::Result<Stage> {
        let value = self.0.stage(s)?;
        self.1.stages.lock().unwrap().insert(value);
        Ok(value)
    }
    fn advance(&mut self, s: Sha256, old: Stage, next: Stage) -> store::Result<bool> {
        if let Some(barrier) = &self.1.barrier {
            barrier.wait();
        }
        if let Some(b) = &self.1.resume {
            b.wait();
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
    fn results(
        &self,
        b: &dyn BlobStore,
        output: Sha256,
        sim: SimId,
        settings: SettingsHash,
        cases: &[Sha256],
    ) -> store::Result<Vec<Option<store::StoredResult>>> {
        let mut found = self.0.results(b, output, sim, settings, cases)?;
        if self.1.lose_answers == Some(output) {
            found.iter_mut().skip(1).for_each(|answer| *answer = None);
        }
        Ok(found)
    }
    fn save_batch(
        &mut self,
        b: &mut dyn BlobStore,
        rows: &[(Fact, Vec<u8>)],
        shared: &[&[u8]],
        links: &[Key],
        now: i64,
    ) -> store::Result<()> {
        self.1
            .write(|| self.0.save_batch(b, rows, shared, links, now))?;
        if matches!(self.1.kill_batch, Some(BatchCut::Rows)) {
            return Err(store::Error::Backend("killed".into()));
        }
        Ok(())
    }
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
            if matches!(f, Fact::Season { .. })
                && let Some(run) = self.1.release
            {
                self.0.abandon(run)?;
            }
            b.get(h)?;
            for blob in store::references(f).0 {
                b.get(blob)?;
            }
            self.0.insert(b, f, h, links, expiry, now)
        })
    }
    fn propose(
        &mut self,
        b: &dyn BlobStore,
        f: &Fact,
        h: Sha256,
        links: &[Key],
        now: i64,
    ) -> store::Result<()> {
        self.1.write(|| self.0.propose(b, f, h, links, now))
    }
    fn read(&self, key: Key, now: i64) -> store::Result<Row> {
        if self.1.fail_read == Some(key) {
            return Err(store::Error::Missing);
        }
        self.1.reads.lock().unwrap().insert(key);
        let row = self.0.read(key, now);
        match &self.1.edit {
            Some((edited, edit)) if *edited == key => edit(row),
            _ => row,
        }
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
            if to == Status::Current
                && let Some(run) = self.1.release
            {
                self.0.abandon(run)?;
            }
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
                        assert_eq!(engine.step_with(&r, n, &workers(3)).unwrap(), pair[1]);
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
    let scores = |m: &Sqlite| {
        let keys = m.keys().unwrap().into_iter();
        keys.filter(|k| k.0 == Kind::Score).collect::<BTreeSet<_>>()
    };
    let all = scores(&m);
    m.collect(&mut b, 2, 1).unwrap();
    m.collect(&mut b, 3, 1).unwrap();
    // D-74 item 11. Only a current elite's score and the baseline's survive the last season.
    let elites: Vec<_> = m
        .keys()
        .unwrap()
        .into_iter()
        .map(|key| m.read(key, 3).unwrap())
        .filter(|row| row.status == Status::Current)
        .collect();
    let linked = |kind| {
        let of = |row: &Row| row.links.iter().copied().filter(|k| k.0 == kind).collect();
        elites.iter().map(of).collect::<Vec<BTreeSet<_>>>()
    };
    let genome = |row: &Row| match row.fact {
        Fact::Elite { cand_id, .. } => m.read(Key(Kind::Candidate, cand_id), 3).unwrap().blob,
        _ => unreachable!(),
    };
    let genomes: BTreeSet<_> = elites.iter().map(genome).collect();
    assert!(genomes.len() > 1);
    for kind in [Kind::Run, Kind::Score] {
        let links = linked(kind);
        // Each elite holds the baseline's row, and its own one for each other genome.
        let shared = links[1..].iter().fold(links[0].clone(), |a, b| &a & b);
        assert_eq!(shared.len(), 1, "{kind:?}");
        assert!(links.iter().all(|l| l.len() <= 2));
        assert_eq!(links.iter().collect::<BTreeSet<_>>().len(), genomes.len());
    }
    let linked: BTreeSet<_> = linked(Kind::Score).into_iter().flatten().collect();
    assert!(linked.len() < all.len());
    assert_eq!(scores(&m), linked);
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
        .lock()
        .unwrap()
        .replace(GrowthError::Infrastructure("sandbox".into()));
    assert_eq!(
        drive(&mut m, &mut b, &mut queue, &spy, 1, 0),
        Err(Error::Infra("sandbox".into()))
    );
    for _ in 0..2 {
        spy.fail.store(true, Ordering::SeqCst);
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
        .lock()
        .unwrap()
        .replace(GrowthError::InvalidInput("invalid input".into()));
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

/// R-LANG-04, D-98. The stated count is compared before anything is saved. An empty train set has its own reason.
#[test]
fn stated_case_count() {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    let spy = Spy::default();
    for (stored, stated) in [(0, 1), (7, 6), (7, 8)] {
        if stored > 0 {
            import(&mut m, &mut b, stored);
        }
        let before = m.keys().unwrap();
        let p = sized_plan(1, 3, stated);
        let result = drive_plan(&mut m, &mut b, &mut Queue::default(), &spy, &p, 0);
        let expected = if stored == 0 {
            Error::Invalid("no train inputs".into())
        } else {
            let stated = stated as i64;
            Error::Cases { stated, stored }
        };
        assert_eq!(result, Err(expected));
        assert_eq!(m.keys().unwrap(), before);
    }
    assert!(spy.grows.lock().unwrap().is_empty());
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

use sporo_core::pool::{Event, Pool, Serial, Wave};
use sporo_worker::Workers;
fn workers(n: usize) -> Workers {
    Workers(n.try_into().unwrap())
}

enum Delivery<'a> {
    Shuffled,
    Reverse(&'a std::cell::RefCell<Vec<usize>>),
}
impl<C: Copy + Send> Pool<C> for Delivery<'_> {
    fn width(&self) -> usize {
        8
    }
    fn scope<T: Send, B: Send, R: Send, A>(
        &self,
        context: C,
        limit: usize,
        work: impl Fn(C, T, &mut dyn FnMut(B)) -> R + Sync,
        drive: impl FnOnce(&mut dyn Wave<T, B, R>) -> A,
    ) -> A {
        workers(8).scope(context, limit, work, |wave| {
            drive(&mut Reordered(wave, self))
        })
    }
}
struct Reordered<'a, T, B, R>(&'a mut dyn Wave<T, B, R>, &'a Delivery<'a>);
impl<T, B, R> Wave<T, B, R> for Reordered<'_, T, B, R> {
    fn submit(&mut self, tasks: Vec<T>, receive: &mut dyn FnMut(usize, Event<B, R>)) {
        let mut events = (0..tasks.len()).map(|_| vec![]).collect::<Vec<_>>();
        self.0.submit(tasks, &mut |i, event| events[i].push(event));
        let mut order = (0..events.len()).collect::<Vec<_>>();
        match self.1 {
            Delivery::Shuffled => Stream::new(StreamKey(Sha256([3; 32]))).shuffle(&mut order),
            Delivery::Reverse(trace) => {
                trace.borrow_mut().clear();
                order.reverse();
            }
        }
        for i in order {
            for event in events[i].drain(..) {
                if let Delivery::Reverse(trace) = self.1
                    && matches!(event, Event::Finished(_))
                {
                    trace.borrow_mut().push(i);
                }
                receive(i, event);
            }
        }
    }
}

fn checked(
    m: &mut dyn Store,
    b: &mut dyn BlobStore,
    spy: &Spy,
    pool: &impl for<'a> Pool<(&'a Spy, &'a Spy)>,
    stop: usize,
) -> Result<Sha256> {
    checked_plan(m, b, spy, &plan(1), pool, stop)
}
fn checked_plan(
    m: &mut dyn Store,
    b: &mut dyn BlobStore,
    spy: &Spy,
    p: &Plan,
    pool: &impl for<'a> Pool<(&'a Spy, &'a Spy)>,
    stop: usize,
) -> Result<Sha256> {
    let mut id = None;
    for i in 0..=stop {
        let mut q = Queue::default();
        let mut engine = Engine {
            meta: m,
            blobs: b,
            queue: &mut q,
            grower: spy,
            simulator: spy,
            now: 0,
        };
        let r = engine.prepare(p, b"6", "1")?;
        id = Some(r.id());
        if i == stop {
            break;
        }
        let stage = engine.step_with(&r, (i / 7) as u32, pool)?;
        assert_eq!(stage, Stage::ALL[i % 7 + 1]);
    }
    Ok(id.unwrap())
}

/// AC-M1-17. Drop every claim and driver after every step, including handoff.
#[test]
fn pooled_restarts() {
    let expected = calm(0);
    let mut counts = BTreeSet::new();
    for _ in 0..2 {
        for n in [0, 1, 2, 8, 9] {
            let (mut m, mut b) = fixture();
            let spy = Spy::default();
            match n {
                0 => checked(&mut m, &mut b, &spy, &Serial, 21),
                9 => checked(&mut m, &mut b, &spy, &Delivery::Shuffled, 21),
                _ => checked(&mut m, &mut b, &spy, &workers(n), 21),
            }
            .unwrap();
            expected.compare(&Snapshot::new(&m, &b));
            counts.insert(spy.batches.lock().unwrap().len());
        }
    }
    assert_eq!(counts.len(), 1);
}

/// AC-M1-16, AC-M1-17, D-90. One and four workers agree on a search with its own step, and replay follows it.
#[test]
fn step_percent_with_workers() {
    let mut data = sporo_core::wire::decode(sized_plan(1, 8, 1).bytes()).unwrap();
    data["breed"]["mutate_step_pct"] = json!(100);
    let p = Plan::read(&canonical(&data).unwrap()).unwrap();
    let run = |n| {
        let (mut m, mut b) = fixture();
        let spy = Spy::default();
        let mut engine = Engine {
            meta: &mut m,
            blobs: &mut b,
            queue: &mut Queue::default(),
            grower: &spy,
            simulator: &spy,
            now: 0,
        };
        let r = engine.prepare(&p, b"6", "1").unwrap();
        for season in 0..3 {
            while engine.step_with(&r, season, &workers(n)).unwrap() != Stage::Closed {}
        }
        let id = r.id();
        (m, b, id)
    };
    let (m, b, id) = run(1);
    let expected = Snapshot::new(&m, &b);
    for n in [1, 4] {
        let (m, b, other) = run(n);
        assert_eq!(id, other);
        expected.compare(&Snapshot::new(&m, &b));
    }
    // A first child is a mutation of 6, and 20% of the range is a step of 2.
    let far = |row: &Row| match &row.fact {
        Fact::Candidate {
            season,
            genome_hash,
            ..
        } if *season == season_id(id, 0) => {
            let genome = m.read(Key(Kind::Genome, genome_hash.0), 0).unwrap();
            let genes = sporo_core::wire::decode(&b.get(genome.blob).unwrap()).unwrap();
            let x: i64 = genes["items.1.x"].as_str().unwrap().parse().unwrap();
            x.abs_diff(6) > 2
        }
        _ => false,
    };
    assert!(expected.rows.iter().any(far));
    for n in 0..3 {
        let season = season_id(id, n);
        let replayed =
            sporo_engine::replay::season(&m, &b, 0, &Spy::default(), "1", season).unwrap();
        let after = Fact::After {
            season,
            state: replayed.state,
        };
        assert_eq!(m.read(after.key(), 0).unwrap().fact, after);
    }
}

/// AC-M1-18. Cached results still enter the sample. Refuse a restart before the next call.
#[test]
fn diverges_in_second_season() {
    let mut outcomes = vec![];
    for width in [2, 8] {
        let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
        import(&mut m, &mut b, 7);
        let spy = Spy::default();
        let pool = workers(width);
        let id = checked_plan(&mut m, &mut b, &spy, &sized_plan(1, 3, 7), &pool, 11).unwrap();
        let season = season_id(id, 1);
        spy.diverge.store(true, Ordering::SeqCst);
        let err = checked_plan(&mut m, &mut b, &spy, &sized_plan(1, 3, 7), &pool, 0).unwrap();
        assert_eq!(err, id);
        let p = sized_plan(1, 3, 7);
        let failure = {
            let mut engine = Engine {
                meta: &mut m,
                blobs: &mut b,
                queue: &mut Queue::default(),
                grower: &spy,
                simulator: &spy,
                now: 0,
            };
            let run = engine.prepare(&p, b"6", "1").unwrap();
            engine.step_with(&run, 1, &pool).unwrap_err()
        };
        let Error::Diverged {
            run,
            season: 1,
            ref case,
        } = failure
        else {
            panic!("{failure:?}")
        };
        assert_eq!(run, id);
        assert_eq!(m.stage(season), Ok(Stage::Tested));
        let decisions = m.decisions(season).unwrap();
        assert_eq!(decisions.len(), 1);
        assert_eq!(decisions[0].kind, "simulator diverged");
        m.collect(&mut b, 99, 0).unwrap();
        let record = sporo_core::wire::decode(&b.get(decisions[0].result).unwrap()).unwrap();
        assert_eq!(record["case"], case.as_str());
        let result = store::reference(record["result_key"].as_str().unwrap()).unwrap();
        assert_eq!(
            job_key("recheck", season, result).unwrap(),
            decisions[0].job
        );
        // The recorded key is the D-21 hash of one stored output and case.
        let rows = m
            .keys()
            .unwrap()
            .into_iter()
            .map(|k| m.read(k, 99).unwrap());
        let (runs, batches): (Vec<_>, Vec<_>) = rows
            .filter(|r| matches!(r.kind, Kind::Run | Kind::Result))
            .partition(|r| r.kind == Kind::Run);
        let mut found = vec![];
        for batch in batches {
            let Fact::Result {
                cases,
                simulator_id: sim,
                settings_hash: settings,
                ..
            } = batch.fact
            else {
                unreachable!()
            };
            for (output, case) in runs.iter().flat_map(|r| cases.iter().map(|c| (r.blob, *c))) {
                if ResultKey::derive(output, case, sim, settings).0 == result {
                    found = m.results(&b, output, sim, settings, &[case]).unwrap();
                }
            }
        }
        assert_eq!(
            found[0].as_ref().unwrap().bytes,
            canonical(&record["stored"]).unwrap()
        );
        assert_eq!(record["fresh"], "changed");
        assert_ne!(record["stored"], record["fresh"]);
        spy.diverge.store(false, Ordering::SeqCst);
        let before = spy.batches.lock().unwrap().len();
        assert_eq!(
            checked_plan(&mut m, &mut b, &spy, &sized_plan(1, 3, 7), &pool, 0),
            Err(failure)
        );
        assert_eq!(spy.batches.lock().unwrap().len(), before);
        outcomes.push(decisions);
    }
    assert_eq!(outcomes[0], outcomes[1]);
}

/// AC-M1-31. The adapter returns only after exhausting its budget. Each restart has an empty queue.
#[test]
fn exhausted_across_restarts() {
    let (mut m, mut b) = fixture();
    let spy = Spy::default();
    let pool = workers(2);
    let id = checked(&mut m, &mut b, &spy, &pool, 0).unwrap();
    let season = season_id(id, 0);
    spy.panic.store(true, Ordering::SeqCst);
    assert_eq!(checked(&mut m, &mut b, &spy, &pool, 1), Err(Error::Worker));
    for i in 1..=2 {
        spy.fail.store(true, Ordering::SeqCst);
        assert!(
            matches!(checked(&mut m,&mut b,&spy,&pool,1),Err(Error::Infra(s)) if s.contains(&format!("{:064x}",1)))
        );
        assert_eq!(m.stage(season), Ok(Stage::Planned));
        assert!(
            !m.keys()
                .unwrap()
                .iter()
                .any(|k| matches!(k.0, Kind::Score | Kind::Candidate))
        );
        let logs = m.decisions(season).unwrap();
        assert_eq!(logs.len(), i);
        assert_eq!(logs.last().unwrap().attempt, i as u64);
    }
    checked(&mut m, &mut b, &spy, &pool, 21).unwrap();
    let mut actual = Snapshot::new(&m, &b);
    for (_, _, log) in &mut actual.progress {
        log.clear();
    }
    calm(0).compare(&actual);
}

/// AC-M1-17. Abandon in the gap between freezing the next season and closing its predecessor.
#[test]
fn abandon_handoff() {
    assert_eq!(Stage::Closed.next(), None);
    assert_eq!(Stage::Abandoned.next(), None);
    let (mut m, mut b) = fixture();
    let spy = Spy::default();
    assert_eq!(m.abandon(Sha256([0; 32])), Err(store::Error::Missing));
    let id = checked(&mut m, &mut b, &spy, &Serial, 6).unwrap();
    let p = plan(1);
    let run = Engine {
        meta: &mut m,
        blobs: &mut b,
        queue: &mut Queue::default(),
        grower: &spy,
        simulator: &spy,
        now: 0,
    }
    .prepare(&p, b"6", "1")
    .unwrap();
    let hooks = Hooks {
        cut: 2,
        ..Hooks::default()
    };
    let mut watched = Watch(m, &hooks);
    let mut engine = Engine {
        meta: &mut watched,
        blobs: &mut b,
        queue: &mut Queue::default(),
        grower: &spy,
        simulator: &spy,
        now: 0,
    };
    assert!(engine.step_with(&run, 0, &Serial).is_err());
    let mut m = watched.0;
    let first = season_id(id, 0);
    let next = season_id(id, 1);
    assert_eq!(m.stage(first), Ok(Stage::Observed));
    assert_eq!(m.stage(next), Ok(Stage::Planned));
    let other_plan = plan(2);
    let other = Engine {
        meta: &mut m,
        blobs: &mut b,
        queue: &mut Queue::default(),
        grower: &spy,
        simulator: &spy,
        now: 0,
    }
    .prepare(&other_plan, b"6", "1")
    .unwrap();
    m.abandon(id).unwrap();
    for h in [first, next] {
        assert_eq!(m.stage(h), Ok(Stage::Abandoned));
    }
    assert_eq!(m.advance(first, Stage::Observed, Stage::Closed), Ok(false));
    assert_eq!(
        m.advance(next, Stage::Planned, Stage::Abandoned),
        Err(store::Error::InvalidTransition)
    );
    assert_eq!(m.decisions(first).unwrap()[0].kind, "run abandoned");
    let snapshot = Snapshot::new(&m, &b);
    assert!(
        !snapshot
            .rows
            .iter()
            .any(|row| row.status == Status::Current)
    );
    m.abandon(id).unwrap();
    snapshot.compare(&Snapshot::new(&m, &b));
    m.collect(&mut b, 10, 0).unwrap();
    assert_eq!(m.stage(season_id(other.id(), 0)), Ok(Stage::Planned));
    m.abandon(other.id()).unwrap();
    m.collect(&mut b, 20, 0).unwrap();
    assert!(!m.keys().unwrap().iter().any(|key| key.0 == Kind::Season));
    assert_eq!(
        checked(&mut m, &mut b, &spy, &Serial, 0),
        Err(Error::Abandoned(id))
    );
}

/// AC-M1-17. Another connection releases the run while the driver is about to close season one.
#[test]
fn abandon_racing_driver() {
    let path = std::env::temp_dir().join(format!("release-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let dir = Dir(path);
    let (mut m, mut b) = dir.open();
    import(&mut m, &mut b, 1);
    let spy = Spy::default();
    let id = checked(&mut m, &mut b, &spy, &workers(2), 13).unwrap();
    let (mut release, _) = dir.open();
    let hooks = Hooks {
        barrier: Some(Barrier::new(2)),
        resume: Some(Barrier::new(2)),
        ..Hooks::default()
    };
    std::thread::scope(|scope| {
        scope.spawn(|| {
            hooks.barrier.as_ref().unwrap().wait();
            let result = release.abandon(id);
            hooks.resume.as_ref().unwrap().wait();
            result.unwrap();
        });
        let mut watch = Watch(m, &hooks);
        let mut engine = Engine {
            meta: &mut watch,
            blobs: &mut b,
            queue: &mut Queue::default(),
            grower: &spy,
            simulator: &spy,
            now: 0,
        };
        let p = plan(1);
        let run = engine.prepare(&p, b"6", "1").unwrap();
        assert_eq!(
            engine.step_with(&run, 1, &workers(2)),
            Err(Error::Abandoned(id))
        );
    });
    for n in [1, 2] {
        assert_eq!(release.stage(season_id(id, n)), Ok(Stage::Abandoned));
    }
    release.collect(&mut b, 20, 0).unwrap();
    assert_eq!(
        checked(&mut release, &mut b, &spy, &Serial, 0),
        Err(Error::Abandoned(id))
    );
}

/// AC-M1-18, AC-M1-31. A recheck timeout is retryable and leaves no divergence.
#[test]
fn resume_recheck() {
    let (mut m, mut b) = fixture();
    let spy = Spy::default();
    let pool = workers(2);
    let id = checked(&mut m, &mut b, &spy, &pool, 4).unwrap();
    let season = season_id(id, 0);
    let p = plan(1);
    for attempt in 1..=2 {
        spy.fail.store(true, Ordering::SeqCst);
        let mut engine = Engine {
            meta: &mut m,
            blobs: &mut b,
            queue: &mut Queue::default(),
            grower: &spy,
            simulator: &spy,
            now: 0,
        };
        let r = engine.prepare(&p, b"6", "1").unwrap();
        assert!(matches!(
            engine.step_with(&r, 0, &pool),
            Err(Error::Infra(_))
        ));
        assert_eq!(m.stage(season), Ok(Stage::Tested));
        let logs = m.decisions(season).unwrap();
        assert_eq!(logs.len(), attempt);
        assert!(logs.iter().all(|d| d.kind == "infra failed"));
    }
    let mut engine = Engine {
        meta: &mut m,
        blobs: &mut b,
        queue: &mut Queue::default(),
        grower: &spy,
        simulator: &spy,
        now: 0,
    };
    let run = engine.prepare(&p, b"6", "1").unwrap();
    assert_eq!(engine.step_with(&run, 0, &pool), Ok(Stage::Scored));
}

/// AC-M1-18. Precheck refuses a difference before season zero starts, naming its case.
#[test]
fn first_check() {
    let (mut m, mut b) = fixture();
    let spy = Spy::default();
    let pool = workers(2);
    spy.change_once.store(true, Ordering::SeqCst);
    assert_eq!(
        checked(&mut m, &mut b, &spy, &pool, 1),
        Err(Error::Precheck(format!("{:064x}", 1)))
    );
    let id = checked(&mut m, &mut b, &spy, &pool, 1).unwrap();
    assert_eq!(m.stage(season_id(id, 0)), Ok(Stage::Started));
    let count = spy.batches.lock().unwrap().len();
    assert_eq!(count, 4);
    checked(&mut m, &mut b, &spy, &pool, 0).unwrap();
    assert_eq!(spy.batches.lock().unwrap().len(), count);
}

/// AC-M1-17. A late load error still permits the earlier child to commit.
#[test]
fn load_failure_keeps_prefix() {
    fn check(width: usize, earlier_failure: bool) -> Snapshot {
        let (mut m, mut b) = fixture();
        let spy = Spy::default();
        let id = checked(&mut m, &mut b, &spy, &Serial, 3).unwrap();
        let season = season_id(id, 0);
        let hooks = Hooks {
            fail_read: Some(Key(Kind::Candidate, cand_id(season, "a", 2).unwrap())),
            ..Hooks::default()
        };
        let mut watched = Watch(m, &hooks);
        let mut engine = Engine {
            meta: &mut watched,
            blobs: &mut b,
            queue: &mut Queue::default(),
            grower: &spy,
            simulator: &spy,
            now: 0,
        };
        let p = plan(1);
        let r = engine.prepare(&p, b"6", "1").unwrap();
        spy.fail.store(earlier_failure, Ordering::SeqCst);
        let error = engine.step_with(&r, 0, &workers(width)).unwrap_err();
        if earlier_failure {
            assert!(matches!(error, Error::Infra(msg) if msg.contains("exhausted")));
        } else {
            assert_eq!(error, Error::Store(store::Error::Missing));
        }
        let state = Snapshot::new(&watched.0, &b);
        assert_eq!(
            state.rows.iter().filter(|r| r.kind == Kind::Score).count(),
            if earlier_failure { 1 } else { 2 }
        );
        state
    }
    for fail in [false, true] {
        check(1, fail).compare(&check(8, fail));
    }
}

/// AC-M1-17, AC-M1-31. Children a2 and a3 fail in the same wave, after a1 succeeds.
#[test]
fn two_failures_in_one_wave() {
    fn check(pool: &impl for<'a> Pool<(&'a Spy, &'a Spy)>) -> Snapshot {
        let (mut m, mut b) = fixture();
        let spy = Spy {
            fail_pair: true,
            ..Spy::default()
        };
        let mut q = Queue::default();
        let mut engine = Engine {
            meta: &mut m,
            blobs: &mut b,
            queue: &mut q,
            grower: &spy,
            simulator: &spy,
            now: 0,
        };
        let p = sized_plan(1, 5, 1);
        let r = engine.prepare(&p, b"6", "1").unwrap();
        for _ in 0..3 {
            engine.step_with(&r, 0, pool).unwrap();
        }
        let failure = engine.step_with(&r, 0, pool).unwrap_err();
        assert!(
            matches!(&failure,Error::Infra(s) if s.contains("child x=4")),
            "{failure:?}"
        );
        let season = season_id(r.id(), 0);
        assert_eq!(m.decisions(season).unwrap().len(), 2);
        for i in 0..5 {
            let key = sporo_engine::Work::Test(cand_id(season, "a", i).unwrap())
                .key(season)
                .unwrap();
            let job = q.enqueue(season, key).unwrap();
            match i {
                0 | 1 => assert!(matches!(job.state, store::State::Done(_))),
                2 | 3 => assert_eq!(job.state, store::State::Failed),
                _ => assert_eq!(job, Job::NEW),
            }
        }
        let state = Snapshot::new(&m, &b);
        for kind in [Kind::Score, Kind::Result] {
            assert_eq!(state.rows.iter().filter(|r| r.kind == kind).count(), 2);
        }
        state
    }
    let expected = check(&workers(2));
    expected.compare(&check(&workers(8)));
    let trace = std::cell::RefCell::default();
    expected.compare(&check(&Delivery::Reverse(&trace)));
    assert_eq!(trace.into_inner(), [3, 2, 1, 0]);
}

/// AC-M1-17. Release just before publication or insertion of the next plan.
#[test]
fn release_during_write() {
    for stop in [6, 5] {
        let (mut m, mut b) = fixture();
        let spy = Spy::default();
        let id = checked(&mut m, &mut b, &spy, &Serial, stop).unwrap();
        let hooks = Hooks {
            release: Some(id),
            ..Hooks::default()
        };
        let mut watched = Watch(m, &hooks);
        let mut engine = Engine {
            meta: &mut watched,
            blobs: &mut b,
            queue: &mut Queue::default(),
            grower: &spy,
            simulator: &spy,
            now: 0,
        };
        let p = plan(1);
        let r = engine.prepare(&p, b"6", "1").unwrap();
        assert_eq!(
            engine.step_with(&r, 0, &workers(2)),
            Err(Error::Abandoned(id))
        );
        assert_eq!(watched.0.stage(season_id(id, 0)), Ok(Stage::Abandoned));
        assert_eq!(
            watched.0.stage(season_id(id, 1)),
            Err(store::Error::Missing)
        );
    }
}

/// AC-M1-18, AC-M1-31. Another writer wins attempt one just before the driver appends.
#[test]
fn competing_decisions() {
    if let Some(path) = std::env::var_os("PEER_STORE") {
        let hash = |key| store::reference(&std::env::var(key).unwrap()).unwrap();
        let prior = Decision::new(
            hash("PEER_SEASON"),
            JobKey(hash("PEER_JOB")),
            1,
            "infra failed",
            Sha256::digest(b"peer failure"),
        )
        .unwrap();
        Sqlite::open(path).unwrap().append(&prior).unwrap();
        return;
    }
    for recheck in [false, true] {
        let path = std::env::temp_dir().join(format!("decisions-{}-{recheck}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let dir = Dir(path);
        let (mut m, mut b) = dir.open();
        import(&mut m, &mut b, 1);
        let spy = Spy::default();
        let id = checked(&mut m, &mut b, &spy, &Serial, if recheck { 4 } else { 0 }).unwrap();
        let hooks = Hooks {
            peer: Some(dir.0.join("meta")),
            ..Hooks::default()
        };
        let mut watched = Watch(m, &hooks);
        let mut engine = Engine {
            meta: &mut watched,
            blobs: &mut b,
            queue: &mut Queue::default(),
            grower: &spy,
            simulator: &spy,
            now: 0,
        };
        let p = plan(1);
        let r = engine.prepare(&p, b"6", "1").unwrap();
        spy.diverge.store(recheck, Ordering::SeqCst);
        spy.fail.store(!recheck, Ordering::SeqCst);
        let error = engine.step_with(&r, 0, &workers(2)).unwrap_err();
        let log = watched.0.decisions(season_id(id, 0)).unwrap();
        assert_eq!(log[0].kind, "infra failed");
        if recheck {
            assert!(matches!(error, Error::Diverged { .. }));
            assert_eq!(log.len(), 2);
            assert_eq!(log[1].kind, "simulator diverged");
            assert_eq!(log[1].attempt, 2);
            assert_eq!(
                checked(&mut watched.0, &mut b, &spy, &Serial, 0),
                Err(error)
            );
        } else {
            assert!(
                matches!(&error,Error::Infra(msg) if msg.contains("exhausted")),
                "{error:?}"
            );
        }
    }
}

/// AC-M1-12, AC-M1-17. Count durable boundaries, independent of the batch size.
#[test]
fn result_batch_boundaries() {
    let path = std::env::temp_dir().join(format!("batch-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let dir = Dir(path);
    let (mut m, mut b) = dir.open();
    let output = b.put(b"output").unwrap();
    let run = Fact::Run {
        run_key: RunKey(output),
        trace_hash: output,
        fuel: 1,
        result_kind: "ok".into(),
    };
    m.insert(&b, &run, output, &[], None, 0).unwrap();
    let commits = Arc::new(AtomicUsize::default());
    m.test_commits(commits.clone());
    let shared: [&[u8]; 2] = [b"simulator", b"settings"];
    let sim = SimId(Sha256::digest(shared[0]));
    let settings = SettingsHash(Sha256::digest(shared[1]));
    for n in [0, 1, 5, 137] {
        let cases: Vec<_> = (0..n)
            .map(|i| {
                (
                    b.put(format!("case-{n}-{i}").as_bytes()).unwrap(),
                    format!("result-{n}-{i}").into_bytes(),
                )
            })
            .collect();
        let rows = if n == 0 {
            vec![]
        } else {
            vec![store::result_batch(output, sim, settings, &cases)]
        };
        let hashes: Vec<_> = cases.iter().map(|(h, _)| *h).collect();
        for fail in [true, false] {
            sporo_store_fs::test_syncs(fail);
            commits.store(0, Ordering::SeqCst);
            let saved = m.save_batch(&mut b, &rows, &shared, &[run.key()], 0);
            let syncs = sporo_store_fs::test_syncs(false);
            let ok = !fail || n == 0;
            assert_eq!(saved.is_ok(), ok);
            assert_eq!(commits.load(Ordering::SeqCst), usize::from(ok && n > 0));
            assert_eq!(syncs, usize::from(ok && n > 0));
            let found = m.results(&b, output, sim, settings, &hashes).unwrap();
            for (found, (_, bytes)) in found.iter().zip(&cases) {
                assert_eq!(found.as_ref().map(|v| &v.bytes), ok.then_some(bytes));
            }
            for (fact, _) in &rows {
                assert_eq!(m.read(fact.key(), 0).is_ok(), ok);
            }
        }
    }
}

enum BatchCut {
    Blobs,
    Rows,
}

/// AC-M1-17. Reopen both stores on either side of the first result transaction.
#[test]
fn restart_at_batch_commit() {
    let p = sized_plan(1, 3, 7);
    let run = |cut| {
        let path = std::env::temp_dir().join(format!("batch-cut-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let dir = Dir(path);
        let (mut m, mut b) = dir.open();
        import(&mut m, &mut b, 7);
        let hooks = Hooks {
            kill_batch: cut,
            ..Hooks::default()
        };
        let result = checked_plan(
            &mut Watch(m, &hooks),
            &mut Watch(b, &hooks),
            &Spy::default(),
            &p,
            &workers(2),
            1,
        );
        let (mut m, mut b) = dir.open();
        if let Some(boundary) = hooks.kill_batch {
            assert_eq!(
                result,
                Err(Error::Store(store::Error::Backend("killed".into())))
            );
            let saved = m
                .keys()
                .unwrap()
                .iter()
                .filter(|k| k.0 == Kind::Result)
                .count();
            match boundary {
                BatchCut::Blobs => assert_eq!(saved, 0),
                BatchCut::Rows => assert!(saved > 0),
            }
            checked_plan(&mut m, &mut b, &Spy::default(), &p, &workers(2), 1).unwrap();
        } else {
            result.unwrap();
        }
        Snapshot::new(&m, &b)
    };
    let expected = run(None);
    for cut in [BatchCut::Blobs, BatchCut::Rows] {
        expected.compare(&run(Some(cut)));
    }
}

/// AC-M1-18. A cached sixth case splits the last batch without changing the sample.
#[test]
fn recheck_across_batches() {
    let sample = |split| {
        let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
        let spy = Spy::default();
        if split {
            import(&mut m, &mut b, 6);
            checked_plan(&mut m, &mut b, &spy, &sized_plan(1, 3, 6), &Serial, 4).unwrap();
            spy.batches.lock().unwrap().clear();
        }
        import(&mut m, &mut b, 7);
        checked_plan(&mut m, &mut b, &spy, &sized_plan(1, 3, 7), &Serial, 4).unwrap();
        let played = std::mem::take(&mut *spy.batches.lock().unwrap());
        let expected = if split { vec![7] } else { vec![6, 7] };
        assert!(played.iter().any(|(_, cases)| *cases == expected));
        let mut engine = Engine {
            meta: &mut m,
            blobs: &mut b,
            queue: &mut Queue::default(),
            grower: &spy,
            simulator: &spy,
            now: 0,
        };
        let p = sized_plan(1, 3, 7);
        let run = engine.prepare(&p, b"6", "1").unwrap();
        assert_eq!(engine.step_with(&run, 0, &Serial), Ok(Stage::Scored));
        let draw = spy.batches.into_inner().unwrap();
        assert!(!draw.is_empty());
        draw
    };
    assert_eq!(sample(false), sample(true));
}
