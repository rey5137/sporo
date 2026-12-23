//! AC-M1-16 and AC-M1-36. Archive, schedule and blob conformance.
mod support;
use serde_json::{Value, json};
use sporo_core::{
    genome::Genome,
    hash::Sha256,
    plan::Plan,
    streams::{Purpose, SeasonSeed, Stream, StreamKey, season_seed, stream_key},
};
use sporo_organs::{
    Bounds, Error,
    niches::Niches,
    population::{Child, Kind, births},
};
use support::{Record, genome, record};

fn plan(values: &[&str]) -> Plan {
    let mut p = json!({
        "format":1, "manifest_hash":"0".repeat(64), "baseline_hash":"0".repeat(64),
        "habitat":{"name":"example","input":"units","simulate":"example","cases_per_season":60},
        "seed":{"name":"example","genes":[{"name":"x","each":"item","min":0,"max":12}]},
        "thrive":{"must":[],"less":[],"more":[{"measure":"mean","weight":1,"kind":"records","scope":"all"}],
                  "population":4},
        "breed":{"parents_top_pct":20,"mutate_pct":1,"mix_from_parents":2},
        "niches":{"by":"group","values":values},
        "run":{"project_seed":"42","seasons":10,"mode":"fast"},
        "fossil":{"every":"patch"}
    });
    if values.is_empty() {
        p["niches"]["by"] = Value::Null;
    }
    Plan::read(&serde_json::to_vec(&p).unwrap()).unwrap()
}

/// `plan` with its own step percent.
fn stepped(plan: &Plan, pct: u8) -> Plan {
    let mut p: Value = serde_json::from_slice(plan.bytes()).unwrap();
    p["breed"]["mutate_step_pct"] = pct.into();
    Plan::read(&serde_json::to_vec(&p).unwrap()).unwrap()
}

fn bounds(g: &Genome) -> Bounds {
    g.genes().keys().map(|p| (p.clone(), 0..=12)).collect()
}

/// AC-M1-16. Edges scale with baseline size. Each child enters only its own archive.
#[test]
fn cells_and_shuffled_offers() {
    for (n, edges) in [
        (40, vec![(0, 0), (3, 0), (4, 1), (35, 8), (36, 9), (40, 9)]),
        (3, vec![(0, 0), (1, 3), (2, 6), (3, 9)]),
    ] {
        let base = genome(n, 0, 0);
        let empty = Niches::new(&base, &bounds(&base), &["b".into(), "a".into()]).unwrap();
        let mut records = vec![];
        for (changed, cell) in edges {
            let r = record(&base, "a", changed as u32, genome(n, changed, 2), 1.);
            let state = empty.update([r.offer()]).unwrap();
            assert_eq!(state.archive("a").unwrap()[&cell].genome(), &r.0.genome);
            assert!(state.archive("b").unwrap().is_empty());
            records.push(r);
        }
        let state = empty.update(records.iter().map(Record::offer)).unwrap();
        assert_eq!(
            state.blob(),
            empty
                .update(records.iter().rev().map(Record::offer))
                .unwrap()
                .blob()
        );
        assert_eq!(state.archive("a").unwrap()[&0].rank().changed, 0);
        if n == 40 {
            assert_eq!(state.archive("a").unwrap()[&9].rank().changed, 36);
        }
    }
}

/// AC-M1-16. Local order differs from proposal order. Exact repeats keep the first ancestry.
#[test]
fn ties_and_proposal() {
    let base = genome(40, 0, 0);
    let empty = Niches::new(&base, &bounds(&base), &["a".into(), "b".into()]).unwrap();
    let mut pair = [genome(40, 4, 1), genome(40, 4, 2)];
    pair.sort_by_key(Genome::hash);
    let mut a = record(&base, "a", 1, pair[1].clone(), 3.);
    let b = record(&base, "a", 2, pair[0].clone(), 3.);
    let repeat = record(&base, "a", 3, pair[0].clone(), 3.);
    a.1 = 8.;
    let state = empty
        .update([repeat.offer(), a.offer(), b.offer()])
        .unwrap();
    assert_eq!(state.proposal().unwrap().birth(), &b.0.birth);
    let mut other = record(&base, "b", 1, pair[1].clone(), 1.);
    other.1 = 7.;
    other.0.birth.season = 1;
    let mut later = record(&base, "a", 4, pair[0].clone(), 5.);
    later.0.birth.season = 1;
    let next = state.update([later.offer(), other.offer()]).unwrap();
    assert_eq!(next.archive("a").unwrap()[&1].birth(), &b.0.birth);
    assert_eq!(next.proposal().unwrap().birth(), &other.0.birth);
    let mut same = record(&base, "b", 1, pair[0].clone(), 3.);
    assert_eq!(
        empty
            .update([same.offer(), b.offer()])
            .unwrap()
            .proposal()
            .unwrap()
            .birth(),
        &b.0.birth
    );
    same.0.birth.niche = "a".into();
    later.0.birth.niche = "b".into();
    later.1 = 3.;
    let old = empty
        .update([same.offer()])
        .unwrap()
        .update([later.offer()])
        .unwrap();
    assert_eq!(old.proposal().unwrap().birth(), &same.0.birth);
}

