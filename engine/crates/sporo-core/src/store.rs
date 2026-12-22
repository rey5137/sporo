//! Hash-addressed ports and cleanup (R-STO-01..07, R-SCL-01..02, R-IFC-09).
use crate::hash::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Conflict,
    Missing,
    Corrupt,
    Expired(Sha256),
    InvalidTransition,
    /// The queue confirmed a claim before a subsequent error interrupted the caller.
    ClaimInterrupted {
        attempt: u64,
        cause: Box<Error>,
    },
    UnknownLayout(i64),
    Backend(String),
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum Layout {
    V2 = 2,
}
impl TryFrom<i64> for Layout {
    type Error = Error;
    fn try_from(v: i64) -> Result<Self> {
        match v {
            2 => Ok(Self::V2),
            _ => Err(Error::UnknownLayout(v)),
        }
    }
}

pub trait BlobStore {
    fn put(&mut self, data: &[u8]) -> Result<Sha256>;
    /// Return one durable digest per input in order, including repeats.
    fn put_batch(&mut self, data: &[&[u8]]) -> Result<Vec<Sha256>> {
        data.iter().map(|bytes| self.put(bytes)).collect()
    }
    fn verify(&self, keys: &[Sha256]) -> Result<()> {
        for &key in keys {
            self.get(key)?;
        }
        Ok(())
    }
    fn get(&self, key: Sha256) -> Result<Vec<u8>>;
    fn list(&self) -> Result<Vec<Sha256>>;
    fn remove(&mut self, key: Sha256) -> Result<()>;
}

/// Import may only add rows to the vault (INV-2, D-79). Nothing here returns a stored byte.
pub trait VaultWriter {
    /// Return one durable digest per row in order. A missing or damaged file is written again.
    fn put_batch(&mut self, rows: &[&[u8]]) -> Result<Vec<Sha256>>;
    /// Remove the files created by the last batch, after its transaction failed.
    fn rollback(&mut self);
}

