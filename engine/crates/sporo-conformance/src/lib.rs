//! Reusable adapter tests (AC-M1-12, AC-M1-13, AC-M1-35, AC-M1-36).
use sporo_core::{hash::*, store::*};
use std::cell::RefCell;

struct Recording<B>(B, RefCell<Vec<Sha256>>, bool);
impl<B: BlobStore> BlobStore for Recording<B> {
    fn put(&mut self, data: &[u8]) -> Result<Sha256> {
        let key = self.0.put(data)?;
        if self.2 {
            return Err(Error::Backend("interrupted".into()));
        }
        self.1.borrow_mut().push(key);
        Ok(key)
    }
    fn get(&self, key: Sha256) -> Result<Vec<u8>> {
        self.1.borrow_mut().push(key);
        self.0.get(key)
    }
    fn list(&self) -> Result<Vec<Sha256>> {
        self.0.list()
    }
    fn remove(&mut self, key: Sha256) -> Result<()> {
        self.0.remove(key)
    }
}
pub fn blobs<B: BlobStore>(factory: impl Fn() -> B) {
    let mut b = Recording(factory(), RefCell::default(), false);
    let key = Sha256::digest(b"data");
    for _ in 0..2 {
        assert_eq!(b.put(b"data"), Ok(key));
    }
    assert_eq!(
        b.get(reference(&key.to_string()).unwrap()).unwrap(),
        b"data"
    );
    assert_eq!(*b.1.borrow(), [key; 3]);
    for name in ["latest", "../data", &format!("/{key}")] {
        assert!(reference(name).is_err())
    }
    assert_eq!(b.list().unwrap(), [key]);
    b.remove(key).unwrap();
    assert_eq!(b.get(key), Err(Error::Missing));
    let other = Sha256::digest(b"other");
    assert_eq!(b.0.put_batch(&[]), Ok(vec![]));
    for _ in 0..2 {
        assert_eq!(
            b.0.put_batch(&[b"data", b"other", b"data"]),
            Ok(vec![key, other, key])
        );
        assert_eq!(b.get(key).unwrap(), b"data");
        assert_eq!(b.get(other).unwrap(), b"other");
    }
}
pub fn queue<Q: JobQueue>(factory: impl Fn() -> Q) {
    use Action::*;
    let mut q = factory();
    let h = Sha256::digest(b"job");
    let key = JobKey(Sha256::digest(b"subject"));
    let exhausted = JobKey(h);
    q.enqueue(h, exhausted).unwrap();
    q.apply(h, exhausted, 0, 0, Claim(5)).unwrap();
    let stopped = q.apply(h, exhausted, 1, 0, InfraExhausted).unwrap();
    assert_eq!(stopped.job.state, State::Failed);
    assert_eq!(stopped.obligation.unwrap().kind, "infra failed");
    assert_eq!(q.enqueue(h, key).unwrap(), Job::NEW);
    assert_eq!(q.enqueue(key.0, key), Err(Error::InvalidTransition));
    let first = q.apply(h, key, 0, 0, Claim(5)).unwrap();
    assert!(
        q.apply(Sha256::digest(b"wrong"), key, 1, 0, InfraError)
            .is_err()
    );
    assert_eq!(q.enqueue(h, key).unwrap(), first.job);
    assert!(q.apply(h, key, 1, 5, Finish(h)).is_err());
    q.apply(h, key, 1, 5, Expire).unwrap();
    q.apply(h, key, 1, 5, Claim(8)).unwrap();
    assert!(q.apply(h, key, 1, 6, Finish(h)).is_err());
    let done = q.apply(h, key, 2, 6, Finish(h)).unwrap();
    assert_eq!(done.job.state, State::Done(h));
    assert_eq!(q.enqueue(h, key).unwrap(), done.job);
    assert!(
        q.apply(h, key, 2, 6, Finish(Sha256::digest(b"other")))
            .is_err()
    );
    for fault in [CandidateFault, InfraError] {
        let mut q = factory();
        q.enqueue(h, key).unwrap();
        for i in 1..=3 {
            q.apply(h, key, i - 1, 0, Claim(1)).unwrap();
            let transition = q.apply(h, key, i, 0, fault).unwrap();
            let state = transition.job.state;
            assert_eq!(transition.obligation.is_some(), matches!(fault, InfraError));
            if let Some(d) = transition.obligation {
                assert_eq!(d.attempt, i);
                assert_eq!(
                    d.kind,
                    if i == 3 {
                        "infra failed"
                    } else {
                        "infra retry"
                    }
                );
            }
            if matches!(fault, CandidateFault) {
                assert_eq!(state, State::GateFailure);
                break;
            }
            assert_eq!(state, if i == 3 { State::Failed } else { State::Queued });
        }
    }
}

