//! AC-M1-28, FF-4, D-85. Two short seeded searches give the same rows as their fixtures, on every runner and with
//! one and four workers. `SPORO_WRITE_GOLDEN=1` writes the fixtures and then fails.
#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

#[path = "support/project.rs"]
mod project;
use project::*;

/// Part of the SimId of the second run (D-66).
const PINNED_PYTHON: &str = "3.12.10";
const UNTESTED: &str = "promotion not tested: no fresh promotion inputs";
const COMPARE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../.github/scripts/compare_stores.py"
);

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap()
}

/// The command in a simulator manifest is part of SimId, so it stays `python3` and `PATH` names the interpreter.
fn exec(root: &Path, args: &[&str]) -> Output {
    let shim = root.join("bin");
    if !shim.is_dir() {
        fs::create_dir(&shim).unwrap();
        std::os::unix::fs::symlink(python(), shim.join("python3")).unwrap();
    }
    let path = std::env::var_os("PATH").unwrap();
    let path =
        std::env::join_paths([shim].into_iter().chain(std::env::split_paths(&path))).unwrap();
    Command::new(env!("CARGO_BIN_EXE_sporo"))
        .current_dir(root)
        .args(args)
        .env("PATH", path)
        .output()
        .unwrap()
}

fn sporo(root: &Path, args: &[&str]) -> String {
    let out = exec(root, args);
    assert!(out.status.success(), "{}", text(&out));
    text(&out)
}

fn script(args: &[&Path], flags: &[&str]) -> Output {
    Command::new(python())
        .args(["-I", COMPARE])
        .args(flags)
        .args(args)
        .output()
        .unwrap()
}

fn rows_of(root: &Path, flags: &[&str]) -> String {
    let out = script(&[&root.join(".sporo")], flags);
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8(out.stdout).unwrap()
}

fn golden(files: &[(&str, &str)]) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    if std::env::var_os("SPORO_WRITE_GOLDEN").is_some() {
        for (name, actual) in files {
            fs::write(dir.join(name), actual).unwrap();
        }
        panic!("wrote the fixtures; unset SPORO_WRITE_GOLDEN and run again");
    }
    for (name, actual) in files {
        let expected = fs::read_to_string(dir.join(name)).unwrap_or_default();
        if expected != *actual {
            let line = expected
                .lines()
                .zip(actual.lines())
                .take_while(|(a, b)| a == b)
                .count();
            let at = |s: &str| s.lines().nth(line).unwrap_or("(end)").to_owned();
            panic!(
                "{name} differs at line {}\nfixture: {}\nrun:     {}",
                line + 1,
                at(&expected),
                at(actual)
            );
        }
    }
}

