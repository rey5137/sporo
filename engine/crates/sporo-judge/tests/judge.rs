//! AC-M1-14, AC-M1-15, AC-M1-33. Loaded in-memory tables with observable owner calls.
use sporo_core::{
    genome::{GeneValue, Genome},
    hash::{InputSetHash, Sha256},
    input::Unit,
    json::{Json, canonical_json, parse},
    measure::{MeasureSet, Value},
    plan::Plan,
    streams::{Stream, bootstrap_key},
};
use sporo_judge::*;
use std::{cmp::Ordering, collections::BTreeMap};

fn plan(thrive: &str) -> Plan {
    let source = include_str!("support/plan.json").replace("SEED", "42");
    let (head, rest) = source.split_once("\"thrive\":").unwrap();
    let (_, tail) = rest.split_once("\"population\"").unwrap();
    Plan::read(format!("{head}\"thrive\":{{{thrive},\"population\"{tail}").as_bytes()).unwrap()
}
const RULES: &str = r#"
"must":[{"check":"valid","limit":4},
        {"measure":"floor","kind":"records","scope":"all","at_least":1},
        {"measure":"ceiling","kind":"records","scope":"all","at_most":1}],
"less":[{"measure":"delay","kind":"records","scope":"niche","tag":"group","weight":2},
        {"measure":"changes","kind":"output","scope":null,"scale":4,"weight":1}],
"more":[{"measure":"mean","kind":"records","scope":"all","weight":1}]"#;

fn rows() -> Vec<Unit> {
    (0..60)
        .map(|i| Unit {
            id: format!("{i:02}"),
            tags: BTreeMap::from([("group".into(), (i % 3).to_string())]),
        })
        .collect()
}
fn genome(a: i64, b: i64, c: i64) -> Genome {
    Genome::new([
        ("items.1.a", GeneValue::Int(a)),
        ("items.1.b", GeneValue::Int(b)),
        ("items.10.a", GeneValue::Int(c)),
    ])
    .unwrap()
}

#[derive(Default)]
struct Owner {
    reject: bool,
    error: bool,
    calls: Vec<String>,
    values: BTreeMap<&'static str, f64>,
    draws: Vec<Vec<usize>>,
    record: bool,
    resample: Option<f64>,
}
impl Owner {
    fn with(name: &'static str, value: f64) -> Self {
        Self {
            values: BTreeMap::from([(name, value)]),
            ..Self::default()
        }
    }
    fn simulate(&mut self) -> Result<Vec<Unit>, ()> {
        self.calls.push("simulation".into());
        Ok(rows())
    }
}
impl MeasureSet for Owner {
    type Error = ();
    fn check(&mut self, name: &str, params: &Value, _: &Value) -> Result<Option<String>, ()> {
        assert_eq!(name, "valid");
        assert_eq!(params["limit"], 4);
        assert!(params.get("check").is_none());
        self.calls.push(name.into());
        if self.error {
            return Err(());
        }
        Ok(self.reject.then(|| "invalid".into()))
    }
    fn measure(&mut self, name: &str, draws: &[Vec<usize>]) -> Result<Vec<f64>, ()> {
        self.calls.push(name.into());
        if self.record && name == "mean" {
            self.draws.extend_from_slice(draws);
        }
        Ok(draws
            .iter()
            .map(|d| {
                if name == "delay"
                    && d.len() == 20
                    && d[0] == 2
                    && let Some(&n) = self.values.get("last")
                {
                    return n;
                }
                if name == "mean"
                    && d.len() == 60
                    && d[1] != 1
                    && let Some(n) = self.resample
                {
                    return n;
                }
                self.values
                    .get(name)
                    .copied()
                    .unwrap_or(if name == "delay" { 1000. } else { 1. })
            })
            .collect())
    }
    fn measure_output(&mut self, name: &str, _: &Value) -> Result<f64, ()> {
        self.calls.push(name.into());
        Ok(self.values.get(name).copied().unwrap_or(0.))
    }
}

