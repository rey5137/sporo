//! Build a run's fossil before its promotion test, and check one from its parts (R-M1-07, D-80 to D-82).
//!
//! `sporo run` and `sporo fossil check` share [`check`]. It starts no simulator, measure or judge
//! runner and writes nothing. Every hash comes from the fossil's own pins.
use super::*;
use jobs::{gate, rejudge, rejudge_baseline, run_set};
use sporo_core::{
    decimal::Seed as Decimal,
    fossil::{
        Birth as Record, BlobHashes, Direction, Draft, FOSSIL_LIMIT, Fossil, Guarantee, Head,
        Judge, Line, Promotion, Role, Runtime, Sandbox, Scope, Score, Simulator as Owner, Train,
        printable,
    },
    plan,
    promotion::Tested,
};
use std::fmt;

/// The first difference a check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A pin above the engine's own limit, or a judge this engine does not have.
    Limit(String),
    /// The store lacks a blob or row, or it is damaged.
    Missing(String),
    /// A derived hash, a readable copy, a gain or a score is another one.
    Differs(String),
    /// The winner did not grow, or grew other numbers.
    Output(String),
}
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Limit(e) | Self::Missing(e) | Self::Differs(e) | Self::Output(e)) = self;
        f.write_str(&printable(e))
    }
}
type Checked<T> = std::result::Result<T, Fault>;

fn differs<T>(what: impl Into<String>) -> Checked<T> {
    Err(Fault::Differs(what.into()))
}
fn same<T: PartialEq + fmt::Display>(name: &str, written: T, derived: T) -> Checked<()> {
    if written == derived {
        Ok(())
    } else {
        differs(format!(
            "{name} is {written}, but its source gives {derived}"
        ))
    }
}

/// The parts in role order.
pub type Blobs = [Vec<u8>; Role::ALL.len()];

/// Where the parts come from. Only a store also has the recordings behind the scores.
#[derive(Clone, Copy)]
pub enum Source<'a> {
    Bundle(&'a [&'a [u8]]),
    Store {
        meta: &'a dyn MetaStore,
        blobs: &'a dyn BlobStore,
        now: i64,
    },
}

fn missing(name: impl fmt::Display, error: store::Error) -> Fault {
    Fault::Missing(match error {
        store::Error::Missing => format!("the store has no {name}"),
        store::Error::Corrupt => format!("the store has a damaged {name}"),
        other => format!("the store cannot read {name}: {other:?}"),
    })
}

impl Source<'_> {
    fn load(&self, draft: &Draft) -> Checked<Blobs> {
        let mut parts = Blobs::default();
        for (i, (role, hash)) in draft.blobs.iter().enumerate() {
            let name = format!("blob {} {hash}", role.name());
            parts[i] = match self {
                Self::Bundle(files) => files
                    .get(i)
                    .ok_or_else(|| Fault::Differs(format!("no {name}")))?
                    .to_vec(),
                Self::Store { blobs, .. } => blobs.get(hash).map_err(|e| missing(name, e))?,
            };
            same(
                &format!("blob {}", role.name()),
                hash,
                Sha256::digest(&parts[i]),
            )?;
        }
        Ok(parts)
    }
}

