//! Claim, play, judge and record one promotion test, or replay a recorded one (R-STO-08, D-60, D-79).
use crate::{Because, Failure, Outcome, outputs::Run, refuse, set::Set};
use sporo_core::{
    hash::{InputSetHash, Sha256, TestKey},
    input::Case,
    measure::Value,
    plan::Plan,
    promotion::{Action, Refusal, Reply, Request, Tested, Verdict},
    store::Error,
    wire::{canonical, decode, decode_f64, encode_f64, json},
};
use sporo_habitat::{Error as SimError, ProcessSimulator};
use sporo_judge::{Error as JudgeError, Played, Promotion, paired, recompute, settings_hash};
use sporo_promotion_cap::PromotionCap;
use sporo_store_fs::{Folder, Vault};
use sporo_store_sqlite::{
    Sqlite,
    claims::{Claim, Claimed},
};
use std::{path::Path, thread, time::SystemTime};

pub fn answer(request: &Request) -> Reply {
    let cap = PromotionCap::grant();
    let dir = Path::new(&request.root).join(".sporo");
    if !dir.join("store.sqlite").is_file() {
        return Reply::Refused(Refusal::Run);
    }
    let Ok(mut vault) = Vault::open(&cap, dir.join("vault")) else {
        return Reply::Refused(Refusal::Store);
    };
    respond(request, &cap, &dir, &mut vault).unwrap_or_else(|Failure(category, reason)| {
        let action = match request.action {
            Action::Check => "check",
            Action::Test { .. } => "test",
        };
        // Losing the details must not hide the refusal itself.
        let _ = canonical(&json!({"format":1,"kind":"refusal","action":action,
            "run":request.run.to_string(),"category":category.name(),"reason":reason}))
        .map(|bytes| vault.put(&cap, &[&bytes]));
        Reply::Refused(category)
    })
}

fn respond(request: &Request, cap: &PromotionCap, dir: &Path, vault: &mut Vault) -> Outcome<Reply> {
    // The clock decides only which inputs have expired (R-STO-05).
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .because(Refusal::Internal)?
        .as_secs() as i64;
    let mut store = Sqlite::open(dir.join("store.sqlite")).because(Refusal::Store)?;
    let blobs = Folder::open(dir.join("blobs")).because(Refusal::Store)?;
    let claimed = store
        .promotion_claim(cap, request.run)
        .because(Refusal::Store)?;
    let candidate = match request.action {
        // The search is over, so there is nothing left to stop.
        Action::Check if claimed.is_some() => return Ok(Reply::Ready),
        Action::Check => None,
        Action::Test { candidate } => Some(candidate),
    };
    if let (Some(old), Some(candidate)) = (&claimed, candidate) {
        let key = TestKey::derive(request.run, candidate, old.claim.set, settings_hash());
        if key != old.claim.key {
            return refuse(Refusal::Claimed, "the run is claimed by another test");
        }
        if old.result.is_some() {
            return replay(cap, vault, old).map(Reply::Tested);
        }
        if old.expires_at <= now {
            return refuse(Refusal::Expired, "a claimed input has expired");
        }
    }

    let run = Run::read(&store, blobs, request.run, now)?;
    let inputs = match &claimed {
        Some(old) => old.inputs.clone(),
        None => store.fresh_promotion(cap, now).because(Refusal::Store)?,
    };
    if candidate.is_some() {
        run.finished()?;
    }
    if inputs.is_empty() {
        return Ok(Reply::NoInputs);
    }
    let set = Set::read(cap, vault, &inputs, |case| {
        // A claim freezes its inputs, and its own units count as claimed.
        Ok(claimed.is_none() && store.promotion_spent(cap, case).because(Refusal::Store)?)
    })?;
    if set.cases.is_empty() {
        return refuse(Refusal::Spent, "every unclaimed input is spent");
    }
    if let Some(old) = &claimed {
        if set.hash != old.claim.set {
            return refuse(
                Refusal::Record,
                "the frozen inputs differ from the claimed set",
            );
        }
    } else {
        store.guard_promotion(cap, &set.contents)?;
    }
    let habitat = run.habitat(Path::new(&request.root), &request.simulator)?;
    set.validate(&habitat, &run.plan)?;
    if claimed.is_none() {
        // D-99. A claim would spend a set that no request can carry.
        habitat
            .check_requests(&set.cases, batches(&set.cases))
            .because(Refusal::Inputs)?;
    }
    let Some(candidate) = candidate else {
        return Ok(Reply::Ready);
    };

    let outputs = run.outputs(candidate)?;
    // Both peers prove their identity before the claim. They see no case until it commits.
    let start = |tuned: &Value| {
        let sim =
            ProcessSimulator::start(&habitat, tuned, &set.cases[0].case).map_err(simulator)?;
        if sim.identity() != run.ids {
            return refuse(Refusal::Identity, "the simulator changed since the search");
        }
        Ok(sim)
    };
    let [baseline, tuned] = outputs.sides();
    let mut sides = [start(baseline)?, start(tuned)?];
    let claim = Claim {
        key: TestKey::derive(request.run, candidate, set.hash, settings_hash()),
        run: request.run,
        candidate,
        set: set.hash,
        settings: settings_hash(),
    };
    let (plan, document) = (run.plan, run.document);
    store.claim_promotion(cap, &claim, &set.contents, now)?;

    let promotion = judge(&plan, &document, set.hash, &set.cases, &mut sides)?;
    // Accept the outcome only after both peers end without stray output.
    for side in sides {
        side.finish().map_err(simulator)?;
    }
    let record = write(cap, vault, &claim, &plan, &set, promotion)?;
    let (verdict, record) = (record.0.name(), record.1);
    let saved = store
        .record_promotion(cap, &claim, verdict, record)
        .because(Refusal::Store)?;
    // A racing runner may have recorded first. Its record stands.
    replay(cap, vault, &saved).map(Reply::Tested)
}