#[test]
fn ac_m1_14_empty_niche_precedes_all_measures() {
    let p = plan(RULES);
    let mut owner = Owner::default();
    let g = genome(0, 0, 0);
    let result = Baseline::new(&p, &Value::Null, &g, &mut owner, |port| {
        Ok(port.simulate()?.into_iter().take(2).collect())
    });
    assert!(matches!(result, Err(Error::Setup(reason)) if reason == "niche 2 has no units"));
    assert_eq!(owner.calls, ["valid", "simulation"]);
}

#[test]
fn ac_m1_14_checks_bounds_normalization_and_one_baseline() {
    let p = plan(RULES);
    let g = genome(0, 0, 0);
    let mut owner = Owner::default();
    let b = Baseline::new(&p, &Value::Null, &g, &mut owner, Owner::simulate).unwrap();
    assert_eq!(b.survivor().overall().value, 0.);
    assert_eq!(b.survivor().overall().normalized, [1.; 3]);
    let mut candidate = Owner::with("mean", 2.);
    candidate
        .values
        .extend([("delay", 500.), ("changes", 2.), ("last", 2000.)]);
    for _ in 0..2 {
        let c = b.judge(&g, &mut candidate, Owner::simulate).unwrap();
        assert_eq!(c.overall().normalized, [0.5, 1.5, 2.]);
        assert_eq!(c.overall().value, 0.375);
        assert_eq!(c.niches()["2"].value, -0.375);
    }
    assert_eq!(
        owner.calls,
        [
            "valid",
            "simulation",
            "floor",
            "ceiling",
            "delay",
            "changes",
            "mean",
            "delay",
            "delay",
            "delay"
        ]
    );
    for mut bad in [
        Owner::with("floor", 0.),
        Owner::with("ceiling", 2.),
        Owner {
            reject: true,
            ..Owner::default()
        },
    ] {
        assert!(matches!(
            b.judge(&g, &mut bad, Owner::simulate),
            Err(Error::Gate(_))
        ));
        if bad.reject {
            assert_eq!(bad.calls, ["valid"]);
        }
        assert!(!bad.calls.iter().any(|s| s == "delay"));
        assert!(matches!(
            Baseline::new(&p, &Value::Null, &g, &mut bad, Owner::simulate),
            Err(Error::Gate(_))
        ));
    }
    let mut broken = Owner {
        error: true,
        ..Owner::default()
    };
    assert_eq!(
        b.judge(&g, &mut broken, Owner::simulate),
        Err(Error::Infra(()))
    );
}

/// AC-M1-20. The recorded line values alone give every gain and score of the judge again.
#[test]
fn ac_m1_20_rescore_from_raw_values() {
    let p = plan(RULES);
    let g = genome(0, 0, 0);
    let b = Baseline::new(&p, &Value::Null, &g, &mut Owner::default(), Owner::simulate).unwrap();
    let mut candidate = Owner::with("mean", 2.);
    candidate
        .values
        .extend([("delay", 500.), ("changes", 2.), ("last", 2000.)]);
    let c = b.judge(&g, &mut candidate, Owner::simulate).unwrap();
    let gains: Vec<_> = c.overall().lines.iter().map(|line| line.gain).collect();
    assert_eq!(gains, [0.5, -0.5, 1.]);
    let mut pairs: Vec<Vec<_>> = std::iter::once(c.overall())
        .chain(c.niches().values())
        .map(|s| s.lines.iter().map(|l| (l.baseline, l.candidate)).collect())
        .collect();
    let again = rescore(&p, &pairs).unwrap();
    assert_eq!(&again[0], c.overall());
    assert!(again[1..].iter().eq(c.niches().values()));
    pairs[0][2].1 = 3.;
    assert_ne!(&rescore(&p, &pairs).unwrap()[0], c.overall());
    pairs[0].pop();
    assert_eq!(rescore(&p, &pairs), None);
    pairs.remove(0);
    assert_eq!(rescore(&p, &pairs), None);
}

/// D-80. A fossil's constants give the settings hash of the test it passed.
#[test]
fn test_constants_give_the_settings_hash() {
    assert_eq!(TEST.hash(VERSION), settings_hash());
}

