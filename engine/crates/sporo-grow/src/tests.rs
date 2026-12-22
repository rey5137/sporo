use super::*;

const TEXT: &str = include_str!("../tests/manifest.toml");

#[test]
fn manifest_round_trip() {
    let m = Manifest::read(TEXT, SandboxSettings::VERSION).unwrap();
    assert_eq!(
        m,
        Manifest::read(&toml::to_string(&m).unwrap(), SandboxSettings::VERSION).unwrap()
    );
    assert_eq!(
        Manifest::read("format=9", SandboxSettings::VERSION).unwrap_err(),
        "unknown template format 9"
    );
    for bad in ["=52.0.0", "1.100.1", "sporo:body", "creatures"] {
        assert!(Manifest::read(&TEXT.replace(bad, "BAD!"), SandboxSettings::VERSION).is_err());
    }
    assert!(Manifest::read(&TEXT.replace("blue", "red"), SandboxSettings::VERSION).is_err());
}

#[test]
fn source_limit() {
    assert_eq!(
        code_lines(&" // comment\n\nrule();\n".repeat(49)).unwrap(),
        49
    );
    assert!(code_lines(&"rule();\n".repeat(50)).is_err());
    assert!(code_lines("// empty").is_err());
}

#[test]
fn typed_genes_before_instantiation() {
    let m = Manifest::read(TEXT, SandboxSettings::VERSION).unwrap();
    let baseline = serde_json::json!({"creatures":{"10":{"attack":1},"1":{"attack":2,"color":"red","other":0}}});
    let items = m.items(&baseline).unwrap();
    assert_eq!((&items[0].id[..], &items[1].id[..]), ("1", "10"));
    for (key, v) in [
        ("attack", GeneValue::Int(13)),
        ("other", GeneValue::Int(0)),
        ("color", GeneValue::Choice(2)),
        ("color", GeneValue::Int(1)),
    ] {
        let g = Genome::new([(format!("creatures.1.{key}"), v)]).unwrap();
        assert!(m.genes(&baseline, &g).is_err());
    }
    let g = Genome::new([("creatures.1.color", GeneValue::Choice(1))]).unwrap();
    assert!(matches!(
        m.genes(&baseline, &g).unwrap()[0].setting,
        Value::Choice(1)
    ));
}

#[test]
fn locm_baseline() {
    let m = Manifest::read(TEXT, SandboxSettings::VERSION).unwrap();
    let setup = sporo_plan::setup(include_bytes!("../../../../examples/cardgame.toml")).unwrap();
    let sim = sporo_plan::manifest(
        include_bytes!("../../../../habitats/bot_matches.sim.toml"),
        "bot_matches",
    )
    .unwrap();
    let text = include_str!("../../../../examples/baseline_cards.toml");
    let baseline: Json = toml::from_str(text).unwrap();
    let plan = setup.compile(NUMBER_TUNING, &sim, text.as_bytes()).unwrap();
    let g = m.baseline_genome(&plan, &baseline).unwrap();
    assert_eq!(g, m.baseline_genome(&plan, &baseline).unwrap());
    assert_eq!(
        g.genes().len(),
        3 * baseline["creatures"].as_object().unwrap().len()
    );
    assert_eq!(g.genes()["creatures.1.attack"], GeneValue::Int(2));
}

const NUMBER_TUNING: &str = include_str!("../../../../templates/number-tuning/template.toml");

mod regression {
    use super::*;
    use serde_json::json;
    #[test]
    fn source_tokens() {
        assert!(code_lines("/* only */").is_err());
        assert_eq!(
            code_lines(&format!(
                "/*\n{}*/ fn f() {{ let _ = \"/*\"; }}",
                "text\n".repeat(50)
            )),
            Ok(1)
        );
    }
    #[test]
    fn identities() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../templates/number-tuning");
        let mut sandbox = Sandbox::new(SandboxSettings::new(10_000_000, 64)).unwrap();
        let a = Grow::load(&dir, &mut sandbox).unwrap();
        let base = json!({"creatures":{"1":{"attack":1,"cost":2,"color":"red"}}});
        let genome = Genome::new([("creatures.1.attack", GeneValue::Int(2))]).unwrap();
        let run = |b| {
            let v = a.execute(b, &genome).unwrap();
            assert_eq!(v, a.execute(b, &genome).unwrap());
            v
        };
        let first = run(&base);
        let formatted =
            toml::from_str("# test\r\n[creatures.1]\r\ncost=2\r\ncolor='red'\r\nattack=1").unwrap();
        assert_eq!(first, run(&formatted));
        let mut changed = base.clone();
        changed["creatures"]["1"]["cost"] = 3.into();
        assert_ne!(first.hash, run(&changed).hash);
    }
}
mod variants {
    use super::*;
    use serde_json::json;
    #[test]
    fn manifest_identity() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../templates/number-tuning");
        let mut sandbox = Sandbox::new(SandboxSettings::new(10_000_000, 64)).unwrap();
        let a = Grow::load(&dir, &mut sandbox).unwrap();
        let tmp = std::env::temp_dir().join(format!("manifest-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        fs::copy(
            dir.join("number-tuning.wasm"),
            tmp.join("number-tuning.wasm"),
        )
        .unwrap();
        let text = fs::read_to_string(dir.join("template.toml")).unwrap();
        fs::write(
            tmp.join("template.toml"),
            text.replace("\"red\",\"blue\"", "\"blue\",\"red\""),
        )
        .unwrap();
        let b = Grow::load(&tmp, &mut sandbox).unwrap();
        fs::remove_dir_all(tmp).unwrap();
        let genome = Genome::new([("creatures.1.color", GeneValue::Choice(1))]).unwrap();
        let base = json!({"creatures":{"1":{"color":"red"}}});
        let run = |g: &Grow| {
            let body = g.execute(&base, &genome).unwrap();
            assert_eq!(body, g.execute(&base, &genome).unwrap());
            body
        };
        let (x, y) = (run(&a), run(&b));
        assert_ne!(x.tuned, y.tuned);
        assert_ne!(x.hash, y.hash);
        assert_ne!(a.hash, b.hash);
        assert_eq!(sandbox.component_compiles(), 1);
    }
    #[test]
    fn large_integer() {
        let mut sandbox = Sandbox::new(SandboxSettings::new(10_000_000, 64)).unwrap();
        let mut g = Grow::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../templates/number-tuning"),
            &mut sandbox,
        )
        .unwrap();
        g.manifest.rules.insert(
            "attack".into(),
            Rule::Integer {
                min: i64::MIN,
                max: i64::MAX,
            },
        );
        for n in [9007199254740993, -9007199254740993] {
            let genome = Genome::new([("creatures.1.attack", GeneValue::Int(n))]).unwrap();
            let run = || {
                g.execute(&json!({"creatures":{"1":{"attack":1}}}), &genome)
                    .unwrap()
            };
            let body = run();
            assert_eq!(body, run());
            assert_eq!(
                sporo_core::wire::decode(&body.tuned).unwrap()["creatures"]["1"]["attack"],
                n.to_string()
            );
        }
    }
}

