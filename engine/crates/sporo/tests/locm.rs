//! AC-M1-34. The CLI composes the template, simulator and judge.
use sporo_core::genome::{GeneValue, Genome};
use sporo_core::{
    hash::{GenomeHash, JobKey, Sha256, TemplateHash},
    input::Unit,
    measure::{MeasureSet, Value},
    plan::Plan,
    season::{Grower, Growth, GrowthError, Identity, Seed, Session, Simulator, Stage, Template},
    store::{self, Action, Job, JobQueue, Split, Transition},
    wire::{canonical, json},
};
use sporo_grow::Grow;
use sporo_habitat::{Case, Habitat, ProcessSimulator, decode};
use sporo_judge::Baseline;
use sporo_sandbox::{Sandbox, SandboxSettings};
use sporo_store_sqlite::{
    Sqlite,
    inputs::{InputBatch, InputRow},
};
use std::{
    path::Path,
    sync::Mutex,
    thread::{self, ThreadId},
};

fn on_worker<T: Send>(f: impl Fn() -> T + Sync) -> T {
    use sporo_core::pool::{Event, Pool};
    let caller = std::thread::current().id();
    let mut value = None;
    sporo_worker::Workers(std::num::NonZeroUsize::MIN).run(
        (),
        vec![()],
        |(), (), _: &mut dyn FnMut(())| {
            assert_ne!(caller, std::thread::current().id());
            f()
        },
        |_, event| {
            if let Event::Finished(result) = event {
                value = result;
            }
        },
    );
    value.unwrap()
}

/// AC-M1-34. Compare real game results and scores from both worker invocations.
#[test]
fn ac_m1_34_locm_baseline_and_child() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();
    let mut sandbox = Sandbox::new(SandboxSettings::new(10_000_000, 64)).unwrap();
    let grow = Grow::load(&root.join("templates/number-tuning"), &mut sandbox).unwrap();
    let text = include_str!("../../../../examples/baseline_cards.toml");
    let baseline = toml::from_str(text).unwrap();
    let manifest = sporo_plan::manifest(
        include_bytes!("../../../../habitats/bot_matches.sim.toml"),
        "bot_matches",
    )
    .unwrap();
    let setup = include_str!("../../../../examples/cardgame.toml")
        .replace("population = 20", "population = 3")
        .replace("matches_per_season = 3480", "matches_per_season = 3");
    let plan = sporo_plan::setup(setup.as_bytes())
        .unwrap()
        .compile(
            include_str!("../../../../templates/number-tuning/template.toml"),
            &manifest,
            text.as_bytes(),
        )
        .unwrap();
    let parent = grow.manifest().baseline_genome(&plan, &baseline).unwrap();
    let mut genes = parent.genes().clone();
    genes.insert("creatures.9.attack".into(), GeneValue::Int(12));
    let child = Genome::new(genes).unwrap();
    let habitat = Habitat::read(&root.join("habitats"), manifest.data()).unwrap();
    // Give each fixture match its own two units, one match for every declared niche.
    let cases: Vec<_> = include_str!("../../sporo-grow/tests/train.jsonl")
        .lines()
        .zip(plan.niches().1)
        .map(|(line, style)| {
            let mut row = decode(line.as_bytes()).unwrap();
            let mut c = Case::parse_row(&mut row).unwrap().0;
            for (i, u) in c.units.iter_mut().enumerate() {
                u.id = format!("{style}-{i}");
                u.tags.insert("play_style".into(), style.clone());
                c.input["ids"][i] = u.id.clone().into();
            }
            c
        })
        .collect();
    assert_eq!(cases.len(), 3);
    trace_steps(&grow, &habitat, &plan, text, &cases, &parent);
    let start = |genome: &Genome| {
        let body = grow.grow(&plan, &baseline, genome).unwrap();
        let tuned = decode(&body.tuned).unwrap();
        ProcessSimulator::start(&habitat, &tuned, &cases[0].case).unwrap()
    };
    let results = std::sync::Mutex::new(Vec::new());
    let simulate = |sim: &mut ProcessSimulator<'_>| {
        let games = sim.simulate(&cases)?;
        results.lock().unwrap().push(games.clone());
        let table = sim.summarize(&cases, &games)?;
        let units = table.units();
        sim.table(table)?;
        Ok(units)
    };
    let b = on_worker(|| {
        let mut sim = start(&parent);
        let b = Baseline::new(&plan, &baseline, &parent, &mut sim, simulate).unwrap();
        sim.finish().unwrap();
        b
    });
    let run = |g: &Genome| {
        on_worker(|| {
            let mut sim = start(g);
            let card = b.judge(g, &mut sim, simulate).unwrap();
            sim.finish().unwrap();
            card
        })
    };
    assert_eq!(&run(&parent), b.survivor());
    {
        let trace = results.lock().unwrap();
        assert_eq!(trace[0], trace[1]);
    }
    for score in std::iter::once(b.survivor().overall()).chain(b.survivor().niches().values()) {
        assert_eq!(score.normalized, [1.; 3]);
        assert_eq!(score.value, 0.);
    }
    let first = run(&child);
    assert_eq!(first.changed(), 1);
    assert_ne!(first.overall(), b.survivor().overall());
    for _ in 0..2 {
        assert_eq!(&run(&parent), b.survivor());
        assert_eq!(run(&child), first);
    }
    assert_eq!(sandbox.component_compiles(), 1);
}

