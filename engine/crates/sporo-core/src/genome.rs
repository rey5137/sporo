//! Named numeric genes and their order-independent identity (R-IFC-03, D-62).

use crate::hash::{Field, GenomeHash, TupleError, hash_tuple};
use std::collections::{BTreeMap, btree_map::Entry};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeneValue {
    Int(i64),
    Float(u64),
    Choice(u32),
}

impl From<f64> for GeneValue {
    fn from(value: f64) -> Self {
        Self::Float(value.to_bits())
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum GenomeError {
    DuplicateName(String),
    NonFinite(String),
    Tuple(TupleError),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Genome {
    genes: BTreeMap<String, GeneValue>,
    hash: GenomeHash,
}

impl Genome {
    pub fn new(
        entries: impl IntoIterator<Item = (impl Into<String>, GeneValue)>,
    ) -> Result<Self, GenomeError> {
        let mut genes = BTreeMap::new();
        for (name, value) in entries {
            let name = name.into();
            if matches!(value, GeneValue::Float(bits) if !f64::from_bits(bits).is_finite()) {
                return Err(GenomeError::NonFinite(name));
            }
            match genes.entry(name) {
                Entry::Vacant(entry) => {
                    entry.insert(value);
                }
                Entry::Occupied(entry) => {
                    return Err(GenomeError::DuplicateName(entry.key().clone()));
                }
            }
        }

        let mut fields = Vec::with_capacity(1 + 3 * genes.len());
        fields.push(Field::U64(genes.len() as u64));
        for (name, value) in &genes {
            let (kind, bits) = match *value {
                GeneValue::Int(n) => ("int", n as u64),
                GeneValue::Choice(index) => ("choice", u64::from(index)),
                GeneValue::Float(bits) => ("float", bits),
            };
            fields.extend([Field::Name(name), Field::Name(kind), Field::U64(bits)]);
        }
        let hash = hash_tuple("sporo/genome/v1", &fields).map_err(GenomeError::Tuple)?;
        Ok(Self {
            genes,
            hash: GenomeHash(hash),
        })
    }

    /// D-71, D-72. Compare genomes for the same compiled template.
    pub fn changed_items(&self, baseline: &Self) -> Result<usize, &'static str> {
        if !self.genes.keys().eq(baseline.genes.keys()) {
            return Err("different gene paths");
        }
        let mut items = std::collections::BTreeSet::new();
        for (path, value) in &self.genes {
            let mut parts = path.split('.');
            let (Some(table), Some(id), Some(gene), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return Err("invalid gene path");
            };
            crate::plan::gene_path(table, id, gene)?;
            if *value != baseline.genes[path] {
                items.insert((table, id));
            }
        }
        Ok(items.len())
    }

    pub fn genes(&self) -> &BTreeMap<String, GeneValue> {
        &self.genes
    }

    pub fn hash(&self) -> GenomeHash {
        self.hash
    }
}
