//! AC-M1-22. `why`, `diff` and `debug` on a real search with a tiny simulator (D-84).
use sporo_core::{
    promotion::Verdict,
    store::{Key, Kind, MetaStore},
};
use std::path::Path;

#[path = "support/project.rs"]
mod project;
use project::*;

/// Run a command twice. It prints the same bytes and changes no file.
fn twice(p: &Project, args: &[&str], pass: bool) -> String {
    let before = p.files();
    let exe = Path::new(env!("CARGO_BIN_EXE_sporo"));
    let (first, second) = (p.exec(exe, args), p.exec(exe, args));
    assert_eq!(first.status.success(), pass, "{args:?}: {}", text(&first));
    assert_eq!(first.status, second.status);
    assert_eq!(first.stdout, second.stdout, "{args:?}");
    assert_eq!(first.stderr, second.stderr, "{args:?}");
    let after = p.files();
    assert!(before == after, "{args:?} changed a file");
    let text = text(&first);
    assert!(!text.contains(CANARY), "{text}");
    text
}

fn searched() -> (Project, String, String) {
    let p = Project::new("better");
    p.import("promotion", &rows(1));
    let report = p.search(true);
    let (_, best) = ids(&report);
    (p, report, best.to_string())
}

/// AC-M1-22. `why` names the best candidate's rules and `diff` its changed answers, by id or by
/// fossil, and neither says anything of the promotion test.
#[test]
fn why_and_diff_of_a_search() {
    let (p, report, best) = searched();
    let why = twice(&p, &["why", &best], true);
    assert!(why.starts_with(&format!("candidate {best}\nrun ")), "{why}");
    assert!(why.contains("\ngate pass\n"), "{why}");
    assert!(
        why.contains("\nrule creatures.1.attack baseline 1 value "),
        "{why}"
    );
    let gene = twice(&p, &["why", &best, "creatures.1.attack"], true);
    assert_eq!(gene.matches("\nrule ").count(), 1, "{gene}");
    assert!(!gene.contains("other rules"), "{gene}");
    for unknown in ["creatures.2", "creatures"] {
        let refused = twice(&p, &["why", &best, unknown], false);
        assert!(refused.starts_with("sporo:1: SP0099 no rule"), "{refused}");
    }

    let diff = twice(&p, &["diff", &best], true);
    let start = format!("left baseline\nright {best}\nanswers changed 3 of 3 cases");
    assert!(diff.starts_with(&start), "{diff}");
    assert!(diff.contains("\nchange "), "{diff}");
    assert!(
        diff.contains("\nscope overall score left 0 right "),
        "{diff}"
    );
    assert!(diff.contains("\nscope niche combo "), "{diff}");
    assert!(
        diff.contains("\ngate change unchanged\nbody fuel "),
        "{diff}"
    );
    let same = twice(&p, &["diff", &best, &best], true);
    assert!(same.contains("answers changed 0 of 3 cases"), "{same}");

    let fossil = last(&report).starts_with("promotion pass ");
    assert!(fossil, "{report}");
    let file = report
        .lines()
        .last()
        .unwrap()
        .strip_prefix("fossil ")
        .unwrap();
    assert_eq!(twice(&p, &["why", file], true), why);
    assert_eq!(twice(&p, &["diff", file], true), diff);
    for text in [why, diff] {
        for hidden in ["promotion", "units"] {
            assert!(!text.contains(hidden), "{text}");
        }
    }

    let unknown = "0".repeat(64);
    let refused = twice(&p, &["why", &unknown], false);
    let missing = format!("sporo:1: SP0099 the store has no Candidate row {unknown}");
    assert!(refused.starts_with(&missing), "{refused}");
    let code = p.cli(&["explain", "SP0099"], true);
    assert!(code.contains("cannot be explained"), "{code}");
    p.cli(&["why"], false);
    p.cli(&["diff", "a", "b", "c"], false);
}

