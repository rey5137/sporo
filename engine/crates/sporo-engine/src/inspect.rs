//! Read a stored candidate back for `sporo why`, `diff` and `debug` (D-84). Nothing here writes,
//! grows or starts a simulator, and nothing reads a promotion row (INV-2).
use super::*;
use replay::{Accepted, about, basis_of, identify, plan_of};
use sporo_judge::Baseline;
use store::reference;
use view::row_name;

/// The stores of one project, read only. `version` is the running engine's.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    pub meta: &'a dyn Records,
    pub blobs: &'a dyn BlobStore,
    pub now: i64,
    pub version: &'a str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Why {
    pub run: Sha256,
    pub season: u32,
    pub niche: String,
    pub child: u32,
    pub kind: &'static str,
    pub parents: Vec<Sha256>,
    /// `pass`, or the reason of the gate that refused it.
    pub gate: String,
    /// The rules of the body run's recorded trace, in trace order.
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub path: String,
    pub baseline: GeneValue,
    pub value: GeneValue,
    /// Where a value that differs from the baseline comes from.
    pub origin: Option<Origin>,
}

/// The earliest candidate in the unbroken line of ancestors that hold a value.
#[derive(Debug, Clone, PartialEq)]
pub struct Origin {
    pub candidate: Sha256,
    pub season: u32,
    pub kind: &'static str,
    /// An ancestor further back is no longer in the store.
    pub cut: bool,
}