/// AC-M1-16. Compare local scores before size or overall score, including against incumbents.
#[test]
fn local_score_wins_the_cell() {
    let base = genome(40, 0, 0);
    let empty = Niches::new(&base, &bounds(&base), &["a".into()]).unwrap();
    let first = record(&base, "a", 0, base.clone(), 4.);
    let incumbent = empty.update([(&first.0, &first)]).unwrap();
    let mut better = record(&base, "a", 1, genome(40, 1, 1), 5.);
    better.0.birth.season = 1;
    better.1 = 1.;
    let winner = incumbent.update([(&better.0, &better)]).unwrap();
    assert_eq!(winner.proposal().unwrap().birth(), &better.0.birth);
    assert_eq!(incumbent.proposal().unwrap().birth(), &first.0.birth);
    better.2 = f64::NAN;
    assert_eq!(incumbent.update([better.offer()]), Err(Error::Offer));
    let older = record(&base, "b", 1, better.0.genome.clone(), 1.);
    better.0.birth.child = 2;
    better.2 = 1.;
    let both = Niches::new(&base, &bounds(&base), &["a".into(), "b".into()])
        .unwrap()
        .update([older.offer()])
        .unwrap()
        .update([better.offer()])
        .unwrap();
    assert_eq!(both.proposal().unwrap().birth(), &older.0.birth);
}

/// AC-M1-16. A bad or duplicate slot cannot partially update the snapshot.
#[test]
fn reject_bad_offers() {
    let base = genome(2, 0, 0);
    let empty = Niches::new(&base, &bounds(&base), &[]).unwrap();
    let mut r = record(&base, "", 1, genome(2, 1, 1), 1.);
    assert_eq!(
        empty.update([r.offer(), r.offer()]),
        Err(Error::Duplicate("".into(), 1))
    );
    r.3 = 2;
    assert_eq!(empty.update([r.offer()]), Err(Error::Offer));
    r.3 = 1;
    r.4 = base.hash();
    assert_eq!(empty.update([r.offer()]), Err(Error::Offer));
    r.4 = r.0.genome.hash();
    r.1 = f64::INFINITY;
    assert_eq!(empty.update([r.offer()]), Err(Error::Offer));
    r.1 = 1.;
    r.0.birth.niche = "x".into();
    assert_eq!(empty.update([r.offer()]), Err(Error::Niche("x".into())));
    assert!(empty.proposal().is_none());
}

/// AC-M1-16. Season order is global even when the conflicting slot changes cells or niches.
#[test]
fn reject_repeated_earlier_or_mixed_seasons_atomically() {
    let base = genome(10, 0, 0);
    let names = ["a".into(), "b".into()];
    let empty = Niches::new(&base, &bounds(&base), &names).unwrap();
    let first = record(&base, "a", 1, genome(10, 1, 1), 1.);
    let state = empty.update([first.offer()]).unwrap();
    let before = state.blob().unwrap();
    let mut more = record(&base, "a", 1, genome(10, 2, 1), 2.);
    assert!(state.update([more.offer()]).is_err());
    assert_eq!(state.blob().unwrap(), before);
    more.0.birth.season = 2;
    let next = state.update([more.offer()]).unwrap();
    let before = next.blob().unwrap();
    let mut other = record(&base, "b", 1, genome(10, 3, 1), 2.);
    for season in [1, 2] {
        other.0.birth.season = season;
        assert!(next.update([other.offer()]).is_err());
        assert_eq!(next.blob().unwrap(), before);
    }
    more.0.birth.season = 3;
    other.0.birth.season = 4;
    assert!(next.update([more.offer(), other.offer()]).is_err());
    assert_eq!(next.blob().unwrap(), before);
    other.0.birth.season = 3;
    other.0.birth.seed = SeasonSeed(Sha256([1; 32]));
    assert!(next.update([more.offer(), other.offer()]).is_err());
    assert_eq!(next.blob().unwrap(), before);
    assert_eq!(
        Niches::read(&before.1, &base, &bounds(&base), &names).unwrap(),
        next
    );
}