/// The fossil-making trial project. It works with any Python version, since its handshake states its own.
fn climb(workers: &str) -> (Project, String, String) {
    let p = Project::new("climb");
    let manifest = p.0.join("habitats/bot_matches.sim.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let pinned = text.replacen(&json!(python()).to_string(), "\"python3\"", 1);
    assert_ne!(text, pinned);
    fs::write(&manifest, pinned).unwrap();
    p.import("promotion", &rows(1));
    let report = sporo(&p.0, &["run", "setup.toml", "--workers", workers]);
    assert!(report.contains("\nfossil fossils/"), "{report}");
    let fossils: Vec<_> = fs::read_dir(p.0.join("fossils"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(fossils.len(), 1);
    let fossil = fs::read_to_string(&fossils[0]).unwrap();
    let dump = rows_of(&p.0, &["--dump", "--allow-promotion-rows"]);
    (p, dump, fossil)
}

/// Six real train rows, two for each niche.
fn locm_rows() -> Vec<Value> {
    let source: Vec<Value> = include_str!("../../sporo-grow/tests/train.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (0..6)
        .map(|n| {
            let mut row = source[n % source.len()].clone();
            let style = STYLES[n % STYLES.len()];
            row["case"] = format!("{n:064x}").into();
            row["seed"] = (n * 7919 + 1).to_string().into();
            for i in 0..row["units"].as_array().unwrap().len() {
                let id = format!("{style}-{n}-{i}");
                row["units"][i] = json!({"id":id,"tags":{"play_style":style}});
                row["input"]["ids"][i] = id.into();
            }
            row
        })
        .collect()
}

/// The real habitat and `cardgame_short.toml`, cut to a tiny size. It imports no promotion rows.
fn locm(workers: &str) -> (Scratch, String) {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("golden-{}-{n}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let root = Scratch(root.canonicalize().unwrap());
    let repo = repo();
    std::os::unix::fs::symlink(repo.join("habitats"), root.0.join("habitats")).unwrap();
    fs::create_dir(root.0.join("examples")).unwrap();
    let baseline = "examples/baseline_cards.toml";
    fs::copy(repo.join(baseline), root.0.join(baseline)).unwrap();
    fs::write(root.0.join("sporo-project.toml"), "format = 1\n").unwrap();
    let setup = fs::read_to_string(repo.join("examples/cardgame_short.toml")).unwrap();
    let mut cut = setup.clone();
    for (from, to) in [
        ("population = 20", "population = 3"),
        ("matches_per_season = 3480", "matches_per_season = 6"),
        ("seasons = 25", "seasons = 2"),
    ] {
        assert!(cut.contains(from), "{from}");
        cut = cut.replace(from, to);
    }
    fs::write(root.0.join("setup.toml"), cut).unwrap();
    let lines: Vec<_> = locm_rows().iter().map(Value::to_string).collect();
    fs::write(root.0.join("train.jsonl"), lines.join("\n")).unwrap();
    sporo(
        &root.0,
        &["inputs", "import", "--split", "train", "train.jsonl"],
    );
    let report = sporo(&root.0, &["run", "setup.toml", "--workers", workers]);
    assert!(report.contains(UNTESTED), "{report}");
    let dump = rows_of(&root.0, &["--dump"]);
    (root, dump)
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn ac_m1_28_climb_matches_its_fixture() {
    let (one, four) = std::thread::scope(|s| {
        let one = s.spawn(|| climb("1"));
        let four = climb("4");
        (one.join().unwrap(), four)
    });
    for (project, dump, fossil) in [&one, &four] {
        golden(&[("climb.jsonl", dump), ("climb.fossil.toml", fossil)]);
        // Its store holds promotion rows, so it is never compared.
        let store = project.0.join(".sporo");
        let refused = script(&[&store, &store], &[]);
        assert!(!refused.status.success());
        assert!(
            text(&refused).contains("holds promotion rows"),
            "{}",
            text(&refused)
        );
    }
}

/// Edit a copy of a finished store, past the guards that make it immutable.
fn tampered(store: &Path, name: &str, sql: &str) -> Scratch {
    let copy = Scratch(store.with_file_name(name));
    fs::create_dir_all(copy.0.join("blobs")).unwrap();
    fs::copy(store.join("store.sqlite"), copy.0.join("store.sqlite")).unwrap();
    for entry in fs::read_dir(store.join("blobs")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), copy.0.join("blobs").join(entry.file_name())).unwrap();
    }
    let code = "import sqlite3,sys\nc=sqlite3.connect(sys.argv[1])
for (n,) in c.execute(\"select name from sqlite_master where type='trigger'\").fetchall(): c.execute(f'drop trigger {n}')
assert c.execute(sys.argv[2]).rowcount == 1\nc.commit()";
    let out = Command::new(python())
        .args(["-I", "-c", code])
        .arg(copy.0.join("store.sqlite"))
        .arg(sql)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out));
    copy
}

#[test]
fn ac_m1_28_locm_matches_its_fixture_and_the_store_comparison_can_fail() {
    // The search asks the judge runner even with no promotion rows.
    runner();
    let out = Command::new(python())
        .args([
            "-I",
            "-c",
            "import platform; print(platform.python_version())",
        ])
        .output()
        .unwrap();
    let version = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        version.trim(),
        PINNED_PYTHON,
        "this run needs Python {PINNED_PYTHON}; set SPORO_TEST_PYTHON to it"
    );
    let (one, four) = std::thread::scope(|s| {
        let one = s.spawn(|| locm("1"));
        let four = locm("4");
        (one.join().unwrap(), four)
    });
    golden(&[("locm.jsonl", &one.1)]);
    golden(&[("locm.jsonl", &four.1)]);

    let (left, right) = (one.0.0.join(".sporo"), four.0.0.join(".sporo"));
    let same = script(&[&left, &right], &[]);
    let report = text(&same);
    assert!(same.status.success(), "{report}");
    assert!(report.contains("season 0 best score "), "{report}");
    assert!(report.contains("season 1 best score "), "{report}");
    for (name, sql, expected) in [
        (
            "score",
            "update scores set vector='[]' where rowid=(select min(rowid) from scores where vector!='[]')",
            "differ: scores (1 rows only in ",
        ),
        (
            "unfinished",
            "update season_progress set stage=6 where fact=(select max(fact) from season_progress)",
            "unfinished: ",
        ),
    ] {
        let other = tampered(&left, name, sql);
        let out = script(&[&left, &other.0], &[]);
        assert!(!out.status.success());
        assert!(text(&out).contains(expected), "{}", text(&out));
    }
}
