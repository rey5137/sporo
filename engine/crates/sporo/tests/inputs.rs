//! Seeded JSONL import and the train/promotion wall (AC-M1-29).
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn case_id(label: &str) -> String {
    format!("{:064x}", label.as_bytes()[0])
}

fn row(case: &str, unit: &str) -> Value {
    json!({"case":case_id(case),"seed":"18446744073709551615","input":{"x":2},
        "units":[{"id":unit,"tags":{"style":"fast"}}]})
}

impl Project {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "inputs-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("sporo-project.toml"), "format=1").unwrap();
        Self(root)
    }
    fn import(&self, split: &str, rows: &[Value], expected: &str) {
        let data = rows
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(self.0.join("nested/file.jsonl"), data).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(self.0.join("nested"))
            .args(["inputs", "import", "--split", split, "file.jsonl"])
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        if expected.starts_with("imported") {
            assert!(out.status.success(), "{err}");
            assert_eq!(
                String::from_utf8(out.stdout).unwrap(),
                format!("{expected}\n")
            );
        } else {
            assert_eq!(out.status.code(), Some(1));
            assert!(err.contains(&format!("file.jsonl:{expected}")), "{err}");
            if split == "train" && expected.contains("SP0057") {
                assert_eq!(err.trim(), "file.jsonl:2: SP0057 refused split");
            }
        }
    }
    fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let dir = self.0.join(".sporo");
        let mut files = BTreeMap::new();
        // A train import never creates the vault.
        for entry in fs::read_dir(dir.join("blobs"))
            .unwrap()
            .chain(fs::read_dir(&dir).unwrap())
            .chain(fs::read_dir(dir.join("vault")).into_iter().flatten())
        {
            let path = entry.unwrap().path();
            if path.is_file() {
                files.insert(
                    path.strip_prefix(&dir).unwrap().to_owned(),
                    fs::read(path).unwrap(),
                );
            }
        }
        files
    }
}

const ONE: &str = "imported 1, already present 0";

/// AC-M1-29. Identical rows within and across requests, with or without an explicit split.
#[test]
fn import_twice_without_duplication() {
    let p = Project::new();
    let mut a = row("a", "u");
    a["split"] = json!("train");
    p.import(
        "train",
        &[a.clone(), row("a", "u")],
        "imported 1, already present 1",
    );
    let before = p.snapshot();
    assert_eq!(before.len(), 2);
    let bytes = sporo_habitat::canonical(&a).unwrap();
    let digest = sporo_core::hash::Sha256::digest(&bytes);
    assert_eq!(before[&PathBuf::from(format!("blobs/{digest}"))], bytes);
    p.import(
        "train",
        &[a, row("a", "u")],
        "imported 0, already present 2",
    );
    assert_eq!(p.snapshot(), before);
}

/// AC-M1-29. A split change cannot move an identical case.
#[test]
fn refuse_split_change() {
    let p = Project::new();
    p.import("train", &[row("a", "u")], ONE);
    p.import(
        "promotion",
        &[row("a", "u")],
        &format!("1: SP0055 {}", case_id("a")),
    );
}

/// AC-M1-29. A shared case with different content is refused in either split.
#[test]
fn refuse_shared_case() {
    let p = Project::new();
    p.import("promotion", &[row("a", "u")], ONE);
    for split in ["train", "promotion"] {
        for key in ["seed", "input", "tags", "unit"] {
            let mut a = row("a", "u");
            match key {
                "seed" => a["seed"] = json!("7"),
                "input" => a["input"]["x"] = json!(3),
                "tags" => a["units"][0]["tags"]["style"] = json!("slow"),
                _ => a["units"][0]["id"] = json!("v"),
            }
            p.import(split, &[a], &format!("1: SP0054 {}", case_id("a")));
        }
    }
}