/// AC-M1-36. The same season must have one seed even across separate archives.
#[test]
fn reject_two_seeds_for_one_saved_season() {
    let base = genome(2, 0, 0);
    let names = ["a".into(), "b".into()];
    let a = record(&base, "a", 1, genome(2, 1, 1), 1.);
    let b = record(&base, "b", 1, genome(2, 1, 1), 1.);
    let empty = Niches::new(&base, &bounds(&base), &names).unwrap();
    let bytes = empty
        .update([a.offer(), b.offer()])
        .unwrap()
        .blob()
        .unwrap()
        .1;
    let mut value: Value = serde_json::from_slice(&bytes).unwrap();
    let path = &mut value["archives"]["b"]["5"]["birth"]["seed"];
    assert!(path.is_string());
    *path = json!(Sha256([1; 32]).to_string());
    let bad = serde_json::to_vec(&value).unwrap();
    assert!(Niches::read(&bad, &base, &bounds(&base), &names).is_err());
}

/// AC-M1-16. Out-of-range winners must never reach the proposal.
#[test]
fn reject_out_of_range_offer() {
    let base = genome(2, 0, 0);
    let empty = Niches::new(&base, &bounds(&base), &[]).unwrap();
    let bad = record(&base, "", 1, genome(2, 1, 999), 1.);
    assert_eq!(
        Niches::new(&bad.0.genome, &bounds(&base), &[]),
        Err(Error::Gene("items.0.x".into()))
    );
    assert_eq!(
        empty.update([bad.offer()]),
        Err(Error::Gene("items.0.x".into()))
    );
    assert!(empty.proposal().is_none());
}

/// AC-M1-16. No declared niches, no baseline stream. Fresh uses only its own stream.
#[test]
fn exact_schedule_and_fresh_steps() {
    let plan = plan(&[]);
    assert_eq!(
        (plan.population(), plan.parents_top_pct(), plan.mutate_pct()),
        (4, 20, 1)
    );
    let base = genome(1, 1, 5);
    let empty = Niches::new(&base, &bounds(&base), &[]).unwrap();
    let seed = season_seed(42, 0);
    assert!(stream_key(seed, Purpose::Fresh, "", 1).is_ok());
    assert_eq!(
        births(&plan, &empty, 1, seed, |_, _, _| unreachable!()),
        Err(Error::Empty("".into()))
    );
    let state = empty
        .update([record(&base, "", 0, base.clone(), 1.).offer()])
        .unwrap();
    let mut oracle = Stream::new(StreamKey(Sha256([0; 32])));
    assert_eq!(
        [
            oracle.below(100),
            oracle.below(1),
            oracle.below(2),
            oracle.below(1)
        ],
        [54, 0, 0, 0]
    );
    for season in [0, 1] {
        let run = || {
            let mut calls = vec![];
            let children = births(
                &plan,
                &state,
                season,
                season_seed(42, season),
                |purpose, name, child| {
                    assert!(name.is_empty());
                    calls.push((purpose, child));
                    Stream::new(StreamKey(Sha256([0; 32])))
                },
            )
            .unwrap();
            (children, calls)
        };
        let first = run();
        assert_eq!(first, run());
        let (children, calls) = first;
        use Purpose::*;
        assert_eq!(
            calls,
            if season == 0 {
                vec![(Fresh, 1), (Fresh, 2), (Fresh, 3)]
            } else {
                vec![
                    (Parents, 0),
                    (Mix, 0),
                    (Mutate, 0),
                    (Parents, 1),
                    (Mix, 1),
                    (Mutate, 1),
                    (Fresh, 2),
                    (Fresh, 3),
                ]
            }
        );
        for (i, c) in children.iter().enumerate() {
            let (kind, count) = match (season, i) {
                (0, 0) => (Kind::Baseline, 0),
                (1, 0 | 1) => (Kind::Bred, 2),
                _ => (Kind::Fresh, 1),
            };
            assert_eq!(
                (c.birth.kind, &c.birth.parents),
                (kind, &vec![base.hash(); count])
            );
            assert_eq!(
                c.genome,
                if count == 0 {
                    base.clone()
                } else {
                    genome(1, 1, 4)
                }
            );
        }
    }
}