#[derive(Default)]
pub struct Memory(std::collections::BTreeMap<Sha256, Vec<u8>>);
impl BlobStore for Memory {
    fn put(&mut self, data: &[u8]) -> Result<Sha256> {
        let h = Sha256::digest(data);
        self.0.insert(h, data.to_vec());
        Ok(h)
    }
    fn get(&self, h: Sha256) -> Result<Vec<u8>> {
        self.0.get(&h).cloned().ok_or(Error::Missing)
    }
    fn list(&self) -> Result<Vec<Sha256>> {
        Ok(self.0.keys().copied().collect())
    }
    fn remove(&mut self, h: Sha256) -> Result<()> {
        self.0.remove(&h);
        Ok(())
    }
}

pub fn metadata<M: MetaStore + Progress>(factory: impl Fn() -> M) {
    let mut m = factory();
    let mut b = Recording(Memory::default(), RefCell::default(), true);
    let h = Sha256::digest(b"key");
    let run = Fact::Run {
        trace_hash: Sha256::digest(b"run"),
        run_key: RunKey(h),
        fuel: 12,
        result_kind: "ok".into(),
    };
    assert!(m.insert(&b, &run, h, &[], None, 0).is_err());
    assert!(m.save(&mut b, &run, b"run", &[], None, 0).is_err());
    assert_eq!(m.read(run.key(), 0), Err(Error::Missing));
    b.2 = false;
    let k = m.save(&mut b, &run, b"run", &[], None, 0).unwrap();
    assert_eq!(m.read(k, 0).unwrap().fact, run);
    let conflict = Fact::Run {
        trace_hash: Sha256::digest(b"run"),
        run_key: RunKey(h),
        fuel: 500,
        result_kind: "failed".into(),
    };
    assert_eq!(
        m.save(&mut b, &conflict, b"run", &[], None, 0),
        Err(Error::Conflict)
    );
    assert_eq!(m.read(k, 0).unwrap().fact, run);
    let context = b.put(b"bundle").unwrap();
    let single = |v| {
        result_batch(
            Sha256::digest(b"run"),
            SimId(context),
            SettingsHash(context),
            &[(context, vec![v])],
        )
    };
    let (result, bytes) = single(b'a');
    for _ in 0..2 {
        m.save(&mut b, &result, &bytes, &[k], None, 0).unwrap();
    }
    let (_, changed) = single(b'b');
    assert_eq!(
        m.save(&mut b, &result, &changed, &[k], None, 0),
        Err(Error::Conflict)
    );
    let row = m.read(result.key(), 0).unwrap();
    assert!(row.links.is_empty());
    assert_eq!(b.get(row.blob).unwrap(), bytes);
    let fossil = Fact::Fossil {
        fossil_id: h,
        cand_id: h,
        engine_signature: "sig".into(),
        blobs: vec![],
    };
    candidate(&mut m, &mut b, h, b"bundle");
    let root = m
        .save(&mut b, &fossil, b"bundle", &[k, result.key()], None, 0)
        .unwrap();
    m.status(&b, root, Status::Saved, Status::Proposed, 0)
        .unwrap();
    m.collect(&mut b, 0, 3).unwrap();
    m.collect(&mut b, 2, 3).unwrap();
    assert!(b.get(Sha256::digest(&changed)).is_ok());
    m.collect(&mut b, 3, 3).unwrap();
    assert_eq!(b.list().unwrap().len(), 3);
    assert!(b.get(Sha256::digest(b"run")).is_ok());
    m.status(&b, root, Status::Proposed, Status::Retired, 3)
        .unwrap();
    assert_eq!(
        m.status(&b, root, Status::Proposed, Status::Live, 3),
        Err(Error::InvalidTransition)
    );
    m.collect(&mut b, 4, 0).unwrap();
    assert_eq!(m.read(k, 4), Err(Error::Missing));
    m.save(&mut b, &run, b"run", &[], None, 4).unwrap();
    assert_eq!(m.read(k, 4).unwrap().blob, Sha256::digest(b"run"));
}
/// AC-M1-37, R-STO-03, D-82. The row and its status are one transaction, and a repeat changes nothing.
pub fn proposals<M: MetaStore + Progress>(factory: impl Fn() -> M) {
    let mut m = factory();
    let mut b = Memory::default();
    let id = Sha256::digest(b"fossil");
    let part = Sha256::digest(b"part");
    let blob = b.put(b"file").unwrap();
    candidate(&mut m, &mut b, id, b"genome");
    let run = Fact::Run {
        run_key: RunKey(id),
        trace_hash: b.put(b"trace").unwrap(),
        fuel: 1,
        result_kind: "ok".into(),
    };
    let fossil = |blobs: &[Sha256]| Fact::Fossil {
        fossil_id: id,
        cand_id: id,
        engine_signature: String::new(),
        blobs: blobs.to_vec(),
    };
    let fact = fossil(&[part]);
    let links = [run.key()];
    // A missing part, then a missing linked row. Neither leaves a row behind.
    assert_eq!(m.propose(&b, &fact, blob, &links, 0), Err(Error::Missing));
    assert_eq!(m.read(fact.key(), 0), Err(Error::Missing));
    b.put(b"part").unwrap();
    assert_eq!(m.propose(&b, &fact, blob, &links, 0), Err(Error::Missing));
    assert_eq!(m.read(fact.key(), 0), Err(Error::Missing));
    m.save(&mut b, &run, b"run", &[], None, 0).unwrap();
    assert_eq!(m.propose(&b, &run, blob, &[], 0), Err(Error::Corrupt));
    m.propose(&b, &fact, blob, &links, 0).unwrap();
    let row = m.read(fact.key(), 0).unwrap();
    assert_eq!(row.status, Status::Proposed);
    assert_eq!(row.links, [run.key(), Key(Kind::Candidate, id)]);
    // A crash before the status can leave an ordinary saved row in another store.
    let mut old = factory();
    candidate(&mut old, &mut b, id, b"genome");
    old.save(&mut b, &run, b"run", &[], None, 0).unwrap();
    old.insert(&b, &fact, blob, &links, None, 0).unwrap();
    old.propose(&b, &fact, blob, &links, 0).unwrap();
    assert_eq!(old.read(fact.key(), 0).unwrap(), row);
    // Other content conflicts, other links do not replace the first ones.
    for other in [fossil(&[]), fossil(&[part, part])] {
        assert_eq!(m.propose(&b, &other, blob, &links, 0), Err(Error::Conflict));
    }
    assert_eq!(m.propose(&b, &fact, part, &links, 0), Err(Error::Conflict));
    m.propose(&b, &fact, blob, &[], 0).unwrap();
    assert_eq!(m.read(fact.key(), 0).unwrap(), row);
    // The part is named by the payload alone. It stays with the row.
    m.collect(&mut b, 0, 0).unwrap();
    m.collect(&mut b, 1, 0).unwrap();
    for data in [&b"part"[..], b"file", b"run", b"genome"] {
        assert_eq!(b.get(Sha256::digest(data)).as_deref(), Ok(data));
    }
    // A later status never moves back.
    for (from, to) in [
        (Status::Proposed, Status::Live),
        (Status::Live, Status::Retired),
    ] {
        m.status(&b, fact.key(), from, to, 1).unwrap();
        m.propose(&b, &fact, blob, &links, 1).unwrap();
        assert_eq!(m.read(fact.key(), 1).unwrap().status, to);
    }
}
pub fn retention<M: MetaStore + Progress>(factory: impl Fn() -> M) {
    let mut m = factory();
    let mut b = Memory::default();
    let h = Sha256::digest(b"input");
    let input = Fact::Input {
        input_hash: InputHash(h),
        row_hash: h,
        origin: "real".into(),
        day: "1".into(),
        niche: "n".into(),
        split: Split::Train,
    };
    let pain = Fact::Pain {
        pain_id: h,
        input_hash: InputHash(h),
    };
    let senses_hash = SensesHash(b.put(b"senses").unwrap());
    let call = Fact::Call {
        call_id: h,
        input_hash: InputHash(h),
        senses_hash,
        fossil_id: h,
    };
    for (f, data) in [(&input, &b"input"[..]), (&pain, b"pain"), (&call, b"call")] {
        assert!(m.save(&mut b, f, data, &[], None, 0).is_err());
        m.save(&mut b, f, data, &[], Some(5), 0).unwrap();
        assert!(m.read(f.key(), 4).is_ok());
        assert_eq!(m.read(f.key(), 5), Err(Error::Expired(h)));
    }
    candidate(&mut m, &mut b, h, b"bundle");
    let root = m
        .save(
            &mut b,
            &Fact::Fossil {
                fossil_id: h,
                cand_id: h,
                engine_signature: "sig".into(),
                blobs: vec![],
            },
            b"bundle",
            &[],
            None,
            0,
        )
        .unwrap();
    m.status(&b, root, Status::Saved, Status::Live, 0).unwrap();
    let late = Fact::Call {
        call_id: Sha256::digest(b"late"),
        input_hash: InputHash(h),
        senses_hash,
        fossil_id: h,
    };
    m.save(&mut b, &late, b"late", &[], Some(5), 0).unwrap();
    m.collect(&mut b, 6, 0).unwrap();
    assert_eq!(b.get(m.read(late.key(), 6).unwrap().blob).unwrap(), b"late");
    assert_eq!(m.read(input.key(), 6), Err(Error::Expired(h)));
    assert_eq!(b.get(h), Err(Error::Missing));
    assert_eq!(m.read(pain.key(), 6), Err(Error::Expired(h)));
    assert_eq!(b.get(m.read(call.key(), 6).unwrap().blob).unwrap(), b"call");
    m.status(&b, root, Status::Live, Status::Retired, 6)
        .unwrap();
    assert_eq!(m.read(call.key(), 6), Err(Error::Expired(h)));
}
pub fn units<M: MetaStore + Progress>(factory: impl Fn() -> M) {
    let mut m = factory();
    let mut b = Recording(Memory::default(), RefCell::default(), false);
    let rows = br#"[{"record":{"wins":2},"tags":{},"unit":"u"}]"#;
    let h = Sha256::digest(rows);
    let input = Fact::Input {
        input_hash: InputHash(h),
        row_hash: h,
        origin: "real".into(),
        day: "1".into(),
        niche: "n".into(),
        split: Split::Train,
    };
    m.save(&mut b, &input, rows, &[], Some(5), 0).unwrap();
    let mut links = vec![];
    m.save(
        &mut b,
        &Fact::Run {
            trace_hash: Sha256::digest(b"run"),
            run_key: RunKey(h),
            fuel: 1,
            result_kind: "ok".into(),
        },
        b"run",
        &[],
        None,
        0,
    )
    .unwrap();
    let output = Sha256::digest(b"run");
    let mut expected = vec![h, h, output, output];
    for data in [b"a", b"b"] {
        let r = Sha256::digest(data);
        b.put(data).unwrap();
        let (fact, bytes) = result_batch(output, SimId(r), SettingsHash(r), &[(r, data.to_vec())]);
        links.push(
            m.save(&mut b, &fact, &bytes, &[Key(Kind::Run, h)], None, 0)
                .unwrap(),
        );
        let blob = Sha256::digest(&bytes);
        expected.extend([r, blob]);
        expected.extend([r, blob]);
        for _ in 0..2 {
            assert_eq!(
                m.save_units(&mut b, rows, &[fact.key()], 0),
                Ok(Key(Kind::Units, h))
            );
            expected.extend([h, h]);
        }
    }
    let key = Key(Kind::Units, h);
    let row = m.read(key, 0).unwrap();
    assert_eq!(
        row.links
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        links.iter().copied().collect()
    );
    assert_eq!(row.kind, Kind::Units);
    assert_eq!(m.read(input.key(), 0).unwrap().kind, Kind::Input);
    assert_eq!(m.load_units(&b, h, 0).unwrap(), rows);
    expected.push(h);
    assert_eq!(*b.1.borrow(), expected);
    candidate(&mut m, &mut b, h, b"bundle");
    let root = m
        .save(
            &mut b,
            &Fact::Elite {
                elite_id: h,
                niche: "n".into(),
                season: h,
                rank: 1,
                cand_id: h,
            },
            b"elite",
            &[key],
            None,
            0,
        )
        .unwrap();
    m.status(&b, root, Status::Saved, Status::Current, 0)
        .unwrap();
    m.collect(&mut b, 6, 0).unwrap();
    assert_eq!(m.load_units(&b, h, 6).unwrap(), rows);
    for k in links {
        assert!(m.read(k, 6).is_ok());
    }
}
pub fn decisions<D: DecisionLog>(factory: impl Fn() -> D, mut q: impl JobQueue) {
    let h = Sha256::digest(b"s");
    let key = JobKey(Sha256::digest(b"job"));
    q.enqueue(h, key).unwrap();
    let mut records = vec![];
    for i in 0..3 {
        q.apply(h, key, i, 0, Action::Claim(2)).unwrap();
        let t = q.apply(h, key, i + 1, 0, Action::InfraError).unwrap();
        if i == 2 {
            assert_eq!(t.job.state, State::Failed);
        }
        let d = t.obligation.unwrap();
        assert_eq!((d.season, d.job), (h, key));
        records.push(d);
    }

    for reverse in [false, true] {
        let mut log = factory();
        let mut arrivals = records.clone();
        if reverse {
            arrivals.reverse()
        }
        for d in arrivals {
            log.append(&d).unwrap();
            log.append(&d).unwrap();
            let mut different = d.clone();
            different.kind = "other".into();
            assert_eq!(log.append(&different), Err(Error::Conflict));
            different = d.clone();
            different.result = Sha256::digest(b"other");
            assert_eq!(log.append(&different), Err(Error::Conflict));
        }
        assert_eq!(log.decisions(h).unwrap(), records);
    }
}

