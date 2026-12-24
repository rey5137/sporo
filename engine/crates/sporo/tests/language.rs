//! AC-M1-26. Language Level 1 (RFC 0004) compiles to the same plan as TOML, and refuses the rest with stable codes.
use sporo_plan::{Error, Setup, language_setup, manifest, setup};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, Instant},
};

const TOML: &str = include_str!("../../../../examples/cardgame.toml");
const LANG: &str = include_str!("../../../../examples/cardgame.sporo");
const ECONOMY_TOML: &str = include_str!("../../../../examples/economy.toml");
const ECONOMY_LANG: &str = include_str!("../../../../examples/economy.sporo");
const SIM: &str = include_str!("../../../../habitats/bot_matches.sim.toml");
const ECONOMY_SIM: &str = include_str!("../../../../habitats/economy.sim.toml");
const BASE: &[u8] = include_bytes!("../../../../examples/baseline_cards.toml");
const ECONOMY_BASE: &[u8] = include_bytes!("../../../../examples/baseline_economy.toml");
const TEMPLATE: &str = include_str!("../../../../templates/number-tuning/template.toml");

/// The card manifest with more to choose from: a second tag, a second check and a check with two parameters.
fn sim() -> String {
    SIM.replace(
        r#"tags = { play_style = ["combo", "fast", "slow"] }"#,
        r#"tags = { play_style = ["combo", "fast", "slow"], colour = ["red"] }"#,
    )
    .replace(
        "[timeouts]",
        "[[checks]]\nname = \"other_check\"\nparams = { value = \"int\" }\n\
         [[checks]]\nname = \"two\"\nparams = { value = \"int\", ratio = \"float\", text = \"string\" }\n[timeouts]",
    )
}

fn compile_with(s: Setup, sim: &str, base: &[u8], template: &str) -> Result<Vec<u8>, Error> {
    let m = manifest(sim.as_bytes(), s.simulator()).unwrap();
    s.compile(template, &m, base).map(|p| {
        let again = p.bytes().to_vec();
        assert_eq!(sporo_core::plan::Plan::read(&again).unwrap(), p);
        again
    })
}

fn toml_plan(text: &str, sim: &str, base: &[u8]) -> Vec<u8> {
    compile_with(setup(text.as_bytes()).unwrap(), sim, base, TEMPLATE)
        .unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}
fn lang_plan(text: &str, sim: &str, base: &[u8]) -> Vec<u8> {
    let s = language_setup(text.as_bytes()).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    compile_with(s, sim, base, TEMPLATE).unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}

/// Replaces the first `old`, which must be there.
fn edit(text: &str, edits: &[(&str, &str)]) -> String {
    edits.iter().fold(text.to_owned(), |text, (old, new)| {
        assert!(text.contains(old), "missing {old:?}");
        text.replacen(old, new, 1)
    })
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
}

fn sporo(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sporo"))
        .current_dir(std::env::temp_dir())
        .args(args)
        .output()
        .unwrap()
}

/// AC-M1-26. Both pairs of example files, through the library and through `sporo plan show`.
#[test]
fn example_pairs() {
    for (toml, lang, sim, base, name) in [
        (TOML, LANG, SIM, BASE, "cardgame"),
        (
            ECONOMY_TOML,
            ECONOMY_LANG,
            ECONOMY_SIM,
            ECONOMY_BASE,
            "economy",
        ),
    ] {
        assert_eq!(
            toml_plan(toml, sim, base),
            lang_plan(lang, sim, base),
            "{name}"
        );
        let show = |form: &str| {
            let file = root().join(format!("examples/{name}.{form}"));
            let out = sporo(&["plan", "show", file.to_str().unwrap()]);
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap()
        };
        assert!(show("toml").contains("plan_hash "));
        assert_eq!(show("toml"), show("sporo"));
    }
}

type Edits = [(&'static str, &'static str)];

