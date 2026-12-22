use super::*;
/// AC-M1-12, AC-M1-35
#[test]
fn unit_records_round_trip_by_hash() {
    sporo_conformance::units(|| Sqlite::memory().unwrap());
}

/// AC-M1-12, AC-M1-13
#[test]
fn blob_before_row_first_write_expiry_and_sweep() {
    sporo_conformance::metadata(|| Sqlite::memory().unwrap());
}

/// AC-M1-36
#[test]
fn layout_round_trip_and_unknown_version() {
    let old = Connection::open_in_memory().unwrap();
    old.execute_batch("CREATE TABLE layout(version INTEGER); INSERT INTO layout VALUES(1);")
        .unwrap();
    assert!(matches!(Sqlite::connect(old), Err(Error::UnknownLayout(1))));
    let factory = || Sqlite::memory().unwrap();

    let store = Sqlite::connect(factory().0).unwrap();
    assert_eq!(store.layout(), Ok(Layout::V2));
    store.0.execute("UPDATE layout SET version=42", []).unwrap();
    assert!(matches!(
        Sqlite::connect(store.0),
        Err(Error::UnknownLayout(42))
    ));
}

/// AC-M1-36
#[test]
fn ambiguous_layout() {
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch("CREATE TABLE layout(version INTEGER); INSERT INTO layout VALUES(1),(42);")
        .unwrap();
    assert!(Sqlite::connect(c).is_err());
}

use sporo_conformance::Memory;
use sporo_core::hash::*;

/// AC-M1-13
#[test]
fn live_call_retention() {
    sporo_conformance::retention(|| Sqlite::memory().unwrap());
}

/// AC-M1-12
#[test]
fn required_fields_and_immutable_projections() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"k");
    let run = Fact::Run {
        run_key: RunKey(h),
        trace_hash: Sha256::digest(b"out"),
        fuel: 12,
        result_kind: "ok".into(),
    };
    m.save(&mut b, &run, b"out", &[], None, 0).unwrap();
    let (result, bytes) = result(b"out", b.put(b"k").unwrap());
    m.save(&mut b, &result, &bytes, &[run.key()], None, 0)
        .unwrap();
    let ok: bool =
        m.0.query_row(
            "SELECT run_key=?1 AND runs.output_hash=?2 AND fuel=12 AND result_kind='ok'
         AND g.output_hash=?2 AND simulator_id=?1 AND settings_hash=?1 AND case_hash=?3 AND position=0
         FROM runs CROSS JOIN results r JOIN result_groups g ON g.id=r.group_id
         JOIN result_index i ON i.group_id=g.id AND i.batch=r.fact",
            params![
                h.to_string(),
                Sha256::digest(b"out").to_string(),
                h.0.as_slice()
            ],
            |r| r.get(0),
        )
        .unwrap();
    assert!(ok);
    for sql in [
        "UPDATE facts SET blob_hash='bad'",
        "UPDATE results SET group_id=2",
        "UPDATE result_groups SET settings_hash='bad'",
        "INSERT OR REPLACE INTO result_groups SELECT 2,output_hash,simulator_id,settings_hash FROM result_groups",
        "INSERT OR REPLACE INTO runs SELECT fact,run_key,output_hash,500,result_kind,trace_hash FROM runs",
        "UPDATE runs SET fuel=1",
        "DELETE FROM results",
        "INSERT INTO layout VALUES(2,42)",
    ] {
        assert_eq!(
            m.0.execute(sql, []).unwrap_err().sqlite_error_code(),
            Some(rusqlite::ErrorCode::ConstraintViolation)
        );
    }
}

/// AC-M1-12
#[test]
fn immutable_summary_sources() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let mut batch = |data: &[u8]| {
        let h = b.put(data).unwrap();
        let producer = m.save(&mut b, &run(h, data), data, &[], None, 0).unwrap();
        let (fact, bytes) = result(data, h);
        m.save(&mut b, &fact, &bytes, &[producer], None, 0).unwrap()
    };
    let a = batch(b"a");
    let z = batch(b"z");
    for set in [vec![a], vec![z], vec![a, z], vec![z, a]] {
        m.save_units(&mut b, b"[]", &set, 0).unwrap();
    }
    assert_eq!(
        m.0.query_row("SELECT count(*) FROM unit_sources", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        3
    );
}

struct InterruptedRemoval {
    inner: Memory,
    after_unlink: bool,
}
impl BlobStore for InterruptedRemoval {
    fn put(&mut self, d: &[u8]) -> Result<Sha256> {
        self.inner.put(d)
    }
    fn get(&self, h: Sha256) -> Result<Vec<u8>> {
        self.inner.get(h)
    }
    fn list(&self) -> Result<Vec<Sha256>> {
        self.inner.list()
    }
    fn remove(&mut self, h: Sha256) -> Result<()> {
        if self.after_unlink {
            self.inner.remove(h)?;
        }
        Err(Error::Backend("interrupted collection".into()))
    }
}

/// AC-M1-13, AC-M1-36
#[test]
fn publication_during_sweep_and_restart() {
    let path = std::env::temp_dir().join(format!("sporo-gc-{}.sqlite", std::process::id()));
    let mut m = Sqlite::open(&path).unwrap();
    let mut inner = Memory::default();
    let h = Sha256::digest(b"id");
    sporo_conformance::candidate(&mut m, &mut inner, h, b"root");
    let root = m
        .save(
            &mut inner,
            &Fact::Fossil {
                fossil_id: h,
                cand_id: h,
                engine_signature: "s".into(),
                blobs: vec![],
            },
            b"root",
            &[],
            None,
            0,
        )
        .unwrap();
    let orphan = inner.put(b"orphan").unwrap();
    m.collect(&mut inner, 0, 3).unwrap();
    drop(m);
    let mut collector = Sqlite::open(&path).unwrap();
    let publisher = Sqlite::open(&path).unwrap();
    PUBLICATION.with(|slot| slot.replace(Some((publisher, root))));
    let mut b = inner;
    collector.collect(&mut b, 4, 3).unwrap();
    assert_eq!(b.get(orphan), Err(Error::Missing));
    assert_eq!(
        b.get(collector.read(root, 4).unwrap().blob).unwrap(),
        b"root"
    );
    collector
        .status(&b, root, Status::Proposed, Status::Retired, 4)
        .unwrap();
    collector.collect(&mut b, 5, 3).unwrap();
    assert!(collector.read(root, 5).is_ok());
    collector.collect(&mut b, 8, 3).unwrap();
    assert_eq!(collector.read(root, 8), Err(Error::Missing));
    drop(collector);
    PUBLICATION.with(|slot| assert!(slot.borrow().is_none()));
    std::fs::remove_file(path).unwrap();
}

/// AC-M1-12. Equal worker coordinates use the decision hash as the final tie-break.
#[test]
fn logical_replay_order() {
    let mut m = Sqlite::memory().unwrap();
    let h = Sha256([0; 32]);
    for (id, job, attempt, seq) in [
        (5, 2, 1, 0),
        (4, 1, 2, 0),
        (3, 1, 1, 1),
        (2, 1, 1, 0),
        (1, 1, 1, 0),
    ] {
        m.append(&Decision {
            id: Sha256([id; 32]),
            season: h,
            job: JobKey(Sha256([job; 32])),
            attempt,
            seq,
            kind: "retry".into(),
            result: h,
        })
        .unwrap();
    }
    assert_eq!(
        m.decisions(h)
            .unwrap()
            .iter()
            .map(|d| d.id.0[0])
            .collect::<Vec<_>>(),
        [1, 2, 3, 4, 5]
    );
}