use sporo_core::season::{Progress, Stage};

pub fn close(m: &mut impl Progress, h: Sha256) {
    for pair in Stage::ALL.windows(2) {
        assert!(m.advance(h, pair[0], pair[1]).unwrap());
    }
}

pub fn candidate(
    m: &mut (impl MetaStore + Progress),
    b: &mut impl BlobStore,
    h: Sha256,
    data: &[u8],
) {
    planned(m, b, h, data);
    close(m, h);
}

fn planned(m: &mut impl MetaStore, b: &mut impl BlobStore, h: Sha256, data: &[u8]) {
    let blob = Sha256::digest(data);
    for f in [
        Fact::Plan {
            plan_hash: PlanHash(h),
            body_plan_hash: BodyPlanHash(blob),
            baseline_document_hash: blob,
            score_plan_hash: ScorePlanHash(blob),
        },
        Fact::Season {
            run_id: Sha256([0; 32]),
            season_id: h,
            season_no: 1,
            seed: "1".into(),
            plan_hash: PlanHash(h),
            inputset_hash: InputSetHash(blob),
            senses_hash: SensesHash(blob),
            organ_state_hash: StateHash(blob),
        },
        Fact::Genome {
            genome_hash: GenomeHash(h),
            genes: "g".into(),
        },
        Fact::Candidate {
            cand_id: h,
            genome_hash: GenomeHash(h),
            body_hash: BodyHash(blob),
            season: h,
            niche: "n".into(),
            parent_ids: vec![],
        },
    ] {
        m.save(b, &f, data, &[], None, 0).unwrap();
    }
}

