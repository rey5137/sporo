//! Replay a closed season from its stores and decisions log (R-DET-12, R-DET-14, D-83).
//!
//! AC-M1-21. A replay takes no simulator, no measures and nothing it could write through. Its template
//! has no `grow`. The refused example follows one that compiles without the refused part.
//!
//! ```
//! use sporo_core::{genome::Genome, measure::Value, plan::Plan, season::Template};
//! fn f(t: &impl Template, p: &Plan, b: &Value, _: &Genome) { let _ = t.seed(p, b); }
//! ```
//! ```compile_fail,E0599
//! use sporo_core::{genome::Genome, measure::Value, plan::Plan, season::Template};
//! fn f(t: &impl Template, p: &Plan, b: &Value, g: &Genome) { let _ = t.grow(p, b, g); }
//! ```
use super::*;
use checks::DIVERGED;
use fossil::{Fault, missing};
use jobs::{Judged, vector};
use store::reference;
use view::row_name;

/// One elite after the season, in its own niche's order.
#[derive(Clone, Debug, PartialEq)]
pub struct Winner {
    pub niche: String,
    pub rank: i64,
    pub candidate: Sha256,
    pub score: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Replayed {
    pub state: StateHash,
    /// By niche, then rank.
    pub winners: Vec<Winner>,
}

fn differs<T>(what: String) -> Result<T> {
    Err(Error::Replay(Fault::Differs(what)))
}
/// Say what an error is about, unless it says so itself.
pub(super) fn about(item: &str, e: Error) -> Error {
    Error::Replay(match e {
        Error::Replay(fault) => fault,
        Error::Store(e) => missing(item, e),
        Error::Recording => Fault::Differs(format!("{item} does not follow from its recording")),
        other => Fault::Differs(format!("{item}: {other:?}")),
    })
}

impl View<'_> {
    /// Read every blob of a row, so a damaged one is never passed over.
    pub(super) fn whole(&self, row: &Row) -> Result<()> {
        self.get(row.blob)?;
        for hash in store::references(&row.fact).0 {
            self.get(hash)?;
        }
        Ok(())
    }
    fn matches(&self, row: &Row, fact: &Fact, bytes: &[u8]) -> Result<()> {
        if row.fact != *fact || row.blob != Sha256::digest(bytes) {
            return differs(format!(
                "{} is not what the season gives",
                row_name(fact.key())
            ));
        }
        self.whole(row)
    }
    /// The store must have the derived row.
    pub(super) fn holds(&self, fact: &Fact, bytes: &[u8]) -> Result<()> {
        self.matches(&self.read(fact.key())?, fact, bytes)
    }
    /// Compare a derived row with the stored one, if collection left it there. Return whether it did.
    fn agrees(&self, fact: &Fact, bytes: &[u8]) -> Result<bool> {
        match self.cached(fact.key())? {
            Some(row) => self.matches(&row, fact, bytes).map(|()| true),
            None => Ok(false),
        }
    }
}

/// Which season this is and what its search ran on.
pub(super) struct Accepted<'a> {
    pub(super) search: Search<'a>,
    pub(super) run: Sha256,
    pub(super) n: u32,
    pub(super) state: StateHash,
}