impl Why {
    /// The rules to list and how many others keep the baseline value. A path is an item or a gene,
    /// in whole segments. None if it matches no rule.
    pub fn select(&self, path: Option<&str>) -> Option<(Vec<&Rule>, usize)> {
        let Some(path) = path else {
            let changed: Vec<_> = self.rules.iter().filter(|r| r.origin.is_some()).collect();
            let others = self.rules.len() - changed.len();
            return Some((changed, others));
        };
        if !matches!(path.split('.').count(), 2 | 3) {
            return None;
        }
        let under = |rule: &&Rule| {
            let rest = rule.path.strip_prefix(path);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        let rules: Vec<_> = self.rules.iter().filter(under).collect();
        (!rules.is_empty()).then_some((rules, 0))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    /// The train cases of the input set.
    pub cases: usize,
    /// Those with a stored answer on both sides, and those whose answers differ.
    pub compared: usize,
    pub changed: usize,
    /// Cases without a stored answer, left and right.
    pub missing: [usize; 2],
    /// The five biggest changes.
    pub biggest: Vec<Change>,
    /// Overall, then the niches in name order.
    pub scopes: Vec<Scope>,
    pub gates: [String; 2],
    /// Body fuel.
    pub fuel: [i64; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub case: String,
    pub size: f64,
    /// The leaves that differ, in path byte order, as left and right.
    pub leaves: Vec<(String, Option<Value>, Option<Value>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scope {
    /// None is the overall score.
    pub niche: Option<String>,
    /// A side that a gate refused has no score or values.
    pub score: [Option<f64>; 2],
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub measure: String,
    pub baseline: f64,
    pub values: [Option<f64>; 2],
}

/// What a candidate's body run stored, and what growing it again needs.
pub struct Body {
    pub run: Sha256,
    pub plan: Plan,
    pub baseline: Value,
    pub genome: Genome,
    /// The stored output, or the reason of a failed growth.
    pub output: std::result::Result<Vec<u8>, String>,
    pub trace: Vec<Sha256>,
    pub fuel: i64,
    pub sim: SimId,
    pub settings: SettingsHash,
    output_hash: Sha256,
    inputs: InputSetHash,
}

/// A candidate's season, checked against this engine and template.
struct Opened<'v> {
    accepted: Accepted<'v>,
    plan: Plan,
    baseline: Sha256,
}

/// A candidate as its season derives it.
struct Member {
    genome: Genome,
    birth: Birth,
    parents: Vec<Sha256>,
}

fn kind_name(kind: population::Kind) -> &'static str {
    match kind {
        population::Kind::Baseline => "baseline",
        population::Kind::Fresh => "fresh",
        population::Kind::Bred => "bred",
    }
}

fn damaged(what: impl std::fmt::Display) -> Error {
    Error::Replay(fossil::missing(what, store::Error::Corrupt))
}

/// The members of a run's seasons, derived once per season.
struct Family<'v, 'b> {
    view: View<'v>,
    basis: &'b Basis<'b>,
    seasons: BTreeMap<u32, Option<(Niches, Vec<Child>)>>,
}

impl Family<'_, '_> {
    /// None if the candidate or its season is no longer in the store.
    fn member(&mut self, candidate: Sha256) -> Result<Option<Member>> {
        let key = Key(Kind::Candidate, candidate);
        let Some(row) = self.view.cached(key)? else {
            return Ok(None);
        };
        let Fact::Candidate {
            season, parent_ids, ..
        } = row.fact
        else {
            return Err(damaged(row_name(key)));
        };
        let basis = self.basis;
        let n = (0..basis.plan.seasons() as u32)
            .find(|&n| season_id(basis.id, n) == season)
            .ok_or_else(|| damaged(row_name(key)))?;
        if let std::collections::btree_map::Entry::Vacant(entry) = self.seasons.entry(n) {
            entry.insert(born_in(&self.view, basis, n)?);
        }
        let Some((frozen, children)) = &self.seasons[&n] else {
            return Ok(None);
        };
        let mut found = None;
        for child in children {
            if basis.candidate(&child.birth)? == candidate {
                found = Some(child);
            }
        }
        let child = found.ok_or_else(|| damaged(row_name(key)))?;
        let ([fact, genome], bytes) = basis.born(child, frozen)?;
        self.view.holds(&fact, &bytes)?;
        self.view.holds(&genome, &bytes)?;
        Ok(Some(Member {
            genome: child.genome.clone(),
            birth: child.birth.clone(),
            parents: parent_ids,
        }))
    }

    /// Follow the parents that hold the value, the first in parent order at each step.
    fn origin(
        &mut self,
        candidate: Sha256,
        member: &Member,
        path: &str,
        value: GeneValue,
    ) -> Result<Origin> {
        let mut at = (candidate, member.birth.season, member.birth.kind);
        let mut parents = member.parents.clone();
        let mut seen = vec![candidate];
        let cut = loop {
            let (mut next, mut missing) = (None, false);
            for parent in &parents {
                if seen.contains(parent) {
                    continue;
                }
                match self.member(*parent)? {
                    None => missing = true,
                    Some(m) if m.genome.genes().get(path) == Some(&value) => {
                        next = Some((*parent, m));
                        break;
                    }
                    Some(_) => (),
                }
            }
            let Some((parent, m)) = next else {
                break missing;
            };
            seen.push(parent);
            at = (parent, m.birth.season, m.birth.kind);
            parents = m.parents;
        };
        Ok(Origin {
            candidate: at.0,
            season: at.1,
            kind: kind_name(at.2),
            cut,
        })
    }
}

/// The starting state and children of season `n`. None if the season is no longer in the store.
fn born_in(view: &View, basis: &Basis, n: u32) -> Result<Option<(Niches, Vec<Child>)>> {
    let Some(row) = view.cached(Key(Kind::Season, season_id(basis.id, n)))? else {
        return Ok(None);
    };
    let Fact::Season {
        organ_state_hash: state,
        ..
    } = row.fact
    else {
        return Err(damaged(format!("season {n} row")));
    };
    let (fact, bytes) = basis.season(n, state)?;
    view.holds(&fact, &bytes)?;
    let frozen = view.archives(basis, state)?;
    let children = basis.children(n, &frozen)?;
    Ok(Some((frozen, children)))
}

/// A body run's result and fuel.
fn grown(view: &View, basis: &Basis, genome: &Genome) -> Result<(Row, Option<String>, i64)> {
    let run = view.grown(basis, genome.hash())?;
    view.whole(&run)?;
    let fuel = match &run.fact {
        Fact::Run {
            result_kind, fuel, ..
        } if result_kind == "ok" || result_kind == "gate" => *fuel,
        _ => return Err(damaged(row_name(run.fact.key()))),
    };
    let reason = view
        .growth_result(&run)
        .map_err(|e| view.within(run.fact.key(), e))?
        .1;
    Ok((run, reason, fuel))
}

fn trace(view: &View, run: &Row) -> Result<Vec<Sha256>> {
    let name = || row_name(run.fact.key());
    let Fact::Run { trace_hash, .. } = run.fact else {
        return Err(damaged(name()));
    };
    let rules: Value = decode(&view.get(trace_hash)?).map_err(|_| damaged(name()))?;
    let rules = rules.as_array().ok_or_else(|| damaged(name()))?;
    let rule = |v: &Value| reference(v.as_str().unwrap_or("")).map_err(|_| damaged(name()));
    rules.iter().map(rule).collect()
}

/// The train cases of an input set in case id order, each with its row hash. Only train rows are read.
fn train_cases(view: &View, inputs: InputSetHash) -> Result<Vec<(Case, Sha256)>> {
    let name = || format!("input set {}", inputs.0);
    let list: Value = decode(&view.get(inputs.0)?).map_err(|_| damaged(name()))?;
    let list = list.as_array().ok_or_else(|| damaged(name()))?;
    let mut cases = vec![];
    for hash in list {
        let hash = reference(hash.as_str().unwrap_or("")).map_err(|_| damaged(name()))?;
        let key = Key(Kind::Input, hash);
        let Fact::Input {
            split: Split::Train,
            row_hash,
            ..
        } = view.read(key)?.fact
        else {
            return Err(damaged(row_name(key)));
        };
        let (case, _) = decode(&view.get(row_hash)?)
            .map_err(|_| damaged(row_name(key)))
            .and_then(|mut row| Case::parse_row(&mut row).map_err(|_| damaged(row_name(key))))?;
        cases.push((case, row_hash));
    }
    Ok(cases)
}

/// The gate and score of a body that has an output, judged again from its recording. A score row
/// that the recording does not give is refused.
fn scored(
    view: &View,
    basis: &Basis,
    base: &Baseline,
    genome: &Genome,
    run: &Row,
) -> Result<(String, Option<Survivor>)> {
    let judged = view
        .judge_again(basis, base, genome)?
        .ok_or_else(|| damaged(row_name(run.fact.key())))?;
    let gate = jobs::gate(&judged.row)?.unwrap_or_else(|| "pass".into());
    Ok((gate, judged.survivor))
}

/// One side of a diff.
struct Side {
    gate: String,
    fuel: i64,
    survivor: Option<Survivor>,
    answers: Vec<Option<Vec<u8>>>,
}

fn side(
    view: &View,
    basis: &Basis,
    base: &Baseline,
    genome: &Genome,
    rows: &[Sha256],
) -> Result<Side> {
    let (run, reason, fuel) = grown(view, basis, genome)?;
    if let Some(gate) = reason {
        return Ok(Side {
            gate,
            fuel,
            survivor: None,
            answers: vec![None; rows.len()],
        });
    }
    let (gate, survivor) = scored(view, basis, base, genome, &run)?;
    let (sim, settings) = (basis.search.sim, basis.search.settings);
    let answers = view
        .meta
        .results(view.blobs, run.blob, sim, settings, rows)
        .map_err(|e| view.failed(format!("results of output {}", run.blob), e))?;
    Ok(Side {
        gate,
        fuel,
        survivor,
        answers: answers.into_iter().map(|a| a.map(|a| a.bytes)).collect(),
    })
}

/// The first part that keeps two runs from being compared.
fn unlike(left: &Basis, right: &Basis) -> Option<&'static str> {
    let (l, r) = (&left.search, &right.search);
    [
        ("SimId", l.sim != r.sim),
        ("settings", l.settings != r.settings),
        ("MeasureId", l.measures != r.measures),
        ("score plan", left.score_plan != right.score_plan),
        ("baseline document", left.baseline != right.baseline),
        ("train input set", l.inputs != r.inputs),
    ]
    .into_iter()
    .find_map(|(part, differs)| differs.then_some(part))
}

impl<'a> Reader<'a> {
    fn view(&self) -> View<'a> {
        View {
            meta: self.meta,
            blobs: self.blobs,
            now: self.now,
            named: true,
        }
    }

    fn open(&self, template: &impl Template, candidate: Sha256) -> Result<Opened<'a>> {
        let view = self.view();
        let key = Key(Kind::Candidate, candidate);
        let Fact::Candidate { season, .. } = view.read(key)?.fact else {
            return Err(damaged(row_name(key)));
        };
        let accepted = identify(&view, template, self.version, season)?;
        let (plan, baseline) = plan_of(&view, &accepted.search)?;
        Ok(Opened {
            accepted,
            plan,
            baseline,
        })
    }

