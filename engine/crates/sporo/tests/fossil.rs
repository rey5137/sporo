//! AC-M1-20. Format 1 of the engine fossil and its bundle, and the check of both (D-80 to D-82).
#[path = "support/fossil.rs"]
mod support;
use serde_json::Value;
use sporo_conformance::Memory;
use sporo_core::{
    bundle::{self, HEADER_LIMIT, Header, TOTAL_LIMIT},
    decimal::Seed,
    fossil::{Error, FOSSIL_LIMIT, Fossil, Kind as Birth, Role},
    hash::*,
    plan::Plan,
    season::season_id,
    store::{BlobStore, Kind, MetaStore, Status},
    wire::{canonical, decode, json},
};
use sporo_engine::{
    fossil::{Blobs, Fault, Source, check},
    replay,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use support::*;

/// A folder with no project in it.
struct Empty(PathBuf);
impl Empty {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fossil-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn cli(&self, args: &[&str]) -> (bool, String) {
        let exe = Path::new(env!("CARGO_BIN_EXE_sporo"));
        let out = Command::new(exe).current_dir(&self.0).args(args).output();
        let out = out.unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    }
    /// Check a file that is refused, and return the message after its name.
    fn refused(&self, bytes: &[u8]) -> String {
        fs::write(self.0.join("file"), bytes).unwrap();
        let (ok, text) = self.cli(&["fossil", "check", "file"]);
        assert!(!ok, "{text}");
        let text = text.strip_prefix("file:1: ");
        text.expect("the message starts with the file").to_owned()
    }
}
impl Drop for Empty {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text() -> String {
    String::from_utf8(FOSSIL.to_vec()).unwrap()
}
fn check_bundle(f: &Fossil, blobs: &Blobs) -> Result<Blobs, Fault> {
    let parts: Vec<_> = blobs.iter().map(Vec::as_slice).collect();
    let source = Source::Bundle(&parts);
    check(&f.draft, Some(&f.promotion), source, LIMITS, load)
}
/// Run `op` on every position, spread over a few threads.
fn everywhere(bytes: &[u8], op: impl Fn(usize) + Sync) {
    std::thread::scope(|s| {
        for start in 0..8 {
            let op = &op;
            s.spawn(move || (start..bytes.len()).step_by(8).for_each(op));
        }
    });
}

/// AC-M1-20, INV-1. The search writes the committed bytes again, and both files read back unchanged.
#[test]
fn golden_files() {
    let mut search = Search::finished();
    let fossil = search.propose();
    assert_eq!(String::from_utf8(fossil.bytes()).unwrap(), text());
    let blobs = search.check(&fossil).unwrap();
    assert_eq!(bundle::write(&fossil.bytes(), &blobs).unwrap(), BUNDLE);

    let (read, parts) = golden();
    assert_eq!(read, fossil);
    assert_eq!(read.bytes(), FOSSIL);
    let header = Header::read(BUNDLE).unwrap();
    assert_eq!(header.total(), BUNDLE.len() as u64);
    assert_eq!(header.split(BUNDLE).unwrap()[0], FOSSIL);
    assert_eq!(parts, blobs);
    assert_eq!(check_bundle(&read, &parts).unwrap(), parts);
    assert_eq!(read.stem(), format!("golden_sim-{}", read.id()));

    // What makes these bytes worth keeping.
    for awkward in [
        "id = \"0b133dc21e3df01b5a44d4e28a5e7d32dd1e904aa1c0cc6db13984b0ac712281\"",
        "project_seed = \"18446744073709551615\"",
        r#"niche = "a \"fast\" \\ deck\u0001""#,
        "{ bits = \"f64:8000000000000000\", text = \"-0\" }",
        "{ bits = \"f64:0000000000000001\", text = \"5e-324\" }",
        "text = \"1.8000000000000002e+301\"",
        "text = \"1e+21\"",
    ] {
        assert!(text().contains(awkward), "{awkward}");
    }
    let big = b"\"9007199254740993\"";
    let output = &parts[Role::Output as usize];
    assert!(output.windows(big.len()).any(|w| w == big));
    // The component may hold paths of the build container, which are no one's.
    let mut read = parts.to_vec();
    read[Role::TemplateComponent as usize].clear();
    read.push(FOSSIL.to_vec());
    for part in read {
        let part = String::from_utf8_lossy(&part).into_owned();
        for local in [
            "/Users/",
            "/home/",
            "/tmp",
            "/var/",
            "C:\\",
            "localhost",
            ".local",
        ] {
            assert!(!part.contains(local), "{local}");
        }
    }
}

/// AC-M1-20, AC-M1-21, D-90. A plan with `mutate_step_pct` goes through a fossil, its bundle and replay.
#[test]
fn plan_with_a_step_percent() {
    let mut data = decode(plan().bytes()).unwrap();
    data["breed"]["mutate_step_pct"] = json!(100);
    let bytes = canonical(&data).unwrap();
    let make = || {
        let mut search = Search::new();
        search.plan = Plan::read(&bytes).unwrap();
        search.drive(|engine, run| engine.run(run)).unwrap();
        let fossil = search.propose();
        (search, fossil)
    };
    let (search, fossil) = make();
    assert_eq!(fossil, make().1);
    let blobs = search.check(&fossil).unwrap();
    assert_eq!(blobs[Role::Plan as usize], bytes);
    assert_ne!(fossil.draft.head.plan, golden().0.draft.head.plan);

    let bundle = bundle::write(&fossil.bytes(), &blobs).unwrap();
    let parts = Header::read(&bundle).unwrap().split(&bundle).unwrap();
    assert_eq!(Fossil::read(parts[0]).unwrap(), fossil);
    let read: Blobs = parts[1..]
        .iter()
        .map(|b| b.to_vec())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert_eq!(check_bundle(&fossil, &read).unwrap(), blobs);

    let run = fossil.draft.head.run;
    for (n, state) in search.states(run).into_iter().enumerate() {
        let id = season_id(run, n as u32);
        let replayed = replay::season(&search.meta, &search.blobs, 0, &search.grower, ENGINE, id);
        assert_eq!(replayed.unwrap().state, state);
    }
}

/// AC-M1-20. Each other kind of file is refused by its own name and code.
#[test]
fn foreign_files() {
    let dir = Empty::new("foreign");
    let old = "[fossil]\nformat = 1\nid = \"x\"\n";
    for (file, expected) in [
        (old.to_owned(), "SP0087 "),
        (old.replace("= 1", "= 2"), "SP0087 "),
        (text().replacen("format = 1", "format = 2", 1), "SP0088 "),
        (text().replacen("format = 1\n", "", 1), "SP0088 "),
        (
            text().replacen("format = 1", "format = \"1\"", 1),
            "SP0088 ",
        ),
        ("title = \"x\"\n".into(), "SP0086 "),
        (String::new(), "SP0086 "),
        (format!("{old}{}", text()), "SP0086 "),
        ("not toml".into(), "SP0086 "),
    ] {
        let refused = dir.refused(file.as_bytes());
        assert!(refused.starts_with(expected), "{refused}");
    }
    let refused = dir.refused(old.replace("= 1", "= 2").as_bytes());
    assert!(
        refused.contains("MVP 0") && refused.contains("format 2"),
        "{refused}"
    );
    let refused = dir.refused(text().replacen("format = 1", "format = 7", 1).as_bytes());
    assert!(refused.contains("format 7"), "{refused}");
    let refused = dir.refused(format!("{old}{}", text()).as_bytes());
    assert!(refused.contains("both"), "{refused}");
    // A checkout that changed the line ends says what to do about it.
    let refused = dir.refused(text().replace('\n', "\r\n").as_bytes());
    assert!(refused.starts_with("SP0089 "), "{refused}");
    assert!(
        refused.contains("CRLF") && refused.contains(".gitattributes"),
        "{refused}"
    );
    let (ok, missing) = dir.cli(&["fossil", "check", "none"]);
    assert!(!ok && missing.starts_with("none:1: SP0004 "), "{missing}");
    // A plain fossil needs the store of its project.
    fs::write(dir.0.join("plain"), FOSSIL).unwrap();
    assert!(!dir.cli(&["fossil", "check", "plain"]).0);
}

/// AC-M1-20. No edited byte is read, in either file.
#[test]
fn every_edited_byte() {
    everywhere(FOSSIL, |i| {
        for flip in [1, 0x20, 0x80] {
            let mut bytes = FOSSIL.to_vec();
            bytes[i] ^= flip;
            assert!(Fossil::read(&bytes).is_err(), "byte {i} flip {flip}");
        }
    });
    everywhere(BUNDLE, |i| {
        let mut bytes = BUNDLE.to_vec();
        bytes[i] ^= 1;
        let read = Header::read(&bytes).and_then(|h| h.split(&bytes).map(|_| ()));
        assert!(read.is_err(), "byte {i}");
    });
}

/// AC-M1-20. The same content in another spelling is not the same file.
#[test]
fn one_spelling() {
    let same = |a: &str, b: &str| {
        assert!(text().contains(a), "{a}");
        let refused = Fossil::read(text().replacen(a, b, 1).as_bytes());
        assert!(
            matches!(refused, Err(Error::Changed(_))),
            "{a:?} {b:?} {refused:?}"
        );
    };
    same("format = 1", "format=1");
    same("season = 1", "season = 0x1");
    same("\\u0001", "\\U00000001");
    same("text = \"-0\"", "text = \"0\"");
    same("verdict = \"pass\"", "verdict = \"fail\"");
    same("guarantee = \"checked\"", "guarantee = \"enforced\"");
    same("name = \"golden_sim\"", "name = \"../golden\"");
    same("derivation = 1", "derivation = 1\nextra = 1");
    same("runtime = \"wasmtime\"", "runtime = \"other\"");
    let mut file = text();
    file.push('\n');
    assert!(Fossil::read(file.as_bytes()).is_err());

    // The name enters a file name, so a right id does not excuse a separator.
    for name in ["../golden", "a/b", "a\\b", "", "."] {
        let (mut fossil, _) = golden();
        fossil.draft.simulator.name = name.into();
        let refused = Fossil::read(&fossil.bytes()).unwrap_err().to_string();
        assert!(
            refused.contains("invalid simulator name"),
            "{name}: {refused}"
        );
    }
}

type Edit = fn(&mut Fossil);
/// AC-M1-20. An edited value with a right id is refused by the value's own source.
#[test]
fn edited_values() {
    let edits: &[(Edit, &str)] = &[
        (|f| f.draft.head.plan = PlanHash(Sha256([1; 32])), "plan is"),
        (
            |f| f.draft.head.template = TemplateHash(Sha256([1; 32])),
            "template is",
        ),
        (
            |f| f.draft.head.genome = GenomeHash(Sha256([1; 32])),
            "genome is",
        ),
        (|f| f.draft.head.body = BodyHash(Sha256([1; 32])), "body is"),
        (
            |f| f.draft.head.senses = SensesHash(Sha256([1; 32])),
            "senses is",
        ),
        (|f| f.draft.birth.project_seed = Seed(1), "project_seed is"),
        (
            |f| f.draft.birth.season = 3,
            "no such niche, season or child",
        ),
        (
            |f| f.draft.birth.child = 4,
            "no such niche, season or child",
        ),
        (
            |f| f.draft.birth.niche = "c".into(),
            "no such niche, season or child",
        ),
        (
            |f| f.draft.birth.kind = Birth::Baseline,
            "do not fit kind baseline",
        ),
        (
            |f| f.draft.birth.kind = Birth::Fresh,
            "do not fit kind fresh",
        ),
        (
            |f| f.draft.birth.parents.truncate(1),
            "do not fit kind bred",
        ),
        (
            |f| f.draft.simulator.name = "other".into(),
            "simulator name is",
        ),
        (
            |f| f.draft.simulator.sim_id = SimId(Sha256([1; 32])),
            "sim_id is",
        ),
        (
            |f| f.draft.simulator.settings = SettingsHash(Sha256([1; 32])),
            "simulator settings is",
        ),
        (
            |f| f.draft.simulator.language = "ruby".into(),
            "language is",
        ),
        (
            |f| f.draft.simulator.language_version = "3".into(),
            "language_version is",
        ),
        (
            |f| f.draft.simulator.sdk_version = "3".into(),
            "sdk_version is",
        ),
        (|f| f.draft.sandbox.toolchain = "1".into(), "toolchain is"),
        (|f| f.draft.sandbox.world = "w".into(), "world is"),
        (
            |f| f.draft.sandbox.runtime_version = "1.0.0".into(),
            "runtime_version is",
        ),
        (
            |f| f.draft.judge.score_plan = ScorePlanHash(Sha256([1; 32])),
            "score_plan is",
        ),
        (|f| f.draft.judge.version = 2, "judge version 2"),
        (|f| f.draft.train.scores[2].score = 1.3, "b score is 1.3"),
        (
            |f| f.draft.train.scores[0].lines[0].gain = 0.5,
            "overall tiny gain is 0.5",
        ),
        (
            |f| f.draft.train.scores[0].lines[1].gain = -0.,
            "overall drift gain is -0.0",
        ),
        (
            |f| f.draft.train.scores[2].lines[2].candidate = 1e301,
            "b wide gain is",
        ),
        (
            |f| f.draft.train.scores[2].lines[1].baseline = 0.,
            "drift differs between",
        ),
        (
            |f| f.draft.train.scores[1].niche = Some("c".into()),
            "score lines do not match",
        ),
        (
            |f| f.draft.train.scores[1].lines[1].measure = "x".into(),
            "score lines do not match",
        ),
        (|f| drop(f.draft.train.scores.pop()), "train"),
        (|f| f.promotion.lower = 0.05, "do not give a pass"),
        (|f| f.promotion.units = 59, "do not give a pass"),
        (
            |f| f.draft.changes.get_mut("creatures.1.attack").unwrap().1 = 8,
            "[changes] is not",
        ),
        (|f| f.draft.changes.clear(), "[changes] is not"),
    ];
    let refuse = |f: &Fossil, expected: &str| {
        // The file itself is sound, also inside a new bundle.
        assert_eq!(&Fossil::read(&f.bytes()).unwrap(), f, "{expected}");
        let (_, blobs) = golden();
        let e = check_bundle(f, &blobs).expect_err(expected).to_string();
        assert!(e.contains(expected), "{expected}: {e}");
    };
    for (edit, expected) in edits {
        let (mut fossil, _) = golden();
        edit(&mut fossil);
        rederive(&mut fossil);
        refuse(&fossil, expected);
    }
    // The ids that [`rederive`] would repair.
    let ids: &[(Edit, &str)] = &[
        (|f| f.draft.head.run = Sha256([1; 32]), "run is"),
        (|f| f.draft.head.candidate = Sha256([1; 32]), "candidate is"),
        (
            |f| f.draft.birth.season_seed = Sha256([1; 32]),
            "season_seed is",
        ),
        (
            |f| f.draft.sandbox.settings = SettingsHash(Sha256([1; 32])),
            "sandbox settings is",
        ),
        (|f| f.draft.sandbox.fuel = Seed(9), "sandbox settings is"),
        (
            |f| f.promotion.settings = SettingsHash(Sha256([1; 32])),
            "promotion settings is",
        ),
        (|f| f.promotion.rule.resamples = 9, "promotion settings is"),
        (
            |f| f.promotion.test = TestKey(Sha256([1; 32])),
            "promotion test is",
        ),
        (
            |f| f.promotion.inputs = InputSetHash(Sha256([1; 32])),
            "promotion test is",
        ),
    ];
    for (edit, expected) in ids {
        let (mut fossil, _) = golden();
        edit(&mut fossil);
        refuse(&fossil, expected);
    }
}

/// R-SEC-08. A name too long to hash is refused, not a crash.
#[test]
fn names_too_long_to_hash() {
    let edits: [Edit; 2] = [
        |f| f.draft.head.engine = "1".repeat(256),
        |f| f.draft.sandbox.runtime_version = "1".repeat(256),
    ];
    for edit in edits {
        let (mut fossil, blobs) = golden();
        edit(&mut fossil);
        let e = check_bundle(&fossil, &blobs).unwrap_err().to_string();
        assert!(e.contains("not hashable"), "{e}");
    }
}

/// AC-M1-20. A sound bundle with an edited score is refused by the command, before anything grows.
#[test]
fn edited_score_command() {
    let dir = Empty::new("score");
    let (mut fossil, blobs) = golden();
    fossil.draft.train.scores[0].score = 1.3;
    let refused = dir.refused(&bundle::write(&fossil.bytes(), &blobs).unwrap());
    assert!(
        refused.starts_with("SP0093 overall score is 1.3"),
        "{refused}"
    );
}

/// AC-M1-20. Edited parts under their right hashes are refused by what they hold.
#[test]
fn edited_blobs() {
    type Edit = fn(Vec<u8>) -> Vec<u8>;
    fn spaced(mut b: Vec<u8>) -> Vec<u8> {
        b.push(b' ');
        b
    }
    let edits: &[(Role, Edit, &str)] = &[
        (Role::Plan, spaced, "blob plan is no canonical plan"),
        (Role::Baseline, spaced, "blob baseline is not canonical"),
        (Role::Genome, spaced, "blob genome holds no canonical genes"),
        (
            Role::TemplateManifest,
            spaced,
            "blob template_manifest is not canonical",
        ),
        (Role::TemplateComponent, spaced, "template: "),
        (
            Role::Simulator,
            |_| b"x".to_vec(),
            "blob simulator is no SimId preimage",
        ),
        (
            Role::Simulator,
            |b| [&b[..b.len() - 1], b"x"].concat(),
            "simulator settings is",
        ),
        (Role::SimulatorSettings, spaced, "simulator settings is"),
        (Role::Output, spaced, "the winner grew output "),
    ];
    for (role, edit, expected) in edits {
        let (mut fossil, mut blobs) = golden();
        let part = &mut blobs[*role as usize];
        *part = edit(std::mem::take(part));
        rehash(&mut fossil, &blobs);
        let e = check_bundle(&fossil, &blobs).unwrap_err().to_string();
        assert!(e.contains(expected), "{}: {e}", role.name());
    }
    // The command names a wrong output with its own code.
    let (mut fossil, mut blobs) = golden();
    let output = String::from_utf8(blobs[Role::Output as usize].clone()).unwrap();
    blobs[Role::Output as usize] = output.replace(":9", ":8").into();
    assert_ne!(blobs[Role::Output as usize], output.as_bytes());
    rehash(&mut fossil, &blobs);
    let dir = Empty::new("output");
    let refused = dir.refused(&bundle::write(&fossil.bytes(), &blobs).unwrap());
    assert!(
        refused.starts_with("SP0094 the winner grew output "),
        "{refused}"
    );
}

/// AC-M1-20. A bundle needs no project, its name says nothing, and the check leaves no file.
#[test]
fn bundle_alone() {
    let dir = Empty::new("alone");
    fs::write(dir.0.join("any name.toml"), BUNDLE).unwrap();
    let (ok, text) = dir.cli(&["fossil", "check", "any name.toml"]);
    let id = golden().0.id();
    assert!(ok, "{text}");
    let expected = format!("fossil {id} ok (measures and promotion recorded, not proved)\n");
    assert_eq!(text, expected);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);

    // It exports to the same bytes, and never over a file.
    let (ok, text) = dir.cli(&["fossil", "export", "any name.toml", "again"]);
    assert!(ok, "{text}");
    let hash = golden().0.bundle_hash().0;
    assert_eq!(text, format!("bundle again bundle_hash {hash}\n"));
    assert_eq!(fs::read(dir.0.join("again")).unwrap(), BUNDLE);
    fs::write(dir.0.join("again"), "mine").unwrap();
    let (ok, text) = dir.cli(&["fossil", "export", "any name.toml", "again"]);
    assert!(!ok && text.starts_with("again:1: SP0098 "), "{text}");
    assert_eq!(fs::read(dir.0.join("again")).unwrap(), b"mine");
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}

/// R-DET-07. Another pin is checked on this engine's own version, and both are named.
#[test]
fn other_wasmtime_pin() {
    let (mut fossil, mut blobs) = golden();
    fossil.draft.sandbox.runtime_version = "1.2.3".into();
    let manifest = &mut blobs[Role::TemplateManifest as usize];
    let mut value: Value = decode(manifest).unwrap();
    value["wasmtime"] = json!("=1.2.3");
    *manifest = canonical(&value).unwrap();
    rehash(&mut fossil, &blobs);
    let dir = Empty::new("pin");
    fs::write(
        dir.0.join("b"),
        bundle::write(&fossil.bytes(), &blobs).unwrap(),
    )
    .unwrap();
    let (ok, text) = dir.cli(&["fossil", "check", "b"]);
    assert!(ok, "{text}");
    let own = SandboxSettings::VERSION;
    assert!(
        text.ends_with(&format!("; grown on Wasmtime {own}, pinned 1.2.3)\n")),
        "{text}"
    );
}

/// R-SEC-08. A stranger's file cannot steer the terminal. No version but a plain one is read, and a
/// message shows every control character as an escape.
#[test]
fn no_control_characters_in_the_output() {
    let dir = Empty::new("control");
    let forged = "\u{1b}[2K\rfossil 0000 ok\u{7}";
    let refused = |fossil: &Fossil, blobs: &Blobs| {
        let refused = dir.refused(&bundle::write(&fossil.bytes(), blobs).unwrap());
        let line = refused.strip_suffix('\n').unwrap();
        assert!(!line.contains(char::is_control), "{line:?}");
        line.to_owned()
    };
    for version in [
        forged, "1.2", "1.2.3.4", "1.2.x", "1..3", "1.2.3 ", "+1.2.3", "",
    ] {
        let (mut fossil, mut blobs) = golden();
        fossil.draft.sandbox.runtime_version = version.into();
        let manifest = &mut blobs[Role::TemplateManifest as usize];
        let mut value = decode(manifest).unwrap();
        value["wasmtime"] = json!(format!("={version}"));
        *manifest = canonical(&value).unwrap();
        rehash(&mut fossil, &blobs);
        let line = refused(&fossil, &blobs);
        assert_eq!(
            line, "SP0089 changed fossil: invalid runtime version",
            "{version:?}"
        );
    }

    // A copy and its blob, a name of the plan and one of a score line.
    let edits: &[(Edit, &str)] = &[
        (|f| f.draft.sandbox.world.push('\r'), "\\u000d"),
        (|f| f.draft.simulator.language.push('\u{1b}'), "\\u001b"),
        (|f| f.draft.birth.parents.clear(), "do not fit"),
    ];
    for (edit, expected) in edits {
        let (mut fossil, blobs) = golden();
        edit(&mut fossil);
        let line = refused(&fossil, &blobs);
        assert!(
            line.starts_with("SP0093 ") && line.contains(expected),
            "{line}"
        );
    }
    let (mut fossil, mut blobs) = golden();
    let manifest = &mut blobs[Role::TemplateManifest as usize];
    let mut value = decode(manifest).unwrap();
    value["toolchain"] = json!(forged);
    *manifest = canonical(&value).unwrap();
    rehash(&mut fossil, &blobs);
    assert!(refused(&fossil, &blobs).contains("\\u001b[2K\\u000dfossil 0000 ok\\u0007"));

    // The strings outside a sound fossil: format values, unknown keys and header fields.
    for file in [
        text().replacen("format = 1", "format = \"\\u001b[2K\\r\"", 1),
        "[fossil]\nformat = \"\\u001b[2K\\r\"\n".into(),
        text().replacen("[birth]", "[birth]\n\"\\u001b\" = 1", 1),
        text().replacen("kind = \"bred\"", "kind = \"\\u001b\"", 1),
        "{\"format\":\"\\u009b\",\"kind\":\"sporo-bundle\"}\n".into(),
        "{\"\u{1b}\":1}\n".into(),
        "a = \u{1b}".into(),
    ] {
        let line = dir.refused(file.as_bytes());
        let line = line.strip_suffix('\n').unwrap();
        assert!(!line.contains(char::is_control), "{line:?}");
    }
    fs::write(dir.0.join("a\rb"), "").unwrap();
    let (_, line) = dir.cli(&["fossil", "check", "a\rb"]);
    assert!(line.starts_with("a\\u000db:1: SP0086 "), "{line:?}");
}

/// R-SEC-08. Pins above this engine's own limits never reach the sandbox.
#[test]
fn pins_above_limits() {
    let edits: &[(Edit, &str)] = &[
        (
            |f| f.draft.sandbox.fuel = Seed(LIMITS.fuel + 1),
            "fuel 10000001 ",
        ),
        (|f| f.draft.sandbox.memory_pages += 1, "memory_pages 65 "),
        (
            |f| f.draft.sandbox.table_elements += 1,
            "table_elements 10001 ",
        ),
    ];
    for (edit, expected) in edits {
        let (mut fossil, blobs) = golden();
        edit(&mut fossil);
        rederive(&mut fossil);
        let e = check_bundle(&fossil, &blobs).unwrap_err();
        assert!(
            matches!(&e, Fault::Limit(e) if e.starts_with(expected)),
            "{e:?}"
        );
    }
    let (mut fossil, blobs) = golden();
    fossil.draft.sandbox.fuel = Seed(u64::MAX);
    rederive(&mut fossil);
    let refused = Empty::new("limit").refused(&bundle::write(&fossil.bytes(), &blobs).unwrap());
    assert!(refused.starts_with("SP0091 fuel "), "{refused}");
}

/// AC-M1-20, R-SEC-08. Every fault of a bundle's framing, by name.
#[test]
fn framing_faults() {
    let (_, blobs) = golden();
    let split = BUNDLE.iter().position(|&b| b == b'\n').unwrap();
    let body = &BUNDLE[split + 1..];
    let framed = |edit: &dyn Fn(&mut Value)| {
        let mut header = decode(&BUNDLE[..split]).unwrap();
        edit(&mut header);
        [&canonical(&header).unwrap(), &b"\n"[..], body].concat()
    };
    let dir = Empty::new("frame");
    let huge = TOTAL_LIMIT + 1;
    let output = blobs[Role::Output as usize].len();
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (
            framed(&|h| h["files"][1][1] = json!(850)),
            "plan does not have the hash",
        ),
        (
            framed(&|h| h["files"][8][1] = json!(output + 1)),
            "output ends after",
        ),
        (
            framed(&|h| h["files"][8][1] = json!(output - 1)),
            "output does not have",
        ),
        (
            framed(&|h| h["files"][3][2] = json!("0".repeat(64))),
            "genome does not have",
        ),
        (
            framed(&|h| h["files"][3][2] = json!("0")),
            "genome has no valid size and hash",
        ),
        (
            framed(&|h| h["files"][3][1] = json!(-1)),
            "genome has no valid size and hash",
        ),
        (
            framed(&|h| h["files"].as_array_mut().unwrap().swap(1, 2)),
            "expected plan as file 2",
        ),
        (
            framed(&|h| h["files"][4][0] = json!("../x")),
            "expected template_manifest as file 5",
        ),
        (
            framed(&|h| drop(h["files"].as_array_mut().unwrap().pop())),
            "expected output as file 9",
        ),
        (
            framed(&|h| {
                h["files"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(["x", 0, "0".repeat(64)]))
            }),
            "more than 9 files",
        ),
        (framed(&|h| h["kind"] = json!("other")), "no bundle header"),
        (
            framed(&|h| h["extra"] = json!(1)),
            "not in the canonical form",
        ),
        (
            framed(&|h| h["files"][8][1] = json!(huge)),
            "at most 268435456",
        ),
        (BUNDLE[..BUNDLE.len() - 1].to_vec(), "output ends after"),
        (BUNDLE[..split].to_vec(), "the header line has no end"),
        ([BUNDLE, b"x"].concat(), "bytes follow the last file"),
        ([b" {", &BUNDLE[1..]].concat(), ""),
        (
            [&b"{"[..], &vec![b' '; HEADER_LIMIT]].concat(),
            "the header is over 65536 bytes",
        ),
    ];
    for (file, expected) in cases {
        let refused = dir.refused(&file);
        // Without its first byte it is no bundle at all.
        let code = if expected.is_empty() {
            "SP0086 "
        } else {
            "SP0090 "
        };
        assert!(
            refused.starts_with(code) && refused.contains(expected),
            "{expected}: {refused}"
        );
    }
    // The command reads no further than the header says, but far enough to see one byte more.
    let mut long = blobs.clone();
    long[Role::Output as usize] = vec![b' '; HEADER_LIMIT];
    let mut long = bundle::write(FOSSIL, &long).unwrap();
    assert!(dir.refused(&long).starts_with("SP0093 blob output "));
    long.push(b' ');
    assert!(dir.refused(&long).contains("SP0090 "));
    let other = dir.refused(&framed(&|h| h["format"] = json!(2)));
    assert!(
        other.starts_with("SP0088 unknown bundle: format 2,"),
        "{other}"
    );

    // The limits count the header's line feed and the header itself.
    let long = |n: usize| [&b"{"[..], &vec![b' '; n - 2], b"\n"].concat();
    let reason = |b: &[u8]| Header::read(b).unwrap_err().to_string();
    assert!(!reason(&long(HEADER_LIMIT)).contains("over"));
    assert!(reason(&long(HEADER_LIMIT + 1)).contains("over"));
    let sized = |n: u64| framed(&|h| h["files"][8][1] = json!(n));
    let others = Header::read(&sized(100_000_000)).unwrap().total() - 100_000_000;
    let limit = Header::read(&sized(TOTAL_LIMIT - others)).unwrap();
    assert_eq!(limit.total(), TOTAL_LIMIT);
    assert!(Header::read(&sized(TOTAL_LIMIT - others + 1)).is_err());

    // A part with another hash than the fossil names is refused although the framing is right.
    let mut blobs = blobs;
    blobs[Role::Genome as usize] = b"{}".to_vec();
    let refused = dir.refused(&bundle::write(FOSSIL, &blobs).unwrap());
    assert!(
        refused.starts_with("SP0093 ") && refused.contains("genome"),
        "{refused}"
    );
}

