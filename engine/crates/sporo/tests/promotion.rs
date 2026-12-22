//! AC-M1-15, AC-M1-19, AC-M1-30. Real searches with the spawned promotion runner on a tiny simulator.
use serde_json::{Value, json};
use sporo_core::{
    hash::{Field, InputHash, InputSetHash, Sha256, hash_tuple},
    promotion::{Action, Refusal, Reply, Request, Tested, Verdict},
    season::{Progress, Stage, season_id},
    store::{BlobStore, DecisionLog, Error, Fact, Key, Kind, MetaStore, Split, reference},
    wire::{canonical, decode, decode_f64},
};
use sporo_store_fs::Folder;
use sporo_store_sqlite::Sqlite;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

#[path = "support/runner.rs"]
mod support;
use support::runner;

const CANARY: &str = "canary-5b1f0c";
const STYLES: [&str; 3] = ["combo", "fast", "slow"];
const NONE: &str = "promotion not tested: no fresh promotion inputs";

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn python() -> String {
    let exe = std::env::var("SPORO_TEST_PYTHON").unwrap_or("python3".into());
    let out = Command::new(exe)
        .args(["-I", "-c", "import sys; print(sys.executable)"])
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().into()
}

/// One unit per case. Case ids run backwards, so file order and case id order differ.
fn row(set: u64, i: u64) -> Value {
    json!({"case":format!("{:064x}", set * 1000 + 999 - i),"seed":(set * 7919 + i).to_string(),
        "input":{"x":i,"note":if set == 0 { "" } else { CANARY }},
        "units":[{"id":format!("unit-{set}-{i}"),"tags":{"play_style":STYLES[i as usize % 3]}}]})
}
fn rows(set: u64) -> Vec<Value> {
    (0..60).map(|i| row(set, i)).collect()
}
fn set_hash(rows: &[Value]) -> InputSetHash {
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

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

impl Project {
    fn new(mode: &str) -> Self {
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
        write("habitats/trial.py", include_str!("fixtures/trial.py"));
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
        let setup = include_str!("../../../../examples/cardgame.toml");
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
    fn exec(&self, exe: &Path, args: &[&str]) -> Output {
        Command::new(exe)
            .current_dir(&self.0)
            .args(args)
            .env("SPORO_PARENT_ONLY", "private")
            .output()
            .unwrap()
    }
    fn cli(&self, args: &[&str], pass: bool) -> String {
        let out = self.exec(Path::new(env!("CARGO_BIN_EXE_sporo")), args);
        let text = text(&out);
        assert_eq!(out.status.success(), pass, "{text}");
        assert!(!text.contains(CANARY), "{text}");
        text
    }
    fn import(&self, split: &str, rows: &[Value]) -> String {
        self.import_as(split, rows, true)
    }
    fn import_as(&self, split: &str, rows: &[Value], pass: bool) -> String {
        let lines: Vec<_> = rows.iter().map(Value::to_string).collect();
        let path = self.0.join("rows.jsonl");
        fs::write(&path, lines.join("\n")).unwrap();
        let text = self.cli(&["inputs", "import", "--split", split, "rows.jsonl"], pass);
        fs::remove_file(path).unwrap();
        text
    }
    fn search(&self, pass: bool) -> String {
        self.cli(&["run", "setup.toml", "--workers", "2"], pass)
    }
    fn control(&self, words: &str) {
        fs::write(self.0.join("control"), words).unwrap();
    }
    fn store(&self) -> Sqlite {
        Sqlite::open(self.0.join(".sporo/store.sqlite")).unwrap()
    }
    /// Read tables no search code may expose.
    fn sql(&self, script: &str) -> Vec<String> {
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
    fn expire(&self, rows: &[Value], end: i64) {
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
    fn tests(&self) -> Vec<String> {
        self.sql("SELECT * FROM promotion_tests")
    }
    fn count(&self, table: &str) -> String {
        self.sql(&format!("SELECT count(*) FROM {table}")).remove(0)
    }
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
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
    fn ask(&self, run: Sha256, action: Action) -> Reply {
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
    fn outputs(&self) -> (Value, Vec<u8>) {
        let hash = self.sql("SELECT record_hash FROM promotion_results");
        assert_eq!(hash.len(), 1);
        let vault = self.0.join(".sporo/vault");
        let record = decode(&fs::read(vault.join(&hash[0])).unwrap()).unwrap();
        let matrix = record["matrix"].as_str();
        let bytes = matrix.map(|m| fs::read(vault.join(m)).unwrap());
        (record, bytes.unwrap_or_default())
    }
    fn assert_no_canary(&self) {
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

fn ask(request: &[u8]) -> Output {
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
fn ids(text: &str) -> (Sha256, Sha256) {
    let word = |line: &str, i: usize| {
        let line = text.lines().find(|l| l.starts_with(line)).unwrap();
        reference(line.split(' ').nth(i).unwrap()).unwrap()
    };
    (word("run ", 1), word("best candidate ", 2))
}
fn last(text: &str) -> &str {
    text.lines().last().unwrap()
}

/// AC-M1-15. A known improvement passes and is counted once. Replay needs no owner process and checks the vault.
#[test]
fn ac_m1_15_known_improvement_repeat_and_replay() {
    let p = Project::new("climb");
    let untested = p.search(true);
    assert_eq!(last(&untested), NONE);
    assert_eq!(p.count("promotion_claims"), "0");
    p.import("promotion", &rows(1));
    let report = p.search(true);
    // The search lines are the same. Only the last line changes.
    assert_eq!(
        report.lines().take(4).collect::<Vec<_>>(),
        untested.lines().take(4).collect::<Vec<_>>()
    );
    let (run, candidate) = ids(&report);
    let action = Action::Test { candidate };
    let Reply::Tested(tested) = p.ask(run, action) else {
        panic!()
    };
    let Tested {
        verdict,
        lower,
        whole,
        units,
        set,
        key,
    } = tested;
    assert_eq!((verdict, units), (Verdict::Pass, 60));
    assert!(lower > 0.05 && whole >= lower, "{lower} {whole}");
    assert_eq!(set, set_hash(&rows(1)));
    let settings = sporo_judge::settings_hash();
    assert_eq!(
        key,
        sporo_core::hash::TestKey::derive(run, candidate, set, settings)
    );
    assert_eq!(
        last(&report),
        format!(
            "promotion pass lower {lower} whole {whole} set {} test {}",
            set.0, key.0
        )
    );
    assert_eq!(
        p.tests(),
        [format!("{candidate}|{}|{}|pass", set.0, settings.0)]
    );
    let (record, matrix) = p.outputs();
    assert_eq!(record["test"], key.0.to_string());
    assert_eq!(decode_f64(&record["lower"]), Some(lower));
    assert_eq!(decode_f64(&record["whole"]), Some(whole));
    let plan =
        p.0.join(".sporo/vault")
            .join(record["plan"].as_str().unwrap());
    let plan = sporo_core::plan::Plan::read(&fs::read(plan).unwrap()).unwrap();
    let replayed = sporo_judge::recompute(&plan, &matrix).unwrap();
    assert_eq!((replayed.lower, replayed.pass), (lower, true));

    // The same key repeats without a write.
    let before = p.files();
    assert_eq!(p.search(true), report);
    assert_eq!(p.files(), before);

    // An owner command that fails cannot matter: the replay starts nothing.
    let manifest = p.0.join("habitats/bot_matches.sim.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    let start = original.find("command = ").unwrap();
    let end = start + original[start..].find('\n').unwrap();
    let broken = format!(
        "{}command = [\"/usr/bin/false\"]{}",
        &original[..start],
        &original[end..]
    );
    fs::write(&manifest, broken).unwrap();
    p.control("dead");
    assert_eq!(p.ask(run, action), Reply::Tested(tested));
    fs::write(&manifest, original).unwrap();
    p.control("");
    assert_eq!(p.files().len(), before.len() + 1);

    // A different key on the claimed run is refused without another row.
    let other = p
        .sql(&format!(
            "SELECT cand_id FROM candidates WHERE cand_id<>'{candidate}'"
        ))
        .remove(0);
    let other = Action::Test {
        candidate: reference(&other).unwrap(),
    };
    assert_eq!(p.ask(run, other), Reply::Refused(Refusal::Claimed));

    // Any changed vault byte is refused, for the matrix and for the record.
    let vault = p.0.join(".sporo/vault");
    let result = p.sql("SELECT record_hash FROM promotion_results").remove(0);
    for name in [record["matrix"].as_str().unwrap(), &result] {
        let path = vault.join(name);
        let saved = fs::read_to_string(&path).unwrap();
        let changed = saved.replacen('1', "2", 1);
        assert_ne!(saved, changed);
        for damage in [Some(changed), None] {
            match damage {
                Some(bytes) => fs::write(&path, bytes).unwrap(),
                None => fs::remove_file(&path).unwrap(),
            }
            assert_eq!(p.ask(run, action), Reply::Refused(Refusal::Record));
            assert!(p.search(false).contains("SP0081"));
        }
        fs::write(&path, saved).unwrap();
    }
    assert_eq!(p.search(true), report);
    assert_eq!(p.tests().len(), 1);
    p.assert_no_canary();
}

/// AC-M1-15, AC-M1-30. A baseline tested against itself fails, is counted and closes its run.
#[test]
fn ac_m1_15_baseline_against_itself_fails() {
    let p = Project::new("flat");
    p.import("promotion", &rows(1));
    let report = p.search(true);
    let set = set_hash(&rows(1)).0;
    assert!(
        last(&report).starts_with(&format!("promotion fail lower 0 whole 0 set {set} test ")),
        "{report}"
    );
    assert_eq!(p.tests().len(), 1);
    assert!(p.tests()[0].ends_with("|fail"));
    assert_eq!(p.search(true), report);
    assert_eq!(p.tests().len(), 1);
    assert_closed(&p, &report);
}

/// The store itself refuses another season, a stage or an abandonment, whatever the caller.
fn assert_closed(p: &Project, report: &str) {
    let (run, _) = ids(report);
    let mut store = p.store();
    let mut blobs = Folder::open(p.0.join(".sporo/blobs")).unwrap();
    let row = store.read(Key(Kind::Season, season_id(run, 1)), 0).unwrap();
    let Fact::Season {
        run_id,
        seed,
        plan_hash,
        inputset_hash,
        senses_hash,
        organ_state_hash,
        ..
    } = row.fact
    else {
        panic!()
    };
    let next = |run_id| Fact::Season {
        run_id,
        season_id: season_id(run_id, 2),
        season_no: 2,
        seed: seed.clone(),
        plan_hash,
        inputset_hash,
        senses_hash,
        organ_state_hash,
    };
    assert_eq!(
        store.save(&mut blobs, &next(run_id), b"season", &[], None, 0),
        Err(Error::InvalidTransition)
    );
    // The same row for an untested run is accepted, so only the claim refuses it.
    let free = Sha256::digest(b"another run");
    store
        .save(&mut blobs, &next(free), b"season", &[], None, 0)
        .unwrap();
    assert_eq!(
        store.advance(season_id(free, 2), Stage::Planned, Stage::Started),
        Ok(true)
    );
    store.abandon(free).unwrap();
    for stage in [Stage::Planned, Stage::Observed] {
        assert_eq!(
            store.advance(season_id(run, 1), stage, stage.next().unwrap()),
            Err(Error::InvalidTransition)
        );
    }
    let text = p.cli(&["run", "abandon", &run.to_string()], false);
    assert!(text.contains("SP0070") && text.contains("finished"));
}

/// AC-M1-15, D-79. A crash or a persistent timeout after the claim spends the set.
/// Only the same key completes it, with the bytes of a clean run.
#[test]
fn ac_m1_15_interrupted_test_completes_under_its_key() {
    let clean = Project::new("climb");
    clean.import("promotion", &rows(1));
    let expected = clean.search(true);
    for (word, code) in [("kill", "SP0084"), ("hang", "SP0082")] {
        let p = Project::new("climb");
        let untested = p.search(true);
        p.import("promotion", &rows(1));
        p.control(word);
        let text = p.search(false);
        assert!(text.contains(code), "{word}: {text}");
        assert_eq!(p.count("promotion_claims"), "1");
        assert_eq!(p.count("promotion_claimed_inputs"), "60");
        assert_eq!(p.count("promotion_results"), "0");
        assert!(p.tests().is_empty());
        assert_closed(&p, &untested);
        // Later inputs cannot join the frozen set. Another candidate cannot take it.
        p.import("promotion", &rows(2));
        p.control("");
        let (run, _) = ids(&untested);
        let first = p
            .sql("SELECT cand_id FROM candidates ORDER BY fact")
            .remove(0);
        let candidate = reference(&first).unwrap();
        assert_ne!(candidate, ids(&untested).1);
        assert_eq!(
            p.ask(run, Action::Test { candidate }),
            Reply::Refused(Refusal::Claimed)
        );
        assert_eq!(p.search(true), expected);
        assert_eq!(p.outputs(), clean.outputs());
        assert_eq!(p.tests(), clean.tests());
        p.assert_no_canary();
    }
}

type Shared = (BTreeMap<String, String>, BTreeMap<PathBuf, Vec<u8>>);
/// Every fact, decision and shared blob, except the ownership facts of promotion inputs.
fn shared(p: &Project) -> Shared {
    let store = p.store();
    let mut facts = BTreeMap::new();
    for key in store.keys().unwrap() {
        let row = store.read(key, 0).unwrap();
        if matches!(&row.fact, Fact::Input { split, .. } if *split == Split::Promotion) {
            continue;
        }
        if key.0 == Kind::Season {
            facts.insert(
                format!("decisions {}", key.1),
                format!("{:?}", store.decisions(key.1).unwrap()),
            );
        }
        facts.insert(format!("{key:?}"), format!("{row:?}"));
    }
    let blobs = p.files().into_iter();
    let blobs = blobs.filter(|(name, _)| name.starts_with(".sporo/blobs"));
    (facts, blobs.collect())
}

/// AC-M1-19, INV-2, FF-5, FF-6. The search is byte-identical with and without promotion data.
/// The seeded test is identical when repeated and with one or four workers.
#[test]
fn ac_m1_19_search_is_blind_to_promotion() {
    let run = |set: Option<u64>, workers: &str| {
        let p = Project::new("climb");
        if let Some(set) = set {
            p.import("promotion", &rows(set));
        }
        let text = p.cli(&["run", "setup.toml", "--workers", workers], true);
        (p, text)
    };
    let (bare, plain) = run(None, "1");
    assert_eq!(last(&plain), NONE);
    assert!(!bare.0.join(".sporo/vault").exists());
    let expected = shared(&bare);
    assert!(expected.0.len() > 20 && !expected.1.is_empty());
    let mut first = None;
    for workers in ["1", "4", "1"] {
        let (p, text) = run(Some(1), workers);
        assert_eq!(shared(&p), expected);
        assert_eq!(
            text.lines().take(4).collect::<Vec<_>>(),
            plain.lines().take(4).collect::<Vec<_>>()
        );
        let outcome = (last(&text).to_owned(), p.outputs());
        assert!(outcome.0.starts_with("promotion pass "));
        assert!(*first.get_or_insert_with(|| outcome.clone()) == outcome);
        p.assert_no_canary();
        // The search's own ports return no promotion row.
        let (store, blobs) = (p.store(), Folder::open(p.0.join(".sporo/blobs")).unwrap());
        let mut seen = 0;
        for key in store.keys().unwrap() {
            let row = store.read(key, 0).unwrap();
            if matches!(
                row.fact,
                Fact::Input {
                    split: Split::Promotion,
                    ..
                }
            ) {
                assert_eq!(blobs.get(row.blob), Err(Error::Missing));
                seen += 1;
            }
        }
        assert_eq!(seen, 60);
    }
    // Another set draws other indices, so the comparison above can fail.
    let (p, text) = run(Some(2), "1");
    let first = first.unwrap();
    assert_ne!(last(&text), first.0);
    assert_ne!(p.outputs().1, first.1.1);
}

/// AC-M1-19, INV-2, FF-6. No outcome carries an input out of the vault.
#[test]
fn ac_m1_19_canary_stays_in_the_vault() {
    let p = Project::new("climb");
    p.search(true);
    let mut broken = rows(1);
    broken[7]["input"]["broken"] = json!(true);
    p.import("promotion", &broken);
    // The peer quotes each input in an error, then on stderr.
    p.control("raise");
    let text = p.search(false);
    assert!(text.contains("SP0082"), "{text}");
    p.assert_no_canary();
    let quoted = p.files().into_iter().any(|(name, bytes)| {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        name.starts_with(".sporo/vault") && text.contains("bad input") && text.contains(CANARY)
    });
    assert!(quoted, "the details belong in the vault");
    p.control("stderr");
    let text = p.search(true);
    assert!(
        last(&text).starts_with("promotion undefined lower -inf whole -inf set "),
        "{text}"
    );
    assert!(p.tests()[0].ends_with("|undefined"));
    let (record, matrix) = p.outputs();
    assert!(record["reason"].as_str().unwrap().contains("non-finite"));
    assert!(matrix.is_empty());
    p.assert_no_canary();
    p.control("dead");
    let (run, candidate) = ids(&text);
    assert!(matches!(
        p.ask(run, Action::Test { candidate }),
        Reply::Tested(_)
    ));
    assert_closed(&p, &text);
}

/// AC-M1-19, R-SEC-06, R-SEC-09. Each side has a fresh ordinary process that learns nothing about the split.
#[test]
fn ac_m1_19_simulator_never_learns_the_split() {
    let p = Project::new("climb");
    let record = || {
        let dir = p.0.join("record");
        let mut peers = vec![];
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let text = fs::read_to_string(&path).unwrap();
            fs::remove_file(path).unwrap();
            peers.push(
                text.lines()
                    .map(|l| decode(l.as_bytes()).unwrap())
                    .collect(),
            );
        }
        peers
    };
    let shape = |peers: &[Vec<Value>]| {
        let mut shapes = BTreeSet::new();
        for msg in peers.iter().flat_map(|peer| &peer[1..]) {
            let mut keys: BTreeSet<_> = msg.as_object().unwrap().keys().cloned().collect();
            if let Some(cases) = msg["cases"].as_array() {
                keys.extend(
                    cases[0]
                        .as_object()
                        .unwrap()
                        .keys()
                        .map(|k| format!("case {k}")),
                );
            }
            shapes.insert((msg["op"].to_string(), keys));
        }
        shapes
    };
    p.control("record");
    p.search(true);
    let search: Vec<Vec<Value>> = record();
    p.import("promotion", &rows(1));
    let text = p.search(true);
    assert!(last(&text).starts_with("promotion pass "));
    let (trial, others): (Vec<_>, Vec<_>) = record().into_iter().partition(|peer: &Vec<Value>| {
        peer.iter()
            .any(|m| m["cases"].as_array().is_some_and(|c| c.len() > 3))
    });
    assert_eq!(trial.len(), 2, "one process per side");
    // Preparing the finished run asks only for the identity.
    assert_eq!(others.len(), 1);
    assert_eq!(others[0].len(), 3);
    assert_eq!(shape(&trial), shape(&search));
    // D-72. The order of messages gives nothing away either. Only the number of simulate steps differs.
    let order = |peer: &Vec<Value>| {
        let mut ops: Vec<_> = peer[1..].iter().map(|m| m["op"].to_string()).collect();
        let first = ops.iter().position(|op| op == "\"measure\"")?;
        ops.truncate(first + 1);
        ops.dedup_by(|a, b| a == b && *a == "\"simulate\"");
        Some(ops)
    };
    let searched: BTreeSet<_> = search.iter().filter_map(order).collect();
    assert_eq!(searched.len(), 1, "{searched:?}");
    for peer in &trial {
        assert_eq!(order(peer).as_ref(), searched.first());
    }
    let mut dirs = BTreeSet::new();
    for peer in search.iter().chain(&trial) {
        let header = &peer[0];
        assert_eq!(header["argv"], search[0][0]["argv"]);
        assert_eq!(
            (&header["env"], &header["empty"]),
            (&json!([]), &json!(true))
        );
        let cwd = Path::new(header["cwd"].as_str().unwrap()).to_owned();
        let name = cwd.file_name().unwrap().to_str().unwrap().to_owned();
        let parts: Vec<_> = name.split('-').collect();
        assert!(
            parts.len() == 3
                && parts[0] == "sporo"
                && parts[1..].iter().all(|n| n.parse::<u32>().is_ok()),
            "{name}"
        );
        assert!(!cwd.exists());
        dirs.insert(cwd);
    }
    assert_eq!(dirs.len(), search.len() + trial.len());
    assert_ne!(trial[0][2]["tuned"], trial[1][2]["tuned"]);
    let mut seen = json!(trial).to_string().to_lowercase();
    // The fixture's own path is the owner's, not a hint from the engine.
    seen = seen.replace(&p.0.to_str().unwrap().to_lowercase(), "");
    for word in ["promotion", "judge", "vault", "split", "train", "runner"] {
        assert!(!seen.contains(word), "{word}");
    }
}

const SPENT: &str = "eab1d00f2c6d6bd97f6c8a886273c09413571602e9cf2fe25f134ca596f4c919";

fn import_log(p: &Project) {
    let hex = |c: &str| c.repeat(64);
    let log = format!(
        "[[tests]]\npromotion_hash = \"{SPENT}\"\ntrain_hash = \"{}\"\nsetup_hash = \"{}\"\n\
         baseline_hash = \"{}\"\ncards_hash = \"{}\"\nrun_id = \"{}\"\nproject_seed = 42\nseasons = 1\n\
         genome_hash = \"{}\"\nresamples = 1000\nindex = 49\nminimum_gain = \"0x1.999999999999ap-5\"\n\
         lower = \"0x0.0p+0\"\nwhole = \"0x1.0000000000000p-1\"\nverdict = \"fail\"\n",
        hex("a"),
        hex("b"),
        hex("c"),
        hex("d"),
        hex("e"),
        hex("f")
    );
    fs::write(p.0.join("log.toml"), log).unwrap();
    p.cli(&["promotion", "import-log", "log.toml"], true);
}
/// Rows that name the set the log tested. Its own hash never equals theirs.
fn exported(set: u64) -> Vec<Value> {
    let mut rows = rows(set);
    for row in &mut rows {
        row["input"]["set_hash"] = json!(SPENT);
    }
    assert_ne!(set_hash(&rows).0.to_string(), SPENT);
    rows
}

/// AC-M1-30, D-60. A log imported after its exported set refuses it before any season starts.
/// Clean rows then make up the set without the spent ones.
#[test]
fn ac_m1_30_history_refuses_its_set_before_the_search() {
    let p = Project::new("climb");
    let spent = exported(1);
    p.import("promotion", &spent);
    import_log(&p);
    let history = p.tests();
    p.control("record");
    let text = p.search(false);
    assert!(
        text.contains("SP0059") && !text.contains("season"),
        "{text}"
    );
    let run = reference(text.lines().next().unwrap().strip_prefix("run ").unwrap()).unwrap();
    assert_eq!(p.store().stage(season_id(run, 0)), Ok(Stage::Planned));
    // Only the identity handshake ran. No case was played.
    assert_eq!(fs::read_dir(p.0.join("record")).unwrap().count(), 1);
    assert_eq!(p.ask(run, Action::Check), Reply::Refused(Refusal::Spent));
    // An unfinished run cannot be tested either.
    let candidate = Sha256::digest(b"candidate");
    assert_eq!(
        p.ask(run, Action::Test { candidate }),
        Reply::Refused(Refusal::Run)
    );
    assert_eq!(p.count("promotion_claims"), "0");
    assert_eq!(p.tests(), history);
    p.control("");

    // The counts skip the same rows, so neither check waits for the other.
    let plan = |ok| p.cli(&["plan", "check", "setup.toml"], ok);
    assert!(plan(true).contains("promotion sizes not checked"));
    p.import("promotion", &rows(2)[..59]);
    assert!(plan(false).contains("SP0067"));
    let before = p.files();
    assert!(p.search(false).contains("SP0067"));
    assert_eq!(p.files(), before, "nothing is written");
    p.import("promotion", &rows(2)[59..]);
    assert!(plan(true).contains("promotion sizes checked"));
    let report = p.search(true);
    let set = set_hash(&rows(2)).0;
    assert!(
        last(&report).contains(&format!(" set {set} test ")),
        "{report}"
    );
    assert_eq!(p.count("promotion_claimed_inputs"), "60");
    assert_eq!(
        p.import("promotion", &spent),
        "imported 0, already present 60\n"
    );
    assert_eq!(p.search(true), report);
}

/// AC-M1-30, D-79. A store from before the row index still skips spent rows, which the runner reads.
#[test]
fn ac_m1_30_unindexed_rows_are_skipped() {
    let p = Project::new("climb");
    p.import("promotion", &exported(1));
    p.sql("DROP TABLE promotion_rows");
    import_log(&p);
    assert!(p.search(false).contains("SP0059"));
    p.import("promotion", &rows(2));
    let set = set_hash(&rows(2)).0;
    assert!(last(&p.search(true)).contains(&format!(" set {set} test ")));
}

/// AC-M1-30, D-79. Import refuses a new row of a tested set or with a claimed unit, whole and by name.
#[test]
fn ac_m1_30_import_refuses_spent_rows() {
    let p = Project::new("climb");
    import_log(&p);
    let mut mixed = rows(1);
    mixed[7]["input"]["set_hash"] = json!(SPENT);
    let id = mixed[7]["case"].as_str().unwrap().to_owned();
    let before = p.files();
    let text = p.import_as("promotion", &mixed, false);
    assert!(
        text.starts_with(&format!("rows.jsonl:8: SP0059 {id} ")),
        "{text}"
    );
    assert_eq!(p.files(), before);

    p.import("promotion", &rows(1));
    let report = p.search(true);
    let mut reused = rows(2);
    reused.push({
        let mut case = row(2, 60);
        case["units"] = row(1, 0)["units"].clone();
        case
    });
    let id = reused[60]["case"].as_str().unwrap().to_owned();
    let before = p.files();
    let text = p.import_as("promotion", &reused, false);
    assert!(
        text.starts_with(&format!("rows.jsonl:61: SP0059 {id} ")),
        "{text}"
    );
    assert_eq!(p.files(), before);
    // A tested row is no new row.
    assert_eq!(
        p.import("promotion", &rows(1)),
        "imported 0, already present 60\n"
    );
    assert_eq!(p.search(true), report);
}

/// AC-M1-30, D-79. Each run needs its own fresh inputs, and only those become its set.
#[test]
fn ac_m1_30_next_run_needs_a_fresh_set() {
    let p = Project::new("climb");
    p.import("promotion", &rows(1));
    let first = p.search(true);
    assert!(last(&first).starts_with("promotion pass "));
    assert_closed(&p, &first);
    let setup = p.0.join("setup.toml");
    let longer = fs::read_to_string(&setup)
        .unwrap()
        .replace("seasons = 2", "seasons = 3");
    fs::write(&setup, longer).unwrap();
    let plan = p.cli(&["plan", "check", "setup.toml"], true);
    assert!(plan.contains("promotion sizes not checked"), "{plan}");
    let second = p.search(true);
    assert_ne!(ids(&second).0, ids(&first).0);
    assert_eq!(last(&second), NONE);

    p.import("promotion", &rows(2));
    let fresh = p.search(true);
    let set = set_hash(&rows(2)).0;
    assert!(
        last(&fresh).contains(&format!(" set {set} test ")),
        "{fresh}"
    );
    assert_eq!(p.tests().len(), 2);
}

/// AC-M1-30, D-79. A stored row skipped by one test can share a unit with that test's set.
/// The next set skips it too, with its other units, in the runner and in the counts.
#[test]
fn ac_m1_30_a_claimed_unit_spends_stored_rows() {
    let p = Project::new("climb");
    p.import("promotion", &rows(1));
    let mut shared = row(2, 60);
    shared["units"] = json!([row(1, 0)["units"][0], row(2, 60)["units"][0]]);
    // An end date hides the row from the first set, then moves on.
    p.import("promotion", std::slice::from_ref(&shared));
    p.expire(&[shared], 1);
    let first = p.search(true);
    assert!(last(&first).contains(&format!(" set {} test ", set_hash(&rows(1)).0)));
    p.sql(&format!(
        "UPDATE facts SET expires_at={} WHERE expires_at=1",
        i64::MAX
    ));
    let setup = p.0.join("setup.toml");
    let longer = fs::read_to_string(&setup)
        .unwrap()
        .replace("seasons = 2", "seasons = 3");
    fs::write(&setup, longer).unwrap();
    let plan = p.cli(&["plan", "check", "setup.toml"], true);
    assert!(plan.contains("promotion sizes not checked"), "{plan}");
    assert!(p.search(false).contains("SP0059"));
    p.import("promotion", &rows(2));
    let next = p.search(true);
    assert!(
        last(&next).contains(&format!(" set {} test ", set_hash(&rows(2)).0)),
        "{next}"
    );
}

/// AC-M1-30, D-79. A small next set stops neither the replay nor the completion of a claimed run.
#[test]
fn ac_m1_30_next_sizes_leave_a_claimed_run_alone() {
    let p = Project::new("climb");
    p.import("promotion", &rows(1));
    let report = p.search(true);
    p.import("promotion", &rows(2)[..5]);
    let before = p.files();
    assert_eq!(p.search(true), report);
    assert_eq!(p.files(), before);

    let q = Project::new("climb");
    q.search(true);
    q.import("promotion", &rows(1));
    q.control("kill");
    q.search(false);
    assert_eq!(q.count("promotion_claims"), "1");
    q.import("promotion", &rows(2)[..5]);
    q.control("");
    assert_eq!(q.search(true), report);

    // An unclaimed run is refused before anything is stored.
    let r = Project::new("climb");
    r.import("promotion", &rows(2)[..5]);
    let before = r.files();
    let text = r.search(false);
    assert!(text.contains("SP0067") && !text.contains("run "), "{text}");
    assert_eq!(r.files(), before);
}

/// AC-M1-15, R-STO-05, D-79. An expired claim is never played again. A recorded verdict still replays.
#[test]
fn ac_m1_15_expired_claims_never_resume() {
    let p = Project::new("climb");
    p.search(true);
    p.import("promotion", &rows(1));
    p.control("kill");
    p.search(false);
    p.control("record");
    p.expire(&rows(1)[..1], 1);
    for collected in [0, 1] {
        p.sql(&format!(
            "UPDATE facts SET collected={collected} WHERE expires_at=1"
        ));
        let text = p.search(false);
        assert!(text.contains("SP0085"), "{text}");
        // Only the search's identity handshake ran.
        let peers = fs::read_dir(p.0.join("record")).unwrap();
        assert_eq!(peers.count(), collected + 1);
    }
    assert!(p.tests().is_empty());

    let q = Project::new("climb");
    q.import("promotion", &rows(1));
    let report = q.search(true);
    q.expire(&rows(1), 1);
    assert_eq!(q.search(true), report);
}

/// D-79. A store from before the vault asks for the file again, then works. Layout 2 stays.
#[test]
fn ac_m1_15_older_store_is_repaired_by_a_reimport() {
    let p = Project::new("climb");
    p.import("promotion", &rows(1));
    let vault = p.0.join(".sporo/vault");
    for entry in fs::read_dir(&vault).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if name != ".vault" {
            fs::rename(&path, p.0.join(".sporo/blobs").join(name)).unwrap();
        }
    }
    fs::remove_dir_all(&vault).unwrap();
    p.sql(
        "DROP TABLE promotion_claims;DROP TABLE promotion_claimed_inputs;\
         DROP TABLE promotion_claimed_units;DROP TABLE promotion_results;\
         DROP TABLE promotion_rows",
    );
    let plan = p.cli(&["plan", "check", "setup.toml"], true);
    assert!(plan.contains("promotion sizes checked"), "{plan}");
    let text = p.search(false);
    assert!(
        text.contains("SP0078") && !text.contains("season"),
        "{text}"
    );
    assert_eq!(
        p.import("promotion", &rows(1)),
        "imported 0, already present 60\n"
    );
    assert!(last(&p.search(true)).starts_with("promotion pass "));
}

/// AC-M1-15, D-79. The runner checks everything it can refuse before the claim.
#[test]
fn ac_m1_15_refusals_leave_the_set_unclaimed() {
    let p = Project::new("climb");
    let report = p.search(true);
    let (run, candidate) = ids(&report);
    let test = Action::Test { candidate };
    let refused = |action, category| {
        assert_eq!(p.ask(run, action), Reply::Refused(category));
        assert_eq!(p.count("promotion_claims"), "0");
    };
    p.import("promotion", &rows(1)[..59]);
    for action in [Action::Check, test] {
        refused(action, Refusal::Stratum);
    }
    assert!(p.search(false).contains("SP0067"));
    p.import("promotion", &rows(1)[59..]);
    refused(
        Action::Test {
            candidate: Sha256::digest(b"unknown"),
        },
        Refusal::Run,
    );
    assert_eq!(
        p.ask(Sha256::digest(b"unknown"), test),
        Reply::Refused(Refusal::Run)
    );
    let owner = p.0.join("habitats/trial.py");
    let source = fs::read_to_string(&owner).unwrap();
    fs::write(&owner, format!("{source}\n# changed\n")).unwrap();
    refused(test, Refusal::Identity);
    fs::write(&owner, source).unwrap();
    let manifest = p.0.join("habitats/bot_matches.sim.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, format!("{text}\n")).unwrap();
    refused(test, Refusal::Identity);
    fs::write(&manifest, text).unwrap();
    p.control("dead");
    refused(test, Refusal::Simulator);
    p.control("");

    let mut missing = row(3, 0);
    missing["input"] = json!({"note":CANARY});
    p.import("promotion", &[missing]);
    refused(Action::Check, Refusal::Inputs);
    assert!(p.search(false).contains("SP0079"));
    p.assert_no_canary();

    for request in [&b"{}"[..], b"", b"not json"] {
        let out = ask(request);
        assert_eq!(
            Reply::read(&out.stdout),
            Some(Reply::Refused(Refusal::Internal))
        );
        assert!(out.stderr.is_empty());
    }
}

/// D-79. A missing runner stops the run before the search. Nothing falls back to a test in this process.
#[test]
fn ac_m1_19_missing_runner_stops_before_the_search() {
    let p = Project::new("climb");
    let bin = p.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let exe = bin.join("sporo");
    fs::copy(env!("CARGO_BIN_EXE_sporo"), &exe).unwrap();
    let out = p.exec(&exe, &["run", "setup.toml"]);
    let text = text(&out);
    assert!(!out.status.success());
    assert!(
        text.contains("SP0084") && !text.contains("season"),
        "{text}"
    );
}
