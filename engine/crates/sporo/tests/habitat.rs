//! AC-M1-04..06, AC-M1-31, AC-M1-36. Real pipes and a fresh project for each CLI run.
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

fn fixture_python() -> &'static str {
    static PYTHON: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PYTHON.get_or_init(|| {
        let pinned = std::env::var("SPORO_TEST_PYTHON").ok();
        let candidates = match pinned.as_deref() {
            Some(path) => vec![path],
            None => vec!["python3.12", "python3.13", "python3"],
        };
        for exe in candidates {
            if let Ok(out) = Command::new(exe)
                .args(["-I", "-c", "import sys; assert sys.version_info[:2] in ((3,12),(3,13)); print(sys.executable)"])
                .output()
                && out.status.success()
            {
                return String::from_utf8(out.stdout).unwrap().trim().to_owned();
            }
        }
        panic!("Set SPORO_TEST_PYTHON to a Python 3.12 or 3.13 executable")
    })
}

#[path = "support/runner.rs"]
mod support;

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Project {
    fn new(mode: &str) -> Self {
        // Protocol tests use two fast units and exercise only the overall scope.
        let p = Self::sample(mode, &["fast", "fast"]);
        fs::write(
            p.0.join("setup.toml"),
            include_str!("../../../../examples/cardgame.toml")
                .replace("matches_per_season = 3480", "matches_per_season = 2")
                .replace("weight = 10", r#"weight = 10, scope = "all""#),
        )
        .unwrap();
        p
    }
    fn sample(mode: &str, styles: &[&str]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "habitat-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let dir = root.join("habitats");
        fs::create_dir(&dir).unwrap();
        fs::create_dir(root.join("examples")).unwrap();
        fs::write(root.join("sporo-project.toml"), "format=1").unwrap();
        fs::write(
            root.join("setup.toml"),
            include_str!("../../../../examples/cardgame.toml").replace(
                "matches_per_season = 3480",
                &format!("matches_per_season = {}", styles.len()),
            ),
        )
        .unwrap();
        fs::write(
            root.join("examples/baseline_cards.toml"),
            "[creatures.1]\ncost=2\nattack=1\ndefense=1",
        )
        .unwrap();
        fs::write(
            dir.join("owner.py"),
            include_str!("../../sporo-habitat/tests/fixtures/owner.py"),
        )
        .unwrap();
        fs::write(dir.join("hidden.py"), "VALUE=2").unwrap();
        // Pin the executable before the child loses its environment. -I ignores user site.
        let python = fixture_python();
        let sdk = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../sdk/python")
            .canonicalize()
            .unwrap();
        let original = include_str!("../../../../habitats/bot_matches.sim.toml");
        let text = format!(
            "{}command = {}\n[simulator]\nfiles = [\"owner.py\"]\n[judging]\nfiles = [\"owner.py\"]\n[units]{}",
            original.split_once("command =").unwrap().0,
            json!([python, "-I", "-B", "{dir}/owner.py", mode, sdk]),
            original
                .split_once("[units]")
                .unwrap()
                .1
                .replace("start_ms = 30000", "start_ms = 3000")
        );
        let text = match mode {
            "hang" | "transient" | "mixed" | "wrapper" | "detached" => {
                text.replace("case_ms = 10000", "case_ms = 1500")
            }
            _ => text,
        };
        fs::write(dir.join("bot_matches.sim.toml"), text).unwrap();
        let mut cases = String::new();
        for (i, style) in (1_u64..).zip(styles) {
            let row = json!({
                "case":format!("{i:064x}"), "input":{"player":i},
                "seed":(9007199254740991_u64+i).to_string(),
                "units":[{"id":format!("unit-{i}"),"tags":{"play_style":style}}],"split":"train"});
            cases.push_str(&format!("{row}\n"));
        }
        fs::write(root.join("cases.jsonl"), cases).unwrap();
        Self(root)
    }
    fn run(&self, success: bool) -> String {
        self.run_cases("cases.jsonl", success)
    }
    fn run_cases(&self, cases: &str, success: bool) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(&self.0)
            .args(["habitat", "check", "setup.toml", "--cases", cases])
            .env("SPORO_PARENT_ONLY", "private")
            .output()
            .unwrap();
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.success(), success, "{stderr}");
        if success {
            assert!(
                stderr.contains("simulator exit ") && stderr.contains(" on "),
                "{stderr}"
            );
            String::from_utf8(out.stdout).unwrap()
        } else {
            stderr
        }
    }
    fn starts(&self) -> usize {
        let paths = fs::read_to_string(self.0.join("habitats/starts")).unwrap();
        let unique: std::collections::BTreeSet<_> = paths.lines().collect();
        assert_eq!(paths.lines().count(), unique.len());
        assert!(unique.iter().all(|p| !std::path::Path::new(p).exists()));
        unique.len()
    }
}

#[test]
fn good_habitat_twice() {
    let p = Project::sample("good", &["fast", "slow", "combo"]);
    let out = p.run(true);
    assert!(out.contains("habitat ok"));
    assert_eq!(out, p.run(true));
    assert_eq!(p.starts(), 10);
}

#[test]
fn ac_m1_14_missing_niche_is_a_setup_error() {
    let p = Project::sample("good", &["fast", "slow"]);
    let err = p.run(false);
    assert!(
        err.contains("SP0051") && err.contains("niche combo has no units"),
        "{err}"
    );
}