#[test]
fn ac_m1_14_scale_per_scope_and_item_ties() {
    let p = plan(RULES);
    let g = genome(0, 0, 0);
    for (key, n, reason) in [
        ("last", 0., "delay in 2: baseline 0 requires"),
        ("changes", 1., "changes in all: baseline 1 refuses"),
    ] {
        let Err(Error::Setup(msg)) = Baseline::new(
            &p,
            &Value::Null,
            &g,
            &mut Owner::with(key, n),
            Owner::simulate,
        ) else {
            panic!()
        };
        assert!(msg.contains(reason), "{msg}");
    }
    let b = Baseline::new(&p, &Value::Null, &g, &mut Owner::default(), Owner::simulate).unwrap();
    let judge = |g| b.judge(&g, &mut Owner::default(), Owner::simulate).unwrap();
    let one = judge(genome(1, 1, 0));
    let other = judge(genome(0, 0, 1));
    let two = judge(genome(1, 0, 1));
    assert_eq!((one.changed(), other.changed(), two.changed()), (1, 1, 2));
    assert_eq!(rank(&one, &two, None), Ordering::Less);
    assert_eq!(rank(&one, &other, Some("1")), one.hash().cmp(&other.hash()));
    let best = b
        .judge(
            &genome(1, 0, 1),
            &mut Owner::with("mean", 2.),
            Owner::simulate,
        )
        .unwrap();
    assert_eq!(rank(&best, &one, None), Ordering::Less);
}

fn negative_baseline(key: &'static str, line: &str) {
    let p = plan(RULES);
    let g = genome(0, 0, 0);
    let mut owner = Owner::with(key, -5.);
    let result = Baseline::new(&p, &Value::Null, &g, &mut owner, Owner::simulate);
    assert_eq!(
        result.err(),
        Some(Error::Setup(format!("{line}: baseline -5 is negative")))
    );
}

#[test]
fn ac_m1_14_negative_overall_baseline() {
    negative_baseline("delay", "line 1 delay in all");
}

#[test]
fn ac_m1_14_negative_baseline_in_one_niche() {
    negative_baseline("last", "line 1 delay in 2");
}

#[test]
fn ac_m1_14_negative_baseline_with_scale() {
    negative_baseline("changes", "line 2 changes in all");
}

#[test]
fn ac_m1_14_negative_zero_candidates_and_thresholds() {
    let p = plan(RULES);
    let g = genome(0, 0, 0);
    let mut owner = Owner::with("changes", -0.);
    owner.values.insert("ceiling", -5.);
    let b = Baseline::new(&p, &Value::Null, &g, &mut owner, Owner::simulate).unwrap();
    assert_eq!(b.survivor().overall().normalized, [1.; 3]);
    let mut child = Owner::with("changes", -4.);
    child
        .values
        .extend([("delay", -1000.), ("mean", -1.), ("ceiling", -10.)]);
    let c = b.judge(&g, &mut child, Owner::simulate).unwrap();
    assert_eq!(c.overall().normalized, [-1., 0., -1.]);
    assert_eq!(c.overall().value, 0.75);
}

#[test]
fn ac_m1_33_nonfinite_gates_never_retry() {
    let p = plan(RULES);
    let g = genome(0, 0, 0);
    let b = Baseline::new(&p, &Value::Null, &g, &mut Owner::default(), Owner::simulate).unwrap();
    for n in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for (key, calls) in [("floor", 3), ("mean", 7), ("last", 10), ("changes", 6)] {
            let mut owner = Owner::with(key, n);
            assert!(matches!(
                b.judge(&g, &mut owner, Owner::simulate),
                Err(Error::Gate(_))
            ));
            assert_eq!(owner.calls.len(), calls);
        }
    }
    for (key, n) in [("mean", f64::MIN_POSITIVE), ("delay", 1.)] {
        let b = Baseline::new(
            &p,
            &Value::Null,
            &g,
            &mut Owner::with(key, n),
            Owner::simulate,
        )
        .unwrap();
        assert!(matches!(
            b.judge(&g, &mut Owner::with(key, f64::MAX), Owner::simulate),
            Err(Error::Gate(_))
        ));
    }
}

