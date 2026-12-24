use sporo_core::plan::{Plan, PlanError};
use sporo_plan::{HELP, language_setup, manifest, project, setup};
use std::{path::Path, process::Command};
const SETUP: &str = include_str!("../../../../examples/cardgame.toml");
const SIM: &str = include_str!("../../../../habitats/bot_matches.sim.toml");
const BASE: &[u8] = include_bytes!("../../../../examples/baseline_cards.toml");
fn compile(s: &str, m: &str, b: &[u8]) -> Plan {
    setup(s.as_bytes())
        .unwrap()
        .compile(
            NUMBER_TUNING,
            &manifest(m.as_bytes(), "bot_matches").unwrap(),
            b,
        )
        .unwrap()
}
/// AC-M1-11, AC-M1-36.
#[test]
fn card_plan() {
    let p = compile(SETUP, SIM, BASE);
    assert_eq!(p.bytes(), compile(SETUP, SIM, BASE).bytes());
    assert_eq!(Plan::read(p.bytes()).unwrap(), p);
    assert!(
        matches!(Plan::read(br#"{"format":99}"#),Err(PlanError::UnknownFormat(s)) if s.contains("99"))
    );
    let same = SETUP
        .replace("matches_per_season", "cases_per_season")
        .replace(
            "name = \"CardGame\"\ninput = \"decks\"",
            "input=\"decks\"\nname = \"CardGame\" # comment",
        )
        .replace("examples/baseline_cards.toml", "elsewhere");
    assert_eq!(p.plan_hash(), compile(&same, SIM, BASE).plan_hash());
    assert_ne!(
        p.plan_hash(),
        compile(SETUP, &format!("{SIM}\n# change"), BASE).plan_hash()
    );
    assert_ne!(p.plan_hash(), compile(SETUP, SIM, b"changed").plan_hash());
    let text = std::str::from_utf8(p.bytes()).unwrap();
    assert!(
        text.contains(r#""tag":"play_style""#)
            && text.contains(r#"["combo","fast","slow"]"#)
            && !text.contains("examples/")
    );
}
/// AC-M1-11, D-90. These hashes were taken before the plan had `mutate_step_pct`. The economy has the key since D-92,
/// so its line is taken out here.
#[test]
fn examples_keep_their_hash() {
    let economy = include_str!("../../../../habitats/economy.sim.toml");
    let economy_base = include_bytes!("../../../../examples/baseline_economy.toml");
    macro_rules! example {
        ($name:literal) => {
            include_str!(concat!("../../../../examples/", $name, ".toml"))
        };
    }
    let with_key = example!("economy");
    let without_key: String = with_key
        .split_inclusive('\n')
        .filter(|line| !line.starts_with("mutate_step_pct"))
        .collect();
    assert_eq!(without_key.lines().count() + 1, with_key.lines().count());
    for (text, hash) in [
        (
            SETUP,
            "348a78049af5ba1d4021fcd155a843639fbd869ce2245141bae3e4c108ff0f29",
        ),
        (
            example!("cardgame_long"),
            "e424f3b2eb5049e80ac10514a380c5fa5756b6ffb880bb5bb64f4edb03595c41",
        ),
        (
            example!("cardgame_short"),
            "bf4ab07b315ecb6b86ce56f6f768ff30b02a7466cf5a295378958331474a2c4d",
        ),
        (
            example!("cardgame_wide"),
            "475d76d46c7510968902e591db7a7354aeabcd266cec2bf49fc189aab22b22cd",
        ),
        (
            &without_key,
            "7cb001bf20167b7d8bab140a8313c19f7da76278e21dad0119ea010c9411b70e",
        ),
    ] {
        let s = setup(text.as_bytes()).unwrap();
        let (sim, base) = match s.simulator() {
            "economy" => (economy, economy_base.as_slice()),
            _ => (SIM, BASE),
        };
        let m = manifest(sim.as_bytes(), s.simulator()).unwrap();
        let p = s.compile(NUMBER_TUNING, &m, base).unwrap();
        assert_eq!(p.plan_hash().0.to_string(), hash);
        assert_eq!(p.mutate_step_pct(), p.mutate_pct());
    }
}
/// `cardgame.toml` with `mutate_step_pct` on line 28.
fn with_step(value: &str) -> String {
    let (head, tail) = SETUP.split_once("mix_from_parents").unwrap();
    format!("{head}mutate_step_pct = {value}\nmix_from_parents{tail}")
}
/// AC-M1-11, D-90. The key changes the plan only when it says something new.
#[test]
fn mutation_step() {
    let absent = compile(SETUP, SIM, BASE);
    assert_eq!(compile(&with_step("1"), SIM, BASE).bytes(), absent.bytes());
    let mut hashes = std::collections::BTreeSet::from([absent.plan_hash().0]);
    for n in [2, 40, 100] {
        let p = compile(&with_step(&n.to_string()), SIM, BASE);
        assert_eq!((p.mutate_pct(), p.mutate_step_pct()), (1, n));
        assert_eq!(Plan::read(p.bytes()).unwrap(), p);
        assert!(hashes.insert(p.plan_hash().0), "{n}");
    }
    for (value, code) in [
        ("0", "SP0030"),
        ("101", "SP0030"),
        ("-1", "SP0030"),
        ("40.0", "SP0011"),
        ("\"40\"", "SP0011"),
        ("true", "SP0011"),
    ] {
        let e = setup(with_step(value).as_bytes()).err().unwrap();
        assert_eq!((e.code, e.line), (code, 28), "{value}: {e:?}");
    }
    // A step of 0 is refused even where it repeats a chance of 0.
    let never = |step| with_step(step).replace("mutate_pct = 1 ", "mutate_pct = 0 ");
    let e = setup(never("0").as_bytes()).err().unwrap();
    assert_eq!((e.code, e.line), ("SP0030", 28), "{e:?}");
    let p = compile(&never("40"), SIM, BASE);
    assert_eq!((p.mutate_pct(), p.mutate_step_pct()), (0, 40));
    assert_eq!(Plan::read(p.bytes()).unwrap(), p);
}
/// AC-M1-36, D-90. A stored plan never repeats `mutate_pct` as the step, since that plan has another spelling.
#[test]
fn stored_mutation_step() {
    let p = compile(&with_step("40"), SIM, BASE);
    let text = std::str::from_utf8(p.bytes()).unwrap();
    let key = r#""mutate_step_pct":40"#;
    assert_eq!(text.matches(key).count(), 1);
    for value in ["1", "0", "101", "256", "-1", "1.5", "\"40\"", "null"] {
        let edited = text.replace(key, &format!(r#""mutate_step_pct":{value}"#));
        assert_eq!(
            Plan::read(edited.as_bytes()),
            Err(PlanError::Invalid),
            "{value}"
        );
    }
}
/// AC-M1-11.
#[test]
fn setup_checks() {
    let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
    for (old, new) in [
        ("value = 40", "value = true"),
        ("play_style", "bad"),
        ("decks_played", "bad"),
        ("scale = 40", "scope = \"all\""),
        ("cards_changed_at_most", "bad"),
        ("weight = 10", "weight = 10, typo = 2"),
        (
            "check = \"cards_changed_at_most\", value = 40",
            "measure = \"decks_played\", at_least = 0, at_most = 2",
        ),
        (
            "matches_per_season",
            "cases_per_season = 2\nmatches_per_season",
        ),
    ] {
        let s = SETUP.replace(old, new);
        assert!(
            setup(s.as_bytes())
                .and_then(|x| x.compile(NUMBER_TUNING, &m, BASE))
                .is_err(),
            "{old}"
        );
    }
    let s = SETUP
        .replace(
            "check = \"cards_changed_at_most\", value = 40",
            "measure = \"decks_played\", at_least = 0.9",
        )
        .replace("weight = 10", "weight = 10, scope = \"all\"");
    assert!(
        std::str::from_utf8(compile(&s, SIM, BASE).bytes())
            .unwrap()
            .contains("\"at_least\":0.9")
    );
}
/// AC-M1-36.
#[test]
fn manifest_checks() {
    let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
    assert_eq!(m.bytes(), SIM.as_bytes());
    assert_eq!(
        manifest(m.bytes(), "bot_matches").unwrap().bytes(),
        m.bytes()
    );
    for path in [
        "./bad",
        "x/../bad",
        "/bad",
        "bad/",
        "x//bad",
        "bad\\\\name",
        "locm/run.py\", \"locm/run.py",
    ] {
        assert!(
            manifest(SIM.replace("locm/run.py", path).as_bytes(), "bot_matches").is_err(),
            "{path}"
        );
    }
    assert!(manifest(SIM.as_bytes(), "other").is_err());
    assert!(project(b"format=2").is_err());
    let e = manifest(
        SIM.replace("format = 1", "format = 17").as_bytes(),
        "bot_matches",
    )
    .err()
    .unwrap();
    assert!(e.message.contains("17") && e.message.contains("manifest"));
}
/// AC-M1-11.
#[test]
fn cli_and_explain() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(std::env::temp_dir())
            .args(args)
            .output()
            .unwrap()
    };
    let file = root.join("examples/cardgame.toml");
    for action in ["show", "check"] {
        let out = run(&["plan", action, file.to_str().unwrap()]);
        assert!(out.status.success());
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains("plan_hash"));
        assert_eq!(text.contains("CardGame"), action == "show");
    }
    let bad = setup(SETUP.replace("input =", "bad =").as_bytes())
        .err()
        .unwrap();
    assert_eq!((bad.line, bad.code), (3, "SP0002"));
    let mut codes = std::collections::BTreeSet::new();
    let mut record = |n: usize, line: usize, e: sporo_plan::Error| {
        assert_eq!(
            (e.code.to_string(), e.line),
            (format!("SP{n:04}"), line),
            "{}",
            e.message
        );
        codes.insert(e.code);
    };
    record(1, 1, project(b"[").unwrap_err());
    record(2, 3, bad);
    record(3, 1, project(b"format=9").unwrap_err());
    record(8, 2, project(b"#\n\xff").unwrap_err());
    // AC-M1-26. The setup language's own codes; tests/language.rs covers its other refusals.
    for (n, line, text) in [
        (102, 1, "habitat 007"),
        (103, 1, "habitat"),
        (104, 2, "run\nrun"),
        (105, 1, "[habitat]"),
    ] {
        record(n, line, language_setup(text.as_bytes()).err().unwrap());
    }
    let long = "a".repeat(256);
    for (n, line, old, new) in [
        (75, 15, r#"["ids", "numbers"]"#, r#"["ids", "ids"]"#),
        (75, 15, r#"["ids", "numbers"]"#, r#"["ids", 1]"#),
        (75, 15, r#"["ids", "numbers"]"#, "true"),
        (9, 5, "protocol = 1", "protocol = 2"),
        (10, 2, "format = 1", "format = 2"),
        (13, 3, "name = \"bot_matches", "name = \"other"),
        (14, 6, "python3", ""),
        (15, 9, "files = [\"locm/run.py", "files = [\"/bad"),
        (16, 14, "locm/measures.py", "x\", \"x"),
        (17, 36, "30000", "0"),
        (18, 17, "combo", long.as_str()),
        (19, 17, "combo", "fast"),
        (20, 33, "value =", "check ="),
        (20, 33, "value =", "measure ="),
        (21, 33, r#""int""#, r#""unknown""#),
        (
            22,
            30,
            r#"kind = "output""#,
            "kind = \"output\"\nscope = \"all\"",
        ),
        (48, 6, "python3", r"py\u0000thon"),
        (23, 22, "niche", "none"),
        (24, 21, "records", "bad"),
        (25, 24, "decks_played", ""),
        (26, 24, "decks_played", "distance_from_50pct_win_rate"),
    ] {
        let doc = SIM.replacen(old, new, 1);
        record(
            n,
            line,
            manifest(doc.as_bytes(), "bot_matches")
                .err()
                .unwrap_or_else(|| panic!("fixture {n}")),
        );
    }
    let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
    let mut reject = |n, line, s: String| {
        record(
            n,
            line,
            setup(s.as_bytes())
                .and_then(|x| x.compile(NUMBER_TUNING, &m, BASE))
                .unwrap_err(),
        )
    };
    for (n, line, old, new) in [
        (47, 18, "weight = 10", "weight = nan"),
        (47, 34, "project_seed = 42", "project_seed = 1234-06-30"),
        (11, 3, "\"decks\"", "1"),
        (12, 1, "input =", "#input ="),
        (22, 19, "scale = 40", "scope = \"all\""),
        (27, 4, "bot_matches", "Bad"),
        (28, 1, "matches_per_season", "#matches_per_season"),
        (
            29,
            5,
            "matches_per_season",
            "cases_per_season = 1\nmatches_per_season",
        ),
        (30, 22, "population = 20", "population = 0"),
        (31, 36, "mode = \"fast", "mode = \"slow"),
        (32, 11, "attack", "cost"),
        (33, 10, "min = 0", "min = 20"),
        (36, 34, "42", "-1"),
        (36, 34, "42", "\"18446744073709551616\""),
        (37, 4, "bot_matches", "other"),
        (38, 31, "play_style", "bad"),
        (39, 16, "cards_changed_at_most", "bad"),
        (40, 16, ", value = 40", ""),
        (41, 16, "value = 40", "value = true"),
        (42, 16, "value = 40", "value = 40, extra = 2"),
        (43, 21, "decks_played", "bad"),
        (
            44,
            16,
            "check = \"cards_changed_at_most\", value = 40",
            "measure = \"decks_played\"",
        ),
        (45, 18, "weight = 10", "weight = 0"),
        (46, 18, "weight = 10", "weight = 1, scope = \"none\""),
    ] {
        reject(n, line, SETUP.replacen(old, new, 1));
    }
    reject(
        34,
        9,
        format!(
            "{}genes = []\n[thrive]{}",
            SETUP.split("genes =").next().unwrap(),
            SETUP.split("[thrive]").nth(1).unwrap()
        ),
    );
    reject(
        35,
        15,
        format!(
            "{}population ={}",
            SETUP.split("less =").next().unwrap(),
            SETUP.split("population =").nth(1).unwrap()
        ),
    );
    for (n, out) in [
        (4, run(&["plan", "check", "missing.toml"])),
        (5, run(&["explain", "unknown"])),
        (7, run(&["plan", "check", "."])),
    ] {
        let expected = format!("SP{n:04}");
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains(&format!(":1: {expected} ")));
        codes.insert(HELP[n - 1].0);
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .args(["plan", "check"])
            .arg(std::ffi::OsStr::from_bytes(b"\xff"))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&out.stderr).contains(":1: SP0006 "));
        codes.insert("SP0006");
    }
    // Habitat diagnostics are exercised in tests/habitat.rs.
    codes.extend(["SP0049", "SP0050", "SP0051", "SP0052", "SP0053"]);
    // Import diagnostics are exercised in tests/inputs.rs.
    codes.extend([
        "SP0054", "SP0055", "SP0056", "SP0057", "SP0058", "SP0059", "SP0060", "SP0061", "SP0062",
        "SP0063", "SP0064", "SP0065", "SP0066", "SP0067", "SP0068", "SP0069", "SP0070", "SP0071",
        "SP0072", "SP0073", "SP0074",
    ]);
    // Promotion diagnostics are exercised in tests/promotion.rs.
    codes.extend([
        "SP0076", "SP0077", "SP0078", "SP0079", "SP0080", "SP0081", "SP0082", "SP0083", "SP0084",
        "SP0085",
    ]);
    // Fossil diagnostics are exercised in tests/fossil.rs and tests/propose.rs.
    codes.extend([
        "SP0086", "SP0087", "SP0088", "SP0089", "SP0090", "SP0091", "SP0092", "SP0093", "SP0094",
        "SP0095", "SP0096", "SP0097", "SP0098",
    ]);
    // `why`, `diff` and `debug` are exercised in tests/inspect.rs.
    codes.extend(["SP0099", "SP0100", "SP0101"]);
    // The case count is exercised in tests/check_and_run.rs.
    codes.insert("SP0106");
    assert_eq!(codes.into_iter().collect::<Vec<_>>(), HELP.map(|x| x.0));
    for (code, help) in HELP {
        assert_eq!(
            String::from_utf8(run(&["explain", code]).stdout)
                .unwrap()
                .trim(),
            help
        )
    }
}

/// AC-M1-11. Preserve large numbers, allow a single stratum.
#[test]
fn single_stratum() {
    let s = SETUP
        .replace("project_seed = 42", "project_seed = 9007199254740993")
        .replacen("value = 40", "value = 9007199254740993", 1);
    let s = format!(
        "{}[run]{}",
        s.split("[niches]").next().unwrap(),
        s.split("[run]").nth(1).unwrap()
    );
    let p = compile(&s, SIM, BASE);
    let text = std::str::from_utf8(p.bytes()).unwrap();
    assert_eq!(text.matches(r#""9007199254740993""#).count(), 2);
    assert!(!text.contains("play_style"));
}

/// AC-M1-36. Reject malformed sections, even in a version we recognize.
#[test]
fn checked_ir() {
    let p = compile(SETUP, SIM, BASE);
    let text = std::str::from_utf8(p.bytes()).unwrap();
    for (old, new) in [
        (r#""fossil":{"every":"patch"}"#, r#""fossil":["patch"]"#),
        (r#""scale":40"#, r#""scale":null"#),
        (r#","scope":null"#, ""),
        (r#""fossil":{"every":"patch"}"#, r#""fossil":{}"#),
        (r#""every":"patch""#, r#""every":"patch","extra":true"#),
        (r#""population":20"#, r#""population":"20""#),
        (r#""format":1"#, r#""format":1,"extra":true"#),
    ] {
        assert_eq!(
            Plan::read(text.replace(old, new).as_bytes()),
            Err(PlanError::Invalid)
        );
    }
}

/// AC-M1-11. Normalize real fields before hashing while keeping seeds exact.
#[test]
fn numeric_forms() {
    for value in ["1", "9007199254740992"] {
        for template in [
            SETUP.replace("scale = 40", "scale = NUM"),
            SETUP.replace("weight = 10", "weight = NUM"),
            SETUP.replace(
                r#"check = "cards_changed_at_most", value = 40"#,
                r#"measure = "decks_played", at_least = NUM"#,
            ),
            SETUP.replace(
                r#"check = "cards_changed_at_most", value = 40"#,
                r#"measure = "decks_played", at_most = NUM"#,
            ),
        ] {
            let plan = |x: &str| compile(&template.replace("NUM", x), SIM, BASE);
            assert_eq!(
                plan(value).plan_hash(),
                plan(&format!("{value}.0")).plan_hash()
            );
        }
    }
    for n in [0, i64::MAX as u64, u64::MAX] {
        let input = if n > i64::MAX as u64 {
            format!(r#""{n}""#)
        } else {
            n.to_string()
        };
        let p = compile(&SETUP.replace("42", &input), SIM, BASE);
        assert!(
            std::str::from_utf8(p.bytes())
                .unwrap()
                .contains(&format!(r#""project_seed":"{n}""#))
        );
    }
}

/// AC-M1-11. D-62 counts bytes, not characters.
#[test]
fn names_and_order() {
    let ok = format!("{}a", "é".repeat(127));
    let bad = "é".repeat(128);
    for field in ["CardGame", "Cards", "decks"] {
        assert!(setup(SETUP.replace(field, &ok).as_bytes()).is_ok());
        assert_eq!(
            setup(SETUP.replace(field, &bad).as_bytes())
                .err()
                .unwrap()
                .code,
            "SP0018"
        );
    }
    let params = |key: &str| {
        manifest(
            SIM.replace("value =", &format!("\"{key}\" =")).as_bytes(),
            "bot_matches",
        )
    };
    assert!(params(&ok).is_ok());
    assert_eq!(params(&bad).err().unwrap().code, "SP0018");
    for name in [
        "combo",
        "play_style",
        "decks_played",
        "cards_changed_at_most",
    ] {
        let change = |v: &str| manifest(SIM.replace(name, v).as_bytes(), "bot_matches");
        if name == "play_style" {
            let quoted = SIM.replace("play_style", "\"play_style\"");
            assert!(manifest(quoted.replace(name, &ok).as_bytes(), "bot_matches").is_ok());
            assert_eq!(
                manifest(quoted.replace(name, &bad).as_bytes(), "bot_matches")
                    .err()
                    .unwrap()
                    .code,
                "SP0018"
            );
        } else {
            assert!(change(&ok).is_ok());
            assert_eq!(change(&bad).err().unwrap().code, "SP0018");
        }
    }
    let shuffled = SIM.replace(r#""combo", "fast", "slow""#, r#""slow", "combo", "fast""#);
    assert_ne!(SIM, shuffled);
    let p = compile(SETUP, &shuffled, BASE);
    assert!(
        std::str::from_utf8(p.bytes())
            .unwrap()
            .contains(r#"["combo","fast","slow"]"#)
    );
}

/// AC-M1-11. Resolve the file before selecting the nearest project.
#[cfg(unix)]
#[test]
fn symlinked_setup() {
    use std::{fs, os::unix::fs::symlink};
    let dir = std::env::temp_dir().join(format!("sporo-link-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let link = dir.join("setup.toml");
    let marker = dir.join("sporo-project.toml");
    fs::write(&marker, "format = 99").unwrap();
    symlink(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/cardgame.toml"),
        &link,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
        .args(["plan", "show"])
        .arg(&link)
        .output();
    fs::remove_file(link).unwrap();
    fs::remove_file(marker).unwrap();
    fs::remove_dir(dir).unwrap();
    let out = out.unwrap();
    assert!(out.status.success(), "{:?}", out.stderr);
    assert!(String::from_utf8_lossy(&out.stdout).contains("CardGame"));
}

/// AC-M1-36. Unsafe check integers must never pass through binary64.
#[test]
fn check_integers() {
    let plans = ["9007199254740992", "9007199254740993"].map(|n| {
        let p = compile(
            &SETUP.replace("value = 40", &format!("value = {n}")),
            SIM,
            BASE,
        );
        let text = std::str::from_utf8(p.bytes()).unwrap();
        let quoted = format!("\"{n}\"");
        assert!(text.contains(&quoted));
        assert_eq!(Plan::read(p.bytes()).unwrap(), p);
        assert!(Plan::read(text.replace(&quoted, n).as_bytes()).is_err());
        p
    });
    assert_ne!(plans[0].plan_hash(), plans[1].plan_hash());
}

/// AC-M1-36. Integral floats have no fractional part in canonical JSON.
#[test]
fn float_check() {
    let m = SIM.replace("\"int\"", "\"float\"");
    for value in ["40", "9007199254740992", "9007199254740992.0"] {
        let p = compile(
            &SETUP.replace("value = 40", &format!("value = {value}")),
            &m,
            BASE,
        );
        assert_eq!(Plan::read(p.bytes()).unwrap(), p);
    }
}

/// AC-M1-11. A quoted key cannot shadow an array element.
#[test]
fn dotted_tag() {
    let doc = SIM.replace(
        r#"tags = { play_style = ["combo", "fast", "slow"] }"#,
        &format!(
            "[units.tags]\nplay_style = [\"{}\"]\n\"play_style.0\" = [\"ok\"]",
            "x".repeat(256)
        ),
    );
    let e = manifest(doc.as_bytes(), "bot_matches").err().unwrap();
    assert_eq!((e.code, e.line), ("SP0018", 18));
}

/// AC-M1-11. Unsupported values are valid TOML.
#[test]
fn unsupported_values() {
    for v in ["nan", "inf", "1234-06-30", "12:30:00"] {
        let e = setup(
            SETUP
                .replace("weight = 10", &format!("weight = {v}"))
                .as_bytes(),
        )
        .err()
        .unwrap();
        assert_eq!((e.code, e.line), ("SP0047", 18), "{e:?}");
    }
}

#[test]
fn canonical_gene_paths() {
    let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
    let input = setup(SETUP.as_bytes()).unwrap();
    for bad in [
        "A",
        "猫",
        "01",
        "-1",
        "a.b",
        "",
        &"a".repeat(65),
        " a",
        "1234567890123456",
    ] {
        for (key, code) in [("creature", "SP0060"), ("cost", "SP0061")] {
            assert_eq!(
                setup(SETUP.replace(key, bad).as_bytes())
                    .err()
                    .unwrap()
                    .code,
                code
            );
        }
        let b = format!(
            r#"[creatures."{bad}"]
attack=1"#
        );
        let e = input.compile(NUMBER_TUNING, &m, b.as_bytes()).unwrap_err();
        assert_eq!(e.code, "SP0062");
        assert!(e.message.contains(bad));
    }
    for id in ["0", "1", "10", "123456789012345", "a_2", &"a".repeat(64)] {
        assert!(
            input
                .compile(
                    NUMBER_TUNING,
                    &m,
                    format!("[creatures.{id}]\nattack=1").as_bytes()
                )
                .is_ok()
        );
    }
    assert!(setup(SETUP.replace("cost", &"a".repeat(64)).as_bytes()).is_ok());
    assert_eq!(
        input
            .compile(
                NUMBER_TUNING,
                &m,
                format!("[creatures.{}]", "a".repeat(256)).as_bytes()
            )
            .unwrap_err()
            .code,
        "SP0063"
    );
}

#[test]
fn template_bounds() {
    let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
    for (old, new) in [
        ("max = 12", "max = 13"),
        ("creature", "monster"),
        ("cost", "color"),
        ("cost", "speed"),
    ] {
        let err = setup(SETUP.replacen(old, new, 1).as_bytes())
            .unwrap()
            .compile(NUMBER_TUNING, &m, BASE)
            .unwrap_err();
        assert_eq!(err.code, "SP0066");
    }
}
/// D-88. The shipped template takes the economy's kinds and genes up to step 20.
#[test]
fn economy_genes() {
    let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
    let start = SETUP.find("genes = [").unwrap();
    let end = start + SETUP[start..].find("\n]").unwrap() + 2;
    let compile = |kind: &str, gene: &str, max: u8| {
        let genes =
            format!(r#"genes = [{{ name = "{gene}", each = "{kind}", min = 0, max = {max} }}]"#);
        let text = format!("{}{genes}{}", &SETUP[..start], &SETUP[end..]);
        setup(text.as_bytes())
            .unwrap()
            .compile(NUMBER_TUNING, &m, BASE)
    };
    for (kind, gene) in [
        ("worker", "cost_step"),
        ("worker", "rate_step"),
        ("research", "price_step"),
        ("research", "reputation_step"),
    ] {
        compile(kind, gene, 20).unwrap();
        assert_eq!(compile(kind, gene, 21).unwrap_err().code, "SP0066");
    }
}
#[test]
fn baseline_location() {
    let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
    let err = setup(SETUP.as_bytes())
        .unwrap()
        .compile(NUMBER_TUNING, &m, b"# x\n\n[creatures.01]\nattack=1")
        .unwrap_err();
    assert_eq!(err.line, 3);
}

const NUMBER_TUNING: &str = include_str!("../../../../templates/number-tuning/template.toml");

#[test]
fn baseline_filename() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("sporo-baseline-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("habitats")).unwrap();
    fs::create_dir(dir.join("examples")).unwrap();
    fs::write(dir.join("sporo-project.toml"), "format=1").unwrap();
    fs::write(dir.join("habitats/bot_matches.sim.toml"), SIM).unwrap();
    fs::write(dir.join("setup.toml"), SETUP).unwrap();
    fs::write(
        dir.join("examples/baseline_cards.toml"),
        format!("{}[creatures.01]\nattack=1", "\n".repeat(39)),
    )
    .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_sporo"))
        .current_dir(&dir)
        .args(["plan", "check", "setup.toml"])
        .output();
    fs::remove_dir_all(dir).unwrap();
    let out = result.unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(err.contains("baseline_cards.toml:40: SP0062"), "{err}");
}

/// AC-M1-11. A JSON baseline rejected by strict parsing cannot become a plan.
#[test]
fn duplicate_baseline_key() {
    let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
    let input = setup(SETUP.as_bytes()).unwrap();
    let err = input
        .compile(NUMBER_TUNING, &m, br#"{"creatures":{},"creatures":{}}"#)
        .unwrap_err();
    assert_eq!(err.code, "SP0050");
}