fn simulator(e: SimError) -> Failure {
    let category = match e {
        SimError::Setup(_) => Refusal::Identity,
        _ => Refusal::Simulator,
    };
    Failure(category, e.to_string())
}

/// The first cases show a broken simulator early.
fn batches(cases: &[Case]) -> impl Iterator<Item = &[Case]> {
    let (smoke, rest) = cases.split_at(cases.len().min(5));
    [smoke, rest].into_iter().filter(|part| !part.is_empty())
}

/// The search's order: owner checks, two simulate steps, then the summary (D-72, D-74 item 9).
fn play(
    plan: &Plan,
    document: &Value,
    sim: &mut ProcessSimulator,
    cases: &[Case],
) -> Result<Played, SimError> {
    sporo_judge::play(plan, document, sim, |sim| {
        let mut results = vec![];
        for part in batches(cases) {
            results.extend(sim.simulate(part)?);
        }
        let table = sim.summarize(cases, &results)?;
        let units = table.units();
        sim.table(table)?;
        Ok(units)
    })
}

fn judge(
    plan: &Plan,
    document: &Value,
    set: InputSetHash,
    cases: &[Case],
    [baseline, candidate]: &mut [ProcessSimulator; 2],
) -> Outcome<Promotion> {
    let (left, right) = thread::scope(|scope| {
        let other = scope.spawn(|| play(plan, document, candidate, cases));
        (play(plan, document, baseline, cases), other.join())
    });
    let left = left.map_err(simulator)?;
    let right = right
        .map_err(|_| Failure(Refusal::Internal, "worker panic".into()))?
        .map_err(simulator)?;
    // Keep one request near a million indices. The size changes no result (D-72).
    let units = left.as_ref().map_or(1, Vec::len).max(1);
    let chunk = (1_000_000 / units).clamp(1, 500);
    paired(
        plan,
        document,
        set,
        (baseline, left),
        (candidate, right),
        chunk,
    )
    .map_err(|e| match e {
        JudgeError::Infra(e) => simulator(e),
        other => Failure(Refusal::Inputs, format!("{other:?}")),
    })
}