fn test(a: &mut Owner, b: &mut Owner, chunk: usize) -> Promotion {
    test_set(a, b, chunk, InputSetHash(Sha256::digest(b"paired")))
}

fn test_set(a: &mut Owner, b: &mut Owner, chunk: usize, set: InputSetHash) -> Promotion {
    let plan = plan(RULES);
    let [left, right] =
        [&mut *a, &mut *b].map(|side| play(&plan, &Value::Null, side, |_| Ok(rows())).unwrap());
    paired(&plan, &Value::Null, set, (a, left), (b, right), chunk).unwrap()
}

#[test]
fn ac_m1_15_pairs_chunks_and_matrix() {
    let mut first = None;
    let mut first_draws = None;
    let set = InputSetHash(Sha256::digest(b"paired"));
    let mut stream = Stream::new(bootstrap_key(42, set, settings_hash()));
    // Unit indices interleave groups 0, 1, 2. The first selection is the full table.
    let expected: Vec<_> = (0..60)
        .map(|slot| slot / 20 + 3 * stream.below(20) as usize)
        .collect();
    for chunk in [128, 128, 77] {
        let mut a = Owner {
            record: true,
            ..Owner::default()
        };
        let mut b = Owner {
            record: true,
            ..Owner::with("mean", 1.5)
        };
        let Promotion::Tested(v, m, whole) = test_set(&mut a, &mut b, chunk, set) else {
            panic!()
        };
        assert!(v.pass);
        assert_eq!(v.lower, 0.125);
        // The improvement is the same in every unit, so the full set and each draw agree.
        assert_eq!(whole, 0.125);
        assert_eq!(a.draws, b.draws);
        assert!(first_draws.get_or_insert_with(|| a.draws.clone()) == &a.draws);
        assert_eq!(a.draws.len(), 10001);
        assert_eq!(a.draws[1], expected);
        for d in &a.draws[1..] {
            assert_eq!(d.len(), 60);
            assert!(
                d.iter()
                    .enumerate()
                    .all(|(i, &j)| j < 60 && j % 3 == i / 20)
            );
        }
        for side in [&a, &b] {
            assert_eq!(side.calls.iter().filter(|s| *s == "changes").count(), 1);
        }
        let bytes = m.bytes();
        assert_eq!(recompute(&plan(RULES), &bytes), Ok(v));
        assert!(first.get_or_insert_with(|| bytes.clone()) == &bytes);
    }
    let other = InputSetHash(Sha256::digest(b"other set"));
    let other_draw = || {
        let mut a = Owner {
            record: true,
            ..Owner::default()
        };
        test_set(&mut a, &mut Owner::with("mean", 1.5), 128, other);
        a.draws.swap_remove(1)
    };
    let changed = other_draw();
    assert_ne!(changed, expected);
    assert_eq!(changed, other_draw());
    let mut doc = parse(&first.unwrap()).unwrap();
    let Json::Array(ref mut rows) = doc else {
        panic!()
    };
    let Json::Array(row) = &mut rows[0] else {
        panic!()
    };
    row[1] = Json::Number(0.);
    assert_eq!(
        recompute(&plan(RULES), &canonical_json(&doc).unwrap()),
        Err(MatrixError::Gain(0))
    );
    assert_eq!(recompute(&plan(RULES), b"[]"), Err(MatrixError::RowCount));
}