/// AC-M1-26. RFC 0004 §3: a changed value of each key changes the plan in the same way, so no key is dropped.
#[test]
fn every_key_reaches_the_plan() {
    let sim = sim();
    let renamed = sim.replace("name = \"bot_matches\"", "name = \"other_matches\"");
    let base = toml_plan(TOML, &sim, BASE);
    assert_eq!(base, lang_plan(LANG, &sim, BASE));
    let changed = |toml: &Edits, lang: &Edits, sim: &str, base_bytes: &[u8]| {
        let a = toml_plan(&edit(TOML, toml), sim, base_bytes);
        assert_eq!(a, lang_plan(&edit(LANG, lang), sim, base_bytes), "{lang:?}");
        a
    };
    let differs = |toml: &Edits, lang: &Edits| {
        assert_ne!(changed(toml, lang, &sim, BASE), base, "{lang:?}");
    };
    differs(
        &[("\"CardGame\"", "\"Game\"")],
        &[("habitat CardGame", "habitat Game")],
    );
    differs(
        &[("\"decks\"", "\"hands\"")],
        &[("input decks", "input hands")],
    );
    assert_ne!(
        changed(
            &[("\"bot_matches\"", "\"other_matches\"")],
            &[("simulate bot_matches", "simulate other_matches")],
            &renamed,
            BASE
        ),
        base
    );
    differs(&[("= 3480", "= 3481")], &[("season 3480", "season 3481")]);
    differs(
        &[("matches_per_season = 3480", "cases_per_season = 3481")],
        &[("matches_per_season 3480", "cases_per_season 3481")],
    );
    differs(&[("\"Cards\"", "\"Deck\"")], &[("seed Cards", "seed Deck")]);
    // genes: one more, and each field.
    differs(
        &[(
            "genes = [",
            "genes = [ { name = \"cost_step\", each = \"worker\", min = 0, max = 2 },",
        )],
        &[(
            "  gene cost ",
            "  gene cost_step of each worker from 0 to 2\n  gene cost ",
        )],
    );
    differs(
        &[("\"attack\",  each", "\"cost_step\", each")],
        &[("gene attack", "gene cost_step")],
    );
    differs(
        &[(
            "\"cost\",    each = \"creature\"",
            "\"cost\", each = \"worker\"",
        )],
        &[("cost of each creature", "cost of each worker")],
    );
    differs(&[("min = 1", "min = 2")], &[("from 1", "from 2")]);
    differs(&[("max = 12", "max = 11")], &[("to 12", "to 11")]);
    // must: empty, another check, a parameter, and a measure with each bound.
    const CHECK: &str = r#"{ check = "cards_changed_at_most", value = 40 }"#;
    const LINE: &str = "must check cards_changed_at_most value 40";
    differs(&[(CHECK, "")], &[(LINE, "must none")]);
    differs(
        &[("cards_changed_at_most", "other_check")],
        &[("cards_changed_at_most", "other_check")],
    );
    differs(&[("value = 40", "value = 41")], &[("value 40", "value 41")]);
    let bound = |toml: &'static str, lang: &'static str| {
        changed(&[(CHECK, toml)], &[(LINE, lang)], &sim, BASE)
    };
    let at_least = bound(
        r#"{ measure = "decks_played", at_least = 1 }"#,
        "must measure decks_played at_least 1",
    );
    for other in [
        bound(
            r#"{ measure = "distance_from_50pct_win_rate", at_least = 1 }"#,
            "must measure distance_from_50pct_win_rate at_least 1",
        ),
        bound(
            r#"{ measure = "decks_played", at_least = 2 }"#,
            "must measure decks_played at_least 2",
        ),
        bound(
            r#"{ measure = "decks_played", at_most = 1 }"#,
            "must measure decks_played at_most 1",
        ),
        base.clone(),
    ] {
        assert_ne!(at_least, other);
    }
    // less and more: one more line, and each option.
    differs(
        &[(
            "less = [",
            "less = [ { measure = \"decks_played\", weight = 1 },",
        )],
        &[(
            "  less distance",
            "  less decks_played weight 1\n  less distance",
        )],
    );
    differs(
        &[(
            "more = [",
            "more = [ { measure = \"changes_from_current_cards\", weight = 1 },",
        )],
        &[(
            "  more decks",
            "  more changes_from_current_cards weight 1\n  more decks",
        )],
    );
    differs(
        &[("\"distance_from_50pct_win_rate\"", "\"decks_played\"")],
        &[("less distance_from_50pct_win_rate", "less decks_played")],
    );
    differs(
        &[("weight = 10", "weight = 11")],
        &[("weight 10", "weight 11")],
    );
    differs(&[("scale = 40", "scale = 41")], &[("scale 40", "scale 41")]);
    differs(
        &[("weight = 10", "weight = 10, scope = \"all\"")],
        &[("weight 10", "weight 10 scope all")],
    );
    differs(
        &[(
            "\"decks_played\", weight",
            "\"distance_from_50pct_win_rate\", weight",
        )],
        &[("more decks_played", "more distance_from_50pct_win_rate")],
    );
    differs(&[("weight = 2", "weight = 3")], &[("weight 2", "weight 3")]);
    differs(
        &[("weight = 2", "weight = 2, scale = 3")],
        &[("weight 2", "weight 2 scale 3")],
    );
    differs(
        &[("weight = 2", "weight = 2, scope = \"niche\"")],
        &[("weight 2", "weight 2 scope niche")],
    );
    differs(
        &[("population = 20", "population = 21")],
        &[("population 20", "population 21")],
    );
    assert_ne!(
        changed(&[], &[], &sim, b"changed"),
        base,
        "the baseline's content"
    );
    differs(
        &[("parents_top_pct = 20", "parents_top_pct = 21")],
        &[("parents_top_pct 20", "parents_top_pct 21")],
    );
    differs(
        &[("mutate_pct = 1", "mutate_pct = 2")],
        &[("mutate_pct 1", "mutate_pct 2")],
    );
    differs(
        &[("mutate_pct = 1", "mutate_step_pct = 50\nmutate_pct = 1")],
        &[("mutate_pct 1", "mutate_step_pct 50\n  mutate_pct 1")],
    );
    differs(
        &[("\"play_style\"", "\"colour\"")],
        &[("by play_style", "by colour")],
    );
    differs(
        &[("project_seed = 42", "project_seed = 43")],
        &[("project_seed 42", "project_seed 43")],
    );
    differs(
        &[("seasons = 100", "seasons = 101")],
        &[("seasons 100", "seasons 101")],
    );
    // These keys allow one value only. Both forms refuse another one alike.
    for (code, toml, lang) in [
        (
            "SP0030",
            ("mix_from_parents = 2", "mix_from_parents = 3"),
            ("mix_from_parents 2", "mix_from_parents 3"),
        ),
        (
            "SP0031",
            ("mode = \"fast\"", "mode = \"slow\""),
            ("mode fast", "mode slow"),
        ),
        (
            "SP0031",
            ("every = \"patch\"", "every = \"season\""),
            ("fossil every patch", "fossil every season"),
        ),
    ] {
        let a = setup(edit(TOML, &[toml]).as_bytes()).err().unwrap();
        let b = language_setup(edit(LANG, &[lang]).as_bytes())
            .err()
            .unwrap();
        assert_eq!((a.code, b.code), (code, code));
    }
}

/// Reverses the order of the parts, and of the one-value lines inside them.
fn reordered(text: &str) -> String {
    let mut parts: Vec<Vec<&str>> = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        if line.starts_with(' ') {
            parts.last_mut().unwrap().push(line);
        } else {
            parts.push(vec![line]);
        }
    }
    for part in &mut parts {
        let head = part[0].split_whitespace().next().unwrap();
        if matches!(head, "habitat" | "breed" | "run") {
            part[1..].reverse();
        } else if head == "thrive" {
            // The baseline and the population move to the front; the lists keep their own order.
            let at = part.len() - 2;
            part[1..].rotate_left(at - 1);
        }
    }
    parts.reverse();
    parts.concat().join("\n") + "\n"
}

