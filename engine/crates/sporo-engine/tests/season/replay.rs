//! AC-M1-21. Replay a stored season from its stores alone, and refuse whatever differs (D-83).
use super::*;
use sporo_core::wire::{decode, encode_f64};
use sporo_engine::{
    Records,
    fossil::Fault,
    replay::{self, Replayed},
};

/// Some children fail a gate and others survive.
fn mixed() -> Spy {
    Spy {
        reject_over: Some(7),
        ..Spy::default()
    }
}
fn calls(spy: &Spy) -> [usize; 4] {
    [
        spy.grows.lock().unwrap().len(),
        spy.checked.lock().unwrap().len(),
        spy.batches.lock().unwrap().len(),
        spy.selections.lock().unwrap().len(),
    ]
}
fn season(m: &dyn Records, b: &dyn BlobStore, id: Sha256) -> Result<Replayed> {
    replay::season(m, b, 0, &Spy::default(), "1", id)
}
/// A finished run of three seasons.
fn finished(spy: &Spy) -> (Sqlite, Memory, Sha256) {
    let (mut m, mut b) = fixture();
    let run = drive(&mut m, &mut b, &mut Queue::default(), spy, 1, 0).unwrap();
    (m, b, run)
}

/// The elites as the rows and the state blob have them, without the replay.
fn stored(m: &Sqlite, b: &dyn BlobStore, run: Sha256, n: u32) -> Vec<(String, i64, Sha256, f64)> {
    let season = season_id(run, n);
    let state = decode(
        &b.get(m.read(Key(Kind::After, season), 0).unwrap().blob)
            .unwrap(),
    )
    .unwrap();
    let mut scores = BTreeMap::new();
    for (niche, cells) in state["archives"].as_object().unwrap() {
        for saved in cells.as_object().unwrap().values() {
            let number = |key: &str| saved["birth"][key].as_u64().unwrap() as u32;
            let id = cand_id(season_id(run, number("season")), niche, number("child")).unwrap();
            scores.insert(id, saved["score"].as_f64().unwrap());
        }
    }
    let mut out = vec![];
    for key in m.keys().unwrap() {
        if let Fact::Elite {
            niche,
            season: owner,
            rank,
            cand_id,
            ..
        } = m.read(key, 0).unwrap().fact
            && owner == season
        {
            out.push((niche, rank, cand_id, scores[&cand_id]));
        }
    }
    out.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    assert_eq!(out.len(), scores.len());
    out
}

/// The rows behind a season: its own, its children's and the baseline's, found without the replay.
fn behind(m: &Sqlite, b: &dyn BlobStore, run: Sha256, n: u32) -> Vec<Row> {
    let id = season_id(run, n);
    let rows = Snapshot::new(m, b).rows;
    let first = cand_id(season_id(run, 0), "a", 0).unwrap();
    let mut keys = BTreeSet::new();
    let mut outputs = BTreeSet::new();
    for row in &rows {
        if let Fact::Candidate {
            cand_id,
            genome_hash,
            body_hash,
            season,
            ..
        } = &row.fact
            && (*season == id || *cand_id == first)
        {
            if *season == id {
                keys.extend([row.fact.key(), Key(Kind::Genome, genome_hash.0)]);
            }
            let (settings, senses) = (SandboxSettings::new(500, 1), Sha256::digest(b"{}"));
            let run = settings.run_key(*body_hash, no_input(), SensesHash(senses));
            let key = Key(Kind::Run, run.0);
            outputs.insert(m.read(key, 0).unwrap().blob.to_string());
            keys.insert(key);
        }
    }
    let kept = |r: &Row| match &r.fact {
        Fact::Season { season_id: s, .. } => *s == id || *s == season_id(run, n + 1),
        Fact::Elite { season, .. } | Fact::After { season, .. } => *season == id,
        Fact::Plan { .. } => true,
        Fact::Score { run_set_hash, .. } => {
            let set = decode(&b.get(*run_set_hash).unwrap()).unwrap();
            outputs.contains(set["candidate"].as_str().unwrap())
        }
        fact => keys.contains(&fact.key()),
    };
    rows.into_iter().filter(kept).collect()
}