struct Trace<'a> {
    grow: &'a Grow,
    habitat: &'a Habitat,
    driver: ThreadId,
    visits: Mutex<Vec<Visit>>,
}

struct Visit {
    genome: GenomeHash,
    tuned: Value,
    template: TemplateHash,
    settings: SandboxSettings,
    sessions: Vec<(Identity, Vec<String>)>,
}

impl Template for Trace<'_> {
    fn template(&self) -> TemplateHash {
        self.grow.template()
    }
    fn settings(&self) -> SandboxSettings {
        self.grow.settings()
    }
    fn seed(&self, plan: &Plan, baseline: &Value) -> Result<Seed, String> {
        self.grow.seed(plan, baseline)
    }
    fn restore(&self, document: &Value) -> Result<Value, String> {
        self.grow.restore(document)
    }
}
impl Grower for Trace<'_> {
    fn grow(&self, plan: &Plan, baseline: &Value, genome: &Genome) -> Result<Growth, GrowthError> {
        assert_ne!(self.driver, thread::current().id());
        let growth = Grower::grow(self.grow, plan, baseline, genome)?;
        if let Ok(output) = &growth.output {
            assert!((1..=self.settings().fuel).contains(&growth.fuel));
            self.visits.lock().unwrap().push(Visit {
                genome: genome.hash(),
                tuned: decode(output).unwrap(),
                template: self.template(),
                settings: self.settings(),
                sessions: vec![],
            });
        }
        Ok(growth)
    }
}

struct Observed<'a> {
    inner: ProcessSimulator<'a>,
    visits: &'a Mutex<Vec<Visit>>,
    index: usize,
    id: Identity,
    calls: Vec<String>,
}

impl Simulator for Trace<'_> {
    type Error = sporo_habitat::Error;
    type Session<'a>
        = Observed<'a>
    where
        Self: 'a;
    fn identity(&self, baseline: &Value, case: &str) -> Result<Identity, Self::Error> {
        self.habitat.identity(baseline, case)
    }
    fn start(
        &self,
        tuned: &Value,
        case: &str,
        expected: &Identity,
    ) -> Result<Observed<'_>, Self::Error> {
        assert_ne!(self.driver, thread::current().id());
        let index = self
            .visits
            .lock()
            .unwrap()
            .iter()
            .position(|v| v.tuned == *tuned)
            .expect("grow before start");
        Ok(Observed {
            inner: self.habitat.start(tuned, case, expected)?,
            visits: &self.visits,
            index,
            id: expected.clone(),
            calls: vec!["start".into()],
        })
    }
}

