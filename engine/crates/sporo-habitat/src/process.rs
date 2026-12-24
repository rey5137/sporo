//! RFC 0002 §3. Pipe workers keep reads and writes under one deadline and watch stdout until EOF.
use crate::{Error, Habitat, Result, canonical, decode};
use serde_json::Value;
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
#[cfg(unix)]
use std::{
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
};

const MAX_LINE: usize = 64 * 1024 * 1024;
const TAIL: usize = 64 * 1024;
struct Scratch(PathBuf);
impl Scratch {
    fn create() -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let dir = std::env::temp_dir().join(format!(
                "sporo-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) struct Process {
    child: Child,
    diagnostics: bool,
    _dir: Scratch,
    seq: u32,
    pub peer_case: Option<String>,
    pub batch_timeout: bool,
    pending: Arc<AtomicBool>,
    pipes: Option<Pipes>,
    input: Option<Sender<Vec<u8>>>,
    output: Receiver<Result<Vec<u8>>>,
    stderr: Arc<Mutex<VecDeque<u8>>>,
}
struct Pipes {
    input: thread::JoinHandle<()>,
    output: thread::JoinHandle<Result<()>>,
    log: thread::JoinHandle<()>,
    #[cfg(unix)]
    cancel: [UnixStream; 3],
}

// A detached helper can inherit any descriptor. Socket pairs let us interrupt
// even a blocked read or write without waiting for the helper to close its end.
#[cfg(unix)]
fn pipe() -> Result<(Stdio, UnixStream, UnixStream)> {
    let (local, remote) = UnixStream::pair().map_err(infra)?;
    let cancel = local.try_clone().map_err(infra)?;
    Ok((Stdio::from(OwnedFd::from(remote)), local, cancel))
}

// D-78. Avoid constructing a second tree for a large summary when serde_json already
// writes the canonical form. Strings use the same escaping as the core JSON writer.
fn already_canonical(value: &Value) -> bool {
    match value {
        Value::Number(n) => n.as_i64().is_some_and(|i| i.unsigned_abs() < 1 << 53),
        Value::Array(items) => items.iter().all(already_canonical),
        Value::Object(map) => {
            map.keys()
                .map(|k| k.encode_utf16())
                .is_sorted_by(|a, b| a.clone().cmp(b.clone()).is_lt())
                && map.values().all(already_canonical)
        }
        _ => true,
    }
}

#[cfg(test)]
#[test]
fn summary_wire_bytes() {
    use serde_json::json;
    // AC-M1-04, AC-M1-06. Preserve JCS ordering and numeric refusals.
    let row = json!({"input":{"ids":["🦀","\"\n"],"numbers":[0,-2]},"units":[],"result":null});
    assert!(already_canonical(&row));
    assert_eq!(serde_json::to_vec(&row).unwrap(), canonical(&row).unwrap());
    for special in [
        json!(1.0),
        json!(9007199254740992_u64),
        json!({"\u{e000}":1,"🦀":2}),
    ] {
        assert!(!already_canonical(&special));
    }
}

fn infra(e: impl ToString) -> Error {
    Error::InfraError(e.to_string())
}

/// One request line. A line over the limit is refused.
pub(crate) fn request(msg: &Value) -> Result<Vec<u8>> {
    let mut bytes = if msg["op"] == "summarize" && already_canonical(msg) {
        serde_json::to_vec(msg).map_err(infra)?
    } else {
        canonical(msg)?
    };
    bytes.push(b'\n');
    if bytes.len() > MAX_LINE {
        return Err(infra("request over 64 MiB"));
    }
    Ok(bytes)
}

impl Process {
    pub fn spawn(h: &Habitat) -> Result<Self> {
        let dir = Scratch::create().map_err(infra)?;
        let mut command = Command::new(&h.argv[0]);
        // Isolated Python ignores environment flags. Keep bytecode out of the
        // owner's tree at launch without changing the manifest or SimId.
        if let Some(name) = std::path::Path::new(&h.argv[0])
            .file_name()
            .and_then(|s| s.to_str())
            && let Some(version) = name.strip_prefix("python")
            && version.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            command.arg("-B");
        }
        command.args(&h.argv[1..]).env_clear().current_dir(&dir.0);
        // On macOS pair() and CLOEXEC are separate operations. A concurrent
        // spawn must not inherit a peer's stream and keep its reader alive.
        #[cfg(unix)]
        static SPAWN: Mutex<()> = Mutex::new(());
        #[cfg(unix)]
        let guard = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(unix)]
        let (mut stdin, stdout, mut stderr, cancel) = {
            use std::os::unix::process::CommandExt;
            let (input, stdin, writer) = pipe()?;
            let (output, stdout, reader) = pipe()?;
            let (log, stderr, logger) = pipe()?;
            command
                .process_group(0)
                .stdin(input)
                .stdout(output)
                .stderr(log);
            (stdin, stdout, stderr, [writer, reader, logger])
        };
        #[cfg(not(unix))]
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = command.spawn();
        drop(command);
        #[cfg(unix)]
        drop(guard);
        let child = child.map_err(infra)?;
        #[cfg(not(unix))]
        let (child, mut stdin, stdout, mut stderr) = {
            let mut child = child;
            let stdin = child.stdin.take().unwrap();
            let stdout = child.stdout.take().unwrap();
            let stderr = child.stderr.take().unwrap();
            (child, stdin, stdout, stderr)
        };
        let mut stdout = BufReader::new(stdout);
        let tail = Arc::new(Mutex::new(VecDeque::with_capacity(TAIL)));
        let log = Arc::clone(&tail);
        let log = thread::spawn(move || {
            let mut buf = [0; 8192];
            while let Ok(n @ 1..) = stderr.read(&mut buf) {
                let mut ring = log.lock().unwrap();
                let remove = (ring.len() + n).saturating_sub(TAIL);
                ring.drain(..remove);
                ring.extend(&buf[..n]);
            }
        });
        let (input, requests) = mpsc::channel::<Vec<u8>>();
        let (replies, output) = mpsc::sync_channel(1);
        let writer = thread::spawn(move || {
            for bytes in requests {
                if stdin.write_all(&bytes).is_err() {
                    break;
                }
            }
        });
        let pending = Arc::new(AtomicBool::new(false));
        let requested = Arc::clone(&pending);
        let reader = thread::spawn(move || {
            loop {
                let mut line = Vec::new();
                let n = stdout
                    .by_ref()
                    .take(MAX_LINE as u64 + 1)
                    .read_until(b'\n', &mut line)
                    .map_err(infra)?;
                if n == 0 {
                    return Ok(());
                }
                if !requested.swap(false, Ordering::AcqRel) {
                    return Err(infra("stray stdout"));
                }
                if line.len() > MAX_LINE || line.last() != Some(&b'\n') {
                    let _ = replies.send(Err(infra("EOF or oversized line")));
                    return Ok(());
                }
                if replies.send(Ok(line)).is_err() {
                    return Ok(());
                }
            }
        });
        Ok(Self {
            child,
            diagnostics: h.diagnostics,
            _dir: dir,
            seq: 0,
            batch_timeout: false,
            peer_case: None,
            pending,
            pipes: Some(Pipes {
                input: writer,
                output: reader,
                log,
                #[cfg(unix)]
                cancel,
            }),
            input: Some(input),
            output,
            stderr: tail,
        })
    }

