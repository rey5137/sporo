//! A project with a tiny raw-protocol simulator, and the commands and files of one search.
#![allow(dead_code, reason = "each test file uses its own part")]
use serde_json::{Value, json};
use sporo_core::{
    hash::{Field, InputHash, InputSetHash, Sha256, hash_tuple},
    promotion::{Action, Reply, Request},
    store::reference,
    wire::{canonical, decode},
};
use sporo_store_sqlite::Sqlite;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

#[path = "runner.rs"]
mod support;
pub use support::runner;

pub const CANARY: &str = "canary-5b1f0c";
pub const STYLES: [&str; 3] = ["combo", "fast", "slow"];
pub const NONE: &str = "promotion not tested: no fresh promotion inputs";

pub struct Project(pub PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn python() -> String {
    let exe = std::env::var("SPORO_TEST_PYTHON").unwrap_or("python3".into());
    let out = Command::new(exe)
        .args(["-I", "-c", "import sys; print(sys.executable)"])
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().into()
}

/// One unit per case. Case ids run backwards, so file order and case id order differ.
pub fn row(set: u64, i: u64) -> Value {
    json!({"case":format!("{:064x}", set * 1000 + 999 - i),"seed":(set * 7919 + i).to_string(),
        "input":{"x":i,"note":if set == 0 { "" } else { CANARY }},
        "units":[{"id":format!("unit-{set}-{i}"),"tags":{"play_style":STYLES[i as usize % 3]}}]})
}
pub fn rows(set: u64) -> Vec<Value> {
    (0..60).map(|i| row(set, i)).collect()
}
pub fn set_hash(rows: &[Value]) -> InputSetHash {
    let mut rows = rows.to_vec();
    rows.sort_by_key(|r| r["case"].as_str().unwrap().to_owned());
    let inputs: Vec<_> = rows
        .iter()
        .map(|r| {
            let bytes = canonical(r).unwrap();
            InputHash(hash_tuple("sporo/input/v1", &[Field::Bytes(&bytes)]).unwrap())
        })
        .collect();
    InputSetHash::derive(&inputs)
}

pub fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

impl Project {
    pub fn new(mode: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        runner();
        let root = std::env::temp_dir().join(format!(
            "trial-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        for dir in ["habitats", "examples", "record"] {
            fs::create_dir(root.join(dir)).unwrap();
        }
        let write = |name: &str, text: &str| fs::write(root.join(name), text).unwrap();
        write("sporo-project.toml", "format=1");
        write(
            "examples/baseline_cards.toml",
            "[creatures.1]\ncost=2\nattack=1\ndefense=1",
        );
        write("habitats/trial.py", include_str!("../fixtures/trial.py"));
        let command = json!([python(), "-I", "-S", "{dir}/trial.py", "{dir}", mode]);
        write(
            "habitats/bot_matches.sim.toml",
            &format!(
                r#"format = 1
name = "bot_matches"
version = "1"
protocol = 1
command = {command}
[simulator]
files = ["trial.py"]
[judging]
files = ["trial.py"]
summarize_input = ["x"]
[units]
tags = {{ play_style = ["combo", "fast", "slow"] }}
[[measures]]
name = "gap"
kind = "records"
scope = "all"
[[checks]]
name = "open"
params = {{ }}
[timeouts]
start_ms = 10000
case_ms = 200
call_ms = 10000
"#
            ),
        );
        let setup = include_str!("../../../../../examples/cardgame.toml");
        let (head, rest) = setup.split_once("must =").unwrap();
        let (_, tail) = rest.split_once("population = 20").unwrap();
        let setup = format!(
            "{head}must = [{{ check = \"open\" }}]\nless = [{{ measure = \"gap\", weight = 1 }}]\npopulation = 4{tail}"
        )
        .replace("matches_per_season = 3480", "matches_per_season = 3")
        .replace("seasons = 100", "seasons = 2")
        .replace("mutate_pct = 1 ", "mutate_pct = 30 ");
        write("setup.toml", &setup);
        let p = Self(root);
        let train: Vec<_> = (0..3).map(|i| row(0, i)).collect();
        assert_eq!(p.import("train", &train), "imported 3, already present 0\n");
        p
    }
    pub fn exec(&self, exe: &Path, args: &[&str]) -> Output {
        Command::new(exe)
            .current_dir(&self.0)
            .args(args)
            .env("SPORO_PARENT_ONLY", "private")
            .output()
            .unwrap()
    }
    pub fn cli(&self, args: &[&str], pass: bool) -> String {
        let out = self.exec(Path::new(env!("CARGO_BIN_EXE_sporo")), args);
        let text = text(&out);
        assert_eq!(out.status.success(), pass, "{text}");
        assert!(!text.contains(CANARY), "{text}");
        text
    }
    pub fn import(&self, split: &str, rows: &[Value]) -> String {
        self.import_as(split, rows, true)
    }
    pub fn import_as(&self, split: &str, rows: &[Value], pass: bool) -> String {
        let lines: Vec<_> = rows.iter().map(Value::to_string).collect();
        let path = self.0.join("rows.jsonl");
        fs::write(&path, lines.join("\n")).unwrap();
        let text = self.cli(&["inputs", "import", "--split", split, "rows.jsonl"], pass);
        fs::remove_file(path).unwrap();
        text
    }
    pub fn search(&self, pass: bool) -> String {
        self.cli(&["run", "setup.toml", "--workers", "2"], pass)
    }
    pub fn control(&self, words: &str) {
        fs::write(self.0.join("control"), words).unwrap();
    }
    pub fn store(&self) -> Sqlite {
        Sqlite::open(self.0.join(".sporo/store.sqlite")).unwrap()
    }
    /// Read tables no search code may expose.
    pub fn sql(&self, script: &str) -> Vec<String> {
        let code = "import sqlite3,sys\nwith sqlite3.connect('.sporo/store.sqlite') as c:\n for q in sys.argv[1].split(';'):\n  for r in c.execute(q): print('|'.join(map(str,r)))";
        let out = Command::new(python())
            .current_dir(&self.0)
            .args(["-I", "-c", code, script])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", text(&out));
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
    /// Imports have no end date yet (D-70), so give stored inputs one.
    pub fn expire(&self, rows: &[Value], end: i64) {
        self.sql("DROP TRIGGER IF EXISTS immutable_facts");
        for row in rows {
            let bytes = canonical(row).unwrap();
            let changed = self.sql(&format!(
                "UPDATE facts SET expires_at={end} WHERE id=(SELECT fact FROM inputs WHERE input_hash='{}')
                 RETURNING 1",
                InputHash(hash_tuple("sporo/input/v1", &[Field::Bytes(&bytes)]).unwrap()).0
            ));
            assert_eq!(changed, ["1"]);
        }
    }
    pub fn tests(&self) -> Vec<String> {
        self.sql("SELECT * FROM promotion_tests")
    }
    pub fn count(&self, table: &str) -> String {
        self.sql(&format!("SELECT count(*) FROM {table}")).remove(0)
    }
    pub fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut pending = vec![self.0.clone()];
        let mut files = BTreeMap::new();
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let name = path.strip_prefix(&self.0).unwrap().to_owned();
                    files.insert(name, fs::read(path).unwrap());
                }
            }
        }
        files
    }
    pub fn ask(&self, run: Sha256, action: Action) -> Reply {
        let request = Request {
            root: self.0.to_str().unwrap().into(),
            simulator: "bot_matches".into(),
            run,
            action,
        };
        let out = ask(&request.bytes());
        assert!(out.status.success() && out.stderr.is_empty());
        assert!(!text(&out).contains(CANARY));
        Reply::read(&out.stdout).unwrap()
    }
    /// The vault files of the only recorded test: the record and its matrix.
    pub fn outputs(&self) -> (Value, Vec<u8>) {
        let hash = self.sql("SELECT record_hash FROM promotion_results");
        assert_eq!(hash.len(), 1);
        let vault = self.0.join(".sporo/vault");
        let record = decode(&fs::read(vault.join(&hash[0])).unwrap()).unwrap();
        let matrix = record["matrix"].as_str();
        let bytes = matrix.map(|m| fs::read(vault.join(m)).unwrap());
        (record, bytes.unwrap_or_default())
    }
    pub fn assert_no_canary(&self) {
        let mut hidden = 0;
        for (name, bytes) in self.files() {
            let found = bytes.windows(CANARY.len()).any(|w| w == CANARY.as_bytes());
            if name.starts_with(".sporo/vault") {
                hidden += usize::from(found);
            } else {
                assert!(!found, "{name:?}");
            }
        }
        assert!(hidden >= 60, "the canary was never planted");
    }
}

pub fn ask(request: &[u8]) -> Output {
    let mut child = Command::new(runner())
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("TMPDIR", std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(request).unwrap();
    child.wait_with_output().unwrap()
}

/// The run and candidate a finished search printed.
pub fn ids(text: &str) -> (Sha256, Sha256) {
    let word = |line: &str, i: usize| {
        let line = text.lines().find(|l| l.starts_with(line)).unwrap();
        reference(line.split(' ').nth(i).unwrap()).unwrap()
    };
    (word("run ", 1), word("best candidate ", 2))
}
/// The promotion line, which ends a search. Only a pass has one more, for its fossil (D-82).
pub fn last(text: &str) -> &str {
    let mut lines = text.lines().rev();
    let line = lines.next().unwrap();
    if line.starts_with("fossil fossils/") {
        let line = lines.next().unwrap();
        assert!(line.starts_with("promotion pass "), "{text}");
        return line;
    }
    assert!(!line.starts_with("promotion pass "), "{text}");
    line
}
