//! AC-M1-13, AC-M1-15, AC-M1-19, AC-M1-30. Store rules that only a holder of the cap can reach.
use sporo_core::{
    hash::*,
    input::Unit,
    measure::{MeasureSet, Value},
    plan::Plan,
    promotion::{Action, Refusal, Reply, Request, Tested, Verdict},
    season::{Progress, Stage, season_id},
    store::{BlobStore, Error, Fact, Key, Kind, MetaStore, Split},
    wire::{canonical, encode_f64, json},
};
use sporo_judge::{Promotion, paired, settings_hash};
use sporo_promotion_cap::PromotionCap;
use sporo_store_fs::{Folder, Vault, VaultInbox};
use sporo_store_sqlite::{
    Sqlite,
    claims::{Claim, Contents},
    inputs::{InputBatch, InputRow},
    promotion::GuardError,
};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn row(i: usize) -> Vec<u8> {
    let v = json!({"case":format!("{:064x}", 100 - i),"seed":"1","input":{"x":i},
        "units":[{"id":format!("unit-{i}"),"tags":{}}]});
    canonical(&v).unwrap()
}
fn input(i: usize) -> InputHash {
    InputHash(hash_tuple("sporo/input/v1", &[Field::Bytes(&row(i))]).unwrap())
}
fn contents(ids: &[usize]) -> Contents {
    Contents {
        unclaimed: ids.iter().map(|&i| input(i)).collect(),
        inputs: ids.iter().map(|&i| input(i)).collect(),
        units: ids.iter().map(|i| format!("unit-{i}")).collect(),
        names: BTreeSet::new(),
    }
}
fn claim(run: Sha256, contents: &Contents) -> Claim {
    let (candidate, set) = (
        Sha256::digest(b"candidate"),
        InputSetHash::derive(&contents.inputs),
    );
    let settings = settings_hash();
    Claim {
        key: TestKey::derive(run, candidate, set, settings),
        run,
        candidate,
        set,
        settings,
    }
}

impl Project {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "claims-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join(".sporo")).unwrap();
        Self(root)
    }
    fn dir(&self, name: &str) -> PathBuf {
        self.0.join(".sporo").join(name)
    }
    fn store(&self) -> Sqlite {
        Sqlite::open(self.dir("store.sqlite")).unwrap()
    }
    fn import(&self, ids: &[usize]) {
        let mut batch = InputBatch::new(Split::Promotion);
        for &i in ids {
            batch.add(InputRow::new(i + 1, &row(i)).unwrap()).unwrap();
        }
        let mut vault = VaultInbox::open(self.dir("vault")).unwrap();
        self.store().import_promotion(&mut vault, &batch).unwrap();
    }
    /// One season, advanced to the given stage.
    fn run(&self, name: &str, last: Stage) -> Sha256 {
        let (mut store, mut blobs) = (self.store(), Folder::open(self.dir("blobs")).unwrap());
        let run = Sha256::digest(name.as_bytes());
        let h = blobs.put(b"shared").unwrap();
        let plan = Fact::Plan {
            plan_hash: PlanHash(h),
            body_plan_hash: BodyPlanHash(h),
            baseline_document_hash: h,
            score_plan_hash: ScorePlanHash(h),
        };
        store
            .save(&mut blobs, &plan, b"plan", &[], None, 0)
            .unwrap();
        let season = Fact::Season {
            run_id: run,
            season_id: season_id(run, 0),
            season_no: 0,
            seed: "1".into(),
            plan_hash: PlanHash(h),
            inputset_hash: InputSetHash(h),
            senses_hash: SensesHash(h),
            organ_state_hash: StateHash(h),
        };
        store
            .save(&mut blobs, &season, b"season", &[], None, 0)
            .unwrap();
        for pair in Stage::ALL.windows(2).take(last as usize) {
            assert!(store.advance(season_id(run, 0), pair[0], pair[1]).unwrap());
        }
        run
    }
}

