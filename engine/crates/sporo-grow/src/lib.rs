//! Parameter-road validation and typed conversion (D-22, D-71).
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use sporo_core::{
    genome::{GeneValue, Genome},
    hash::{BodyHash, Sha256, TemplateHash},
    json::{canonical_json, parse},
    plan::{Plan, valid_name},
};
use sporo_core::{
    plan::gene_path,
    wire::{canonical, decode, decode_large_integer, encode_large_integers},
};
use sporo_sandbox::{Field, Gene, Item, Outcome, Sandbox, SandboxSettings, Template, Value};
pub use sporo_sandbox::{Frame, Profile};
use std::{collections::BTreeMap, fs, path::Path};

type Result<T> = std::result::Result<T, String>;
fn message(e: impl ToString) -> String {
    e.to_string()
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    format: u32,
    name: String,
    world: String,
    sha256: String,
    toolchain: String,
    wasmtime: String,
    tables: BTreeMap<String, String>,
    rules: BTreeMap<String, Rule>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Rule {
    Integer { min: i64, max: i64 },
    Choice { from: Vec<String> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum GrowError {
    InvalidInput(String),
    FailedGate(String),
    Infrastructure(String),
}

impl std::fmt::Display for GrowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(e) => f.write_str(e),
            Self::FailedGate(e) => write!(f, "failed gate: {e}"),
            Self::Infrastructure(e) => write!(f, "infrastructure error: {e}"),
        }
    }
}
impl std::error::Error for GrowError {}

impl Manifest {
    fn apply(
        &self,
        baseline: &Json,
        items: &[Item],
        genes: &[Gene],
        output: Vec<Item>,
    ) -> std::result::Result<Json, GrowError> {
        use GrowError::FailedGate;
        let mut tuned = baseline.clone();
        let settings: BTreeMap<_, _> = genes
            .iter()
            .map(|g| (g.path.as_str(), &g.setting))
            .collect();
        if items.len() != output.len() {
            return Err(FailedGate("item count changed".into()));
        }
        for (before, item) in items.iter().zip(output) {
            if before.table != item.table
                || before.id != item.id
                || before.fields.len() != item.fields.len()
            {
                return Err(FailedGate("item shape changed".into()));
            }
            for (old, field) in before.fields.iter().zip(item.fields) {
                if old.name != field.name {
                    return Err(FailedGate("field name changed".into()));
                }
                let path = format!("{}.{}.{}", item.table, item.id, field.name);
                let expected = settings.get(path.as_str()).copied().unwrap_or(&old.setting);
                let value = match (expected, field.setting) {
                    (Value::Int(a), Value::Int(b)) if *a == b => Json::from(b),
                    (Value::Choice(a), Value::Choice(b)) if *a == b => {
                        let Some(Rule::Choice { from }) = self.rules.get(&field.name) else {
                            return Err(FailedGate(path));
                        };
                        Json::from(from.get(b as usize).ok_or(FailedGate(path))?.clone())
                    }
                    _ => return Err(FailedGate(format!("unexpected value for {path}"))),
                };
                tuned[&item.table][&item.id][&field.name] = value;
            }
        }
        Ok(tuned)
    }

    /// `wasmtime` is the version the manifest must pin: the engine's own, or a stored fossil's.
    pub fn read(text: &str, wasmtime: &str) -> Result<Self> {
        let raw: toml::Table = toml::from_str(text).map_err(message)?;
        let format = raw.get("format").ok_or("missing template format")?;
        if format.as_integer() != Some(1) {
            return Err(format!("unknown template format {format}"));
        }
        raw.try_into::<Self>().map_err(message)?.validate(wasmtime)
    }

    /// Read back `document`, with a large bound as a number again (RFC 0003 §3).
    pub fn stored(bytes: &[u8], wasmtime: &str) -> Result<Self> {
        let mut raw = decode(bytes)?;
        if raw["format"] != 1 {
            return Err(format!("unknown template format {}", raw["format"]));
        }
        for rule in raw["rules"].as_object_mut().into_iter().flatten() {
            for bound in ["min", "max"] {
                if let Some(Json::String(s)) = rule.1.get(bound) {
                    rule.1[bound] = decode_large_integer(s)
                        .ok_or_else(|| format!("{} {bound} is no large integer", rule.0))?
                        .into();
                }
            }
        }
        let m: Self = serde_json::from_value(raw).map_err(message)?;
        if m.document()? != bytes {
            return Err("template manifest is not in the canonical form".into());
        }
        m.validate(wasmtime)
    }