/// AC-M1-17. A status change cannot edit the season fact.
pub fn progress(mut m: impl MetaStore + sporo_core::season::Progress) {
    let h = Sha256::digest(b"season");
    let mut b = Memory::default();
    planned(&mut m, &mut b, h, b"season");
    let row = m.read(Key(Kind::Season, h), 0).unwrap();
    for stage in Stage::ALL {
        assert_eq!(m.stage(h), Ok(stage));
        for next in Stage::ALL {
            if Some(next) != stage.next() {
                assert_eq!(m.advance(h, stage, next), Err(Error::InvalidTransition))
            }
        }
        if let Some(next) = stage.next() {
            assert_eq!(m.advance(h, stage, next), Ok(true));
            assert_eq!(m.advance(h, stage, next), Ok(false));
        }
    }
    assert_eq!(m.read(Key(Kind::Season, h), 0).unwrap(), row);
    let state = Sha256::digest(b"after");
    let after = Fact::After {
        season: h,
        state: StateHash(state),
    };
    assert_eq!(m.insert(&b, &after, h, &[], None, 0), Err(Error::Missing));
    let k = m.save(&mut b, &after, b"after", &[], None, 0).unwrap();
    assert_eq!(m.read(k, 0).unwrap().fact, after);
}
/// AC-M1-17. The reader has no split selector.
pub fn train(m: &impl sporo_core::season::TrainInputs, expected: &[InputHash]) {
    assert_eq!(m.train_hashes(0).unwrap(), expected);
}