/// Every file is durable before the caller stores the record's hash (R-STO-03).
fn write(
    cap: &PromotionCap,
    vault: &mut Vault,
    claim: &Claim,
    plan: &Plan,
    set: &Set,
    promotion: Promotion,
) -> Outcome<(Verdict, Sha256)> {
    let mut record = json!({
        "format": 1,
        "test": claim.key.0.to_string(),
        "run": claim.run.to_string(),
        "candidate": claim.candidate.to_string(),
        "set": claim.set.0.to_string(),
        "settings": claim.settings.0.to_string(),
        "plan": Sha256::digest(plan.bytes()).to_string(),
        "units": set.contents.units.len(),
    });
    let mut files = vec![plan.bytes().to_vec()];
    let (verdict, lower, whole) = match promotion {
        Promotion::Tested(v, matrix, whole) => {
            let bytes = matrix.bytes();
            record["matrix"] = json!(Sha256::digest(&bytes).to_string());
            files.push(bytes);
            (
                if v.pass { Verdict::Pass } else { Verdict::Fail },
                v.lower,
                whole,
            )
        }
        Promotion::No(reason) => {
            record["reason"] = json!(reason);
            (Verdict::Undefined, f64::NEG_INFINITY, f64::NEG_INFINITY)
        }
    };
    record["verdict"] = json!(verdict.name());
    record["lower"] = encode_f64(lower);
    record["whole"] = encode_f64(whole);
    files.push(canonical(&record).because(Refusal::Internal)?);
    let files: Vec<_> = files.iter().map(Vec::as_slice).collect();
    let hashes = vault.put(cap, &files).because(Refusal::Store)?;
    match hashes.last() {
        Some(&hash) => Ok((verdict, hash)),
        None => refuse(Refusal::Internal, "missing record hash"),
    }
}

/// Recompute the verdict from the vault alone. No owner process starts.
fn replay(cap: &PromotionCap, vault: &Vault, saved: &Claimed) -> Outcome<Tested> {
    let bad = |what: &str| Failure(Refusal::Record, format!("{what} differs from the record"));
    let load = |hash: Sha256| match vault.get(cap, hash) {
        Err(e @ (Error::Missing | Error::Corrupt)) => {
            refuse(Refusal::Record, format!("vault file {hash}: {e:?}"))
        }
        bytes => bytes.because(Refusal::Store),
    };
    let claim = &saved.claim;
    let (stored, hash) = saved.result.as_ref().ok_or_else(|| bad("result"))?;
    let record = decode(&load(*hash)?).because(Refusal::Record)?;
    let named = |key: &str| {
        sporo_core::store::reference(record[key].as_str().unwrap_or_default()).map_err(|_| bad(key))
    };
    for (key, expected) in [
        ("test", claim.key.0),
        ("run", claim.run),
        ("candidate", claim.candidate),
        ("set", claim.set.0),
        ("settings", claim.settings.0),
    ] {
        if named(key)? != expected {
            return Err(bad(key));
        }
    }
    let number = |key: &str| decode_f64(&record[key]).ok_or_else(|| bad(key));
    let (lower, whole) = (number("lower")?, number("whole")?);
    let verdict = record["verdict"]
        .as_str()
        .filter(|v| v == stored)
        .and_then(Verdict::read)
        .ok_or_else(|| bad("verdict"))?;
    if record["format"] != 1 {
        return Err(bad("format"));
    }
    if verdict == Verdict::Undefined {
        if lower != f64::NEG_INFINITY || !record["reason"].is_string() {
            return Err(bad("reason"));
        }
    } else {
        let plan = Plan::read(&load(named("plan")?)?).because(Refusal::Record)?;
        let v = recompute(&plan, &load(named("matrix")?)?).because(Refusal::Record)?;
        if v.lower != lower || v.pass != (verdict == Verdict::Pass) {
            return Err(bad("matrix"));
        }
    }
    Ok(Tested {
        verdict,
        lower,
        whole,
        units: record["units"].as_u64().ok_or_else(|| bad("units"))?,
        set: claim.set,
        key: claim.key,
    })
}