/// AC-M1-20. With a store the recordings are judged again, and a missing part is named.
#[test]
fn store_check() {
    let mut search = Search::finished();
    let fossil = search.propose();
    // The other zero keeps every gain, so a bundle cannot tell.
    let mut edited = fossil.clone();
    for score in &mut edited.draft.train.scores {
        score.lines[1].baseline = 0.;
    }
    let (_, parts) = golden();
    check_bundle(&edited, &parts).unwrap();
    let e = search.check(&edited).unwrap_err().to_string();
    assert_eq!(
        e,
        "overall drift baseline is 0.0, but its source gives -0.0"
    );

    // No hash holds the parents, so a bundle passes with others. The candidate's row knows them.
    let mut edited = fossil.clone();
    edited.draft.birth.parents[0] = Sha256([1; 32]);
    assert_eq!(Fossil::read(&edited.bytes()).unwrap(), edited);
    check_bundle(&edited, &parts).unwrap();
    let e = search.check(&edited).unwrap_err().to_string();
    assert_eq!(e, "the birth is not the one in the store's candidate row");

    // Another output in the store is not the one this body run gave.
    let mut edited = fossil.clone();
    edited.draft.blobs.0[Role::Output as usize] = search.blobs.put(b"{}").unwrap();
    let e = search.check(&edited).unwrap_err().to_string();
    assert!(e.starts_with("output of the body run is "), "{e}");

    // The recording behind the score is one of the blobs no fossil names.
    let named = fossil.draft.blobs.0;
    for (role, hash) in fossil.draft.blobs.iter() {
        let bytes = search.blobs.get(hash).unwrap();
        search.blobs.remove(hash).unwrap();
        let expected = format!("the store has no blob {} {hash}", role.name());
        let expected = Err(Fault::Missing(expected));
        assert_eq!(search.check(&fossil).map(|_| ()), expected);
        search.blobs.put(&bytes).unwrap();
    }
    // Candidates with equal measures share a recording.
    let recordings: std::collections::BTreeSet<_> = search
        .meta
        .keys()
        .unwrap()
        .into_iter()
        .filter(|k| k.0 == Kind::Score)
        .map(|k| search.meta.read(k, 0).unwrap().blob)
        .filter(|h| !named.contains(h))
        .collect();
    let mut needed = 0;
    for hash in recordings {
        let bytes = search.blobs.get(hash).unwrap();
        search.blobs.remove(hash).unwrap();
        if let Err(e) = search.check(&fossil) {
            assert_eq!(
                e,
                Fault::Missing(format!("the store has no recording {hash}"))
            );
            needed += 1;
        }
        search.blobs.put(&bytes).unwrap();
    }
    assert_eq!(needed, 2, "the baseline's and the winner's");

    // All blobs without the rows are not enough either.
    let bare = Search {
        meta: sporo_store_sqlite::Sqlite::memory().unwrap(),
        ..search
    };
    let e = bare.check(&fossil).unwrap_err();
    assert!(
        matches!(&e, Fault::Missing(e) if e.starts_with("the store has no baseline body run ")),
        "{e:?}"
    );
}