/// AC-M1-16, D-90. Fresh and bred children both take the plan's chance and its step.
#[test]
fn births_use_the_step_percent() {
    let plan = stepped(&plan(&[]), 100);
    assert_eq!((plan.mutate_pct(), plan.mutate_step_pct()), (1, 100));
    let base = genome(1, 1, 5);
    let state = Niches::new(&base, &bounds(&base), &[])
        .unwrap()
        .update([record(&base, "", 0, base.clone(), 1.).offer()])
        .unwrap();
    let stream = || {
        let mut s = Stream::new(StreamKey(Sha256([0; 32])));
        s.word();
        s
    };
    let mut oracle = stream();
    // The chance fails, so the only gene moves up by 1 + 5 of its S = 12.
    let drawn = [100, 1, 2, 12].map(|n| oracle.below(n));
    assert_eq!(drawn, [56, 0, 1, 5]);
    for season in [0, 1] {
        let run = || {
            births(&plan, &state, season, season_seed(42, season), |_, _, _| {
                stream()
            })
            .unwrap()
        };
        let children = run();
        assert_eq!(children, run());
        let kinds: Vec<_> = children.iter().map(|c| c.birth.kind).collect();
        use Kind::*;
        assert_eq!(
            kinds,
            [[Baseline, Fresh, Fresh, Fresh], [Bred, Bred, Fresh, Fresh]][season as usize]
        );
        for c in children.iter().filter(|c| c.birth.kind != Baseline) {
            assert_eq!(c.genome, genome(1, 1, 11), "{:?}", c.birth.kind);
        }
    }
}

/// AC-M1-16, AC-M1-36. Local parent ranks, independent streams and replay after reload.
#[test]
fn frozen_niches_replay() {
    let plan = plan(&["a", "b"]);
    let base = genome(3, 0, 0);
    let empty = Niches::new(&base, &bounds(&base), &["b".into(), "a".into()]).unwrap();
    let make = |x| {
        let mut offers = vec![];
        for name in ["a", "b"] {
            let mut best = record(
                &base,
                name,
                1,
                genome(3, 1, if name == "a" { x } else { 2 }),
                1.,
            );
            best.2 = 10.;
            offers.extend([
                record(&base, name, 0, base.clone(), 2.),
                best,
                record(&base, name, 2, genome(3, 2, 3), 0.),
            ]);
        }
        empty.update(offers.iter().map(Record::offer)).unwrap()
    };
    let run = |state: &Niches, other| {
        let seed = season_seed(42, 1);
        births(&plan, state, 1, seed, |p, n, i| {
            let key = if n == "a" {
                season_seed(other, 1)
            } else {
                seed
            };
            Stream::new(stream_key(key, p, n, i).unwrap())
        })
        .unwrap()
    };
    let state = make(1);
    let bytes = state.blob().unwrap().1;
    let restored = Niches::read(&bytes, &base, &bounds(&base), plan.niches().1).unwrap();
    assert_eq!(restored, state);
    assert_eq!(restored.blob().unwrap().1, bytes);
    let children = run(&state, 42);
    assert_eq!(children, run(&restored, 42));
    for alt in [run(&make(4), 42), run(&state, 43)] {
        assert_ne!(alt[..4], children[..4]);
        assert_eq!(alt[4..], children[4..]);
    }
    for (i, Child { birth, .. }) in children.iter().enumerate() {
        assert_eq!(birth.niche, if i < 4 { "a" } else { "b" });
        assert_eq!(birth.child, (i % 4) as u32);
        if i % 4 < 2 {
            let mut draws = Stream::new(
                stream_key(birth.seed, Purpose::Parents, &birth.niche, birth.child).unwrap(),
            );
            let mut expected = [genome(3, 1, if i < 4 { 1 } else { 2 }).hash(), base.hash()];
            if draws.below(2) == 1 {
                expected.reverse();
            }
            assert_eq!(birth.parents, expected);
        }
    }
}