/// AC-M1-30, D-79. The set holds every fresh input in case id order. A claim spends it in one transaction.
#[test]
fn ac_m1_30_fresh_inputs_exclude_claimed_ones() {
    let cap = PromotionCap::grant();
    let p = Project::new();
    p.import(&[0, 1]);
    let mut store = p.store();
    let fresh = |store: &Sqlite| -> Vec<_> {
        let rows = store.fresh_promotion(&cap, 0).unwrap();
        rows.into_iter().map(|(input, _)| input).collect()
    };
    let first = contents(&[1, 0]);
    assert_eq!(fresh(&store), first.inputs);
    let run = p.run("first", Stage::Closed);
    let claimed = claim(run, &first);
    store.claim_promotion(&cap, &claimed, &first, 0).unwrap();
    assert!(fresh(&store).is_empty());

    p.import(&[2, 3]);
    let second = contents(&[3, 2]);
    assert_eq!(fresh(&store), second.inputs);
    // The frozen list stays, in its own order.
    let state = store.promotion_claim(&cap, run).unwrap().unwrap();
    let frozen: Vec<_> = state.inputs.iter().map(|(input, _)| *input).collect();
    assert_eq!(
        (state.claim, frozen, state.result),
        (claimed, first.inputs, None)
    );

    // Each refusal rolls back whole.
    let next = p.run("second", Stage::Closed);
    let mut reused = contents(&[3, 2]);
    reused.units.insert("unit-0".into());
    assert_eq!(
        store.claim_promotion(&cap, &claim(next, &reused), &reused, 0),
        Err(GuardError::Spent)
    );
    let old = contents(&[1, 0]);
    assert_eq!(
        store.claim_promotion(&cap, &claim(next, &old), &old, 0),
        Err(GuardError::Claimed)
    );
    for (name, stage) in [("planned", Stage::Planned), ("open", Stage::Observed)] {
        let open = p.run(name, stage);
        assert_eq!(
            store.claim_promotion(&cap, &claim(open, &second), &second, 0),
            Err(GuardError::Run)
        );
    }
    let unknown = Sha256::digest(b"unknown");
    assert_eq!(
        store.claim_promotion(&cap, &claim(unknown, &second), &second, 0),
        Err(GuardError::Run)
    );
    assert_eq!(fresh(&store), second.inputs);
    assert_eq!(store.promotion_claim(&cap, next), Ok(None));
    store
        .claim_promotion(&cap, &claim(next, &second), &second, 0)
        .unwrap();
}

/// AC-M1-15, D-79. Racing claims have one winner. Racing results keep the first record and one counted test.
#[test]
fn ac_m1_15_racing_runners_share_one_result() {
    let cap = PromotionCap::grant();
    let p = Project::new();
    p.import(&[0, 1]);
    let set = contents(&[1, 0]);
    let runs = ["a", "b"].map(|name| p.run(name, Stage::Closed));
    let barrier = Barrier::new(2);
    let won = thread::scope(|scope| {
        runs.map(|run| {
            let (p, set, barrier) = (&p, &set, &barrier);
            scope.spawn(move || {
                let mut store = p.store();
                barrier.wait();
                store.claim_promotion(&PromotionCap::grant(), &claim(run, set), set, 0)
            })
        })
        .map(|t| t.join().unwrap())
    });
    assert_eq!(won.iter().filter(|r| r.is_ok()).count(), 1);
    assert!(won.contains(&Err(GuardError::Claimed)));
    let winner = claim(runs[won.iter().position(Result::is_ok).unwrap()], &set);
    // The same key may claim again. A second candidate of the run may not.
    let mut store = p.store();
    store.claim_promotion(&cap, &winner, &set, 0).unwrap();
    let other = Claim {
        candidate: Sha256::digest(b"other"),
        ..winner
    };
    assert_eq!(
        store.claim_promotion(&cap, &other, &set, 0),
        Err(GuardError::Claimed)
    );
    assert_eq!(
        store.record_promotion(&cap, &other, "pass", other.candidate),
        Err(Error::Conflict)
    );

    let records = ["fail", "pass"].map(|v| (v, Sha256::digest(v.as_bytes())));
    let saved = thread::scope(|scope| {
        records
            .map(|(verdict, record)| {
                let (p, winner, barrier) = (&p, &winner, &barrier);
                scope.spawn(move || {
                    let mut store = p.store();
                    barrier.wait();
                    store
                        .record_promotion(&PromotionCap::grant(), winner, verdict, record)
                        .unwrap()
                })
            })
            .map(|t| t.join().unwrap())
    });
    assert_eq!(saved[0], saved[1]);
    let (verdict, record) = saved[0].result.clone().unwrap();
    assert!(records.contains(&(verdict.as_str(), record)));
    assert_eq!(
        store.guard_new_promotion(&winner.set.0.to_string()),
        Err(GuardError::Spent)
    );
}

/// AC-M1-13, AC-M1-19, R-STO-05, D-79. Expired rows leave the set, then the vault after the grace period.
/// Test outputs stay.
#[test]
fn ac_m1_13_vault_collection_keeps_outputs() {
    let cap = PromotionCap::grant();
    let p = Project::new();
    p.import(&[0, 1]);
    let mut store = p.store();
    let mut vault = Vault::open(&cap, p.dir("vault")).unwrap();
    let mut blobs = Folder::open(p.dir("blobs")).unwrap();
    let output = vault.put(&cap, &[b"matrix"]).unwrap()[0];
    store.test_expire(input(0), 10).unwrap();
    let rows = [0, 1].map(|i| Sha256::digest(&row(i)));
    assert_eq!(store.fresh_promotion(&cap, 9).unwrap().len(), 2);
    assert_eq!(
        store.fresh_promotion(&cap, 10).unwrap(),
        [(input(1), rows[1])]
    );
    // Shared collection never reaches the vault, however late it runs.
    store.collect(&mut blobs, 1000, 0).unwrap();
    store.collect_vault(&cap, &mut vault, 14, 5).unwrap();
    assert_eq!(vault.get(&cap, rows[0]).unwrap(), row(0));
    // The second sweep also covers a file that survived a crash after its tombstone.
    for _ in 0..2 {
        store.collect_vault(&cap, &mut vault, 15, 5).unwrap();
        assert_eq!(vault.get(&cap, rows[0]), Err(Error::Missing));
        vault.put(&cap, &[&row(0)]).unwrap();
    }
    assert_eq!(vault.get(&cap, rows[1]).unwrap(), row(1));
    assert_eq!(vault.get(&cap, output).unwrap(), b"matrix");
    let key = Key(Kind::Input, input(0).0);
    assert_eq!(store.read(key, 15), Err(Error::Expired(key.1)));
}

