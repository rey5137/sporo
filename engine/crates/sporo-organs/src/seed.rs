//! Baseline and fresh births (R-SEA-03, D-73).
use crate::{
    Bounds, Result,
    breed::{self, Mutation},
    population::{Birth, Child, Kind},
};
use sporo_core::{genome::Genome, streams::Stream};

pub(crate) fn baseline(birth: Birth, genome: &Genome) -> Child {
    Child {
        birth,
        genome: genome.clone(),
    }
}

pub(crate) fn fresh(
    mut birth: Birth,
    baseline: &Genome,
    bounds: &Bounds,
    mutation: Mutation,
    draws: &mut Stream,
) -> Result<Child> {
    birth.kind = Kind::Fresh;
    birth.parents.push(baseline.hash());
    Ok(Child {
        birth,
        genome: breed::mutate(baseline, bounds, mutation, draws)?,
    })
}
