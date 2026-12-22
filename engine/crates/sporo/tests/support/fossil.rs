//! A search in this process that ends in a fossil with awkward names and numbers (RFC 0003 §2).
#![allow(dead_code, reason = "each test file uses its own part")]
use sporo_conformance::Memory;
use sporo_core::{
    bundle::Header,
    fossil::{Draft, Fossil, Role},
    hash::{Field::*, *},
    input::{Case, Unit},
    measure::{MeasureSet, Value},
    plan::Plan,
    promotion::{Tested, Verdict},
    season::*,
    store::{BlobStore, Fact, Key, Kind, MetaStore, Split},
    streams,
    wire::{canonical, json},
};
use sporo_engine::{
    Engine, Run,
    fossil::{Blobs, Prepared, Source, check},
};
use sporo_grow::Grow;
use sporo_queue_mem::Queue;
use sporo_sandbox::Sandbox;
use sporo_store_sqlite::{
    Sqlite,
    inputs::{InputBatch, InputRow},
};

pub const LIMITS: SandboxSettings = SandboxSettings::new(10_000_000, 64);
pub const ENGINE: &str = "0.1.0";
/// Every escape of the format: a quote, a backslash and a control character.
pub const NICHE: &str = "a \"fast\" \\ deck\u{1}";
pub const FOSSIL: &[u8] = include_bytes!("../golden/fossil.toml");
pub const BUNDLE: &[u8] = include_bytes!("../golden/fossil.sporo-bundle");
/// The last field has no rule and needs more than a binary64 integer.
const BASELINE: &str = "[creatures.1]\nattack=2\ncolor=\"red\"\npower=9007199254740993\n[creatures.2]\nattack=3\ncolor=\"blue\"\npower=1\n";

pub fn plan() -> Plan {
    let records =
        |measure: &str| json!({"measure":measure,"kind":"records","scope":"all","weight":1});
    let mut wide = records("wide");
    wide["scope"] = json!("niche");
    wide["tag"] = json!("style");
    let data = json!({
        "format":1,"manifest_hash":"0".repeat(64),
        "baseline_hash":Sha256::digest(BASELINE.as_bytes()).to_string(),
        "habitat":{"name":"golden","input":"units","simulate":"golden_sim","cases_per_season":6},
        "seed":{"name":"golden","genes":[{"name":"attack","each":"creature","min":0,"max":12}]},
        "thrive":{"must":[],"less":[records("tiny"),
            {"measure":"drift","kind":"output","scope":null,"weight":1,"scale":40}],
            "more":[wide],"population":4},
        "breed":{"parents_top_pct":50,"mutate_pct":60,"mix_from_parents":2},
        "niches":{"by":"style","values":[NICHE,"b"]},
        "run":{"project_seed":"18446744073709551615","seasons":3,"mode":"fast"},
        "fossil":{"every":"patch"}
    });
    Plan::read(&canonical(&data).unwrap()).unwrap()
}

