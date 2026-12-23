//! Parent selection, whole-item inheritance and bounded steps (D-51, D-71, D-73, D-90).
use crate::{Bounds, Error, Result, niches::Elite};
use sporo_core::{
    genome::{GeneValue, Genome},
    streams::Stream,
};

pub fn parents<'a>(ranked: &[&'a Elite], pct: u8, draws: &mut Stream) -> Option<[&'a Genome; 2]> {
    let k = (ranked.len() * usize::from(pct))
        .div_ceil(100)
        .max(2)
        .min(ranked.len());
    let (a, b) = match k {
        0 => return None,
        1 => (0, 0),
        _ => {
            let a = draws.below(k as u32);
            let b = if k == 2 {
                1 - a
            } else {
                let b = draws.below(k as u32 - 1);
                b + u32::from(b >= a)
            };
            (a as usize, b as usize)
        }
    };
    Some([ranked[a].genome(), ranked[b].genome()])
}

pub fn mix([a, b]: [&Genome; 2], draws: &mut Stream) -> Result<Genome> {
    a.changed_items(b).map_err(|_| Error::Paths)?;
    // D-71: '.' precedes every legal segment byte. Prefixes sort first, so
    // full path order already visits items, then genes, in byte order.
    let mut last = None;
    let mut first = false;
    Genome::new(a.genes().iter().map(|(path, &value)| {
        let item = path.rsplit_once('.').expect("validated path").0;
        if last != Some(item) {
            first = draws.below(2) == 0;
            last = Some(item);
        }
        (path.clone(), if first { value } else { b.genes()[path] })
    }))
    .map_err(|_| Error::Paths)
}

pub(crate) fn validate(source: &Genome, bounds: &Bounds) -> Result<()> {
    if source.genes().is_empty()
        || source.genes().len() > u32::MAX as usize
        || !source.genes().keys().eq(bounds.keys())
    {
        return Err(Error::Paths);
    }
    for (path, value) in source.genes() {
        if !matches!(value, GeneValue::Int(n) if bounds[path].contains(n)) {
            return Err(Error::Gene(path.clone()));
        }
    }
    Ok(())
}

/// How often a gene changes and how far it may move, both in percent (D-73, D-90).
#[derive(Clone, Copy)]
pub struct Mutation {
    pub chance_pct: u8,
    /// Of the gene's range.
    pub step_pct: u8,
}

pub fn mutate(
    source: &Genome,
    bounds: &Bounds,
    mutation: Mutation,
    draws: &mut Stream,
) -> Result<Genome> {
    validate(source, bounds)?;
    let mut genes = source.genes().clone();
    let step = |path: &String, value: &mut GeneValue, draws: &mut Stream| {
        let GeneValue::Int(n) = value else {
            unreachable!("validated integer")
        };
        let range = &bounds[path];
        let (lo, hi) = (i128::from(*range.start()), i128::from(*range.end()));
        let limit = ((hi - lo) * i128::from(mutation.step_pct) / 100).clamp(1, u32::MAX.into());
        let sign = if draws.below(2) == 0 { -1 } else { 1 };
        let size = 1 + i128::from(draws.below(limit as u32));
        *n = (i128::from(*n) + sign * size).clamp(lo, hi) as i64;
    };
    let mut selected = false;
    for (path, value) in &mut genes {
        if draws.below(100) < u32::from(mutation.chance_pct) {
            selected = true;
            step(path, value, draws);
        }
    }
    if !selected {
        let index = draws.below(genes.len() as u32);
        let (path, value) = genes.iter_mut().nth(index as usize).expect("bounded index");
        step(path, value, draws);
    }
    Genome::new(genes).map_err(|_| Error::Paths)
}
