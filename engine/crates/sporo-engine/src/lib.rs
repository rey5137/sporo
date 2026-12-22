//! Resumable train seasons (R-SEA-01..07, D-74).
//!
//! AC-M1-19. The search cannot name the cap or ask a store for a promotion input without it.
//! Each refused example follows one that compiles without the refused part. The cap's own crate has the
//! example for its import.
//!
//! ```compile_fail,E0432
//! use sporo_promotion_cap::PromotionCap;
//! ```
//! ```
//! use sporo_store_sqlite::claims::Claim;
//! ```
//! ```compile_fail,E0603
//! use sporo_store_sqlite::claims::PromotionCap;
//! ```
//! ```
//! let _ = |store: &sporo_store_sqlite::Sqlite, cap| { let _ = store.fresh_promotion(cap, 0); };
//! ```
//! ```compile_fail,E0061
//! let _ = |store: &sporo_store_sqlite::Sqlite| { let _ = store.fresh_promotion(0); };
//! ```
//! ```
//! let _ = |path: std::path::PathBuf, cap| { let _ = sporo_store_fs::Vault::open(cap, path); };
//! ```
//! ```compile_fail,E0061
//! let _ = |path: std::path::PathBuf| { let _ = sporo_store_fs::Vault::open(path); };
//! ```
use sporo_core::{
    genome::{GeneValue, Genome},
    hash::*,
    input::Case,
    measure::Value,
    plan::Plan,
    season::*,
    store::{
        self, BlobStore, DecisionLog, Fact, JobQueue, Key, Kind, MetaStore, Row, Split, Status,
    },
    streams::{Stream, season_seed, stream_key},
    wire::{canonical, decode, json},
};
use sporo_judge::Survivor;
use sporo_organs::{
    niches::Niches,
    population::{self, Birth, Child},
};
use std::collections::BTreeMap;

mod checks;
pub mod fossil;
mod jobs;
mod measures;
pub use jobs::{Work, plan};

#[derive(Debug, PartialEq)]
pub enum Error {
    Store(store::Error),
    Invalid(String),
    Organ(sporo_organs::Error),
    Baseline(String),
    Infra(String),
    Recording,
    Worker,
    Diverged {
        run: Sha256,
        season: u32,
        case: String,
    },
    Precheck(String),
    Abandoned(Sha256),
    Fossil(fossil::Fault),
}
pub type Result<T> = std::result::Result<T, Error>;
impl From<store::Error> for Error {
    fn from(e: store::Error) -> Self {
        Self::Store(e)
    }
}
impl From<fossil::Fault> for Error {
    fn from(e: fossil::Fault) -> Self {
        Self::Fossil(e)
    }
}
impl From<sporo_organs::Error> for Error {
    fn from(e: sporo_organs::Error) -> Self {
        Self::Organ(e)
    }
}
impl From<String> for Error {
    fn from(e: String) -> Self {
        Self::Invalid(e)
    }
}
impl From<TupleError> for Error {
    fn from(e: TupleError) -> Self {
        Self::Invalid(format!("{e:?}"))
    }
}

/// The part of a compiled plan that a score depends on (D-74 item 8).
fn score_plan(plan: &Value) -> Result<Vec<u8>> {
    let t = &plan["thrive"];
    Ok(canonical(
        &json!({"must":t["must"],"less":t["less"],"more":t["more"],"niches":plan["niches"]}),
    )?)
}

