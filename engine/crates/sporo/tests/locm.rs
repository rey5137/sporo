//! AC-M1-34. The CLI composes the template, simulator and judge.
use sporo_core::genome::{GeneValue, Genome};
use sporo_grow::Grow;
use sporo_habitat::{Case, Habitat, ProcessSimulator, decode};
use sporo_judge::Baseline;
use sporo_sandbox::{Sandbox, SandboxSettings};
use std::path::Path;

#[test]
fn ac_m1_34_locm_baseline_and_child() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();
    let mut sandbox = Sandbox::new(SandboxSettings::new(10_000_000, 64)).unwrap();
    let grow = Grow::load(&root.join("templates/number-tuning"), &mut sandbox).unwrap();
    let text = include_str!("../../../../examples/baseline_cards.toml");
    let baseline = toml::from_str(text).unwrap();
    let manifest = sporo_plan::manifest(
        include_bytes!("../../../../habitats/bot_matches.sim.toml"),
        "bot_matches",
    )
    .unwrap();
    let plan = sporo_plan::setup(include_bytes!("../../../../examples/cardgame.toml"))
        .unwrap()
        .compile(
            include_str!("../../../../templates/number-tuning/template.toml"),
            &manifest,
            text.as_bytes(),
        )
        .unwrap();
    let parent = grow.manifest().baseline_genome(&plan, &baseline).unwrap();
    let mut genes = parent.genes().clone();
    genes.insert("creatures.9.attack".into(), GeneValue::Int(12));
    let child = Genome::new(genes).unwrap();
    let habitat = Habitat::read(&root.join("habitats"), manifest.data()).unwrap();
    // Give each fixture match its own two units, one match for every declared niche.
    let cases: Vec<_> = include_str!("../../sporo-grow/tests/train.jsonl")
        .lines()
        .zip(plan.niches().1)
        .map(|(line, style)| {
            let mut row = decode(line.as_bytes()).unwrap();
            let mut c = Case::parse_row(&mut row).unwrap().0;
            for (i, u) in c.units.iter_mut().enumerate() {
                u.id = format!("{style}-{i}");
                u.tags.insert("play_style".into(), style.clone());
                c.input["ids"][i] = u.id.clone().into();
            }
            c
        })
        .collect();
    assert_eq!(cases.len(), 3);
    let start = |genome: &Genome| {
        let body = grow.grow(&plan, &baseline, genome).unwrap();
        let tuned = decode(&body.tuned).unwrap();
        ProcessSimulator::start(&habitat, &tuned, &cases[0].case).unwrap()
    };
    let simulate = |sim: &mut ProcessSimulator<'_>| {
        let games = sim.simulate(&cases)?;
        let table = sim.summarize(&cases, &games)?;
        let units = table.units();
        sim.table(table)?;
        Ok(units)
    };
    let mut sim = start(&parent);
    let b = Baseline::new(&plan, &baseline, &parent, &mut sim, simulate).unwrap();
    sim.finish().unwrap();
    let run = |g: &Genome| {
        let mut sim = start(g);
        let card = b.judge(g, &mut sim, simulate).unwrap();
        sim.finish().unwrap();
        card
    };
    for score in std::iter::once(b.survivor().overall()).chain(b.survivor().niches().values()) {
        assert_eq!(score.normalized, [1.; 3]);
        assert_eq!(score.value, 0.);
    }
    let first = run(&child);
    assert_eq!(first.changed(), 1);
    assert_ne!(first.overall(), b.survivor().overall());
    for _ in 0..2 {
        assert_eq!(&run(&parent), b.survivor());
        assert_eq!(run(&child), first);
    }
    assert_eq!(sandbox.component_compiles(), 1);
}
