//! AC-M1-23, D-40, D-85. Real sizes of the card search, printed as `engine/measurements.toml`.
//! Put `python3` of the pinned version first in `PATH`, build the train rows with `habitats/locm/export.py`,
//! then run `cargo bench -p sporo --bench measure > measurements.toml` in `engine/`. It reads train rows only.
use sporo_core::{
    genome::Genome,
    plan::Plan,
    pool::{Pool, Serial, Wave},
    season::Stage,
    store::Split,
};
use sporo_engine::Engine;
use sporo_grow::Grow;
use sporo_habitat::{Case, Habitat, ProcessSimulator, decode};
use sporo_sandbox::{Sandbox, SandboxSettings};
use sporo_store_fs::Folder;
use sporo_store_sqlite::{
    Sqlite,
    inputs::{InputBatch, InputRow},
};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

const REPEATS: usize = 5;
/// A process start varies most with the load of the machine.
const STARTS: usize = 20;
/// Children of each niche in the measured season.
const POPULATION: usize = 4;

/// A serial pool that records the time of each task, without the time the driver takes its batches.
#[derive(Default)]
struct Timed(Mutex<Vec<Duration>>);
impl<C: Copy> Pool<C> for Timed {
    fn width(&self) -> usize {
        1
    }
    fn scope<T: Send, B: Send, R: Send, A>(
        &self,
        context: C,
        limit: usize,
        work: impl Fn(C, T, &mut dyn FnMut(B)) -> R + Sync,
        drive: impl FnOnce(&mut dyn Wave<T, B, R>) -> A,
    ) -> A {
        let timed = |c: C, task: T, emit: &mut dyn FnMut(B)| {
            let start = Instant::now();
            let mut driver = Duration::ZERO;
            let result = work(c, task, &mut |batch| {
                let start = Instant::now();
                emit(batch);
                driver += start.elapsed();
            });
            self.0.lock().unwrap().push(start.elapsed() - driver);
            result
        };
        Serial.scope(context, limit, timed, drive)
    }
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn best<T>(repeats: usize, mut f: impl FnMut() -> T) -> (Duration, T) {
    (0..repeats)
        .map(|_| {
            let start = Instant::now();
            let value = f();
            (start.elapsed(), value)
        })
        .min_by_key(|(time, _)| *time)
        .expect("a repeat")
}

/// Worker time and serial driver time of one child of the second season.
fn child(
    grow: &Grow,
    habitat: &Habitat,
    plan: &Plan,
    baseline: &[u8],
    rows: &str,
) -> [Duration; 2] {
    let dir = Scratch(std::env::temp_dir().join(format!("sporo-measure-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let mut batch = InputBatch::new(Split::Train);
    for (i, line) in rows.lines().enumerate() {
        batch
            .add(InputRow::new(i + 1, line.as_bytes()).unwrap())
            .unwrap();
    }
    let mut meta = Sqlite::open(dir.0.join("store.sqlite")).unwrap();
    let mut blobs = Folder::open(dir.0.join("blobs")).unwrap();
    meta.import_inputs(&mut blobs, &batch).unwrap();
    let mut engine = Engine {
        meta: &mut meta,
        blobs: &mut blobs,
        queue: &mut sporo_queue_mem::Queue::default(),
        grower: grow,
        simulator: habitat,
        now: 1,
    };
    let run = engine
        .prepare(plan, baseline, env!("CARGO_PKG_VERSION"))
        .unwrap();
    while engine.step_with(&run, 0, &Serial).unwrap() != Stage::Closed {}
    for stage in [Stage::Started, Stage::Born] {
        assert_eq!(engine.step_with(&run, 1, &Serial).unwrap(), stage);
    }
    let pool = Timed::default();
    let start = Instant::now();
    assert_eq!(engine.step_with(&run, 1, &pool).unwrap(), Stage::Grown);
    let grown = pool.0.lock().unwrap().len();
    assert_eq!(engine.step_with(&run, 1, &pool).unwrap(), Stage::Tested);
    let total = start.elapsed();
    let tasks = pool.0.into_inner().unwrap();
    let children = u32::try_from(tasks.len() - grown).unwrap();
    assert!(children > 0, "every child was cached");
    let worker: Duration = tasks.iter().sum();
    [worker / children, (total - worker) / children]
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let rows = std::fs::read_to_string(root.join("habitats/locm/out/train.jsonl"))
        .expect("train rows: see habitats/locm/README.md");
    let cases: Vec<Case> = rows
        .lines()
        .map(|line| {
            Case::parse_row(&mut decode(line.as_bytes()).unwrap())
                .unwrap()
                .0
        })
        .collect();
    let manifest = sporo_plan::manifest(
        &std::fs::read(root.join("habitats/bot_matches.sim.toml")).unwrap(),
        "bot_matches",
    )
    .unwrap();
    let text = std::fs::read(root.join("examples/baseline_cards.toml")).unwrap();
    let setup = std::fs::read_to_string(root.join("examples/cardgame_short.toml"))
        .unwrap()
        .replace("population = 20", &format!("population = {POPULATION}"));
    let template = root.join("templates/number-tuning");
    let plan = sporo_plan::setup(setup.as_bytes())
        .unwrap()
        .compile(
            &std::fs::read_to_string(template.join("template.toml")).unwrap(),
            &manifest,
            &text,
        )
        .unwrap();
    let habitat = Habitat::read(&root.join("habitats"), manifest.data()).unwrap();

    let (compile, (_sandbox, grow)) = best(REPEATS, || {
        let mut sandbox = Sandbox::new(SandboxSettings::new(10_000_000, 64)).unwrap();
        let grow = Grow::load(&template, &mut sandbox).unwrap();
        (sandbox, grow)
    });
    let baseline = toml::from_str(std::str::from_utf8(&text).unwrap()).unwrap();
    let genome: Genome = grow.manifest().baseline_genome(&plan, &baseline).unwrap();
    let (start, body) = best(20, || grow.grow(&plan, &baseline, &genome).unwrap());
    let tuned = decode(&body.tuned).unwrap();
    let fresh = || ProcessSimulator::start(&habitat, &tuned, &cases[0].case).unwrap();
    let (mut process, mut round_trip, mut all) = (Duration::MAX, Duration::MAX, Duration::MAX);
    for _ in 0..STARTS {
        let (time, sim) = best(1, fresh);
        process = process.min(time);
        sim.finish().unwrap();
    }
    for _ in 0..REPEATS {
        let mut sim = fresh();
        round_trip = round_trip.min(best(20, || sim.simulate(&cases[..1]).unwrap()).0);
        all = all.min(best(1, || sim.simulate(&cases).unwrap()).0);
        sim.finish().unwrap();
    }
    // The engine's first check: two fresh processes play the same 20 cases.
    let (check, ()) = best(REPEATS, || {
        for _ in 0..2 {
            let mut sim = fresh();
            sim.simulate(&cases[..20]).unwrap();
            sim.finish().unwrap();
        }
    });
    let [mut worker, mut driver] = [Duration::MAX; 2];
    for n in 0..REPEATS {
        eprintln!("child {} of {REPEATS}", n + 1);
        let [w, d] = child(&grow, &habitat, &plan, &text, &rows);
        (worker, driver) = (worker.min(w), driver.min(d));
    }

    println!(
        "# AC-M1-23, D-40. Best of {REPEATS} or more repeats, in microseconds, with python3 3.12.10 in PATH."
    );
    println!("# Made in engine/ by: cargo bench -p sporo --bench measure > measurements.toml");
    println!("os = \"{}\"", std::env::consts::OS);
    println!("arch = \"{}\"", std::env::consts::ARCH);
    println!("cores = {}", std::thread::available_parallelism().unwrap());
    println!("\n[measured]");
    for (name, time) in [
        ("sandbox_compile_us", compile),
        ("sandbox_start_us", start),
        ("simulator_start_us", process),
        ("batch_round_trip_us", round_trip),
        ("first_check_20_cases_us", check),
        ("train_cases_us", all),
        ("child_worker_us", worker),
        ("child_driver_us", driver),
    ] {
        println!("{name} = {}", time.as_micros());
    }
    println!("train_cases = {}", cases.len());
    println!(
        "cases_per_second = {}",
        cases.len() as u128 * 1_000_000 / all.as_micros()
    );
}