    /// The canonical bytes behind the template hash (D-63).
    pub fn document(&self) -> Result<Vec<u8>> {
        let mut document = serde_json::to_value(self).map_err(message)?;
        encode_large_integers(&mut document);
        canonical(&document)
    }

    fn validate(self, wasmtime: &str) -> Result<Self> {
        let m = self;
        if m.name != "number-tuning"
            || m.world != "sporo:body/number-tuning@0.1.0"
            || m.toolchain != "1.100.1"
            || m.wasmtime != format!("={wasmtime}")
            || m.sha256.len() != 64
            || !m
                .sha256
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || m.tables.is_empty()
            || m.tables
                .iter()
                .any(|(k, v)| !valid_name(k) || !valid_name(v))
            || m.rules.is_empty()
            || m.rules.iter().any(|(name, r)| {
                !valid_name(name)
                    || match r {
                        Rule::Integer { min, max } => min > max,
                        Rule::Choice { from } => {
                            from.is_empty()
                                || from.iter().collect::<std::collections::BTreeSet<_>>().len()
                                    != from.len()
                        }
                    }
            })
        {
            return Err("invalid template manifest or pins".into());
        }
        Ok(m)
    }

    fn check(&self, name: &str, v: GeneValue) -> Result<Value> {
        match (self.rules.get(name), v) {
            (Some(Rule::Integer { min, max }), GeneValue::Int(n)) if (min..=max).contains(&&n) => {
                Ok(Value::Int(n))
            }
            (Some(Rule::Choice { from }), GeneValue::Choice(i)) if (i as usize) < from.len() => {
                Ok(Value::Choice(i))
            }
            _ => Err(format!("unknown gene or invalid value {name}")),
        }
    }

    /// Read a stored baseline back (D-74, RFC 0003 §3). Only a field without a choice rule can hold an
    /// integer that was written as a string.
    fn restore(&self, document: &Json) -> Result<Json> {
        let mut raw = document.clone();
        let tables = raw.as_object_mut().into_iter().flatten();
        let rows = tables.flat_map(|(_, rows)| rows.as_object_mut().into_iter().flatten());
        for (name, value) in rows.flat_map(|(_, row)| row.as_object_mut().into_iter().flatten()) {
            if let Json::String(s) = value
                && !matches!(self.rules.get(name), Some(Rule::Choice { .. }))
            {
                *value = decode_large_integer(s)
                    .ok_or_else(|| format!("{name} {s:?} is no large integer"))?
                    .into();
            }
        }
        Ok(raw)
    }

    // BTreeMap traversal fixes table, item and field order to UTF-8 bytes.
    fn items(&self, baseline: &Json) -> Result<Vec<Item>> {
        let tables: BTreeMap<String, BTreeMap<String, BTreeMap<String, Json>>> =
            serde_json::from_value(baseline.clone()).map_err(message)?;
        let mut items = Vec::new();
        for (table, rows) in tables {
            if !self.tables.values().any(|v| v == &table) {
                return Err(format!("unknown table {table}"));
            }
            for (id, row) in rows {
                let mut fields = Vec::new();
                for (name, v) in row {
                    let path = gene_path(&table, &id, &name)?;
                    let setting = if let Some(n) = v.as_i64() {
                        Value::Int(n)
                    } else if let Some(Rule::Choice { from }) = self.rules.get(&name) {
                        let index = from.iter().position(|x| v == *x).ok_or(path)?;
                        Value::Choice(u32::try_from(index).map_err(message)?)
                    } else {
                        return Err(path);
                    };
                    fields.push(Field { name, setting });
                }
                items.push(Item {
                    table: table.clone(),
                    id,
                    fields,
                });
            }
        }
        Ok(items)
    }

    pub fn baseline_genome(&self, plan: &Plan, baseline: &Json) -> Result<Genome> {
        let mut entries = Vec::new();
        self.walk_genes(plan, baseline, |path, n, _| {
            entries.push((path, GeneValue::Int(n)))
        })?;
        Genome::new(entries).map_err(|e| format!("{e:?}"))
    }