/// AC-M1-29. Sharing units across cases is legal only within a split.
#[test]
fn shared_unit_and_atomic_refusal() {
    let p = Project::new();
    p.import(
        "train",
        &[row("a", "u"), row("b", "u")],
        "imported 2, already present 0",
    );
    let before = p.snapshot();
    let mut c = row("c", "v");
    c["units"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"u","tags":{}}));
    p.import("promotion", &[row("d", "w"), c], "2: SP0056 u");
    assert_eq!(p.snapshot(), before);
    p.import("train", &[row("d", "w")], ONE);
}

/// AC-M1-29. Refuse mismatched row split, conflicting repeats and malformed data before creating a store.
#[test]
fn refuse_whole_file() {
    let p = Project::new();
    let mut b = row("b", "v");
    b["split"] = json!("promotion");
    p.import(
        "train",
        &[row("a", "u"), b.clone()],
        "2: SP0057 refused split",
    );
    let mut train = row("a", "u");
    train["split"] = json!("train");
    p.import(
        "promotion",
        &[train],
        &format!("1: SP0057 {} refused split", case_id("a")),
    );
    b["seed"] = json!("invalid");
    p.import("train", &[row("a", "u"), b], "2: SP0057 refused split");
    p.import(
        "train",
        &[row("a", "u"), row("a", "v")],
        &format!("2: SP0054 {}", case_id("a")),
    );
    p.import(
        "train",
        &[row("a", "u"), json!({"case":"bad"})],
        "2: SP0050 bad",
    );
    assert!(!p.0.join(".sporo").exists());
}

/// AC-M1-29. Two fresh projects produce byte-identical metadata and blobs.
#[test]
fn deterministic_import() {
    let run = || {
        let p = Project::new();
        p.import(
            "train",
            &[row("b", "v"), row("a", "u")],
            "imported 2, already present 0",
        );
        p.import("promotion", &[row("c", "w")], ONE);
        p.snapshot()
    };
    let first = run();
    // The database, two shared rows, the promotion row and the vault marker.
    assert_eq!(first.len(), 5);
    assert_eq!(first, run());
}

/// AC-M1-29. A positional array is not a JSONL case object.
#[test]
fn refuse_positional_case() {
    let p = Project::new();
    p.import("train", &[json!(["a", "1", {}, []])], "1: SP0050");
    assert!(!p.0.join(".sporo").exists());
}

/// AC-M1-29, R-CORE-15. Check the tuple framing independently and read the original seeded blobs in case order.
#[test]
fn seeded_facts_and_sorted_train_reader() {
    use sporo_core::{
        hash::{InputHash, Sha256},
        store::{Fact, MetaStore, Split},
    };
    use sporo_store_fs::Folder;
    use sporo_store_sqlite::Sqlite;

    let p = Project::new();
    let mut z = row("z", "u");
    z["split"] = json!("train");
    z["input"]["large"] = json!("long".repeat(100));
    let a = row("a", "v");
    p.import("train", std::slice::from_ref(&z), ONE);
    p.import("train", std::slice::from_ref(&a), ONE);
    let dir = p.0.join(".sporo");
    let blobs = Folder::open(dir.join("blobs")).unwrap();
    let store = Sqlite::open(dir.join("store.sqlite")).unwrap();
    let bytes = [a, z].map(|mut value| {
        let full = sporo_habitat::canonical(&value).unwrap();
        value.as_object_mut().unwrap().remove("split");
        let mut tuple = b"sporo/input/v1\0".to_vec();
        tuple.extend(sporo_habitat::canonical(&value).unwrap());
        let fact = Fact::Input {
            input_hash: InputHash(Sha256::digest(&tuple)),
            row_hash: Sha256::digest(&full),
            origin: "import".into(),
            day: String::new(),
            niche: String::new(),
            split: Split::Train,
        };
        let saved = store.read(fact.key(), 0).unwrap();
        assert_eq!(saved.expires_at, Some(i64::MAX));
        assert_eq!(saved.blob, Sha256::digest(&full));
        assert_eq!(saved.fact, fact);
        full
    });
    assert_eq!(store.train_inputs(&blobs).unwrap(), bytes);
    assert_eq!(store.train_inputs(&blobs).unwrap(), bytes);
}

