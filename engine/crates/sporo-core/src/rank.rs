//! Shared best-first order for the judge and niche archives (D-72, D-73).
use crate::hash::GenomeHash;
use std::cmp::Ordering;

pub trait Offer {
    fn overall_score(&self) -> f64;
    fn niche_score(&self, name: &str) -> Option<f64>;
    fn changed(&self) -> usize;
    fn hash(&self) -> GenomeHash;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rank {
    pub score: f64,
    pub changed: usize,
    pub hash: GenomeHash,
}

impl Rank {
    pub fn of(offer: &(impl Offer + ?Sized), niche: Option<&str>) -> Option<Self> {
        let score = match niche {
            Some(name) => offer.niche_score(name)?,
            None => offer.overall_score(),
        };
        score.is_finite().then(|| Self {
            score: if score == 0.0 { 0.0 } else { score },
            changed: offer.changed(),
            hash: offer.hash(),
        })
    }

    pub fn best_first(&self, other: &Self) -> Ordering {
        other
            .score
            .partial_cmp(&self.score)
            .expect("finite scores")
            .then_with(|| self.changed.cmp(&other.changed))
            .then_with(|| self.hash.cmp(&other.hash))
    }
}