/// The measures come from the tuned numbers alone: a negative zero, the smallest and huge values.
pub struct Fake;
pub struct Play {
    attack: f64,
    units: usize,
}
impl Simulator for Fake {
    type Error = String;
    type Session<'a> = Play;
    fn identity(&self, _: &Value, _: &str) -> Result<Identity, String> {
        let settings = canonical(&json!({"command":["./sim"],"language":"python",
            "language_version":"3.13.1","sdk":"sporo-sim","sdk_version":"0.1.0","protocol":1}))?;
        let hash = |s: &str| Hash(Sha256::digest(s.as_bytes()));
        let fields = [
            Name("golden_sim"),
            Name("1"),
            hash("files"),
            Hash(Sha256::digest(&settings)),
        ];
        Ok(Identity {
            simulator: tuple_bytes("sporo/simid/v1", &fields).unwrap(),
            settings,
            measures: MeasureId(Sha256::digest(b"measures")),
        })
    }
    fn start(&self, tuned: &Value, _: &str, _: &Identity) -> Result<Play, String> {
        assert_eq!(tuned["creatures"]["1"]["power"], "9007199254740993");
        let attack = |id: &str| tuned["creatures"][id]["attack"].as_f64().unwrap();
        Ok(Play {
            attack: attack("1") + attack("2"),
            units: 0,
        })
    }
}
impl MeasureSet for Play {
    type Error = String;
    fn check(&mut self, _: &str, _: &Value, _: &Value) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn measure(&mut self, name: &str, rows: &[Vec<usize>]) -> Result<Vec<f64>, String> {
        assert!(self.units > 0);
        let value = match name {
            "tiny" if self.attack == 5. => 1e-300,
            "tiny" => f64::from_bits(1),
            _ => self.attack * 1e300,
        };
        Ok(vec![value; rows.len()])
    }
    fn measure_output(&mut self, _: &str, _: &Value) -> Result<f64, String> {
        Ok(-0.)
    }
}
impl Session for Play {
    fn simulate(&mut self, cases: &[Case]) -> Result<Vec<Value>, String> {
        Ok(cases.iter().map(|c| c.input.clone()).collect())
    }
    fn summarize(&mut self, cases: &[Case], _: &[Value]) -> Result<Vec<Unit>, String> {
        let units: Vec<_> = cases.iter().flat_map(|c| c.units.clone()).collect();
        self.units = units.len();
        Ok(units)
    }
    fn finish(self) -> Result<(), String> {
        Ok(())
    }
}

pub fn load(d: &Draft, blobs: &Blobs) -> Result<Grow, String> {
    let mut sandbox = Sandbox::new(d.sandbox.pins()).unwrap();
    let part = |role| &blobs[role as usize];
    let (manifest, component) = (part(Role::TemplateManifest), part(Role::TemplateComponent));
    Grow::from_stored(
        manifest,
        component,
        &d.sandbox.runtime_version,
        &mut sandbox,
    )
}

pub struct Search {
    pub meta: Sqlite,
    pub blobs: Memory,
    pub grower: Grow,
    pub plan: Plan,
    pub template: Vec<Vec<u8>>,
}
impl Search {
    pub fn new() -> Self {
        let (mut meta, mut blobs) = (Sqlite::memory().unwrap(), Memory::default());
        let mut batch = InputBatch::new(Split::Train);
        for i in 0..6 {
            let row = json!({"case":format!("{i:064x}"),"seed":"7","input":i,"units":[
                {"id":format!("u{i}"),"tags":{"style":NICHE}},
                {"id":format!("v{i}"),"tags":{"style":"b"}}]});
            let bytes = canonical(&row).unwrap();
            batch.add(InputRow::new(i + 1, &bytes).unwrap()).unwrap();
        }
        meta.import_inputs(&mut blobs, &batch).unwrap();
        // A later template of this repository must not change the golden bytes.
        let (fossil, parts) = golden();
        Self {
            meta,
            blobs,
            grower: load(&fossil.draft, &parts).unwrap(),
            plan: plan(),
            template: parts[Role::TemplateManifest as usize..][..2].to_vec(),
        }
    }
    /// Prepare the run, let `between` change the store, then go on with the same run.
    pub fn drive_after<T>(
        &mut self,
        between: impl FnOnce(&mut dyn sporo_engine::Store, &mut dyn BlobStore),
        op: impl FnOnce(&mut Engine<Grow, Fake>, &Run) -> T,
    ) -> T {
        let mut engine = Engine {
            meta: &mut self.meta,
            blobs: &mut self.blobs,
            queue: &mut Queue::default(),
            grower: &self.grower,
            simulator: &Fake,
            now: 0,
        };
        let run = engine
            .prepare(&self.plan, BASELINE.as_bytes(), ENGINE)
            .unwrap();
        between(engine.meta, engine.blobs);
        op(&mut engine, &run)
    }
    pub fn drive<T>(&mut self, op: impl FnOnce(&mut Engine<Grow, Fake>, &Run) -> T) -> T {
        self.drive_after(|_, _| (), op)
    }
    pub fn finished() -> Self {
        let mut search = Self::new();
        search.drive(|engine, run| engine.run(run)).unwrap();
        search
    }
    /// The saved state after each season.
    pub fn states(&self, run: Sha256) -> Vec<StateHash> {
        let row = |n| self.meta.read(Key(Kind::After, season_id(run, n)), 0);
        let state = |n| match row(n).unwrap().fact {
            Fact::After { state, .. } => state,
            other => unreachable!("{other:?}"),
        };
        (0..self.plan.seasons() as u32).map(state).collect()
    }
    pub fn prepare(&mut self) -> sporo_engine::Result<Prepared> {
        let template = self.template.clone();
        self.drive(|engine, run| {
            engine.prepare_fossil(run, [&template[0], &template[1]], LIMITS, load)
        })
    }
    /// Save and propose the fossil of a passed test.
    pub fn propose(&mut self) -> Fossil {
        let prepared = self.prepare().unwrap();
        let fossil = prepared.seal(&tested(&prepared.draft), LIMITS).unwrap();
        let file = self.blobs.put(&fossil.bytes()).unwrap();
        self.drive(|engine, _| engine.propose(&prepared, &fossil, file))
            .unwrap();
        fossil
    }
    pub fn check(&self, fossil: &Fossil) -> Result<Blobs, sporo_engine::fossil::Fault> {
        let source = Source::Store {
            meta: &self.meta,
            blobs: &self.blobs,
            now: 0,
        };
        check(&fossil.draft, Some(&fossil.promotion), source, LIMITS, load)
    }
}