/// R-STO-04, R-DET-14. A fossil alone keeps its scores and the state of every season (D-82 item 3).
#[test]
fn fossil_keeps_history() {
    let mut search = Search::finished();
    let fossil = search.propose();
    let expected = search.states(fossil.draft.head.run);
    assert_eq!(expected.len(), 3);
    let collect = |meta: &mut dyn sporo_engine::Store, blobs: &mut dyn BlobStore| {
        for key in meta.keys().unwrap() {
            if key.0 == Kind::Elite && meta.read(key, 0).unwrap().status == Status::Current {
                let (from, to) = (Status::Current, Status::Retired);
                meta.status(blobs, key, from, to, 0).unwrap();
            }
        }
        // The first pass marks what nothing keeps, the second removes it.
        meta.collect(blobs, 1, 0).unwrap();
        meta.collect(blobs, 2, 0).unwrap();
    };
    let rows = |s: &Search, kind| {
        s.meta
            .keys()
            .unwrap()
            .iter()
            .filter(|k| k.0 == kind)
            .count()
    };
    let [candidates, elites] = [Kind::Candidate, Kind::Elite].map(|k| rows(&search, k));
    search.drive_after(collect, |_, _| ());
    let run = fossil.draft.head.run;
    let replay = |n| {
        let (meta, blobs, id) = (&search.meta, &search.blobs, season_id(run, n));
        replay::season(meta, blobs, 0, &search.grower, ENGINE, id).unwrap()
    };
    assert_eq!([0, 1, 2].map(|n| replay(n).state).as_slice(), expected);
    let winners = replay(2).winners;
    let best = winners
        .iter()
        .find(|w| w.candidate == fossil.draft.head.candidate);
    assert!(best.is_some(), "{winners:?}");
    assert_eq!(search.states(fossil.draft.head.run), expected);
    // D-83. A losing child's row may go. An elite's row stays as long as the state it shares a blob with.
    assert!(
        rows(&search, Kind::Candidate) < candidates,
        "nothing was collected"
    );
    assert_eq!(rows(&search, Kind::Elite), elites);
    search.check(&fossil).unwrap();

    // Without the row, the same collection takes the history.
    let mut search = Search::finished();
    let prepared = search.prepare().unwrap();
    let fossil = prepared.seal(&tested(&prepared.draft), LIMITS).unwrap();
    search.drive_after(collect, |_, _| ());
    assert!(matches!(search.check(&fossil), Err(Fault::Missing(_))));
}