/// Refuse a season that another engine or template wrote, before anything is derived from it.
pub(super) fn identify<'a>(
    view: &View,
    template: &impl Template,
    version: &'a str,
    season: Sha256,
) -> Result<Accepted<'a>> {
    let key = Key(Kind::Season, season);
    let row = view.read(key)?;
    let name = row_name(key);
    let damaged = || about(&name, store::Error::Corrupt.into());
    let doc = decode(&view.get(row.blob)?).map_err(|_| damaged())?;
    if let Some(stored) = doc["engine_version"].as_str().filter(|v| *v != version) {
        return Err(Error::EngineVersion {
            stored: stored.into(),
            running: version.into(),
        });
    }
    let (format, derivation) = (&doc["format"], &doc["derivation"]);
    if format != 1 || derivation != 1 {
        return Err(Error::Replay(Fault::Limit(format!(
            "{name} has format {format} and derivation {derivation}, this engine reads 1 and 1"
        ))));
    }
    let hash = |field: &str| reference(doc[field].as_str().unwrap_or("")).map_err(|_| damaged());
    let search = Search {
        plan: PlanHash(hash("plan_hash")?),
        template: TemplateHash(hash("template_hash")?),
        sim: SimId(hash("sim_id")?),
        measures: MeasureId(hash("measure_id")?),
        settings: SettingsHash(hash("settings_hash")?),
        sandbox: SettingsHash(hash("sandbox_hash")?),
        inputs: InputSetHash(hash("inputset_hash")?),
        version,
    };
    for (part, stored, given) in [
        ("template", search.template.0, template.template().0),
        ("sandbox", search.sandbox.0, template.settings().hash().0),
    ] {
        if stored != given {
            return differs(format!("{name} has {part} {stored}, not {given}"));
        }
    }
    let Fact::Season {
        run_id: run,
        season_no,
        organ_state_hash: state,
        ..
    } = row.fact
    else {
        return Err(damaged());
    };
    let n = u32::try_from(season_no).map_err(|_| damaged())?;
    if search.id()? != run || season_id(run, n) != season {
        return differs(format!("{name} does not give its own run id and season id"));
    }
    Ok(Accepted {
        search,
        run,
        n,
        state,
    })
}

/// Refuse a season that this engine, template or log rules out. Only a closed one replays.
fn accept<'a>(
    view: &View,
    records: &dyn Records,
    template: &impl Template,
    version: &'a str,
    season: Sha256,
) -> Result<Accepted<'a>> {
    let accepted = identify(view, template, version, season)?;
    let (run, n) = (accepted.run, accepted.n);
    match records.stage(season) {
        Ok(Stage::Closed) => (),
        Ok(Stage::Abandoned) => return Err(Error::Abandoned(run)),
        Ok(stage) => return Err(Error::Unfinished { season, stage }),
        Err(e) => return Err(view.failed(format!("stage of season {season}"), e)),
    }
    let name = format!("decisions of season {season}");
    for d in records
        .decisions(season)
        .map_err(|e| view.failed(&name, e))?
    {
        match d.kind.as_str() {
            // The history of a retry. The job's result was saved later.
            "infra failed" | "infra retry" => (),
            DIVERGED => {
                return Err(view
                    .divergence(&d, run, n)
                    .unwrap_or_else(|e| about(&name, e)));
            }
            kind => {
                let kind = kind.into();
                return Err(Error::UnknownDecision { season, kind });
            }
        }
    }
    Ok(accepted)
}

/// The compiled plan of a season's row and the hash of its baseline document.
pub(super) fn plan_of(view: &View, search: &Search) -> Result<(Plan, Sha256)> {
    let key = Key(Kind::Plan, search.plan.0);
    let row = view.read(key)?;
    let name = row_name(key);
    let damaged = |why: String| Error::Replay(Fault::Missing(format!("damaged {name}: {why}")));
    let Fact::Plan {
        baseline_document_hash: baseline,
        ..
    } = row.fact
    else {
        return Err(damaged("no plan".into()));
    };
    let plan = Plan::read(&view.get(row.blob)?).map_err(|e| damaged(format!("{e:?}")))?;
    if plan.plan_hash() != search.plan {
        return differs(format!("{name} holds the plan {}", plan.plan_hash().0));
    }
    Ok((plan, baseline))
}

/// What the season derives from, checked against its plan and season rows. Also the baseline as
/// the template grows it.
pub(super) fn basis_of<'a>(
    view: &View,
    template: &impl Template,
    plan: &'a Plan,
    baseline: Sha256,
    accepted: &Accepted<'a>,
) -> Result<(Basis<'a>, Value)> {
    let Accepted {
        search,
        run,
        n,
        state,
    } = *accepted;
    let name = row_name(Key(Kind::Plan, search.plan.0));
    let damaged = |why: String| Error::Replay(Fault::Missing(format!("damaged {name}: {why}")));
    let document = decode(&view.get(baseline)?).map_err(|e| damaged(format!("{e:?}")))?;
    let raw = template.restore(&document).map_err(damaged)?;
    let score_bytes = score_plan(&decode(plan.bytes())?)?;
    let basis = Basis {
        plan,
        seed: template.seed(plan, &raw).map_err(damaged)?,
        document,
        search,
        id: run,
        senses: SensesHash(Sha256::digest(NO_SENSES)),
        score_plan: ScorePlanHash(Sha256::digest(&score_bytes)),
        baseline,
    };
    view.holds(&basis.plan_row()?.0, plan.bytes())?;
    let (fact, bytes) = basis.season(n, state)?;
    view.holds(&fact, &bytes)?;
    Ok((basis, raw))
}