struct Constant(f64);
impl MeasureSet for Constant {
    type Error = ();
    fn check(&mut self, _: &str, _: &Value, _: &Value) -> Result<Option<String>, ()> {
        Ok(None)
    }
    fn measure(&mut self, _: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>, ()> {
        Ok(vec![self.0; selections.len()])
    }
    fn measure_output(&mut self, _: &str, _: &Value) -> Result<f64, ()> {
        Ok(self.0)
    }
}

fn ask(p: &Project, claim: &Claim) -> Reply {
    let request = Request {
        root: p.0.to_str().unwrap().into(),
        simulator: "absent".into(),
        run: claim.run,
        action: Action::Test {
            candidate: claim.candidate,
        },
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_sporo-judge-runner"))
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(&request.bytes()).unwrap();
    drop(pipe);
    Reply::read(&child.wait_with_output().unwrap().stdout).unwrap()
}

/// AC-M1-15, D-79. The verdict comes from the matrix. A record whose hashes all agree but whose
/// verdict, bound or key differs from it is still refused.
#[test]
fn ac_m1_15_replay_recomputes_the_recorded_verdict() {
    let cap = PromotionCap::grant();
    let plan = Plan::read(
        include_str!("../../sporo-judge/tests/support/plan.json")
            .replace("SEED", "42")
            .as_bytes(),
    )
    .unwrap();
    let units: Vec<_> = (0..60)
        .map(|i| Unit {
            id: format!("{i:02}"),
            tags: [("group".to_owned(), (i % 3).to_string())].into(),
        })
        .collect();
    let set = contents(&[1, 0]);
    let Promotion::Tested(verdict, matrix, whole) = paired(
        &plan,
        &Value::Null,
        InputSetHash::derive(&set.inputs),
        (&mut Constant(2.), Ok(units.clone())),
        (&mut Constant(3.), Ok(units)),
        500,
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!((verdict.lower, verdict.pass, whole), (0.5, true, 0.5));
    let forge = |field: &str, value: Value, stored: &str| {
        let p = Project::new();
        p.import(&[0, 1]);
        let run = p.run("run", Stage::Closed);
        let claim = claim(run, &set);
        let mut store = p.store();
        store.claim_promotion(&cap, &claim, &set, 0).unwrap();
        let mut vault = Vault::open(&cap, p.dir("vault")).unwrap();
        let files = vault.put(&cap, &[plan.bytes(), &matrix.bytes()]).unwrap();
        let mut record = json!({"format":1,"test":claim.key.0.to_string(),"run":run.to_string(),
            "candidate":claim.candidate.to_string(),"set":claim.set.0.to_string(),
            "settings":claim.settings.0.to_string(),"plan":files[0].to_string(),
            "matrix":files[1].to_string(),"units":60,"verdict":"pass",
            "lower":encode_f64(0.5),"whole":encode_f64(0.5)});
        record[field] = value;
        let hash = vault.put(&cap, &[&canonical(&record).unwrap()]).unwrap()[0];
        store.record_promotion(&cap, &claim, stored, hash).unwrap();
        (ask(&p, &claim), claim)
    };
    let (reply, claim) = forge("units", json!(60), "pass");
    let tested = Tested {
        verdict: Verdict::Pass,
        lower: 0.5,
        whole: 0.5,
        units: 60,
        set: claim.set,
        key: claim.key,
    };
    assert_eq!(reply, Reply::Tested(tested));
    let other = Sha256::digest(b"other").to_string();
    for (field, value, stored) in [
        ("lower", encode_f64(0.25), "pass"),
        ("verdict", json!("fail"), "fail"),
        ("verdict", json!("undefined"), "undefined"),
        ("units", json!(60), "fail"),
        ("candidate", json!(other), "pass"),
        ("matrix", json!(other), "pass"),
        ("format", json!(2), "pass"),
    ] {
        let (reply, _) = forge(field, value, stored);
        assert_eq!(reply, Reply::Refused(Refusal::Record), "{field} {stored}");
    }
}