/// The hashes the file alone determines, and its limits.
fn check_ids(d: &Draft, promotion: Option<&Promotion>, limits: SandboxSettings) -> Checked<()> {
    let invalid = |e: TupleError| Fault::Differs(format!("a name is not hashable: {e:?}"));
    // A draft that is too large must stop before the test. A complete fossil has been read already.
    if promotion.is_none() && !Fossil::fits(d, sporo_judge::TEST) {
        return Err(Fault::Limit(format!(
            "the fossil is over {FOSSIL_LIMIT} bytes"
        )));
    }
    if d.judge.version != sporo_judge::VERSION {
        return Err(Fault::Limit(format!(
            "judge version {}, this engine has {}",
            d.judge.version,
            sporo_judge::VERSION
        )));
    }
    let pins = d.sandbox.pins();
    for (name, pin, limit) in [
        ("fuel", pins.fuel, limits.fuel),
        (
            "memory_pages",
            pins.memory_pages.into(),
            limits.memory_pages.into(),
        ),
        (
            "table_elements",
            pins.max_table_elements.into(),
            limits.max_table_elements.into(),
        ),
    ] {
        if pin > limit {
            return Err(Fault::Limit(format!(
                "{name} {pin} is above this engine's limit {limit}"
            )));
        }
    }
    let settings = pins.hash_on(&d.sandbox.runtime_version).map_err(invalid)?;
    same("sandbox settings", d.sandbox.settings.0, settings.0)?;
    let (head, birth) = (&d.head, &d.birth);
    let seed = season_seed(birth.project_seed.0, birth.season).0;
    same("season_seed", birth.season_seed, seed)?;
    let run = Search {
        plan: head.plan,
        template: head.template,
        sim: d.simulator.sim_id,
        measures: d.judge.measure_id,
        settings: d.simulator.settings,
        sandbox: settings,
        inputs: d.train.inputs,
        version: &head.engine,
    };
    let run = run.id().map_err(invalid)?;
    same("run", head.run, run)?;
    let season = season_id(run, birth.season);
    let candidate = cand_id(season, &birth.niche, birth.child).map_err(invalid)?;
    same("candidate", head.candidate, candidate)?;
    // The archive admits only these lineages. A fresh child's parent is its niche's baseline child.
    use sporo_core::fossil::Kind::{Baseline, Bred, Fresh};
    let first = (birth.season, birth.child) == (0, 0);
    let ancestor = cand_id(season_id(run, 0), &birth.niche, 0).map_err(invalid)?;
    let lineage = match birth.kind {
        Baseline => first && birth.parents.is_empty(),
        Fresh => !first && birth.parents == [ancestor],
        Bred => birth.season > 0 && birth.parents.len() == 2,
    };
    if !lineage {
        return differs(format!(
            "season, child and parents do not fit kind {}",
            birth.kind.name()
        ));
    }
    let Some(p) = promotion else { return Ok(()) };
    let settings = p.rule.hash(d.judge.version);
    same("promotion settings", p.settings.0, settings.0)?;
    let key = TestKey::derive(run, candidate, p.inputs, settings);
    same("promotion test", p.test.0, key.0)?;
    if p.lower > p.rule.minimum_gain && p.units >= p.rule.units_total {
        Ok(())
    } else {
        differs("the promotion numbers do not give a pass")
    }
}

/// What the blobs alone prove, before anything in them runs.
struct Proven {
    plan: Plan,
    document: Value,
    genome: Genome,
}

fn part(blobs: &Blobs, role: Role) -> &[u8] {
    &blobs[role as usize]
}
fn json_part(blobs: &Blobs, role: Role) -> Checked<Value> {
    let bytes = part(blobs, role);
    decode(bytes)
        .ok()
        .filter(|v| canonical(v).is_ok_and(|again| again == bytes))
        .ok_or_else(|| Fault::Differs(format!("blob {} is not canonical", role.name())))
}
fn copy(name: &str, written: &str, source: &Value) -> Checked<()> {
    same(name, written, source.as_str().unwrap_or("not a string"))
}

/// The name and the settings hash in a D-66 preimage.
fn simulator_id(bytes: &[u8]) -> Option<(&str, SettingsHash)> {
    let mut rest = bytes.strip_prefix(b"sporo/simid/v1\0")?;
    let mut name = || {
        let (&size, tail) = rest.split_first()?;
        let (name, tail) = tail.split_at_checked(size.into())?;
        rest = tail;
        std::str::from_utf8(name).ok()
    };
    let (name, _version) = (name()?, name()?);
    let (_files, settings) = rest.split_at_checked(32)?;
    Some((name, SettingsHash(Sha256(settings.try_into().ok()?))))
}

