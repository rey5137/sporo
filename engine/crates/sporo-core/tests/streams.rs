//! Engine seed and stream vectors (AC-M1-02, AC-DET-02).

use serde_json::{Value, json};
use sporo_core::decimal::Seed;
use sporo_core::genome::{GeneValue, Genome};
use sporo_core::hash::{InputSetHash, SettingsHash, Sha256, TupleError};
use sporo_core::streams::{
    Purpose, Stream, bootstrap_key, case_rng_key, precheck_key, season_seed, stream_key,
};
use std::collections::BTreeMap;

fn vectors(expected: &Value) -> Value {
    let project = Seed(0xfedc_ba98_7654_3210);
    let season_no = 0x0102_0304;
    let niche = "reef-猫";
    let child = 0x4050_6070;
    let promotion = Sha256::digest(b"promotion set");
    let settings = Sha256::digest(b"test settings");
    let season = season_seed(project.0, season_no);
    let key = |purpose| stream_key(season, purpose, niche, child).unwrap();
    let keys = [
        (Purpose::Fresh, "fresh"),
        (Purpose::Parents, "parents"),
        (Purpose::Mix, "mix"),
        (Purpose::Mutate, "mutate"),
        (Purpose::Recheck, "recheck"),
    ]
    .map(|(purpose, label)| {
        assert_eq!(purpose.name(), label, "{purpose:?}");
        let hex = key(purpose).0.to_string();
        assert_eq!(expected["stream_keys"][label], hex, "{label}");
        (label, hex)
    });

    // Restart the same stream for each row so each vector can be replayed alone.
    let start = || Stream::new(key(Purpose::Fresh));
    let mut stream = start();
    let words: [u32; 16] = std::array::from_fn(|_| stream.word());
    let below = [1, 2, 3, 7, 1000, (1 << 31) + 1, u32::MAX].map(|n| {
        let mut stream = start();
        let draws: [u32; 16] = std::array::from_fn(|_| stream.below(n));
        (n.to_string(), draws)
    });
    let mut shuffled: Vec<_> = (0..20).collect();
    start().shuffle(&mut shuffled);

    let case_rng = [0, 1 << 53, (1 << 53) + 1, u64::MAX].map(|seed| {
        let key = case_rng_key(seed);
        let mut stream = Stream::new(key);
        let words: [u32; 4] = std::array::from_fn(|_| stream.word());
        let mut items: Vec<_> = (0..8).collect();
        Stream::new(key).shuffle(&mut items);
        json!({
            "seed": Seed(seed),
            "key": key.0.to_string(),
            "words": words,
            "below": Stream::new(key).below((1 << 31) + 1),
            "shuffle": items,
        })
    });

    json!({
        "case_rng": case_rng,
        "project_seed": project,
        "season_no": season_no,
        "season_seed": season.0.to_string(),
        "niche": niche,
        "child": child,
        "stream_keys": BTreeMap::from(keys),
        "precheck_key": precheck_key(project.0).0.to_string(),
        "promotion_set": promotion.to_string(),
        "test_settings": settings.to_string(),
        "bootstrap_key": bootstrap_key(project.0, InputSetHash(promotion), SettingsHash(settings)).0.to_string(),
        "purpose": "fresh",
        "words": words,
        "below": BTreeMap::from(below),
        "shuffle": shuffled,
    })
}

/// AC-M1-02. The same committed vectors run on both CI platforms.
#[test]
fn streams_match_pinned_vectors() {
    let expected: Value = serde_json::from_str(include_str!("vectors/streams.json")).unwrap();
    let actual = vectors(&expected);
    assert_eq!(actual, vectors(&expected));
    assert_eq!(actual, expected);
}

/// AC-M1-02. Fisher–Yates has no step for an empty slice or a singleton.
#[test]
fn short_shuffles_consume_no_words() {
    let run = || {
        let mut stream = Stream::new(precheck_key(42));
        let mut values = ["single"];
        stream.shuffle(&mut values[..0]);
        stream.shuffle(&mut values);
        (values, stream.word())
    };
    let result = run();
    assert_eq!(result, run());
    assert_eq!(result, (["single"], Stream::new(precheck_key(42)).word()));
}

/// AC-DET-02, AC-M1-02. Compare the child genes and the draws that supplied them.
#[test]
fn renaming_one_niche_leaves_other_children_byte_identical() {
    let build = |niches: [&str; 2]| {
        let season = season_seed(93, 4);
        niches.map(|niche| {
            (0..8)
                .map(|child| {
                    let key = stream_key(season, Purpose::Fresh, niche, child).unwrap();
                    let mut stream = Stream::new(key);
                    let draws =
                        ["attack", "cost", "defense"].map(|name| (name, stream.below(1000)));
                    let bytes = draws.map(|(_, value)| value.to_le_bytes());
                    let genome = Genome::new(
                        draws.map(|(name, value)| (name, GeneValue::Int(i64::from(value)))),
                    )
                    .unwrap();
                    (bytes, genome)
                })
                .collect::<Vec<_>>()
        })
    };
    let original = build(["reef", "forest"]);
    let renamed = build(["coast", "forest"]);
    assert_eq!(original, build(["reef", "forest"]));
    assert_eq!(renamed, build(["coast", "forest"]));
    assert_ne!(original[0], renamed[0]);
    assert_ne!(original[1][0], original[1][1]);
    assert_eq!(original[1], renamed[1]);
}

/// AC-M1-02. D-62 bounds the UTF-8 bytes of a niche, not its character count.
#[test]
fn stream_key_checks_niche_length() {
    let derive = |n| stream_key(season_seed(7, 1), Purpose::Mix, &"猫".repeat(n), 0);
    assert_eq!(derive(85), derive(85));
    assert!(derive(85).is_ok());
    assert_eq!(derive(86), derive(86));
    assert_eq!(derive(86), Err(TupleError::NameTooLong));
}