/// Canonical genes, as a genome row stores them. MVP 1 has integer genes only (D-22).
fn genes(genome: &Genome) -> Result<Vec<u8>> {
    let genes = genome
        .genes()
        .iter()
        .map(|(path, v)| {
            let GeneValue::Int(value) = v else {
                unreachable!("integer plan")
            };
            (path, value.to_string())
        })
        .collect::<BTreeMap<_, _>>();
    Ok(canonical(&json!(genes))?)
}
fn read_genes(bytes: &[u8]) -> Result<Genome> {
    let value = decode(bytes)?;
    let entries = value
        .as_object()
        .ok_or(store::Error::Corrupt)?
        .iter()
        .map(|(k, v)| {
            let n = v
                .as_str()
                .and_then(|s| s.parse().ok())
                .ok_or(store::Error::Corrupt)?;
            Ok((k.clone(), GeneValue::Int(n)))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Genome::new(entries).map_err(|_| store::Error::Corrupt)?)
}

fn updated(frozen: &Niches, children: &[Child], scores: &[Option<Survivor>]) -> Result<Niches> {
    Ok(frozen.update(
        children
            .iter()
            .zip(scores)
            .filter_map(|(c, s)| Some((c, s.as_ref()?))),
    )?)
}

pub trait Store: MetaStore + Progress + TrainInputs + DecisionLog {}
impl<T: MetaStore + Progress + TrainInputs + DecisionLog> Store for T {}

/// No organ has senses yet, so every body grows from the empty ones.
const NO_SENSES: &[u8] = b"{}";

pub struct Engine<'a, G, S> {
    pub meta: &'a mut dyn Store,
    pub blobs: &'a mut dyn BlobStore,
    pub queue: &'a mut dyn JobQueue,
    pub grower: &'a G,
    pub simulator: &'a S,
    pub now: i64,
}
pub struct Run<'a> {
    plan: &'a Plan,
    document: Value,
    raw: Value,
    seed: Seed,
    identity: Identity,
    search: Search<'a>,
    id: Sha256,
    cases: Vec<Case>,
    rows: Vec<Sha256>,
    senses: SensesHash,
    score_plan: ScorePlanHash,
    baseline: Sha256,
    /// Shared blobs that the first season needs.
    frame: [Vec<u8>; 4],
}
impl Run<'_> {
    pub fn id(&self) -> Sha256 {
        self.id
    }
    fn candidate(&self, b: &Birth) -> Result<Sha256> {
        Ok(cand_id(season_id(self.id, b.season), &b.niche, b.child)?)
    }
    fn body(&self, genome: GenomeHash) -> BodyHash {
        BodyHash::derive(self.search.template, self.baseline, genome)
    }
    fn names(&self) -> Vec<&str> {
        let names = self.plan.niches().1;
        if names.is_empty() {
            vec![""]
        } else {
            let mut v: Vec<_> = names.iter().map(String::as_str).collect();
            v.sort();
            v
        }
    }
    fn slots(&self, season: Sha256) -> Result<Vec<Sha256>> {
        let mut ids = vec![];
        for name in self.names() {
            for i in 0..self.plan.population() {
                ids.push(cand_id(season, name, i as u32)?)
            }
        }
        Ok(ids)
    }
}

