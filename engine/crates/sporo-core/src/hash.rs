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
        impl From<Sha256> for $id {
            fn from(hash: Sha256) -> Self {
                Self(hash)
            }
        }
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
    TestKey,
);

/// R-DET-07. The v1 switches are fixed, shared by the tuple and the engine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SandboxSettings {
    pub fuel: u64,
    pub memory_pages: u32,
    pub max_table_elements: u32,
}

impl SandboxSettings {
    pub const RUNTIME: &str = "wasmtime";
    pub const VERSION: &str = "52.0.0";
    pub const COUNT_FUEL: bool = true;
    pub const CANONICAL_NANS: bool = true;
    pub const RELAXED_SIMD: bool = false;
    pub const MEMORY_COW: bool = false;
    pub const EPOCH_INTERRUPTION: bool = true;

    pub const fn new(fuel: u64, memory_pages: u32) -> Self {
        Self {
            fuel,
            memory_pages,
            max_table_elements: 10_000,
        }
    }

    /// The settings on the engine's own Wasmtime.
    pub fn hash(self) -> SettingsHash {
        self.hash_on(Self::VERSION).expect("fixed sandbox tuple")
    }

    /// A fossil names the Wasmtime version that ran it (D-80).
    pub fn hash_on(self, version: &str) -> Result<SettingsHash, TupleError> {
        use Field::{Name, U64};
        hash_tuple(
            "sporo/sandbox/v1",
            &[
                Name(Self::RUNTIME),
                Name(version),
                U64(Self::COUNT_FUEL.into()),
                U64(Self::CANONICAL_NANS.into()),
                U64(Self::RELAXED_SIMD.into()),
                U64(Self::MEMORY_COW.into()),
                U64(Self::EPOCH_INTERRUPTION.into()),
                U64(self.fuel),
                U64(self.memory_pages.into()),
                U64(self.max_table_elements.into()),
            ],
        )
        .map(SettingsHash)
    }

    /// R-STO-02. Machine-specific compilation settings stay out of run identity.
    pub fn run_key(self, body: BodyHash, input: InputHash, senses: SensesHash) -> RunKey {
        RunKey::derive(self.hash(), Self::VERSION, body, input, senses).expect("fixed run tuple")
    }
}

impl RunKey {
    /// A stored season keeps only the hash of its sandbox settings. `version` is the Wasmtime that ran it.
    pub fn derive(
        sandbox: SettingsHash,
        version: &str,
        body: BodyHash,
        input: InputHash,
        senses: SensesHash,
    ) -> Result<Self, TupleError> {
        use Field::{Hash, Name};
        hash_tuple(
            "sporo/run/v1",
            &[
                Hash(body.0),
                Hash(input.0),
                Hash(senses.0),
                Hash(sandbox.0),
                Name(version),
            ],
        )
        .map(Self)
    }
}

impl InputSetHash {
    /// D-74 item 5. Pass the input hashes in case id order.
    pub fn derive(inputs: &[InputHash]) -> Self {
        Self(Sha256::digest(&Self::bytes(inputs)))
    }
    pub fn bytes(inputs: &[InputHash]) -> Vec<u8> {
        let hashes: Vec<_> = inputs.iter().map(|h| format!("\"{}\"", h.0)).collect();
        format!("[{}]", hashes.join(",")).into_bytes()
    }
}

impl TestKey {
    /// D-79. Only the same key may repeat a promotion test (R-STO-08).
    pub fn derive(
        run: Sha256,
        candidate: Sha256,
        set: InputSetHash,
        settings: SettingsHash,
    ) -> Self {
        use Field::Hash;
        Self(
            hash_tuple(
                "sporo/promotion-test/v1",
                &[Hash(run), Hash(candidate), Hash(set.0), Hash(settings.0)],
            )
            .expect("fixed test key tuple"),
        )
    }
}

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
    Ok(Sha256::digest(&tuple_bytes(tag, fields)?))
}

pub fn tuple_bytes(tag: &str, fields: &[Field<'_>]) -> Result<Vec<u8>, TupleError> {
    if !tag.is_ascii() || tag.as_bytes().contains(&0) {
        return Err(TupleError::InvalidTag);
    }
    let mut hash = Vec::new();
    hash.extend(tag.as_bytes());
    hash.extend([0]);
    for field in fields {
        match field {
            Field::U32(n) => hash.extend(n.to_be_bytes()),
            Field::U64(n) => hash.extend(n.to_be_bytes()),
            Field::Name(name) => {
                let len = u8::try_from(name.len()).map_err(|_| TupleError::NameTooLong)?;
                hash.extend([len]);
                hash.extend(name.as_bytes());
            }
            // D-70 uses the entire remaining tuple for a single canonical row.
            Field::Bytes(bytes) => hash.extend_from_slice(bytes),
            Field::Hash(digest) => hash.extend(digest.0),
        }
    }
    Ok(hash)
}

/// D-71. The host hashes the path supplied by the trace import.
pub fn rule_id(path: &str) -> Result<Sha256, TupleError> {
    hash_tuple("sporo/rule/v1", &[Field::Name(path)])
}

impl TemplateHash {
    pub fn derive(manifest: Sha256, wasm: Sha256) -> Self {
        Self(
            hash_tuple(
                "sporo/template/v1",
                &[Field::Hash(manifest), Field::Hash(wasm)],
            )
            .expect("fixed hash fields"),
        )
    }
}
impl BodyHash {
    pub fn derive(template: TemplateHash, baseline: Sha256, genome: GenomeHash) -> Self {
        Self(Sha256::digest(&Self::bytes(template, baseline, genome)))
    }
    pub fn bytes(template: TemplateHash, baseline: Sha256, genome: GenomeHash) -> Vec<u8> {
        tuple_bytes(
            "sporo/body/v1",
            &[
                Field::Hash(template.0),
                Field::Hash(baseline),
                Field::Hash(genome.0),
            ],
        )
        .expect("fixed hash fields")
    }
}

/// D-63, D-72. The minimum enters as its exact binary64 bits.
pub fn test_settings_hash(
    resamples: u64,
    lower_index: u64,
    minimum: f64,
    per_stratum: u64,
    total: u64,
    judge_version: u64,
) -> SettingsHash {
    SettingsHash(
        hash_tuple(
            "sporo/test/v1",
            &[
                Field::U64(resamples),
                Field::U64(lower_index),
                Field::U64(minimum.to_bits()),
                Field::U64(per_stratum),
                Field::U64(total),
                Field::U64(judge_version),
            ],
        )
        .expect("fixed test settings schema"),
    )
}