/// AC-M1-17. A baseline job can be recreated after losing the queue.
pub fn grower(
    grower: &impl sporo_core::season::Grower,
    plan: &sporo_core::plan::Plan,
    document: &sporo_core::measure::Value,
) {
    let run = || {
        let seed = grower.seed(plan, document).unwrap();
        let growth = grower.grow(plan, document, &seed.genome).unwrap();
        assert!(growth.fuel > 0);
        (
            grower.template(),
            grower.settings().hash(),
            seed.genome.hash(),
            seed.bounds,
            growth.output.unwrap(),
            growth.trace,
            growth.fuel,
        )
    };
    assert_eq!(run(), run());
}

/// AC-M1-17, AC-M1-35. A session must match the frozen identity and preserve unit order.
pub fn simulator<S: sporo_core::season::Simulator>(
    sim: &S,
    baseline: &sporo_core::measure::Value,
    case: &sporo_core::input::Case,
) where
    S::Error: std::fmt::Debug,
{
    use sporo_core::season::Session;
    let mut id = sim.identity(baseline, &case.case).unwrap();
    let mut session = sim.start(baseline, &case.case, &id).unwrap();
    let cases = std::slice::from_ref(case);
    let results = session.simulate(cases).unwrap();
    assert_eq!(results.len(), 1);
    let units = session.summarize(cases, &results).unwrap();
    assert_eq!(
        sporo_core::wire::json!(units),
        sporo_core::wire::json!(case.units)
    );
    session.finish().unwrap();
    id.simulator.push(0);
    assert!(sim.start(baseline, &case.case, &id).is_err());
}

