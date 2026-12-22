//! Canonical archive blob and version-first reader (R-IFC-09, R-ARC-06, D-73).
use super::{Birth, Bounds, Elite, Error, Genome, Niches, Rank, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sporo_core::{
    genome::GeneValue,
    hash::{Sha256, StateHash},
    json::{canonical_json, parse},
    wire::encode_large_integers,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    format: u32,
    organ: String,
    archives: BTreeMap<String, BTreeMap<u8, Saved>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    birth: Birth,
    genes: BTreeMap<String, Value>,
    changed: usize,
    overall: f64,
    score: f64,
}

impl From<&Elite> for Saved {
    fn from(e: &Elite) -> Self {
        let genes = e
            .genome
            .genes()
            .iter()
            .map(|(path, value)| {
                let GeneValue::Int(n) = value else {
                    unreachable!("validated archive")
                };
                let mut v = Value::from(*n);
                encode_large_integers(&mut v);
                (path.clone(), v)
            })
            .collect();
        Self {
            birth: e.birth.clone(),
            genes,
            changed: e.local.changed,
            overall: e.overall,
            score: e.local.score,
        }
    }
}

impl Saved {
    fn restore(self) -> Result<Elite> {
        let entries = self
            .genes
            .into_iter()
            .map(|(path, v)| {
                let n = v
                    .as_i64()
                    .or_else(|| v.as_str()?.parse().ok())
                    .ok_or(Error::State)?;
                Ok((path, GeneValue::Int(n)))
            })
            .collect::<Result<Vec<_>>>()?;
        let genome = Genome::new(entries).map_err(|_| Error::State)?;
        let local = Rank {
            score: self.score,
            changed: self.changed,
            hash: genome.hash(),
        };
        Ok(Elite {
            birth: self.birth,
            genome,
            overall: self.overall,
            local,
        })
    }
}

impl Niches {
    pub fn blob(&self) -> Result<(StateHash, Vec<u8>)> {
        let archives = self
            .archives
            .iter()
            .map(|(name, cells)| {
                let saved = cells.iter().map(|(&i, e)| (i, Saved::from(e))).collect();
                (name.clone(), saved)
            })
            .collect();
        let state = State {
            format: 1,
            organ: "niches".into(),
            archives,
        };
        let raw = serde_json::to_vec(&state).map_err(|_| Error::State)?;
        let bytes =
            canonical_json(&parse(&raw).map_err(|_| Error::State)?).map_err(|_| Error::State)?;
        Ok((StateHash(Sha256::digest(&bytes)), bytes))
    }

    pub fn read(
        bytes: &[u8],
        baseline: &Genome,
        bounds: &Bounds,
        values: &[String],
    ) -> Result<Self> {
        let value: Value = serde_json::from_slice(bytes).map_err(|_| Error::State)?;
        if value["format"].as_u64() != Some(1) {
            return Err(Error::Format(format!("niches format {}", value["format"])));
        }
        let state: State = serde_json::from_value(value).map_err(|_| Error::State)?;
        let mut result = Self::new(baseline, bounds, values)?;
        if state.organ != "niches" || !state.archives.keys().eq(result.archives.keys()) {
            return Err(Error::State);
        }
        let mut seeds = BTreeMap::new();
        for (name, cells) in state.archives {
            let mut slots = BTreeSet::new();
            for (index, saved) in cells {
                let elite = saved.restore()?;
                let birth = &elite.birth;
                if birth.niche != name
                    || *seeds.entry(birth.season).or_insert(birth.seed) != birth.seed
                    || result.cell(&elite)? != index
                    || !slots.insert((birth.season, birth.child))
                {
                    return Err(Error::State);
                }
                result
                    .archives
                    .get_mut(&name)
                    .ok_or(Error::State)?
                    .insert(index, elite);
            }
        }
        // Re-encoding also excludes alternate decimal spellings and duplicate keys.
        if result.blob()?.1 != bytes {
            return Err(Error::State);
        }
        Ok(result)
    }
}
