//! Spawn the private promotion runner and read its closed reply (INV-2, D-79).
use sporo_core::{
    hash::Sha256,
    promotion::{Action, Refusal, Reply, Request},
};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

pub struct Judge<'a> {
    pub root: &'a Path,
    pub simulator: &'a str,
    pub run: Sha256,
}

/// The runner resolves the simulator's command by PATH, as the search did. It gets nothing else.
#[cfg(not(windows))]
const ENVIRONMENT: &[&str] = &["PATH", "TMPDIR"];
#[cfg(windows)]
const ENVIRONMENT: &[&str] = &["PATH", "SystemRoot", "TEMP", "TMP"];

fn explain(code: &str) -> String {
    let help = sporo_plan::HELP.iter().find(|(c, _)| *c == code);
    format!("{code} {}", help.expect("listed code").1)
}

fn code(category: Refusal) -> &'static str {
    match category {
        Refusal::Spent => "SP0059",
        Refusal::Stratum => "SP0067",
        Refusal::Total => "SP0068",
        Refusal::Run => "SP0076",
        Refusal::Identity => "SP0077",
        Refusal::Reimport => "SP0078",
        Refusal::Inputs => "SP0079",
        Refusal::Claimed => "SP0080",
        Refusal::Record => "SP0081",
        Refusal::Simulator => "SP0082",
        Refusal::Store => "SP0083",
        Refusal::Internal => "SP0084",
        Refusal::Expired => "SP0085",
    }
}

#[test]
fn every_refusal_has_a_distinct_message() {
    let messages: std::collections::BTreeSet<_> =
        Refusal::ALL.iter().map(|&r| explain(code(r))).collect();
    assert_eq!(messages.len(), Refusal::ALL.len());
}

impl Judge<'_> {
    /// Return the reply unless it is a refusal.
    pub fn ask(&self, action: Action) -> Result<Reply, String> {
        let root = self
            .root
            .to_str()
            .ok_or("sporo:1: SP0006 project path must be UTF-8")?;
        let request = Request {
            root: root.into(),
            simulator: self.simulator.into(),
            run: self.run,
            action,
        };
        let reply = spawn(&request.bytes()).map_err(|e| format!("{} ({e})", explain("SP0084")))?;
        match (action, reply) {
            (_, Reply::Refused(category)) => Err(explain(code(category))),
            (Action::Check, Reply::Tested(_)) | (Action::Test { .. }, Reply::Ready) => {
                Err(format!("{} (reply to another action)", explain("SP0084")))
            }
            (_, reply) => Ok(reply),
        }
    }
}

fn spawn(request: &[u8]) -> Result<Reply, String> {
    let name = format!("sporo-judge-runner{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .map_err(|e| e.to_string())?
        .with_file_name(name);
    let mut command = Command::new(path);
    command.env_clear();
    for key in ENVIRONMENT {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Dropping the pipe ends the request. A runner that died early reports through its status.
    let sent = child.stdin.take().map(|mut pipe| pipe.write_all(request));
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() || !matches!(sent, Some(Ok(()))) {
        return Err(output.status.to_string());
    }
    Reply::read(&output.stdout).ok_or_else(|| "invalid reply".into())
}