    pub fn gene_bounds(
        &self,
        plan: &Plan,
        baseline: &Json,
    ) -> Result<BTreeMap<String, std::ops::RangeInclusive<i64>>> {
        let mut bounds = BTreeMap::new();
        self.walk_genes(plan, baseline, |path, _, range| {
            bounds.insert(path, range);
        })?;
        Ok(bounds)
    }

    fn walk_genes(
        &self,
        plan: &Plan,
        baseline: &Json,
        mut visit: impl FnMut(String, i64, std::ops::RangeInclusive<i64>),
    ) -> Result<()> {
        let items = self.items(baseline)?;
        for (each, name, range) in plan.gene_bounds() {
            let table = self
                .tables
                .get(each)
                .ok_or_else(|| format!("unknown kind {each}"))?;
            if !items.iter().any(|i| i.table == *table) {
                return Err(format!("missing baseline items for {table}"));
            }
            for item in items.iter().filter(|i| i.table == *table) {
                let path = gene_path(table, &item.id, name)?;
                let n = baseline[table][&item.id][name]
                    .as_i64()
                    .filter(|n| range.contains(n))
                    .ok_or_else(|| path.clone())?;
                self.check(name, GeneValue::Int(n))?;
                visit(path, n, range.clone());
            }
        }
        Ok(())
    }

    fn genes(&self, baseline: &Json, genome: &Genome) -> Result<Vec<Gene>> {
        genome
            .genes()
            .iter()
            .map(|(path, &v)| {
                let mut parts = path.split('.');
                let (Some(table), Some(id), Some(name), None) =
                    (parts.next(), parts.next(), parts.next(), parts.next())
                else {
                    return Err(path.clone());
                };
                gene_path(table, id, name)?;
                let old = &baseline[table][id][name];
                if !matches!(v,GeneValue::Int(_) if old.is_i64())
                    && !matches!(v,GeneValue::Choice(_) if old.is_string())
                {
                    return Err(path.clone());
                }
                Ok(Gene {
                    path: path.clone(),
                    setting: self.check(name, v)?,
                })
            })
            .collect()
    }
}

pub struct Grow {
    settings: SandboxSettings,
    manifest: Manifest,
    template: Template,
    hash: TemplateHash,
}
#[derive(Debug, PartialEq)]
pub struct Body {
    pub hash: BodyHash,
    pub tuned: Vec<u8>,
    pub trace: Vec<Sha256>,
}
impl Grow {
    pub fn load(dir: &Path, sandbox: &mut Sandbox) -> Result<Self> {
        let manifest = Manifest::read(
            &fs::read_to_string(dir.join("template.toml")).map_err(message)?,
            SandboxSettings::VERSION,
        )?;
        let bytes = fs::read(dir.join("number-tuning.wasm")).map_err(message)?;
        Self::from_component(manifest, &bytes, sandbox)
    }
    pub fn from_component(manifest: Manifest, bytes: &[u8], sandbox: &mut Sandbox) -> Result<Self> {
        let wasm = Sha256::digest(bytes);
        if wasm.to_string() != manifest.sha256 {
            return Err("template sha256 mismatch".into());
        }
        let hash = TemplateHash::derive(Sha256::digest(&manifest.document()?), wasm);
        let template = sandbox.template(bytes).map_err(message)?;
        Ok(Self {
            manifest,
            template,
            settings: sandbox.settings(),
            hash,
        })
    }

