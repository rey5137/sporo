//! Season identities, transitions and execution ports (D-74).
use crate::{
    genome::Genome,
    hash::{Field::*, *},
    input::{Case, Unit},
    measure::{MeasureSet, Value},
    plan::Plan,
    store,
};
use std::{collections::BTreeMap, ops::RangeInclusive};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Search<'a> {
    pub plan: PlanHash,
    pub template: TemplateHash,
    pub sim: SimId,
    pub measures: MeasureId,
    pub settings: SettingsHash,
    pub sandbox: SettingsHash,
    pub inputs: InputSetHash,
    pub version: &'a str,
}
impl Search<'_> {
    pub fn id(self) -> Result<Sha256, TupleError> {
        hash_tuple(
            "sporo/search/v1",
            &[
                Hash(self.plan.0),
                Hash(self.template.0),
                Hash(self.sim.0),
                Hash(self.measures.0),
                Hash(self.settings.0),
                Hash(self.sandbox.0),
                Hash(self.inputs.0),
                Name(self.version),
            ],
        )
    }
}
pub fn season_id(run: Sha256, n: u32) -> Sha256 {
    hash_tuple("sporo/season-row/v1", &[Hash(run), U32(n)]).expect("fixed fields")
}
pub fn cand_id(season: Sha256, niche: &str, child: u32) -> Result<Sha256, TupleError> {
    hash_tuple(
        "sporo/candidate/v1",
        &[Hash(season), Name(niche), U32(child)],
    )
}
pub fn elite_id(season: Sha256, niche: &str, candidate: Sha256) -> Result<Sha256, TupleError> {
    hash_tuple(
        "sporo/elite/v1",
        &[Hash(season), Name(niche), Hash(candidate)],
    )
}
pub fn job_key(kind: &str, season: Sha256, subject: Sha256) -> Result<JobKey, TupleError> {
    hash_tuple("sporo/job/v1", &[Name(kind), Hash(season), Hash(subject)]).map(JobKey)
}
pub fn score_key(set: Sha256, measures: MeasureId, plan: ScorePlanHash, version: u64) -> ScoreKey {
    ScoreKey(
        hash_tuple(
            "sporo/score/v1",
            &[Hash(set), Hash(measures.0), Hash(plan.0), U64(version)],
        )
        .expect("fixed fields"),
    )
}
pub fn no_input() -> InputHash {
    InputHash(hash_tuple("sporo/no-input/v1", &[]).expect("fixed tag"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Stage {
    Planned,
    Started,
    Born,
    Grown,
    Tested,
    Scored,
    Observed,
    Closed,
    Abandoned,
}
impl Stage {
    // Only the normal progression. Abandonment is a separate transaction.
    pub const ALL: [Self; 8] = [
        Self::Planned,
        Self::Started,
        Self::Born,
        Self::Grown,
        Self::Tested,
        Self::Scored,
        Self::Observed,
        Self::Closed,
    ];
    pub fn next(self) -> Option<Self> {
        Self::ALL.get(self as usize + 1).copied()
    }
}
/// AC-M1-35. Only digest references cross the storage boundary.
/// ```compile_fail
/// use sporo_core::season::Progress;
/// fn latest(p:&dyn Progress){p.stage("runs/latest");}
/// ```
pub trait Progress {
    /// Abandonment survives collection of the run's earlier, closed seasons.
    fn abandoned(&self, run: Sha256) -> store::Result<bool>;
    fn stage(&self, season: Sha256) -> store::Result<Stage>;
    fn advance(&mut self, season: Sha256, expected: Stage, next: Stage) -> store::Result<bool>;
}
pub trait TrainInputs {
    fn train_hashes(&self, now: i64) -> store::Result<Vec<InputHash>>;
}

pub struct Seed {
    pub genome: Genome,
    pub bounds: BTreeMap<String, RangeInclusive<i64>>,
}
pub struct Growth {
    pub output: Result<Vec<u8>, String>,
    pub trace: Vec<Sha256>,
    pub fuel: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub enum GrowthError {
    InvalidInput(String),
    Infrastructure(String),
}
/// What a body template declares. A replay gets no more than this, so it cannot grow a body (R-DET-12).
pub trait Template {
    fn template(&self) -> TemplateHash;
    fn settings(&self) -> SandboxSettings;
    fn seed(&self, plan: &Plan, baseline: &Value) -> Result<Seed, String>;
    /// The baseline as growth needs it, from its stored document with large integers as strings (D-74).
    fn restore(&self, document: &Value) -> Result<Value, String>;
}
pub trait Grower: Template {
    fn grow(&self, plan: &Plan, baseline: &Value, genome: &Genome) -> Result<Growth, GrowthError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub simulator: Vec<u8>,
    pub settings: Vec<u8>,
    pub measures: MeasureId,
}
impl Identity {
    pub fn sim(&self) -> SimId {
        SimId(Sha256::digest(&self.simulator))
    }
    pub fn settings(&self) -> SettingsHash {
        SettingsHash(Sha256::digest(&self.settings))
    }
}
pub trait Session: MeasureSet + Sized {
    fn simulate(&mut self, cases: &[Case]) -> Result<Vec<Value>, Self::Error>;
    fn summarize(&mut self, cases: &[Case], results: &[Value]) -> Result<Vec<Unit>, Self::Error>;
    fn finish(self) -> Result<(), Self::Error>;
}
pub trait Simulator {
    type Error: std::fmt::Display;
    type Session<'a>: Session<Error = Self::Error>
    where
        Self: 'a;
    fn validate_cases(&self, _cases: &[Case]) -> Result<(), Self::Error> {
        Ok(())
    }
    fn identity(&self, baseline: &Value, case: &str) -> Result<Identity, Self::Error>;
    fn start(
        &self,
        tuned: &Value,
        case: &str,
        expected: &Identity,
    ) -> Result<Self::Session<'_>, Self::Error>;
}