/// AC-M1-29. Invalid cases cannot reserve ids and prevent a corrected import.
#[test]
fn refuse_invalid_structure() {
    let p = Project::new();
    let valid = row("a", "u");
    let unit = &valid["units"][0];
    for units in [
        json!([]),
        json!([unit, unit]),
        json!([{"id":"","tags":{}}]),
        json!([{"id":"u","tags":{"style":1}}]),
    ] {
        let mut bad = valid.clone();
        bad["units"] = units;
        p.import(
            "train",
            &[row("b", "v"), bad],
            &format!("2: SP0050 {}", case_id("a")),
        );
    }
    let mut bad = valid.clone();
    bad["case"] = json!("invalid");
    p.import("train", &[bad], "1: SP0050 invalid");
    assert!(!p.0.join(".sporo").exists());
    p.import("train", &[valid], ONE);
}

/// AC-M1-29. Reject a conflicting unit in one file before creating the store.
#[test]
fn refuse_conflicting_tags_within_file() {
    let p = Project::new();
    let mut other = row("a", "u");
    other["units"][0]["tags"]["style"] = json!("slow");
    p.import("train", &[row("b", "u"), other], "2: SP0058 u");
    assert!(!p.0.join(".sporo").exists());
}

/// AC-M1-29. A unit's original tags survive separate imports, even without access to the original blob.
#[test]
fn refuse_conflicting_tags_across_files() {
    let p = Project::new();
    p.import("train", &[row("a", "u")], ONE);
    let original = sporo_habitat::canonical(&row("a", "u")).unwrap();
    let hash = sporo_core::hash::Sha256::digest(&original);
    fs::remove_file(p.0.join(format!(".sporo/blobs/{hash}"))).unwrap();
    let before = p.snapshot();
    let mut other = row("b", "u");
    other["units"][0]["tags"]["style"] = json!("slow");
    p.import("train", &[row("c", "v"), other], "2: SP0058 u");
    assert_eq!(p.snapshot(), before);
    p.import("train", &[row("b", "u")], ONE);
}

const TRAIN: &str = "21b33519677bd62737bbdc6b2be589ec8b49acc840129373d434e337548ff20a";
const THREE: &str = "eab1d00f2c6d6bd97f6c8a886273c09413571602e9cf2fe25f134ca596f4c919";
const FOUR: &str = "2fd0d25b910d10cdadfa94073166d51f726d045d9a47a5b2caada016ce842afe";
const TRAIN_BYTES: &str = "a7d49da2b9ddf17767e74391a7bb416b4083632b7bd682a6a5df0fd4888f612c";
const PROMOTION_BYTES: &str = "2e7a32eaef911193b239bf4b6e0dbb5b47425d99f9365998a2d35fdd66b290fc";

fn fixture(hash: &str) -> String {
    format!(
        r#"[[tests]]
promotion_hash = "{hash}"
train_hash = "{TRAIN}"
setup_hash = "{}"
baseline_hash = "{}"
cards_hash = "{}"
run_id = "{}"
project_seed = 9223372036854775808
seasons = 1
genome_hash = "{}"
resamples = 1000
index = 49
minimum_gain = "0x1.999999999999ap-5"
lower = "0x0.0p+0"
whole = "0x1.0000000000000p-1"
verdict = "fail"
"#,
        "a".repeat(64),
        "b".repeat(64),
        "c".repeat(64),
        "d".repeat(64),
        "e".repeat(64)
    )
}