/// AC-M1-13. Immediate collection must recheck even without an orphan marker.
#[test]
fn publication_after_snapshot() {
    let path = std::env::temp_dir().join(format!("sporo-publish-{}.sqlite", std::process::id()));
    let mut writer = Sqlite::open(&path).unwrap();
    let mut collector = Sqlite::open(&path).unwrap();
    let mut inner = Memory::default();
    let h = Sha256::digest(b"id");
    sporo_conformance::candidate(&mut writer, &mut inner, h, b"bundle");
    let root = writer
        .save(
            &mut inner,
            &Fact::Fossil {
                fossil_id: h,
                cand_id: h,
                engine_signature: "s".into(),
                blobs: vec![],
            },
            b"bundle",
            &[],
            None,
            0,
        )
        .unwrap();
    PUBLICATION.with(|slot| slot.replace(Some((writer, root))));
    let mut b = inner;
    collector.collect(&mut b, 0, 0).unwrap();
    assert_eq!(
        b.get(collector.read(root, 0).unwrap().blob).unwrap(),
        b"bundle"
    );
    drop(collector);
    PUBLICATION.with(|slot| assert!(slot.borrow().is_none()));
    std::fs::remove_file(path).unwrap();
}

fn run(h: Sha256, output: &[u8]) -> Fact {
    Fact::Run {
        trace_hash: Sha256::digest(output),
        run_key: RunKey(h),
        fuel: 12,
        result_kind: "ok".into(),
    }
}

/// AC-M1-12
#[test]
fn interrupted_removal() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let k = m
        .save(&mut b, &run(Sha256::digest(b"x"), b"x"), b"x", &[], None, 0)
        .unwrap();
    let mut b = InterruptedRemoval {
        inner: b,
        after_unlink: true,
    };
    assert!(m.collect(&mut b, 0, 0).is_err());
    assert_eq!(m.read(k, 1), Err(Error::Missing));
    assert_eq!(b.get(k.1), Err(Error::Missing));
    m.collect(&mut b, 1, 0).unwrap();
}

/// AC-M1-13
#[test]
fn collected_dependency() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"x");
    let k = m.save(&mut b, &run(h, b"x"), b"x", &[], None, 0).unwrap();
    m.collect(&mut b, 0, 3).unwrap();
    let case_hash = b.put(b"case").unwrap();
    let simulator_id = SimId(b.put(b"simulator").unwrap());
    let settings_hash = SettingsHash(b.put(b"settings").unwrap());
    let (r, bytes) = result_batch(
        h,
        simulator_id,
        settings_hash,
        &[(case_hash, b"result".to_vec())],
    );
    m.save(&mut b, &r, &bytes, &[k], None, 0).unwrap();
    sporo_conformance::candidate(&mut m, &mut b, h, b"f");
    let root = m
        .save(
            &mut b,
            &Fact::Fossil {
                fossil_id: h,
                cand_id: h,
                engine_signature: "s".into(),
                blobs: vec![],
            },
            b"f",
            &[k, r.key()],
            None,
            0,
        )
        .unwrap();
    m.collect(&mut b, 3, 3).unwrap();
    assert_eq!(
        m.status(&b, root, Status::Saved, Status::Proposed, 3),
        Err(Error::Missing)
    );
}

/// AC-M1-13
#[test]
fn expired_grace() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"x");
    m.save(
        &mut b,
        &Fact::Input {
            input_hash: InputHash(h),
            row_hash: h,
            origin: "real".into(),
            day: "1".into(),
            niche: "n".into(),
            split: Split::Train,
        },
        b"x",
        &[],
        Some(5),
        0,
    )
    .unwrap();
    let k = m
        .save(
            &mut b,
            &Fact::Pain {
                pain_id: h,
                input_hash: InputHash(h),
            },
            b"private details",
            &[],
            Some(5),
            0,
        )
        .unwrap();
    m.status(&b, k, Status::Saved, Status::Confirmed, 0)
        .unwrap();
    m.collect(&mut b, 5, 3).unwrap();
    m.save(&mut b, &run(h, b"x"), b"x", &[], None, 5).unwrap();
    m.collect(&mut b, 8, 3).unwrap();
    assert_eq!(
        b.get(Sha256::digest(b"private details")),
        Err(Error::Missing)
    );
    assert_eq!(m.read(k, 8), Err(Error::Expired(h)));
    let (details, payload): (String, Vec<u8>) =
        m.0.query_row(
            "SELECT details_hash,payload FROM pains JOIN facts ON facts.id=pains.fact",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(details, Sha256::digest(b"private details").to_string());
    let reference = Fact::Pain {
        pain_id: h,
        input_hash: InputHash(h),
    };
    assert_eq!(payload, serde_json::to_vec(&reference).unwrap());
}

/// AC-M1-13
#[test]
fn collectible_details() {
    let m = Sqlite::memory().unwrap();
    for column in ["author", "content"] {
        assert!(m.0.prepare(&format!("SELECT {column} FROM pains")).is_err());
    }
}

/// AC-M1-13
#[test]
fn season_edges() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"x");
    sporo_conformance::candidate(&mut m, &mut b, h, b"candidate");
    let candidate = m.read(Key(Kind::Candidate, h), 0).unwrap();
    assert!(candidate.links.contains(&Key(Kind::Season, h)));

    // A returning elite can have a different season from its original candidate.
    let season = Sha256::digest(b"next");
    b.put(b"x").unwrap();
    let plan = Fact::Plan {
        plan_hash: PlanHash(season),
        body_plan_hash: BodyPlanHash(h),
        baseline_document_hash: h,
        score_plan_hash: ScorePlanHash(h),
    };
    let round = Fact::Season {
        run_id: Sha256([0; 32]),
        season_id: season,
        season_no: 2,
        seed: "2".into(),
        plan_hash: PlanHash(season),
        inputset_hash: InputSetHash(h),
        senses_hash: SensesHash(Sha256::digest(b"season")),
        organ_state_hash: StateHash(Sha256::digest(b"season")),
    };
    let elite = Fact::Elite {
        elite_id: h,
        niche: "n".into(),
        season,
        rank: 1,
        cand_id: h,
    };
    m.save(&mut b, &plan, b"plan", &[], None, 0).unwrap();
    m.save(&mut b, &round, b"season", &[], None, 0).unwrap();
    sporo_conformance::close(&mut m, season);
    m.save(&mut b, &elite, b"elite", &[], None, 0).unwrap();
    assert!(m.read(elite.key(), 0).unwrap().links.contains(&round.key()));
    m.status(&b, elite.key(), Status::Saved, Status::Current, 0)
        .unwrap();
    m.collect(&mut b, 0, 0).unwrap();
    for (f, bytes) in [(round, &b"season"[..]), (plan, b"plan")] {
        assert_eq!(b.get(m.read(f.key(), 0).unwrap().blob).unwrap(), bytes);
    }
}

/// AC-M1-12
#[test]
fn result_provenance() {
    for order in [[b"a", b"b"], [b"b", b"a"]] {
        let mut m = Sqlite::memory().unwrap();
        let mut b = Memory::default();
        let (result, bytes) = result(b"same output", b.put(b"context").unwrap());
        for data in order {
            let r = m
                .save(
                    &mut b,
                    &run(Sha256::digest(data), b"same output"),
                    b"same output",
                    &[],
                    None,
                    0,
                )
                .unwrap();
            m.save(&mut b, &result, &bytes, &[r], None, 0).unwrap();
        }
        let mut expected = [b"a", b"b"].map(|d| Sha256::digest(d).to_string());
        expected.sort();
        let mut stmt =
            m.0.prepare("SELECT run_key FROM result_runs ORDER BY run_key")
                .unwrap();
        let history = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(history, expected);
        assert!(m.read(result.key(), 0).unwrap().links.is_empty());
    }
}

thread_local! {
    static PUBLICATION: std::cell::RefCell<Option<(Sqlite, Key)>> = const { std::cell::RefCell::new(None) };
}
pub(super) fn after_snapshot(b: &dyn BlobStore, now: i64) {
    PUBLICATION.with(|slot| {
        if let Some((mut writer, key)) = slot.take() {
            writer
                .status(b, key, Status::Saved, Status::Proposed, now)
                .unwrap();
        }
    });
}

/// AC-M1-13
#[test]
fn retry_after_marker() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = InterruptedRemoval {
        inner: Memory::default(),
        after_unlink: false,
    };
    let h = b.put(b"x").unwrap();
    m.collect(&mut b, 0, 3).unwrap();
    assert!(m.collect(&mut b, 3, 3).is_err());
    m.collect(&mut b.inner, 4, 3).unwrap();
    assert_eq!(b.get(h), Err(Error::Missing));
}

