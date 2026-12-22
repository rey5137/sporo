//! The run's plan and both tuned outputs, taken from the store by hash and checked (D-74, D-79).
use crate::{Because, Failure, Outcome, refuse};
use sporo_core::{
    hash::*,
    measure::Value,
    plan::Plan,
    promotion::Refusal,
    season::{Progress, Search, Stage, cand_id, no_input, season_id},
    store::{BlobStore, Error, Fact, Key, Kind, MetaStore, Row, reference},
    wire::decode,
};
use sporo_habitat::{Habitat, Ids};
use sporo_store_fs::Folder;
use sporo_store_sqlite::Sqlite;
use std::path::Path;

pub struct Run<'a> {
    store: &'a Sqlite,
    blobs: Folder,
    now: i64,
    id: Sha256,
    pub plan: Plan,
    pub ids: Ids,
    /// The baseline document as the search stored it, with large integers encoded.
    pub document: Value,
    baseline: Sha256,
    template: TemplateHash,
    sandbox: SettingsHash,
    senses: SensesHash,
}

/// The baseline first.
pub struct Outputs([Value; 2]);
impl Outputs {
    pub fn sides(&self) -> [&Value; 2] {
        self.0.each_ref()
    }
}

fn hash(season: &Value, key: &str) -> Outcome<Sha256> {
    reference(season[key].as_str().unwrap_or_default()).because(Refusal::Store)
}
fn corrupt<T>(what: &str) -> Outcome<T> {
    refuse(Refusal::Store, format!("{what} differs from its hash"))
}

impl<'a> Run<'a> {
    pub fn read(store: &'a Sqlite, blobs: Folder, id: Sha256, now: i64) -> Outcome<Self> {
        if store.abandoned(id).because(Refusal::Store)? {
            return refuse(Refusal::Run, "abandoned run");
        }
        let Some(season) = store.run_season(id).because(Refusal::Store)? else {
            return refuse(Refusal::Run, "unknown run");
        };
        let row = store
            .read(Key(Kind::Season, season), now)
            .because(Refusal::Store)?;
        let Fact::Season {
            plan_hash,
            inputset_hash,
            senses_hash,
            ..
        } = row.fact
        else {
            return corrupt("season");
        };
        let load = |h| blobs.get(h).because(Refusal::Store);
        let data = decode(&load(row.blob)?).because(Refusal::Store)?;
        if data["format"] != 1 || data["derivation"] != 1 {
            return refuse(Refusal::Store, "unknown season format");
        }
        let ids = Ids {
            sim: SimId(hash(&data, "sim_id")?),
            measures: MeasureId(hash(&data, "measure_id")?),
            settings: SettingsHash(hash(&data, "settings_hash")?),
        };
        let search = Search {
            plan: plan_hash,
            template: TemplateHash(hash(&data, "template_hash")?),
            sim: ids.sim,
            measures: ids.measures,
            settings: ids.settings,
            sandbox: SettingsHash(hash(&data, "sandbox_hash")?),
            inputs: inputset_hash,
            version: data["engine_version"].as_str().unwrap_or_default(),
        };
        if search.id().because(Refusal::Store)? != id {
            return corrupt("run");
        }
        let row = store
            .read(Key(Kind::Plan, plan_hash.0), now)
            .because(Refusal::Store)?;
        let Fact::Plan {
            baseline_document_hash: baseline,
            ..
        } = row.fact
        else {
            return corrupt("plan");
        };
        let plan = Plan::read(&load(row.blob)?).because(Refusal::Store)?;
        if plan.plan_hash() != plan_hash {
            return corrupt("plan");
        }
        let document = decode(&load(baseline)?).because(Refusal::Store)?;
        Ok(Self {
            store,
            now,
            id,
            plan,
            ids,
            document,
            baseline,
            template: search.template,
            sandbox: search.sandbox,
            senses: senses_hash,
            blobs,
        })
    }

