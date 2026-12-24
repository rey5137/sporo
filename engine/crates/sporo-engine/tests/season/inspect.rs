//! AC-M1-22. Read candidates back for `why` and `diff`, from the stores alone (D-84).
use super::*;
use sporo_core::wire::decode;
use sporo_engine::inspect::{Reader, Why, changes};
use sporo_store_sqlite::Sqlite;

fn reader<'a>(meta: &'a dyn sporo_engine::Records, blobs: &'a dyn BlobStore) -> Reader<'a> {
    Reader {
        meta,
        blobs,
        now: 0,
        version: "1",
    }
}
fn wide() -> Spy {
    Spy {
        wide: true,
        ..Spy::default()
    }
}
/// A finished run of `plan` over the inputs that are in the store.
fn search(m: &mut Sqlite, b: &mut Memory, spy: &Spy, plan: &Plan) -> Sha256 {
    let mut queue = Queue::default();
    let mut engine = Engine {
        meta: m,
        blobs: b,
        queue: &mut queue,
        grower: spy,
        simulator: spy,
        now: 0,
    };
    let run = engine.prepare(plan, b"6", "1").unwrap();
    engine.run(&run).unwrap();
    run.id()
}
fn candidates(m: &Sqlite, b: &dyn BlobStore) -> Vec<(Sha256, Why)> {
    let spy = wide();
    let keys = m.keys().unwrap().into_iter();
    keys.filter(|k| k.0 == Kind::Candidate)
        .map(|k| (k.1, reader(m, b).why(&spy, k.1).unwrap()))
        .collect()
}

/// AC-M1-22, INV-1. Each changed value names the oldest candidate of the line that holds it,
/// through crossover children and across seasons, and a cut line says so.
#[test]
fn why_follows_the_line_of_a_gene() {
    let (mut m, mut b) = fixture();
    search(&mut m, &mut b, &wide(), &sized_plan(1, 8, 1));
    let all = candidates(&m, &b);
    assert_eq!(all, candidates(&m, &b));
    let by: BTreeMap<_, _> = all.iter().cloned().collect();
    let value = |id: &Sha256, path: &str| {
        let rule = by[id].rules.iter().find(|r| r.path == path).unwrap();
        rule.value
    };
    let (mut far, mut crossed, mut both) = (false, false, false);
    for (id, why) in &all {
        let paths: Vec<_> = why.rules.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["items.1.x", "items.1.y", "items.10.x"]);
        let mut origins = vec![];
        for rule in &why.rules {
            assert_eq!(rule.baseline, GeneValue::Int(6));
            let Some(origin) = &rule.origin else {
                assert_eq!(rule.value, rule.baseline);
                continue;
            };
            assert!(!origin.cut);
            assert_eq!(value(&origin.candidate, &rule.path), rule.value);
            assert_eq!(by[&origin.candidate].season, origin.season);
            assert_eq!(by[&origin.candidate].kind, origin.kind);
            // No parent of the origin holds the value, or the line would go on.
            let parents = &by[&origin.candidate].parents;
            assert!(parents.iter().all(|p| value(p, &rule.path) != rule.value));
            far |= origin.season + 2 == why.season;
            if origin.candidate != *id {
                origins.push(origin.candidate);
            }
        }
        // With two parents holding a value, the line goes through the first.
        if let [first, second] = why.parents.as_slice() {
            for rule in why.rules.iter().filter(|r| r.origin.is_some()) {
                let theirs = |parent| {
                    let why: &Why = &by[parent];
                    let found = why.rules.iter().find(|r| r.path == rule.path).unwrap();
                    (found.value == rule.value).then(|| found.origin.clone().unwrap())
                };
                let Some(origin) = theirs(first) else {
                    continue;
                };
                assert_eq!(rule.origin.as_ref(), Some(&origin), "{}", rule.path);
                both |= theirs(second).is_some_and(|other| other != origin);
            }
        }
        origins.dedup();
        crossed |= why.kind == "bred" && why.parents.len() == 2 && origins.len() > 1;
    }
    assert!(crossed, "no child took genes from two lines");
    assert!(both, "no value that two parents hold from two origins");
    assert!(far, "no gene came from two seasons back");

    // Without an origin, a line stops at a child of it and says so, unless another parent has
    // the value too.
    let mut inherited = BTreeSet::new();
    for (id, why) in &all {
        let origins = why.rules.iter().filter_map(|r| r.origin.as_ref());
        let others = origins.map(|o| o.candidate).filter(|o| o != id);
        inherited.extend(others);
    }
    let (mut cuts, mut other_lines) = (0, 0);
    let mut meta = m;
    for hidden in inherited {
        let hooks = Hooks {
            fail_read: Some(Key(Kind::Candidate, hidden)),
            ..Hooks::default()
        };
        let watched = Watch(meta, &hooks);
        for (id, whole) in &all {
            if *id == hidden {
                continue;
            }
            let why = reader(&watched, &b).why(&wide(), *id).unwrap();
            for (rule, before) in why.rules.iter().zip(&whole.rules) {
                let Some(found) = &rule.origin else {
                    continue;
                };
                assert_ne!(found.candidate, hidden);
                if before.origin.as_ref().unwrap().candidate != hidden {
                    continue;
                }
                if found.cut {
                    cuts += 1;
                    assert!(by[&found.candidate].parents.contains(&hidden));
                } else {
                    other_lines += 1;
                }
            }
        }
        meta = watched.0;
    }
    assert!(cuts > 0, "{other_lines}");
}

