//! Versioned canonical plan (R-LANG-07, R-IFC-09).
use crate::{
    hash::{Field, PlanHash, Sha256, hash_tuple},
    json::{Json, canonical_json, parse},
    wire::decode_large_integer,
};
#[derive(Debug, PartialEq, Clone)]
pub struct Plan(Vec<u8>, Compiled);
#[derive(Debug, PartialEq)]
pub enum PlanError {
    Invalid,
    UnknownFormat(String),
}
#[derive(Debug, Clone, Copy)]
pub enum Bound {
    AtLeast(f64),
    AtMost(f64),
}
#[derive(Debug, Clone, Copy)]
pub enum Direction {
    Less,
    More,
}
#[derive(Debug, Clone, Copy)]
pub struct ScoreLine<'a> {
    pub direction: Direction,
    pub measure: &'a str,
    pub output: bool,
    pub niche: bool,
    pub weight: f64,
    pub scale: Option<f64>,
}

impl Plan {
    pub fn read(bytes: &[u8]) -> Result<Self, PlanError> {
        let value = parse(bytes).map_err(|_| PlanError::Invalid)?;
        let Json::Object(ref fields) = value else {
            return Err(PlanError::Invalid);
        };
        let format = fields.get("format").ok_or(PlanError::Invalid)?;
        if format != &Json::Number(1.) {
            return Err(PlanError::UnknownFormat(format!("plan format {format:?}")));
        }
        for key in ["manifest_hash", "baseline_hash"] {
            if !matches!(fields.get(key),Some(Json::String(s)) if s.len()==64 && s.bytes().all(|b| b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()))
            {
                return Err(PlanError::Invalid);
            }
        }
        // Serde also accepts positional structs. The wire format only uses objects.
        for section in [
            "habitat", "seed", "thrive", "breed", "run", "fossil", "niches",
        ] {
            let Some(Json::Object(table)) = fields.get(section) else {
                return Err(PlanError::Invalid);
            };
            for key in ["genes", "must", "less", "more"] {
                if let Some(Json::Array(rows)) = table.get(key)
                    && rows.iter().any(|row| !matches!(row, Json::Object(_)))
                {
                    return Err(PlanError::Invalid);
                }
            }
        }
        let canonical = canonical_json(&value).map_err(|_| PlanError::Invalid)?;
        let typed: Compiled = serde_json::from_slice(&canonical).map_err(|_| PlanError::Invalid)?;
        if !typed.valid() {
            return Err(PlanError::Invalid);
        }
        Ok(Self(canonical, typed))
    }
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn gene_bounds(&self) -> impl Iterator<Item = (&str, &str, std::ops::RangeInclusive<i64>)> {
        self.1.seed.genes.iter().map(|g| {
            (
                g.each.as_str(),
                g.name.as_str(),
                g.min.get().unwrap()..=g.max.get().unwrap(),
            )
        })
    }
    pub fn simulator(&self) -> &str {
        &self.1.habitat.simulate
    }
    pub fn cases_per_season(&self) -> i64 {
        let n = self.1.habitat.cases_per_season.get();
        n.expect("validated count")
    }
    pub fn seasons(&self) -> u64 {
        self.1.run.seasons
    }
    pub fn population(&self) -> u64 {
        self.1.thrive.population
    }
    pub fn parents_top_pct(&self) -> u8 {
        self.1.breed.parents_top_pct
    }
    pub fn mutate_pct(&self) -> u8 {
        self.1.breed.mutate_pct
    }
    /// D-90. The largest step, as a percent of the gene's range.
    pub fn mutate_step_pct(&self) -> u8 {
        let b = &self.1.breed;
        b.mutate_step_pct.unwrap_or(b.mutate_pct)
    }
    pub fn project_seed(&self) -> u64 {
        self.1.run.project_seed.parse().expect("validated seed")
    }
    pub fn niches(&self) -> (Option<&str>, &[String]) {
        let n = &self.1.niches;
        (
            match &n.by {
                Nullable::Text(tag) => Some(tag.as_str()),
                Nullable::Null(()) => None,
            },
            &n.values,
        )
    }
    pub fn checks(&self) -> impl Iterator<Item = (&str, serde_json::Value)> {
        self.1.thrive.must.iter().filter_map(|gate| {
            let Gate::Check(m) = gate else { return None };
            let params = m
                .iter()
                .filter(|(k, _)| *k != "check")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            Some((
                m["check"].as_str().unwrap(),
                serde_json::Value::Object(params),
            ))
        })
    }
    pub fn thresholds(&self) -> impl Iterator<Item = (&str, bool, Bound)> {
        self.1.thrive.must.iter().filter_map(|gate| {
            let Gate::Bound(t) = gate else { return None };
            let bound = match t.at_least {
                Some(n) => Bound::AtLeast(n),
                None => Bound::AtMost(t.at_most.unwrap()),
            };
            Some((t.measure.as_str(), t.kind == "output", bound))
        })
    }
    pub fn lines(&self) -> impl Iterator<Item = ScoreLine<'_>> {
        let t = &self.1.thrive;
        t.less
            .iter()
            .map(|s| (Direction::Less, s))
            .chain(t.more.iter().map(|s| (Direction::More, s)))
            .map(|(direction, s)| ScoreLine {
                direction,
                measure: &s.measure,
                output: s.kind == "output",
                niche: s.tag.is_some(),
                weight: s.weight,
                scale: s.scale,
            })
    }
    pub fn plan_hash(&self) -> PlanHash {
        PlanHash(
            hash_tuple(
                "sporo/plan/v1",
                &[Field::Hash(Sha256::digest(self.bytes()))],
            )
            .expect("constant tag and fixed digest"),
        )
    }
}

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Compiled {
    format: u8,
    manifest_hash: String,
    baseline_hash: String,
    habitat: Habitat,
    seed: Seed,
    thrive: Thrive,
    breed: Breed,
    niches: Niches,
    run: Run,
    fossil: Fossil,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Habitat {
    name: String,
    input: String,
    simulate: String,
    cases_per_season: Integer,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seed {
    name: String,
    genes: Vec<Gene>,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gene {
    name: String,
    each: String,
    min: Integer,
    max: Integer,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Thrive {
    must: Vec<Gate>,
    less: Vec<Score>,
    more: Vec<Score>,
    population: u64,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Score {
    measure: String,
    kind: String,
    #[serde(deserialize_with = "Nullable::deserialize")]
    scope: Scope,
    #[serde(default, deserialize_with = "present")]
    tag: Option<String>,
    weight: f64,
    #[serde(default, deserialize_with = "present")]
    scale: Option<f64>,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Threshold {
    measure: String,
    kind: String,
    scope: String,
    #[serde(default, deserialize_with = "present")]
    at_least: Option<f64>,
    #[serde(default, deserialize_with = "present")]
    at_most: Option<f64>,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Breed {
    parents_top_pct: u8,
    mutate_pct: u8,
    #[serde(default, deserialize_with = "present")]
    mutate_step_pct: Option<u8>,
    mix_from_parents: u8,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Niches {
    #[serde(deserialize_with = "Nullable::deserialize")]
    by: Nullable,
    values: Vec<String>,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    project_seed: String,
    seasons: u64,
    mode: String,
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fossil {
    every: String,
}

#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(untagged)]
enum Integer {
    Small(i64),
    Large(String),
}
impl Integer {
    fn get(&self) -> Option<i64> {
        match self {
            Self::Small(n) => (n.unsigned_abs() < 1 << 53).then_some(*n),
            Self::Large(s) => decode_large_integer(s),
        }
    }
}
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(untagged)]
enum Nullable {
    Text(String),
    Null(()),
}
type Scope = Nullable;
#[derive(Debug, PartialEq, Clone, Deserialize)]
#[serde(untagged)]
enum Gate {
    Bound(Threshold),
    Check(BTreeMap<String, serde_json::Value>),
}
impl Compiled {
    fn valid(&self) -> bool {
        let h = &self.habitat;
        let t = &self.thrive;
        let mut genes = BTreeSet::new();
        let tag = match &self.niches.by {
            Nullable::Null(()) => None,
            Nullable::Text(s) => Some(s),
        };
        let values = &self.niches.values;
        let b = &self.breed;
        h.cases_per_season.get().is_some_and(|n| n > 0)
            && h.name.len() <= 255
            && h.input.len() <= 255
            && self.seed.name.len() <= 255
            && h.simulate.len() <= 64
            && h.simulate.starts_with(|c: char| c.is_ascii_lowercase())
            && h.simulate
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
            && self
                .run
                .project_seed
                .parse::<u64>()
                .is_ok_and(|n| n.to_string() == self.run.project_seed)
            && (1..=1 << 32).contains(&self.run.seasons)
            && self.run.mode == "fast"
            && self.fossil.every == "patch"
            && (1..=100).contains(&b.parents_top_pct)
            && b.mutate_pct <= 100
            // D-90. A step equal to `mutate_pct` would give one meaning two plan hashes.
            && b.mutate_step_pct
                .is_none_or(|n| (1..=100).contains(&n) && n != b.mutate_pct)
            && b.mix_from_parents == 2
            && !self.seed.genes.is_empty()
            && self.seed.genes.iter().all(|g| {
                valid_name(&g.each)
                    && valid_name(&g.name)
                    && genes.insert(&g.name)
                    && matches!((g.min.get(),g.max.get()),(Some(a),Some(b)) if a<b)
            })
            && tag.is_none() == values.is_empty()
            && tag.is_none_or(|s| s.len() <= 255)
            && values.windows(2).all(|w| w[0] < w[1])
            && values.iter().all(|v| !v.is_empty() && v.len() <= 255)
            && (3..=1 << 32).contains(&t.population)
            && !(t.less.is_empty() && t.more.is_empty())
            && t.less.iter().chain(&t.more).all(|s| {
                !s.measure.is_empty()
                    && s.measure.len() <= 255
                    && s.weight > 0.
                    && s.scale.is_none_or(|x| x > 0.)
                    && match (&s.scope, s.kind.as_str()) {
                        (Scope::Null(()), "output") => s.tag.is_none(),
                        (Scope::Text(v), "records") if v == "all" => s.tag.is_none(),
                        (Scope::Text(v), "records") if v == "niche" => {
                            tag.is_some() && s.tag.as_ref() == tag
                        }
                        _ => false,
                    }
            })
            && t.must.iter().all(|g| match g {
                Gate::Bound(x) => {
                    !x.measure.is_empty()
                        && x.measure.len() <= 255
                        && matches!(x.kind.as_str(), "output" | "records")
                        && x.scope == "all"
                        && x.at_least.is_some() != x.at_most.is_some()
                }
                Gate::Check(m) => {
                    m.get("check")
                        .and_then(|v| v.as_str())
                        .is_some_and(|v| !v.is_empty() && v.len() <= 255)
                        && m.keys().all(|k| k.len() <= 255)
                        && !m.contains_key("measure")
                        && m.values().all(|v| {
                            v.is_string()
                                || v.is_boolean()
                                || v.as_f64()
                                    .is_some_and(|x| !(9007199254740992.0..1e21).contains(&x.abs()))
                        })
                }
            })
    }
}

// Optional fields can be omitted. An explicit null is not a typed value.
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

pub fn valid_name(s: &str) -> bool {
    s.len() <= 64
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub fn gene_path(table: &str, id: &str, gene: &str) -> Result<String, &'static str> {
    let path = format!("{table}.{id}.{gene}");
    if path.len() > 255 {
        return Err("SP0063");
    }
    if !valid_name(table) {
        return Err("SP0060");
    }
    if !valid_name(gene) {
        return Err("SP0061");
    }
    let decimal = (1..=15).contains(&id.len())
        && (id == "0" || !id.starts_with('0'))
        && id.bytes().all(|b| b.is_ascii_digit());
    if !valid_name(id) && !decimal {
        return Err("SP0062");
    }
    Ok(path)
}