fn prove(d: &Draft, blobs: &Blobs) -> Checked<Proven> {
    let bytes = part(blobs, Role::Plan);
    let plan = Plan::read(bytes)
        .ok()
        .filter(|plan| plan.bytes() == bytes)
        .ok_or_else(|| Fault::Differs("blob plan is no canonical plan".into()))?;
    same("plan", d.head.plan.0, plan.plan_hash().0)?;
    let score = score_plan(&json_part(blobs, Role::Plan)?)
        .map_err(|_| Fault::Differs("blob plan has no score plan".into()))?;
    same("score_plan", d.judge.score_plan.0, Sha256::digest(&score))?;
    same("project_seed", d.birth.project_seed.0, plan.project_seed())?;
    same(
        "simulator name",
        d.simulator.name.as_str(),
        plan.simulator(),
    )?;
    let niches = plan.niches().1;
    let niche = if niches.is_empty() {
        d.birth.niche.is_empty()
    } else {
        niches.contains(&d.birth.niche)
    };
    if !niche
        || u64::from(d.birth.season) >= plan.seasons()
        || u64::from(d.birth.child) >= plan.population()
    {
        return differs("the plan has no such niche, season or child");
    }

    let document = json_part(blobs, Role::Baseline)?;
    let genome = read_genes(part(blobs, Role::Genome))
        .ok()
        .filter(|g| genes(g).is_ok_and(|again| again == part(blobs, Role::Genome)))
        .ok_or_else(|| Fault::Differs("blob genome holds no canonical genes".into()))?;
    same("genome", d.head.genome.0, genome.hash().0)?;

    let manifest = json_part(blobs, Role::TemplateManifest)?;
    let hash = |role| d.blobs.get(role);
    let template =
        TemplateHash::derive(hash(Role::TemplateManifest), hash(Role::TemplateComponent));
    same("template", d.head.template.0, template.0)?;
    copy("toolchain", &d.sandbox.toolchain, &manifest["toolchain"])?;
    copy("world", &d.sandbox.world, &manifest["world"])?;
    let pin = format!("={}", d.sandbox.runtime_version);
    copy("runtime_version", &pin, &manifest["wasmtime"])?;
    // The check grows the winner without senses, as every run does so far.
    same("senses", d.head.senses.0, Sha256::digest(NO_SENSES))?;
    let body = BodyHash::derive(template, hash(Role::Baseline), genome.hash());
    same("body", d.head.body.0, body.0)?;

    same("sim_id", d.simulator.sim_id.0, hash(Role::Simulator))?;
    let settings = hash(Role::SimulatorSettings);
    same("simulator settings", d.simulator.settings.0, settings)?;
    let (name, inner) = simulator_id(part(blobs, Role::Simulator))
        .ok_or_else(|| Fault::Differs("blob simulator is no SimId preimage".into()))?;
    same("simulator name", d.simulator.name.as_str(), name)?;
    same("simulator settings", d.simulator.settings.0, inner.0)?;
    let owner = json_part(blobs, Role::SimulatorSettings)?;
    for (key, written) in [
        ("language", &d.simulator.language),
        ("language_version", &d.simulator.language_version),
        ("sdk_version", &d.simulator.sdk_version),
    ] {
        copy(key, written, &owner[key])?;
    }
    Ok(Proven {
        plan,
        document,
        genome,
    })
}

/// The score block for the judge's own numbers: overall first, then the niches in byte order.
fn table<'a>(plan: &Plan, scores: impl IntoIterator<Item = &'a sporo_judge::Score>) -> Vec<Score> {
    let names = std::iter::once(None).chain(plan.niches().1.iter().cloned().map(Some));
    names
        .zip(scores)
        .map(|(niche, score)| Score {
            niche,
            score: score.value,
            lines: plan
                .lines()
                .zip(&score.lines)
                .map(|(line, n)| Line {
                    measure: line.measure.into(),
                    scope: if line.niche { Scope::Niche } else { Scope::All },
                    direction: match line.direction {
                        plan::Direction::Less => Direction::Less,
                        plan::Direction::More => Direction::More,
                    },
                    baseline: n.baseline,
                    candidate: n.candidate,
                    gain: n.gain,
                })
                .collect(),
        })
        .collect()
}