/// AC-M1-13. A new copy must not inherit the timer left by an interrupted unlink.
#[test]
fn restored_run_gets_a_new_grace_period() {
    let path = std::env::temp_dir().join(format!("sporo-restore-{}.db", std::process::id()));
    let mut m = Sqlite::open(&path).unwrap();
    let mut b = InterruptedRemoval {
        inner: Memory::default(),
        after_unlink: true,
    };
    let r = run(Sha256::digest(b"run"), b"out");
    m.save(&mut b, &r, b"out", &[], None, 0).unwrap();
    m.collect(&mut b, 0, 3).unwrap();
    assert!(m.collect(&mut b, 3, 3).is_err());
    drop(m);
    let mut m = Sqlite::open(&path).unwrap();
    m.save(&mut b.inner, &r, b"out", &[], None, 4).unwrap();
    m.collect(&mut b.inner, 4, 3).unwrap();
    assert_eq!(m.read(r.key(), 4).unwrap().fact, r);
    m.collect(&mut b.inner, 7, 3).unwrap();
    assert_eq!(m.read(r.key(), 7), Err(Error::Missing));
    drop(m);
    std::fs::remove_file(path).unwrap();
}

/// AC-M1-13. Inserting the same collected root cannot bypass publication checks.
#[test]
fn restored_root_requires_its_dependencies() {
    let mut m = Sqlite::memory().unwrap();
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
    m.save(&mut b, &input, b"input", &[], Some(5), 0).unwrap();
    m.save(&mut b, &pain, b"details", &[], Some(5), 0).unwrap();
    m.status(&b, pain.key(), Status::Saved, Status::Confirmed, 0)
        .unwrap();
    m.collect(&mut b, 5, 0).unwrap();
    assert_eq!(
        m.save(&mut b, &pain, b"details", &[], Some(5), 5),
        Err(Error::Missing)
    );
    assert_eq!(m.read(pain.key(), 6), Err(Error::Expired(h)));
}

fn season(h: Sha256, senses: Sha256, state: Sha256) -> Fact {
    Fact::Season {
        run_id: Sha256([0; 32]),
        season_id: h,
        season_no: 1,
        seed: "1".into(),
        plan_hash: PlanHash(h),
        inputset_hash: InputSetHash(h),
        senses_hash: SensesHash(senses),
        organ_state_hash: StateHash(state),
    }
}

/// AC-M1-12, AC-M1-13
#[test]
fn pinned_season_retains_verified_blobs() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"plan");
    let plan = Fact::Plan {
        plan_hash: PlanHash(h),
        body_plan_hash: BodyPlanHash(h),
        baseline_document_hash: h,
        score_plan_hash: ScorePlanHash(h),
    };
    m.save(&mut b, &plan, b"plan", &[], None, 0).unwrap();
    let s = season(h, Sha256::digest(b"senses"), Sha256::digest(b"state"));
    assert_eq!(
        m.save(&mut b, &s, b"season", &[], None, 0),
        Err(Error::Missing)
    );
    let senses = b.put(b"senses").unwrap();
    assert_eq!(
        m.save(&mut b, &s, b"season", &[], None, 0),
        Err(Error::Missing)
    );
    let state = b.put(b"state").unwrap();
    let k = m.save(&mut b, &s, b"season", &[], None, 0).unwrap();
    sporo_conformance::close(&mut m, k.1);
    m.status(&b, k, Status::Saved, Status::Pinned, 0).unwrap();
    m.collect(&mut b, 0, 0).unwrap();
    assert_eq!(b.get(senses).unwrap(), b"senses");
    assert_eq!(b.get(state).unwrap(), b"state");
    m.status(&b, k, Status::Pinned, Status::Retired, 1).unwrap();
    m.collect(&mut b, 1, 0).unwrap();
    assert_eq!(b.get(senses), Err(Error::Missing));
    assert_eq!(b.get(state), Err(Error::Missing));
}

/// AC-M1-12, AC-M1-13
#[test]
fn restored_result_verifies_new_producer_and_preserves_history() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = b.put(b"result").unwrap();
    let (r, bytes) = result(b"output", h);
    let a = m
        .save(
            &mut b,
            &run(Sha256::digest(b"a"), b"output"),
            b"output",
            &[],
            None,
            0,
        )
        .unwrap();
    m.save(&mut b, &r, &bytes, &[a], None, 0).unwrap();
    m.collect(&mut b, 0, 0).unwrap();
    b.put(b"result").unwrap();
    let producer = run(Sha256::digest(b"b"), b"output");
    let current = producer.key();
    assert_eq!(
        m.save(&mut b, &r, &bytes, &[current], None, 0),
        Err(Error::Missing)
    );
    sporo_conformance::candidate(&mut m, &mut b, h, b"bundle");
    let fossil = Fact::Fossil {
        fossil_id: h,
        cand_id: h,
        engine_signature: "s".into(),
        blobs: vec![],
    };
    let root = m
        .save(&mut b, &fossil, b"bundle", &[r.key()], None, 0)
        .unwrap();
    assert_eq!(
        m.status(&b, root, Status::Saved, Status::Proposed, 0),
        Err(Error::Missing)
    );
    m.save(&mut b, &producer, b"output", &[], None, 0).unwrap();
    m.save(&mut b, &r, &bytes, &[current], None, 0).unwrap();
    m.status(&b, root, Status::Saved, Status::Proposed, 0)
        .unwrap();
    m.collect(&mut b, 1, 0).unwrap();
    assert!(m.read(r.key(), 1).unwrap().links.is_empty());
    assert_eq!(m.read(a, 1), Err(Error::Missing));
    assert_eq!(m.read(current, 1), Err(Error::Missing));
    let n: i64 =
        m.0.query_row("SELECT count(*) FROM result_runs", [], |r| r.get(0))
            .unwrap();
    assert_eq!(n, 2);
}

/// AC-M1-12
#[test]
fn default_connection_cannot_replace_immutable_rows() {
    let path = std::env::temp_dir().join(format!("sporo-replace-{}.db", std::process::id()));
    let mut m = Sqlite::open(&path).unwrap();
    let mut b = Memory::default();
    m.save(
        &mut b,
        &run(Sha256::digest(b"r"), b"out"),
        b"out",
        &[],
        None,
        0,
    )
    .unwrap();
    let other = Connection::open(&path).unwrap();
    let attempts = [
        "INSERT OR REPLACE INTO runs SELECT fact,run_key,output_hash,500,result_kind,trace_hash FROM runs",
        "INSERT OR REPLACE INTO facts(kind,digest,blob_hash,payload,status)
         SELECT kind,digest,blob_hash,payload,1 FROM facts",
    ]
    .map(|sql| other.execute(sql, []));
    drop(other);
    drop(m);
    std::fs::remove_file(path).unwrap();
    for result in attempts {
        assert_eq!(
            result.unwrap_err().sqlite_error_code(),
            Some(rusqlite::ErrorCode::ConstraintViolation)
        );
    }
}

/// AC-M1-13
#[test]
fn reject_expiring_fossil() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"f");
    let f = Fact::Fossil {
        fossil_id: h,
        cand_id: h,
        engine_signature: "s".into(),
        blobs: vec![],
    };
    assert_eq!(
        m.save(&mut b, &f, b"f", &[], Some(5), 0),
        Err(Error::Corrupt)
    );
    assert_eq!(m.read(f.key(), 5), Err(Error::Missing));
}