/// AC-M1-22, R-ARC-07, INV-2. `debug` grows the stored body again and profiles it, runs a train case
/// and tells only the category and count of the promotion test.
#[test]
fn debug_of_a_search() {
    let (p, report, best) = searched();
    let out = twice(&p, &["debug", &best], true);
    let start = format!("candidate {best}\noutcome ok\noutput same\ntrace same\nfuel ");
    assert!(out.starts_with(&start), "{out}");
    let number = |prefix: &str| -> u64 {
        let line = out.lines().find(|l| l.starts_with(prefix)).unwrap();
        let word = line.split_whitespace().find_map(|w| w.parse().ok());
        word.unwrap()
    };
    // The parts of the profile sum to the stored fuel.
    let profile = out.split_once("fuel profile\n").unwrap().1;
    let parts = profile.lines().take_while(|l| l.starts_with("  "));
    let sum: u64 = parts
        .map(|l| l.rsplit(' ').next().unwrap().parse::<u64>().unwrap())
        .sum();
    assert_eq!(sum, number("fuel "), "{out}");
    assert!(out.ends_with("\npromotion pass units 60\n"), "{out}");

    let row = row(0, 0);
    let case = row["case"].as_str().unwrap();
    let ran = twice(&p, &["debug", &best, case], true);
    assert!(ran.contains(&format!("\ncase {case}\nresult {{")), "{ran}");
    assert!(ran.contains("\ncase same\n"), "{ran}");
    p.control("shift");
    let shifted = twice(&p, &["debug", &best, case], false);
    assert!(shifted.contains("\ncase different\n"), "{shifted}");
    assert!(
        shifted.contains("SP0101 the simulator differs"),
        "{shifted}"
    );
    p.control("");

    // Every other case gets one message, a promotion case too.
    let promoted = self::row(1, 0)["case"].as_str().unwrap().to_owned();
    let secret = twice(&p, &["debug", &best, &promoted], false);
    assert_eq!(secret, twice(&p, &["debug", &best, &"0".repeat(64)], false));
    assert_eq!(secret, "sporo:1: SP0100 not a train case of this run\n");

    // Nothing else of the test leaves.
    let line = last(&report);
    let words: Vec<_> = line.split(' ').collect();
    let after = |name: &str| words[words.iter().position(|w| *w == name).unwrap() + 1];
    let mut hidden = vec![
        after("set").to_owned(),
        after("test").to_owned(),
        "lower".into(),
        "whole".into(),
        "unit-1-".into(),
    ];
    hidden.extend(
        rows(1)
            .iter()
            .map(|r| r["case"].as_str().unwrap().to_owned()),
    );
    for text in [&out, &ran, &shifted, &secret] {
        for hidden in &hidden {
            assert!(!text.contains(hidden.as_str()), "{hidden}: {text}");
        }
    }

    // A claim that crashed has no verdict, and a failed test shows its category alone.
    for trigger in p.sql("SELECT name FROM sqlite_master WHERE type='trigger'") {
        p.sql(&format!("DROP TRIGGER {trigger}"));
    }
    p.sql("UPDATE promotion_tests SET verdict='fail'");
    let failed = twice(&p, &["debug", &best], true);
    assert!(failed.ends_with("\npromotion fail units 60\n"), "{failed}");
    for hidden in &hidden {
        assert!(!failed.contains(hidden.as_str()), "{hidden}: {failed}");
    }
    p.sql("DELETE FROM promotion_results");
    let crashed = twice(&p, &["debug", &best], true);
    assert!(
        crashed.ends_with("\npromotion no verdict units 60\n"),
        "{crashed}"
    );
    assert_eq!(Verdict::Fail.name(), "fail");

    // A candidate that was not tested has no promotion line.
    let store = p.store();
    let others: Vec<_> = store
        .keys()
        .unwrap()
        .into_iter()
        .filter(|k| k.0 == Kind::Candidate && k.1.to_string() != best)
        .collect();
    let Key(_, other) = others[0];
    drop(store);
    let other = twice(&p, &["debug", &other.to_string()], true);
    assert!(!other.contains("promotion"), "{other}");

    // An altered stored output is found.
    p.sql("UPDATE facts SET blob_hash=(SELECT trace_hash FROM runs LIMIT 1) WHERE id IN (SELECT fact FROM runs)");
    let altered = twice(&p, &["debug", &best], false);
    assert!(altered.contains("\noutput different\n"), "{altered}");
    assert!(altered.contains("SP0101 the body differs"), "{altered}");

    // A simulator that fails hides neither that nor the promotion line.
    p.control("dead");
    let exe = Path::new(env!("CARGO_BIN_EXE_sporo"));
    let out = p.exec(exe, &["debug", &best, case]);
    assert!(!out.status.success());
    let report = String::from_utf8(out.stdout).unwrap();
    let errors = String::from_utf8(out.stderr).unwrap();
    assert!(
        report.ends_with("\npromotion no verdict units 60\n"),
        "{report}"
    );
    let mut lines = errors.lines();
    let body = lines.next().unwrap();
    assert_eq!(body, "sporo:1: SP0101 the body differs from the store");
    assert!(lines.next().is_some_and(|l| l.contains("SP00")), "{errors}");
}

/// AC-M1-22, R-SEC-08. A simulator file's name reaches the terminal escaped.
#[test]
fn debug_escapes_a_manifest_file_name() {
    let p = Project::new("better");
    let manifest = p.0.join("habitats/bot_matches.sim.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let text = text.replacen(
        r#"files = ["trial.py"]"#,
        r#"files = ["trial.py", "a\u001b[2J.txt"]"#,
        1,
    );
    std::fs::write(&manifest, text).unwrap();
    let file = p.0.join("habitats/a\u{1b}[2J.txt");
    std::fs::write(&file, "x").unwrap();
    let (_, best) = ids(&p.search(true));
    std::fs::remove_file(file).unwrap();
    let case = row(0, 0)["case"].as_str().unwrap().to_owned();
    let refused = twice(&p, &["debug", &best.to_string(), &case], false);
    assert!(refused.contains("a\\u001b[2J.txt"), "{refused}");
    assert!(!refused.contains('\u{1b}'), "{refused}");
}