/// AC-M1-12, AC-M1-17. All blobs precede publication, including on retry.
pub fn batches<M: MetaStore + Progress>(factory: impl Fn() -> M) {
    for keep_first in [true, false] {
        overlapping_batches(factory(), keep_first);
    }
}

fn overlapping_batches<M: MetaStore + Progress>(mut m: M, keep_first: bool) {
    let mut b = Recording(Memory::default(), RefCell::default(), false);
    let output = b.put(b"run").unwrap();
    let run = Fact::Run {
        run_key: RunKey(output),
        trace_hash: output,
        fuel: 1,
        result_kind: "ok".into(),
    };
    m.insert(&b, &run, output, &[], None, 0).unwrap();
    let links = [run.key()];
    let sim = SimId(b.put(b"sim").unwrap());
    let settings = SettingsHash(b.put(b"settings").unwrap());
    let cases = [b"one", b"two", b"new"].map(|c| b.put(c).unwrap());
    let results = |m: &M, b: &Recording<Memory>| m.results(b, output, sim, settings, &cases);
    let pack = |items: &[(usize, u8)]| {
        result_batch(
            output,
            sim,
            settings,
            &items
                .iter()
                .map(|&(i, v)| (cases[i], vec![v]))
                .collect::<Vec<_>>(),
        )
    };
    let first = pack(&[(0, 1), (1, 2)]);
    let shared: &[&[u8]] = &[b"sim", b"settings"];
    b.1.take();
    m.save_batch(&mut b, &[], &[b"unused"], &links, 0).unwrap();
    assert!(b.1.take().is_empty());
    b.2 = true;
    assert!(
        m.save_batch(&mut b, std::slice::from_ref(&first), shared, &links, 0)
            .is_err()
    );
    assert_eq!(results(&m, &b).unwrap(), [None, None, None]);
    assert_eq!(m.read(first.0.key(), 0), Err(Error::Missing));
    b.2 = false;
    for _ in 0..2 {
        b.1.take();
        m.save_batch(&mut b, std::slice::from_ref(&first), shared, &links, 0)
            .unwrap();
        let trace = b.1.take();
        let blob = Sha256::digest(&first.1);
        assert_eq!(trace[..3], [blob, sim.0, settings.0]);
        let mut checked = trace[3..].to_vec();
        let mut expected = vec![blob, sim.0, settings.0, cases[0], cases[1]];
        expected.sort();
        checked.sort();
        assert_eq!(checked, expected);
        assert_eq!(m.read(first.0.key(), 0).unwrap().blob, blob);
    }
    let snapshot = results(&m, &b).unwrap();
    let original = m.read(first.0.key(), 0).unwrap();
    let fresh = pack(&[(2, 3)]);
    for change in [None, Some(cases[1]), Some(Sha256::digest(b"unknown"))] {
        let mut conflict = first.clone();
        if let Some(changed) = change {
            let Fact::Result { cases, .. } = &mut conflict.0 else {
                unreachable!()
            };
            cases[0] = changed;
        } else {
            conflict.1.push(0);
        }
        assert_eq!(
            m.save_batch(&mut b, &[fresh.clone(), conflict], &[], &links, 0),
            Err(Error::Conflict)
        );
        assert_eq!(m.read(fresh.0.key(), 0), Err(Error::Missing));
        assert_eq!(m.read(first.0.key(), 0).unwrap(), original);
        assert_eq!(results(&m, &b).unwrap(), snapshot);
    }
    for conflict in [
        pack(&[(2, 3), (2, 4)]),
        pack(&[(2, 3), (0, 4)]),
        pack(&[(0, 4), (1, 2)]),
    ] {
        assert_eq!(
            m.save_batch(&mut b, &[conflict], shared, &links, 0),
            Err(Error::Conflict)
        );
        assert_eq!(results(&m, &b).unwrap(), snapshot);
    }
    let second = pack(&[(2, 3), (1, 2), (1, 2)]);
    for _ in 0..2 {
        m.save_batch(&mut b, std::slice::from_ref(&second), shared, &links, 0)
            .unwrap();
        assert_eq!(
            results(&m, &b)
                .unwrap()
                .into_iter()
                .map(|r| r.unwrap().bytes)
                .collect::<Vec<_>>(),
            [vec![1], vec![2], vec![3]]
        );
    }

    // The same cases under another simulator are other results, not a conflict (R-STO-07).
    let other = SimId(b.put(b"other sim").unwrap());
    let row = result_batch(output, other, settings, &[(cases[0], vec![9])]);
    m.save_batch(&mut b, &[row], shared, &links, 0).unwrap();
    let found = m.results(&b, output, other, settings, &cases).unwrap();
    assert_eq!(found[0].as_ref().unwrap().bytes, [9]);
    assert_eq!(found[1..], [None, None]);
    assert_eq!(results(&m, &b).unwrap()[0].as_ref().unwrap().bytes, [1]);

    // AC-M1-13. Either surviving batch must still serve the overlap.
    let (keep, drop, missing) = if keep_first {
        (&first, &second, 2)
    } else {
        (&second, &first, 0)
    };
    let unit = m.save_units(&mut b, b"[]", &[keep.0.key()], 0).unwrap();
    let h = unit.1;
    candidate(&mut m, &mut b, h, b"bundle");
    let root = m
        .save(
            &mut b,
            &Fact::Elite {
                elite_id: h,
                niche: "n".into(),
                season: h,
                rank: 1,
                cand_id: h,
            },
            b"elite",
            &[unit],
            None,
            0,
        )
        .unwrap();
    m.status(&b, root, Status::Saved, Status::Current, 0)
        .unwrap();
    m.collect(&mut b, 1, 0).unwrap();
    assert_eq!(m.read(drop.0.key(), 1), Err(Error::Missing));
    let found = results(&m, &b).unwrap();
    assert_eq!(found[missing], None);
    assert_eq!(found[1].as_ref().unwrap().batch, keep.0.key());
    assert_eq!(found[1].as_ref().unwrap().bytes, [2]);
    m.status(&b, root, Status::Current, Status::Retired, 1)
        .unwrap();
    m.collect(&mut b, 2, 0).unwrap();
    assert!(results(&m, &b).unwrap().iter().all(Option::is_none));
}
