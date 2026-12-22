//! Independent ten-cell archives and the cross-niche proposal (R-ORG-11, D-73).
use crate::{
    Bounds, Error, Result, breed,
    population::{Birth, Child, Kind},
};
use sporo_core::{
    genome::Genome,
    rank::{Offer, Rank},
};
use std::collections::{BTreeMap, BTreeSet};

mod state;

#[derive(Debug, Clone, PartialEq)]
pub struct Elite {
    genome: Genome,
    birth: Birth,
    overall: f64,
    pub(crate) local: Rank,
}

impl Elite {
    pub fn genome(&self) -> &Genome {
        &self.genome
    }
    pub fn birth(&self) -> &Birth {
        &self.birth
    }
    pub fn overall(&self) -> f64 {
        self.overall
    }
    pub fn rank(&self) -> Rank {
        self.local
    }
    fn overall_rank(&self) -> Rank {
        Rank {
            score: self.overall,
            ..self.local
        }
    }
    fn age(&self) -> (u32, &str, u32) {
        (self.birth.season, &self.birth.niche, self.birth.child)
    }
}

type Archive = BTreeMap<u8, Elite>;

#[derive(Debug, Clone, PartialEq)]
pub struct Niches {
    pub(crate) baseline: Genome,
    pub(crate) bounds: Bounds,
    items: usize,
    pub(crate) archives: BTreeMap<String, Archive>,
}

fn names(values: &[String]) -> BTreeSet<String> {
    if values.is_empty() {
        BTreeSet::from([String::new()])
    } else {
        values.iter().cloned().collect()
    }
}

impl Niches {
    pub fn new(baseline: &Genome, bounds: &Bounds, values: &[String]) -> Result<Self> {
        baseline.changed_items(baseline).map_err(|_| Error::Paths)?;
        breed::validate(baseline, bounds)?;
        let items = baseline
            .genes()
            .keys()
            .filter_map(|p| p.rsplit_once('.').map(|x| x.0))
            .collect::<BTreeSet<_>>()
            .len();
        if items == 0
            || values.iter().any(String::is_empty)
            || names(values).len() != values.len().max(1)
        {
            return Err(Error::Paths);
        }
        let archives = names(values)
            .into_iter()
            .map(|name| (name, Archive::new()))
            .collect();
        Ok(Self {
            baseline: baseline.clone(),
            bounds: bounds.clone(),
            items,
            archives,
        })
    }

    pub(crate) fn check_names(&self, values: &[String]) -> Result<()> {
        if self.archives.keys().eq(names(values).iter()) {
            Ok(())
        } else {
            Err(Error::State)
        }
    }

    pub fn archive(&self, name: &str) -> Option<&BTreeMap<u8, Elite>> {
        self.archives.get(name)
    }

    fn cell(&self, elite: &Elite) -> Result<u8> {
        let birth = &elite.birth;
        let genome = &elite.genome;
        breed::validate(genome, &self.bounds)?;
        let changed = genome
            .changed_items(&self.baseline)
            .map_err(|_| Error::Paths)?;
        let lineage = match birth.kind {
            Kind::Baseline => {
                birth.season == 0 && birth.child == 0 && changed == 0 && birth.parents.is_empty()
            }
            Kind::Fresh => {
                (birth.season != 0 || birth.child != 0) && birth.parents == [self.baseline.hash()]
            }
            Kind::Bred => birth.season != 0 && birth.parents.len() == 2,
        };
        if !lineage
            || elite.local.hash != genome.hash()
            || elite.local.changed != changed
            || !elite.overall.is_finite()
            || !elite.local.score.is_finite()
            || (birth.niche.is_empty() && elite.local.score != elite.overall)
        {
            return Err(Error::Offer);
        }
        Ok((changed * 10 / self.items).min(9) as u8)
    }

    /// Apply one season atomically. A repeated slot is an error even if its first offer lost.
    pub fn update<'a, T: Offer + ?Sized + 'a>(
        &self,
        offers: impl IntoIterator<Item = (&'a Child, &'a T)>,
    ) -> Result<Self> {
        let mut slots = BTreeMap::new();
        let mut season = None;
        for (child, offer) in offers {
            let b = &child.birth;
            if *season.get_or_insert((b.season, b.seed)) != (b.season, b.seed) {
                return Err(Error::Offer);
            }
            if slots.insert((&b.niche, b.child), (child, offer)).is_some() {
                return Err(Error::Duplicate(b.niche.clone(), b.child));
            }
        }
        if let Some((number, _)) = season
            && self
                .archives
                .values()
                .flat_map(|a| a.values())
                .any(|e| e.birth.season >= number)
        {
            return Err(Error::Offer);
        }
        let mut next = self.clone();
        for ((name, _), (child, offer)) in slots {
            let archive = next
                .archives
                .get_mut(name)
                .ok_or_else(|| Error::Niche(name.clone()))?;
            let overall = Rank::of(offer, None).ok_or(Error::Offer)?;
            let local = if name.is_empty() {
                overall
            } else {
                Rank::of(offer, Some(name)).ok_or(Error::Offer)?
            };
            let elite = Elite {
                genome: child.genome.clone(),
                birth: child.birth.clone(),
                overall: overall.score,
                local,
            };
            let cell = self.cell(&elite)?;
            if archive.get(&cell).is_none_or(|old| {
                old.local.hash != local.hash && local.best_first(&old.local).is_lt()
            }) {
                archive.insert(cell, elite);
            }
        }
        Ok(next)
    }

    pub fn proposal(&self) -> Option<&Elite> {
        self.archives
            .values()
            .flat_map(|a| a.values())
            .min_by(|a, b| {
                a.overall_rank()
                    .best_first(&b.overall_rank())
                    .then_with(|| a.age().cmp(&b.age()))
            })
    }
}