/// Compare exact bits, so a zero keeps its sign.
fn compare(written: &[Score], derived: &[Score]) -> Checked<()> {
    let number = |name: String, a: f64, b: f64| {
        if a.to_bits() == b.to_bits() {
            Ok(())
        } else {
            differs(format!("{name} is {a:?}, but its source gives {b:?}"))
        }
    };
    if written.len() != derived.len() {
        return differs("the train scores do not match the plan's niches");
    }
    for (a, b) in written.iter().zip(derived) {
        let name = b.niche.as_deref().unwrap_or("overall");
        let shape = |s: &Score| {
            let lines = s.lines.iter();
            lines
                .map(|l| (l.measure.clone(), l.scope, l.direction))
                .collect::<Vec<_>>()
        };
        if a.niche != b.niche || shape(a) != shape(b) {
            return differs(format!("the {name} score lines do not match the plan"));
        }
        for (x, y) in a.lines.iter().zip(&b.lines) {
            let of = |what| format!("{name} {} {what}", x.measure);
            number(of("baseline"), x.baseline, y.baseline)?;
            number(of("candidate"), x.candidate, y.candidate)?;
            number(of("gain"), x.gain, y.gain)?;
        }
        number(format!("{name} score"), a.score, b.score)?;
    }
    Ok(())
}

/// Compute the gains and scores again from the raw values in the file.
fn recompute(d: &Draft, plan: &Plan) -> Checked<()> {
    let scores = &d.train.scores;
    let pairs: Vec<Vec<_>> = scores
        .iter()
        .map(|s| s.lines.iter().map(|l| (l.baseline, l.candidate)).collect())
        .collect();
    let derived = sporo_judge::rescore(plan, &pairs)
        .ok_or_else(|| Fault::Differs("the train measures give no score for this plan".into()))?;
    compare(scores, &table(plan, &derived))?;
    // A line over all units is measured once and holds the same values in every entry.
    for (i, line) in plan.lines().enumerate().filter(|(_, line)| !line.niche) {
        let bits = |row: &Vec<(f64, f64)>| (row[i].0.to_bits(), row[i].1.to_bits());
        if pairs.iter().any(|row| bits(row) != bits(&pairs[0])) {
            return differs(format!("{} differs between score entries", line.measure));
        }
    }
    Ok(())
}

/// Judge the saved recordings again. The run and score rows are found by the fossil's own hashes.
fn judge_again(
    d: &Draft,
    p: &Proven,
    baseline: &Genome,
    (meta, blobs, now): (&dyn MetaStore, &dyn BlobStore, i64),
) -> Checked<Vec<Score>> {
    let read = |name: &str, key: Key| {
        let name = format!("{name} {}", key.1);
        meta.read(key, now).map_err(|e| missing(name, e))
    };
    let output = |name: &str, genome: GenomeHash| {
        let body = BodyHash::derive(d.head.template, d.blobs.get(Role::Baseline), genome);
        let (sandbox, version) = (d.sandbox.settings, &d.sandbox.runtime_version);
        let key = RunKey::derive(sandbox, version, body, no_input(), d.head.senses)
            .map_err(|e| Fault::Differs(format!("runtime_version: {e:?}")))?;
        let row = read(name, Key(Kind::Run, key.0))?;
        match &row.fact {
            Fact::Run { result_kind, .. } if result_kind == "ok" => Ok(row.blob),
            _ => differs(format!("{name} {} has no output", key.0)),
        }
    };
    let first = output("baseline body run", baseline.hash())?;
    let winner = output("body run", p.genome.hash())?;
    same("output of the body run", d.blobs.get(Role::Output), winner)?;
    let recording = |name: &str, output: Sha256| {
        let owner = &d.simulator;
        let set = run_set(first, output, d.train.inputs, owner.sim_id, owner.settings)
            .map_err(|_| Fault::Differs("no run set".into()))?;
        let judge = &d.judge;
        let set = Sha256::digest(&set);
        let key = score_key(set, judge.measure_id, judge.score_plan, judge.version);
        let row = read(name, Key(Kind::Score, key.0))?;
        let gate = gate(&row).map_err(|_| Fault::Missing(format!("damaged {name} {}", key.0)))?;
        let bytes = blobs
            .get(row.blob)
            .map_err(|e| missing(format!("recording {}", row.blob), e))?;
        Ok((bytes, gate))
    };
    let replay = |e: Error| Fault::Differs(format!("the recorded measures do not replay: {e:?}"));
    let (bytes, _) = recording("baseline score", first)?;
    let base = rejudge_baseline(&p.plan, &p.document, baseline, &bytes).map_err(replay)?;
    let (bytes, gate) = recording("score", winner)?;
    let survivor = rejudge(&base, &p.genome, &bytes, gate)
        .map_err(replay)?
        .ok_or_else(|| Fault::Differs("the store has no surviving score".into()))?;
    let all = std::iter::once(survivor.overall()).chain(survivor.niches().values());
    Ok(table(&p.plan, all))
}

