//! Engine fossil format 1: its typed fields, the one spelling of its bytes and its id (R-IFC-07, D-80).
//!
//! The writer below is part of the format. The TOML library only parses, and the reader accepts
//! nothing but the writer's own bytes.
use crate::{
    decimal::Seed,
    hash::*,
    json::{Json, canonical_json},
    plan::valid_name,
    promotion::{TestRule, Tested, Verdict},
    store::reference,
    wire::{decode_f64, encode_f64, json},
};
use serde::{Deserialize, Deserializer, de};
use std::{collections::BTreeMap, fmt};

pub const FORMAT: i64 = 1;
/// The most bytes of a fossil file, checked before it is parsed (D-81).
pub const FOSSIL_LIMIT: usize = 4 * 1024 * 1024;
/// More than the id line and `[promotion]` can take.
const SEAL_ROOM: usize = 2048;

/// Why the bytes are no fossil or bundle this version reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Neither table, both tables or no TOML at all.
    Unknown(String),
    /// The `[fossil]` table of MVP 0, with its format value.
    Mvp0(String),
    Format(String),
    /// Another spelling, a value outside the format or a wrong id.
    Changed(String),
    /// A fault in a bundle's framing.
    Frame(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&printable(&match self {
            Self::Unknown(e) => format!("not an engine fossil: {e}"),
            Self::Mvp0(format) => {
                format!("an MVP 0 fossil ([fossil] with {format}). The MVP 0 tool reads it")
            }
            Self::Format(e) => format!("unknown {e}, expected format 1"),
            Self::Changed(e) => format!("changed fossil: {e}"),
            Self::Frame(e) => format!("damaged bundle: {e}"),
        }))
    }
}

/// A message can quote a stranger's file. Its control characters must not reach a terminal (R-SEC-08).
pub fn printable(message: &str) -> String {
    let mut out = String::new();
    for c in message.chars() {
        if c.is_control() {
            out.push_str(&escaped(c));
        } else {
            out.push(c);
        }
    }
    out
}
fn escaped(c: char) -> String {
    format!("\\u{:04x}", u32::from(c))
}

/// Only plain numbers, because the result line shows the version.
fn valid_version(s: &str) -> bool {
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    s.split('.').count() == 3 && s.split('.').all(number)
}

macro_rules! words {
    ($(#[$doc:meta])* $id:ident { $($variant:ident = $name:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
        pub enum $id { $(#[serde(rename = $name)] $variant),+ }
        impl $id {
            pub const ALL: &[Self] = &[$(Self::$variant),+];
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $name),+ }
            }
        }
    };
}
words!(Kind {
    Baseline = "baseline",
    Fresh = "fresh",
    Bred = "bred",
});
words!(
    /// `enforced` would need a sandboxed simulator and a new format (P-4).
    Guarantee {
        Checked = "checked",
    }
);
words!(SensesMode { Frozen = "frozen" });
words!(Runtime {
    Wasmtime = "wasmtime",
});
words!(Passed { Pass = "pass" });
words!(Scope {
    All = "all",
    Niche = "niche",
});
words!(Direction {
    Less = "less",
    More = "more",
});
words!(
    /// The parts of a bundle after the fossil, in the order of `[blobs]` (D-81).
    Role {
        Plan = "plan",
        Baseline = "baseline",
        Genome = "genome",
        TemplateManifest = "template_manifest",
        TemplateComponent = "template_component",
        Simulator = "simulator",
        SimulatorSettings = "simulator_settings",
        Output = "output",
    }
);

