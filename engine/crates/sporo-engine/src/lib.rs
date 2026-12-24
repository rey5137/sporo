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
    niches::{Elite, Niches},
    population::{self, Birth, Child},
};
use std::collections::BTreeMap;

mod checks;
pub mod fossil;
pub mod inspect;
mod jobs;
mod measures;
pub mod replay;
mod view;
pub use jobs::{Work, plan};
use view::{Basis, View};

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
    /// The setup states another case count than the train set has.
    Cases {
        stated: i64,
        stored: usize,
    },
    Abandoned(Sha256),
    Fossil(fossil::Fault),
    /// A season replays only on the engine version that ran it (R-DET-14).
    EngineVersion {
        stored: String,
        running: String,
    },
    /// Only a closed season has a result to compare.
    Unfinished {
        season: Sha256,
        stage: Stage,
    },
    /// The season's log holds a decision that this engine cannot interpret.
    UnknownDecision {
        season: Sha256,
        kind: String,
    },
    Replay(fossil::Fault),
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

/// D-98. A train set of another size than the setup states is refused (R-LANG-04).
pub fn check_count(plan: &Plan, stored: usize) -> Result<()> {
    let stated = plan.cases_per_season();
    if usize::try_from(stated) != Ok(stored) {
        return Err(Error::Cases { stated, stored });
    }
    Ok(())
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

/// What a stored season can be read from.
pub trait Records: MetaStore + Progress + DecisionLog {}
impl<T: MetaStore + Progress + DecisionLog> Records for T {}
pub trait Store: Records + TrainInputs {}
impl<T: Records + TrainInputs> Store for T {}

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
    basis: Basis<'a>,
    raw: Value,
    identity: Identity,
    cases: Vec<Case>,
    rows: Vec<Sha256>,
    /// Shared blobs that the first season needs.
    frame: [Vec<u8>; 4],
}
impl<'a> std::ops::Deref for Run<'a> {
    type Target = Basis<'a>;
    fn deref(&self) -> &Basis<'a> {
        &self.basis
    }
}
impl Run<'_> {
    pub fn id(&self) -> Sha256 {
        self.id
    }
}

impl<G: Grower, S: Simulator> Engine<'_, G, S> {
    fn view(&self) -> View<'_> {
        View {
            meta: &*self.meta,
            blobs: &*self.blobs,
            now: self.now,
            named: false,
        }
    }
    fn read(&self, key: Key) -> Result<Row> {
        self.view().read(key)
    }
    fn cached(&self, key: Key) -> Result<Option<Row>> {
        self.view().cached(key)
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
        check_count(plan, cases.len())?;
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
            basis: Basis {
                plan,
                document,
                seed,
                search,
                id,
                senses: SensesHash(Sha256::digest(&senses)),
                score_plan: ScorePlanHash(Sha256::digest(&score_bytes)),
                baseline: Sha256::digest(&baseline_bytes),
            },
            raw,
            identity,
            cases,
            rows,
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
        let (fact, body_plan) = run.plan_row()?;
        self.blobs.put(&body_plan)?;
        self.save(fact, plan.bytes(), &[])?;
        let (state, bytes) = empty.blob()?;
        self.blobs.put(&bytes)?;
        self.freeze(run, 0, state)
    }

    // Current elites retain the final season even when earlier seasons have been swept.
    fn finished(&self, r: &Run) -> Result<bool> {
        match self.meta.stage(r.last_season()) {
            Ok(Stage::Abandoned) => Err(Error::Abandoned(r.id)),
            Ok(stage) => Ok(stage == Stage::Closed),
            Err(store::Error::Missing) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn freeze(&mut self, r: &Run, n: u32, state: StateHash) -> Result<()> {
        if self
            .cached(Key(Kind::Season, season_id(r.id, n)))?
            .is_some()
        {
            return Ok(());
        }
        let (fact, bytes) = r.season(n, state)?;
        self.save(fact, &bytes, &[])?;
        Ok(())
    }
    /// The archives after the last season.
    fn final_archives(&self, r: &Run) -> Result<Niches> {
        let key = Key(Kind::After, r.last_season());
        let Fact::After { state, .. } = self.read(key)?.fact else {
            return Err(store::Error::Corrupt.into());
        };
        self.view().archives(r, state)
    }
    pub fn best(&self, r: &Run) -> Result<(Sha256, f64)> {
        let archives = self.final_archives(r)?;
        let elite = archives
            .proposal()
            .ok_or_else(|| Error::Invalid("no surviving elite".into()))?;
        Ok((r.candidate(elite.birth())?, elite.overall()))
    }

    fn birth(&mut self, r: &Run, n: u32, frozen: &Niches) -> Result<()> {
        for child in r.children(n, frozen)? {
            let genome = child.genome.hash();
            let ([fact, row], bytes) = r.born(&child, frozen)?;
            self.save(row, &bytes, &[])?;
            self.blobs
                .put(&BodyHash::bytes(r.search.template, r.baseline, genome))?;
            self.save(fact, &bytes, &[])?;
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
        let baseline = self.view().judged(r, r.seed.genome.hash())?;
        for (fact, elite) in r.elites(n, &updated)? {
            let mut links = self.view().judged(r, elite.genome().hash())?;
            links.extend(&baseline);
            links.push(after);
            let key = self.save(fact, &bytes, &links)?;
            self.publish(key, Status::Saved, Status::Current)?;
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