#[test]
fn spent_log() {
    use sporo_store_sqlite::{Sqlite, promotion::PUBLIC};
    let p = Project::new();
    let run = |file: &str| {
        assert!(
            Command::new(env!("CARGO_BIN_EXE_sporo"))
                .current_dir(&p.0)
                .args(["promotion", "import-log", file])
                .status()
                .unwrap()
                .success()
        )
    };
    run("--public-only");
    let store = Sqlite::open(p.0.join(".sporo/store.sqlite")).unwrap();
    assert!(store.promotion_set_spent(PUBLIC).unwrap());
    let log = p.0.join("log.toml");
    for bad in [
        fixture(FOUR).replace("index = 49\n", ""),
        fixture(FOUR).replace("fail", "pass"),
        fixture(FOUR).replace("index = 49", "index = 1000"),
        fixture(THREE),
    ] {
        fs::write(&log, format!("{}\n{bad}", fixture(THREE))).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(&p.0)
            .args(["promotion", "import-log", "log.toml"])
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!store.promotion_set_spent(THREE).unwrap());
    }
    fs::write(&log, fixture(THREE)).unwrap();
    for _ in 0..2 {
        run("log.toml");
        assert_eq!(
            store.guard_new_promotion(THREE).unwrap_err().code(),
            "SP0059"
        );
    }
    let settings = |hash: &str| store.test_settings_hash(hash).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for _ in 0..2 {
        assert!(
            Command::new("python3")
                .arg("-I")
                .arg(root.join("habitats/locm/export.py"))
                .arg(&log)
                .arg(&p.0)
                .status()
                .unwrap()
                .success()
        );
        let data = fs::read_to_string(p.0.join("promotion.jsonl")).unwrap();
        let row: Value = serde_json::from_str(data.lines().next().unwrap()).unwrap();
        let fresh = row["input"]["set_hash"].as_str().unwrap();
        assert_eq!(fresh, FOUR);
        assert_ne!(fresh, THREE);
        store.guard_new_promotion(fresh).unwrap();
    }
    // AC-M1-30. The owner names the seed of each next set. A spent or reserved seed writes nothing.
    let export = |seed: &str, dir: &str| {
        let out = Command::new("python3")
            .arg("-I")
            .arg(root.join("habitats/locm/export.py"))
            .args(["--seed", seed])
            .args([log.as_path(), &p.0.join(dir)])
            .output()
            .unwrap();
        let text = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.success(), text.is_empty(), "{text}");
        text
    };
    assert!(export("3", "none").contains("seed 3 is spent"));
    for bad in ["2", "0", "-4", "next", "4.5"] {
        assert!(export(bad, "none").contains("--seed"), "{bad}");
    }
    assert!(!p.0.join("none").exists());
    export("4", "four");
    export("5", "five");
    let read = |file: &str| fs::read_to_string(p.0.join(file)).unwrap();
    assert_eq!(read("four/promotion.jsonl"), read("promotion.jsonl"));
    assert_eq!(read("five/train.jsonl"), read("train.jsonl"));
    let five = read("five/promotion.jsonl");
    assert!(five.lines().count() > 0 && !five.contains(THREE) && !five.contains(FOUR));
    // The exporter is not part of the simulator, so a new option changes no SimId.
    let manifest = include_str!("../../../../habitats/bot_matches.sim.toml");
    assert!(manifest.contains("locm/run.py") && !manifest.contains("export.py"));
    fs::write(
        &log,
        fixture(FOUR).replace("9223372036854775808", "9223372036854775809"),
    )
    .unwrap();
    run("log.toml");
    assert_ne!(settings(THREE), settings(FOUR));
}

const WIDE_TRAIN: &str = "9da2941ef8f19c2f89522dae853737cd0fdb1c5e1f78cd651831698c71deeb22";