    /// The plan names the manifest by its bytes, so the front end has already validated it.
    pub fn habitat(&self, root: &Path, name: &str) -> Outcome<Habitat> {
        let plan = decode(self.plan.bytes()).because(Refusal::Store)?;
        if plan["habitat"]["simulate"] != name {
            return refuse(Refusal::Identity, "another simulator");
        }
        let dir = root.join("habitats");
        let bytes =
            std::fs::read(dir.join(format!("{name}.sim.toml"))).because(Refusal::Identity)?;
        if plan["manifest_hash"] != Sha256::digest(&bytes).to_string() {
            return refuse(Refusal::Identity, "the manifest changed");
        }
        let text = String::from_utf8(bytes).because(Refusal::Identity)?;
        let manifest: Value = toml::from_str(&text).because(Refusal::Identity)?;
        Habitat::read(&dir, &manifest).because(Refusal::Identity)
    }

    pub fn finished(&self) -> Outcome<()> {
        let last = season_id(self.id, (self.plan.seasons() - 1) as u32);
        match self.store.stage(last) {
            Ok(Stage::Closed) => Ok(()),
            Ok(_) | Err(Error::Missing) => refuse(Refusal::Run, "unfinished run"),
            Err(e) => Err(e).because(Refusal::Store),
        }
    }

    pub fn outputs(&self, candidate: Sha256) -> Outcome<Outputs> {
        let row = match self.store.read(Key(Kind::Candidate, candidate), self.now) {
            Err(Error::Missing) => return refuse(Refusal::Run, "unknown candidate"),
            row => row.because(Refusal::Store)?,
        };
        let season = match &row.fact {
            Fact::Candidate { season, .. } => *season,
            _ => return corrupt("candidate"),
        };
        match self.store.read(Key(Kind::Season, season), self.now) {
            Ok(Row {
                fact: Fact::Season { run_id, .. },
                ..
            }) if run_id == self.id => (),
            Ok(_) | Err(Error::Missing) => {
                return refuse(Refusal::Run, "the candidate belongs to another run");
            }
            Err(e) => return Err(e).because(Refusal::Store),
        }
        // Every niche starts from the baseline genome as season zero's child zero (D-73).
        let niche = self.plan.niches().1.first().map_or("", String::as_str);
        let first = cand_id(season_id(self.id, 0), niche, 0).because(Refusal::Store)?;
        let baseline = self
            .store
            .read(Key(Kind::Candidate, first), self.now)
            .because(Refusal::Store)?;
        Ok(Outputs([self.tuned(baseline)?, self.tuned(row)?]))
    }

    fn tuned(&self, row: Row) -> Outcome<Value> {
        let Fact::Candidate {
            genome_hash,
            body_hash,
            ..
        } = row.fact
        else {
            return corrupt("candidate");
        };
        if BodyHash::derive(self.template, self.baseline, genome_hash) != body_hash {
            return corrupt("body");
        }
        let key = RunKey::derive(
            self.sandbox,
            SandboxSettings::VERSION,
            body_hash,
            no_input(),
            self.senses,
        )
        .because(Refusal::Internal)?;
        let run = self
            .store
            .read(Key(Kind::Run, key.0), self.now)
            .because(Refusal::Store)?;
        if !matches!(&run.fact, Fact::Run { result_kind, .. } if result_kind == "ok") {
            return refuse(Refusal::Run, "the body has no tuned output");
        }
        let bytes = self.blobs.get(run.blob).because(Refusal::Store)?;
        decode(&bytes).because(Refusal::Store)
    }
}

impl From<sporo_store_sqlite::promotion::GuardError> for Failure {
    fn from(e: sporo_store_sqlite::promotion::GuardError) -> Self {
        use sporo_store_sqlite::promotion::GuardError;
        let category = match e {
            GuardError::Spent => Refusal::Spent,
            GuardError::Claimed => Refusal::Claimed,
            GuardError::Run => Refusal::Run,
            GuardError::Store(_) => Refusal::Store,
        };
        Self(category, format!("{e:?}"))
    }
}