    pub fn why(&self, template: &impl Template, candidate: Sha256) -> Result<Why> {
        let view = self.view();
        let opened = self.open(template, candidate)?;
        let (basis, _) = basis_of(
            &view,
            template,
            &opened.plan,
            opened.baseline,
            &opened.accepted,
        )?;
        let mut family = Family {
            view,
            basis: &basis,
            seasons: BTreeMap::new(),
        };
        let name = || row_name(Key(Kind::Candidate, candidate));
        let member = family.member(candidate)?.ok_or_else(|| damaged(name()))?;
        let (run, reason, _) = grown(&view, &basis, &member.genome)?;
        let gate = match reason {
            Some(reason) => reason,
            None => {
                let base = view.replay_baseline(&basis)?;
                scored(&view, &basis, &base, &member.genome, &run)?.0
            }
        };
        // D-71. A hash that no path of this genome gives is not a rule of this template.
        let mut paths = BTreeMap::new();
        for path in basis.seed.genome.genes().keys() {
            paths.insert(rule_id(path)?, path);
        }
        let mut rules = vec![];
        for rule in trace(&view, &run)? {
            let path = *paths
                .get(&rule)
                .ok_or_else(|| damaged(format!("trace of {}", row_name(run.fact.key()))))?;
            let baseline = basis.seed.genome.genes()[path];
            let value = member.genome.genes()[path];
            let origin = if value == baseline {
                None
            } else {
                Some(family.origin(candidate, &member, path, value)?)
            };
            rules.push(Rule {
                path: path.clone(),
                baseline,
                value,
                origin,
            });
        }
        Ok(Why {
            run: basis.id,
            season: member.birth.season,
            niche: member.birth.niche.clone(),
            child: member.birth.child,
            kind: kind_name(member.birth.kind),
            parents: member.parents,
            gate,
            rules,
        })
    }