#[test]
fn fresh_processes_catch_state_and_changed_measures() {
    for (mode, reason) in [
        ("clock", "simulation"),
        ("global", "simulation"),
        ("cache", "simulation"),
        ("measure", "measures"),
        ("chunk", "measure distance_from_50pct_win_rate chunk"),
        ("check", "checks"),
    ] {
        let p = Project::new(mode);
        let err = p.run(false);
        assert!(
            err.contains(&format!("SP0053 {:064x} {reason} differs", 2)),
            "{mode}: {err}"
        );
        let expected = match mode {
            "chunk" => 1,
            "global" | "cache" => 4,
            _ => 2,
        };
        assert_eq!(p.starts(), expected, "{mode}");
    }
}

#[test]
fn reversed_batch_has_a_fresh_cache() {
    let p = Project::new("insertion");
    let err = p.run(false);
    assert!(
        err.contains(&format!("SP0053 {:064x} simulation differs", 2)),
        "{err}"
    );
    assert_eq!(p.starts(), 4);
}

#[test]
fn chunk_cache_cannot_mask_position_dependent_measures() {
    let err = Project::new("chunk-cache").run(false);
    assert!(
        err.contains(&format!(
            "SP0053 {:064x} measure distance_from_50pct_win_rate chunk differs",
            2
        )),
        "{err}"
    );
}

fn infra(mode: &str, case: usize, reason: &str) {
    let p = Project::new(mode);
    let err = p.run(false);
    assert!(
        err.contains(&format!("SP0052 InfraError {case:064x} {reason}")),
        "{mode}: {err}"
    );
    assert_eq!(p.starts(), 4, "{mode}");
}

#[test]
fn bad_protocol_names_case_and_stops() {
    for (mode, reason) in [
        (
            "json",
            "invalid JSON: InvalidInput(\"EOF while parsing an object",
        ),
        (
            "stdout",
            "invalid JSON: InvalidInput(\"expected value at line 1 column 1\"",
        ),
        ("seq", "invalid envelope, expected seq 2"),
        ("crash", "EOF"),
        ("unsafe", "unsafe integer"),
        (
            "nan",
            "invalid JSON: InvalidInput(\"expected value at line 1 column 31",
        ),
        ("count", "expected 1 results"),
        ("records", "expected 2 records"),
        ("error", "\"owner_exception\" timeout or EOF"),
        ("duplicate", "invalid record unit-1"),
        ("exception", "\"owner_exception\" ValueError: owner fault"),
    ] {
        infra(mode, 2, reason);
    }
    for (mode, reason) in [
        ("version", "protocol 1, peer 9"),
        ("names", "registered checks differ from manifest"),
    ] {
        let p = Project::new(mode);
        let err = p.run(false);
        assert!(
            err.contains(&format!("SP0051 \"bot_matches\" {:064x} {reason}", 2)),
            "{mode}: {err}"
        );
        assert_eq!(p.starts(), 1);
    }
}

#[test]
fn malformed_handshake_is_infra() {
    infra("empty-hello", 2, "missing field `protocol`");
    infra("array-hello", 2, "expected handshake object");
}

#[test]
fn array_payload_is_infra() {
    infra("array", 2, "expected 1 results");
}

#[test]
fn unlisted_before_registration() {
    infra("early", 2, "\"owner_exception\" unlisted source");
}

#[test]
fn unlisted_during_callback() {
    infra("unlisted", 2, "\"owner_exception\" unlisted source");
}

#[test]
fn explicit_case_is_preserved() {
    infra("second-error", 1, "\"owner_exception\" explicit case");
}

#[test]
fn invalid_peer_case_does_not_suppress_isolation() {
    for mode in ["empty-case", "foreign-case"] {
        infra(mode, 1, "invalid error case");
    }
}

#[test]
fn crash_is_isolated_to_second_case() {
    infra("second-crash", 1, "EOF");
}