/// AC-M1-22. A path is an item or a gene in whole segments.
#[test]
fn why_filters_by_item_and_gene() {
    let (mut m, mut b) = fixture();
    search(&mut m, &mut b, &wide(), &plan(1));
    let why = candidates(&m, &b).remove(0).1;
    let paths = |path| {
        let (rules, others) = why.select(Some(path))?;
        assert_eq!(others, 0);
        Some(rules.iter().map(|r| r.path.clone()).collect::<Vec<_>>())
    };
    assert_eq!(paths("items.1").unwrap(), ["items.1.x", "items.1.y"]);
    assert_eq!(paths("items.10").unwrap(), ["items.10.x"]);
    assert_eq!(paths("items.1.y").unwrap(), ["items.1.y"]);
    for unknown in ["items.2", "items.1.z", "items", "items.1.", "item.1", ""] {
        assert_eq!(paths(unknown), None, "{unknown}");
    }
    let (changed, others) = why.select(None).unwrap();
    assert_eq!(changed.len() + others, 3);
    assert!(changed.iter().all(|r| r.value != r.baseline));
}

/// AC-M1-22. A gated side keeps the answers it has, the baseline is the default left side, and
/// runs on other inputs or another score plan are not compared.
#[test]
fn diff_of_stored_answers() {
    let (mut m, mut b) = (Sqlite::memory().unwrap(), Memory::default());
    import(&mut m, &mut b, 7);
    let spy = Spy {
        reject_over: Some(7),
        ..Spy::default()
    };
    let run = search(&mut m, &mut b, &spy, &sized_plan(1, 3, 7));
    let of = |run| cand_id(season_id(run, 0), "a", 0).unwrap();
    let mine: Vec<_> = (0..3)
        .flat_map(|n| ["a", "b"].map(|niche| (n, niche)))
        .flat_map(|(n, niche)| (0..3).map(move |i| cand_id(season_id(run, n), niche, i).unwrap()))
        .collect();
    let diffs: Vec<_> = mine
        .iter()
        .map(|&c| reader(&m, &b).diff(&spy, None, c).unwrap())
        .collect();
    let same = &diffs[0];
    assert_eq!((same.cases, same.compared, same.changed), (7, 7, 0));
    assert_eq!(same.missing, [0, 0]);
    assert_eq!(same.gates, ["pass", "pass"]);
    assert_eq!(
        *same,
        reader(&m, &b).diff(&spy, Some(mine[0]), mine[0]).unwrap()
    );
    let names: Vec<_> = same.scopes.iter().map(|s| s.niche.as_deref()).collect();
    assert_eq!(names, [None, Some("a"), Some("b")]);
    assert_eq!(same.scopes[1].lines[0].measure, "mean");
    let refused = diffs.iter().find(|d| d.gates[1] != "pass").expect("a gate");
    assert_eq!(refused.scopes[0].score[1], None);
    assert_eq!(refused.scopes[0].lines[0].values[1], None);
    assert!(refused.scopes[0].score[0].is_some());
    assert_eq!(refused.compared + refused.missing[1], 7);

    // A side stopped early has only some answers. The wrapper loses them here, for a survivor
    // whose body is not the baseline's.
    let genome = |id| match m.read(Key(Kind::Candidate, id), 0).unwrap().fact {
        Fact::Candidate { genome_hash, .. } => genome_hash,
        other => panic!("{other:?}"),
    };
    let child = mine
        .iter()
        .zip(&diffs)
        .find(|(id, d)| d.gates[1] == "pass" && genome(**id) != genome(mine[0]))
        .map(|(id, _)| *id)
        .expect("a survivor with another value");
    let body = BodyHash::derive(spy.template(), Sha256::digest(b"6"), genome(child));
    let key = RunKey::derive(
        spy.settings().hash(),
        SandboxSettings::VERSION,
        body,
        no_input(),
        SensesHash(Sha256::digest(b"{}")),
    )
    .unwrap();
    let output = m.read(Key(Kind::Run, key.0), 0).unwrap().blob;
    let hooks = Hooks {
        lose_answers: Some(output),
        ..Hooks::default()
    };
    let watched = Watch(m, &hooks);
    let diff = reader(&watched, &b).diff(&spy, None, child).unwrap();
    assert_eq!((diff.compared, diff.missing, diff.changed), (1, [0, 6], 0));

    let mut m = watched.0;
    let reweighed = search(&mut m, &mut b, &spy, &sized_plan(2, 3, 7));
    let refused = reader(&m, &b).diff(&spy, Some(mine[0]), of(reweighed));
    assert!(
        format!("{refused:?}").contains("differ in score plan"),
        "{refused:?}"
    );
    import(&mut m, &mut b, 8);
    let later = search(&mut m, &mut b, &spy, &sized_plan(1, 3, 8));
    let refused = reader(&m, &b).diff(&spy, Some(mine[0]), of(later));
    assert!(
        format!("{refused:?}").contains("differ in train input set"),
        "{refused:?}"
    );
}