/// The parents are in no hash, so only the candidate's own row can prove them.
fn same_candidate(d: &Draft, meta: &dyn MetaStore, now: i64) -> Checked<()> {
    let (head, birth) = (&d.head, &d.birth);
    let written = Fact::Candidate {
        cand_id: head.candidate,
        genome_hash: head.genome,
        body_hash: head.body,
        season: season_id(head.run, birth.season),
        niche: birth.niche.clone(),
        parent_ids: birth.parents.clone(),
    };
    let row = meta
        .read(written.key(), now)
        .map_err(|e| missing(format!("candidate {}", head.candidate), e))?;
    if row.fact != written {
        return differs("the birth is not the one in the store's candidate row");
    }
    Ok(())
}

/// Everything RFC 0003 §5 asks for after the file has been read. `load` gets the template only after
/// its hash and pins are proven. Return the parts, so an export needs no second read.
pub fn check<G: Grower>(
    d: &Draft,
    promotion: Option<&Promotion>,
    source: Source,
    limits: SandboxSettings,
    load: impl FnOnce(&Draft, &Blobs) -> std::result::Result<G, String>,
) -> Checked<Blobs> {
    check_ids(d, promotion, limits)?;
    let blobs = source.load(d)?;
    let proven = prove(d, &blobs)?;
    recompute(d, &proven.plan)?;
    let grower = load(d, &blobs).map_err(|e| Fault::Output(format!("template: {e}")))?;
    let input = |e: String| Fault::Output(format!("baseline: {e}"));
    let raw = grower.restore(&proven.document).map_err(input)?;
    let seed = grower.seed(&proven.plan, &raw).map_err(input)?.genome;
    if changes(&seed, &proven.genome).as_ref() != Some(&d.changes) {
        return differs("[changes] is not the difference between the baseline and the genome");
    }
    if let Source::Store { meta, blobs, now } = source {
        let judged = judge_again(d, &proven, &seed, (meta, blobs, now))?;
        compare(&d.train.scores, &judged)?;
        same_candidate(d, meta, now)?;
    }
    let growth = grower
        .grow(&proven.plan, &raw, &proven.genome)
        .map_err(|e| Fault::Output(format!("the winner did not grow: {e:?}")))?;
    let output = growth
        .output
        .map_err(|e| Fault::Output(format!("the winner did not grow: {e}")))?;
    if output != part(&blobs, Role::Output) {
        return Err(Fault::Output(format!(
            "the winner grew output {}, not {}",
            Sha256::digest(&output),
            d.blobs.get(Role::Output)
        )));
    }
    Ok(blobs)
}

/// None if the paths differ. MVP 1 has integer genes only (D-22).
fn changes(baseline: &Genome, winner: &Genome) -> Option<BTreeMap<String, (i64, i64)>> {
    if !baseline.genes().keys().eq(winner.genes().keys()) {
        return None;
    }
    let pairs = baseline.genes().iter().zip(winner.genes().values());
    pairs
        .filter(|((_, a), b)| a != b)
        .map(|((path, a), b)| match (a, b) {
            (GeneValue::Int(a), GeneValue::Int(b)) => Some((path.clone(), (*a, *b))),
            _ => None,
        })
        .collect()
}

