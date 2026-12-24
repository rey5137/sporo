//! `habitat check` and `run` take the same train set and the same baseline (R-LANG-04, D-98).
use std::fs;

#[path = "support/project.rs"]
mod project;
use project::*;

const CHECK: [&str; 3] = ["habitat", "check", "setup.toml"];

fn state(p: &Project, from: u64, to: u64) {
    let path = p.0.join("setup.toml");
    let text = fs::read_to_string(&path).unwrap();
    let old = format!("matches_per_season = {from} ");
    assert_eq!(text.matches(&old).count(), 1);
    let new = format!("matches_per_season = {to} ");
    fs::write(path, text.replace(&old, &new)).unwrap();
}
fn refusal(stated: u64, stored: u64) -> String {
    format!("SP0106 the setup states {stated} cases per season, the train set has {stored}\n")
}

/// D-98. A partial import cannot pass for a full one, in either direction. The refusal comes before the
/// promotion sizes and the simulator, and writes nothing.
#[test]
fn another_case_count_is_refused() {
    let p = Project::new("climb");
    p.import("promotion", &rows(1)[..59]);
    fs::write(p.0.join("rows.jsonl"), row(0, 0).to_string()).unwrap();
    p.control("dead");
    for (from, to) in [(3, 4), (4, 2)] {
        state(&p, from, to);
        let before = p.files();
        assert_eq!(p.search(false), refusal(to, 3));
        assert_eq!(p.cli(&CHECK, false), refusal(to, 3));
        assert!(p.files() == before, "a refused command wrote something");
        assert_eq!(p.count("seasons"), "0");
    }
    p.control("");
    // A fixture file is a deliberate sample, and a compiled plan names no store.
    let sample = [&CHECK[..], &["--cases", "rows.jsonl"]].concat();
    assert!(p.cli(&sample, true).contains("habitat ok\n"));
    p.import("promotion", &rows(1)[59..]);
    p.cli(&["plan", "check", "setup.toml"], true);

    state(&p, 2, 4);
    p.import("train", &[row(0, 3)]);
    assert!(p.cli(&CHECK, true).contains("habitat ok\n"));
    assert!(last(&p.search(true)).starts_with("promotion pass "));
}

/// D-98. No stored run is an exception, whether open, finished or claimed. Reading one needs no count.
#[test]
fn stored_runs_get_no_exception() {
    let open = Project::new("climb");
    open.control("raise");
    assert!(open.search(false).contains("SP0074"));
    assert_eq!(open.count("seasons"), "1");
    open.control("");

    let finished = Project::new("climb");
    finished.import("promotion", &rows(1));
    let report = finished.search(true);
    let fossil = report.lines().last().unwrap();
    let fossil = fossil.strip_prefix("fossil ").unwrap();

    let claimed = Project::new("climb");
    claimed.search(true);
    claimed.import("promotion", &rows(1));
    claimed.control("hang");
    assert!(claimed.search(false).contains("SP0082"));
    assert_eq!(claimed.count("promotion_claims"), "1");
    claimed.control("");

    for p in [&open, &finished, &claimed] {
        state(p, 3, 5);
        assert_eq!(p.search(false), refusal(5, 3));
        state(p, 5, 3);
    }
    // The setup still states 3, and the store now has another count.
    let best = ids(&report).1.to_string();
    let read = |p: &Project| {
        let reads = ["why", "diff", "debug"].map(|command| p.cli(&[command, &best], true));
        (reads, p.cli(&["fossil", "check", fossil], true))
    };
    let before = read(&finished);
    finished.import("train", &[row(0, 3)]);
    assert_eq!(finished.search(false), refusal(3, 4));
    assert_eq!(read(&finished), before);
}

/// D-98. No import sets an end date, so this needs an edited store. Only `run` leaves an expired row out.
#[test]
fn only_run_leaves_out_expired_rows() {
    let p = Project::new("climb");
    p.expire(&[row(0, 0)], 1);
    assert_eq!(p.search(false), refusal(3, 2));
    assert!(p.cli(&CHECK, true).contains("habitat ok\n"));
}

/// R-M1-01, D-74. Both commands accept an integer from 2^53 in either format, and refuse the same baselines.
#[test]
fn one_baseline_reader() {
    let p = Project::new("climb");
    let write = |bytes: &[u8]| {
        fs::write(p.0.join("examples/baseline_cards.toml"), bytes).unwrap();
    };
    let table = |note: &str| format!("[creatures.1]\ncost=2\nattack=1\ndefense=1\nnote={note}");
    let json = |note: &str| {
        format!(r#"{{"creatures":{{"1":{{"cost":2,"attack":1,"defense":1,"note":{note}}}}}}}"#)
    };
    for text in [table("9007199254740993"), json("9007199254740993")] {
        write(text.as_bytes());
        assert!(p.cli(&CHECK, true).contains("habitat ok\n"), "{text}");
        assert!(p.search(true).contains("best candidate "), "{text}");
    }
    for (bytes, expected) in [
        (
            table("nan").into_bytes(),
            "SP0050 non-finite baseline number",
        ),
        (b"][".to_vec(), "SP0050 invalid baseline TOML parse error"),
        (b"\xff".to_vec(), "SP0050 invalid utf-8 sequence"),
        (
            table("9223372036854775808").into_bytes(),
            "SP0050 invalid baseline TOML parse error",
        ),
        (
            json("9223372036854775808").into_bytes(),
            "SP0050 invalid baseline unsafe integer",
        ),
        (
            json("100000000000000000000").into_bytes(),
            "SP0050 invalid baseline unsafe integer",
        ),
        (
            json(r#"1,"note":2"#).into_bytes(),
            "SP0050 thrive.baseline invalid JSON baseline",
        ),
        (table("1e20").into_bytes(), "SP0064 "),
        (json("1e20").into_bytes(), "SP0064 "),
        (br#"{"note":9007199254740993}"#.to_vec(), "SP0064 "),
    ] {
        write(&bytes);
        let text = p.cli(&CHECK, false);
        assert!(text.contains(expected), "{expected}: {text}");
        p.search(false);
    }
}
