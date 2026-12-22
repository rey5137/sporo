//! Pure variation and saved niche archives (R-M1-04, R-ARC-06, D-73).
use std::{collections::BTreeMap, ops::RangeInclusive};

pub type Bounds = BTreeMap<String, RangeInclusive<i64>>;

#[derive(Debug, PartialEq)]
pub enum Error {
    Paths,
    Gene(String),
    Empty(String),
    Niche(String),
    Duplicate(String, u32),
    Offer,
    Format(String),
    State,
}

type Result<T> = std::result::Result<T, Error>;

pub mod breed;
pub mod niches;
pub mod population;
pub mod seed;