/// AC-M1-35
#[test]
fn candidate_parents_reject_paths_and_keep_ancestry() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"parent");
    sporo_conformance::candidate(&mut m, &mut b, h, b"parent");
    let mut child = m.read(Key(Kind::Candidate, h), 0).unwrap().fact;
    let mut bad = serde_json::to_value(&child).unwrap();
    bad["Candidate"]["parent_ids"] = serde_json::json!("../latest");
    assert!(serde_json::from_value::<Fact>(bad.clone()).is_err());
    bad["Candidate"]["parent_ids"] = serde_json::json!(["../latest"]);
    assert!(serde_json::from_value::<Fact>(bad).is_err());
    let id = Sha256::digest(b"child");
    if let Fact::Candidate {
        cand_id,
        parent_ids,
        ..
    } = &mut child
    {
        *cand_id = id;
        *parent_ids = vec![h];
    }
    let k = m.save(&mut b, &child, b"child", &[], None, 0).unwrap();
    assert!(
        m.read(k, 0)
            .unwrap()
            .links
            .contains(&Key(Kind::Candidate, h))
    );
    let fossil = Fact::Fossil {
        fossil_id: id,
        cand_id: id,
        engine_signature: "s".into(),
        blobs: vec![],
    };
    let root = m.save(&mut b, &fossil, b"f", &[], None, 0).unwrap();
    m.status(&b, root, Status::Saved, Status::Proposed, 0)
        .unwrap();
    m.collect(&mut b, 0, 0).unwrap();
    assert!(m.read(Key(Kind::Candidate, h), 0).is_ok());
}

/// AC-M1-12, R-STO-06
#[test]
fn input_split_is_closed() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"x");
    m.save(&mut b, &run(h, b"x"), b"x", &[], None, 0).unwrap();
    assert!(serde_json::from_str::<Split>(r#""trian""#).is_err());
    for (split, data) in [
        (Split::Train, &b"train"[..]),
        (Split::Promotion, b"promotion"),
    ] {
        let promotion = split == Split::Promotion;
        let input = Fact::Input {
            input_hash: InputHash(Sha256::digest(data)),
            row_hash: Sha256::digest(data),
            origin: "real".into(),
            day: "1".into(),
            niche: "n".into(),
            split,
        };
        // INV-2, D-79. A generic write would put the promotion row in the shared store.
        if promotion {
            assert_eq!(
                m.save(&mut b, &input, data, &[], Some(5), 0),
                Err(Error::Corrupt)
            );
            assert_eq!(b.get(Sha256::digest(data)), Err(Error::Missing));
            continue;
        }
        let key = m.save(&mut b, &input, data, &[], Some(5), 0).unwrap();
        assert_eq!(m.read(key, 0).unwrap().fact, input);
    }
    let sql = "INSERT INTO inputs VALUES(1,'h','real','1','n','trian')";
    assert_eq!(
        m.0.execute(sql, []).unwrap_err().sqlite_error_code(),
        Some(rusqlite::ErrorCode::ConstraintViolation)
    );
}

fn result(output: &[u8], context: Sha256) -> (Fact, Vec<u8>) {
    result_batch(
        Sha256::digest(output),
        SimId(context),
        SettingsHash(context),
        &[(context, b"result".to_vec())],
    )
}

fn fossil(m: &mut Sqlite, b: &mut Memory, links: &[Key]) -> Key {
    let h = Sha256::digest(b"bundle");
    sporo_conformance::candidate(m, b, h, b"bundle");
    m.save(
        b,
        &Fact::Fossil {
            fossil_id: h,
            cand_id: h,
            engine_signature: "s".into(),
            blobs: vec![],
        },
        b"bundle",
        links,
        None,
        0,
    )
    .unwrap()
}

fn saved_call(m: &mut Sqlite, b: &mut Memory, input_expiry: i64) -> (Key, Fact) {
    let input_hash = save_input(m, b, input_expiry);
    m.collect(b, 0, 3).unwrap();
    call_fixture(m, b, input_hash)
}

fn save_input(m: &mut Sqlite, b: &mut Memory, expiry: i64) -> InputHash {
    let input = b.put(b"input").unwrap();
    let input_hash = InputHash(input);
    m.save(
        b,
        &Fact::Input {
            input_hash,
            row_hash: input,
            origin: "real".into(),
            day: "1".into(),
            niche: "n".into(),
            split: Split::Train,
        },
        b"input",
        &[],
        Some(expiry),
        0,
    )
    .unwrap();
    input_hash
}

fn call_fixture(m: &mut Sqlite, b: &mut Memory, input_hash: InputHash) -> (Key, Fact) {
    let root = fossil(m, b, &[]);
    (
        root,
        Fact::Call {
            call_id: Sha256::digest(b"call"),
            input_hash,
            senses_hash: SensesHash(b.put(b"senses").unwrap()),
            fossil_id: root.1,
        },
    )
}

fn assert_blob_reference(m: &Sqlite, key: Key, hash: Sha256) {
    let found: bool = m.0.query_row(
        "SELECT EXISTS(SELECT 1 FROM blob_references JOIN facts ON fact=id WHERE kind=? AND digest=? AND hash=?)",
        params![key.0 as u8,key.1.to_string(),hash.to_string()],|r|r.get(0),
    ).unwrap();
    assert!(found);
}

/// AC-M1-13
#[test]
fn regression_pinned_input_set() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"manifest");
    let plan_hash = Sha256::digest(b"plan");
    let plan = Fact::Plan {
        plan_hash: PlanHash(plan_hash),
        body_plan_hash: BodyPlanHash(plan_hash),
        baseline_document_hash: plan_hash,
        score_plan_hash: ScorePlanHash(plan_hash),
    };
    m.save(&mut b, &plan, b"plan", &[], None, 0).unwrap();
    let state = b.put(b"state").unwrap();
    let mut frozen = season(plan_hash, state, state);
    if let Fact::Season { inputset_hash, .. } = &mut frozen {
        *inputset_hash = InputSetHash(h);
    }
    assert_eq!(
        m.save(&mut b, &frozen, b"season", &[], None, 0),
        Err(Error::Missing)
    );
    assert_eq!(m.read(frozen.key(), 0), Err(Error::Missing));
    b.put(b"manifest").unwrap();
    let key = m.save(&mut b, &frozen, b"season", &[], None, 0).unwrap();
    assert_blob_reference(&m, key, h);
    sporo_conformance::close(&mut m, key.1);
    m.status(&b, key, Status::Saved, Status::Pinned, 0).unwrap();
    m.collect(&mut b, 0, 0).unwrap();
    assert_eq!(b.get(h).unwrap(), b"manifest");
}

/// AC-M1-13
#[test]
fn regression_live_senses() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let (root, call) = saved_call(&mut m, &mut b, 99);
    m.status(&b, root, Status::Saved, Status::Live, 0).unwrap();
    let senses = Sha256::digest(b"senses");
    b.remove(senses).unwrap();
    assert_eq!(
        m.save(&mut b, &call, b"call", &[], Some(99), 0),
        Err(Error::Missing)
    );
    assert_eq!(m.read(call.key(), 0), Err(Error::Missing));
    b.put(b"senses").unwrap();
    m.save(&mut b, &call, b"call", &[], Some(99), 0).unwrap();
    m.collect(&mut b, 0, 0).unwrap();
    assert!(m.read(call.key(), 0).is_ok());
    assert_blob_reference(&m, call.key(), senses);
    assert_eq!(b.get(Sha256::digest(b"senses")).unwrap(), b"senses");
}

/// AC-M1-12, AC-M1-13
#[test]
fn regression_surviving_result() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let a = m
        .save(
            &mut b,
            &run(Sha256::digest(b"a"), b"same"),
            b"same",
            &[],
            None,
            0,
        )
        .unwrap();
    m.collect(&mut b, 0, 3).unwrap();
    let (r, bytes) = result(b"same", b.put(b"context").unwrap());
    m.save(&mut b, &r, &bytes, &[a], None, 0).unwrap();
    m.collect(&mut b, 3, 3).unwrap();
    assert_eq!(m.read(a, 3), Err(Error::Missing));
    assert!(m.read(r.key(), 3).is_ok());
    let other = m
        .save(
            &mut b,
            &run(Sha256::digest(b"b"), b"same"),
            b"same",
            &[],
            None,
            3,
        )
        .unwrap();
    m.save(&mut b, &r, &bytes, &[other], None, 3).unwrap();
    let root = fossil(&mut m, &mut b, &[r.key()]);
    m.status(&b, root, Status::Saved, Status::Proposed, 3)
        .unwrap();
    m.collect(&mut b, 4, 0).unwrap();
    assert_eq!(m.read(other, 4), Err(Error::Missing));
    assert!(m.read(r.key(), 4).is_ok());
}

