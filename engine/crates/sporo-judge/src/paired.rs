//! Paired, stratified promotion and owner-free matrix replay (R-M1-03, D-35, D-72).
use super::{Error, Played, measure, score, score_scopes};
use sporo_core::{
    hash::{InputSetHash, SettingsHash},
    input::Unit,
    json::{Json, canonical_json, parse},
    measure::{MeasureSet, Value},
    plan::{Plan, ScoreLine},
    promotion::TestRule,
    streams::{Stream, bootstrap_key},
};
use std::collections::BTreeMap;

const RESAMPLES: usize = 10_000;
const LOWER: usize = 500;
const MINIMUM: f64 = 0.05;
const PER_STRATUM: usize = 20;
const TOTAL: usize = 60;

/// Read-only, for the fossil of a candidate that passed (D-80).
pub const TEST: TestRule = TestRule {
    resamples: RESAMPLES as u64,
    lower_index: LOWER as u64,
    minimum_gain: MINIMUM,
    units_per_stratum: PER_STRATUM as u64,
    units_total: TOTAL as u64,
};

pub fn settings_hash() -> SettingsHash {
    settings(MINIMUM)
}
fn settings(minimum_gain: f64) -> SettingsHash {
    TestRule {
        minimum_gain,
        ..TEST
    }
    .hash(crate::VERSION)
}

