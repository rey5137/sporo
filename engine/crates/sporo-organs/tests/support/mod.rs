//! Small integer populations and independent offers for AC-M1-16, AC-M1-36.
use sporo_core::{
    genome::{GeneValue, Genome},
    hash::{GenomeHash, Sha256},
    rank::Offer,
    streams::SeasonSeed,
};
use sporo_organs::population::{Birth, Child, Kind};

pub fn genome(n: usize, changed: usize, value: i64) -> Genome {
    Genome::new((0..n).map(|i| {
        (
            format!("items.{i}.x"),
            GeneValue::Int(if i < changed { value } else { 0 }),
        )
    }))
    .unwrap()
}

pub struct Record(pub Child, pub f64, pub f64, pub usize, pub GenomeHash);
impl Offer for Record {
    fn overall_score(&self) -> f64 {
        self.1
    }
    fn niche_score(&self, name: &str) -> Option<f64> {
        (name == self.0.birth.niche).then_some(self.2)
    }
    fn changed(&self) -> usize {
        self.3
    }
    fn hash(&self) -> GenomeHash {
        self.4
    }
}
impl Record {
    pub fn offer(&self) -> (&Child, &dyn Offer) {
        (&self.0, self)
    }
}
pub fn record(base: &Genome, name: &str, child: u32, g: Genome, score: f64) -> Record {
    let changed = g.changed_items(base).unwrap();
    let hash = g.hash();
    let birth = Birth {
        season: 0,
        seed: SeasonSeed(Sha256([0; 32])),
        niche: name.into(),
        child,
        kind: if child == 0 {
            Kind::Baseline
        } else {
            Kind::Fresh
        },
        parents: if child == 0 {
            vec![]
        } else {
            vec![base.hash()]
        },
    };
    Record(Child { birth, genome: g }, score, score, changed, hash)
}
