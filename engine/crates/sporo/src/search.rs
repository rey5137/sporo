//! Fast mode and permanent release of an unfinished run (R-M1-05, D-75).
use sporo_core::{
    plan::Plan,
    promotion::{Action, Reply, Verdict},
    season::Stage,
    store::{self, reference},
};
use sporo_engine::{Engine, Error};
use sporo_store_fs::Folder;
use sporo_store_sqlite::Sqlite;
use std::{ffi::OsStr, num::NonZeroUsize, path::Path, time::SystemTime};

pub fn diagnostic(error: Error) -> String {
    match error {
        Error::Diverged { run, season, case } => {
            format!("SP0072 simulator diverged in season {season} case {case} (run {run})")
        }
        Error::Precheck(case) => format!("SP0072 simulator failed precheck on case {case}"),
        Error::Cases { stated, stored } => {
            format!("SP0106 the setup states {stated} cases per season, the train set has {stored}")
        }
        Error::Baseline(reason) => format!("SP0073 baseline: {reason}"),
        Error::Abandoned(run) => format!("SP0071 run abandoned (run {run})"),
        Error::Store(e @ store::Error::UnknownLayout(_)) => {
            format!("SP0074 {}", super::store_message(e))
        }
        Error::Infra(reason) => format!("SP0074 infrastructure failure: {reason}"),
        other => format!("SP0074 search stopped: {other:?}"),
    }
}

fn storage(error: store::Error) -> String {
    diagnostic(error.into())
}

pub fn now() -> Result<i64, String> {
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    Ok(time.map_err(|e| e.to_string())?.as_secs() as i64)
}

pub fn abandon(root: &Path, id: &OsStr) -> Result<(), String> {
    let id =
        reference(id.to_str().unwrap_or_default()).map_err(|_| "SP0070 expected full run id")?;
    let path = root.join(".sporo/store.sqlite");
    if !path.is_file() {
        return Err(format!("SP0070 unknown run {id}"));
    }
    Sqlite::open(path)
        .map_err(storage)?
        .abandon(id)
        .map_err(|err| match err {
            store::Error::Missing => format!("SP0070 unknown run {id}"),
            store::Error::InvalidTransition => format!("SP0070 run {id} already finished"),
            e => storage(e),
        })?;
    println!("run {id} abandoned");
    Ok(())
}

pub fn run(
    root: &Path,
    simulator: &str,
    manifest: &sporo_plan::Manifest,
    baseline: &[u8],
    plan: &Plan,
    workers: NonZeroUsize,
    sizes: impl FnOnce() -> Result<&'static str, String>,
) -> Result<(), String> {
    let dir = root.join(".sporo");
    let path = dir.join("store.sqlite");
    if !path.is_file() {
        return Err(format!("SP0049 {}", sporo_plan::HELP[48].1));
    }
    let now = now().map_err(|e| format!("SP0074 {e}"))?;
    let habitat = sporo_habitat::Habitat::read(&root.join("habitats"), manifest.data())
        .map_err(|e| e.to_string())?;
    let grower = super::habitat::template("baseline")?;
    let pool = sporo_worker::Workers(workers);
    let mut engine = Engine {
        meta: &mut Sqlite::open(&path).map_err(storage)?,
        blobs: &mut Folder::open(dir.join("blobs")).map_err(storage)?,
        queue: &mut sporo_queue_mem::Queue::default(),
        grower: &grower,
        simulator: &habitat,
        now,
    };
    let run = engine
        .identify(plan, baseline, env!("CARGO_PKG_VERSION"))
        .map_err(diagnostic)?;
    // D-79. A claimed run keeps its frozen set, so the sizes of the next one say nothing about it.
    let claimed = Sqlite::open(&path).and_then(|store| store.run_claimed(run.id()));
    let claimed = claimed.map_err(storage)?;
    if !claimed {
        sizes()?;
    }
    engine.begin(&run).map_err(diagnostic)?;
    println!("run {}", run.id());
    // R-STO-08, D-79. The search learns only whether to go on.
    let judge = super::judge::Judge {
        root,
        simulator,
        run: run.id(),
    };
    judge.ask(Action::Check)?;
    for n in 0..plan.seasons() {
        while engine
            .step_with(&run, n as u32, &pool)
            .map_err(diagnostic)?
            != Stage::Closed
        {}
        println!("season {n} closed");
    }
    let (id, score) = engine.best(&run).map_err(diagnostic)?;
    println!("best candidate {id} score {score}");
    // D-82. The test spends the set, so everything that can fail in a fossil comes first.
    let mut prepared = super::fossil::prepare(&mut engine, &run, &grower);
    // A claimed run has spent its set. It still gets its result, which needs none of the history.
    if !claimed {
        let stopped = |e| format!("SP0095 no promotion test was started: {e}");
        prepared = Ok(prepared.map_err(stopped)?);
    }
    match judge.ask(Action::Test { candidate: id })? {
        Reply::Tested(t) => {
            println!(
                "promotion {} lower {} whole {} set {} test {}",
                t.verdict.name(),
                t.lower,
                t.whole,
                t.set.0,
                t.key.0
            );
            if t.verdict == Verdict::Pass {
                let prepared = prepared.map_err(super::fossil::unfinished)?;
                let name = super::fossil::finish(&mut engine, &prepared, &t, root)?;
                println!("fossil fossils/{name}");
            }
        }
        _ => println!("promotion not tested: no fresh promotion inputs"),
    }
    Ok(())
}