#[test]
fn shutdown_rejects_late_stdout() {
    let p = Project::new("late");
    let err = p.run(false);
    assert!(
        err.contains(&format!("SP0052 InfraError {:064x} stray stdout", 2)),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn timeout_kills_wrapper_descendants() {
    let p = Project::new("wrapper");
    let err = p.run(false);
    assert!(
        err.contains(&format!(
            "SP0052 InfraError {:064x} \"simulate\" timeout",
            2
        )),
        "{err}"
    );
    assert_eq!(p.starts(), 4);
    assert!(!p.0.join("habitats/leaked").exists());
}

#[cfg(unix)]
#[test]
fn timeout_does_not_wait_for_detached_pipe_holders() {
    let p = Project::new("detached");
    let err = p.run(false);
    assert!(
        err.contains(&format!(
            "SP0052 InfraError {:064x} \"simulate\" timeout",
            2
        )),
        "{err}"
    );
    assert_eq!(p.starts(), 4);
    let dir = p.0.join("habitats");
    let done = || {
        fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "done"))
            .count()
    };
    for _ in 0..200 {
        if done() == 4 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(done(), 4);
    assert!(
        !dir.join("blocked").exists(),
        "cleanup waited for detached EOF"
    );
}

#[test]
fn nonfinite_toml_baseline_refused_before_launch() {
    for value in ["nan", "inf", "-inf"] {
        let p = Project::new("good");
        fs::write(
            p.0.join("examples/baseline_cards.toml"),
            format!("[creatures.1]\ncost=[{{price={value}}}]"),
        )
        .unwrap();
        let err = p.run(false);
        assert!(err.contains("SP0050 non-finite baseline"), "{err}");
        assert!(!p.0.join("habitats/starts").exists());
    }
}

#[test]
fn timeout_splits_and_retries_at_most_three_times() {
    let p = Project::new("hang");
    let err = p.run(false);
    assert!(
        err.contains(&format!(
            "SP0052 InfraError {:064x} \"simulate\" timeout",
            2
        )),
        "{err}"
    );
    assert_eq!(p.starts(), 4);
    let p = Project::new("transient");
    let out = p.run(true);
    assert_eq!(p.starts(), 6);
    assert_eq!(out, p.run(true));
    assert_eq!(p.starts(), 11);
}

#[test]
fn isolated_cases_share_the_retry_budget() {
    infra("mixed", 1, "\"simulate\" timeout");
}

#[test]
fn promotion_bad_tags_missing_files_and_versions_are_refused_before_launch() {
    let first = format!("{:064x}", 1);
    for (path, from, to, diagnostic) in [
        (
            "cases.jsonl",
            "train",
            "promotion",
            format!("SP0050 {first} refused split \"promotion\""),
        ),
        (
            "cases.jsonl",
            "fast",
            "wrong",
            format!("SP0050 {first} invalid tags for unit-1"),
        ),
        (
            "cases.jsonl",
            "play_style",
            "bogus",
            format!("SP0050 {first} invalid tags for unit-1"),
        ),
        (
            "habitats/bot_matches.sim.toml",
            "owner.py",
            "missing.py",
            format!("SP0051 missing or duplicate file missing.py case {first}"),
        ),
        (
            "habitats/bot_matches.sim.toml",
            "format = 1",
            "format = 8",
            "SP0010 format unsupported simulator manifest format 8".into(),
        ),
        (
            "habitats/bot_matches.sim.toml",
            "protocol = 1",
            "protocol = 8",
            "SP0009 protocol unsupported simulator protocol 8".into(),
        ),
    ] {
        let p = Project::new("good");
        let file = p.0.join(path);
        fs::write(&file, fs::read_to_string(&file).unwrap().replace(from, to)).unwrap();
        let err = p.run(false);
        assert!(err.contains(&diagnostic), "{to} {err}");
        assert!(!p.0.join("habitats/starts").exists());
    }
}

/// AC-M1-29, AC-M1-06. Missing and promotion-only stores give the import instruction.
#[test]
fn empty_train_store_and_codes_explained() {
    let project = Project::new("good");
    let cli = env!("CARGO_BIN_EXE_sporo");
    for empty in [true, false] {
        if !empty {
            let data = fs::read_to_string(project.0.join("cases.jsonl")).unwrap();
            fs::write(
                project.0.join("hidden.jsonl"),
                data.replace("train", "promotion"),
            )
            .unwrap();
            assert!(
                Command::new(cli)
                    .current_dir(&project.0)
                    .args(["inputs", "import", "--split", "promotion", "hidden.jsonl"])
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let out = Command::new(cli)
            .current_dir(&project.0)
            .args(["habitat", "check", "setup.toml"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8(out.stderr).unwrap().contains(concat!(
            "SP0049 No train inputs. Run sporo inputs import ",
            "--split train FILE.jsonl or pass --cases FILE.jsonl."
        )));
    }
    for (code, help) in &sporo_plan::HELP[48..] {
        let out = Command::new(cli).args(["explain", code]).output().unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), *help);
    }
}

/// AC-M1-32. Replay the shared MVP1.1 corpus through actual Rust/Python pipes.
#[test]
fn python_round_trip_shared_vectors() {
    use serde_json::Value;
    use sporo_habitat::{Case, Habitat, ProcessSimulator, decode};
    let p = Project::new("echo");
    let dir = p.0.join("habitats");
    let bytes = fs::read(dir.join("bot_matches.sim.toml")).unwrap();
    let m = sporo_plan::manifest(&bytes, "bot_matches").unwrap();
    assert_eq!(m.bytes(), bytes);
    let h = Habitat::read(&dir, m.data()).unwrap();
    let v: Value = serde_json::from_str(include_str!(
        "../../sporo-core/tests/vectors/cross_lang.json"
    ))
    .unwrap();
    let mut inputs = Vec::new();
    for pair in v["floats"].as_array().unwrap() {
        let text = pair[0].as_str().unwrap();
        if text.parse::<u64>().is_ok_and(|n| n >= 1 << 53) {
            continue;
        }
        let number = decode(text.as_bytes()).unwrap();
        assert_eq!(
            format!("{:016x}", number.as_f64().unwrap().to_bits()),
            pair[1]
        );
        inputs.push(number);
    }
    let cases:Vec<Case>=v["seeds"].as_array().unwrap().iter().enumerate().map(|(i,seed)|serde_json::from_value(
        json!({"case":format!("{i:064x}"),"seed":seed,"input":{"integers":v["integers"],"floats":inputs},
            "units":[{"id":"a","tags":{"play_style":"fast"}}]})).unwrap()).collect();
    let run = || {
        let mut process = ProcessSimulator::start(&h, &json!({}), &cases[0].case).unwrap();
        let results = process.simulate(&cases).unwrap();
        for (case, value) in cases.iter().zip(&results) {
            assert_eq!(value["seed"], case.seed.0.to_string());
            assert_eq!(value["data"]["integers"], v["integers"]);
            let floats = value["data"]["floats"].as_array().unwrap();
            assert_eq!(floats.len(), inputs.len());
            for (a, b) in inputs.iter().zip(floats) {
                assert_eq!(a.as_f64().unwrap().to_bits(), b.as_f64().unwrap().to_bits());
            }
        }
        process.finish().unwrap();
        results
    };
    assert_eq!(run(), run());
}

/// AC-M1-05, AC-M1-06. The owner sees precisely the declared fields.
#[test]
fn summarize_input_projection() {
    use sporo_habitat::{Case, Habitat, ProcessSimulator};
    for (mode, fields) in [
        ("project", json!(["player"])),
        ("empty-input", json!([])),
        ("missing", json!(["absent"])),
    ] {
        let p = Project::new(mode);
        let dir = p.0.join("habitats");
        let bytes = fs::read(dir.join("bot_matches.sim.toml")).unwrap();
        let mut data = sporo_plan::manifest(&bytes, "bot_matches")
            .unwrap()
            .data()
            .clone();
        data["judging"]["summarize_input"] = fields;
        let habitat = Habitat::read(&dir, &data).unwrap();
        let cases: [Case; 1] = [serde_json::from_value(json!({
            "case":format!("{:064x}",1),"seed":"7","input":{"player":1,"other":null},
            "units":[{"id":"unit-1","tags":{"play_style":"fast"}}]
        }))
        .unwrap()];
        if mode == "missing" {
            let err = habitat.validate(&cases).unwrap_err().to_string();
            assert!(
                err.contains("SP0051") && err.contains("absent") && err.contains(&cases[0].case)
            );
            continue;
        }
        let run = || {
            let mut sim =
                ProcessSimulator::start(&habitat, &json!({"creatures":{}}), &cases[0].case)
                    .unwrap();
            let table = sim.summarize(&cases, &[json!({"player":1})]).unwrap();
            sim.finish().unwrap();
            table.canonical_rows().unwrap()
        };
        assert_eq!(run(), run());
    }
}

#[test]
fn records_are_sorted_selections_preserve_duplicates_and_nonfinite_values_survive() {
    use sporo_core::streams::{Stream, case_rng_key};
    use sporo_habitat::{Case, Habitat, ProcessSimulator};
    let p = Project::new("nonfinite");
    let dir = p.0.join("habitats");
    let bytes = fs::read(dir.join("bot_matches.sim.toml")).unwrap();
    let m = sporo_plan::manifest(&bytes, "bot_matches").unwrap();
    let habitat = Habitat::read(&dir, m.data()).unwrap();
    let cases:Vec<Case>=(1..=2).map(|i|serde_json::from_value(json!({
        "case":format!("{i:064x}"),"seed":"7","input":{"player":i},
        "units":[{"id":format!("unit-{i}"),"tags":{"play_style":"fast"}},{"id":"shared","tags":{"play_style":"slow"}}]
    })).unwrap()).collect();
    let run = || {
        let baseline = json!({"creatures":{}});
        let mut sim = ProcessSimulator::start(&habitat, &baseline, &cases[0].case).unwrap();
        let results = sim.simulate(&cases).unwrap();
        for (case, result) in cases.iter().zip(&results) {
            assert_eq!(
                result["luck"],
                Stream::new(case_rng_key(case.seed.0)).word()
            );
        }
        let table = sim.summarize(&cases, &results).unwrap();
        assert_eq!(table.rows().len(), 3);
        assert_eq!(table.rows()[0]["unit"], "shared");
        assert_eq!(table.rows()[1]["unit"], "unit-1");
        assert_eq!(table.rows()[2]["unit"], "unit-2");
        sim.table(table).unwrap();
        let name = "distance_from_50pct_win_rate";
        let values = sim.measure(name, &[vec![1, 2], vec![2, 2, 1]]).unwrap();
        assert_eq!(values, [3., 5.]);
        assert!(sim.measure(name, &[vec![3]]).is_err());
        assert!(sim.measure("decks_played", &[vec![1]]).unwrap()[0].is_nan());
        assert_eq!(
            sim.measure_output("changes_from_current_cards", &baseline)
                .unwrap(),
            f64::NEG_INFINITY
        );
        sim.forget().unwrap();
        assert!(sim.measure(name, &[vec![1]]).is_err());
        sim.finish().unwrap();
        (results, values)
    };
    assert_eq!(run(), run());
}

#[cfg(unix)]
#[test]
fn promotion_outbound_symlinks_are_refused() {
    use std::os::unix::fs::symlink;
    let p = Project::new("good");
    let vault = p.0.join("data/promotion");
    fs::create_dir_all(&vault).unwrap();
    symlink(p.0.join("cases.jsonl"), vault.join("cases.jsonl")).unwrap();
    for path in [
        "data/promotion/cases.jsonl",
        "examples/../data/promotion/cases.jsonl",
    ] {
        let err = p.run_cases(path, false);
        assert!(err.contains("SP0050 promotion inputs refused"), "{err}");
    }
    assert!(!p.0.join("habitats/starts").exists());
}

#[cfg(unix)]
#[test]
fn listed_file_and_baseline_cannot_point_out_of_promotion() {
    use std::os::unix::fs::symlink;
    for (config, original, replacement, diagnostic) in [
        (
            "setup.toml",
            "examples/baseline_cards.toml",
            "examples/../data/promotion/link",
            "SP0050 promotion baseline refused".into(),
        ),
        (
            "habitats/bot_matches.sim.toml",
            "owner.py",
            "../data/promotion/link",
            format!(
                "SP0051 promotion file refused: ../data/promotion/link case {:064x}",
                1
            ),
        ),
    ] {
        let p = Project::new("good");
        let vault = p.0.join("data/promotion");
        fs::create_dir_all(&vault).unwrap();
        let config = p.0.join(config);
        symlink(config.parent().unwrap().join(original), vault.join("link")).unwrap();
        let text = fs::read_to_string(&config).unwrap();
        fs::write(config, text.replace(original, replacement)).unwrap();
        let err = p.run(false);
        assert!(err.contains(&diagnostic), "{err}");
        assert!(!p.0.join("habitats/starts").exists());
    }
}

#[cfg(unix)]
#[test]
fn promotion_paths_refused_even_through_symlinks() {
    promotion_paths(false);
}

#[cfg(unix)]
#[test]
fn promotion_directory_symlink() {
    promotion_paths(true);
}

#[cfg(unix)]
fn promotion_paths(directory_link: bool) {
    use std::os::unix::fs::symlink;
    for (file, diagnostic) in [
        ("cases.jsonl", "SP0050 promotion inputs refused".into()),
        (
            "examples/baseline_cards.toml",
            "SP0050 promotion baseline refused".into(),
        ),
        (
            "habitats/owner.py",
            format!("SP0051 promotion file refused: owner.py case {:064x}", 1),
        ),
    ] {
        let p = Project::new("good");
        let vault = p.0.join("data/promotion");
        fs::create_dir_all(vault.parent().unwrap()).unwrap();
        if directory_link {
            fs::create_dir(p.0.join("vault")).unwrap();
            symlink(p.0.join("vault"), &vault).unwrap();
        } else {
            fs::create_dir(&vault).unwrap();
        }
        let target = vault.join("entry");
        fs::rename(p.0.join(file), &target).unwrap();
        symlink(&target, p.0.join(file)).unwrap();
        let err = p.run(false);
        assert!(err.contains(&diagnostic), "{err}");
        assert!(!p.0.join("habitats/starts").exists());
    }
}

#[test]
fn fixture_uses_absolute_supported_interpreter() {
    let p = Project::new("good");
    let manifest = fs::read(p.0.join("habitats/bot_matches.sim.toml")).unwrap();
    let m = sporo_plan::manifest(&manifest, "bot_matches").unwrap();
    let exe = m.data()["command"][0].as_str().unwrap();
    assert!(std::path::Path::new(exe).is_absolute(), "{exe}");
    assert!(
        Command::new(exe)
            .args([
                "-I",
                "-c",
                "import sys; assert sys.version_info[:2] in ((3,12),(3,13))"
            ])
            .status()
            .unwrap()
            .success()
    );
}

/// AC-M1-29, AC-M1-06. Train inputs use the fixture checks and never open promotion blobs.
#[test]
fn habitat_from_train_store() {
    let p = Project::new("good");
    let fixture = p.run(true);
    let data = fs::read_to_string(p.0.join("cases.jsonl")).unwrap();
    let mut hidden: serde_json::Value = serde_json::from_str(data.lines().next().unwrap()).unwrap();
    hidden["case"] = json!(format!("{:064x}", 3));
    hidden["units"][0]["id"] = json!("private");
    hidden["split"] = json!("promotion");
    fs::write(p.0.join("hidden.jsonl"), hidden.to_string()).unwrap();
    let cli = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sporo"));
        cmd.current_dir(&p.0);
        cmd
    };
    for (split, file) in [("promotion", "hidden.jsonl"), ("train", "cases.jsonl")] {
        let out = cli()
            .args(["inputs", "import", "--split", split, file])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let hash = sporo_core::hash::Sha256::digest(&sporo_habitat::canonical(&hidden).unwrap());
    fs::remove_file(p.0.join(".sporo/vault").join(hash.to_string())).unwrap();
    assert_eq!(p.run(true), fixture);
    fs::remove_file(p.0.join("cases.jsonl")).unwrap();
    let out = cli()
        .args(["habitat", "check", "setup.toml"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), fixture);
}

fn import_private(p: &Project, case: u64, unit: &str) -> String {
    let data = fs::read_to_string(p.0.join("cases.jsonl")).unwrap();
    let mut hidden: serde_json::Value = serde_json::from_str(data.lines().next().unwrap()).unwrap();
    hidden.as_object_mut().unwrap().remove("split");
    hidden["case"] = json!(format!("{case:064x}"));
    hidden["units"][0]["id"] = json!(unit);
    fs::write(p.0.join("private.jsonl"), hidden.to_string()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
        .current_dir(&p.0)
        .args(["inputs", "import", "--split", "promotion", "private.jsonl"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let hash = sporo_core::hash::Sha256::digest(&sporo_habitat::canonical(&hidden).unwrap());
    format!(".sporo/vault/{hash}")
}

/// AC-M1-29, INV-2. An unmarked promotion blob cannot be used as a fixture, even through a symlink.
#[test]
fn refuse_store_blob_fixtures() {
    let p = Project::new("good");
    let path = import_private(&p, 1, "unit-1");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&path, p.0.join("alias.jsonl")).unwrap();
        std::os::unix::fs::symlink(".sporo", p.0.join("alias")).unwrap();
        for file in ["alias.jsonl", &path.replacen(".sporo", "alias", 1)] {
            assert!(
                p.run_cases(file, false)
                    .contains("SP0050 store inputs refused")
            );
        }
    }
    assert!(
        p.run_cases(&path, false)
            .contains("SP0050 store inputs refused")
    );
    assert!(
        p.run_cases(".sporo/store.sqlite", false)
            .contains("SP0050 store inputs refused")
    );
    assert!(!p.0.join("habitats/starts").exists());
}

/// AC-M1-29, INV-2. Unmarked fixtures still obey persistent case ownership.
#[test]
fn refuse_promotion_case_in_explicit_fixtures() {
    let p = Project::new("good");
    let blob = import_private(&p, 1, "private");
    fs::remove_file(p.0.join(blob)).unwrap();
    let err = p.run_cases("private.jsonl", false);
    assert!(
        err.contains(&format!("SP0050 promotion case {:064x}", 1)),
        "{err}"
    );
    assert!(!p.0.join("habitats/starts").exists());
}

/// AC-M1-29, INV-2. Even the last train-marked fixture must pass before the first launch.
#[test]
fn refuse_promotion_unit_in_explicit_fixtures() {
    let p = Project::new("good");
    let blob = import_private(&p, 3, "unit-2");
    fs::remove_file(p.0.join(blob)).unwrap();
    let err = p.run(false);
    assert!(err.contains("SP0050 promotion unit unit-2"), "{err}");
    assert!(!p.0.join("habitats/starts").exists());
}

fn private_baseline() -> Project {
    let p = Project::new("good");
    let blob = import_private(&p, 3, "private");
    let config = p.0.join("setup.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(config, text.replace("examples/baseline_cards.toml", &blob)).unwrap();
    p
}

/// AC-M1-29, INV-2. A promotion blob cannot become the tuned baseline.
#[test]
fn refuse_store_baseline() {
    let p = private_baseline();
    let err = p.run(false);
    assert!(err.contains("SP0050 store baseline refused"), "{err}");
    assert!(!p.0.join("habitats/starts").exists());
}

/// AC-M1-29, INV-2. Plan compilation also reads the baseline without launching the simulator.
#[test]
fn refuse_store_baseline_in_plan() {
    let p = private_baseline();
    let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
        .current_dir(&p.0)
        .args(["plan", "check", "setup.toml"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("SP0050 store baseline refused"), "{err}");
}

/// AC-M1-29, INV-2. Refuse a listed blob before hashing any of its contents.
#[test]
fn refuse_store_manifest_file() {
    let p = Project::new("good");
    let blob = import_private(&p, 3, "private");
    let config = p.0.join("habitats/bot_matches.sim.toml");
    let text = fs::read_to_string(&config).unwrap();
    let files = json!(["owner.py", format!("../{blob}")]);
    fs::write(config, text.replace(r#"["owner.py"]"#, &files.to_string())).unwrap();
    let err = p.run(false);
    assert!(err.contains("SP0051 store file refused"), "{err}");
    assert!(!p.0.join("habitats/starts").exists());
}

/// AC-M1-29, INV-2. The blob directory may point outside the canonical store.
#[cfg(unix)]
#[test]
fn refuse_alias_to_symlinked_blob_directory() {
    use std::os::unix::fs::symlink;
    // D-79. A promotion row is in the vault now. An older store can still hold a shared copy.
    for name in ["vault", "blobs"] {
        let p = Project::new("good");
        fs::create_dir(p.0.join(".sporo")).unwrap();
        fs::create_dir(p.0.join("external")).unwrap();
        symlink("../external", p.0.join(".sporo").join(name)).unwrap();
        let blob = import_private(&p, 3, "private");
        let file = p.0.join(&blob).canonicalize().unwrap();
        let shared = p.0.join("external").join(file.file_name().unwrap());
        if name == "blobs" {
            fs::copy(&file, &shared).unwrap();
        }
        let shared = shared.canonicalize().unwrap();
        assert!(shared.parent().unwrap().ends_with("external"));
        symlink(shared, p.0.join("alias.jsonl")).unwrap();
        let err = p.run_cases("alias.jsonl", false);
        assert!(err.contains("SP0050 store inputs refused"), "{err}");
        assert!(!p.0.join("habitats/starts").exists());
    }
}

/// RFC 0002 §8 item 8, AC-M1-14, AC-M1-33.
#[test]
fn ac_m1_14_baseline_gates() {
    for (mode, reason) in [
        ("bad-gate", "cards_changed_at_most"),
        ("nonfinite", "non-finite"),
        ("good", "decks_played"),
    ] {
        let p = Project::sample(mode, &["fast", "slow", "combo"]);
        if mode == "good" {
            let path = p.0.join("setup.toml");
            let setup = fs::read_to_string(&path).unwrap();
            fs::write(
                path,
                setup.replace(
                    "must = [",
                    r#"must = [{measure="decks_played", at_least=4},"#,
                ),
            )
            .unwrap();
        }
        let err = p.run(false);
        assert!(err.contains("baseline") && err.contains(reason), "{err}");
    }
}

/// AC-M1-17. A real template, process and both persistent adapters.
#[test]
fn real_season() {
    use sporo_core::{
        hash::SandboxSettings,
        season::{Progress, Stage, season_id},
        store::{Fact, Kind, MetaStore, Split},
    };
    use sporo_store_sqlite::{
        Sqlite,
        inputs::{InputBatch, InputRow},
    };
    let run = || {
        let p = Project::sample("good", &["fast", "slow", "combo"]);
        let dir = p.0.join("habitats");
        let manifest = sporo_plan::manifest(
            &fs::read(dir.join("bot_matches.sim.toml")).unwrap(),
            "bot_matches",
        )
        .unwrap();
        let simulator = sporo_habitat::Habitat::read(&dir, manifest.data()).unwrap();
        let template =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../templates/number-tuning");
        let text = fs::read_to_string(p.0.join("setup.toml"))
            .unwrap()
            .replace("population = 20", "population = 3")
            .replace("seasons = 100", "seasons = 1");
        let setup = sporo_plan::setup(text.as_bytes()).unwrap();
        let baseline = fs::read(p.0.join(setup.baseline())).unwrap();
        let plan = setup
            .compile(
                &fs::read_to_string(template.join("template.toml")).unwrap(),
                &manifest,
                &baseline,
            )
            .unwrap();
        let document = json!({"creatures":{"1":{"cost":2,"attack":1,"defense":1}}});
        let mut sandbox =
            sporo_sandbox::Sandbox::new(SandboxSettings::new(10_000_000, 64)).unwrap();
        let grower = sporo_grow::Grow::load(&template, &mut sandbox).unwrap();
        let mut meta = Sqlite::open(p.0.join("store")).unwrap();
        let mut blobs = sporo_store_fs::Folder::open(p.0.join("blobs")).unwrap();
        let mut batch = InputBatch::new(Split::Train);
        for (n, line) in fs::read_to_string(p.0.join("cases.jsonl"))
            .unwrap()
            .lines()
            .enumerate()
        {
            batch
                .add(InputRow::new(n + 1, line.as_bytes()).unwrap())
                .unwrap();
        }
        meta.import_inputs(&mut blobs, &batch).unwrap();
        let case = fs::read_to_string(p.0.join("cases.jsonl")).unwrap();
        let mut first = serde_json::from_str(case.lines().next().unwrap()).unwrap();
        let (case, _) = sporo_core::input::Case::parse_row(&mut first).unwrap();
        sporo_conformance::grower(&grower, &plan, &document);
        sporo_conformance::simulator(&simulator, &document, &case);
        let mut queue = sporo_queue_mem::Queue::default();
        let mut engine = sporo_engine::Engine {
            meta: &mut meta,
            blobs: &mut blobs,
            queue: &mut queue,
            grower: &grower,
            simulator: &simulator,
            now: 0,
        };
        let r = engine.prepare(&plan, &baseline, "1").unwrap();
        engine.run(&r).unwrap();
        assert_eq!(meta.stage(season_id(r.id(), 0)), Ok(Stage::Closed));
        let keys = meta.keys().unwrap();
        assert!(keys.iter().any(|k| k.0 == Kind::Elite));
        assert!(
            keys.iter()
                .any(|k| matches!(meta.read(*k,0).unwrap().fact,Fact::Run{fuel,..} if fuel>0))
        );
        keys
    };
    assert_eq!(run(), run());
}

impl Project {
    fn search(mode: &str) -> Self {
        let p = Self::sample(mode, &["fast", "slow", "combo"]);
        let dir = p.0.join("habitats");
        let setup = p.0.join("setup.toml");
        fs::write(
            &setup,
            fs::read_to_string(&setup)
                .unwrap()
                .replace("seasons = 100", "seasons = 1")
                .replace("population = 20", "population = 3"),
        )
        .unwrap();
        let manifest = dir.join("bot_matches.sim.toml");
        fs::write(
            &manifest,
            fs::read_to_string(&manifest)
                .unwrap()
                .replace("\"-B\",", "")
                .replace("[\"owner.py\"]", "[\"owner.py\",\"hidden.py\"]"),
        )
        .unwrap();
        let owner = dir.join("owner.py");
        fs::write(&owner,fs::read_to_string(&owner).unwrap()
            .replace("import sporo_sim as sdk","import sporo_sim as sdk\nimport hidden")
            .replace("with (root / \"starts\").open(\"a\") as stream:\n    print(Path.cwd(), file=stream)","")
            .replace(r#"marker = root / "tried""#, r#"marker = root.parent / ".sporo" / "tried""#)
            .replace("    assert params ==", "    Path(\"checked\").touch()\n    assert params ==")
            .replace("    print(\"owner output\")","    if mode=='diverge' and Path('checked').exists(): return {'player':2+data['player']}")).unwrap();
        // An unborn branch with a valid empty v2 index.
        let git = p.0.join(".git");
        fs::create_dir_all(git.join("refs/heads")).unwrap();
        fs::create_dir(git.join("objects")).unwrap();
        fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(
            git.join("index"),
            [
                68, 73, 82, 67, 0, 0, 0, 2, 0, 0, 0, 0, 57, 216, 144, 19, 158, 229, 53, 108, 126,
                245, 114, 33, 108, 235, 205, 39, 170, 65, 249, 223,
            ],
        )
        .unwrap();
        p.cli(
            &["inputs", "import", "--split", "train", "cases.jsonl"],
            true,
        );
        p
    }
    fn cli(&self, args: &[&str], pass: bool) -> String {
        support::runner();
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.success(), pass, "{text}");
        if pass && args.starts_with(&["run", "setup.toml"]) {
            assert!(out.stderr.is_empty(), "{text}");
        }
        text
    }
    fn hashes(&self) -> std::collections::BTreeMap<PathBuf, sporo_core::hash::Sha256> {
        let mut pending = vec![self.0.clone()];
        let mut files = std::collections::BTreeMap::new();
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    files.insert(
                        path.strip_prefix(&self.0).unwrap().to_owned(),
                        sporo_core::hash::Sha256::digest(&fs::read(path).unwrap()),
                    );
                }
            }
        }
        files
    }
}

/// AC-M1-37, AC-M1-18. Compare every path and digest, including Git metadata and imported Python modules.
#[test]
fn run_writes_only_store() {
    for (mode, expected) in [
        ("ok", "best candidate "),
        ("diverge", "SP0072 simulator diverged in season 0 case"),
        ("bad-gate", "SP0073"),
    ] {
        let p = Project::search(mode);
        let before = p.hashes();
        let text = p.cli(&["run", "setup.toml", "--workers", "2"], mode == "ok");
        assert!(text.contains(expected), "{text}");
        let id = text.lines().find_map(|s| s.strip_prefix("run ")).unwrap();
        let after = p.hashes();
        assert_ne!(before, after);
        for path in before
            .keys()
            .chain(after.keys())
            .filter(|p| !p.starts_with(".sporo"))
        {
            assert_eq!(before.get(path), after.get(path), "{path:?}");
        }
        let repeated = p.cli(&["run", "setup.toml"], mode == "ok");
        assert!(repeated.contains(expected), "{repeated}");
        if mode == "ok" {
            let [_, _, best, promotion] = text
                .lines()
                .collect::<Vec<_>>()
                .try_into()
                .unwrap_or_else(|_| panic!("{text}"));
            let (candidate, score) = best
                .strip_prefix("best candidate ")
                .unwrap()
                .split_once(" score ")
                .unwrap();
            let candidate = sporo_core::store::reference(candidate).unwrap();
            let score: f64 = score.parse().unwrap();
            // AC-M1-30. A search without promotion data ends without a test.
            assert_eq!(promotion, "promotion not tested: no fresh promotion inputs");
            let expected = format!(
                "run {id}\nseason 0 closed\nbest candidate {candidate} score {score}\n{promotion}\n"
            );
            assert_eq!(text, expected);
            assert_eq!(repeated, expected);
            assert_eq!(
                text.lines().find(|s| s.starts_with("best ")),
                repeated.lines().find(|s| s.starts_with("best "))
            );
            assert!(p.cli(&["run", "abandon", id], false).contains("finished"));
        } else {
            if mode == "diverge" {
                assert!(repeated.contains(id), "{repeated}");
            }
            p.cli(&["run", "abandon", id], true);
            let saved = p.hashes();
            p.cli(&["run", "abandon", id], true);
            assert_eq!(saved, p.hashes());
            let refused = p.cli(&["run", "setup.toml"], false);
            assert!(
                refused.contains("SP0071") && refused.contains(id),
                "{refused}"
            );
        }
    }
}

/// AC-M1-17, AC-M1-37. Invalid commands do not create a store.
#[test]
fn run_refusals() {
    let p = Project::new("ok");
    let before = p.hashes();
    for n in ["0", "-1", "two"] {
        assert!(
            p.cli(&["run", "setup.toml", "--workers", n], false)
                .contains("SP0069")
        );
    }
    for id in ["bad", &"0".repeat(64)] {
        assert!(p.cli(&["run", "abandon", id], false).contains("SP0070"));
    }
    assert_eq!(before, p.hashes());
}

/// AC-M1-06. Preparing a run checks every stored case before it stores a fact or starts the simulator.
#[test]
fn run_missing_summary_field() {
    for field in ["player", "absent"] {
        let p = Project::search("ok");
        let edit = |name: &str, from: &str, to: String| {
            let path = p.0.join("habitats").join(name);
            let text = fs::read_to_string(&path).unwrap();
            assert_eq!(text.matches(from).count(), 1);
            fs::write(path, text.replace(from, &to)).unwrap();
        };
        let selected = format!("summarize_input = [\"{field}\"]\n[units]");
        edit("bot_matches.sim.toml", "[units]", selected);
        let marker = "root = Path(__file__).parent";
        let touch = format!("{marker}\n(root.parent / \".sporo\" / \"started\").touch()");
        edit("owner.py", marker, touch);
        let before = p.hashes();
        let text = p.cli(&["run", "setup.toml"], field == "player");
        let started = p.0.join(".sporo/started").exists();
        if field == "player" {
            assert!(started);
            continue;
        }
        assert!(
            text.contains("SP0051")
                && text.contains(&format!("case {:064x} missing", 1))
                && text.contains("field absent"),
            "{text}"
        );
        assert!(!started);
        assert_eq!(p.hashes(), before);
    }
}

/// AC-M1-31. A real process timeout uses the adapter's retry budget on the pool.
#[test]
fn timeout_on_pool() {
    use sporo_core::store::{Kind, MetaStore};
    let args = ["run", "setup.toml", "--workers", "2"];
    let rows = |p: &Project| {
        let m = sporo_store_sqlite::Sqlite::open(p.0.join(".sporo/store.sqlite")).unwrap();
        m.keys()
            .unwrap()
            .into_iter()
            .map(|k| m.read(k, 0).unwrap())
            .collect::<Vec<_>>()
    };
    let clean = Project::search("transient");
    fs::write(clean.0.join(".sporo/tried"), "").unwrap();
    let transient = Project::search("transient");
    let search = |p: &Project| {
        p.cli(&args, true)
            .lines()
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let report = search(&clean);
    assert!(report[0].starts_with("run ") && report[2].starts_with("best candidate "));
    assert_eq!(report, search(&transient));
    assert!(transient.0.join(".sporo/tried").is_file());
    assert_eq!(rows(&clean), rows(&transient));
    let persistent = Project::search("hang");
    let error = persistent.cli(&args, false);
    assert!(
        error.contains("SP0074") && error.contains(&format!("{:064x}", 2)),
        "{error}"
    );
    assert!(
        rows(&persistent)
            .iter()
            .all(|r| !matches!(r.kind, Kind::Candidate | Kind::Score))
    );
}
