//! RFC 0002. The CLI supplies the format-1 manifest validated by sporo-plan.
mod check;
mod process;
mod simulator;
pub use simulator::{ProcessSimulator, Table};
pub use sporo_core::input::{Case, Unit};
mod identity;
mod wire;
pub use identity::{Habitat, Ids, protected_path};
use std::fmt;
pub use wire::{canonical, decode};

#[derive(Debug)]
pub enum Error {
    Setup(String),
    Case(String),
    InfraError(String),
    Determinism(String),
}
type Result<T> = std::result::Result<T, Error>;
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setup(s) => write!(f, "SP0051 {s}"),
            Self::Case(s) => write!(f, "SP0050 {s}"),
            Self::InfraError(s) => write!(f, "SP0052 InfraError {s}"),
            Self::Determinism(s) => write!(f, "SP0053 {s}"),
        }
    }
}
impl std::error::Error for Error {}
