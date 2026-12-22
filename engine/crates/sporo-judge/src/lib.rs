//! Candidate gates, normalization and survivor order (R-SEA-06, INV-3, D-72).
use sporo_core::{
    genome::Genome,
    hash::GenomeHash,
    input::Unit,
    measure::{MeasureSet, Value},
    plan::{Bound, Direction, Plan, ScoreLine},
    rank::{Offer, Rank},
};
use std::{cmp::Ordering, collections::BTreeMap};

mod paired;
pub use paired::{
    Matrix, MatrixError, Promotion, SizeError, TEST, Verdict, check_sizes, paired, recompute,
    settings_hash,
};

/// Part of every score key and of the test settings (D-72, D-74).
pub const VERSION: u64 = 1;

#[derive(Debug, PartialEq)]
pub enum Error<E> {
    Infra(E),
    Gate(String),
    Setup(String),
    InvalidRecords,
    Size(SizeError),
}

/// One score line: its raw measures and what it adds before the weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    pub baseline: f64,
    pub candidate: f64,
    pub gain: f64,
}

#[derive(Debug, PartialEq)]
pub struct Score {
    pub normalized: Vec<f64>,
    /// In plan order, like `normalized`.
    pub lines: Vec<Gain>,
    pub value: f64,
}

#[derive(Debug, PartialEq)]
pub struct Survivor {
    overall: Score,
    niches: BTreeMap<String, Score>,
    changed: usize,
    hash: GenomeHash,
}
impl Survivor {
    pub fn overall(&self) -> &Score {
        &self.overall
    }
    pub fn niches(&self) -> &BTreeMap<String, Score> {
        &self.niches
    }
    pub fn changed(&self) -> usize {
        self.changed
    }
    pub fn hash(&self) -> GenomeHash {
        self.hash
    }
}

/// AC-M1-14. Best first, overall or in a named niche of this plan.
///
/// ```
/// use sporo_judge::{rank, Survivor};
/// fn compare(a: &Survivor, b: &Survivor) { rank(a, b, None); }
/// ```
/// ```compile_fail,E0308
/// use sporo_judge::{rank, Survivor};
/// fn compare(a: &f64, b: &Survivor) { rank(a, b, None); }
/// ```
pub fn rank(a: &Survivor, b: &Survivor, niche: Option<&str>) -> Ordering {
    let key = |s: &Survivor| Rank::of(s, niche).expect("finite survivor in plan scope");
    key(a).best_first(&key(b))
}

impl Offer for Survivor {
    fn overall_score(&self) -> f64 {
        self.overall.value
    }
    fn niche_score(&self, name: &str) -> Option<f64> {
        self.niches.get(name).map(|s| s.value)
    }
    fn changed(&self) -> usize {
        self.changed
    }
    fn hash(&self) -> GenomeHash {
        self.hash
    }
}

type Raw = Vec<Vec<f64>>;

pub struct Baseline<'a> {
    plan: &'a Plan,
    document: &'a Value,
    genome: &'a Genome,
    raw: Raw,
    survivor: Survivor,
}

impl<'a> Baseline<'a> {
    /// The callback simulates, summarizes and loads a table, returning its units in row order.
    pub fn new<M: MeasureSet>(
        plan: &'a Plan,
        document: &'a Value,
        genome: &'a Genome,
        port: &mut M,
        simulate: impl FnOnce(&mut M) -> Result<Vec<Unit>, M::Error>,
    ) -> Result<Self, Error<M::Error>> {
        let raw = evaluate(plan, document, port, simulate)?;
        let survivor = gates(plan, &raw, &raw, genome, genome)?;
        Ok(Self {
            plan,
            document,
            genome,
            raw,
            survivor,
        })
    }
    pub fn survivor(&self) -> &Survivor {
        &self.survivor
    }
    pub fn judge<M: MeasureSet>(
        &self,
        genome: &Genome,
        port: &mut M,
        simulate: impl FnOnce(&mut M) -> Result<Vec<Unit>, M::Error>,
    ) -> Result<Survivor, Error<M::Error>> {
        let raw = evaluate(self.plan, self.document, port, simulate)?;
        gates(self.plan, &self.raw, &raw, self.genome, genome)
    }
}

/// A side's units in row order, or the reason an owner check refused it.
pub type Played = Result<Vec<Unit>, String>;

/// Run the owner checks before any simulation, in train and in promotion (D-72).
pub fn play<M: MeasureSet>(
    plan: &Plan,
    document: &Value,
    port: &mut M,
    simulate: impl FnOnce(&mut M) -> Result<Vec<Unit>, M::Error>,
) -> Result<Played, M::Error> {
    for (name, params) in plan.checks() {
        if let Some(reason) = port.check(name, &params, document)? {
            return Ok(Err(format!("{name}: {reason}")));
        }
    }
    simulate(port).map(Ok)
}

fn evaluate<M: MeasureSet>(
    plan: &Plan,
    document: &Value,
    port: &mut M,
    simulate: impl FnOnce(&mut M) -> Result<Vec<Unit>, M::Error>,
) -> Result<Raw, Error<M::Error>> {
    let rows = play(plan, document, port, simulate)
        .map_err(Error::Infra)?
        .map_err(Error::Gate)?;
    measure(plan, document, port, &rows)
}

