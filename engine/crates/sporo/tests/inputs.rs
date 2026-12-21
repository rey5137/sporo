//! Seeded JSONL import and the train/promotion wall (AC-M1-29).
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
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
        }
    }
    fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let dir = self.0.join(".sporo");
        let mut files = BTreeMap::new();
        for entry in fs::read_dir(dir.join("blobs"))
            .unwrap()
            .chain(fs::read_dir(&dir).unwrap())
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
        &[row("a", "u"), b],
        &format!("2: SP0057 {}", case_id("b")),
    );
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
    assert_eq!(first.len(), 4);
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
