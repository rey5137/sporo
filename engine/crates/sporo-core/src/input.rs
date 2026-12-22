//! Seeded input cases and their fixed units (D-56, D-70, RFC 0002).
use crate::decimal::Seed;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub id: String,
    pub tags: BTreeMap<String, String>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub case: String,
    pub seed: Seed,
    pub input: Value,
    pub units: Vec<Unit>,
}

impl Case {
    /// Parse the fixture and import formats together. Leave the exact hash payload in data (D-70).
    pub fn parse_row(data: &mut Value) -> Result<(Self, Option<Value>), String> {
        let split = data
            .as_object_mut()
            .ok_or("expected a case object")?
            .remove("split");
        let id = data["case"].as_str().unwrap_or("missing case");
        let case: Self = serde_json::from_value(data.clone()).map_err(|e| format!("{id} {e}"))?;
        case.validate_structure()?;
        Ok((case, split))
    }

    /// The identity an exported row's set had before import (D-60).
    pub fn set_hash(&self) -> Option<&str> {
        self.input["set_hash"].as_str()
    }

    /// Manifest-independent checks shared by import and simulation (D-70).
    pub fn validate_structure(&self) -> Result<(), String> {
        if self.case.len() != 64
            || !self
                .case
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9'|b'a'..=b'f'))
            || self.units.is_empty()
        {
            return Err(format!("{} invalid case hash or missing units", self.case));
        }
        let mut ids = BTreeSet::new();
        for unit in &self.units {
            if unit.id.is_empty() || !ids.insert(&unit.id) {
                return Err(format!(
                    "{} empty or duplicate unit id {}",
                    self.case, unit.id
                ));
            }
        }
        Ok(())
    }
}