/// AC-M1-12, AC-M1-13
#[test]
fn regression_restored_units() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    for data in [b"a", b"b"] {
        let producer = m
            .save(&mut b, &run(Sha256::digest(data), data), data, &[], None, 0)
            .unwrap();
        let (r, bytes) = result(data, b.put(b"context").unwrap());
        m.save(&mut b, &r, &bytes, &[producer], None, 0).unwrap();
        let table = m.save_units(&mut b, b"[]", &[r.key()], 0).unwrap();
        if data == b"b" {
            let root = fossil(&mut m, &mut b, &[table]);
            m.status(&b, root, Status::Saved, Status::Proposed, 0)
                .unwrap();
        }
        m.collect(&mut b, 0, 0).unwrap();
        assert_eq!(m.read(r.key(), 0).is_ok(), data == b"b");
        assert_eq!(m.read(table, 0).is_ok(), data == b"b");
    }
}

/// AC-M1-12, AC-M1-13. Each save adds its sources. Collected ones drop out, unknown ones still refuse.
#[test]
fn score_sources() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = b.put(b"set").unwrap();
    let score = Fact::Score {
        score_key: ScoreKey(h),
        run_set_hash: h,
        judge_version: "1".into(),
        score_plan_hash: ScorePlanHash(h),
        gates: "pass".into(),
        vector: "[]".into(),
    };
    let mut links = vec![];
    for data in [b"a", b"b"] {
        m.collect(&mut b, 0, 0).unwrap();
        b.put(b"set").unwrap();
        let producer = m
            .save(&mut b, &run(Sha256::digest(data), data), data, &[], None, 0)
            .unwrap();
        links.push(producer);
        for _ in 0..2 {
            m.save(&mut b, &score, b"calls", &[producer], None, 0)
                .unwrap();
            assert_eq!(m.read(score.key(), 0).unwrap().links, [producer]);
        }
    }
    let root = fossil(&mut m, &mut b, &[score.key()]);
    m.status(&b, root, Status::Saved, Status::Proposed, 0)
        .unwrap();
    m.collect(&mut b, 0, 0).unwrap();
    assert_eq!(m.read(links[0], 0), Err(Error::Missing));
    assert!(m.read(links[1], 0).is_ok());

    m.status(&b, root, Status::Proposed, Status::Retired, 0)
        .unwrap();
    let unknown = Key(Kind::Run, Sha256::digest(b"unknown"));
    m.save(&mut b, &score, b"calls", &[unknown], None, 0)
        .unwrap();
    let refused = m.status(&b, root, Status::Retired, Status::Proposed, 0);
    assert_eq!(refused, Err(Error::Missing));
}

/// AC-M1-13
#[test]
fn regression_recreated_output() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = InterruptedRemoval {
        inner: Memory::default(),
        after_unlink: true,
    };
    m.save(
        &mut b,
        &run(Sha256::digest(b"a"), b"out"),
        b"out",
        &[],
        None,
        0,
    )
    .unwrap();
    m.collect(&mut b, 0, 3).unwrap();
    assert!(m.collect(&mut b, 3, 3).is_err());
    assert_eq!(b.get(Sha256::digest(b"out")), Err(Error::Missing));
    let k = m
        .save(
            &mut b,
            &run(Sha256::digest(b"b"), b"out"),
            b"out",
            &[],
            None,
            4,
        )
        .unwrap();
    m.collect(&mut b.inner, 4, 3).unwrap();
    assert_eq!(b.get(m.read(k, 4).unwrap().blob).unwrap(), b"out");
    m.collect(&mut b.inner, 7, 3).unwrap();
    assert_eq!(m.read(k, 7), Err(Error::Missing));
}

/// AC-M1-12
#[test]
fn regression_mismatched_output() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let x = m
        .save(&mut b, &run(Sha256::digest(b"a"), b"x"), b"x", &[], None, 0)
        .unwrap();
    let y = m
        .save(&mut b, &run(Sha256::digest(b"b"), b"y"), b"y", &[], None, 0)
        .unwrap();
    let (r, bytes) = result(b"x", b.put(b"context").unwrap());
    assert_eq!(
        m.save(&mut b, &r, &bytes, &[x, y], None, 0),
        Err(Error::Corrupt)
    );
    assert_eq!(m.read(r.key(), 0), Err(Error::Missing));
    m.save(&mut b, &r, &bytes, &[x], None, 0).unwrap();
    assert_eq!(
        m.save(&mut b, &r, &bytes, &[y], None, 0),
        Err(Error::Corrupt)
    );
}

/// AC-M1-13
#[test]
fn regression_implicit_call_activation() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let (root, call) = saved_call(&mut m, &mut b, 0);
    m.save(&mut b, &call, b"call", &[], Some(99), 0).unwrap();
    m.collect(&mut b, 3, 3).unwrap();
    assert_eq!(b.get(Sha256::digest(b"input")), Err(Error::Missing));
    assert_eq!(
        m.status(&b, root, Status::Saved, Status::Live, 3),
        Err(Error::Missing)
    );
    assert_eq!(m.read(root, 3).unwrap().status, Status::Saved);
}

/// AC-M1-13
#[test]
fn regression_late_call_missing_input() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let (root, call) = saved_call(&mut m, &mut b, 0);
    m.status(&b, root, Status::Saved, Status::Live, 0).unwrap();
    m.collect(&mut b, 3, 3).unwrap();
    assert_eq!(
        m.save(&mut b, &call, b"call", &[], Some(99), 3),
        Err(Error::Missing)
    );
    assert_eq!(m.read(call.key(), 3), Err(Error::Missing));
}

/// AC-M1-12. Repeating the same result write only needs the immutable output hash.
#[test]
fn publication_retry_after_producer_collection() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let a = m
        .save(
            &mut b,
            &run(Sha256::digest(b"a"), b"out"),
            b"out",
            &[],
            None,
            0,
        )
        .unwrap();
    m.collect(&mut b, 0, 3).unwrap();
    let (r, bytes) = result(b"out", b.put(b"context").unwrap());
    m.save(&mut b, &r, &bytes, &[a], None, 0).unwrap();
    m.collect(&mut b, 3, 3).unwrap();
    assert_eq!(m.read(a, 3), Err(Error::Missing));
    assert_eq!(b.get(Sha256::digest(b"out")), Err(Error::Missing));
    let saved = m.read(r.key(), 3).unwrap();
    assert_eq!(m.save(&mut b, &r, &bytes, &[a], None, 3), Ok(r.key()));
    assert_eq!(m.read(r.key(), 3).unwrap(), saved);
    assert_eq!(m.read(a, 3), Err(Error::Missing));
    let (wrong, bytes) = result(b"other", Sha256::digest(b"context"));
    assert_eq!(
        m.save(&mut b, &wrong, &bytes, &[a], None, 3),
        Err(Error::Corrupt)
    );
}

/// AC-M1-13. Grace delays unlinking, never expiry.
#[test]
fn publication_live_call_rejects_expired_input_during_grace() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let input = save_input(&mut m, &mut b, 5);
    let (root, call) = call_fixture(&mut m, &mut b, input);
    m.status(&b, root, Status::Saved, Status::Live, 0).unwrap();
    m.collect(&mut b, 6, 3).unwrap();
    assert_eq!(
        m.read(Key(Kind::Input, input.0), 6),
        Err(Error::Expired(input.0))
    );
    assert!(b.get(input.0).is_ok());
    assert_eq!(
        m.save(&mut b, &call, b"call", &[], Some(99), 6),
        Err(Error::Expired(input.0))
    );
    assert_eq!(m.read(call.key(), 6), Err(Error::Missing));
    m.collect(&mut b, 9, 3).unwrap();
    assert_eq!(b.get(input.0), Err(Error::Missing));
}

