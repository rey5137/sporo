//! Independent D-51, D-73 and D-90 draw traces (AC-M1-16).
mod support;
use sporo_core::{
    genome::{GeneValue, Genome},
    hash::Sha256,
    streams::{Stream, StreamKey},
};
use sporo_organs::{
    Bounds, Error,
    breed::{Mutation, mix, mutate, parents},
    niches::Niches,
};
use std::collections::BTreeSet;
use support::{Record, genome, record};

fn stream() -> Stream {
    Stream::new(StreamKey(Sha256([0; 32])))
}

/// A plan without `mutate_step_pct`.
fn both(pct: u8) -> Mutation {
    Mutation {
        chance_pct: pct,
        step_pct: pct,
    }
}

fn trace<const N: usize>(limits: [u32; N], expected: [u32; N], run: impl Fn(&mut Stream)) {
    let mut oracle = stream();
    assert_eq!(limits.map(|n| oracle.below(n)), expected);
    let next = oracle.word();
    for _ in 0..2 {
        let mut draws = stream();
        run(&mut draws);
        assert_eq!(draws.word(), next);
    }
}

/// AC-M1-16. One, two, and ceil(5 * 41 / 100) = three eligible parents.
#[test]
fn parent_prefix_and_skip_first_draw() {
    let base = genome(10, 0, 0);
    let records: Vec<_> = (0..5)
        .map(|i| record(&base, "", i, genome(10, i as usize, 1), 5. - f64::from(i)))
        .collect();
    let bounds = base.genes().keys().map(|p| (p.clone(), 0..=12)).collect();
    let state = Niches::new(&base, &bounds, &[])
        .unwrap()
        .update(records.iter().map(Record::offer))
        .unwrap();
    let pool: Vec<_> = state.archive("").unwrap().values().collect();
    let check = |k, pct, a: usize, b: usize| {
        let run = |draws: &mut Stream| {
            assert_eq!(
                parents(&pool[..k], pct, draws).unwrap(),
                [pool[a].genome(), pool[b].genome()]
            )
        };
        match k {
            1 => trace([], [], run),
            2 => trace([2], [0], run),
            _ if pct == 20 => trace([2], [0], run),
            _ => trace([3, 2], [0, 0], run),
        }
    };
    check(1, 20, 0, 0);
    check(2, 20, 0, 1);
    check(5, 20, 0, 1);
    check(5, 41, 0, 1);
    for _ in 0..2 {
        let mut draws = stream();
        for _ in 0..3 {
            draws.word();
        }
        let mut oracle = stream();
        for _ in 0..3 {
            oracle.word();
        }
        assert_eq!([oracle.below(3), oracle.below(2)], [2, 1]);
        assert_eq!(
            parents(&pool, 41, &mut draws),
            Some([pool[2].genome(), pool[1].genome()])
        );
        assert_eq!(draws.word(), oracle.word());
    }
}

/// AC-M1-16. An equal item still consumes a coin. Prefix ids sort before their extensions.
#[test]
fn whole_items_include_equal_genes() {
    let make = |values: [i64; 6]| {
        Genome::new(
            ["1.x", "1.y", "10.x", "11.x", "a.x", "a.y"]
                .into_iter()
                .zip(values)
                .map(|(path, n)| (format!("items.{path}"), GeneValue::Int(n))),
        )
        .unwrap()
    };
    let a = make([1, 2, 3, 4, 5, 6]);
    let b = make([7, 8, 3, 9, 10, 11]);
    trace([2; 4], [0, 0, 0, 1], |s| {
        assert_eq!(mix([&a, &b], s).unwrap(), make([1, 2, 3, 4, 10, 11]))
    });
}

/// AC-M1-16. Every selected gene consumes direction then size, even at S=1.
#[test]
fn steps_clamp_without_redrawing_and_fallback_indexes_once() {
    let g = genome(3, 3, 5);
    let limits = |max| {
        g.genes()
            .keys()
            .map(|p| (p.clone(), 0..=max))
            .collect::<Bounds>()
    };
    let check = |pct, max, expected: [i64; 3], s: &mut Stream| {
        let actual = mutate(&g, &limits(max), both(pct), s).unwrap();
        assert_eq!(
            actual.genes().values().copied().collect::<Vec<_>>(),
            expected.map(GeneValue::Int)
        );
    };
    trace(
        [100, 2, 10, 100, 2, 10, 100, 2, 10],
        [54, 0, 2, 31, 1, 4, 60, 1, 6],
        |s| check(100, 10, [2, 10, 10], s),
    );
    trace([100, 100, 100, 3, 2, 1], [54, 56, 52, 2, 1, 0], |s| {
        check(0, 10, [5, 5, 6], s)
    });
    let unit = genome(2, 0, 0);
    let bounds = unit.genes().keys().map(|p| (p.clone(), 0..=1)).collect();
    trace([100, 2, 1, 100, 2, 1], [54, 0, 0, 31, 1, 0], |s| {
        assert_eq!(
            mutate(&unit, &bounds, both(100), s)
                .unwrap()
                .genes()
                .values()
                .copied()
                .collect::<Vec<_>>(),
            [GeneValue::Int(0), GeneValue::Int(1)]
        );
    });
    let low = genome(1, 0, 0);
    trace([100, 2, 1], [54, 0, 0], |s| {
        assert_eq!(
            mutate(&low, &[("items.0.x".into(), 0..=1)].into(), both(100), s).unwrap(),
            low
        )
    });
}