/// D-87, D-91. The wide sets and their refusals. Every promotion seed here is from 10^9 up, so no real set is drawn.
/// The default export keeps its bytes, which `locm` checks.
#[test]
fn wide_sets() {
    let p = Project::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();
    let export = |args: &[&str], dir: &str| {
        let out = Command::new("python3")
            .arg("-I")
            .arg(root.join("habitats/locm/export.py"))
            .args(args)
            .args([Path::new(""), &p.0.join(dir)])
            .output()
            .unwrap();
        let text = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.success(), text.is_empty(), "{text}");
        text
    };
    let read = |file: &str| fs::read_to_string(p.0.join(file)).unwrap();
    let python = |code: &str| {
        let out = Command::new("python3")
            .args(["-I", "-c"])
            .arg(format!(
                "import sys\nsys.path[:0]=['habitats/locm']\nimport export, wide\n{code}"
            ))
            .arg(p.0.join("patched"))
            .current_dir(&root)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let seed = ["--wide", "--seed", "1000000000"];
    export(&seed, "one");
    export(&seed, "two");
    let mut decks = Vec::new();
    let mut match_seeds = Vec::new();
    for name in ["train", "promotion"] {
        let data = read(&format!("one/{name}.jsonl"));
        assert_eq!(data, read(&format!("two/{name}.jsonl")));
        let mut styles = BTreeMap::new();
        let mut pairs = BTreeMap::<(u64, u64), Vec<u64>>::new();
        let mut seeds = BTreeSet::new();
        for line in data.lines() {
            let row: Value = serde_json::from_str(line).unwrap();
            assert_eq!(row["split"], name);
            assert_eq!(row["input"]["set_hash"] == WIDE_TRAIN, name == "train");
            assert!(seeds.insert(row["seed"].as_str().unwrap().to_owned()));
            let number = |n: usize| row["input"]["numbers"][n].as_u64().unwrap();
            pairs
                .entry((number(0), number(1)))
                .or_default()
                .push(row["input"]["first"].as_u64().unwrap());
            for unit in row["units"].as_array().unwrap() {
                styles.insert(
                    unit["id"].as_str().unwrap().to_owned(),
                    unit["tags"]["play_style"].as_str().unwrap().to_owned(),
                );
            }
        }
        let per_style = if name == "train" { 40 } else { 100 };
        let decks_in_set = 3 * per_style;
        assert_eq!(seeds.len(), decks_in_set * (decks_in_set - 1));
        assert_eq!(pairs.len(), seeds.len() / 2);
        assert!(pairs.values().all(|first| first == &[0, 1]));
        for style in ["combo", "fast", "slow"] {
            assert_eq!(styles.values().filter(|s| *s == style).count(), per_style);
        }
        decks.push(styles.into_keys().collect::<BTreeSet<_>>());
        match_seeds.push(seeds);
    }
    // The MVP 0 train set, the public set and the spent one.
    export(&[], "default");
    let (ok, old, err) = python(
        "from hashlib import sha256\n\
         for s in wide.earlier():\n for d in s.decks: print(sha256(bytes(d.cards)).hexdigest())",
    );
    assert!(ok, "{err}");
    let old: BTreeSet<_> = old.lines().map(str::to_owned).collect();
    assert_eq!(old.len(), 30 + 60 + 60);
    for name in ["train", "promotion"] {
        for line in read(&format!("default/{name}.jsonl")).lines() {
            let row: Value = serde_json::from_str(line).unwrap();
            for unit in row["units"].as_array().unwrap() {
                assert!(old.contains(unit["id"].as_str().unwrap()));
            }
            assert!(!match_seeds[1].contains(row["seed"].as_str().unwrap()));
        }
    }
    assert!(decks[1].is_disjoint(&decks[0]));
    assert!(decks[1].is_disjoint(&old));
    assert!(match_seeds[1].is_disjoint(&match_seeds[0]));

    // Chance never repeats a deck, so exclude the very set that would be drawn to reach the rejection.
    let (ok, _, err) = python(
        "a = wide.wide('promotion', 10**9)\n\
         b = wide.wide('promotion', 10**9, (a,))\n\
         assert not {d.cards for d in a.decks} & {d.cards for d in b.decks}\n\
         c = wide.wide('promotion', 10**9, (wide.Inputs('promotion', 10**9, (), a.pairings),))\n\
         assert c.decks == a.decks\n\
         assert not {p.match_seed for p in a.pairings} & {p.match_seed for p in c.pairings}\n\
         assert wide.FIRST_PROMOTION_SEED == 4",
    );
    assert!(ok, "{err}");

    // The exporter hands the draw every set that a wide promotion deck may not equal.
    let (ok, _, err) = python(&format!(
        "train, draw, got = wide.wide('train', 1), wide.wide, []\n\
         wide.wide = lambda n, s, e=(): got.append([i.set_hash for i in e]) or draw(n, s, e)\n\
         export.promotion(train, None, 10**9, True)\n\
         old = [wide.generate(n, s).set_hash for n, s in (('train', 1), ('promotion', 2), ('promotion', 3))]\n\
         assert got == [['{WIDE_TRAIN}', *old]], got"
    ));
    assert!(ok, "{err}");

    // The CI search gets no promotion file, not even one that an earlier export left.
    for _ in 0..2 {
        export(&["--wide", "--train-only"], "one");
        assert!(!p.0.join("one/promotion.jsonl").exists());
        assert_eq!(read("one/train.jsonl"), read("two/train.jsonl"));
    }
    for bad in ["3", "2"] {
        let text = export(&["--wide", "--seed", bad], "none");
        assert!(text.contains("--seed"), "{bad} {text}");
    }
    let spent: Value =
        serde_json::from_str(read("two/promotion.jsonl").lines().next().unwrap()).unwrap();
    fs::write(
        p.0.join("log.toml"),
        fixture(spent["input"]["set_hash"].as_str().unwrap()),
    )
    .unwrap();
    let out = Command::new("python3")
        .arg("-I")
        .arg(root.join("habitats/locm/export.py"))
        .args(seed)
        .args([p.0.join("log.toml"), p.0.join("none")])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("seed 1000000000 is spent"));
    let (ok, _, err) = python(
        "from pathlib import Path\n\
         wide.TRAIN_HASH = '0' * 64\n\
         export.export(Path(sys.argv[1]), wide_sets=True, train_only=True)",
    );
    assert!(!ok && err.contains("is not the committed"), "{err}");
    assert!(!p.0.join("none").exists() && !p.0.join("patched").exists());
}