/// AC-M1-12, AC-M1-13. A saved call exposes its output, senses and input when the fossil goes live.
#[test]
fn publication_checks_all_call_blobs_before_activation() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let (root, call) = saved_call(&mut m, &mut b, 99);
    m.save(&mut b, &call, b"call", &[], Some(99), 0).unwrap();
    for data in [b"senses".as_slice(), b"call", b"input", b"bundle"] {
        b.remove(Sha256::digest(data)).unwrap();
        assert_eq!(
            m.status(&b, root, Status::Saved, Status::Live, 0),
            Err(Error::Missing)
        );
        assert_eq!(m.read(root, 0).unwrap().status, Status::Saved);
        b.put(data).unwrap();
    }
    m.status(&b, root, Status::Saved, Status::Live, 0).unwrap();
}

/// AC-M1-13. Publication uses the caller's time even before the first sweep.
#[test]
fn publication_at_input_deadline_before_collection() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let input = save_input(&mut m, &mut b, 5);
    let (root, call) = call_fixture(&mut m, &mut b, input);
    m.save(&mut b, &call, b"call", &[], Some(99), 4).unwrap();
    m.status(&b, root, Status::Saved, Status::Proposed, 4)
        .unwrap();
    assert_eq!(
        m.status(&b, root, Status::Proposed, Status::Live, 5),
        Err(Error::Expired(input.0))
    );
    assert_eq!(m.read(root, 5).unwrap().status, Status::Proposed);
}

/// AC-M1-29. Ownership cannot be updated, deleted or replaced even from a raw connection.
#[test]
fn split_owners_are_immutable() {
    let m = Sqlite::memory().unwrap();
    for (table, cols) in [("input_cases", "'a','hash'"), ("input_units", "'u','tags'")] {
        m.0.execute(&format!("INSERT INTO {table} VALUES({cols},'train')"), [])
            .unwrap();
        for sql in [
            format!("UPDATE {table} SET split='promotion'"),
            format!("DELETE FROM {table}"),
            format!("INSERT OR REPLACE INTO {table} VALUES({cols},'promotion')"),
            format!(
                "INSERT INTO {table} VALUES({},'trian')",
                cols.replace("'a'", "'b'").replace("'u'", "'v'")
            ),
        ] {
            assert_eq!(
                m.0.execute(&sql, []).unwrap_err().sqlite_error_code(),
                Some(rusqlite::ErrorCode::ConstraintViolation)
            );
        }
    }
}

/// AC-M1-29, R-STO-05. No end date is an explicit sentinel, never a missing expiry.
#[test]
fn input_expiry_and_blob_are_required() {
    let mut store = Sqlite::memory().unwrap();
    let mut blobs = Memory::default();
    let h = blobs.put(b"case").unwrap();
    for origin in ["import", "simulator"] {
        let input = Fact::Input {
            input_hash: InputHash(h),
            row_hash: h,
            origin: origin.into(),
            day: String::new(),
            niche: String::new(),
            split: Split::Train,
        };
        for expiry in [None, Some(5)] {
            assert_eq!(
                store.insert(&blobs, &input, h, &[], expiry, 0),
                Err(Error::Corrupt)
            );
        }
        let other = blobs.put(b"other").unwrap();
        assert_eq!(
            store.insert(&blobs, &input, other, &[], Some(i64::MAX), 0),
            Err(Error::Corrupt)
        );
    }
}

#[derive(Default)]
struct ImportBlobs {
    inner: Memory,
    fail_on: Option<Vec<u8>>,
    reads: std::cell::Cell<usize>,
}
impl BlobStore for ImportBlobs {
    fn put(&mut self, data: &[u8]) -> Result<Sha256> {
        if self.fail_on.as_deref() == Some(data) {
            return Err(Error::Backend("interrupted import".into()));
        }
        self.inner.put(data)
    }
    fn get(&self, h: Sha256) -> Result<Vec<u8>> {
        self.reads.set(self.reads.get() + 1);
        self.inner.get(h)
    }
    fn list(&self) -> Result<Vec<Sha256>> {
        self.inner.list()
    }
    fn remove(&mut self, h: Sha256) -> Result<()> {
        self.inner.remove(h)
    }
}

fn import_bytes(i: usize, unit: &str) -> Vec<u8> {
    sporo_core::wire::canonical(&serde_json::json!({
        "case":format!("{i:064x}"), "seed":"1", "input":{}, "units":[{"id":unit,"tags":{}}]
    }))
    .unwrap()
}

fn import_rows(split: Split) -> inputs::InputBatch {
    let mut batch = inputs::InputBatch::new(split);
    for (i, id) in ["a", "b"].into_iter().enumerate() {
        batch
            .add(inputs::InputRow::new(i + 1, &import_bytes(i, id)).unwrap())
            .unwrap();
    }
    batch
}

#[derive(Default)]
struct ImportVault {
    rows: std::collections::BTreeMap<Sha256, Vec<u8>>,
    last: Vec<Sha256>,
    fail: bool,
}
impl VaultWriter for ImportVault {
    fn put_batch(&mut self, rows: &[&[u8]]) -> Result<Vec<Sha256>> {
        self.last.clear();
        for row in rows {
            if self.fail && self.last.len() == 1 {
                return Err(Error::Backend("interrupted import".into()));
            }
            let h = Sha256::digest(row);
            if self.rows.insert(h, row.to_vec()).is_none() {
                self.last.push(h);
            }
        }
        Ok(rows.iter().map(|row| Sha256::digest(row)).collect())
    }
    fn rollback(&mut self) {
        for h in self.last.drain(..) {
            self.rows.remove(&h);
        }
    }
}

/// AC-M1-19, AC-M1-29, INV-2. A promotion import, retry and conflict must never open a promotion row
/// or write one to the shared store.
#[test]
fn import_without_promotion_reads() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = ImportBlobs::default();
    let mut vault = ImportVault::default();
    let rows = import_rows(Split::Promotion);
    assert!(m.import_inputs(&mut b, &rows).is_err());
    assert!(
        m.import_promotion(&mut vault, &import_rows(Split::Train))
            .is_err()
    );
    for n in [2, 0] {
        assert_eq!(m.import_promotion(&mut vault, &rows).unwrap(), n);
    }
    assert!(b.list().unwrap().is_empty());
    assert_eq!(vault.rows.len(), 2);
    for key in m.keys().unwrap() {
        let row = m.read(key, 0).unwrap();
        assert_eq!(b.inner.get(row.blob), Err(Error::Missing));
        assert!(vault.rows.contains_key(&row.blob));
    }
    assert!(matches!(
        m.import_inputs(&mut b, &import_rows(Split::Train)),
        Err(inputs::ImportError::CaseSplit(..))
    ));
    assert!(m.train_inputs(&b).unwrap().is_empty());
    sporo_conformance::train(&m, &[]);
    assert_eq!(b.reads.get(), 0);
}

/// AC-M1-29, D-79. A failed vault write leaves no row or owner. A repeat restores missing rows under their
/// original bytes, with or without the optional split, and counts them as present.
#[test]
fn vault_import_rollback_and_repair() {
    let mut m = Sqlite::memory().unwrap();
    let mut vault = ImportVault {
        fail: true,
        ..Default::default()
    };
    let rows = import_rows(Split::Promotion);
    assert!(m.import_promotion(&mut vault, &rows).is_err());
    assert!(vault.rows.is_empty() && m.keys().unwrap().is_empty());
    vault.fail = false;
    assert_eq!(m.import_promotion(&mut vault, &rows).unwrap(), 2);
    let saved = vault.rows.clone();
    let mut marked = inputs::InputBatch::new(Split::Promotion);
    for (i, id) in ["a", "b"].into_iter().enumerate() {
        let mut row = sporo_core::wire::decode(&import_bytes(i, id)).unwrap();
        row["split"] = "promotion".into();
        marked
            .add(inputs::InputRow::new(i + 1, &sporo_core::wire::canonical(&row).unwrap()).unwrap())
            .unwrap();
    }
    for batch in [&rows, &marked] {
        vault.rows.pop_first();
        assert_eq!(m.import_promotion(&mut vault, batch).unwrap(), 0);
        assert_eq!(vault.rows, saved);
    }
}