/// The committed fossil and its parts.
pub fn golden() -> (Fossil, Blobs) {
    let parts = Header::read(BUNDLE).unwrap().split(BUNDLE).unwrap();
    let blobs: Vec<_> = parts[1..].iter().map(|b| b.to_vec()).collect();
    (Fossil::read(FOSSIL).unwrap(), blobs.try_into().unwrap())
}

/// The closed reply of a test that passed.
pub fn tested(d: &Draft) -> Tested {
    let set = InputSetHash(Sha256::digest(b"promotion set"));
    let settings = sporo_judge::settings_hash();
    Tested {
        verdict: Verdict::Pass,
        lower: 0.7000000000000001,
        whole: 1e21,
        units: 72,
        set,
        key: TestKey::derive(d.head.run, d.head.candidate, set, settings),
    }
}

/// Derive the run, candidate and test ids again after an edit of the fields they come from.
pub fn rederive(f: &mut Fossil) {
    let d = &mut f.draft;
    d.birth.season_seed = streams::season_seed(d.birth.project_seed.0, d.birth.season).0;
    let pins = d.sandbox.pins().hash_on(&d.sandbox.runtime_version);
    d.sandbox.settings = pins.unwrap();
    let search = sporo_core::season::Search {
        plan: d.head.plan,
        template: d.head.template,
        sim: d.simulator.sim_id,
        measures: d.judge.measure_id,
        settings: d.simulator.settings,
        sandbox: d.sandbox.settings,
        inputs: d.train.inputs,
        version: &d.head.engine,
    };
    d.head.run = search.id().unwrap();
    let candidate = |season, child| cand_id(season_id(d.head.run, season), &d.birth.niche, child);
    d.head.candidate = candidate(d.birth.season, d.birth.child).unwrap();
    let p = &mut f.promotion;
    p.settings = p.rule.hash(d.judge.version);
    p.test = TestKey::derive(d.head.run, d.head.candidate, p.inputs, p.settings);
}

/// Hash edited blobs again too, so that only what the edit means can be refused.
pub fn rehash(f: &mut Fossil, blobs: &Blobs) {
    let d = &mut f.draft;
    let blob = |role| Sha256::digest(&blobs[role as usize]);
    d.blobs.0 = std::array::from_fn(|i| Sha256::digest(&blobs[i]));
    d.head.template =
        TemplateHash::derive(blob(Role::TemplateManifest), blob(Role::TemplateComponent));
    d.head.body = BodyHash::derive(d.head.template, blob(Role::Baseline), d.head.genome);
    d.simulator.sim_id = SimId(blob(Role::Simulator));
    rederive(f);
}