/// AC-M1-07. Winner and turns match MVP 0 on every 31st train pairing, with one unit record for each deck.
#[test]
fn locm() {
    use sporo_habitat::{Case, Habitat, ProcessSimulator};
    use sporo_store_sqlite::Sqlite;
    let p = Project::new();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();
    let dir = root.join("habitats");
    fs::create_dir(p.0.join("examples")).unwrap();
    for file in ["examples/cardgame.toml", "examples/baseline_cards.toml"] {
        fs::copy(root.join(file), p.0.join(file)).unwrap();
    }
    let setup = p.0.join("examples/cardgame.toml");
    let text = fs::read_to_string(&setup).unwrap();
    let sampled = text.replace("matches_per_season = 3480", "matches_per_season = 113");
    fs::write(&setup, sampled).unwrap();
    for name in ["habitats", "sdk"] {
        std::os::unix::fs::symlink(root.join(name), p.0.join(name)).unwrap();
    }
    let python = |args: &[&str]| {
        let out = Command::new("python3")
            .arg("-I")
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    };
    for _ in 0..2 {
        python(&["habitats/locm/export.py", "", p.0.to_str().unwrap()]);
        for (name, hash, set) in [
            ("train.jsonl", TRAIN_BYTES, TRAIN),
            ("promotion.jsonl", PROMOTION_BYTES, THREE),
        ] {
            let bytes = fs::read(p.0.join(name)).unwrap();
            assert_eq!(sporo_core::hash::Sha256::digest(&bytes).to_string(), hash);
            let first: Value =
                serde_json::from_slice(bytes.split(|b| *b == 10).next().unwrap()).unwrap();
            assert_eq!(first["input"]["set_hash"], set);
        }
    }
    python(&[
        "-c",
        r#"
import sys,math,json
sys.path[:0]=["sdk/python","habitats/locm"]
import measures
with open(sys.argv[1]) as data:
    case=json.loads(next(data))
case["result"]={"winner":1}
rows=measures.summarize([case])
assert math.isnan(measures.played([rows[i] for i in [0,0]]))
"#,
        p.0.join("train.jsonl").to_str().unwrap(),
    ]);
    for (split, count) in [("train", 113), ("promotion", 120)] {
        let path = p.0.join(format!("{split}.jsonl"));
        let data = fs::read_to_string(&path).unwrap();
        let sample = data
            .lines()
            .step_by(if split == "train" { 31 } else { 89 })
            .take(count)
            .collect::<Vec<_>>();
        fs::write(path, sample.join("\n")).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(&p.0)
            .args([
                "inputs",
                "import",
                "--split",
                split,
                &format!("{split}.jsonl"),
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8(out.stdout)
                .unwrap()
                .starts_with(&format!("imported {count},"))
        );
    }
    let store = Sqlite::open(p.0.join(".sporo/store.sqlite")).unwrap();
    let blobs = sporo_store_fs::Folder::open(p.0.join(".sporo/blobs")).unwrap();
    let mut stored = store.train_inputs(&blobs).unwrap();
    stored.sort();
    let mut expected: Vec<_> = fs::read_to_string(p.0.join("train.jsonl"))
        .unwrap()
        .lines()
        .map(|s| s.as_bytes().to_vec())
        .collect();
    expected.sort();
    assert!(stored == expected);
    for line in fs::read_to_string(p.0.join("promotion.jsonl"))
        .unwrap()
        .lines()
    {
        let row: Value = serde_json::from_str(line).unwrap();
        // INV-2, D-79. The row is in the vault and never in the shared blobs.
        let digest = sporo_core::hash::Sha256::digest(line.as_bytes()).to_string();
        let stored = fs::read(p.0.join(".sporo/vault").join(&digest)).unwrap();
        assert_eq!(stored, line.as_bytes());
        assert!(!p.0.join(".sporo/blobs").join(digest).exists());
        assert_eq!(row["input"]["set_hash"], THREE);
        assert!(store.promotion_case(row["case"].as_str().unwrap()).unwrap());
        assert!(
            store
                .promotion_unit(row["units"][0]["id"].as_str().unwrap())
                .unwrap()
        );
    }
    let raw = fs::read(dir.join("bot_matches.sim.toml")).unwrap();
    let manifest = sporo_plan::manifest(&raw, "bot_matches").unwrap();
    let habitat = Habitat::read(&dir, manifest.data()).unwrap();
    let baseline: toml::Value =
        toml::from_str(&fs::read_to_string(root.join("examples/baseline_cards.toml")).unwrap())
            .unwrap();
    let baseline = serde_json::to_value(baseline).unwrap();
    let cases: Vec<Case> = fs::read_to_string(p.0.join("train.jsonl"))
        .unwrap()
        .lines()
        .map(|s| {
            let mut v: Value = serde_json::from_str(s).unwrap();
            Case::parse_row(&mut v).unwrap().0
        })
        .collect();
    let mut full = manifest.data().clone();
    full["judging"]
        .as_object_mut()
        .unwrap()
        .remove("summarize_input");
    let unprojected = Habitat::read(&dir, &full).unwrap();
    let direct: Vec<Value> =
        serde_json::from_slice(&python(&["habitats/locm/parity.py", "31"])).unwrap();
    for _ in 0..2 {
        let mut sim = ProcessSimulator::start(&habitat, &baseline, &cases[0].case).unwrap();
        let results = sim.simulate(&cases).unwrap();
        assert_eq!(results, direct);
        // AC-M1-05, AC-M1-34. Compare every unit and both record measures.
        let score = |sim: &mut ProcessSimulator<'_>| {
            let table = sim.summarize(&cases, &results).unwrap();
            assert_eq!(table.rows().len(), 30);
            let rows = table.canonical_rows().unwrap();
            sim.table(table).unwrap();
            let scores = ["distance_from_50pct_win_rate", "decks_played"]
                .map(|name| sim.measure(name, &[(0..30).collect()]).unwrap());
            (rows, scores)
        };
        let mut original =
            ProcessSimulator::start(&unprojected, &baseline, &cases[0].case).unwrap();
        assert_eq!(score(&mut sim), score(&mut original));
        original.finish().unwrap();
        sim.finish().unwrap();
    }
    let mut tuned = baseline.clone();
    tuned["creatures"]["1"]["attack"] = json!(5);
    tuned["creatures"]["1"]["cost"] = json!(2);
    for _ in 0..2 {
        let mut sim = ProcessSimulator::start(&habitat, &tuned, &cases[0].case).unwrap();
        assert_eq!(
            sim.measure_output("changes_from_current_cards", &baseline)
                .unwrap(),
            4.0
        );
        for limit in [0, 1] {
            assert_eq!(
                sim.check("cards_changed_at_most", &json!({"value":limit}), &baseline)
                    .unwrap()["pass"],
                limit == 1
            );
        }
        sim.finish().unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
        .current_dir(&p.0)
        .args(["habitat", "check", "examples/cardgame.toml"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// AC-M1-15. Counts survive duplicate imports and do not need a readable blob store.
#[test]
fn ac_m1_15_plan_check_counts_only() {
    let p = Project::new();
    fs::create_dir(p.0.join("habitats")).unwrap();
    fs::create_dir(p.0.join("examples")).unwrap();
    for name in [
        "habitats/bot_matches.sim.toml",
        "examples/baseline_cards.toml",
    ] {
        fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../..")
                .join(name),
            p.0.join(name),
        )
        .unwrap();
    }
    let setup = include_str!("../../../../examples/cardgame.toml");
    let save = |text: &str| fs::write(p.0.join("setup.toml"), text).unwrap();
    save(setup);
    let check = |ok: bool, needle: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(&p.0)
            .args(["plan", "check", "setup.toml"])
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.success(), ok, "{text}");
        assert!(text.contains(needle), "{text}");
        text
    };
    check(true, "sizes not checked");
    assert!(!p.0.join(".sporo").exists());
    p.import(
        "train",
        &[row("t", "train")],
        "imported 1, already present 0",
    );
    check(true, "sizes not checked");
    let batch = |label: &str, style: &str, n: usize| {
        let mut v = row(label, "unused");
        v["units"] = Value::Array(
            (0..n)
                .map(|i| json!({"id":format!("{label}-{i}"),"tags":{"play_style":style}}))
                .collect(),
        );
        p.import("promotion", &[v.clone()], "imported 1, already present 0");
        p.import(
            "promotion",
            std::slice::from_ref(&v),
            "imported 0, already present 1",
        );
        v
    };
    let a = batch("a", "combo", 20);
    // Simulate a V1 store created before the derived tag index existed.
    assert!(Command::new("python3")
        .current_dir(&p.0)
        .args(["-c", "import sqlite3; sqlite3.connect('.sporo/store.sqlite').execute('DROP TABLE promotion_tags')"])
        .status().unwrap().success());
    check(false, "reimport promotion inputs");
    batch("b", "fast", 20);
    // The index now exists but is still missing the first batch.
    check(false, "reimport promotion inputs");
    p.import("promotion", &[a], "imported 0, already present 1");
    check(false, "SP0067 promotion stratum slow has 0");
    batch("c", "slow", 19);
    check(false, "SP0067 promotion stratum slow has 19");
    save(&format!(
        "{}[run]{}",
        setup.split("[niches]").next().unwrap(),
        setup.split("[run]").nth(1).unwrap()
    ));
    check(false, "SP0068 promotion total 59");
    batch("d", "slow", 1);
    fs::rename(p.0.join(".sporo/blobs"), p.0.join("offline")).unwrap();
    check(true, "sizes checked");
    save(setup);
    check(true, "sizes checked");
    assert!(!p.0.join(".sporo/blobs").exists());
    fs::rename(p.0.join("offline"), p.0.join(".sporo/blobs")).unwrap();
    batch("private-unit", "private-style", 2);
    let err = check(
        false,
        "2 promotion units have an undeclared play_style value",
    );
    for forbidden in ["reimport", "private-unit", "private-style"] {
        assert!(!err.contains(forbidden), "{err}");
    }
}