    /// Without `left` the left side is the baseline of the right side's run.
    pub fn diff(
        &self,
        template: &impl Template,
        left: Option<Sha256>,
        right: Sha256,
    ) -> Result<Diff> {
        let view = self.view();
        let opened = self.open(template, right)?;
        let (basis, _) = basis_of(
            &view,
            template,
            &opened.plan,
            opened.baseline,
            &opened.accepted,
        )?;
        let genome = |basis: &Basis, candidate| -> Result<Genome> {
            let mut family = Family {
                view,
                basis,
                seasons: BTreeMap::new(),
            };
            let member = family.member(candidate)?;
            let name = || row_name(Key(Kind::Candidate, candidate));
            Ok(member.ok_or_else(|| damaged(name()))?.genome)
        };
        let cases = train_cases(&view, basis.search.inputs)?;
        let rows: Vec<_> = cases.iter().map(|(_, row)| *row).collect();
        let base = view.replay_baseline(&basis)?;
        let right = side(&view, &basis, &base, &genome(&basis, right)?, &rows)?;
        let left = match left {
            None => side(&view, &basis, &base, &basis.seed.genome, &rows)?,
            Some(candidate) => {
                let other = self.open(template, candidate)?;
                let (theirs, _) = basis_of(
                    &view,
                    template,
                    &other.plan,
                    other.baseline,
                    &other.accepted,
                )?;
                if let Some(part) = unlike(&theirs, &basis) {
                    return Err(Error::Invalid(format!("the two sides differ in {part}")));
                }
                let base = view.replay_baseline(&theirs)?;
                side(&view, &theirs, &base, &genome(&theirs, candidate)?, &rows)?
            }
        };

        let mut pairs = vec![];
        for (i, (case, _)) in cases.iter().enumerate() {
            if let (Some(l), Some(r)) = (&left.answers[i], &right.answers[i]) {
                pairs.push((case.case.as_str(), l.as_slice(), r.as_slice()));
            }
        }
        let missing = |s: &Side| s.answers.iter().filter(|a| a.is_none()).count();
        let (changed, biggest) = changes(&pairs)?;

        let sides = [&left, &right];
        let niches = base.survivor().niches().keys();
        let scopes = std::iter::once(None)
            .chain(niches.map(Some))
            .map(|niche| {
                let of = |s: &Survivor| match niche {
                    None => Some((s.overall().value, s.overall().lines.clone())),
                    Some(n) => s.niches().get(n).map(|s| (s.value, s.lines.clone())),
                };
                let scores = sides.map(|s| s.survivor.as_ref().and_then(of));
                let own = of(base.survivor()).map(|s| s.1).unwrap_or_default();
                let lines = opened
                    .plan
                    .lines()
                    .enumerate()
                    .map(|(i, line)| Line {
                        measure: line.measure.into(),
                        baseline: own[i].candidate,
                        values: [0, 1].map(|s| scores[s].as_ref().map(|s| s.1[i].candidate)),
                    })
                    .collect();
                Scope {
                    niche: niche.cloned(),
                    score: [0, 1].map(|s| scores[s].as_ref().map(|s| s.0)),
                    lines,
                }
            })
            .collect();
        Ok(Diff {
            cases: cases.len(),
            compared: pairs.len(),
            changed,
            missing: [missing(&left), missing(&right)],
            biggest,
            scopes,
            gates: [left.gate, right.gate],
            fuel: [left.fuel, right.fuel],
        })
    }