#[test]
fn ac_m1_15_full_gates_and_undefined_draws() {
    for n in [1., 1.1] {
        let Promotion::Tested(v, _, _) =
            test(&mut Owner::default(), &mut Owner::with("mean", n), 128)
        else {
            panic!()
        };
        assert!(!v.pass);
    }
    for key in ["floor", "last"] {
        let mut b = Owner::default();
        let mut a = Owner::with(key, 0.);
        let Promotion::No(reason) = test(&mut a, &mut b, 128) else {
            panic!()
        };
        assert!(reason.contains(if key == "floor" { "floor" } else { "delay" }));
        assert_eq!(b.calls, ["valid"], "checked, but never measured");
    }
    let mut bad = Owner {
        reject: true,
        ..Owner::default()
    };
    assert!(matches!(
        test(&mut Owner::default(), &mut bad, 128),
        Promotion::No(_)
    ));
    assert_eq!(bad.calls, ["valid"]);
    // D-72. A refused side is never simulated, and the baseline's reason comes first.
    let mut a = Owner {
        reject: true,
        ..Owner::default()
    };
    let refused = play(&plan(RULES), &Value::Null, &mut a, |_| unreachable!()).unwrap();
    assert_eq!(refused.unwrap_err(), "valid: invalid");
    assert!(matches!(
        test(&mut a, &mut Owner::default(), 128),
        Promotion::No(reason) if reason == "valid: invalid"
    ));
    for n in [0., f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut a = Owner {
            resample: Some(n),
            ..Owner::default()
        };
        let Promotion::Tested(v, m, _) = test(&mut a, &mut Owner::with("mean", 2.), 128) else {
            panic!()
        };
        assert_eq!(v.lower, f64::NEG_INFINITY);
        assert_eq!(recompute(&plan(RULES), &m.bytes()), Ok(v));
    }
}

#[test]
fn ac_m1_15_negative_full_baseline() {
    let mut a = Owner::with("mean", -5.);
    let mut b = Owner::default();
    let Promotion::No(reason) = test(&mut a, &mut b, 128) else {
        panic!("negative promotion baseline reached bootstrap")
    };
    assert_eq!(reason, "line 3 mean in all: baseline -5 is negative");
    assert_eq!(b.calls, ["valid"], "checked, but never measured");
}

#[test]
fn ac_m1_15_negative_resample_and_replay() {
    let run = || {
        let mut a = Owner {
            resample: Some(-5.),
            ..Owner::default()
        };
        let Promotion::Tested(v, m, _) = test(&mut a, &mut Owner::with("mean", 2.), 128) else {
            panic!()
        };
        assert_eq!(
            v,
            Verdict {
                lower: f64::NEG_INFINITY,
                pass: false
            }
        );
        let bytes = m.bytes();
        assert_eq!(recompute(&plan(RULES), &bytes), Ok(v));
        bytes
    };
    let bytes = run();
    assert_eq!(bytes, run());
    let Json::Array(rows) = parse(&bytes).unwrap() else {
        panic!()
    };
    let Json::Array(row) = &rows[0] else { panic!() };
    let [Json::Array(pairs), gain] = row.as_slice() else {
        panic!()
    };
    assert_eq!(
        pairs[2],
        Json::Array(vec![Json::Number(-5.), Json::Number(2.)])
    );
    assert_eq!(gain, &Json::String("-inf".into()));
}

#[test]
fn ac_m1_15_counts_and_matching_units() {
    for (n, expected) in [
        (19, Err(SizeError::Stratum("a".into(), 19))),
        (20, Err(SizeError::Total(59))),
        (21, Ok(())),
    ] {
        assert_eq!(
            check_sizes(&BTreeMap::from([("a".into(), n), ("b".into(), 39)])),
            expected
        );
    }
    let run = |a: &[Unit], b: &[Unit]| {
        paired(
            &plan(RULES),
            &Value::Null,
            InputSetHash(Sha256::digest(b"set")),
            (&mut Owner::default(), Ok(a.to_vec())),
            (&mut Owner::default(), Ok(b.to_vec())),
            100,
        )
    };
    let mut a = rows();
    assert!(matches!(run(&a[..59], &a[..59]), Err(Error::Size(_))));
    assert!(matches!(run(&a[..59], &a), Err(Error::InvalidRecords)));
    a[1].id = "01a".into();
    assert!(matches!(run(&a, &rows()), Err(Error::InvalidRecords)));
    a[1].tags.insert("other".into(), "x".into());
    a[1].id = "01".into();
    assert!(matches!(run(&a, &rows()), Err(Error::InvalidRecords)));
}