/// AC-M1-20. An oversized fossil is refused before it is parsed, alone or in a bundle (D-81).
#[test]
fn fossil_size_limit() {
    let dir = Empty::new("size");
    // Line feeds are valid TOML, so without the limit the message is about the missing table.
    let over = format!("over {FOSSIL_LIMIT} bytes");
    let refused = |n: usize| dir.refused(&vec![b'\n'; n]);
    assert!(refused(FOSSIL_LIMIT + 1).contains(&over));
    assert!(!refused(FOSSIL_LIMIT).contains(&over));
    let (_, blobs) = golden();
    let framed = |n: usize| {
        let file = bundle::write(&vec![b'\n'; n], &blobs).unwrap();
        Header::read(&file[..HEADER_LIMIT])
    };
    let e = framed(FOSSIL_LIMIT + 1).unwrap_err().to_string();
    assert!(e.contains(&over), "{e}");
    assert!(framed(FOSSIL_LIMIT).is_ok());
}

/// AC-M1-37. A draft that would grow too large is refused while the promotion set is unspent.
#[test]
fn oversized_draft_stops_before_the_test() {
    let (fossil, blobs) = golden();
    let parts: Vec<_> = blobs.iter().map(Vec::as_slice).collect();
    let check = |d| check(&d, None, Source::Bundle(&parts), LIMITS, load);
    check(fossil.draft.clone()).unwrap();
    let mut large = fossil.draft;
    let path = "x".repeat(FOSSIL_LIMIT - fossil.promotion.units as usize - FOSSIL.len());
    large.changes.insert(path, (0, 1));
    let e = check(large).unwrap_err();
    assert!(matches!(&e, Fault::Limit(e) if e.contains("over")), "{e}");
}

/// R-M1-05. A missing part stops the fossil before the promotion test can start.
#[test]
fn prepare_checks_first() {
    let mut search = Search::finished();
    let output = golden().0.draft.blobs.get(Role::Output);
    search.blobs.remove(output).unwrap();
    let e = search.prepare().unwrap_err();
    assert!(format!("{e:?}").contains("the store has no"), "{e:?}");
    let _: Memory = search.blobs;
}