/// Collection names each expired row itself and never lists the vault (D-79).
pub trait VaultSweep {
    /// Removing a missing file succeeds.
    fn remove(&mut self, row: Sha256) -> Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Kind {
    Run,
    Result,
    Units,
    Input,
    Call,
    Pain,
    Fossil,
    Elite,
    Season,
    Candidate,
    AiCall,
    Build,
    Plan,
    Genome,
    Score,
    After,
}
impl Kind {
    pub const ALL: &[Self] = &[
        Self::Run,
        Self::Result,
        Self::Units,
        Self::Input,
        Self::Call,
        Self::Pain,
        Self::Fossil,
        Self::Elite,
        Self::Season,
        Self::Candidate,
        Self::AiCall,
        Self::Build,
        Self::Plan,
        Self::Genome,
        Self::Score,
        Self::After,
    ];
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key(pub Kind, pub Sha256);
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Split {
    Train,
    Promotion,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Fact {
    After {
        season: Sha256,
        state: StateHash,
    },
    Run {
        run_key: RunKey,
        trace_hash: Sha256,
        fuel: i64,
        result_kind: String,
    },
    /// D-77. Producing runs are supplied as links, outside the batch identity.
    Result {
        batch_hash: Sha256,
        cases: Vec<Sha256>,
        simulator_id: SimId,
        settings_hash: SettingsHash,
    },
    Units {
        table_hash: Sha256,
    },
    Input {
        input_hash: InputHash,
        row_hash: Sha256,
        origin: String,
        day: String,
        niche: String,
        split: Split,
    },
    Call {
        call_id: Sha256,
        input_hash: InputHash,
        senses_hash: SensesHash,
        fossil_id: Sha256,
    },
    /// Author, content and check specification belong in the expiring blob.
    Pain {
        pain_id: Sha256,
        input_hash: InputHash,
    },
    Fossil {
        fossil_id: Sha256,
        cand_id: Sha256,
        engine_signature: String,
        /// The parts of its bundle (D-82). An engine from before MVP1.15 does not see them.
        blobs: Vec<Sha256>,
    },
    Elite {
        elite_id: Sha256,
        niche: String,
        season: Sha256,
        rank: i64,
        cand_id: Sha256,
    },
    Season {
        run_id: Sha256,
        season_id: Sha256,
        season_no: i64,
        seed: String,
        plan_hash: PlanHash,
        inputset_hash: InputSetHash,
        senses_hash: SensesHash,
        organ_state_hash: StateHash,
    },
    Candidate {
        cand_id: Sha256,
        genome_hash: GenomeHash,
        body_hash: BodyHash,
        season: Sha256,
        niche: String,
        parent_ids: Vec<Sha256>,
    },
    AiCall {
        call_id: Sha256,
        prompt_hash: PromptHash,
        sample_no: i64,
        model: String,
        params: String,
        tokens: i64,
        cost: i64,
    },
    Build {
        build_key: BuildKey,
        toolchain_id: String,
        body_hash: BodyHash,
    },
    Plan {
        plan_hash: PlanHash,
        body_plan_hash: BodyPlanHash,
        baseline_document_hash: Sha256,
        score_plan_hash: ScorePlanHash,
    },
    Genome {
        genome_hash: GenomeHash,
        genes: String,
    },
    Score {
        score_key: ScoreKey,
        run_set_hash: Sha256,
        judge_version: String,
        score_plan_hash: ScorePlanHash,
        gates: String,
        vector: String,
    },
}
/// Direct dependencies, excluding the fact's own key and the row's primary blob.
/// Producers and summary sources describe history, not payload references.
pub fn references(fact: &Fact) -> (Vec<Sha256>, Vec<Key>) {
    use Fact::*;
    match fact {
        After { state, .. } => (vec![state.0], vec![]),
        Run { trace_hash, .. } => (vec![*trace_hash], vec![]),
        Units { .. } => (vec![], vec![]),
        Input { row_hash, .. } => (vec![*row_hash], vec![]),
        Result {
            cases,
            simulator_id,
            settings_hash,
            ..
        } => {
            let mut blobs = vec![simulator_id.0, settings_hash.0];
            blobs.extend(cases);
            (blobs, vec![])
        }
        Call {
            input_hash,
            senses_hash,
            fossil_id,
            ..
        } => (
            vec![senses_hash.0],
            vec![
                Key(Kind::Input, input_hash.0),
                Key(Kind::Fossil, *fossil_id),
            ],
        ),
        Pain { input_hash, .. } => (vec![], vec![Key(Kind::Input, input_hash.0)]),
        Fossil { cand_id, blobs, .. } => (blobs.clone(), vec![Key(Kind::Candidate, *cand_id)]),
        Elite {
            season, cand_id, ..
        } => (
            vec![],
            vec![Key(Kind::Season, *season), Key(Kind::Candidate, *cand_id)],
        ),
        Season {
            plan_hash,
            inputset_hash,
            senses_hash,
            organ_state_hash,
            ..
        } => (
            vec![inputset_hash.0, senses_hash.0, organ_state_hash.0],
            vec![Key(Kind::Plan, plan_hash.0)],
        ),
        Candidate {
            genome_hash,
            body_hash,
            season,
            parent_ids,
            ..
        } => {
            let mut facts = vec![Key(Kind::Genome, genome_hash.0), Key(Kind::Season, *season)];
            facts.extend(parent_ids.iter().map(|&p| Key(Kind::Candidate, p)));
            (vec![body_hash.0], facts)
        }
        AiCall { prompt_hash, .. } => (vec![prompt_hash.0], vec![]),
        Build { body_hash, .. } => (vec![body_hash.0], vec![]),
        Plan {
            body_plan_hash,
            baseline_document_hash,
            score_plan_hash,
            ..
        } => (
            vec![body_plan_hash.0, *baseline_document_hash, score_plan_hash.0],
            vec![],
        ),
        Genome { .. } => (vec![], vec![]),
        Score {
            run_set_hash,
            score_plan_hash,
            ..
        } => (vec![*run_set_hash, score_plan_hash.0], vec![]),
    }
}

impl Fact {
    /// D-70, D-79. Only the ownership transaction can publish an imported row or any promotion row.
    pub fn import_only(&self) -> bool {
        self.promotion() || matches!(self, Self::Input { origin, .. } if origin == "import")
    }

    fn promotion(&self) -> bool {
        matches!(
            self,
            Self::Input {
                split: Split::Promotion,
                ..
            }
        )
    }

    pub fn key(&self) -> Key {
        match self {
            Self::After { season, .. } => Key(Kind::After, *season),
            Self::Run { run_key, .. } => Key(Kind::Run, run_key.0),
            Self::Result { batch_hash, .. } => Key(Kind::Result, *batch_hash),
            Self::Units { table_hash, .. } => Key(Kind::Units, *table_hash),
            Self::Input { input_hash, .. } => Key(Kind::Input, input_hash.0),
            Self::Call { call_id, .. } => Key(Kind::Call, *call_id),
            Self::Pain { pain_id, .. } => Key(Kind::Pain, *pain_id),
            Self::Fossil { fossil_id, .. } => Key(Kind::Fossil, *fossil_id),
            Self::Elite { elite_id, .. } => Key(Kind::Elite, *elite_id),
            Self::Season { season_id, .. } => Key(Kind::Season, *season_id),
            Self::Candidate { cand_id, .. } => Key(Kind::Candidate, *cand_id),
            Self::AiCall { call_id, .. } => Key(Kind::AiCall, *call_id),
            Self::Build { build_key, .. } => Key(Kind::Build, build_key.0),
            Self::Plan { plan_hash, .. } => Key(Kind::Plan, plan_hash.0),
            Self::Genome { genome_hash, .. } => Key(Kind::Genome, genome_hash.0),
            Self::Score { score_key, .. } => Key(Kind::Score, score_key.0),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Saved,
    Live,
    Proposed,
    Confirmed,
    Current,
    Pinned,
    Retired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub fact: Fact,
    pub kind: Kind,
    pub blob: Sha256,
    /// Required links, including those derived from the payload.
    pub links: Vec<Key>,
    pub status: Status,
    pub expires_at: Option<i64>,
}
impl Row {
    /// Files this row needs in the shared blob store. A promotion row lives in the vault (D-79).
    fn blobs(&self) -> impl Iterator<Item = Sha256> {
        std::iter::once(self.blob)
            .chain(references(&self.fact).0)
            .filter(|_| !self.fact.promotion())
    }

    pub fn root(&self) -> bool {
        matches!(
            (self.kind, self.status),
            (Kind::Fossil, Status::Live | Status::Proposed)
                | (Kind::Pain, Status::Confirmed)
                | (Kind::Elite, Status::Current)
                | (Kind::Season, Status::Pinned)
        )
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredResult {
    pub batch: Key,
    pub bytes: Vec<u8>,
}

/// D-77. Fixed width identities, followed by length-framed canonical results.
/// The prefix binds the file to its ordered cases even when all values are identical.
pub fn result_batch(
    output: Sha256,
    sim: SimId,
    settings: SettingsHash,
    rows: &[(Sha256, Vec<u8>)],
) -> (Fact, Vec<u8>) {
    let cases: Vec<_> = rows.iter().map(|r| r.0).collect();
    let batch_hash = batch_id(output, sim, settings, &cases);
    let mut data = batch_hash.0.to_vec();
    for (_, bytes) in rows {
        data.extend((bytes.len() as u64).to_be_bytes());
        data.extend(bytes);
    }
    (
        Fact::Result {
            batch_hash,
            cases,
            simulator_id: sim,
            settings_hash: settings,
        },
        data,
    )
}

pub fn batch_id(output: Sha256, sim: SimId, settings: SettingsHash, cases: &[Sha256]) -> Sha256 {
    let mut data = b"sporo/result-batch/v1".to_vec();
    for h in [output, sim.0, settings.0].iter().chain(cases) {
        data.extend(h.0);
    }
    Sha256::digest(&data)
}

pub fn batch_values(data: &[u8], id: Sha256) -> Result<Vec<&[u8]>> {
    let mut rest = data.strip_prefix(&id.0).ok_or(Error::Corrupt)?;
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (size, tail) = rest.split_at_checked(8).ok_or(Error::Corrupt)?;
        let n = usize::try_from(u64::from_be_bytes(size.try_into().unwrap()))
            .map_err(|_| Error::Corrupt)?;
        let (value, tail) = tail.split_at_checked(n).ok_or(Error::Corrupt)?;
        out.push(value);
        rest = tail;
    }
    Ok(out)
}

pub trait MetaStore {
    fn layout(&self) -> Result<Layout>;
    fn insert(
        &mut self,
        b: &dyn BlobStore,
        fact: &Fact,
        blob: Sha256,
        links: &[Key],
        expiry: Option<i64>,
        now: i64,
    ) -> Result<()>;
    /// R-STO-03, D-82. Insert a fossil and set it to Proposed in one transaction. A repeat of the
    /// same fossil succeeds and leaves a later status alone. Its first links stay.
    fn propose(
        &mut self,
        b: &dyn BlobStore,
        fact: &Fact,
        blob: Sha256,
        links: &[Key],
        now: i64,
    ) -> Result<()>;
    fn read(&self, key: Key, now: i64) -> Result<Row>;
    fn status(
        &mut self,
        b: &dyn BlobStore,
        key: Key,
        expected: Status,
        next: Status,
        now: i64,
    ) -> Result<()>;
    /// Resolve cases of one output in request order, reading each distinct result blob once.
    /// The arguments are the fields of each case's result key (R-STO-07).
    fn results(
        &self,
        b: &dyn BlobStore,
        output: Sha256,
        sim: SimId,
        settings: SettingsHash,
        cases: &[Sha256],
    ) -> Result<Vec<Option<StoredResult>>>;
    fn keys(&self) -> Result<Vec<Key>>;
    fn collect(&mut self, b: &mut dyn BlobStore, now: i64, grace: u64) -> Result<()>;
    /// R-STO-03. Write shared and primary blobs first, then commit all rows or none.
    fn save_batch(
        &mut self,
        b: &mut dyn BlobStore,
        rows: &[(Fact, Vec<u8>)],
        shared: &[&[u8]],
        links: &[Key],
        now: i64,
    ) -> Result<()>;
    fn save(
        &mut self,
        b: &mut dyn BlobStore,
        fact: &Fact,
        data: &[u8],
        links: &[Key],
        expiry: Option<i64>,
        now: i64,
    ) -> Result<Key> {
        if fact.import_only() {
            return Err(Error::Corrupt);
        }
        let blob = b.put(data)?;
        self.insert(b, fact, blob, links, expiry, now)?;
        Ok(fact.key())
    }
    fn load_units(&self, b: &dyn BlobStore, table: Sha256, now: i64) -> Result<Vec<u8>> {
        let row = self.read(Key(Kind::Units, table), now)?;
        if row.blob != table {
            return Err(Error::Corrupt);
        }
        b.get(row.blob)
    }
    fn save_units(
        &mut self,
        b: &mut dyn BlobStore,
        rows: &[u8],
        batches: &[Key],
        now: i64,
    ) -> Result<Key> {
        self.save(
            b,
            &Fact::Units {
                table_hash: Sha256::digest(rows),
            },
            rows,
            batches,
            None,
            now,
        )
    }
}

fn live_owner(rows: &BTreeMap<Key, Row>, row: &Row) -> Option<Key> {
    if row.kind != Kind::Call {
        return None;
    }
    references(&row.fact)
        .1
        .into_iter()
        .find(|k| k.0 == Kind::Fossil && rows.get(k).is_some_and(|f| f.status == Status::Live))
}

/// Publication also exposes the saved calls of a newly live fossil (R-STO-05).
/// Return every blob the adapter must verify before committing.
pub fn validate_publication(
    rows: &BTreeMap<Key, Row>,
    key: Key,
    now: i64,
) -> Result<BTreeSet<Sha256>> {
    let row = rows.get(&key).ok_or(Error::Missing)?;
    if !row.root() && live_owner(rows, row).is_none() {
        return Ok(BTreeSet::new());
    }
    let mut todo = vec![key];
    if key.0 == Kind::Fossil && row.status == Status::Live {
        todo.extend(
            rows.iter()
                .filter_map(|(&k, r)| (live_owner(rows, r) == Some(key)).then_some(k)),
        );
    }
    let mut seen = BTreeSet::new();
    while let Some(k) = todo.pop() {
        if seen.insert(k) {
            todo.extend(&rows.get(&k).ok_or(Error::Missing)?.links);
        }
    }
    if let Some(k) = seen.intersection(&expired(rows, now)).next() {
        return Err(Error::Expired(k.1));
    }
    Ok(seen.into_iter().flat_map(|k| rows[&k].blobs()).collect())
}

/// R-STO-05. A live fossil protects its saved calls even past their nominal deadline.
pub fn expired(rows: &BTreeMap<Key, Row>, now: i64) -> BTreeSet<Key> {
    rows.iter()
        .filter_map(|(&k, r)| {
            (r.expires_at
                .is_some_and(|end| end != i64::MAX && now >= end)
                && live_owner(rows, r).is_none())
            .then_some(k)
        })
        .collect()
}
pub fn reachable(rows: &BTreeMap<Key, Row>, now: i64, open: &BTreeSet<Sha256>) -> BTreeSet<Sha256> {
    let dead = expired(rows, now);
    let mut stack: Vec<_> = rows
        .iter()
        // R-STO-05. Inputs are reusable until expiry, even before any season references them.
        .filter_map(|(&k, r)| {
            // D-74. A later job can reuse work from any search until the last season closes.
            let search = matches!(
                r.kind,
                Kind::Season
                    | Kind::After
                    | Kind::Candidate
                    | Kind::Genome
                    | Kind::Plan
                    | Kind::Run
                    | Kind::Result
                    | Kind::Units
                    | Kind::Score
                    | Kind::Elite
                    | Kind::Build
            );
            (r.kind == Kind::Input
                || (search && !open.is_empty())
                || r.root()
                || live_owner(rows, r).is_some())
            .then_some(k)
        })
        .collect();
    let mut seen = BTreeSet::new();
    let mut keep = BTreeSet::new();
    while let Some(k) = stack.pop() {
        if !dead.contains(&k)
            && seen.insert(k)
            && let Some(r) = rows.get(&k)
        {
            keep.extend(r.blobs());
            stack.extend(&r.links)
        }
    }
    keep
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub id: Sha256,
    pub season: Sha256,
    pub job: JobKey,
    pub attempt: u64,
    pub seq: u32,
    pub kind: String,
    pub result: Sha256,
}
impl Decision {
    pub fn new(
        season: Sha256,
        key: JobKey,
        attempt: u64,
        kind: &str,
        result: Sha256,
    ) -> Result<Self> {
        let id = hash_tuple(
            "decision",
            &[
                Field::Hash(season),
                Field::Hash(key.0),
                Field::U64(attempt),
                Field::U32(0),
            ],
        )
        .map_err(|_| Error::Corrupt)?;
        Ok(Decision {
            id,
            season,
            job: key,
            attempt,
            seq: 0,
            kind: kind.into(),
            result,
        })
    }
}
pub trait DecisionLog {
    fn append(&mut self, d: &Decision) -> Result<()>;
    fn decisions(&self, season: Sha256) -> Result<Vec<Decision>>;
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    pub job: Job,
    pub obligation: Option<Decision>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Queued,
    Claimed(i64),
    Done(Sha256),
    GateFailure,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub attempt: u64,
    pub state: State,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Resume(u64),
    Claim(i64),
    Finish(Sha256),
    CandidateFault,
    InfraError,
    InfraExhausted,
    Requeue,
    Expire,
}
impl Job {
    pub const NEW: Self = Self {
        attempt: 0,
        state: State::Queued,
    };
    pub fn transition(
        mut self,
        key: JobKey,
        season: Sha256,
        attempt: u64,
        now: i64,
        action: Action,
    ) -> Result<Transition> {
        if self.attempt != attempt {
            return Err(Error::InvalidTransition);
        }
        self.state = match (self.state, action) {
            (State::Queued, Action::Resume(last)) if last > self.attempt => {
                self.attempt = last;
                State::Queued
            }
            (State::Queued, Action::Claim(until)) if until > now => {
                self.attempt = self
                    .attempt
                    .checked_add(1)
                    .ok_or(Error::InvalidTransition)?;
                State::Claimed(until)
            }
            (State::Failed | State::Claimed(_), Action::Requeue) => State::Queued,
            (State::Claimed(end), Action::Expire) if now >= end => State::Queued,
            (State::Claimed(end), _) if now >= end => return Err(Error::InvalidTransition),
            (State::Claimed(_), Action::Finish(hash)) => State::Done(hash),
            (State::Claimed(_), Action::CandidateFault) => State::GateFailure,
            (State::Claimed(_), Action::InfraError) if attempt < 3 => State::Queued,
            (State::Claimed(_), Action::InfraError | Action::InfraExhausted) => State::Failed,
            _ => return Err(Error::InvalidTransition),
        };
        let obligation = if matches!(action, Action::InfraError | Action::InfraExhausted) {
            let kind = if self.state == State::Failed {
                "infra failed"
            } else {
                "infra retry"
            };
            Some(Decision::new(
                season,
                key,
                attempt,
                kind,
                Sha256::digest(kind.as_bytes()),
            )?)
        } else {
            None
        };
        Ok(Transition {
            job: self,
            obligation,
        })
    }
}
pub trait JobQueue {
    fn enqueue(&mut self, season: Sha256, key: JobKey) -> Result<Job>;
    fn apply(
        &mut self,
        season: Sha256,
        key: JobKey,
        attempt: u64,
        now: i64,
        action: Action,
    ) -> Result<Transition>;
}

pub fn reference(s: &str) -> Result<Sha256> {
    if s.len() != 64
        || !s
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(Error::Corrupt);
    }
    let mut bytes = [0; 32];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| Error::Corrupt)?;
    }
    Ok(Sha256(bytes))
}