/// A checked draft and the rows its fossil will keep (R-STO-04).
#[derive(Debug)]
pub struct Prepared {
    pub draft: Draft,
    links: Vec<Key>,
}

impl Prepared {
    /// Add the passed test and read the bytes back through the ordinary reader.
    pub fn seal(&self, tested: &Tested, limits: SandboxSettings) -> Checked<Fossil> {
        let fossil = Fossil::seal(self.draft.clone(), tested, sporo_judge::TEST)
            .ok_or_else(|| Fault::Differs("the promotion test did not pass".into()))?;
        check_ids(&fossil.draft, Some(&fossil.promotion), limits)?;
        let read = Fossil::read(&fossil.bytes()).map_err(|e| Fault::Differs(e.to_string()))?;
        if read != fossil {
            return differs("the written fossil does not read back");
        }
        Ok(fossil)
    }
}

impl<G: Grower, S: Simulator> Engine<'_, G, S> {
    /// Build the fossil of the run's best candidate without its promotion, and check it from the
    /// store. The template's manifest and component are the only blobs a run has not saved.
    pub fn prepare_fossil<T: Grower>(
        &mut self,
        r: &Run,
        [manifest, component]: [&[u8]; 2],
        limits: SandboxSettings,
        load: impl FnOnce(&Draft, &Blobs) -> std::result::Result<T, String>,
    ) -> Result<Prepared> {
        for bytes in [manifest, component] {
            self.blobs.put(bytes)?;
        }
        let last = season_id(r.id, (r.plan.seasons() - 1) as u32);
        let Fact::After { state, .. } = self.read(Key(Kind::After, last))?.fact else {
            return Err(store::Error::Corrupt.into());
        };
        let archives = self.archives(r, state)?;
        let elite = archives
            .proposal()
            .ok_or_else(|| Error::Invalid("no surviving elite".into()))?;
        let draft = self.draft(r, elite, manifest, Sha256::digest(component))?;
        let stored = &draft.train.scores;
        let own = stored
            .iter()
            .find(|s| s.niche.as_ref() == Some(&elite.birth().niche));
        for (score, elite) in [
            (&stored[0], elite.overall()),
            (own.unwrap_or(&stored[0]), elite.rank().score),
        ] {
            if score.score.to_bits() != elite.to_bits() {
                return Err(Fault::Differs(format!(
                    "the elite has score {elite:?}, its recording gives {:?}",
                    score.score
                ))
                .into());
            }
        }
        check(&draft, None, self.source(), limits, load)?;
        let links = self.history(r)?;
        Ok(Prepared { draft, links })
    }

    fn source(&self) -> Source<'_> {
        Source::Store {
            meta: &*self.meta,
            blobs: &*self.blobs,
            now: self.now,
        }
    }

    fn draft(
        &self,
        r: &Run,
        elite: &sporo_organs::niches::Elite,
        manifest: &[u8],
        component: Sha256,
    ) -> Result<Draft> {
        let (birth, genome, s) = (elite.birth(), elite.genome(), &r.search);
        let candidate = r.candidate(birth)?;
        let row = self.read(Key(Kind::Candidate, candidate))?;
        let Fact::Candidate { parent_ids, .. } = &row.fact else {
            return Err(store::Error::Corrupt.into());
        };
        let pins = self.grower.settings();
        let template = decode(manifest)?;
        let owner = decode(&r.identity.settings)?;
        let text = |v: &Value, key: &str| -> Result<String> {
            let value = v[key].as_str();
            Ok(value.ok_or_else(|| format!("no {key}"))?.to_owned())
        };
        let mut draft = Draft {
            head: Head {
                engine: s.version.into(),
                run: r.id,
                candidate,
                plan: s.plan,
                template: s.template,
                genome: genome.hash(),
                body: r.body(genome.hash()),
                senses: r.senses,
            },
            birth: Record {
                project_seed: Decimal(r.plan.project_seed()),
                season: birth.season,
                season_seed: birth.seed.0,
                niche: birth.niche.clone(),
                child: birth.child,
                kind: match birth.kind {
                    population::Kind::Baseline => sporo_core::fossil::Kind::Baseline,
                    population::Kind::Fresh => sporo_core::fossil::Kind::Fresh,
                    population::Kind::Bred => sporo_core::fossil::Kind::Bred,
                },
                parents: parent_ids.clone(),
            },
            simulator: Owner {
                name: r.plan.simulator().into(),
                sim_id: s.sim,
                settings: s.settings,
                language: text(&owner, "language")?,
                language_version: text(&owner, "language_version")?,
                sdk_version: text(&owner, "sdk_version")?,
                guarantee: Guarantee::Checked,
            },
            sandbox: Sandbox {
                settings: s.sandbox,
                runtime: Runtime::Wasmtime,
                runtime_version: SandboxSettings::VERSION.into(),
                toolchain: text(&template, "toolchain")?,
                world: text(&template, "world")?,
                fuel: Decimal(pins.fuel),
                memory_pages: pins.memory_pages,
                table_elements: pins.max_table_elements,
            },
            judge: Judge {
                version: sporo_judge::VERSION,
                measure_id: s.measures,
                score_plan: r.score_plan,
            },
            train: Train {
                inputs: s.inputs,
                scores: vec![],
            },
            changes: changes(&r.seed.genome, genome).ok_or(store::Error::Corrupt)?,
            blobs: BlobHashes([
                Sha256::digest(r.plan.bytes()),
                r.baseline,
                row.blob,
                Sha256::digest(manifest),
                component,
                s.sim.0,
                s.settings.0,
                self.grown(r, genome.hash())?.blob,
            ]),
        };
        let proven = Proven {
            plan: r.plan.clone(),
            document: r.document.clone(),
            genome: genome.clone(),
        };
        let store = (&*self.meta as &dyn MetaStore, &*self.blobs, self.now);
        draft.train.scores = judge_again(&draft, &proven, &r.seed.genome, store)?;
        Ok(draft)
    }

    /// Every season with its state, and each body run and score of its children (D-82 item 3).
    /// The scores reach the train results and their cases.
    fn history(&self, r: &Run) -> Result<Vec<Key>> {
        let mut links = std::collections::BTreeSet::new();
        for n in 0..r.plan.seasons() as u32 {
            let season = season_id(r.id, n);
            links.extend([Key(Kind::Season, season), Key(Kind::After, season)]);
            for child in self.children(r, n, &self.frozen(r, n)?)? {
                links.extend(self.judged(r, child.genome.hash())?);
            }
        }
        Ok(links.into_iter().collect())
    }

    fn frozen(&self, r: &Run, n: u32) -> Result<sporo_organs::niches::Niches> {
        match self.read(Key(Kind::Season, season_id(r.id, n)))?.fact {
            Fact::Season {
                organ_state_hash, ..
            } => self.archives(r, organ_state_hash),
            _ => Err(store::Error::Corrupt.into()),
        }
    }

    /// The state after a season, bred and judged again from the store alone (R-DET-14).
    pub fn replay_season(&self, r: &Run, n: u32) -> Result<StateHash> {
        let frozen = self.frozen(r, n)?;
        let children = self.children(r, n, &frozen)?;
        let scores = self.replay(r, &children)?;
        Ok(updated(&frozen, &children, &scores)?.blob()?.0)
    }

    /// Insert the row of a fossil whose file is a blob already. A repeat never moves its status back.
    pub fn propose(&mut self, p: &Prepared, fossil: &Fossil, file: Sha256) -> Result<()> {
        let fact = Fact::Fossil {
            fossil_id: fossil.id(),
            cand_id: fossil.draft.head.candidate,
            engine_signature: String::new(),
            blobs: fossil.draft.blobs.0.to_vec(),
        };
        Ok(self
            .meta
            .propose(self.blobs, &fact, file, &p.links, self.now)?)
    }
}
