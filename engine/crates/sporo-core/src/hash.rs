//! Raw and domain-specific SHA-256 digests, including D-62 tuple framing (R-DET-01).

use sha2::Digest;
use std::fmt;

/// The domain is part of the type (architecture §3.2).
///
/// ```compile_fail
/// use sporo_core::hash::{GenomeHash, InputHash, Sha256};
/// let genome = GenomeHash(Sha256::digest(b"genes"));
/// let input: InputHash = genome;
/// ```
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Sha256(pub [u8; 32]);

impl Sha256 {
    pub fn digest(bytes: &[u8]) -> Self {
        Self(sha2::Sha256::digest(bytes).into())
    }
}

impl fmt::Display for Sha256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

macro_rules! identities {
    ($($id:ident),+ $(,)?) => {$(
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
        pub struct $id(pub Sha256);
    )+};
}

identities!(
    PlanHash,
    BodyPlanHash,
    ScorePlanHash,
    TemplateHash,
    GenomeHash,
    SourceHash,
    BuildKey,
    BodyHash,
    InputHash,
    InputSetHash,
    SensesHash,
    SettingsHash,
    RunKey,
    SimId,
    MeasureId,
    ResultKey,
    ScoreKey,
    StateHash,
    PromptHash,
    JobKey,
    BundleHash,
);

impl ResultKey {
    /// R-STO-07. The simulator and the store must agree on the tuple framing.
    pub fn derive(output: Sha256, case: Sha256, simulator: SimId, settings: SettingsHash) -> Self {
        use Field::Hash;
        Self(
            hash_tuple(
                "sporo/result/v1",
                &[
                    Hash(output),
                    Hash(case),
                    Hash(simulator.0),
                    Hash(settings.0),
                ],
            )
            .expect("fixed result tuple"),
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Field<'a> {
    U32(u32),
    U64(u64),
    Name(&'a str),
    Bytes(&'a [u8]),
    Hash(Sha256),
}

#[derive(Debug, PartialEq, Eq)]
pub enum TupleError {
    InvalidTag,
    NameTooLong,
}

/// Supply the versioned tag without the terminator. The tag fixes the field schema.
pub fn hash_tuple(tag: &str, fields: &[Field<'_>]) -> Result<Sha256, TupleError> {
    if !tag.is_ascii() || tag.as_bytes().contains(&0) {
        return Err(TupleError::InvalidTag);
    }
    let mut hash = sha2::Sha256::new();
    hash.update(tag.as_bytes());
    hash.update([0]);
    for field in fields {
        match field {
            Field::U32(n) => hash.update(n.to_be_bytes()),
            Field::U64(n) => hash.update(n.to_be_bytes()),
            Field::Name(name) => {
                let len = u8::try_from(name.len()).map_err(|_| TupleError::NameTooLong)?;
                hash.update([len]);
                hash.update(name.as_bytes());
            }
            // D-70 uses the entire remaining tuple for a single canonical row.
            Field::Bytes(bytes) => hash.update(bytes),
            Field::Hash(digest) => hash.update(digest.0),
        }
    }
    Ok(Sha256(hash.finalize().into()))
}
