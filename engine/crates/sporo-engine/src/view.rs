//! What a driver and a replay share: the derivations of a run and its stores, read only (D-74, D-83).
use super::*;

/// What the ids, children and scores of a run derive from. A driver has it from its inputs, a replay
/// from the stored season.
pub struct Basis<'a> {
    pub(super) plan: &'a Plan,
    pub(super) document: Value,
    pub(super) seed: Seed,
    pub(super) search: Search<'a>,
    pub(super) id: Sha256,
    pub(super) senses: SensesHash,
    pub(super) score_plan: ScorePlanHash,
    pub(super) baseline: Sha256,
}
impl Basis<'_> {
    pub(super) fn candidate(&self, b: &Birth) -> Result<Sha256> {
        Ok(cand_id(season_id(self.id, b.season), &b.niche, b.child)?)
    }
    pub(super) fn body(&self, genome: GenomeHash) -> BodyHash {
        BodyHash::derive(self.search.template, self.baseline, genome)
    }
    pub(super) fn run_key(&self, genome: GenomeHash) -> RunKey {
        let (sandbox, version) = (self.search.sandbox, SandboxSettings::VERSION);
        RunKey::derive(sandbox, version, self.body(genome), no_input(), self.senses)
            .expect("fixed run tuple")
    }
    pub(super) fn last_season(&self) -> Sha256 {
        season_id(self.id, (self.plan.seasons() - 1) as u32)
    }
    pub(super) fn names(&self) -> Vec<&str> {
        let names = self.plan.niches().1;
        if names.is_empty() {
            vec![""]
        } else {
            let mut v: Vec<_> = names.iter().map(String::as_str).collect();
            v.sort();
            v
        }
    }
    pub(super) fn slots(&self, season: Sha256) -> Result<Vec<Sha256>> {
        let mut ids = vec![];
        for name in self.names() {
            for i in 0..self.plan.population() {
                ids.push(cand_id(season, name, i as u32)?)
            }
        }
        Ok(ids)
    }

    /// The plan's row and the preimage of its body plan hash (D-74 item 8).
    pub(super) fn plan_row(&self) -> Result<(Fact, Vec<u8>)> {
        let data = decode(self.plan.bytes())?;
        let body = canonical(&json!({"seed":data["seed"],"baseline_hash":data["baseline_hash"]}))?;
        let fact = Fact::Plan {
            plan_hash: self.search.plan,
            body_plan_hash: BodyPlanHash(Sha256::digest(&body)),
            baseline_document_hash: self.baseline,
            score_plan_hash: self.score_plan,
        };
        Ok((fact, body))
    }

    /// The season's row and its document (D-74 item 2).
    pub(super) fn season(&self, n: u32, state: StateHash) -> Result<(Fact, Vec<u8>)> {
        let s = self.search;
        let data = json!({
            "format": 1, "derivation": 1, "season_no": n,
            "plan_hash": s.plan.0.to_string(), "template_hash": s.template.0.to_string(),
            "sim_id": s.sim.0.to_string(), "measure_id": s.measures.0.to_string(),
            "settings_hash": s.settings.0.to_string(), "sandbox_hash": s.sandbox.0.to_string(),
            "inputset_hash": s.inputs.0.to_string(), "engine_version": s.version
        });
        let fact = Fact::Season {
            run_id: self.id,
            season_id: season_id(self.id, n),
            season_no: n.into(),
            seed: season_seed(self.plan.project_seed(), n).0.to_string(),
            plan_hash: s.plan,
            inputset_hash: s.inputs,
            senses_hash: self.senses,
            organ_state_hash: state,
        };
        Ok((fact, canonical(&data)?))
    }

    /// The child's row, its genome's row and the canonical genes that both store.
    pub(super) fn born(&self, child: &Child, frozen: &Niches) -> Result<([Fact; 2], Vec<u8>)> {
        let (b, genome) = (&child.birth, child.genome.hash());
        let mut parents = vec![];
        for hash in b.parents.iter() {
            parents.push(if b.kind == population::Kind::Fresh {
                cand_id(season_id(self.id, 0), &b.niche, 0)?
            } else {
                let elite = frozen
                    .archive(&b.niche)
                    .and_then(|a| a.values().find(|e| e.genome().hash() == *hash))
                    .ok_or(store::Error::Corrupt)?;
                self.candidate(elite.birth())?
            });
        }
        let bytes = genes(&child.genome)?;
        let row = Fact::Genome {
            genome_hash: genome,
            genes: String::from_utf8(bytes.clone()).expect("JSON"),
        };
        let fact = Fact::Candidate {
            cand_id: self.candidate(b)?,
            genome_hash: genome,
            body_hash: self.body(genome),
            season: season_id(self.id, b.season),
            niche: b.niche.clone(),
            parent_ids: parents,
        };
        Ok(([fact, row], bytes))
    }

    /// The elite rows after season `n`, by niche and rank.
    pub(super) fn elites<'n>(
        &self,
        n: u32,
        archives: &'n Niches,
    ) -> Result<Vec<(Fact, &'n Elite)>> {
        let season = season_id(self.id, n);
        let mut out = vec![];
        for name in self.names() {
            let mut members = archives.archive(name).unwrap().values().collect::<Vec<_>>();
            members.sort_by(|a, b| a.rank().best_first(&b.rank()));
            for (rank, elite) in members.into_iter().enumerate() {
                let cand_id = self.candidate(elite.birth())?;
                let fact = Fact::Elite {
                    elite_id: elite_id(season, name, cand_id)?,
                    niche: name.into(),
                    season,
                    rank: rank as i64,
                    cand_id,
                };
                out.push((fact, elite));
            }
        }
        Ok(out)
    }

    pub(super) fn children(&self, n: u32, frozen: &Niches) -> Result<Vec<Child>> {
        let seed = season_seed(self.plan.project_seed(), n);
        Ok(population::births(
            self.plan,
            frozen,
            n,
            seed,
            |purpose, name, child| {
                Stream::new(stream_key(seed, purpose, name, child).expect("validated niche"))
            },
        )?)
    }
}