/// AC-M1-16. Both endpoints, integer flooring, and the full signed interval.
#[test]
fn step_support_and_wide_ranges() {
    let base = genome(1, 0, 0);
    for (range, pct, limit) in [(-11..=11, 24, 5), (i64::MIN..=i64::MAX, 100, u32::MAX)] {
        let bounds = [("items.0.x".into(), range)].into();
        let run = || {
            let (mut draws, mut oracle) = (stream(), stream());
            (0..128)
                .map(|_| {
                    if oracle.below(100) >= u32::from(pct) {
                        oracle.below(1);
                    }
                    let sign = 2 * i64::from(oracle.below(2)) - 1;
                    let size = 1 + i64::from(oracle.below(limit));
                    let actual = mutate(&base, &bounds, both(pct), &mut draws).unwrap();
                    assert_eq!(actual, genome(1, 1, sign * size));
                    size
                })
                .collect::<Vec<_>>()
        };
        let sizes = run();
        assert_eq!(sizes, run());
        if limit == 5 {
            assert!(sizes.contains(&1) && sizes.contains(&5));
        }
    }
}

/// AC-M1-16. Invalid inputs never consume draws.
#[test]
fn reject_wrong_paths_kinds_and_limits() {
    let path = "items.0.x";
    let bounds = [(path.into(), 0..=2)].into();
    for v in [
        GeneValue::Choice(0),
        GeneValue::from(0.),
        GeneValue::Int(3),
        GeneValue::Int(-1),
    ] {
        let g = Genome::new([(path, v)]).unwrap();
        trace([], [], |s| {
            assert_eq!(
                mutate(&g, &bounds, both(10), s),
                Err(Error::Gene(path.into()))
            )
        });
    }
    for wrong in [Bounds::new(), [("items.1.x".into(), 0..=2)].into()] {
        trace([], [], |s| {
            assert_eq!(
                mutate(&genome(1, 0, 0), &wrong, both(10), s),
                Err(Error::Paths)
            )
        });
    }
}

/// RFC 0006: about one number in 38 changes, by up to 8 of its 20 steps.
const WIDE_STEP: Mutation = Mutation {
    chance_pct: 3,
    step_pct: 40,
};

/// AC-M1-16, D-90. The step percent alone sets S: 40% of 20 is 8, both ways, and the bounds still hold.
#[test]
fn step_percent_sets_the_size() {
    let bounds = [("items.0.x".into(), 0..=20)].into();
    let reached = |start| {
        let run = || {
            let (mut draws, source) = (stream(), genome(1, 1, start));
            (0..512)
                .map(|_| {
                    let g = mutate(&source, &bounds, WIDE_STEP, &mut draws).unwrap();
                    let GeneValue::Int(n) = g.genes()["items.0.x"] else {
                        unreachable!()
                    };
                    n
                })
                .collect::<Vec<_>>()
        };
        let values = run();
        assert_eq!(values, run());
        values.into_iter().collect::<BTreeSet<_>>()
    };
    assert_eq!(reached(10), (2..=9).chain(11..=18).collect());
    assert_eq!(reached(1), [0].into_iter().chain(2..=9).collect());
    assert_eq!(reached(19), (11..=18).chain([20]).collect());
}

/// AC-M1-16, D-90. Each gene takes the percent of its own range: S is 8, then the cap of 2^32 - 1.
#[test]
fn step_percent_of_each_range() {
    let ranges = [0..=20, i64::MIN..=i64::MAX];
    let bounds = (0..).map(|i| format!("items.{i}.x")).zip(ranges).collect();
    let source = genome(2, 1, 10);
    let mutation = Mutation {
        chance_pct: 100,
        step_pct: 40,
    };
    trace(
        [100, 2, 8, 100, 2, u32::MAX],
        [54, 0, 0, 31, 1, 451_775_904],
        |s| {
            let g = mutate(&source, &bounds, mutation, s).unwrap();
            assert_eq!(
                g.genes().values().copied().collect::<Vec<_>>(),
                [10 - 1, 1 + 451_775_904].map(GeneValue::Int)
            );
        },
    );
}

/// AC-M1-16, D-90. The hashes and the next word were computed before the step had its own percent.
#[test]
fn equal_percents_keep_the_old_draws() {
    let source =
        Genome::new((0..38).map(|i| (format!("items.{i}.x"), GeneValue::Int(10)))).unwrap();
    let bounds = source
        .genes()
        .keys()
        .map(|p| (p.clone(), 0..=20))
        .collect::<Bounds>();
    let changed = |g: &Genome| {
        let pairs = source.genes().iter().zip(g.genes().values());
        pairs
            .filter(|((_, old), new)| old != new)
            .map(|((path, _), _)| path.clone())
            .collect::<Vec<_>>()
    };
    for _ in 0..2 {
        let mut draws = stream();
        let first = mutate(&source, &bounds, both(3), &mut draws).unwrap();
        let second = mutate(&source, &bounds, both(30), &mut draws).unwrap();
        assert_eq!(
            [&first, &second].map(|g| g.hash().0.to_string()),
            [
                "6651eaea1c162ba8bfca4eb118048b817e7d63fdd4c5a8aedd02ded51b96b54f",
                "44693e995c538edec4b335003b15bbbfed612fa4ac264f0354a93d559842fdba"
            ]
        );
        assert_eq!(draws.word(), 3078058352);
        // The chance is still 3%: a wider step moves the same two genes.
        let wide = mutate(&source, &bounds, WIDE_STEP, &mut stream()).unwrap();
        assert_eq!(changed(&first).len(), 2);
        assert_eq!(changed(&wide), changed(&first));
        assert_ne!(wide, first);
    }
}