#[test]
fn guest_output_contract() {
    let m = Manifest::read(TEXT, SandboxSettings::VERSION).unwrap();
    let baseline = serde_json::json!({"creatures":{"1":{"attack":1,"color":"red","cost":2}}});
    let genome = Genome::new([
        ("creatures.1.attack", GeneValue::Int(3)),
        ("creatures.1.color", GeneValue::Choice(1)),
    ])
    .unwrap();
    let items = m.items(&baseline).unwrap();
    let genes = m.genes(&baseline, &genome).unwrap();
    let expected = serde_json::json!({"creatures":{"1":{"attack":3,"color":"blue","cost":2}}});
    for change in 0..5 {
        let mut output = m.items(&expected).unwrap();
        let fields = &mut output[0].fields;
        match change {
            0 => fields[2].setting = Value::Int(4),
            1 => fields[0].setting = Value::Int(1),
            2 => fields[1].setting = Value::Choice(0),
            3 => {
                fields.pop();
            }
            _ => fields.push(Field {
                name: "extra".into(),
                setting: Value::Int(0),
            }),
        }
        assert!(
            matches!(
                m.apply(&baseline, &items, &genes, output),
                Err(GrowError::FailedGate(_))
            ),
            "change {change}"
        );
    }
}

/// AC-M1-20. The stored manifest and baseline give back exact large integers and nothing else.
#[test]
fn stored_documents_read_back() {
    let version = SandboxSettings::VERSION;
    let text =
        format!("{TEXT}\nhuge={{kind=\"integer\",min=-9007199254740993,max=9223372036854775807}}");
    let m = Manifest::read(&text, version).unwrap();
    let bytes = m.document().unwrap();
    let json = String::from_utf8(bytes.clone()).unwrap();
    assert!(json.contains(r#""max":"9223372036854775807","min":"-9007199254740993""#));
    assert_eq!(Manifest::stored(&bytes, version), Ok(m));
    // The pin is the caller's, in both readers.
    assert!(Manifest::stored(&bytes, "51.0.0").is_err());
    let older = text.replace(&format!("={version}"), "=51.0.0");
    let older = Manifest::read(&older, "51.0.0").unwrap();
    assert_eq!(
        Manifest::stored(&older.document().unwrap(), "51.0.0"),
        Ok(older)
    );
    for (from, to) in [
        // A small or oddly spelled integer, a string elsewhere, another spelling of the document.
        (r#""-9007199254740993""#, r#""-9007199254740991""#),
        (r#""-9007199254740993""#, r#""-09007199254740993""#),
        (r#""9223372036854775807""#, r#""9223372036854775808""#),
        (r#""min":0"#, r#""min":"0""#),
        (r#""format":1"#, r#""format": 1"#),
        (r#""format":1"#, r#""format":2"#),
    ] {
        assert!(json.contains(from), "{from}");
        let bad = json.replacen(from, to, 1);
        assert!(Manifest::stored(bad.as_bytes(), version).is_err(), "{to}");
    }

    let m = Manifest::read(TEXT, version).unwrap();
    let stored = |attack: &str| serde_json::json!({"creatures":{"1":{"attack":attack,"color":"red","cost":1}}});
    for n in [9007199254740992_i64, -9007199254740993, i64::MAX, i64::MIN] {
        let raw = m.restore(&stored(&n.to_string())).unwrap();
        assert_eq!(raw["creatures"]["1"]["attack"].as_i64(), Some(n));
        let mut again = raw;
        encode_large_integers(&mut again);
        assert_eq!(again, stored(&n.to_string()));
    }
    for bad in [
        "9007199254740991",
        "+9007199254740993",
        "9223372036854775808",
        "red",
        "",
    ] {
        assert!(m.restore(&stored(bad)).is_err(), "{bad}");
    }
}
