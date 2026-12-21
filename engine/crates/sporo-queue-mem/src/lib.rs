//! In-memory fenced jobs (R-SCL-01, R-SCL-02).
use sporo_core::{
    hash::{JobKey, Sha256},
    store::*,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Queue(BTreeMap<JobKey, (Sha256, Job)>);
impl JobQueue for Queue {
    fn enqueue(&mut self, season: Sha256, key: JobKey) -> Result<Job> {
        let (owner, job) = self.0.entry(key).or_insert((season, Job::NEW));
        if *owner != season {
            return Err(Error::InvalidTransition);
        }
        Ok(*job)
    }
    fn apply(
        &mut self,
        season: Sha256,
        key: JobKey,
        attempt: u64,
        now: i64,
        action: Action,
    ) -> Result<Transition> {
        let (owner, job) = self.0.get_mut(&key).ok_or(Error::Missing)?;
        if *owner != season {
            return Err(Error::InvalidTransition);
        }
        let change = job.transition(key, season, attempt, now, action)?;
        *job = change.job;
        Ok(change)
    }
}

/// AC-M1-12
#[test]
fn fenced_jobs() {
    sporo_conformance::queue(Queue::default)
}