fn measure<M: MeasureSet>(
    plan: &Plan,
    document: &Value,
    port: &mut M,
    rows: &[Unit],
) -> Result<Raw, Error<M::Error>> {
    let (tag, niches) = plan.niches();
    let mut selections = BTreeMap::new();
    selections.insert(None, (0..rows.len()).collect::<Vec<_>>());
    for niche in niches {
        selections.insert(Some(niche.as_str()), Vec::new());
    }
    if let Some(tag) = tag {
        for (i, u) in rows.iter().enumerate() {
            let value = u.tags.get(tag).ok_or(Error::InvalidRecords)?;
            selections
                .get_mut(&Some(value.as_str()))
                .ok_or(Error::InvalidRecords)?
                .push(i);
        }
    }
    if plan.lines().any(|line| line.niche)
        && let Some(niche) = niches
            .iter()
            .find(|n| selections[&Some(n.as_str())].is_empty())
    {
        return Err(Error::Setup(format!("niche {niche} has no units")));
    }
    // A threshold, the overall score and several niches may share a single measurement.
    let mut cache = BTreeMap::new();
    let mut read = |name: &str, output: bool, scope: Option<&str>| {
        let key = (name.to_owned(), output, scope.map(str::to_owned));
        if let Some(&n) = cache.get(&key) {
            return Ok(n);
        }
        let value = if output {
            port.measure_output(name, document).map_err(Error::Infra)?
        } else {
            let values = port
                .measure(name, std::slice::from_ref(&selections[&scope]))
                .map_err(Error::Infra)?;
            let [value] = values.as_slice() else {
                return Err(Error::InvalidRecords);
            };
            *value
        };
        if !value.is_finite() {
            return Err(Error::Gate(format!(
                "{name} non-finite in {}",
                scope.unwrap_or("all")
            )));
        }
        cache.insert(key, value);
        Ok(value)
    };
    for (name, output, bound) in plan.thresholds() {
        let value = read(name, output, None)?;
        if !match bound {
            Bound::AtLeast(n) => value >= n,
            Bound::AtMost(n) => value <= n,
        } {
            return Err(Error::Gate(format!("{name} {value} failed {bound:?}")));
        }
    }
    scopes(plan)
        .map(|scope| {
            plan.lines()
                .map(|line| {
                    read(
                        line.measure,
                        line.output,
                        if line.niche { scope } else { None },
                    )
                })
                .collect()
        })
        .collect()
}

fn scopes(plan: &Plan) -> impl Iterator<Item = Option<&str>> {
    std::iter::once(None).chain(plan.niches().1.iter().map(|n| Some(n.as_str())))
}

fn gates<E>(
    plan: &Plan,
    base: &Raw,
    values: &Raw,
    parent: &Genome,
    genome: &Genome,
) -> Result<Survivor, Error<E>> {
    let mut scores = score_scopes(plan, base, values)?;
    let overall = scores.remove(0);
    let niches = plan.niches().1.iter().cloned().zip(scores).collect();
    let changed = genome
        .changed_items(parent)
        .map_err(|s| Error::Setup(s.into()))?;
    Ok(Survivor {
        overall,
        niches,
        changed,
        hash: genome.hash(),
    })
}

/// Score recorded raw measures again, as `(baseline, candidate)` pairs in plan order: overall
/// first, then each niche. None unless there is one pair for each line and scope.
pub fn rescore(plan: &Plan, pairs: &[Vec<(f64, f64)>]) -> Option<Vec<Score>> {
    let count = plan.lines().count();
    if pairs.len() != scopes(plan).count() || pairs.iter().any(|row| row.len() != count) {
        return None;
    }
    let (base, values): (Raw, Raw) = pairs.iter().map(|row| row.iter().copied().unzip()).unzip();
    score_scopes::<()>(plan, &base, &values).ok()
}

fn score_scopes<E>(plan: &Plan, base: &Raw, values: &Raw) -> Result<Vec<Score>, Error<E>> {
    scopes(plan)
        .enumerate()
        .map(|(i, scope)| {
            let (mut normalized, mut lines) = (Vec::new(), Vec::new());
            let pairs = base[i].iter().copied().zip(values[i].iter().copied());
            let record = |(baseline, candidate), n, gain| {
                normalized.push(n);
                lines.push(Gain {
                    baseline,
                    candidate,
                    gain,
                });
            };
            let value = score(plan.lines().zip(pairs), record).map_err(|failure| {
                let scope = scope.unwrap_or("all");
                match failure {
                    Failure::Baseline(index, name, base) => {
                        let reason = if base < 0. {
                            "is negative"
                        } else if base == 0. {
                            "requires scale"
                        } else {
                            "refuses scale"
                        };
                        Error::Setup(format!(
                            "line {} {name} in {scope}: baseline {base} {reason}",
                            index + 1
                        ))
                    }
                    Failure::NonFinite(name) => {
                        Error::Gate(format!("{name} non-finite score in {scope}"))
                    }
                }
            })?;
            Ok(Score {
                normalized,
                lines,
                value,
            })
        })
        .collect()
}

enum Failure<'a> {
    Baseline(usize, &'a str, f64),
    NonFinite(&'a str),
}

// R-SEA-06. Reuse the same arithmetic for train, bootstrap and vault replay.
fn score<'a>(
    lines: impl Iterator<Item = (ScoreLine<'a>, (f64, f64))>,
    mut record: impl FnMut((f64, f64), f64, f64),
) -> Result<f64, Failure<'a>> {
    let (mut sum, mut weight) = (0., 0.);
    for (i, (line, (base, value))) in lines.enumerate() {
        let n = match (base == 0., line.scale) {
            (true, Some(scale)) => 1. + value / scale,
            (false, None) if base > 0. => value / base,
            _ => return Err(Failure::Baseline(i, line.measure, base)),
        };
        let gain = match line.direction {
            Direction::Less => 1. - n,
            Direction::More => n - 1.,
        };
        record((base, value), n, gain);
        sum += line.weight * gain;
        weight += line.weight;
        if !base.is_finite() || !n.is_finite() || !sum.is_finite() || !weight.is_finite() {
            return Err(Failure::NonFinite(line.measure));
        }
    }
    let value = sum / weight;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Failure::NonFinite("total"))
    }
}
