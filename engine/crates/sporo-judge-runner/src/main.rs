//! The private promotion runner (R-SEA-09, R-SEC-04, INV-2, D-79).
//!
//! One request arrives on stdin and one closed reply leaves on stdout. Details of a refusal stay in the vault.
use sporo_core::promotion::{Refusal, Reply, Request};
use std::{
    io::{Read, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    process::ExitCode,
};

mod outputs;
mod set;
mod trial;

/// A category for the caller and the reason, for the vault only.
#[derive(Debug)]
struct Failure(Refusal, String);
type Outcome<T> = Result<T, Failure>;

/// Attach a category to an error.
trait Because<T> {
    fn because(self, category: Refusal) -> Outcome<T>;
}
impl<T, E: std::fmt::Debug> Because<T> for Result<T, E> {
    fn because(self, category: Refusal) -> Outcome<T> {
        self.map_err(|e| Failure(category, format!("{e:?}")))
    }
}
fn refuse<T>(category: Refusal, reason: impl Into<String>) -> Outcome<T> {
    Err(Failure(category, reason.into()))
}

const MAX_REQUEST: u64 = 1024 * 1024;

fn answer() -> Reply {
    let mut bytes = vec![];
    let read = std::io::stdin().take(MAX_REQUEST).read_to_end(&mut bytes);
    match read.ok().and_then(|_| Request::read(&bytes)) {
        Some(request) => trial::answer(&request),
        None => Reply::Refused(Refusal::Internal),
    }
}

fn main() -> ExitCode {
    // A panic message could quote a promotion row.
    std::panic::set_hook(Box::new(|_| {}));
    let reply = catch_unwind(AssertUnwindSafe(answer)).unwrap_or(Reply::Refused(Refusal::Internal));
    let mut out = std::io::stdout();
    match out.write_all(&reply.bytes()).and_then(|_| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