    /// Load a template from the two blobs a fossil names, on the settings of `sandbox` (D-82).
    pub fn from_stored(
        manifest: &[u8],
        bytes: &[u8],
        wasmtime: &str,
        sandbox: &mut Sandbox,
    ) -> Result<Self> {
        Self::from_component(Manifest::stored(manifest, wasmtime)?, bytes, sandbox)
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub fn grow(
        &self,
        plan: &Plan,
        baseline: &Json,
        genome: &Genome,
    ) -> std::result::Result<Body, GrowError> {
        self.checked(plan, baseline, genome, &mut Usage::default())
    }
    fn checked(
        &self,
        plan: &Plan,
        baseline: &Json,
        genome: &Genome,
        usage: &mut Usage,
    ) -> std::result::Result<Body, GrowError> {
        let parent = self
            .manifest
            .baseline_genome(plan, baseline)
            .map_err(GrowError::InvalidInput)?;
        if !parent.genes().keys().eq(genome.genes().keys()) {
            return Err(GrowError::InvalidInput(
                "genome differs from plan paths".into(),
            ));
        }
        for (path, value) in genome.genes() {
            let name = path.rsplit('.').next().unwrap();
            if !plan
                .gene_bounds()
                .any(|(_, n, r)| n == name && matches!(value,GeneValue::Int(v) if r.contains(v)))
            {
                return Err(GrowError::InvalidInput(format!(
                    "outside plan bounds: {path}"
                )));
            }
        }
        self.metered(baseline, genome, usage)
    }
    fn execute(&self, baseline: &Json, genome: &Genome) -> std::result::Result<Body, GrowError> {
        self.metered(baseline, genome, &mut Usage::default())
    }
    fn metered(
        &self,
        baseline: &Json,
        genome: &Genome,
        usage: &mut Usage,
    ) -> std::result::Result<Body, GrowError> {
        let items = self
            .manifest
            .items(baseline)
            .map_err(GrowError::InvalidInput)?;
        let genes = self
            .manifest
            .genes(baseline, genome)
            .map_err(GrowError::InvalidInput)?;
        let run = match &mut usage.profile {
            Some(profile) => {
                let (run, seen) = self.template.profile(&items, &genes);
                *profile = seen;
                run
            }
            None => self.template.tune(&items, &genes),
        };
        usage.fuel = run.fuel_used;
        let (output, trace) = match run.outcome {
            Outcome::Ok((result, trace)) => {
                usage.trace = trace.clone();
                (result.map_err(GrowError::FailedGate)?, trace)
            }
            Outcome::InfraError(e) => return Err(GrowError::Infrastructure(e.to_string())),
            other => {
                usage.stopped = true;
                return Err(GrowError::FailedGate(format!("{other:?}")));
            }
        };
        let mut tuned = self.manifest.apply(baseline, &items, &genes, output)?;
        let mut original = baseline.clone();
        encode_large_integers(&mut original);
        encode_large_integers(&mut tuned);
        Ok(Body {
            hash: BodyHash::derive(
                self.hash,
                Sha256::digest(&canonical(&original).map_err(GrowError::InvalidInput)?),
                genome.hash(),
            ),
            tuned: canonical(&tuned).map_err(GrowError::InvalidInput)?,
            trace,
        })
    }
}

fn code_lines(source: &str) -> Result<usize> {
    use proc_macro2::{TokenStream, TokenTree};
    use std::collections::BTreeSet;
    fn count(stream: TokenStream, lines: &mut BTreeSet<usize>) {
        for token in stream {
            if let TokenTree::Group(group) = token {
                lines.insert(group.span_open().start().line);
                lines.insert(group.span_close().start().line);
                count(group.stream(), lines);
            } else {
                let span = token.span();
                if !span
                    .source_text()
                    .is_some_and(|s| s.starts_with("//") || s.starts_with("/*"))
                {
                    lines.extend(span.start().line..=span.end().line);
                }
            }
        }
    }
    let mut lines = BTreeSet::new();
    count(
        source.parse().map_err(|_| "SP0065 invalid Rust source")?,
        &mut lines,
    );
    let n = lines.len();
    if !(1..50).contains(&n) {
        return Err(format!("SP0065 template has {n} code lines"));
    }
    Ok(n)
}

pub fn test_template(dir: &Path) -> Result<usize> {
    let mut sandbox =
        Sandbox::new(SandboxSettings::new(10_000_000, 64)).map_err(|e| format!("SP0064 {e}"))?;
    let grow = Grow::load(dir, &mut sandbox).map_err(|e| format!("SP0064 {e}"))?;
    let n = code_lines(
        &fs::read_to_string(dir.join("src/lib.rs")).map_err(|e| format!("SP0065 {e}"))?,
    )?;
    fixtures(&grow).map_err(|e| format!("SP0065 {e}"))?;
    if sandbox.component_compiles() != 1 {
        return Err("SP0065 expected one compile".into());
    }
    Ok(n)
}

fn fixtures(grow: &Grow) -> Result<()> {
    use serde_json::json;
    use sporo_core::hash::rule_id;
    let (choice, from) = grow
        .manifest
        .rules
        .iter()
        .find_map(|(name, r)| match r {
            Rule::Choice { from } if from.len() >= 2 => Some((name, from)),
            _ => None,
        })
        .ok_or("missing choice fixture")?;
    let item = json!({"attack":2,(choice):from[0]});
    let baseline = json!({"creatures":{"1":item,"10":item}});
    for (name, value, expected) in [
        ("attack", GeneValue::Int(3), json!(3)),
        (choice.as_str(), GeneValue::Choice(1), json!(from[1])),
    ] {
        let path = format!("creatures.1.{name}");
        let genome = Genome::new([(path.clone(), value)]).map_err(|e| format!("{e:?}"))?;
        let mut wanted = baseline.clone();
        wanted["creatures"]["1"][name] = expected;
        let body = grow.execute(&baseline, &genome).map_err(message)?;
        let bytes = serde_json::to_vec(&wanted).map_err(message)?;
        let canonical = canonical_json(&parse(&bytes).map_err(|e| format!("{e:?}"))?)
            .map_err(|e| format!("{e:?}"))?;
        if body != grow.execute(&baseline, &genome).map_err(message)?
            || body.tuned != canonical
            || body.trace != [rule_id(&path).map_err(|e| format!("{e:?}"))?]
        {
            return Err(format!("fixture mismatch {path}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

use sporo_core::season::{Grower, Growth, GrowthError, Seed};
#[derive(Default)]
struct Usage {
    fuel: Option<u64>,
    trace: Vec<Sha256>,
    /// Filled when the caller asks for a profile.
    profile: Option<Profile>,
    /// A trap or a limit stopped the guest.
    stopped: bool,
}
impl sporo_core::season::Template for Grow {
    fn template(&self) -> TemplateHash {
        self.hash
    }
    fn settings(&self) -> SandboxSettings {
        self.settings
    }
    fn seed(&self, plan: &Plan, baseline: &Json) -> Result<Seed> {
        Ok(Seed {
            genome: self.manifest.baseline_genome(plan, baseline)?,
            bounds: self.manifest.gene_bounds(plan, baseline)?,
        })
    }
    fn restore(&self, document: &Json) -> Result<Json> {
        self.manifest.restore(document)
    }
}
/// A body grown again with what the plain run does not keep (D-84).
pub struct Profiled {
    pub growth: Growth,
    pub profile: Profile,
    /// A trap, fuel or memory stop, not the template's own answer.
    pub stopped: bool,
}
impl Grow {
    /// Grow as a season does, and keep the fuel marks and a trap's frames.
    pub fn profiled(
        &self,
        plan: &Plan,
        baseline: &Json,
        genome: &Genome,
    ) -> std::result::Result<Profiled, GrowthError> {
        let mut usage = Usage {
            profile: Some(Profile::default()),
            ..Usage::default()
        };
        let growth = self.growth(plan, baseline, genome, &mut usage)?;
        Ok(Profiled {
            growth,
            profile: usage.profile.unwrap_or_default(),
            stopped: usage.stopped,
        })
    }
    fn growth(
        &self,
        plan: &Plan,
        baseline: &Json,
        genome: &Genome,
        usage: &mut Usage,
    ) -> std::result::Result<Growth, GrowthError> {
        let output = match self.checked(plan, baseline, genome, usage) {
            Ok(body) => Ok(body.tuned),
            Err(GrowError::FailedGate(reason)) => Err(reason),
            Err(GrowError::InvalidInput(e)) => return Err(GrowthError::InvalidInput(e)),
            Err(GrowError::Infrastructure(e)) => return Err(GrowthError::Infrastructure(e)),
        };
        Ok(Growth {
            output,
            trace: std::mem::take(&mut usage.trace),
            fuel: usage
                .fuel
                .ok_or_else(|| GrowthError::InvalidInput("missing fuel".into()))?,
        })
    }
}
impl Grower for Grow {
    fn grow(
        &self,
        plan: &Plan,
        baseline: &Json,
        genome: &Genome,
    ) -> std::result::Result<Growth, GrowthError> {
        self.growth(plan, baseline, genome, &mut Usage::default())
    }
}
