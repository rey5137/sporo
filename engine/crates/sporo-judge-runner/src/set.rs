//! One promotion set read from the vault, with every check that needs no owner call (R-M1-03, D-79).
use crate::{Because, Outcome, refuse};
use sporo_core::{
    hash::{InputHash, InputSetHash, Sha256},
    input::Case,
    plan::Plan,
    promotion::Refusal,
    store::Error,
    wire::decode,
};
use sporo_habitat::Habitat;
use sporo_judge::SizeError;
use sporo_promotion_cap::PromotionCap;
use sporo_store_fs::Vault;
use sporo_store_sqlite::claims::Contents;
use std::collections::{BTreeMap, BTreeSet};

pub struct Set {
    pub hash: InputSetHash,
    pub cases: Vec<Case>,
    pub contents: Contents,
}

impl Set {
    /// Leave out the inputs `spent` names. Their rows still have to be readable.
    pub fn read(
        cap: &PromotionCap,
        vault: &Vault,
        inputs: &[(InputHash, Sha256)],
        spent: impl Fn(&Case) -> Outcome<bool>,
    ) -> Outcome<Self> {
        let mut cases = vec![];
        let mut hashes = vec![];
        let mut units = BTreeSet::new();
        let mut names = BTreeSet::new();
        for &(input, row) in inputs {
            let bytes = match vault.get(cap, row) {
                Err(e @ (Error::Missing | Error::Corrupt)) => {
                    return refuse(Refusal::Reimport, format!("vault row {row}: {e:?}"));
                }
                bytes => bytes.because(Refusal::Store)?,
            };
            let mut data = decode(&bytes).because(Refusal::Inputs)?;
            let (case, _) = Case::parse_row(&mut data).because(Refusal::Inputs)?;
            if spent(&case)? {
                continue;
            }
            units.extend(case.units.iter().map(|u| u.id.clone()));
            names.extend(case.set_hash().map(str::to_owned));
            hashes.push(input);
            cases.push(case);
        }
        Ok(Self {
            hash: InputSetHash::derive(&hashes),
            cases,
            contents: Contents {
                unclaimed: inputs.iter().map(|(input, _)| *input).collect(),
                inputs: hashes,
                units,
                names,
            },
        })
    }

    pub fn validate(&self, habitat: &Habitat, plan: &Plan) -> Outcome<()> {
        habitat.validate(&self.cases).because(Refusal::Inputs)?;
        let (tag, names) = plan.niches();
        let mut strata: BTreeMap<String, BTreeSet<&str>> =
            names.iter().map(|n| (n.clone(), BTreeSet::new())).collect();
        if tag.is_none() {
            strata.insert("all".into(), BTreeSet::new());
        }
        for unit in self.cases.iter().flat_map(|c| &c.units) {
            let name = match tag {
                Some(tag) => unit.tags.get(tag).map(String::as_str),
                None => Some("all"),
            };
            let Some(units) = name.and_then(|n| strata.get_mut(n)) else {
                return refuse(Refusal::Inputs, format!("unit {} has no stratum", unit.id));
            };
            units.insert(&unit.id);
        }
        let counts = strata.into_iter().map(|(n, u)| (n, u.len())).collect();
        sporo_judge::check_sizes(&counts).or_else(|e| {
            let category = match e {
                SizeError::Stratum(..) => Refusal::Stratum,
                SizeError::Total(_) => Refusal::Total,
            };
            refuse(category, format!("{e:?}"))
        })
    }
}