    pub fn call(&mut self, mut msg: Value, ms: u64) -> Result<Value> {
        let seq = self.seq;
        self.seq = seq
            .checked_add(1)
            .ok_or_else(|| infra("sequence overflow"))?;
        msg["seq"] = seq.into();
        let bytes = request(&msg)?;
        self.pending.store(true, Ordering::Release);
        self.input.as_ref().unwrap().send(bytes).map_err(infra)?;
        let line = self
            .output
            .recv_timeout(Duration::from_millis(ms))
            .map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => {
                    self.batch_timeout = msg["op"] == "simulate";
                    infra(format!("{} timeout", msg["op"]))
                }
                mpsc::RecvTimeoutError::Disconnected => infra("EOF"),
            })??;
        let mut reply = decode(&line)?;
        if reply["seq"] != seq || reply.as_object().is_none_or(|o| o.len() != 2) {
            return Err(infra(format!("invalid envelope, expected seq {seq}")));
        }
        if let Some(e) = reply.get("error") {
            let message = e["message"]
                .as_str()
                .ok_or_else(|| infra("missing error message"))?;
            if message.len() > 4096
                || !matches!(
                    e["code"].as_str(),
                    Some(
                        "owner_exception" | "bad_request" | "unknown_name" | "unsupported_protocol"
                    )
                )
            {
                return Err(infra("invalid protocol error"));
            }
            if let Some(case) = e.get("case") {
                // simulate and summarize only send validated case hashes.
                if !msg["cases"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|row| row["case"] == *case))
                {
                    return Err(infra("invalid error case"));
                }
                self.peer_case = case.as_str().map(str::to_owned);
            }
            let text = format!("{} {message}", e["code"]);
            if msg["op"] == "hello" && e["code"] == "unsupported_protocol" {
                return Err(Error::Setup(format!("protocol 1, peer: {text}")));
            }
            return Err(infra(text));
        }
        let ok = reply
            .get_mut("ok")
            .ok_or_else(|| infra("missing ok or error"))?
            .take();
        serde_json::from_slice(&canonical(&ok)?).map_err(infra)
    }
    fn terminate(&mut self) {
        // The wrapper and its descendants can all hold pipe descriptors.
        #[cfg(unix)]
        {
            let mut kill = Command::new("/bin/kill");
            kill.env_clear().arg("-KILL");
            #[cfg(target_os = "linux")]
            kill.arg("--");
            let _ = kill
                .arg(format!("-{}", self.child.id()))
                .stderr(Stdio::null())
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn join(&mut self) -> Result<()> {
        let pipes = self.pipes.take().unwrap();
        let start = Instant::now();
        while !(pipes.input.is_finished() && pipes.output.is_finished() && pipes.log.is_finished())
        {
            if start.elapsed() >= Duration::from_millis(50) {
                #[cfg(unix)]
                for stream in pipes.cancel {
                    let _ = stream.shutdown(Shutdown::Both);
                }
                return Err(infra("pipe cleanup timeout"));
            }
            thread::sleep(Duration::from_millis(1));
        }
        let _ = pipes.input.join();
        let _ = pipes.log.join();
        pipes
            .output
            .join()
            .map_err(|_| infra("stdout reader failed"))?
    }

    pub fn abort(&mut self) -> String {
        self.input.take();
        self.terminate();
        let _ = self.join();
        String::from_utf8_lossy(self.stderr.lock().unwrap().make_contiguous()).into_owned()
    }

    pub fn finish(&mut self) -> Result<()> {
        self.input.take();
        #[cfg(unix)]
        let _ = self.pipes.as_ref().unwrap().cancel[0].shutdown(Shutdown::Write);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            let pipes = self.pipes.as_ref().unwrap();
            // Keep the group leader unreaped while a descendant still owns a pipe.
            if pipes.output.is_finished()
                && pipes.log.is_finished()
                && let Ok(Some(status)) = self.child.try_wait()
            {
                if self.diagnostics {
                    eprintln!("simulator exit {status}");
                }
                return self.join();
            }
            thread::sleep(Duration::from_millis(5));
        }
        self.terminate();
        self.join()
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if self.pipes.is_some() {
            let _ = self.finish();
        }
    }
}