/// AC-M1-16, AC-M1-36. Independent SHA-256 of the canonical one-cell fixture.
#[test]
fn blob_address_hex_seed_and_large_integer_round_trip() {
    let base = genome(1, 1, i64::MAX);
    let wide = [("items.0.x".into(), 0..=i64::MAX)].into();
    let empty = Niches::new(&base, &wide, &[]).unwrap();
    let mut r = record(&base, "", 0, base.clone(), -0.);
    for seed in [Sha256([0; 32]), Sha256([255; 32])] {
        r.0.birth.seed = SeasonSeed(seed);
        let state = empty.update([r.offer()]).unwrap();
        assert_eq!(state.proposal().unwrap().overall().to_bits(), 0);
        let (hash, bytes) = state.blob().unwrap();
        assert_eq!(hash.0, Sha256::digest(&bytes));
        if seed == Sha256([0; 32]) {
            let expected = concat!(
                r#"{"archives":{"":{"0":{"birth":{"child":0,"kind":"baseline","niche":"","parents":[],"season":0,"#,
                r#""seed":"0000000000000000000000000000000000000000000000000000000000000000"},"#,
                r#""changed":0,"genes":{"items.0.x":"9223372036854775807"},"overall":0,"score":0}}},"#,
                r#""format":1,"organ":"niches"}"#,
            ).as_bytes();
            assert_eq!(bytes, expected);
            assert_eq!(hash.0, Sha256::digest(expected));
        }
        let parsed: Value = serde_json::from_slice(&bytes).unwrap();
        let cell = &parsed["archives"][""]["0"];
        assert_eq!(cell["genes"]["items.0.x"], i64::MAX.to_string());
        assert_eq!(
            cell["birth"]["seed"],
            if seed == Sha256([0; 32]) {
                "0".repeat(64)
            } else {
                "f".repeat(64)
            }
        );
        let restored = Niches::read(&bytes, &base, &wide, &[]).unwrap();
        assert_eq!(state, restored);
        assert_eq!(restored.blob().unwrap(), (hash, bytes));
    }
}

/// AC-M1-36. Format precedes body checks. Canonical tampering fails even with valid JSON.
#[test]
fn corrupt_state_is_an_error() {
    let base = genome(2, 0, 0);
    let names = ["a".into()];
    let state = Niches::new(&base, &bounds(&base), &names)
        .unwrap()
        .update([record(&base, "a", 1, genome(2, 1, 1), 1.).offer()])
        .unwrap();
    let bytes = state.blob().unwrap().1;
    let read = |bytes: &[u8]| Niches::read(bytes, &base, &bounds(&base), &names);
    assert_eq!(
        read(br#"{"format":99,"organ":false}"#),
        Err(Error::Format("niches format 99".into()))
    );
    assert!(Niches::read(&bytes, &base, &bounds(&base), &[]).is_err());
    for i in 0..bytes.len() {
        assert!(read(&bytes[..i]).is_err());
    }
    for bad in [
        vec![255],
        vec![b'['; 1000],
        [bytes.clone(), vec![b' ']].concat(),
    ] {
        assert!(read(&bad).is_err());
    }
    let original = String::from_utf8(bytes).unwrap();
    let zero = "0".repeat(64);
    assert!(original.contains(&zero));
    for seed in [
        "F".repeat(64),
        "a".repeat(63),
        "b".repeat(65),
        "g".repeat(64),
        "0".into(),
    ] {
        assert!(read(original.replace(&zero, &seed).as_bytes()).is_err());
    }
    for (before, after) in [
        (r#""organ":"niches""#, r#""organ":"breed""#),
        (r#""format":1"#, r#""extra":0,"format":1"#),
        (r#""5":{"#, r#""4":{"#),
        (r#""changed":1"#, r#""changed":0"#),
        ("items.1.x", "items.2.x"),
        (r#""score":1"#, r#""score":1e999"#),
        (r#""overall":1"#, r#""overall":null"#),
        (r#""niche":"a""#, r#""niche":"b""#),
        (r#""items.0.x":1"#, r#""items.0.x":999"#),
        (r#""kind":"fresh""#, r#""kind":"bred""#),
        (r#""items.0.x":1"#, r#""items.0.x":"1""#),
    ] {
        let bad = original.replace(before, after);
        assert_ne!(bad, original);
        assert!(read(bad.as_bytes()).is_err(), "{after}");
    }
}

/// AC-M1-16. Inspect every production module, including nested files.
#[test]
fn streams_only_come_from_the_caller() {
    fn scan(dir: &std::path::Path) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path);
            } else if path.extension().is_some_and(|s| s == "rs") {
                let src = std::fs::read_to_string(&path).unwrap();
                for term in ["season_seed", "stream_key", "Stream::new"] {
                    assert!(!src.contains(term), "{path:?}: {term}");
                }
            }
        }
    }
    scan(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .as_path(),
    );
}