/// AC-M1-13, AC-M1-19, D-79. Collection drops an old shared copy of a promotion row and keeps its fact.
#[test]
fn collection_sweeps_shared_promotion_copies() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let mut vault = ImportVault::default();
    m.import_promotion(&mut vault, &import_rows(Split::Promotion))
        .unwrap();
    m.import_inputs(&mut b, &{
        let mut train = inputs::InputBatch::new(Split::Train);
        train
            .add(inputs::InputRow::new(1, &import_bytes(7, "train")).unwrap())
            .unwrap();
        train
    })
    .unwrap();
    let keys = m.keys().unwrap();
    let old = import_bytes(0, "a");
    let copy = b.put(&old).unwrap();
    m.collect(&mut b, 0, 5).unwrap();
    assert_eq!(b.get(copy).unwrap(), old);
    m.collect(&mut b, 5, 5).unwrap();
    assert_eq!(b.get(copy), Err(Error::Missing));
    assert_eq!(m.keys().unwrap(), keys);
    assert_eq!(m.train_inputs(&b).unwrap(), [import_bytes(7, "train")]);
}

/// AC-M1-29. A failed second write rolls back ownership and removes only this batch's new blobs.
#[test]
fn import_interrupted_write() {
    for existing in [false, true] {
        let mut m = Sqlite::memory().unwrap();
        let mut b = ImportBlobs {
            fail_on: Some(import_bytes(1, "b")),
            ..Default::default()
        };
        if existing {
            b.put(&import_bytes(0, "a")).unwrap();
        }
        let before = b.list().unwrap();
        let rows = import_rows(Split::Train);
        assert!(matches!(
            m.import_inputs(&mut b, &rows),
            Err(inputs::ImportError::Store(Error::Backend(_)))
        ));
        assert!(m.keys().unwrap().is_empty());
        assert_eq!(b.list().unwrap(), before);
        b.fail_on = None;
        assert_eq!(
            m.import_promotion(&mut ImportVault::default(), &import_rows(Split::Promotion))
                .unwrap(),
            2
        );
    }
}

/// AC-M1-29, R-STO-05. Passing the sweep grace period must not break an idempotent import.
#[test]
fn imported_inputs_survive_collection() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let cases = import_rows(Split::Train);
    assert_eq!(m.import_inputs(&mut b, &cases).unwrap(), 2);
    let expected = m.train_inputs(&b).unwrap();
    assert_eq!(expected.len(), 2);
    m.collect(&mut b, 0, 1).unwrap();
    m.collect(&mut b, 2, 1).unwrap();
    assert_eq!(m.train_inputs(&b).unwrap(), expected);
    assert_eq!(m.import_inputs(&mut b, &cases).unwrap(), 0);
    assert_eq!(m.train_inputs(&b).unwrap(), expected);
    for bytes in expected {
        assert!(
            m.read(
                Key(
                    Kind::Input,
                    sporo_core::hash::hash_tuple(
                        "sporo/input/v1",
                        &[sporo_core::hash::Field::Bytes(&bytes)]
                    )
                    .unwrap()
                ),
                i64::MAX
            )
            .is_ok()
        );
    }
}

fn input_fact(h: Sha256, origin: &str) -> Fact {
    Fact::Input {
        input_hash: InputHash(h),
        row_hash: h,
        origin: origin.into(),
        day: String::new(),
        niche: String::new(),
        split: Split::Train,
    }
}

/// AC-M1-29. Both generic writing APIs must refuse to bypass ownership.
#[test]
fn generic_import_refused() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = Sha256::digest(b"row");
    let fact = input_fact(h, "import");
    assert_eq!(
        m.save(&mut b, &fact, b"row", &[], Some(i64::MAX), 0),
        Err(Error::Corrupt)
    );
    assert!(b.list().unwrap().is_empty());
    b.put(b"row").unwrap();
    assert_eq!(
        m.insert(&b, &fact, h, &[], Some(i64::MAX), 0),
        Err(Error::Corrupt)
    );
    assert!(m.keys().unwrap().is_empty());
}

/// AC-M1-29, R-STO-05. Only imported and simulator inputs may have no end date.
#[test]
fn finite_expiry_required() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let h = b.put(b"row").unwrap();
    for fact in [
        input_fact(h, "real"),
        Fact::Pain {
            pain_id: h,
            input_hash: InputHash(h),
        },
        Fact::Call {
            call_id: h,
            input_hash: InputHash(h),
            senses_hash: SensesHash(h),
            fossil_id: h,
        },
    ] {
        assert_eq!(
            m.insert(&b, &fact, h, &[], Some(i64::MAX), 0),
            Err(Error::Corrupt)
        );
    }
    m.insert(&b, &input_fact(h, "simulator"), h, &[], Some(i64::MAX), 0)
        .unwrap();
}

/// AC-M1-29, R-STO-05. A real input remains readable through collection until its actual end date.
#[test]
fn real_input_survives_until_expiry() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let id = save_input(&mut m, &mut b, 10);
    m.collect(&mut b, 9, 0).unwrap();
    assert_eq!(b.get(id.0).unwrap(), b"input");
    m.collect(&mut b, 10, 0).unwrap();
    assert_eq!(b.get(id.0), Err(Error::Missing));
}

/// AC-M1-29, INV-2. The stored payload itself establishes ownership, even with no unit metadata supplied.
#[test]
fn imported_row_owns_its_units() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = ImportBlobs::default();
    let batch = |i, split| {
        let mut rows = inputs::InputBatch::new(split);
        rows.add(inputs::InputRow::new(1, &import_bytes(i, "u")).unwrap())
            .unwrap();
        rows
    };
    assert_eq!(
        m.import_promotion(&mut ImportVault::default(), &batch(1, Split::Promotion))
            .unwrap(),
        1
    );
    assert!(matches!(m.import_inputs(&mut b, &batch(2, Split::Train)),
        Err(inputs::ImportError::UnitSplit(1, id)) if id == "u"));
    assert_eq!(b.reads.get(), 0);
}

/// AC-M1-17, AC-M1-35
#[test]
fn immutable_season_progress() {
    sporo_conformance::progress(Sqlite::memory().unwrap());
}

/// AC-M1-12, AC-M1-17
#[test]
fn result_batches_are_atomic() {
    sporo_conformance::batches(|| Sqlite::memory().unwrap());
}

/// AC-M1-12, AC-M1-17. An expired orphan can be reused and swept before publication.
#[test]
fn collection_between_batch_write_and_publication() {
    struct Swept {
        blobs: Memory,
        collector: Sqlite,
    }
    impl BlobStore for Swept {
        fn put_batch(&mut self, data: &[&[u8]]) -> Result<Vec<Sha256>> {
            let hashes = self.blobs.put_batch(data)?;
            self.collector.collect(&mut self.blobs, 1, 1)?;
            Ok(hashes)
        }
        fn put(&mut self, data: &[u8]) -> Result<Sha256> {
            self.blobs.put(data)
        }
        fn get(&self, h: Sha256) -> Result<Vec<u8>> {
            self.blobs.get(h)
        }
        fn list(&self) -> Result<Vec<Sha256>> {
            self.blobs.list()
        }
        fn remove(&mut self, h: Sha256) -> Result<()> {
            self.blobs.remove(h)
        }
    }

    for expired in [b"second".as_slice(), b"trace"] {
        let path = "file:batch-collection?mode=memory&cache=shared";
        let mut writer = Sqlite::open(path).unwrap();
        let mut b = Swept {
            blobs: Memory::default(),
            collector: Sqlite::open(path).unwrap(),
        };
        let orphan = b.put(expired).unwrap();
        b.collector.collect(&mut b.blobs, 0, 1).unwrap();
        let rows = [b"first".as_slice(), b"second"]
            .map(|data| (run(Sha256::digest(data), b"trace"), data.to_vec()));
        let result = writer.save_batch(&mut b, &rows, &[b"trace"], &[], 1);
        assert_eq!(b.get(orphan), Err(Error::Missing));
        assert_eq!(result, Err(Error::Missing));
        for (fact, _) in rows {
            assert_eq!(writer.read(fact.key(), 1), Err(Error::Missing));
        }
    }

    let path = "file:result-collection?mode=memory&cache=shared";
    let mut writer = Sqlite::open(path).unwrap();
    let mut b = Swept {
        blobs: Memory::default(),
        collector: Sqlite::open(path).unwrap(),
    };
    let h = b.put(b"context").unwrap();
    let producer = writer
        .save(&mut b.blobs, &run(h, b"out"), b"out", &[], None, 0)
        .unwrap();
    let row = result(b"out", h);
    b.put(&row.1).unwrap();
    b.collector.collect(&mut b.blobs, 0, 1).unwrap();
    assert_eq!(
        writer.save_batch(&mut b, &[row], &[], &[producer], 1),
        Err(Error::Missing)
    );
    let found = writer.results(&b, Sha256::digest(b"out"), SimId(h), SettingsHash(h), &[h]);
    assert_eq!(found, Ok(vec![None]));
}