/// `[engine_fossil]` without the format, the id and the fixed keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub engine: String,
    pub run: Sha256,
    pub candidate: Sha256,
    pub plan: PlanHash,
    pub template: TemplateHash,
    pub genome: GenomeHash,
    pub body: BodyHash,
    pub senses: SensesHash,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileHead {
    #[serde(rename = "format")]
    _format: i64,
    id: String,
    engine: String,
    #[serde(rename = "derivation")]
    _derivation: u32,
    #[serde(deserialize_with = "hash")]
    run: Sha256,
    #[serde(deserialize_with = "hash")]
    candidate: Sha256,
    #[serde(deserialize_with = "hash")]
    plan: PlanHash,
    #[serde(deserialize_with = "hash")]
    template: TemplateHash,
    #[serde(deserialize_with = "hash")]
    genome: GenomeHash,
    #[serde(deserialize_with = "hash")]
    body: BodyHash,
    #[serde(deserialize_with = "hash")]
    senses: SensesHash,
    #[serde(rename = "senses_mode")]
    _mode: SensesMode,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Birth {
    pub project_seed: Seed,
    pub season: u32,
    #[serde(deserialize_with = "hash")]
    pub season_seed: Sha256,
    /// Empty without declared niches.
    pub niche: String,
    pub child: u32,
    pub kind: Kind,
    /// Candidate ids in draw order, repeats kept.
    #[serde(deserialize_with = "hashes")]
    pub parents: Vec<Sha256>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Simulator {
    pub name: String,
    #[serde(deserialize_with = "hash")]
    pub sim_id: SimId,
    #[serde(deserialize_with = "hash")]
    pub settings: SettingsHash,
    pub language: String,
    pub language_version: String,
    pub sdk_version: String,
    pub guarantee: Guarantee,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sandbox {
    #[serde(deserialize_with = "hash")]
    pub settings: SettingsHash,
    pub runtime: Runtime,
    pub runtime_version: String,
    pub toolchain: String,
    pub world: String,
    pub fuel: Seed,
    pub memory_pages: u32,
    pub table_elements: u32,
}
impl Sandbox {
    pub fn pins(&self) -> SandboxSettings {
        SandboxSettings {
            fuel: self.fuel.0,
            memory_pages: self.memory_pages,
            max_table_elements: self.table_elements,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Judge {
    pub version: u64,
    #[serde(deserialize_with = "hash")]
    pub measure_id: MeasureId,
    #[serde(deserialize_with = "hash")]
    pub score_plan: ScorePlanHash,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Train {
    #[serde(deserialize_with = "hash")]
    pub inputs: InputSetHash,
    pub scores: Vec<Score>,
}

/// The overall score names no niche.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Score {
    pub niche: Option<String>,
    #[serde(deserialize_with = "real")]
    pub score: f64,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub measure: String,
    pub scope: Scope,
    pub direction: Direction,
    #[serde(deserialize_with = "real")]
    pub baseline: f64,
    #[serde(deserialize_with = "real")]
    pub candidate: f64,
    #[serde(deserialize_with = "real")]
    pub gain: f64,
}

/// A passed test: the runner's closed reply and the public rule behind its settings hash.
#[derive(Clone, Debug, PartialEq)]
pub struct Promotion {
    pub rule: TestRule,
    pub settings: SettingsHash,
    pub inputs: InputSetHash,
    pub test: TestKey,
    pub units: u64,
    pub lower: f64,
    pub whole: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePromotion {
    #[serde(deserialize_with = "hash")]
    inputs: InputSetHash,
    #[serde(deserialize_with = "hash")]
    settings: SettingsHash,
    #[serde(deserialize_with = "hash")]
    test: TestKey,
    resamples: u64,
    lower_index: u64,
    #[serde(deserialize_with = "real")]
    minimum_gain: f64,
    units_per_stratum: u64,
    units_total: u64,
    units: u64,
    #[serde(rename = "verdict")]
    _verdict: Passed,
    #[serde(deserialize_with = "real")]
    lower: f64,
    #[serde(deserialize_with = "real")]
    whole: f64,
}

/// One digest for each role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlobHashes(pub [Sha256; Role::ALL.len()]);
impl BlobHashes {
    pub fn get(&self, role: Role) -> Sha256 {
        self.0[role as usize]
    }
    pub fn iter(&self) -> impl Iterator<Item = (Role, Sha256)> {
        Role::ALL.iter().copied().zip(self.0)
    }
}

/// Everything that is known before the promotion test (D-82).
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub head: Head,
    pub birth: Birth,
    pub simulator: Simulator,
    pub sandbox: Sandbox,
    pub judge: Judge,
    pub train: Train,
    /// Each gene that differs from the baseline, as `(baseline, winner)`.
    pub changes: BTreeMap<String, (i64, i64)>,
    pub blobs: BlobHashes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fossil {
    pub draft: Draft,
    pub promotion: Promotion,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    engine_fossil: FileHead,
    birth: Birth,
    simulator: Simulator,
    sandbox: Sandbox,
    judge: Judge,
    train: Train,
    promotion: FilePromotion,
    changes: BTreeMap<String, (i64, i64)>,
    blobs: BTreeMap<String, String>,
}

fn hash<'de, D: Deserializer<'de>, T: From<Sha256>>(d: D) -> Result<T, D::Error> {
    let text = String::deserialize(d)?;
    let hash = reference(&text).map_err(|_| de::Error::custom("expected 64 lowercase hex digits"));
    hash.map(T::from)
}

fn hashes<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Sha256>, D::Error> {
    Vec::<String>::deserialize(d)?
        .iter()
        .map(|text| reference(text).map_err(|_| de::Error::custom("invalid parent hash")))
        .collect()
}

fn real<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Real {
        bits: String,
        text: String,
    }
    let Real { bits, text } = Real::deserialize(d)?;
    let value = decode_f64(&json!(bits)).filter(|n| n.is_finite());
    value
        .filter(|&n| printed(n) == text)
        .ok_or_else(|| de::Error::custom(format!("bits {bits} do not give text {text}")))
}

/// RFC 8785, except that negative zero keeps its sign.
fn printed(n: f64) -> String {
    if n == 0. && n.is_sign_negative() {
        return "-0".into();
    }
    let bytes = canonical_json(&Json::Number(n)).expect("finite real in a fossil");
    String::from_utf8(bytes).expect("ASCII number")
}

struct Writer(String);

impl Writer {
    fn table(&mut self, name: &str) {
        if !self.0.is_empty() {
            self.0.push('\n');
        }
        self.0.push_str(name);
        self.0.push('\n');
    }
    fn raw(&mut self, key: &str, value: impl fmt::Display) {
        self.0.push_str(&format!("{key} = {value}\n"));
    }
    fn text(&mut self, key: &str, value: impl fmt::Display) {
        self.raw(key, quoted(&value.to_string()));
    }
    fn real(&mut self, key: &str, n: f64) {
        self.raw(key, inline(n));
    }
}

fn quoted(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&escaped(c)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn inline(n: f64) -> String {
    let bits = encode_f64(n);
    format!("{{ bits = {bits}, text = {} }}", quoted(&printed(n)))
}

impl Fossil {
    /// None unless the test passed. The reply carries no case, unit or raw measure (INV-2, D-79).
    pub fn seal(draft: Draft, tested: &Tested, rule: TestRule) -> Option<Self> {
        let promotion = Promotion {
            settings: rule.hash(draft.judge.version),
            rule,
            inputs: tested.set,
            test: tested.key,
            units: tested.units,
            lower: tested.lower,
            whole: tested.whole,
        };
        let finite = tested.lower.is_finite() && tested.whole.is_finite();
        (tested.verdict == Verdict::Pass && finite).then_some(Self { draft, promotion })
    }

    /// Whether the draft still fits [`FOSSIL_LIMIT`] with any promotion added.
    pub fn fits(draft: &Draft, rule: TestRule) -> bool {
        let empty = Tested {
            verdict: Verdict::Pass,
            lower: 0.0,
            whole: 0.0,
            units: 0,
            set: InputSetHash(Sha256([0; 32])),
            key: TestKey(Sha256([0; 32])),
        };
        Self::seal(draft.clone(), &empty, rule)
            .is_some_and(|f| f.spell(None).len() + SEAL_ROOM <= FOSSIL_LIMIT)
    }

    /// The id covers every byte except its own line.
    pub fn id(&self) -> Sha256 {
        hash_tuple(
            "sporo/fossil/v1",
            &[Field::Bytes(self.spell(None).as_bytes())],
        )
        .expect("fixed fossil tag")
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.spell(Some(self.id())).into_bytes()
    }

    /// The file names every blob by hash, so this value fixes the whole bundle (R-IFC-08).
    pub fn bundle_hash(&self) -> BundleHash {
        BundleHash(Sha256::digest(&self.bytes()))
    }

    /// `<simulate>-<id>`. The reader and the builder admit no separator in the name.
    pub fn stem(&self) -> String {
        format!("{}-{}", self.draft.simulator.name, self.id())
    }

    fn spell(&self, id: Option<Sha256>) -> String {
        let d = &self.draft;
        let mut w = Writer(String::new());
        w.table("[engine_fossil]");
        w.raw("format", FORMAT);
        if let Some(id) = id {
            w.text("id", id);
        }
        w.text("engine", &d.head.engine);
        w.raw("derivation", 1);
        w.text("run", d.head.run);
        w.text("candidate", d.head.candidate);
        w.text("plan", d.head.plan.0);
        w.text("template", d.head.template.0);
        w.text("genome", d.head.genome.0);
        w.text("body", d.head.body.0);
        w.text("senses", d.head.senses.0);
        w.text("senses_mode", SensesMode::Frozen.name());

        w.table("[birth]");
        w.text("project_seed", d.birth.project_seed.0);
        w.raw("season", d.birth.season);
        w.text("season_seed", d.birth.season_seed);
        w.text("niche", &d.birth.niche);
        w.raw("child", d.birth.child);
        w.text("kind", d.birth.kind.name());
        let parents = d.birth.parents.iter().map(|p| quoted(&p.to_string()));
        w.raw(
            "parents",
            format_args!("[{}]", parents.collect::<Vec<_>>().join(", ")),
        );

        w.table("[simulator]");
        w.text("name", &d.simulator.name);
        w.text("sim_id", d.simulator.sim_id.0);
        w.text("settings", d.simulator.settings.0);
        w.text("language", &d.simulator.language);
        w.text("language_version", &d.simulator.language_version);
        w.text("sdk_version", &d.simulator.sdk_version);
        w.text("guarantee", d.simulator.guarantee.name());

        w.table("[sandbox]");
        w.text("settings", d.sandbox.settings.0);
        w.text("runtime", d.sandbox.runtime.name());
        w.text("runtime_version", &d.sandbox.runtime_version);
        w.text("toolchain", &d.sandbox.toolchain);
        w.text("world", &d.sandbox.world);
        w.text("fuel", d.sandbox.fuel.0);
        w.raw("memory_pages", d.sandbox.memory_pages);
        w.raw("table_elements", d.sandbox.table_elements);

        w.table("[judge]");
        w.raw("version", d.judge.version);
        w.text("measure_id", d.judge.measure_id.0);
        w.text("score_plan", d.judge.score_plan.0);

        w.table("[train]");
        w.text("inputs", d.train.inputs.0);
        for score in &d.train.scores {
            w.table("[[train.scores]]");
            if let Some(niche) = &score.niche {
                w.text("niche", niche);
            }
            w.real("score", score.score);
            w.raw("lines", '[');
            for line in &score.lines {
                w.0.push_str(&format!(
                    "  {{ measure = {}, scope = {}, direction = {}, baseline = {}, candidate = {}, gain = {} }},\n",
                    quoted(&line.measure),
                    quoted(line.scope.name()),
                    quoted(line.direction.name()),
                    inline(line.baseline),
                    inline(line.candidate),
                    inline(line.gain),
                ));
            }
            w.0.push_str("]\n");
        }

        let p = &self.promotion;
        w.table("[promotion]");
        w.text("inputs", p.inputs.0);
        w.text("settings", p.settings.0);
        w.text("test", p.test.0);
        w.raw("resamples", p.rule.resamples);
        w.raw("lower_index", p.rule.lower_index);
        w.real("minimum_gain", p.rule.minimum_gain);
        w.raw("units_per_stratum", p.rule.units_per_stratum);
        w.raw("units_total", p.rule.units_total);
        w.raw("units", p.units);
        w.text("verdict", Passed::Pass.name());
        w.real("lower", p.lower);
        w.real("whole", p.whole);

        w.table("[changes]");
        for (path, (before, after)) in &d.changes {
            w.raw(&quoted(path), format_args!("[{before}, {after}]"));
        }

        w.table("[blobs]");
        for (role, hash) in d.blobs.iter() {
            w.text(role.name(), hash);
        }
        w.0
    }

    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > FOSSIL_LIMIT {
            return Err(Error::Unknown(format!("over {FOSSIL_LIMIT} bytes")));
        }
        let text = std::str::from_utf8(bytes).map_err(|_| Error::Unknown("no UTF-8".into()))?;
        let table: toml::Table = text.parse().map_err(|e: toml::de::Error| {
            Error::Unknown(format!("invalid TOML, {}", e.message()))
        })?;
        detect(&table)?;
        if text.contains("\r\n") {
            return Err(Error::Changed(
                "line ends are CRLF. Set `fossils/*.toml -text` in .gitattributes and check the file out again"
                    .into(),
            ));
        }
        let invalid = |e: String| Error::Changed(e);
        let file: File = table
            .try_into()
            .map_err(|e: toml::de::Error| invalid(e.message().into()))?;
        if !valid_name(&file.simulator.name) {
            return Err(invalid("invalid simulator name".into()));
        }
        if !valid_version(&file.sandbox.runtime_version) {
            return Err(invalid("invalid runtime version".into()));
        }
        let mut blobs = [Sha256([0; 32]); Role::ALL.len()];
        for &role in Role::ALL {
            blobs[role as usize] = file
                .blobs
                .get(role.name())
                .and_then(|text| reference(text).ok())
                .ok_or_else(|| invalid(format!("no valid hash for blob {}", role.name())))?;
        }
        let head = file.engine_fossil;
        let p = file.promotion;
        let fossil = Self {
            draft: Draft {
                head: Head {
                    engine: head.engine,
                    run: head.run,
                    candidate: head.candidate,
                    plan: head.plan,
                    template: head.template,
                    genome: head.genome,
                    body: head.body,
                    senses: head.senses,
                },
                birth: file.birth,
                simulator: file.simulator,
                sandbox: file.sandbox,
                judge: file.judge,
                train: file.train,
                changes: file.changes,
                blobs: BlobHashes(blobs),
            },
            promotion: Promotion {
                rule: TestRule {
                    resamples: p.resamples,
                    lower_index: p.lower_index,
                    minimum_gain: p.minimum_gain,
                    units_per_stratum: p.units_per_stratum,
                    units_total: p.units_total,
                },
                settings: p.settings,
                inputs: p.inputs,
                test: p.test,
                units: p.units,
                lower: p.lower,
                whole: p.whole,
            },
        };
        // Any other spelling, key order, extra key or fixed value differs from the writer's bytes.
        let id = fossil.id();
        let written = fossil.spell(reference(&head.id).ok());
        if written != text {
            let same = written.lines().zip(text.lines());
            let line = 1 + same.take_while(|(a, b)| a == b).count();
            return Err(invalid(format!("line {line} is not in the canonical form")));
        }
        if head.id != id.to_string() {
            return Err(invalid(format!(
                "id {} but the content gives {id}",
                head.id
            )));
        }
        Ok(fossil)
    }
}

/// Look at the top-level tables before anything else (D-80).
fn detect(table: &toml::Table) -> Result<(), Error> {
    let format = |name: &str| match table[name].get("format") {
        Some(toml::Value::Integer(n)) => format!("format {n}"),
        Some(toml::Value::String(s)) => format!("format {}", quoted(s)),
        Some(other) => format!("format of type {}", other.type_str()),
        None => "no format".into(),
    };
    match (table.get("engine_fossil"), table.get("fossil")) {
        (Some(head), None) if head.get("format").and_then(|v| v.as_integer()) == Some(FORMAT) => {
            Ok(())
        }
        (Some(_), None) => Err(Error::Format(format!(
            "engine fossil: {}",
            format("engine_fossil")
        ))),
        (None, Some(_)) => Err(Error::Mvp0(format("fossil"))),
        (None, None) => Err(Error::Unknown("no [engine_fossil] table".into())),
        (Some(_), Some(_)) => Err(Error::Unknown(
            "both an [engine_fossil] and a [fossil] table".into(),
        )),
    }
}