impl<G: Grower, S: Simulator> Engine<'_, G, S> {
    fn read(&self, key: Key) -> Result<Row> {
        Ok(self.meta.read(key, self.now)?)
    }
    fn cached(&self, key: Key) -> Result<Option<Row>> {
        match self.meta.read(key, self.now) {
            Ok(r) => Ok(Some(r)),
            Err(store::Error::Missing) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    fn save(&mut self, fact: Fact, bytes: &[u8], links: &[Key]) -> Result<Key> {
        Ok(self
            .meta
            .save(self.blobs, &fact, bytes, links, None, self.now)?)
    }
    fn put(&mut self, value: Value) -> Result<Sha256> {
        Ok(self.blobs.put(&canonical(&value)?)?)
    }

    /// Identify the run and save its first season unless it already has one.
    pub fn prepare<'a>(
        &mut self,
        plan: &'a Plan,
        baseline: &[u8],
        version: &'a str,
    ) -> Result<Run<'a>> {
        let run = self.identify(plan, baseline, version)?;
        self.begin(&run)?;
        Ok(run)
    }

    /// Derive the run from its inputs and the simulator's identity. Write nothing.
    pub fn identify<'a>(
        &self,
        plan: &'a Plan,
        baseline: &[u8],
        version: &'a str,
    ) -> Result<Run<'a>> {
        let data = decode(plan.bytes())?;
        if data["baseline_hash"] != Sha256::digest(baseline).to_string() {
            return Err(Error::Invalid("baseline hash mismatch".into()));
        }
        let raw = sporo_plan::parse_baseline(baseline)?;
        let mut document = raw.clone();
        sporo_core::wire::encode_large_integers(&mut document);
        let baseline_bytes = canonical(&document)?;
        let hashes = self.meta.train_hashes(self.now)?;
        let mut cases = vec![];
        let mut rows = vec![];
        for hash in &hashes {
            let row = self.read(Key(Kind::Input, hash.0))?;
            let Fact::Input {
                split: Split::Train,
                row_hash,
                ..
            } = row.fact
            else {
                return Err(store::Error::Corrupt.into());
            };
            let (case, _) = Case::parse_row(&mut decode(&self.blobs.get(row_hash)?)?)?;
            cases.push(case);
            rows.push(row_hash);
        }
        let first = &cases.first().ok_or("no train inputs".to_string())?.case;
        self.simulator
            .validate_cases(&cases)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let identity = self
            .simulator
            .identity(&document, first)
            .map_err(|e| Error::Infra(format!("{first}: {e}")))?;
        let input_bytes = InputSetHash::bytes(&hashes);
        let search = Search {
            plan: plan.plan_hash(),
            template: self.grower.template(),
            sim: identity.sim(),
            measures: identity.measures,
            settings: identity.settings(),
            sandbox: self.grower.settings().hash(),
            inputs: InputSetHash(Sha256::digest(&input_bytes)),
            version,
        };
        let id = search.id()?;
        let score_bytes = score_plan(&data)?;
        let senses = NO_SENSES.to_vec();
        let seed = self.grower.seed(plan, &raw)?;
        Ok(Run {
            plan,
            raw,
            document,
            seed,
            identity,
            search,
            id,
            cases,
            rows,
            senses: SensesHash(Sha256::digest(&senses)),
            score_plan: ScorePlanHash(Sha256::digest(&score_bytes)),
            baseline: Sha256::digest(&baseline_bytes),
            frame: [input_bytes, senses, score_bytes, baseline_bytes],
        })
    }

    pub fn begin(&mut self, run: &Run) -> Result<()> {
        let (id, plan) = (run.id, run.plan);
        if self.meta.abandoned(id)? {
            return Err(Error::Abandoned(id));
        }
        if self.finished(run)? {
            return Ok(());
        }
        for number in 0..plan.seasons() {
            let n = number as u32;
            let season = season_id(id, n);
            match self.meta.stage(season) {
                Ok(Stage::Abandoned) => return Err(Error::Abandoned(id)),
                Ok(Stage::Closed) => continue,
                Ok(_) => self.refuse_divergence(id, season, n)?,
                Err(store::Error::Missing) => (),
                Err(err) => return Err(err.into()),
            }
            break;
        }
        let empty = Niches::new(&run.seed.genome, &run.seed.bounds, plan.niches().1)?;
        for bytes in &run.frame {
            self.blobs.put(bytes)?;
        }
        let data = decode(plan.bytes())?;
        let body_plan = BodyPlanHash(
            self.put(json!({"seed":data["seed"],"baseline_hash":data["baseline_hash"]}))?,
        );
        self.save(
            Fact::Plan {
                plan_hash: run.search.plan,
                body_plan_hash: body_plan,
                baseline_document_hash: run.baseline,
                score_plan_hash: run.score_plan,
            },
            plan.bytes(),
            &[],
        )?;
        let (state, bytes) = empty.blob()?;
        self.blobs.put(&bytes)?;
        self.freeze(run, 0, state)
    }

    // Current elites retain the final season even when earlier seasons have been swept.
    fn finished(&self, r: &Run) -> Result<bool> {
        let last = season_id(r.id, (r.plan.seasons() - 1) as u32);
        match self.meta.stage(last) {
            Ok(Stage::Abandoned) => Err(Error::Abandoned(r.id)),
            Ok(stage) => Ok(stage == Stage::Closed),
            Err(store::Error::Missing) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn freeze(&mut self, r: &Run, n: u32, state: StateHash) -> Result<()> {
        let s = r.search;
        let id = season_id(r.id, n);
        if self.cached(Key(Kind::Season, id))?.is_some() {
            return Ok(());
        }
        let data = json!({
            "format": 1, "derivation": 1, "season_no": n,
            "plan_hash": s.plan.0.to_string(), "template_hash": s.template.0.to_string(),
            "sim_id": s.sim.0.to_string(), "measure_id": s.measures.0.to_string(),
            "settings_hash": s.settings.0.to_string(), "sandbox_hash": s.sandbox.0.to_string(),
            "inputset_hash": s.inputs.0.to_string(), "engine_version": s.version
        });
        self.save(
            Fact::Season {
                run_id: r.id,
                season_id: id,
                season_no: n.into(),
                seed: season_seed(r.plan.project_seed(), n).0.to_string(),
                plan_hash: s.plan,
                inputset_hash: s.inputs,
                senses_hash: r.senses,
                organ_state_hash: state,
            },
            &canonical(&data)?,
            &[],
        )?;
        Ok(())
    }
    pub fn best(&self, r: &Run) -> Result<(Sha256, f64)> {
        let id = season_id(r.id, (r.plan.seasons() - 1) as u32);
        let Fact::After { state, .. } = self.read(Key(Kind::After, id))?.fact else {
            return Err(store::Error::Corrupt.into());
        };
        let archives = self.archives(r, state)?;
        let elite = archives
            .proposal()
            .ok_or_else(|| Error::Invalid("no surviving elite".into()))?;
        Ok((r.candidate(elite.birth())?, elite.overall()))
    }

    fn archives(&self, r: &Run, state: StateHash) -> Result<Niches> {
        Ok(Niches::read(
            &self.blobs.get(state.0)?,
            &r.seed.genome,
            &r.seed.bounds,
            r.plan.niches().1,
        )?)
    }
    fn children(&self, r: &Run, n: u32, frozen: &Niches) -> Result<Vec<Child>> {
        let seed = season_seed(r.plan.project_seed(), n);
        Ok(population::births(
            r.plan,
            frozen,
            n,
            seed,
            |purpose, name, child| {
                Stream::new(stream_key(seed, purpose, name, child).expect("validated niche"))
            },
        )?)
    }
    fn birth(&mut self, r: &Run, n: u32, frozen: &Niches) -> Result<()> {
        for child in self.children(r, n, frozen)? {
            let b = child.birth;
            let genome = child.genome.hash();
            let body = r.body(genome);
            let bytes = genes(&child.genome)?;
            self.save(
                Fact::Genome {
                    genome_hash: genome,
                    genes: String::from_utf8(bytes.clone()).expect("JSON"),
                },
                &bytes,
                &[],
            )?;
            self.blobs
                .put(&BodyHash::bytes(r.search.template, r.baseline, genome))?;
            let mut parents = vec![];
            for hash in b.parents.iter() {
                parents.push(if b.kind == population::Kind::Fresh {
                    cand_id(season_id(r.id, 0), &b.niche, 0)?
                } else {
                    let elite = frozen
                        .archive(&b.niche)
                        .and_then(|a| a.values().find(|e| e.genome().hash() == *hash))
                        .ok_or(store::Error::Corrupt)?;
                    r.candidate(elite.birth())?
                });
            }
            self.save(
                Fact::Candidate {
                    cand_id: r.candidate(&b)?,
                    genome_hash: genome,
                    body_hash: body,
                    season: season_id(r.id, n),
                    niche: b.niche,
                    parent_ids: parents,
                },
                &bytes,
                &[],
            )?;
        }
        Ok(())
    }
    fn publish(&mut self, key: Key, from: Status, to: Status) -> Result<()> {
        match self.meta.status(self.blobs, key, from, to, self.now) {
            Err(store::Error::InvalidTransition)
                if matches!(self.read(key)?.status, Status::Current | Status::Retired) =>
            {
                Ok(())
            }
            result => Ok(result?),
        }
    }
    fn observe(
        &mut self,
        r: &Run,
        n: u32,
        frozen: &Niches,
        children: &[Child],
        scores: &[Option<Survivor>],
    ) -> Result<()> {
        let updated = updated(frozen, children, scores)?;
        let season = season_id(r.id, n);
        let (state, bytes) = updated.blob()?;
        let after = self.save(Fact::After { season, state }, &bytes, &[])?;
        let baseline = self.judged(r, r.seed.genome.hash())?;
        for name in r.names() {
            let mut members = updated.archive(name).unwrap().values().collect::<Vec<_>>();
            members.sort_by(|a, b| a.rank().best_first(&b.rank()));
            for (rank, elite) in members.into_iter().enumerate() {
                let cand_id = r.candidate(elite.birth())?;
                let id = elite_id(season, name, cand_id)?;
                let mut links = self.judged(r, elite.genome().hash())?;
                links.extend(&baseline);
                links.push(after);
                let key = self.save(
                    Fact::Elite {
                        elite_id: id,
                        niche: name.into(),
                        season,
                        rank: rank as i64,
                        cand_id,
                    },
                    &bytes,
                    &links,
                )?;
                self.publish(key, Status::Saved, Status::Current)?;
            }
        }
        if n > 0 {
            let prev = season_id(r.id, n - 1);
            for name in r.names() {
                for elite in frozen.archive(name).unwrap().values() {
                    let id = elite_id(prev, name, r.candidate(elite.birth())?)?;
                    self.publish(Key(Kind::Elite, id), Status::Current, Status::Retired)?;
                }
            }
        }
        Ok(())
    }
}