/// Judge a genome's recording again and compare the stored score.
fn judged(
    view: &View,
    basis: &Basis,
    base: &sporo_judge::Baseline,
    genome: &Genome,
) -> Result<Option<Survivor>> {
    let run = view.grown(basis, genome.hash())?;
    view.whole(&run)?;
    let damaged = |e| view.within(run.fact.key(), e);
    match &run.fact {
        Fact::Run { result_kind, .. } if result_kind == "ok" || result_kind == "gate" => (),
        _ => return Err(damaged(store::Error::Corrupt.into())),
    }
    view.growth_result(&run).map_err(damaged)?;
    let Some(Judged {
        evaluation,
        row,
        survivor,
    }) = view.judge_again(basis, base, genome)?
    else {
        return Ok(None);
    };
    // The judge gave this gate again, or `judge_again` would have refused it.
    let gates = jobs::gate(&row)?.unwrap_or_else(|| "pass".into());
    let vector = survivor.as_ref().map_or(Ok("[]".into()), vector)?;
    view.matches(
        &row,
        &evaluation.fact(basis, gates, vector),
        &view.get(row.blob)?,
    )?;
    Ok(survivor)
}

/// Derive a closed season again and compare it with everything stored about it. Return its winners.
/// `template` is the one the season ran on and `version` is the running engine's.
pub fn season(
    meta: &dyn Records,
    blobs: &dyn BlobStore,
    now: i64,
    template: &impl Template,
    version: &str,
    season: Sha256,
) -> Result<Replayed> {
    let view = View {
        meta,
        blobs,
        now,
        named: true,
    };
    let accepted = accept(&view, meta, template, version, season)?;
    let Accepted { n, state, .. } = accepted;
    let (plan, baseline) = plan_of(&view, &accepted.search)?;
    let (basis, _) = basis_of(&view, template, &plan, baseline, &accepted)?;

    let start = |e| about(&format!("starting state of season {season}"), e);
    let frozen = view.archives(&basis, state).map_err(start)?;
    let children = basis.children(n, &frozen).map_err(start)?;
    for child in &children {
        let ([fact, genome], bytes) = basis.born(child, &frozen).map_err(start)?;
        // D-83. Collection may take a child's row, and its genome's row only together with it.
        // The run and score are still required below.
        if view.agrees(&fact, &bytes)? {
            view.holds(&genome, &bytes)?;
        } else {
            view.agrees(&genome, &bytes)?;
        }
    }
    let base = view.replay_baseline(&basis)?;
    judged(&view, &basis, &base, &basis.seed.genome)?;
    let scores = children
        .iter()
        .map(|child| judged(&view, &basis, &base, &child.genome))
        .collect::<Result<Vec<_>>>()?;

    let updated = updated(&frozen, &children, &scores)
        .map_err(|e| about(&format!("state after season {season}"), e))?;
    let (state, bytes) = updated.blob()?;
    view.holds(&Fact::After { season, state }, &bytes)?;
    let mut winners = vec![];
    for (fact, elite) in basis.elites(n, &updated)? {
        // D-83. Collection takes these only together with the row above, whose blob they share.
        let row = view.read(fact.key())?;
        view.matches(&row, &fact, &bytes)?;
        if let Fact::Elite {
            niche,
            rank,
            cand_id: candidate,
            ..
        } = fact
        {
            // A current elite keeps its candidate.
            if row.status == Status::Current {
                view.read(Key(Kind::Candidate, candidate))?;
            }
            winners.push(Winner {
                niche,
                rank,
                candidate,
                score: elite.rank().score,
            });
        }
    }
    if u64::from(n) + 1 < plan.seasons() {
        let (fact, bytes) = basis.season(n + 1, state)?;
        view.agrees(&fact, &bytes)?;
    }
    Ok(Replayed { state, winners })
}