/// AC-M1-12. Only the compact index grows by a row per distinct case.
#[test]
fn constant_rows_per_batch() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let counts = |m: &Sqlite| {
        let mut q=m.0.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name!='result_index' ORDER BY name").unwrap();
        q.query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|t| {
                m.0.query_row(&format!("SELECT count(*) FROM {}", t.unwrap()), [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap()
            })
            .collect::<Vec<_>>()
    };
    let deltas = [1, 3475].map(|n| {
        // A new output each time, so both batches also add their group.
        let data = format!("out {n}").into_bytes();
        let h = b.put(&data).unwrap();
        let producer = m.save(&mut b, &run(h, &data), &data, &[], None, 0).unwrap();
        let cases: Vec<_> = (0..n)
            .map(|i| (b.put(format!("{i}-{n}").as_bytes()).unwrap(), vec![1]))
            .collect();
        let row = result_batch(h, SimId(h), SettingsHash(h), &cases);
        let before = counts(&m);
        m.save_batch(&mut b, &[row], &[], &[producer], 0).unwrap();
        counts(&m)
            .into_iter()
            .zip(before)
            .map(|(a, b)| a - b)
            .collect::<Vec<_>>()
    });
    assert_eq!(deltas[0], deltas[1]);
    assert_eq!(
        m.0.query_row("SELECT count(*) FROM result_index", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        3476
    );
}

/// AC-M1-13. A packed case can have its own grace period, independent of the batch blob.
#[test]
fn packed_case_grace_period() {
    let mut m = Sqlite::memory().unwrap();
    let mut b = Memory::default();
    let case = b.put(b"case alone").unwrap();
    m.collect(&mut b, 0, 10).unwrap();
    let h = b.put(b"out").unwrap();
    let producer = m
        .save(&mut b, &run(h, b"out"), b"out", &[], None, 1)
        .unwrap();
    let row = result_batch(h, SimId(h), SettingsHash(h), &[(case, vec![1])]);
    m.save_batch(&mut b, &[row], &[], &[producer], 1).unwrap();
    let find = |m: &Sqlite, b: &Memory| {
        let found = m.results(b, h, SimId(h), SettingsHash(h), &[case]).unwrap();
        found[0].is_some()
    };
    m.collect(&mut b, 10, 10).unwrap();
    assert!(find(&m, &b));
    assert_eq!(b.get(case).unwrap(), b"case alone");
    m.collect(&mut b, 20, 10).unwrap();
    assert!(!find(&m, &b));
    assert_eq!(b.get(case), Err(Error::Missing));
}

/// AC-M1-15, AC-M1-36, D-79. Claims are added to an existing layout 2 store and never change.
#[test]
fn claim_tables_are_additive_and_immutable() {
    let m = Sqlite::memory().unwrap();
    let tables = [
        ("promotion_claims", 5, "test_key"),
        ("promotion_claimed_inputs", 2, "test_key"),
        ("promotion_claimed_units", 2, "test_key"),
        ("promotion_results", 2, "test_key"),
        ("promotion_rows", 3, "set_hash"),
    ];
    for (table, ..) in tables {
        m.0.execute_batch(&format!("DROP TABLE {table}")).unwrap();
    }
    let m = Sqlite::connect(m.0).unwrap();
    assert_eq!(m.layout(), Ok(Layout::V2));
    for (table, columns, column) in tables {
        let values = vec!["'a'"; columns].join(",");
        let insert = format!("INTO {table} VALUES({values})");
        m.0.execute_batch(&format!("INSERT {insert}")).unwrap();
        for change in [
            format!("REPLACE {insert}"),
            format!("UPDATE {table} SET {column}='b'"),
            format!("DELETE FROM {table}"),
        ] {
            let e = m.0.execute_batch(&change).unwrap_err().to_string();
            assert!(e.contains("immutable fact"), "{change}: {e}");
        }
    }
    // Opening the same store again changes nothing.
    let m = Sqlite::connect(m.0).unwrap();
    let kept: i64 =
        m.0.query_row("SELECT count(*) FROM promotion_claims", [], |r| r.get(0))
            .unwrap();
    assert_eq!(kept, 1);
}

/// AC-M1-37, D-82.
#[test]
fn proposed_fossil_is_one_transaction() {
    sporo_conformance::proposals(|| Sqlite::memory().unwrap());
}

/// D-74 item 11, D-82. An elite from before MVP1.15 links only its season state. Saving it again with
/// its run changes neither the row nor its links, while other content still conflicts.
#[test]
fn elite_keeps_its_first_links() {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    let h = Sha256::digest(b"elite");
    sporo_conformance::candidate(&mut m, &mut b, h, b"genome");
    let trace_hash = b.put(b"trace").unwrap();
    let run = Fact::Run {
        run_key: sporo_core::hash::RunKey(h),
        trace_hash,
        fuel: 1,
        result_kind: "ok".into(),
    };
    m.save(&mut b, &run, b"run", &[], None, 0).unwrap();
    let elite = |rank| Fact::Elite {
        elite_id: h,
        niche: "n".into(),
        season: h,
        rank,
        cand_id: h,
    };
    let key = m.save(&mut b, &elite(0), b"state", &[], None, 0).unwrap();
    let first = m.read(key, 0).unwrap();
    m.save(&mut b, &elite(0), b"state", &[run.key()], None, 0)
        .unwrap();
    assert_eq!(m.read(key, 0).unwrap(), first);
    for (rank, data) in [(1, &b"state"[..]), (0, b"other")] {
        assert_eq!(
            m.save(&mut b, &elite(rank), data, &[run.key()], None, 0),
            Err(Error::Conflict)
        );
    }
}

/// AC-M1-37, D-82. A check reads the store and leaves its folder as it was.
#[test]
fn read_only_store_writes_nothing() {
    let dir = std::env::temp_dir().join(format!("sporo-read-only-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("store.sqlite");
    let missing = Sqlite::read_only(&path).is_err() && !path.exists();
    let mut b = Memory::default();
    let mut m = Sqlite::open(&path).unwrap();
    let trace_hash = b.put(b"trace").unwrap();
    let run = Fact::Run {
        run_key: sporo_core::hash::RunKey(trace_hash),
        trace_hash,
        fuel: 1,
        result_kind: "ok".into(),
    };
    m.save(&mut b, &run, b"run", &[], None, 0).unwrap();
    // A store from before the claim tables would gain them on an ordinary open.
    m.0.execute_batch("DROP TABLE promotion_results").unwrap();
    drop(m);
    let before = std::fs::read(&path).unwrap();
    let mut m = Sqlite::read_only(&path).unwrap();
    let read = m.read(run.key(), 0).unwrap().fact == run;
    let refused = m.save(&mut b, &run, b"other", &[], None, 0).is_err();
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    let same = std::fs::read(&path).unwrap() == before;
    drop(m);
    std::fs::remove_dir_all(dir).unwrap();
    assert!(missing && read && refused && same);
    assert_eq!(names.len(), 1);
}