/// AC-M1-26. RFC 0004 §5: each row of the table.
#[test]
fn differences_that_change_the_hash_or_not() {
    let base = lang_plan(LANG, SIM, BASE);
    let same = |text: String| assert_eq!(lang_plan(&text, SIM, BASE), base, "{text}");
    // Comments, blanks, indentation, line ends, a byte order mark and no last line end.
    same(LANG.replace('\n', "  # note\r\n"));
    same(format!(
        "\u{feff}\n# first\n\t{}",
        LANG.replace("\n  ", "\n").replace(' ', " \t ").trim_end()
    ));
    // The order of parts, of one-value lines and of options.
    assert_ne!(reordered(LANG), LANG);
    same(reordered(LANG));
    same(edit(LANG, &[("weight 1 scale 40", "scale 40 weight 1")]));
    // The order of parameters.
    let sim = sim();
    let two = |line: &str| {
        lang_plan(
            &edit(LANG, &[("must check cards_changed_at_most value 40", line)]),
            &sim,
            BASE,
        )
    };
    assert_eq!(
        two("must check two value 1 ratio 2 text \"a\""),
        two("must check two text \"a\" ratio 2.0 value 1")
    );
    // The two names of the season count.
    same(edit(LANG, &[("matches_per_season", "cases_per_season")]));
    // 4, 4.0 or 4e0.
    for form in ["10.0", "1e1", "100e-1"] {
        same(edit(LANG, &[("weight 10", &format!("weight {form}"))]));
        same(edit(LANG, &[("scale 40", "scale 4e1")]));
        let bound = |x: &str| {
            let line = format!("must measure decks_played at_least {x}");
            let text = edit(
                LANG,
                &[("must check cards_changed_at_most value 40", &line)],
            );
            lang_plan(&text, SIM, BASE)
        };
        assert_eq!(bound("10"), bound(form));
    }
    // A scope left out, or written with the manifest's default.
    same(edit(LANG, &[("weight 10", "weight 10 scope niche")]));
    same(edit(LANG, &[("weight 2", "weight 2 scope all")]));
    // mutate_step_pct left out, or equal to mutate_pct.
    same(edit(
        LANG,
        &[("mutate_pct 1", "mutate_step_pct 1\n  mutate_pct 1")],
    ));
    // Another baseline path with the same bytes.
    same(edit(
        LANG,
        &[("\"examples/baseline_cards.toml\"", "\"elsewhere\"")],
    ));
    // The order of gene lines, of less, more and must lines is kept, as TOML keeps its arrays.
    let swap = |text: &str, a: &str, b: &str| edit(text, &[(a, "@"), (b, a), ("@", b)]);
    let attack_toml = "  { name = \"attack\",  each = \"creature\", min = 0, max = 12 },\n";
    let cost_toml = "  { name = \"cost\",    each = \"creature\", min = 0, max = 12 },\n";
    let genes = lang_plan(
        &swap(
            LANG,
            "  gene cost of each creature from 0 to 12\n",
            "  gene attack of each creature from 0 to 12\n",
        ),
        SIM,
        BASE,
    );
    assert_ne!(genes, base);
    assert_eq!(
        genes,
        toml_plan(&swap(TOML, cost_toml, attack_toml), SIM, BASE)
    );
    let less = lang_plan(
        &swap(
            LANG,
            "  less distance_from_50pct_win_rate weight 10\n",
            "  less changes_from_current_cards weight 1 scale 40\n",
        ),
        SIM,
        BASE,
    );
    assert_ne!(less, base);
    assert_eq!(
        less,
        toml_plan(
            &swap(
                TOML,
                "  { measure = \"distance_from_50pct_win_rate\", weight = 10 },\n",
                "  { measure = \"changes_from_current_cards\",  weight = 1, scale = 40 },\n"
            ),
            SIM,
            BASE
        )
    );
    for (list, one, two) in [
        (
            "more",
            (
                "more decks_played weight 2",
                "{ measure = \"decks_played\", weight = 2 }",
            ),
            (
                "more changes_from_current_cards weight 1",
                "{ measure = \"changes_from_current_cards\", weight = 1 }",
            ),
        ),
        (
            "must",
            (
                "must check cards_changed_at_most value 40",
                "{ check = \"cards_changed_at_most\", value = 40 }",
            ),
            (
                "must measure decks_played at_least 1",
                "{ measure = \"decks_played\", at_least = 1 }",
            ),
        ),
    ] {
        let toml_line = format!("{list} = [{}]", one.1);
        let both = |x: (&str, &str), y: (&str, &str)| {
            let lang = edit(LANG, &[(one.0, &format!("{}\n  {}", x.0, y.0))]);
            let toml = edit(
                TOML,
                &[(&toml_line, &format!("{list} = [{}, {}]", x.1, y.1))],
            );
            let plan = lang_plan(&lang, SIM, BASE);
            assert_eq!(plan, toml_plan(&toml, SIM, BASE), "{list}");
            plan
        };
        assert_ne!(both(one, two), both(two, one), "{list}");
    }
    // A `less` line moved past a `more`, `must` or `population` line: each list keeps only its own order.
    let line = "  less changes_from_current_cards weight 1 scale 40\n";
    for after in ["  more decks_played weight 2\n", "  population 20"] {
        let moved = edit(LANG, &[(line, "")]);
        let at = moved.find(after).unwrap();
        let at = at + moved[at..].find('\n').unwrap() + 1;
        same(format!("{}{line}{}", &moved[..at], &moved[at..]));
    }
    let before_must = edit(
        &edit(
            LANG,
            &[("  must check cards_changed_at_most value 40\n", "")],
        ),
        &[(
            line,
            &format!("{line}  must check cards_changed_at_most value 40\n"),
        )],
    );
    same(before_must);
}

