//! Per-niche birth schedule against frozen parents (R-M1-04, R-ORG-08, D-73).
use crate::{Error, Result, breed, niches::Niches, seed};
use serde::{Deserialize, Serialize};
use sporo_core::{
    genome::Genome,
    hash::GenomeHash,
    plan::Plan,
    streams::{Purpose, SeasonSeed, Stream},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Baseline,
    Fresh,
    Bred,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Birth {
    pub season: u32,
    #[serde(with = "hex_seed")]
    pub seed: SeasonSeed,
    pub niche: String,
    pub child: u32,
    pub kind: Kind,
    pub parents: Vec<GenomeHash>,
}

mod hex_seed {
    use serde::{Deserialize, Deserializer, Serializer, de};
    use sporo_core::{store::reference, streams::SeasonSeed};

    pub fn serialize<S: Serializer>(seed: &SeasonSeed, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&seed.0)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<SeasonSeed, D::Error> {
        reference(&String::deserialize(d)?)
            .map(SeasonSeed)
            .map_err(|_| de::Error::custom("invalid season seed"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    pub birth: Birth,
    pub genome: Genome,
}

pub fn births(
    plan: &Plan,
    frozen: &Niches,
    season: u32,
    seed: SeasonSeed,
    mut supply: impl FnMut(Purpose, &str, u32) -> Stream,
) -> Result<Vec<Child>> {
    frozen.check_names(plan.niches().1)?;
    let baseline = &frozen.baseline;
    let bounds = &frozen.bounds;
    let mutation = breed::Mutation {
        chance_pct: plan.mutate_pct(),
        step_pct: plan.mutate_step_pct(),
    };
    let mut children = Vec::new();
    for (name, archive) in &frozen.archives {
        let mut ranked: Vec<_> = archive.values().collect();
        ranked.sort_by(|a, b| a.local.best_first(&b.local));
        if season > 0 && ranked.is_empty() {
            return Err(Error::Empty(name.clone()));
        }
        for index in 0..plan.population() {
            let child = index as u32;
            let mut stream = |purpose| supply(purpose, name, child);
            let mut birth = Birth {
                season,
                seed,
                niche: name.clone(),
                child,
                kind: Kind::Baseline,
                parents: vec![],
            };
            children.push(if season == 0 && child == 0 {
                seed::baseline(birth, baseline)
            } else if season == 0 || index >= plan.population() - 2 {
                seed::fresh(
                    birth,
                    baseline,
                    bounds,
                    mutation,
                    &mut stream(Purpose::Fresh),
                )?
            } else {
                let pair = breed::parents(
                    &ranked,
                    plan.parents_top_pct(),
                    &mut stream(Purpose::Parents),
                )
                .ok_or_else(|| Error::Empty(name.clone()))?;
                birth.kind = Kind::Bred;
                birth.parents = pair.map(Genome::hash).to_vec();
                let mixed = breed::mix(pair, &mut stream(Purpose::Mix))?;
                Child {
                    birth,
                    genome: breed::mutate(&mixed, bounds, mutation, &mut stream(Purpose::Mutate))?,
                }
            });
        }
    }
    Ok(children)
}