    pub fn body(&self, template: &impl Template, candidate: Sha256) -> Result<Body> {
        let view = self.view();
        let opened = self.open(template, candidate)?;
        let (basis, raw) = basis_of(
            &view,
            template,
            &opened.plan,
            opened.baseline,
            &opened.accepted,
        )?;
        let name = || row_name(Key(Kind::Candidate, candidate));
        let member = Family {
            view,
            basis: &basis,
            seasons: BTreeMap::new(),
        }
        .member(candidate)?
        .ok_or_else(|| damaged(name()))?;
        let (run, reason, fuel) = grown(&view, &basis, &member.genome)?;
        let trace = trace(&view, &run)?;
        let output = match reason {
            Some(reason) => Err(reason),
            None => Ok(view.get(run.blob)?),
        };
        let (id, sim, settings) = (basis.id, basis.search.sim, basis.search.settings);
        let inputs = basis.search.inputs;
        drop(basis);
        Ok(Body {
            run: id,
            plan: opened.plan,
            baseline: raw,
            genome: member.genome,
            output,
            trace,
            fuel,
            sim,
            settings,
            output_hash: run.blob,
            inputs,
        })
    }

    /// A train case of the body's run and its stored answer, if it has one. None if the run's
    /// train inputs have no such case.
    pub fn case(&self, body: &Body, case: &str) -> Result<Option<(Case, Option<Vec<u8>>)>> {
        let view = self.view();
        let Some((case, row)) = train_cases(&view, body.inputs)?
            .into_iter()
            .find(|(c, _)| c.case == case)
        else {
            return Ok(None);
        };
        let mut stored = None;
        if body.output.is_ok() {
            stored = view
                .meta
                .results(
                    view.blobs,
                    body.output_hash,
                    body.sim,
                    body.settings,
                    &[row],
                )
                .map_err(|e| about(&format!("result of case {}", case.case), e.into()))?
                .pop()
                .flatten()
                .map(|r| r.bytes);
        }
        Ok(Some((case, stored)))
    }
}