#[derive(Debug, PartialEq)]
pub enum SizeError {
    Stratum(String, usize),
    Total(usize),
}
pub fn check_sizes(counts: &BTreeMap<String, usize>) -> Result<(), SizeError> {
    for (name, &n) in counts {
        if n < PER_STRATUM {
            return Err(SizeError::Stratum(name.clone(), n));
        }
    }
    let total = counts.values().sum();
    if total < TOTAL {
        return Err(SizeError::Total(total));
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub struct Verdict {
    pub lower: f64,
    pub pass: bool,
}

fn verdict(mut gains: Vec<f64>, minimum: f64) -> Verdict {
    gains.sort_by(|a, b| {
        a.partial_cmp(b)
            .expect("undefined gains are negative infinity")
    });
    let lower = gains[LOWER];
    Verdict {
        lower,
        pass: lower > minimum,
    }
}

#[derive(Debug)]
pub enum Promotion {
    No(String),
    /// The verdict, its matrix and the gain on the full set.
    Tested(Verdict, Matrix, f64),
}

#[derive(Debug)]
pub struct Matrix {
    columns: Vec<Vec<(f64, f64)>>,
    gains: Vec<f64>,
}

fn gain(lines: &[ScoreLine<'_>], pairs: impl Iterator<Item = (f64, f64)>) -> f64 {
    score(lines.iter().copied().zip(pairs), |_, _, _| {}).unwrap_or(f64::NEG_INFINITY)
}

fn strata<E>(plan: &Plan, a: &[Unit], b: &[Unit]) -> Result<Vec<Vec<usize>>, Error<E>> {
    // RFC 0002 tables use unit-id order. Check it before sharing any indices.
    if a.len() != b.len()
        || a.windows(2).any(|p| p[0].id >= p[1].id)
        || a.iter()
            .zip(b)
            .any(|(x, y)| x.id != y.id || x.tags != y.tags)
    {
        return Err(Error::InvalidRecords);
    }
    let (tag, names) = plan.niches();
    let mut groups = BTreeMap::new();
    for name in names {
        groups.insert(name.clone(), Vec::new());
    }
    if let Some(tag) = tag {
        for (i, unit) in a.iter().enumerate() {
            let name = unit.tags.get(tag).ok_or(Error::InvalidRecords)?;
            groups.get_mut(name).ok_or(Error::InvalidRecords)?.push(i);
        }
    } else {
        groups.insert("all".into(), (0..a.len()).collect());
    }
    let counts = groups.iter().map(|(n, g)| (n.clone(), g.len())).collect();
    check_sizes(&counts).map_err(Error::Size)?;
    if groups.values().any(|g| g.len() > u32::MAX as usize) {
        return Err(Error::InvalidRecords);
    }
    Ok(groups.into_values().collect())
}

/// Both ports have passed `play` and loaded their own record tables in unit-id order.
pub fn paired<M: MeasureSet>(
    plan: &Plan,
    document: &Value,
    set: InputSetHash,
    baseline: (&mut M, Played),
    candidate: (&mut M, Played),
    chunk: usize,
) -> Result<Promotion, Error<M::Error>> {
    run(plan, document, set, baseline, candidate, chunk, MINIMUM)
}

fn run<M: MeasureSet>(
    plan: &Plan,
    document: &Value,
    set: InputSetHash,
    (a, left): (&mut M, Played),
    (b, right): (&mut M, Played),
    chunk: usize,
    minimum: f64,
) -> Result<Promotion, Error<M::Error>> {
    if chunk == 0 {
        return Err(Error::Setup("empty measure chunk".into()));
    }
    let (left, right) = match (left, right) {
        (Err(reason), _) | (_, Err(reason)) => return Ok(Promotion::No(reason)),
        (Ok(left), Ok(right)) => (left, right),
    };
    let groups = strata(plan, &left, &right)?;
    let full = (|| {
        let base = measure(plan, document, a, &left)?;
        score_scopes(plan, &base, &base)?;
        let child = measure(plan, document, b, &right)?;
        let whole = score_scopes(plan, &base, &child)?[0].value;
        Ok((base, child, whole))
    })();
    let (base, child, whole) = match full {
        Err(Error::Gate(reason) | Error::Setup(reason)) => return Ok(Promotion::No(reason)),
        other => other?,
    };
    let lines: Vec<_> = plan.lines().collect();
    let mut columns: Vec<_> = lines
        .iter()
        .map(|_| Vec::with_capacity(RESAMPLES))
        .collect();
    let mut stream = Stream::new(bootstrap_key(plan.project_seed(), set, settings(minimum)));
    for start in (0..RESAMPLES).step_by(chunk) {
        let count = chunk.min(RESAMPLES - start);
        let selections: Vec<_> = (0..count)
            .map(|_| {
                let mut draw = Vec::with_capacity(left.len());
                for group in &groups {
                    for _ in group {
                        draw.push(group[stream.below(group.len() as u32) as usize]);
                    }
                }
                draw
            })
            .collect();
        let mut measured = BTreeMap::new();
        for (i, line) in lines.iter().enumerate() {
            if line.output {
                columns[i].extend(std::iter::repeat_n((base[0][i], child[0][i]), count));
            } else {
                let pair = match measured.entry(line.measure) {
                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::btree_map::Entry::Vacant(e) => {
                        let x = a.measure(line.measure, &selections).map_err(Error::Infra)?;
                        let y = b.measure(line.measure, &selections).map_err(Error::Infra)?;
                        if x.len() != count || y.len() != count {
                            return Err(Error::InvalidRecords);
                        }
                        e.insert((x, y))
                    }
                };
                columns[i].extend(pair.0.iter().copied().zip(pair.1.iter().copied()));
            }
        }
    }
    let gains: Vec<_> = (0..RESAMPLES)
        .map(|i| gain(&lines, columns.iter().map(|c| c[i])))
        .collect();
    Ok(Promotion::Tested(
        verdict(gains.clone(), minimum),
        Matrix { columns, gains },
        whole,
    ))
}

fn number(n: f64) -> Json {
    if n.is_nan() {
        Json::String("nan".into())
    } else if n == f64::INFINITY {
        Json::String("inf".into())
    } else if n == f64::NEG_INFINITY {
        Json::String("-inf".into())
    } else {
        Json::Number(n)
    }
}

impl Matrix {
    /// One row per draw: line pairs in plan order, then the whole gain.
    pub fn bytes(&self) -> Vec<u8> {
        let rows = self
            .gains
            .iter()
            .enumerate()
            .map(|(i, &g)| {
                let pairs = self
                    .columns
                    .iter()
                    .map(|column| {
                        let (a, b) = column[i];
                        Json::Array(vec![number(a), number(b)])
                    })
                    .collect();
                Json::Array(vec![Json::Array(pairs), number(g)])
            })
            .collect();
        canonical_json(&Json::Array(rows)).expect("non-finite values encoded as strings")
    }
}

#[derive(Debug, PartialEq)]
pub enum MatrixError {
    Invalid,
    RowCount,
    Gain(usize),
}

fn read(n: &Json) -> Result<f64, MatrixError> {
    match n {
        Json::Number(n) if n.is_finite() => Ok(*n),
        Json::String(s) if s == "nan" => Ok(f64::NAN),
        Json::String(s) if s == "inf" => Ok(f64::INFINITY),
        Json::String(s) if s == "-inf" => Ok(f64::NEG_INFINITY),
        _ => Err(MatrixError::Invalid),
    }
}

pub fn recompute(plan: &Plan, bytes: &[u8]) -> Result<Verdict, MatrixError> {
    let doc = parse(bytes).map_err(|_| MatrixError::Invalid)?;
    let Json::Array(rows) = &doc else {
        return Err(MatrixError::Invalid);
    };
    if rows.len() != RESAMPLES {
        return Err(MatrixError::RowCount);
    }
    if canonical_json(&doc).map_err(|_| MatrixError::Invalid)? != bytes {
        return Err(MatrixError::Invalid);
    }
    let lines: Vec<_> = plan.lines().collect();
    let mut gains = Vec::with_capacity(RESAMPLES);
    for (i, row) in rows.iter().enumerate() {
        let Json::Array(parts) = row else {
            return Err(MatrixError::Invalid);
        };
        let [Json::Array(values), stored] = parts.as_slice() else {
            return Err(MatrixError::Invalid);
        };
        if values.len() != lines.len() {
            return Err(MatrixError::Invalid);
        }
        let pairs = values
            .iter()
            .map(|pair| {
                let Json::Array(pair) = pair else {
                    return Err(MatrixError::Invalid);
                };
                let [a, b] = pair.as_slice() else {
                    return Err(MatrixError::Invalid);
                };
                Ok((read(a)?, read(b)?))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let g = gain(&lines, pairs.into_iter());
        if read(stored)? != g {
            return Err(MatrixError::Gain(i));
        }
        gains.push(g);
    }
    Ok(verdict(gains, MINIMUM))
}

#[cfg(test)]
#[path = "../tests/support/trials.rs"]
mod trials;
