use sporo_core::{
    genome::{GeneValue, Genome},
    hash::rule_id,
};
use sporo_grow::Grow;
use sporo_habitat::{Case, Habitat, ProcessSimulator, canonical, decode};
use sporo_sandbox::{Sandbox, SandboxSettings};
use std::path::Path;

#[test]
fn baseline_and_child_share_component_and_simulator() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();
    let dir = root.join("templates/number-tuning");
    let mut sandbox = Sandbox::new(SandboxSettings::new(10_000_000, 64)).unwrap();
    let grow = Grow::load(&dir, &mut sandbox).unwrap();
    let setup = sporo_plan::setup(include_bytes!("../../../../examples/cardgame.toml")).unwrap();
    let manifest = sporo_plan::manifest(
        include_bytes!("../../../../habitats/bot_matches.sim.toml"),
        "bot_matches",
    )
    .unwrap();
    let text = include_str!("../../../../examples/baseline_cards.toml");
    let plan = setup
        .compile(NUMBER_TUNING, &manifest, text.as_bytes())
        .unwrap();
    let baseline = toml::from_str(text).unwrap();
    let parent = grow.manifest().baseline_genome(&plan, &baseline).unwrap();
    // AC-M1-16. The same manifest walk supplies the breeder's path limits.
    let bounds = grow.manifest().gene_bounds(&plan, &baseline).unwrap();
    assert!(bounds.keys().eq(parent.genes().keys()));
    assert_eq!(bounds["creatures.9.attack"], 0..=12);
    assert_eq!(bounds["creatures.9.defense"], 1..=12);

    assert!(
        grow.manifest()
            .baseline_genome(&plan, &serde_json::json!({}))
            .is_err()
    );
    let mut genes = parent.genes().clone();
    genes.insert("creatures.9.attack".into(), GeneValue::Int(12));
    let child = Genome::new(genes).unwrap();
    let setup_text = include_str!("../../../../examples/cardgame.toml");
    let compile = |s: &str| {
        sporo_plan::setup(s.as_bytes())
            .unwrap()
            .compile(NUMBER_TUNING, &manifest, text.as_bytes())
            .unwrap()
    };
    let narrow = compile(&setup_text.replace(
        r#"name = "attack",  each = "creature", min = 0, max = 12"#,
        r#"name = "attack",  each = "creature", min = 0, max = 2"#,
    ));
    let one = serde_json::json!({"creatures":{"1":{"attack":1,"cost":1,"defense":1}}});
    let mut restricted = grow
        .manifest()
        .baseline_genome(&narrow, &one)
        .unwrap()
        .genes()
        .clone();
    restricted.insert("creatures.1.attack".into(), GeneValue::Int(3));
    assert!(
        grow.grow(&narrow, &one, &Genome::new(restricted).unwrap())
            .unwrap_err()
            .to_string()
            .contains("outside plan bounds")
    );
    let weighted = compile(&setup_text.replace("weight = 10", "weight = 11"));
    assert_ne!(plan, weighted);
    assert_eq!(
        grow.grow(&weighted, &baseline, &parent),
        grow.grow(&plan, &baseline, &parent)
    );
    let habitat = Habitat::read(&root.join("habitats"), manifest.data()).unwrap();
    let cases: Vec<_> = include_str!("train.jsonl")
        .lines()
        .map(|line| {
            let mut row = decode(line.as_bytes()).unwrap();
            assert_eq!(row["split"], "train");
            Case::parse_row(&mut row).unwrap().0
        })
        .collect();
    assert_eq!(cases.len(), 3);
    let run = |genome: &Genome| {
        let body = grow.grow(&plan, &baseline, genome).unwrap();
        assert_eq!(
            body.trace,
            genome
                .genes()
                .keys()
                .map(|p| rule_id(p).unwrap())
                .collect::<Vec<_>>()
        );
        let tuned = decode(&body.tuned).unwrap();
        let mut sim = ProcessSimulator::start(&habitat, &tuned, &cases[0].case).unwrap();
        let results = sim.simulate(&cases).unwrap();
        sim.finish().unwrap();
        assert_eq!(results.len(), cases.len());
        (body, results)
    };
    let first = run(&parent);
    assert_eq!(first.0.tuned, canonical(&baseline).unwrap());
    assert_eq!(first, run(&parent));
    let second = run(&child);
    let mut expected = baseline.clone();
    expected["creatures"]["9"]["attack"] = 12.into();
    assert_eq!(second.0.tuned, canonical(&expected).unwrap());
    assert_eq!(second, run(&child));
    assert_eq!(first.1[1]["turns"], 8);
    assert_eq!(second.1[1]["turns"], 6);
    assert_ne!(first.0.hash, second.0.hash);
    assert_eq!(first.0.trace, second.0.trace);
    Grow::load(&dir, &mut sandbox).unwrap();
    assert_eq!(sandbox.component_compiles(), 1);
}

const NUMBER_TUNING: &str = include_str!("../../../../templates/number-tuning/template.toml");