/// The leaves of a result by JSON path. An empty object or list is a leaf.
fn leaves(path: String, value: &Value, out: &mut BTreeMap<String, Value>) {
    let key = |name: &str| {
        let plain = !name.is_empty() && !name.contains(['.', '[', '"', ' ']);
        let name = if plain {
            name.to_owned()
        } else {
            Value::from(name).to_string()
        };
        if path.is_empty() {
            name
        } else {
            format!("{path}.{name}")
        }
    };
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (name, value) in map {
                leaves(key(name), value, out);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for (i, value) in items.iter().enumerate() {
                leaves(format!("{path}[{i}]"), value, out);
            }
        }
        leaf => {
            let path = if path.is_empty() { "$".into() } else { path };
            out.insert(path, leaf.clone());
        }
    }
}

/// D-84 item 3. From each case's two canonical answers, count those that differ and size them.
/// Return the five biggest, larger first, then by case id.
pub fn changes(pairs: &[(&str, &[u8], &[u8])]) -> Result<(usize, Vec<Change>)> {
    let flat = |bytes: &[u8]| -> Result<BTreeMap<String, Value>> {
        let mut out = BTreeMap::new();
        leaves(String::new(), &decode(bytes)?, &mut out);
        Ok(out)
    };
    let mut sides = vec![];
    let mut ranges: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for (case, left, right) in pairs {
        let (l, r) = (flat(left)?, flat(right)?);
        for (path, value) in l.iter().chain(&r) {
            if let Some(n) = value.as_f64() {
                let range = ranges.entry(path.clone()).or_insert((n, n));
                *range = (range.0.min(n), range.1.max(n));
            }
        }
        sides.push((*case, left != right, l, r));
    }
    let mut out = vec![];
    for (case, differs, left, right) in sides {
        if !differs {
            continue;
        }
        let mut paths: Vec<_> = left.keys().chain(right.keys()).collect();
        paths.sort();
        paths.dedup();
        let (mut size, mut changed) = (0., vec![]);
        for path in paths {
            let (a, b) = (left.get(path), right.get(path));
            let numbers = a.and_then(Value::as_f64).zip(b.and_then(Value::as_f64));
            let step = match numbers {
                Some((a, b)) if a == b => 0.,
                Some((a, b)) => {
                    let (low, high) = ranges[path];
                    // Halves stay finite for any two numbers.
                    if (high - low).is_finite() {
                        (a - b).abs() / (high - low)
                    } else {
                        (a / 2. - b / 2.).abs() / (high / 2. - low / 2.)
                    }
                }
                None if a == b => 0.,
                None => 1.,
            };
            if step > 0. {
                size += step;
                changed.push((path.clone(), a.cloned(), b.cloned()));
            }
        }
        out.push(Change {
            case: case.into(),
            size,
            leaves: changed,
        });
    }
    let count = out.len();
    out.sort_by(|a, b| b.size.total_cmp(&a.size).then_with(|| a.case.cmp(&b.case)));
    out.truncate(5);
    Ok((count, out))
}