impl MeasureSet for Observed<'_> {
    type Error = sporo_habitat::Error;
    fn check(
        &mut self,
        name: &str,
        params: &Value,
        baseline: &Value,
    ) -> Result<Option<String>, Self::Error> {
        self.calls.push(format!("check {name}"));
        MeasureSet::check(&mut self.inner, name, params, baseline)
    }
    fn measure(&mut self, name: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>, Self::Error> {
        self.calls.push(format!("measure {name}"));
        MeasureSet::measure(&mut self.inner, name, selections)
    }
    fn measure_output(&mut self, name: &str, baseline: &Value) -> Result<f64, Self::Error> {
        self.calls.push(format!("output {name}"));
        MeasureSet::measure_output(&mut self.inner, name, baseline)
    }
}
impl Session for Observed<'_> {
    fn simulate(&mut self, cases: &[Case]) -> Result<Vec<Value>, Self::Error> {
        self.calls.push("simulate".into());
        self.inner.simulate(cases)
    }
    fn summarize(&mut self, cases: &[Case], results: &[Value]) -> Result<Vec<Unit>, Self::Error> {
        self.calls.push("summary".into());
        Session::summarize(&mut self.inner, cases, results)
    }
    fn finish(mut self) -> Result<(), Self::Error> {
        self.inner.finish()?;
        self.calls.push("finish".into());
        self.visits.lock().unwrap()[self.index]
            .sessions
            .push((self.id, self.calls));
        Ok(())
    }
}

#[derive(Default)]
struct TimedQueue {
    queue: sporo_queue_mem::Queue,
    claims: Vec<i64>,
}

impl JobQueue for TimedQueue {
    fn enqueue(&mut self, season: Sha256, key: JobKey) -> store::Result<Job> {
        self.queue.enqueue(season, key)
    }
    fn apply(
        &mut self,
        season: Sha256,
        key: JobKey,
        attempt: u64,
        now: i64,
        action: Action,
    ) -> store::Result<Transition> {
        if matches!(action, Action::Claim(_)) {
            self.claims.push(now);
        }
        self.queue.apply(season, key, attempt, now, action)
    }
}

/// AC-M1-34. Observe the engine's worker calls, excluding the simulate-only precheck.
fn trace_steps(
    grow: &Grow,
    habitat: &Habitat,
    plan: &Plan,
    text: &str,
    cases: &[Case],
    parent: &Genome,
) {
    let trace = Trace {
        grow,
        habitat,
        driver: thread::current().id(),
        visits: Mutex::default(),
    };
    let mut batch = InputBatch::new(Split::Train);
    for (i, c) in cases.iter().enumerate() {
        let bytes =
            canonical(&json!({"case":c.case,"seed":c.seed,"input":c.input,"units":c.units}))
                .unwrap();
        batch.add(InputRow::new(i + 1, &bytes).unwrap()).unwrap();
    }
    let mut meta = Sqlite::memory().unwrap();
    let mut blobs = sporo_conformance::Memory::default();
    meta.import_inputs(&mut blobs, &batch).unwrap();
    let mut queue = TimedQueue::default();
    let mut engine = sporo_engine::Engine {
        meta: &mut meta,
        blobs: &mut blobs,
        queue: &mut queue,
        grower: &trace,
        simulator: &trace,
        now: 123,
    };
    let run = engine
        .prepare(plan, text.as_bytes(), env!("CARGO_PKG_VERSION"))
        .unwrap();
    let pool = sporo_worker::Workers(std::num::NonZeroUsize::MIN);
    for stage in [Stage::Started, Stage::Born, Stage::Grown, Stage::Tested] {
        assert_eq!(engine.step_with(&run, 0, &pool), Ok(stage));
    }
    assert!(queue.claims.len() > 1);
    assert!(queue.claims.iter().all(|&now| now == 123));
    let visits = trace.visits.into_inner().unwrap();
    let baseline = &visits[0];
    assert_eq!(baseline.genome, parent.hash());
    let child = visits
        .iter()
        .find(|v| {
            v.genome != baseline.genome && v.tuned != baseline.tuned && !v.sessions.is_empty()
        })
        .expect("a distinct child");
    assert_eq!(baseline.template, child.template);
    assert_eq!(baseline.settings, child.settings);
    assert_eq!(baseline.settings.fuel, 10_000_000);
    let judged = baseline.sessions.last().unwrap();
    assert!(judged.1.iter().any(|call| call.starts_with("check ")));
    assert!(judged.1.iter().any(|call| call.starts_with("measure ")));
    assert_eq!(child.sessions.as_slice(), std::slice::from_ref(judged));
}