/// AC-M1-26. Names outside `word`, escapes, large integers, `must none` and no `niches` match their TOML twins.
#[test]
fn unusual_values_match() {
    let sim = sim();
    let pair = |toml: &Edits, lang: &Edits| {
        let a = toml_plan(&edit(TOML, toml), &sim, BASE);
        assert_eq!(a, lang_plan(&edit(LANG, lang), &sim, BASE), "{lang:?}");
        a
    };
    pair(
        &[
            ("\"CardGame\"", "\"5_unlocks\""),
            ("\"decks\"", "\"my decks #1\""),
            ("\"Cards\"", "\"Cárds é\""),
        ],
        &[
            ("habitat CardGame", "habitat \"5_unlocks\""),
            ("input decks", "input\t\"my decks #1\"# comment"),
            ("seed Cards", "seed \"Cárds é\""),
        ],
    );
    pair(
        &[("\"CardGame\"", r#""a\"b\\c\n\u001b\u202e""#)],
        &[("CardGame", r#""a\"b\\c\u000a\u001b\u202e""#)],
    );
    let check = r#"{ check = "cards_changed_at_most", value = 40 }"#;
    let line = "must check cards_changed_at_most value 40";
    pair(
        &[(
            check,
            r#"{ check = "two", value = 9007199254740993, ratio = 9007199254740992.0, text = "a\tb" }"#,
        )],
        &[(
            line,
            r#"must check two value 9007199254740993 ratio 9007199254740992.0 text "a\u0009b""#,
        )],
    );
    pair(
        &[(
            "project_seed = 42",
            "project_seed = \"18446744073709551615\"",
        )],
        &[("project_seed 42", "project_seed 18446744073709551615")],
    );
    pair(&[(check, "")], &[(line, "must none")]);
    let none = pair(
        &[("[niches]\nby = \"play_style\"", "")],
        &[("niches by play_style", "")],
    );
    assert!(!String::from_utf8(none).unwrap().contains("play_style"));
}

/// The refusal of a language file, from the parser, the checker or the compiler.
fn refusal(text: &[u8]) -> Result<(), Error> {
    let s = language_setup(text)?;
    if s.simulator() != "bot_matches" {
        return Ok(());
    }
    compile_with(s, SIM, BASE, TEMPLATE).map(|_| ())
}

fn assert_plain(e: &Error) {
    assert!(
        !e.message
            .chars()
            .any(|c| c.is_control()
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')),
        "{e:?}"
    );
}

/// AC-M1-26. RFC 0004 §6: each new code, each message and each trap, with its line.
#[test]
fn language_refusals() {
    let check = "must check cards_changed_at_most value 40";
    let refuse = |old: &str, new: &str, code: &str, line: usize, message: &str| {
        let e = refusal(edit(LANG, &[(old, new)]).as_bytes()).expect_err(new);
        assert_eq!((e.code, e.line), (code, line), "{new}: {}", e.message);
        assert!(e.message.contains(message), "{new}: {}", e.message);
        assert_plain(&e);
    };
    // Bad text.
    for (old, new, line, message) in [
        ("3480 ", "007 ", 4, "007 is not a number. Write 7."),
        ("3480 ", "3_480 ", 4, "Write 3480."),
        ("3480 ", "+5 ", 4, "Write 5."),
        ("3480 ", "-0 ", 4, "-0 is not a number"),
        ("3480 ", ".5 ", 4, ".5 is not a number."),
        ("3480 ", "1e ", 4, "1e is not a number."),
        ("3480 ", "--1 ", 4, "--1 is not a number."),
        ("3480 ", "1E5 ", 4, "1E5 is not a number."),
        ("decks\n", "de.cks\n", 2, "de.cks is not a word."),
        ("decks\n", "\"decks\n", 2, "closing quote"),
        ("decks\n", "\"a\\n\"\n", 2, "Unknown escape"),
        ("decks\n", "\"\\u00\"\n", 2, "four lowercase hex"),
        ("decks\n", "\"\\u001B\"\n", 2, "four lowercase hex"),
        ("decks\n", "\"\\u0041\"\n", 2, "only for hidden"),
        ("decks\n", "\"\\ud800\"\n", 2, "only for hidden"),
        ("decks\n", "de\u{1b}cks\n", 2, "hidden character"),
        ("decks\n", "\"a\tb\"\n", 2, "hidden character"),
        ("decks\n", "decks # \u{202e}\n", 2, "hidden character"),
        ("decks\n", "decks\r\r\n", 2, "hidden character"),
        ("decks\n", "de\0cks\n", 2, "hidden character"),
    ] {
        refuse(old, new, "SP0102", line, message);
    }
    // No suggestion where it would name another value, or one too long to show whole.
    let zeros = format!("1{}", ",000".repeat(19));
    let plus = format!("+1{}", "0".repeat(55));
    for text in [
        "0,9", "1,23", "0,900", "1234,000", "1,000,00", "20%", "90%", "1__000", "1_", "+-", "-00",
        &zeros, &plus,
    ] {
        let e = language_setup(edit(LANG, &[("weight 10", &format!("weight {text}"))]).as_bytes())
            .err()
            .unwrap();
        assert_eq!((e.code, e.line), ("SP0102", 13), "{text}: {}", e.message);
        assert_eq!(
            e.message,
            format!("{} is not a number.", sporo_plan::shown(text))
        );
    }
    refuse("3480 ", "-007 ", "SP0102", 4, "Write -7.");
    // Bad line.
    for (old, new, line, message) in [
        ("input decks", "input", 2, "input takes one value."),
        ("input decks", "input decks now", 2, "takes one value"),
        (
            "input decks",
            "input \"decks\"",
            2,
            "decks needs no quotes.",
        ),
        ("input decks", "\"input\" decks", 2, "bare word"),
        ("input decks", "input \"a\"b", 2, "space"),
        ("seed Cards", "seed", 6, "Write this line as"),
        ("thrive\n", "thrive hard\n", 11, "stands alone"),
        ("niches by play_style", "niches play_style", 24, "niches by"),
        ("fossil every patch", "fossil patch", 31, "fossil every"),
        ("of each creature", "of creature", 7, "gene NAME of each"),
        (
            "baseline \"examples/baseline_cards.toml\"",
            "baseline here",
            17,
            "quoted path",
        ),
        (
            "population 20",
            "population many",
            16,
            "many is not a value.",
        ),
        ("weight 10", "weight", 13, "weight needs a value."),
        (check, "must", 12, "Write: must check"),
        (check, "must check", 12, "needs a name"),
        (check, "must check x value", 12, "value needs a value."),
        (check, "must check x value big", 12, "big is not a value."),
        (check, "must check x 1 2", 12, "1 is not a name."),
        (check, "must none here", 12, "Write: must check"),
        (
            check,
            "must none\n  must none",
            13,
            "must none stands alone.",
        ),
        (
            check,
            "must none\n  must check x",
            13,
            "must none stands alone.",
        ),
        (
            check,
            "must check x\n  must none",
            13,
            "must none stands alone.",
        ),
    ] {
        refuse(old, new, "SP0103", line, message);
    }
    // Repeated.
    for (old, new, line) in [
        ("input decks", "input decks\n  input decks", 3),
        ("thrive\n", "thrive\n  population 3\n", 17),
        (
            "fossil every patch",
            "fossil every patch\nfossil every patch",
            32,
        ),
        ("fossil every patch", "habitat x", 31),
        ("weight 10", "weight 10 weight 10", 13),
        (
            check,
            "must check cards_changed_at_most value 4 value 40",
            12,
        ),
        // A pair must never overwrite or change the selector.
        (check, "must check a check 3", 12),
    ] {
        refuse(old, new, "SP0104", line, "appears twice");
    }
    refuse(
        "habitat CardGame",
        "[habitat]",
        "SP0105",
        1,
        "this is TOML. Name the file .toml.",
    );
    refuse(
        "habitat CardGame",
        "\n# c\n  [x]",
        "SP0105",
        3,
        "this is TOML",
    );
    // Unknown words, and words in the wrong part.
    for (old, new, line, message) in [
        (
            "habitat CardGame",
            "  input decks\nhabitat CardGame",
            1,
            "wrong part",
        ),
        (
            "input decks",
            "inputs decks",
            2,
            "unknown word inputs. Example: input my_cases.",
        ),
        (
            "input decks",
            "seasons 3",
            2,
            "seasons is in the wrong part.",
        ),
        ("input decks", "7 decks", 2, "unknown word 7"),
        (
            "fossil every patch",
            "fossil every patch\n  seasons 3",
            32,
            "seasons does not fit. fossil takes no more lines.",
        ),
        ("weight 10", "weigh 10", 13, "unknown word weigh."),
        (
            "weight 10",
            "weight 10 measure 3",
            13,
            "unknown word measure.",
        ),
        (
            "weight 10",
            "weight 10 at_least 3",
            13,
            "unknown word at_least.",
        ),
        (check, "must measure m check 3", 12, "unknown word check."),
        (check, "must measure m weight 3", 12, "unknown word weight."),
        (
            check,
            "must measure m at_least 1 measure 3",
            12,
            "unknown word measure.",
        ),
    ] {
        refuse(old, new, "SP0002", line, message);
    }
    // Values the shared checker would not see as the language means them.
    refuse(
        "project_seed 42",
        "project_seed \"42\"",
        "SP0011",
        27,
        "without quotes",
    );
    refuse(
        "population 20",
        "population 20.0",
        "SP0011",
        16,
        "population: expected a whole number",
    );
    refuse(
        "population 20",
        "population \"20\"",
        "SP0011",
        16,
        "whole number",
    );
    refuse(
        "population 20",
        "population true",
        "SP0011",
        16,
        "whole number",
    );
    refuse(
        "population 20",
        "population 99999999999999999999",
        "SP0030",
        16,
        "out of range",
    );
    refuse(
        "population 20",
        "population 9223372036854775808",
        "SP0030",
        16,
        "out of range",
    );
    refuse(
        "weight 10",
        "weight 1e999",
        "SP0047",
        13,
        "1e999 is not finite.",
    );
    // A parameter named `measure` goes to the checker.
    refuse(
        check,
        "must check cards_changed_at_most value 4 measure b",
        "SP0042",
        12,
        "measure: unknown",
    );
    // The checker's messages use the words on the line.
    for (old, new, code, line, message) in [
        ("weight 10", "", "SP0012", 13, "less has no weight"),
        ("  input decks\n", "", "SP0012", 1, "habitat has no input"),
        (
            "  must check cards_changed_at_most value 40\n",
            "",
            "SP0012",
            11,
            "thrive has no must",
        ),
        (
            "fossil every patch",
            "",
            "SP0012",
            1,
            "there is no fossil line",
        ),
        (
            "  matches_per_season 3480",
            "  ",
            "SP0028",
            1,
            "habitat has no matches_per_season",
        ),
        (
            check,
            "must measure decks_played",
            "SP0044",
            12,
            "must measure needs one of",
        ),
        (
            check,
            "must check cards_changed_at_most",
            "SP0040",
            12,
            "must check lacks a parameter",
        ),
        (
            "input decks",
            "input 5",
            "SP0011",
            2,
            "input: expected a name",
        ),
    ] {
        refuse(old, new, code, line, message);
    }
    let none = edit(
        LANG,
        &[
            ("gene cost", "#"),
            ("gene attack", "#"),
            ("gene defense", "#"),
        ],
    );
    let e = language_setup(none.as_bytes()).err().unwrap();
    assert_eq!(
        (e.code, e.line, e.message.as_str()),
        ("SP0034", 6, "seed has no gene")
    );
}

/// AC-M1-26. RFC 0004 §6: the sample messages, word for word, each of 12 words or fewer. The second one names a
/// neutral check (D-96).
#[test]
fn sample_messages() {
    for (old, new, sample) in [
        (
            "3480 ",
            "3,480 ",
            "Line 4: 3,480 is not a number. Write 3480.",
        ),
        (
            "must check cards_changed_at_most value 40",
            "must keep every price above the one before it",
            "Line 12: keep is not a must form. Example: must check my_check.",
        ),
        (
            "baseline \"examples/baseline_cards.toml\"",
            "beat baseline current_rates",
            "Line 17: unknown word beat. Example: baseline \"examples/baseline_cards.toml\".",
        ),
    ] {
        let e = language_setup(edit(LANG, &[(old, new)]).as_bytes())
            .err()
            .unwrap();
        let said = format!("Line {}: {}", e.line, e.message);
        assert_eq!(said, sample);
        assert!(said.split_whitespace().count() <= 12, "{said}");
    }
}

/// AC-M1-26. RFC 0004 §6 and §11: each shared setup code gives the same code from TOML and from its twin, each with
/// its own line.
#[test]
fn shared_codes_match() {
    const CHECK: &str = r#"{ check = "cards_changed_at_most", value = 40 }"#;
    const LINE: &str = "must check cards_changed_at_most value 40";
    let long = "a".repeat(256);
    let quoted = format!("\"{long}\"");
    let code = |s: Result<Setup, Error>, template: &str, base: &[u8]| {
        let e = s
            .and_then(|s| {
                let m = manifest(SIM.as_bytes(), "bot_matches").unwrap();
                s.compile(template, &m, base).map(|_| ())
            })
            .expect_err("accepted");
        assert_plain(&e);
        e
    };
    let both = |want: &str,
                lines: (usize, usize),
                toml: &[u8],
                lang: &[u8],
                template: &str,
                base: &[u8]| {
        let a = code(setup(toml), template, base);
        let b = code(language_setup(lang), template, base);
        assert_eq!((a.code, a.line), (want, lines.0), "toml: {}", a.message);
        assert_eq!((b.code, b.line), (want, lines.1), "language: {}", b.message);
    };
    let twin = |want: &str, lines: (usize, usize), toml: &[(&str, &str)], lang: &[(&str, &str)]| {
        let (toml, lang) = (edit(TOML, toml), edit(LANG, lang));
        both(
            want,
            lines,
            toml.as_bytes(),
            lang.as_bytes(),
            TEMPLATE,
            BASE,
        );
    };
    let same = |want: &str, lines: (usize, usize), toml: (&str, &str), lang: (&str, &str)| {
        twin(want, lines, &[toml], &[lang]);
    };
    let e = setup(b"#\n\xff").err().unwrap();
    let f = language_setup(b"#\n\xff").err().unwrap();
    assert_eq!((e.code, e.line, f.code, f.line), ("SP0008", 2, "SP0008", 2));
    same(
        "SP0002",
        (3, 2),
        ("input =", "bad ="),
        ("input decks", "bad decks"),
    );
    same(
        "SP0011",
        (22, 16),
        ("population = 20", "population = 20.0"),
        ("population 20", "population 20.0"),
    );
    same(
        "SP0012",
        (18, 13),
        (", weight = 10", ""),
        (" weight 10", ""),
    );
    same(
        "SP0018",
        (3, 2),
        ("\"decks\"", &quoted),
        ("decks\n", &format!("{long}\n")),
    );
    same(
        "SP0022",
        (19, 14),
        ("scale = 40", "scope = \"all\""),
        ("scale 40", "scope all"),
    );
    same(
        "SP0027",
        (4, 3),
        ("\"bot_matches\"", "\"Bad\""),
        ("bot_matches", "Bad"),
    );
    same(
        "SP0028",
        (1, 1),
        ("matches_per_season", "#"),
        ("matches_per_season 3480", ""),
    );
    same(
        "SP0029",
        (5, 4),
        (
            "matches_per_season",
            "cases_per_season = 1\nmatches_per_season",
        ),
        (
            "  matches_per_season",
            "  cases_per_season 1\n  matches_per_season",
        ),
    );
    same(
        "SP0030",
        (22, 16),
        ("population = 20", "population = 0"),
        ("population 20", "population 0"),
    );
    same(
        "SP0031",
        (36, 29),
        ("\"fast\"", "\"slow\""),
        ("mode fast", "mode slow"),
    );
    same(
        "SP0032",
        (11, 8),
        ("\"attack\"", "\"cost\""),
        ("gene attack", "gene cost"),
    );
    same(
        "SP0033",
        (10, 7),
        ("min = 0", "min = 20"),
        ("from 0", "from 20"),
    );
    let gene_lines = "  gene cost of each creature from 0 to 12\n  gene attack of each creature from 0 to 12\n  \
                      gene defense of each creature from 1 to 12\n";
    let head = TOML.split("genes =").next().unwrap();
    let tail = TOML.split("[thrive]").nth(1).unwrap();
    both(
        "SP0034",
        (9, 6),
        format!("{head}genes = []\n[thrive]{tail}").as_bytes(),
        edit(LANG, &[(gene_lines, "")]).as_bytes(),
        TEMPLATE,
        BASE,
    );
    let scores = "  less distance_from_50pct_win_rate weight 10\n  \
                  less changes_from_current_cards weight 1 scale 40\n  more decks_played weight 2\n";
    let head = TOML.split("less =").next().unwrap();
    let tail = TOML.split("population =").nth(1).unwrap();
    both(
        "SP0035",
        (15, 11),
        format!("{head}population ={tail}").as_bytes(),
        edit(LANG, &[(scores, "")]).as_bytes(),
        TEMPLATE,
        BASE,
    );
    same(
        "SP0036",
        (34, 27),
        ("42", "-1"),
        ("project_seed 42", "project_seed -1"),
    );
    same(
        "SP0037",
        (4, 3),
        ("\"bot_matches\"", "\"other\""),
        ("simulate bot_matches", "simulate other"),
    );
    same(
        "SP0038",
        (31, 24),
        ("\"play_style\"", "\"bad\""),
        ("by play_style", "by bad"),
    );
    same(
        "SP0039",
        (16, 12),
        ("cards_changed_at_most", "bad"),
        ("cards_changed_at_most", "bad"),
    );
    same("SP0040", (16, 12), (", value = 40", ""), (" value 40", ""));
    same(
        "SP0041",
        (16, 12),
        ("value = 40", "value = true"),
        ("value 40", "value true"),
    );
    same(
        "SP0042",
        (16, 12),
        ("value = 40", "value = 40, extra = 2"),
        ("value 40", "value 40 extra 2"),
    );
    same(
        "SP0043",
        (21, 15),
        ("\"decks_played\"", "\"bad\""),
        ("more decks_played", "more bad"),
    );
    same(
        "SP0044",
        (16, 12),
        (CHECK, "{ measure = \"decks_played\" }"),
        (LINE, "must measure decks_played"),
    );
    same(
        "SP0045",
        (18, 13),
        ("weight = 10", "weight = 0"),
        ("weight 10", "weight 0"),
    );
    same(
        "SP0046",
        (18, 13),
        ("weight = 10", "weight = 1, scope = \"none\""),
        ("weight 10", "weight 1 scope none"),
    );
    same(
        "SP0047",
        (18, 13),
        ("weight = 10", "weight = inf"),
        ("weight 10", "weight 1e999"),
    );
    let json: &[u8] = b"{\"a\": 1, \"a\": 2}";
    both(
        "SP0050",
        (23, 17),
        TOML.as_bytes(),
        LANG.as_bytes(),
        TEMPLATE,
        json,
    );
    same(
        "SP0060",
        (10, 7),
        ("\"creature\"", "\"Creature\""),
        ("each creature", "each Creature"),
    );
    same(
        "SP0061",
        (10, 7),
        ("\"cost\"", "\"Cost\""),
        ("gene cost", "gene Cost"),
    );
    let id: &[u8] = b"[creatures.01]\ncost = 1\n";
    both(
        "SP0062",
        (1, 1),
        TOML.as_bytes(),
        LANG.as_bytes(),
        TEMPLATE,
        id,
    );
    let path = format!("[creatures.{long}]\ncost = 1\n");
    both(
        "SP0063",
        (1, 1),
        TOML.as_bytes(),
        LANG.as_bytes(),
        TEMPLATE,
        path.as_bytes(),
    );
    both(
        "SP0064",
        (9, 7),
        TOML.as_bytes(),
        LANG.as_bytes(),
        "not = [",
        BASE,
    );
    same(
        "SP0066",
        (10, 7),
        ("max = 12", "max = 13"),
        ("to 12", "to 13"),
    );
}

/// AC-M1-26. RFC 0004 §6: a message shows at most 40 characters of the file's text, and no hidden character.
#[test]
fn hostile_text_in_messages() {
    let long = "é".repeat(300);
    let word = "a".repeat(300);
    let hidden = format!("\"\\u001b\\u009b\\u202e{long}\"");
    let check = "must check cards_changed_at_most value 40";
    for (old, new, shown) in [
        ("input decks", format!("{word} 1"), "a".repeat(40)),
        ("input decks", format!("input {word}.x"), "a".repeat(40)),
        (
            check,
            format!("must check cards_changed_at_most value 40 {hidden} 1"),
            "\\u001b".into(),
        ),
        (
            check,
            format!("must measure decks_played at_least 1 {hidden} 1"),
            "\\u001b".into(),
        ),
        ("weight 10", format!("weight 10 {word} 1"), "a".repeat(40)),
        (check, format!("{word} {check}"), "a".repeat(40)),
    ] {
        let e = refusal(edit(LANG, &[(old, &new)]).as_bytes()).expect_err(&new);
        assert_plain(&e);
        assert!(e.message.contains(&shown), "{}", e.message);
        assert!(!e.message.contains(&"a".repeat(41)) && !e.message.contains(&"é".repeat(41)));
        assert!(e.message.chars().count() < 120, "{}", e.message);
    }
    // A gene the template lacks: its name is from the file.
    let name = "z".repeat(64);
    let e = refusal(edit(LANG, &[("gene cost", &format!("gene {name}"))]).as_bytes()).unwrap_err();
    assert_eq!(e.code, "SP0066");
    assert!(!e.message.contains(&"z".repeat(41)), "{}", e.message);
}

/// AC-M1-26. RFC 0004 §11: every hostile input ends with an error or a valid plan, and in time.
#[test]
fn hostile_input() {
    let start = Instant::now();
    let try_one = |text: &[u8]| {
        if let Err(e) = refusal(text) {
            assert_plain(&e);
            assert!(e.line >= 1, "{e:?}");
        }
    };
    let digits = "9".repeat(5000);
    for text in [
        b"".to_vec(),
        b"# only\n# comments\n".to_vec(),
        b"  population 3\n".to_vec(),
        b"habitat \xc3".to_vec(),
        "\u{feff}\u{feff}habitat x\n".into(),
        "habitat x\rinput y".into(),
        "habitat \"".into(),
        "habitat \"\\".into(),
        "habitat \"\\u".into(),
        "habitat \"\\u00é".into(),
        format!("run\n  seasons {digits}\n").into(),
        format!("run\n  seasons -{digits}.{digits}e{digits}\n").into(),
        format!("run\n  seasons {},{}\n", digits, digits).into(),
    ] {
        try_one(&text);
        assert!(
            refusal(&text).is_err(),
            "{}",
            String::from_utf8_lossy(&text)
        );
    }
    // The large and the many cases run side by side.
    std::thread::scope(|scope| {
        let ten_mb = 10 << 20;
        for line in [
            "a ".repeat(ten_mb / 2),
            format!("habitat \"{}\"", "x".repeat(ten_mb)),
            "é".repeat(ten_mb / 2),
            "9".repeat(ten_mb),
            format!("thrive\n  must check x{}", " p 1".repeat(ten_mb / 4)),
        ] {
            scope.spawn(move || assert!(refusal(line.as_bytes()).is_err()));
        }
        scope.spawn(|| {
            // Distinct names, so the checker reads every one; the template then knows none.
            let genes: String = (0..1_000_000)
                .map(|i| format!("  gene g{i} of each creature from 0 to 1\n"))
                .collect();
            let many = edit(LANG, &[("seed Cards\n", &format!("seed Cards\n{genes}"))]);
            let e = refusal(many.as_bytes()).unwrap_err();
            assert_eq!((e.code, e.line), ("SP0066", 7), "{}", e.message);
        });
        // Every prefix of both examples, and each single byte replaced by a bad one.
        for text in [LANG, ECONOMY_LANG] {
            scope.spawn(move || {
                let bytes = text.as_bytes();
                for end in 0..=bytes.len() {
                    try_one(&bytes[..end]);
                }
                let mut copy = bytes.to_vec();
                for i in 0..bytes.len() {
                    for bad in [0, b'\r', b'"', b'\\', b'#', 0x1b, 0x80, 0xff] {
                        copy[i] = bad;
                        try_one(&copy);
                    }
                    copy[i] = bytes[i];
                }
            });
        }
    });
    // Generous for a loaded runner in a debug build: a quadratic pass would need hours.
    assert!(
        start.elapsed() < Duration::from_secs(60),
        "{:?}",
        start.elapsed()
    );
}

/// A project with the card manifest and baseline, in a fresh folder that is removed on drop.
struct Project(PathBuf);
impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sporo-lang-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("habitats")).unwrap();
        fs::create_dir_all(dir.join("examples")).unwrap();
        fs::write(dir.join("sporo-project.toml"), "format = 1").unwrap();
        fs::write(dir.join("habitats/bot_matches.sim.toml"), SIM).unwrap();
        fs::write(dir.join("examples/baseline_cards.toml"), BASE).unwrap();
        Self(dir)
    }
    /// Runs `plan show` on a file with this text; returns success and what was printed.
    fn show(&self, name: &str, text: Option<&str>) -> (bool, String) {
        let file = self.0.join(name);
        if let Some(text) = text {
            fs::write(&file, text).unwrap();
        }
        let out = sporo(&["plan", "show", file.to_str().unwrap()]);
        let printed = if out.status.success() {
            out.stdout
        } else {
            out.stderr
        };
        let printed = String::from_utf8(printed).unwrap();
        assert!(
            !printed.chars().any(|c| c.is_control() && c != '\n'),
            "{printed:?}"
        );
        (out.status.success(), printed)
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// AC-M1-26. RFC 0004 §7: the resolved file's name alone picks the form.
#[cfg(unix)]
#[test]
fn form_by_name() {
    use std::os::unix::fs::symlink;
    let project = Project::new("name");
    let plan = project.show("a.sporo", Some(LANG));
    assert!(plan.0, "{}", plan.1);
    assert_eq!(plan, project.show("a.toml", Some(TOML)));
    let (ok, said) = project.show("b.sporo", Some(TOML));
    assert!(!ok);
    assert!(
        said.ends_with("b.sporo:2: SP0105 this is TOML. Name the file .toml.\n")
            || said.ends_with("b.sporo:1: SP0105 this is TOML. Name the file .toml.\n"),
        "{said}"
    );
    for name in ["b.toml", "c.SPORO", ".sporo", "d.sporo.txt"] {
        let (ok, said) = project.show(name, Some(LANG));
        assert!(!ok && said.contains(&format!("{name}:1: SP0001")), "{said}");
    }
    fs::remove_file(project.0.join(".sporo")).unwrap();
    symlink(project.0.join("a.sporo"), project.0.join("link.toml")).unwrap();
    symlink(project.0.join("a.toml"), project.0.join("link.sporo")).unwrap();
    symlink(project.0.join("b.sporo"), project.0.join("wrong.toml")).unwrap();
    assert_eq!(plan, project.show("link.toml", None));
    assert_eq!(plan, project.show("link.sporo", None));
    assert!(project.show("wrong.toml", None).1.contains("SP0105"));
    // `plan check` reads it too.
    let file = project.0.join("a.sporo");
    assert!(
        sporo(&["plan", "check", file.to_str().unwrap()])
            .status
            .success()
    );
}

/// AC-M1-26. A `baseline` path from a language file reaches the terminal escaped and shortened.
#[test]
fn hostile_baseline_path() {
    let project = Project::new("path");
    let with = |path: &str| edit(LANG, &[("examples/baseline_cards.toml", path)]);
    let (ok, said) = project.show(
        "a.sporo",
        Some(&with(&format!("\\u001b[31m{}", "p".repeat(200)))),
    );
    assert!(!ok);
    assert!(
        said.contains("\\u001b[31mppp") && said.contains(":1: SP0004 "),
        "{said}"
    );
    assert!(!said.contains(&"p".repeat(41)), "{said}");
    // A missing manifest is named by the simulator's name, shortened too.
    let long = "m".repeat(64);
    let (ok, said) = project.show("s.sporo", Some(&edit(LANG, &[("bot_matches", &long)])));
    assert!(
        !ok && said.contains(&format!("{}.sim.toml:1: SP0004", "m".repeat(40))),
        "{said}"
    );
    assert!(!said.contains(&"m".repeat(41)), "{said}");
    // So is a manifest that exists and is refused.
    let manifest = project.0.join(format!("habitats/{long}.sim.toml"));
    fs::write(manifest, SIM.replace("format = 1", "format = 2")).unwrap();
    let (ok, said) = project.show("s.sporo", None);
    assert!(
        !ok && said.contains(&format!("{}.sim.toml:2: SP0010", "m".repeat(40))),
        "{said}"
    );
    assert!(!said.contains(&"m".repeat(41)), "{said}");
    // The refusal of a protected path names no path at all.
    fs::create_dir_all(project.0.join("data/promotion")).unwrap();
    let (ok, said) = project.show("b.sporo", Some(&with("data/promotion/\\u001b")));
    assert!(!ok && said.starts_with("SP0050 promotion"), "{said}");
    // An error in the baseline's content names the baseline.
    fs::write(
        project.0.join("examples/x\u{1b}"),
        "[creatures.01]\ncost = 1\n",
    )
    .unwrap();
    let (ok, said) = project.show("c.sporo", Some(&with("examples/x\\u001b")));
    assert!(
        !ok && said.contains("examples/x\\u001b:1: SP0062"),
        "{said}"
    );
}

/// AC-M1-26. R-LANG-06: what an unknown word's message tells the owner to do is accepted where it was said.
#[test]
fn examples_fit_their_part() {
    for head in [
        "",
        "habitat x\n",
        "seed x\n",
        "thrive\n",
        "breed\n",
        "run\n",
        "niches by x\n",
        "fossil every patch\n",
    ] {
        let wrong = if head.starts_with("run") {
            "input x"
        } else {
            "seasons 1"
        };
        for bad in ["foo", wrong] {
            let e = language_setup(format!("{head}{bad}\n").as_bytes())
                .err()
                .unwrap();
            assert_eq!(e.code, "SP0002", "{head}{bad}: {}", e.message);
            // These two parts are one line each, so there is no line to show.
            let line = if head.starts_with("niches") || head.starts_with("fossil") {
                assert!(e.message.ends_with("takes no more lines."), "{}", e.message);
                ""
            } else {
                let (_, example) = e.message.split_once("Example: ").expect(bad);
                example.strip_suffix('.').unwrap()
            };
            let text = format!("{head}{line}\n");
            if let Err(e) = language_setup(text.as_bytes()) {
                assert!(
                    !["SP0002", "SP0103", "SP0104"].contains(&e.code),
                    "{text}: {}",
                    e.message
                );
            }
        }
    }
}

/// A promotion row whose units all have one play style.
fn row(label: char, style: &str, units: usize) -> String {
    let units: Vec<_> = (0..units)
        .map(|i| format!(r#"{{"id":"{label}-{i}","tags":{{"play_style":"{style}"}}}}"#))
        .collect();
    format!(
        r#"{{"case":"{:064x}","seed":"1","input":{{"x":2}},"units":[{}]}}"#,
        u32::from(label),
        units.join(",")
    )
}

/// AC-M1-26. RFC 0004 §11: the codes that only the command gives are the same for a file and its twin.
#[test]
fn command_codes_match() {
    let project = Project::new("codes");
    // Runs `plan check` on both forms; each must stop with `code` at line 1.
    let twins = |code: &str, toml: &str, lang: &str| {
        for (name, text) in [("twin.toml", toml), ("twin.sporo", lang)] {
            fs::write(project.0.join(name), text).unwrap();
            let file = project.0.join(name);
            let out = sporo(&["plan", "check", file.to_str().unwrap()]);
            let said = String::from_utf8(out.stderr).unwrap();
            assert!(!out.status.success(), "{said}");
            assert!(said.contains(&format!(":1: {code} ")), "{name}: {said}");
        }
    };
    let missing = ("examples/baseline_cards.toml", "nowhere");
    twins("SP0004", &edit(TOML, &[missing]), &edit(LANG, &[missing]));
    // No project above the file.
    let outside = std::env::temp_dir().join(format!("sporo-lang-outside-{}", std::process::id()));
    fs::create_dir_all(&outside).unwrap();
    let said: Vec<_> = [("twin.toml", TOML), ("twin.sporo", LANG)]
        .map(|(name, text)| {
            fs::write(outside.join(name), text).unwrap();
            sporo(&["plan", "check", outside.join(name).to_str().unwrap()]).stderr
        })
        .into_iter()
        .map(|e| String::from_utf8(e).unwrap())
        .collect();
    fs::remove_dir_all(&outside).unwrap();
    assert!(said.iter().all(|s| s.contains(":1: SP0007 ")), "{said:?}");
    // A path that is not UTF-8 is refused by its name alone, before any file is read.
    #[cfg(unix)]
    for name in [&b"\xff.toml"[..], b"\xff.sporo"] {
        use std::os::unix::ffi::OsStrExt;
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .args(["plan", "check"])
            .arg(std::ffi::OsStr::from_bytes(name))
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stderr).contains(":1: SP0006 "));
    }
    let import = |label: char, style: &str, units: usize| {
        fs::write(project.0.join("rows.jsonl"), row(label, style, units)).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(&project.0)
            .args(["inputs", "import", "--split", "promotion", "rows.jsonl"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    import('a', "combo", 20);
    import('b', "fast", 20);
    import('c', "slow", 19);
    twins("SP0067", TOML, LANG);
    twins(
        "SP0068",
        &edit(TOML, &[("[niches]\nby = \"play_style\"", "")]),
        &edit(LANG, &[("niches by play_style", "")]),
    );
}

/// AC-M1-26. `habitat check` and `run` read a language file, and stop where a TOML file would: no train inputs.
#[test]
fn check_and_run_read_the_language() {
    let project = Project::new("run");
    fs::write(project.0.join("a.sporo"), LANG).unwrap();
    for args in [&["habitat", "check", "a.sporo"][..], &["run", "a.sporo"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .current_dir(&project.0)
            .args(args)
            .output()
            .unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(
            !out.status.success() && said.contains("SP0049 "),
            "{args:?}: {said}"
        );
    }
}
