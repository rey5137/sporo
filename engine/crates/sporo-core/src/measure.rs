//! Owner checks and measurements on a loaded candidate and table (D-56, D-72).
pub use serde_json::Value;

pub trait MeasureSet {
    type Error;

    /// A failed check returns its reason. Errors stop the evaluation.
    fn check(
        &mut self,
        name: &str,
        params: &Value,
        baseline: &Value,
    ) -> Result<Option<String>, Self::Error>;
    fn measure(&mut self, name: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>, Self::Error>;
    fn measure_output(&mut self, name: &str, baseline: &Value) -> Result<f64, Self::Error>;
}