/// AC-M1-22. The size adds each number's step over its range, one for any other change, and ties
/// go by case id.
#[test]
fn sizes_of_changes() {
    let pairs: [(&str, &str, &str); 8] = [
        ("h", r#"{"n":0}"#, r#"{"n":10}"#),
        ("g", r#"{"n":5}"#, r#"{"n":5}"#),
        ("b", r#"{"n":2,"s":"x"}"#, r#"{"n":2,"s":"y"}"#),
        ("a", r#"{"n":2}"#, r#"{"n":2,"only":[]}"#),
        (
            "c",
            r#"{"n":4,"a.b":[1,{"z":true}]}"#,
            r#"{"n":9,"a.b":[1]}"#,
        ),
        ("d", r#"{"n":5}"#, r#"{"n":6}"#),
        ("e", r#"{"n":"5"}"#, r#"{"n":5}"#),
        ("f", r#"{"n":1}"#, r#"{"n":2}"#),
    ];
    let pairs: Vec<_> = pairs
        .iter()
        .map(|(c, l, r)| (*c, l.as_bytes(), r.as_bytes()))
        .collect();
    let (changed, biggest) = changes(&pairs).unwrap();
    assert_eq!(changed, 7);
    let sizes: Vec<_> = biggest.iter().map(|c| (c.case.as_str(), c.size)).collect();
    // `n` runs from 0 to 10. `c` also loses one leaf, and `e` changes a string to a number.
    assert_eq!(
        sizes,
        [("c", 1.5), ("a", 1.), ("b", 1.), ("e", 1.), ("h", 1.)]
    );
    let paths: Vec<_> = biggest[0].leaves.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(paths, [r#""a.b"[1].z"#, "n"]);
    assert_eq!(biggest[0].leaves[0].2, None);
    assert_eq!(biggest[1].leaves, [("only".into(), None, Some(json!([])))]);
}

/// AC-M1-22. An unfinished and an abandoned run are read too. Another engine or template is not.
#[test]
fn reads_an_open_run_and_refuses_another_engine() {
    let (mut m, mut b) = fixture();
    let (spy, p) = (wide(), plan(1));
    let mut queue = Queue::default();
    let mut engine = Engine {
        meta: &mut m,
        blobs: &mut b,
        queue: &mut queue,
        grower: &spy,
        simulator: &spy,
        now: 0,
    };
    let run = engine.prepare(&p, b"6", "1").unwrap();
    while engine.step(&run, 0).unwrap() != Stage::Closed {}
    let child = cand_id(season_id(run.id(), 0), "a", 1).unwrap();
    let why = reader(&m, &b).why(&spy, child).unwrap();
    m.abandon(run.id()).unwrap();
    assert_eq!(reader(&m, &b).why(&spy, child).unwrap(), why);

    let other = Reader {
        version: "2",
        ..reader(&m, &b)
    };
    assert!(matches!(
        other.why(&spy, child),
        Err(Error::EngineVersion { .. })
    ));
    let other = Spy {
        template: 1,
        ..wide()
    };
    let refused = reader(&m, &b).diff(&other, None, child);
    assert!(
        format!("{refused:?}").contains("has template"),
        "{refused:?}"
    );
}

/// AC-M1-22. `why` judges the recorded score again, so an edited gate and a lost recording are
/// refused.
#[test]
fn why_refuses_a_score_it_cannot_judge_again() {
    let (mut m, mut b) = fixture();
    let run = search(&mut m, &mut b, &wide(), &plan(1));
    let child = cand_id(season_id(run, 0), "a", 1).unwrap();
    let hooks = Hooks::default();
    let watched = Watch(m, &hooks);
    assert_eq!(
        reader(&watched, &b).why(&wide(), child).unwrap().gate,
        "pass"
    );
    // The last score read is the candidate's, after the baseline's.
    let Fact::Candidate { genome_hash, .. } =
        watched.0.read(Key(Kind::Candidate, child), 0).unwrap().fact
    else {
        panic!()
    };
    let baseline = cand_id(season_id(run, 0), "a", 0).unwrap();
    let Fact::Candidate {
        genome_hash: parent,
        ..
    } = watched
        .0
        .read(Key(Kind::Candidate, baseline), 0)
        .unwrap()
        .fact
    else {
        panic!()
    };
    assert_ne!(genome_hash, parent, "the child needs its own score");
    let spy = wide();
    let run_of = |genome| {
        let body = BodyHash::derive(spy.template(), Sha256::digest(b"6"), genome);
        let key = RunKey::derive(
            spy.settings().hash(),
            SandboxSettings::VERSION,
            body,
            no_input(),
            SensesHash(Sha256::digest(b"{}")),
        );
        Key(Kind::Run, key.unwrap().0)
    };
    let output = watched.0.read(run_of(genome_hash), 0).unwrap().blob;
    let base = watched.0.read(run_of(parent), 0).unwrap().blob;
    let score = hooks
        .reads
        .lock()
        .unwrap()
        .iter()
        .copied()
        .filter(|k| k.0 == Kind::Score)
        .find(|k| {
            let Fact::Score { run_set_hash, .. } = watched.0.read(*k, 0).unwrap().fact else {
                panic!()
            };
            let set = decode(&b.get(run_set_hash).unwrap()).unwrap();
            set["candidate"] == output.to_string() && set["baseline"] == base.to_string()
        })
        .expect("the candidate's score");
    let m = watched.0;

    let edit: Edit = Box::new(|row| {
        let mut row = row?;
        if let Fact::Score { gates, .. } = &mut row.fact {
            *gates = "edited".into();
        }
        Ok(row)
    });
    let hooks = Hooks {
        edit: Some((score, edit)),
        ..Hooks::default()
    };
    let watched = Watch(m, &hooks);
    let refused = format!("{:?}", reader(&watched, &b).why(&wide(), child));
    let name = format!("Score row {}", score.1);
    assert!(refused.contains(&name), "{refused}");
    assert!(refused.contains("does not follow"), "{refused}");

    let m = watched.0;
    let recording = m.read(score, 0).unwrap().blob;
    b.remove(recording).unwrap();
    let refused = format!("{:?}", reader(&m, &b).why(&wide(), child));
    let name = format!("blob {recording}");
    assert!(refused.contains(&name), "{refused}");
}