pub(super) fn row_name(key: Key) -> String {
    format!("{:?} row {}", key.0, key.1)
}

/// The stores, read only. The driver and a replay derive through it.
#[derive(Clone, Copy)]
pub(super) struct View<'a> {
    pub(super) meta: &'a dyn MetaStore,
    pub(super) blobs: &'a dyn BlobStore,
    pub(super) now: i64,
    /// A replay names the row or blob it could not use (R-STO-05).
    pub(super) named: bool,
}
impl View<'_> {
    pub(super) fn failed(&self, name: impl std::fmt::Display, e: store::Error) -> Error {
        if self.named {
            Error::Replay(fossil::missing(name, e))
        } else {
            e.into()
        }
    }
    fn row(&self, key: Key, e: store::Error) -> Error {
        self.failed(row_name(key), e)
    }
    /// Tie an error in a row's content to the row.
    pub(super) fn within(&self, key: Key, e: Error) -> Error {
        if self.named {
            replay::about(&row_name(key), e)
        } else {
            e
        }
    }
    pub(super) fn read(&self, key: Key) -> Result<Row> {
        self.meta.read(key, self.now).map_err(|e| self.row(key, e))
    }
    pub(super) fn cached(&self, key: Key) -> Result<Option<Row>> {
        match self.meta.read(key, self.now) {
            Ok(r) => Ok(Some(r)),
            Err(store::Error::Missing) => Ok(None),
            Err(e) => Err(self.row(key, e)),
        }
    }
    pub(super) fn get(&self, hash: Sha256) -> Result<Vec<u8>> {
        let missing = |e| self.failed(format!("blob {hash}"), e);
        self.blobs.get(hash).map_err(missing)
    }
    pub(super) fn archives(&self, r: &Basis, state: StateHash) -> Result<Niches> {
        Ok(Niches::read(
            &self.get(state.0)?,
            &r.seed.genome,
            &r.seed.bounds,
            r.plan.niches().1,
        )?)
    }
    /// The archives that season `n` starts from.
    pub(super) fn frozen(&self, r: &Basis, n: u32) -> Result<Niches> {
        match self.read(Key(Kind::Season, season_id(r.id, n)))?.fact {
            Fact::Season {
                organ_state_hash, ..
            } => self.archives(r, organ_state_hash),
            _ => Err(store::Error::Corrupt.into()),
        }
    }
}