/// AC-M1-21. Every season gives its stored winners and state again, twice, from stores reopened on
/// disk. No body is grown, no simulator or measure is called and nothing is written.
#[test]
fn replay_same_winners() {
    for (name, spy) in [
        ("mixed", mixed()),
        (
            "ungrown",
            Spy {
                bad_growth: true,
                ..Spy::default()
            },
        ),
    ] {
        let path = std::env::temp_dir().join(format!("replay-{name}-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let dir = Dir(path);
        let run = {
            let (mut m, mut b) = dir.open();
            import(&mut m, &mut b, 1);
            drive(&mut m, &mut b, &mut Queue::default(), &spy, 1, 0).unwrap()
        };
        let before = {
            let (m, b) = dir.open();
            Snapshot::new(&m, &b)
        };
        let is = |wanted: &str| {
            before.rows.iter().any(|r| match &r.fact {
                Fact::Score { gates, .. } => gates.contains(wanted),
                Fact::Run { result_kind, .. } => result_kind == wanted,
                _ => false,
            })
        };
        assert!(is("pass") && is("ok"));
        assert_eq!(
            [is("denied"), is("gate")],
            [name == "mixed", name == "ungrown"]
        );
        let made = calls(&spy);
        let mut bred = false;
        for n in 0..3 {
            let id = season_id(run, n);
            let replayed = [(); 2].map(|_| {
                let m = Sqlite::read_only(dir.0.join("meta")).unwrap();
                let (_, b) = dir.open();
                replay::season(&m, &b, 0, &spy, "1", id).unwrap()
            });
            assert_eq!(replayed[0], replayed[1]);
            let [Replayed { state, winners }, _] = replayed;
            let (m, b) = dir.open();
            let after = Fact::After { season: id, state };
            assert_eq!(m.read(after.key(), 0).unwrap().fact, after);
            let expected = stored(&m, &b, run, n);
            for niche in ["a", "b"] {
                assert!(expected.iter().any(|w| w.0 == niche));
            }
            bred |= expected.iter().any(|w| w.1 > 0);
            let winners = winners.into_iter();
            let winners = winners.map(|w| (w.niche, w.rank, w.candidate, w.score));
            assert_eq!(winners.collect::<Vec<_>>(), expected);
        }
        assert_eq!(
            bred,
            name == "mixed",
            "no season had two winners in a niche"
        );
        assert_eq!(calls(&spy), made);
        let (m, b) = dir.open();
        let after = Snapshot::new(&m, &b);
        before.compare(&after);
        assert!(before == after);
    }
}

/// AC-M1-21. Another engine version is refused from the season row alone.
#[test]
fn replay_other_engine_version() {
    let (m, b, run) = finished(&mixed());
    let id = season_id(run, 1);
    let key = Key(Kind::Season, id);
    let mut only = Memory::default();
    let row = m.read(key, 0).unwrap();
    only.put(&b.get(row.blob).unwrap()).unwrap();
    let hooks = Hooks::default();
    let m = Watch(m, &hooks);
    assert_eq!(
        replay::season(&m, &only, 0, &Spy::default(), "2", id),
        Err(Error::EngineVersion {
            stored: "1".into(),
            running: "2".into()
        })
    );
    assert_eq!(*hooks.reads.lock().unwrap(), BTreeSet::from([key]));
    assert!(hooks.stages.lock().unwrap().is_empty());
    // The version is the first refusal: another template is not mentioned.
    let other = Spy {
        template: 1,
        ..Spy::default()
    };
    let refused = replay::season(&m, &only, 0, &other, "2", id);
    assert!(matches!(refused, Err(Error::EngineVersion { .. })));
    season(&m, &b, id).unwrap();
}

/// AC-M1-21. A document that no longer describes this season is refused before anything derives from it.
#[test]
fn replay_other_season_document() {
    let (mut m, mut b, run) = finished(&mixed());
    let id = season_id(run, 1);
    let key = Key(Kind::Season, id);
    let doc = decode(&b.get(m.read(key, 0).unwrap().blob).unwrap()).unwrap();
    let zero = "0".repeat(64);
    for (field, value, expected) in [
        ("engine_version", json!("2"), "EngineVersion"),
        ("format", json!(2), "has format 2 and derivation 1"),
        ("derivation", json!(2), "has format 1 and derivation 2"),
        ("template_hash", json!(zero), "has template 0000"),
        ("sandbox_hash", json!(zero), "has sandbox 0000"),
        ("sim_id", json!(zero), "does not give its own run id"),
        ("measure_id", json!("x"), "damaged Season row"),
        ("season_no", json!(2), "is not what the season gives"),
        ("extra", json!(1), "is not what the season gives"),
    ] {
        let mut edited = doc.clone();
        edited[field] = value;
        let blob = b.put(&canonical(&edited).unwrap()).unwrap();
        let edit: Edit = Box::new(move |row| Ok(Row { blob, ..row? }));
        let hooks = Hooks {
            edit: Some((key, edit)),
            ..Hooks::default()
        };
        let watched = Watch(m, &hooks);
        let refused = format!("{:?}", season(&watched, &b, id).unwrap_err());
        assert!(refused.contains(expected), "{field}: {refused}");
        m = watched.0;
    }
    let other = Spy {
        template: 1,
        ..Spy::default()
    };
    let refused = replay::season(&m, &b, 0, &other, "1", id).unwrap_err();
    assert!(
        format!("{refused:?}").contains("has template"),
        "{refused:?}"
    );
    season(&m, &b, id).unwrap();
}

/// AC-M1-21. A row that is there and different is refused by its key, as is one that cannot be read.
#[test]
fn replay_refuses_edited_rows() {
    let (mut m, mut b, run) = finished(&mixed());
    let n = 1;
    let id = season_id(run, n);
    let expected = season(&m, &b, id).unwrap();
    let rows = behind(&m, &b, run, n);
    let find = |test: &dyn Fn(&Fact) -> bool| {
        let row = rows.iter().find(|r| test(&r.fact)).unwrap();
        (row.fact.key(), row.clone())
    };
    // The only child of its season with this genome.
    let child = Key(Kind::Candidate, cand_id(id, "a", 0).unwrap());
    let Fact::Candidate {
        body_hash,
        genome_hash,
        ..
    } = m.read(child, 0).unwrap().fact
    else {
        unreachable!()
    };
    let genome = Key(Kind::Genome, genome_hash.0);
    let run_key = SandboxSettings::new(500, 1).run_key(
        body_hash,
        no_input(),
        SensesHash(Sha256::digest(b"{}")),
    );
    let grown = Key(Kind::Run, run_key.0);
    let seeded = Sha256::digest(b"6").to_string();
    // No child of season one is the baseline.
    let score = |passed: bool, baseline: bool| {
        find(&|f| {
            let Fact::Score {
                gates,
                run_set_hash,
                ..
            } = f
            else {
                return false;
            };
            let set = decode(&b.get(*run_set_hash).unwrap()).unwrap();
            (gates == "pass") == passed && (set["candidate"] == seeded) == baseline
        })
    };
    let first = score(true, true).0;
    let ((passed, passed_row), (failed, _)) = (score(true, false), score(false, false));
    let elite = find(&|f| matches!(f,Fact::Elite{season,rank:1,..} if *season==id)).0;
    let after = Key(Kind::After, id);
    let next = Key(Kind::Season, season_id(run, n + 1));
    let Fact::Season { plan_hash, .. } = m.read(next, 0).unwrap().fact else {
        unreachable!()
    };
    let planned = Key(Kind::Plan, plan_hash.0);

    // Two recordings that parse: another reply to the last measure, and another request.
    let recording = decode(&b.get(passed_row.blob).unwrap()).unwrap();
    let last = recording.as_array().unwrap().len() - 1;
    let (mut reply, mut request) = (recording.clone(), recording);
    assert_eq!(reply[last][0][1], "mean");
    reply[last][1][0] = encode_f64(100.);
    request[last][0][1] = json!("other");
    let mut put = |v: &Value| b.put(&canonical(v).unwrap()).unwrap();
    let (reply, request) = (put(&reply), put(&request));
    let mut longer = decode(plan(1).bytes()).unwrap();
    longer["run"]["seasons"] = json!(4);
    let longer = put(&longer);
    Plan::read(&b.get(longer).unwrap()).unwrap();

    let zero = Sha256([0; 32]);
    let fact = |edit: fn(&mut Fact)| -> Edit {
        Box::new(move |row| {
            let mut row = row?;
            let before = row.fact.clone();
            edit(&mut row.fact);
            assert_ne!(row.fact, before);
            Ok(row)
        })
    };
    let blob = |blob| -> Edit { Box::new(move |row| Ok(Row { blob, ..row? })) };
    let error =
        |e: fn(Sha256) -> store::Error, key: Key| -> Edit { Box::new(move |_| Err(e(key.1))) };
    let differs = "is not what the season gives";
    let recorded = "does not follow from its recording";
    macro_rules! set {
        ($kind:ident.$field:ident = $value:expr) => {
            fact(|f| {
                let Fact::$kind { $field, .. } = f else {
                    unreachable!()
                };
                *$field = $value;
            })
        };
    }
    let mut cases: Vec<(Key, Edit, &str)> = vec![
        (
            child,
            set!(Candidate.genome_hash = GenomeHash(Sha256([0; 32]))),
            differs,
        ),
        (
            child,
            set!(Candidate.body_hash = BodyHash(Sha256([0; 32]))),
            differs,
        ),
        (child, set!(Candidate.niche = "b".into()), differs),
        (child, set!(Candidate.parent_ids = vec![]), differs),
        (child, blob(zero), differs),
        (passed, set!(Score.vector = "[]".into()), differs),
        (first, set!(Score.vector = "[]".into()), differs),
        (first, blob(request), recorded),
        (passed, set!(Score.gates = "safe: denied".into()), recorded),
        (failed, set!(Score.gates = "safe: other".into()), recorded),
        (failed, set!(Score.gates = "pass".into()), recorded),
        (passed, blob(reply), differs),
        (passed, blob(request), recorded),
        (
            after,
            set!(After.state = StateHash(Sha256([0; 32]))),
            differs,
        ),
        (elite, set!(Elite.rank = 0), differs),
        (elite, set!(Elite.niche = "c".into()), differs),
        (elite, set!(Elite.cand_id = Sha256([0; 32])), differs),
        (
            next,
            set!(Season.organ_state_hash = StateHash(Sha256([0; 32]))),
            differs,
        ),
        (
            planned,
            set!(Plan.score_plan_hash = ScorePlanHash(Sha256([0; 32]))),
            differs,
        ),
        (
            grown,
            set!(Run.result_kind = "other".into()),
            "damaged Run row",
        ),
        (planned, blob(longer), "holds the plan"),
        (genome, set!(Genome.genes = "{}".into()), differs),
        (genome, blob(zero), differs),
        (
            Key(Kind::Season, id),
            set!(Season.seed = "0".into()),
            differs,
        ),
        (
            Key(Kind::Season, id),
            set!(Season.run_id = Sha256([0; 32])),
            "its own run id",
        ),
    ];
    for key in [
        Key(Kind::Season, id),
        planned,
        child,
        genome,
        grown,
        first,
        passed,
        after,
        elite,
        next,
    ] {
        cases.push((key, error(store::Error::Expired, key), "Expired"));
        cases.push((key, error(|_| store::Error::Corrupt, key), "damaged"));
        // Collection may take a child or a later season. The rest must be there.
        if ![child, next].contains(&key) {
            cases.push((
                key,
                error(|_| store::Error::Missing, key),
                "the store has no",
            ));
        }
    }
    let altered = |m, key, edit| {
        let hooks = Hooks {
            edit: Some((key, edit)),
            ..Hooks::default()
        };
        let watched = Watch(m, &hooks);
        let result = season(&watched, &b, id);
        assert!(hooks.reads.lock().unwrap().contains(&key));
        (watched.0, result)
    };
    for (i, (key, edit, reason)) in cases.into_iter().enumerate() {
        let (back, result) = altered(m, key, edit);
        m = back;
        let Err(Error::Replay(fault)) = result else {
            panic!("case {i} {key:?}: {result:?}")
        };
        let text = fault.to_string();
        assert!(text.contains(reason), "case {i} {key:?}: {text}");
        let named = format!("{:?} row {}", key.0, key.1);
        assert!(text.contains(&named), "case {i} {key:?}: {text}");
        assert_eq!(
            matches!(fault, Fault::Differs(_)),
            [differs, recorded, "its own run id", "holds the plan"].contains(&reason)
        );
    }
    for key in [child, next] {
        let (back, result) = altered(m, key, error(|_| store::Error::Missing, key));
        m = back;
        assert_eq!(result.as_ref(), Ok(&expected));
    }
    // Collection takes a genome's row only together with the child's.
    let hooks = Hooks {
        fail_read: Some(child),
        edit: Some((genome, error(|_| store::Error::Missing, genome))),
        ..Hooks::default()
    };
    let watched = Watch(m, &hooks);
    assert_eq!(season(&watched, &b, id).as_ref(), Ok(&expected));
    let m = watched.0;
    assert_eq!(season(&m, &b, id), Ok(expected));

    // The last season's elites are current and keep their candidates.
    let last = season_id(run, 2);
    let winner = Key(
        Kind::Candidate,
        season(&m, &b, last).unwrap().winners[0].candidate,
    );
    let hooks = Hooks {
        fail_read: Some(winner),
        ..Hooks::default()
    };
    let missing = Fault::Missing(format!("the store has no Candidate row {}", winner.1));
    assert_eq!(
        season(&Watch(m, &hooks), &b, last),
        Err(Error::Replay(missing))
    );
}

/// AC-M1-21. Without any one blob of the season's rows there is no replay, and the refusal names it.
#[test]
fn replay_missing_blob() {
    let (m, mut b, run) = finished(&mixed());
    let id = season_id(run, 1);
    let mut needed = BTreeSet::new();
    season(&m, &b, id).unwrap();
    for row in behind(&m, &b, run, 1) {
        needed.insert(row.blob);
        needed.extend(store::references(&row.fact).0);
    }
    assert!(needed.len() > 20, "{}", needed.len());
    for hash in needed {
        let bytes = b.get(hash).unwrap();
        b.remove(hash).unwrap();
        let expected = Fault::Missing(format!("the store has no blob {hash}"));
        assert_eq!(season(&m, &b, id), Err(Error::Replay(expected)));
        b.put(&bytes).unwrap();
    }
    season(&m, &b, id).unwrap();
}

/// AC-M1-21. Only a closed season replays. Those of a run abandoned later still do.
#[test]
fn replay_only_closed() {
    let (mut m, mut b) = fixture();
    // Season zero is closed and season one is grown.
    let run = checked(&mut m, &mut b, &mixed(), &Serial, 10).unwrap();
    let [first, second, third] = [0, 1, 2].map(|n| season_id(run, n));
    let expected = season(&m, &b, first).unwrap();
    assert_eq!(
        season(&m, &b, second),
        Err(Error::Unfinished {
            season: second,
            stage: Stage::Grown
        })
    );
    let Err(Error::Replay(fault)) = season(&m, &b, third) else {
        unreachable!()
    };
    assert_eq!(
        fault.to_string(),
        format!("the store has no Season row {third}")
    );
    m.abandon(run).unwrap();
    assert_eq!(season(&m, &b, second), Err(Error::Abandoned(run)));
    assert_eq!(season(&m, &b, first), Ok(expected));
}

/// AC-M1-21. The log of a closed season may hold retries only.
#[test]
fn replay_reads_decisions() {
    let (mut m, mut b, run) = finished(&mixed());
    let [first, second, third] = [0, 1, 2].map(|n| season_id(run, n));
    let expected = season(&m, &b, first).unwrap();
    let record = canonical(&json!({"case":"c7"})).unwrap();
    let result = b.put(&record).unwrap();
    let log = |m: &mut Sqlite, season, kind: &str| {
        let job = JobKey(Sha256::digest(kind.as_bytes()));
        m.append(&Decision::new(season, job, 1, kind, result).unwrap())
            .unwrap();
    };
    for kind in ["infra failed", "infra retry"] {
        log(&mut m, first, kind);
        assert_eq!(season(&m, &b, first).as_ref(), Ok(&expected));
    }
    log(&mut m, second, "simulator diverged");
    let case = "c7".to_string();
    assert_eq!(
        season(&m, &b, second),
        Err(Error::Diverged {
            run,
            season: 1,
            case
        })
    );
    b.remove(result).unwrap();
    let missing = Fault::Missing(format!("the store has no blob {result}"));
    assert_eq!(season(&m, &b, second), Err(Error::Replay(missing)));
    for kind in ["run abandoned", "skipped"] {
        log(&mut m, third, kind);
        let Err(Error::UnknownDecision { season: at, .. }) = season(&m, &b, third) else {
            panic!("{kind}")
        };
        assert_eq!(at, third);
    }
}

/// AC-M1-21, R-STO-04. What collection took is refused and never grown again.
#[test]
fn replay_after_collection() {
    let plain = Spy {
        reject_child: true,
        ..Spy::default()
    };
    // The winners of a mixed run keep their seasons, but not the losers' runs.
    for (spy, kind) in [(mixed(), "Run"), (plain, "Season")] {
        let (mut m, mut b, run) = finished(&spy);
        m.collect(&mut b, 0, 1).unwrap();
        m.collect(&mut b, 1, 1).unwrap();
        let made = calls(&spy);
        let Err(Error::Replay(Fault::Missing(e))) = season(&m, &b, season_id(run, 1)) else {
            panic!("replayed without {kind} rows")
        };
        assert!(
            e.starts_with(&format!("the store has no {kind} row")),
            "{e}"
        );
        assert_eq!(calls(&spy), made);
    }
}
