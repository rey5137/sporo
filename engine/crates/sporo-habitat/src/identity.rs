use crate::{Error, Result, canonical};
use serde::Deserialize;
use serde_json::{Value, json};
use sporo_core::hash::{
    Field::{Hash, Name},
    MeasureId, ResultKey, SettingsHash, Sha256, SimId, hash_tuple,
};
use sporo_core::season::Identity;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ids {
    pub sim: SimId,
    pub measures: MeasureId,
    pub settings: SettingsHash,
}
impl From<&Identity> for Ids {
    fn from(id: &Identity) -> Self {
        Self {
            sim: id.sim(),
            settings: id.settings(),
            measures: id.measures,
        }
    }
}
impl Ids {
    pub fn result_key(&self, output: Sha256, case: Sha256) -> ResultKey {
        ResultKey::derive(output, case, self.sim, self.settings)
    }
}

#[derive(Deserialize)]
pub(crate) struct Hello {
    pub protocol: u32,
    pub language: String,
    pub language_version: String,
    pub sdk: String,
    pub sdk_version: String,
    pub platform: String,
    pub measures: Vec<String>,
    pub checks: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct Timeouts {
    pub start_ms: u64,
    pub case_ms: u64,
    pub call_ms: u64,
}

pub struct Habitat {
    pub(crate) diagnostics: bool,
    pub(crate) manifest: Value,
    pub(crate) argv: Vec<String>,
    pub(crate) timeouts: Timeouts,
    simulator: Sha256,
    judging: Sha256,
    pub(crate) summarize_input: Option<Vec<String>>,
    declarations: Sha256,
}

fn digest(value: &Value) -> Result<Sha256> {
    Ok(Sha256::digest(&canonical(value)?))
}

/// INV-2. The blob and vault directories can be links to separate volumes.
pub fn protected_path(root: &Path, file: &Path) -> std::io::Result<Option<&'static str>> {
    for dir in [".sporo", ".sporo/blobs", ".sporo/vault"] {
        if under(root.join(dir), file)? {
            return Ok(Some("store"));
        }
    }
    Ok(under(root.join("data/promotion"), file)?.then_some("promotion"))
}

/// INV-2. Check the supplied location too, before following a link out of the protected directory.
fn under(dir: PathBuf, file: &Path) -> std::io::Result<bool> {
    let protected = std::path::absolute(dir)?;
    let file = std::path::absolute(file)?;
    let mut original = PathBuf::new();
    for part in file.components() {
        if part == std::path::Component::ParentDir {
            original.pop();
        } else {
            original.push(part);
        }
    }
    if original.starts_with(&protected) {
        return Ok(true);
    }
    match protected.canonicalize() {
        Ok(dir) => {
            if let Some(parent) = file.parent()
                && parent.canonicalize()?.starts_with(&dir)
            {
                return Ok(true);
            }
            Ok(file.canonicalize()?.starts_with(dir))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn files(dir: &Path, list: &Value) -> Result<Sha256> {
    let mut hashes = BTreeMap::new();
    for path in serde_json::from_value::<Vec<String>>(list.clone())
        .map_err(|e| Error::Setup(e.to_string()))?
    {
        let file = dir.join(&path);
        if let Some(root) = dir.parent()
            && let Some(source) =
                protected_path(root, &file).map_err(|e| Error::Setup(format!("{path}: {e}")))?
        {
            return Err(Error::Setup(format!("{source} file refused: {path}")));
        }
        if !file.is_file() || hashes.contains_key(&path) {
            return Err(Error::Setup(format!("missing or duplicate file {path}")));
        }
        let bytes = fs::read(file).map_err(|e| Error::Setup(format!("{path}: {e}")))?;
        hashes.insert(path, Sha256::digest(&bytes).to_string());
    }
    digest(&json!(hashes))
}

fn program(dir: &Path, name: &str) -> Result<PathBuf> {
    let path = if name.contains('/') {
        dir.join(name)
    } else {
        let path = std::env::var_os("PATH").ok_or_else(|| Error::Setup("missing PATH".into()))?;
        std::env::split_paths(&path)
            .map(|p| p.join(name))
            .find(|p| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    p.metadata()
                        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                }
                #[cfg(not(unix))]
                p.is_file()
            })
            .ok_or_else(|| Error::Setup(format!("cannot find {name}")))?
    };
    // Preserve interpreter symlinks (virtual environments).
    std::path::absolute(path).map_err(|e| Error::Setup(e.to_string()))
}

impl Habitat {
    pub fn with_diagnostics(mut self) -> Self {
        self.diagnostics = true;
        self
    }

    /// Pass Manifest::data() and the containing directory (D-65).
    pub fn read(dir: &Path, m: &Value) -> Result<Self> {
        if m["format"] != 1 || m["protocol"] != 1 {
            return Err(Error::Setup(format!(
                "simulator manifest format {}, protocol {} (expected 1)",
                m["format"], m["protocol"]
            )));
        }
        let simulator = files(dir, &m["simulator"]["files"])?;
        let judging = files(dir, &m["judging"]["files"])?;
        let dir = dir
            .canonicalize()
            .map_err(|e| Error::Setup(e.to_string()))?;
        let mut declarations = json!({
            "units": m["units"],
            "measures": m["measures"],
            "checks": m.get("checks").cloned().unwrap_or(json!([])),
        });
        let summarize_input = m["judging"]
            .get("summarize_input")
            .map(|fields| {
                declarations["summarize_input"] = fields.clone();
                serde_json::from_value(fields.clone()).map_err(|e| Error::Setup(e.to_string()))
            })
            .transpose()?;
        let declarations = digest(&declarations)?;
        let mut argv: Vec<String> = serde_json::from_value(m["command"].clone())
            .map_err(|e| Error::Setup(e.to_string()))?;
        for arg in &mut argv {
            *arg = arg.replace("{dir}", &dir.to_string_lossy());
        }
        let exe = argv
            .first_mut()
            .ok_or_else(|| Error::Setup("empty command".into()))?;
        *exe = program(&dir, exe)?.to_string_lossy().into_owned();
        let timeouts = serde_json::from_value(m["timeouts"].clone())
            .map_err(|e| Error::Setup(e.to_string()))?;
        Ok(Self {
            diagnostics: false,
            manifest: m.clone(),
            argv,
            timeouts,
            simulator,
            judging,
            summarize_input,
            declarations,
        })
    }

    #[cfg(test)]
    fn ids(&self, h: &Hello) -> Result<Ids> {
        Ok(Ids::from(&self.preimages(h)?))
    }
    pub(crate) fn preimages(&self, h: &Hello) -> Result<Identity> {
        let m = &self.manifest;
        let bytes = canonical(&json!({
            "command": m["command"],
            "language": h.language,
            "language_version": h.language_version,
            "sdk": h.sdk,
            "sdk_version": h.sdk_version,
            "protocol": h.protocol,
        }))?;
        // D-66, D-74. Preserve the canonical JSON settings preimage alongside the framed simulator id.
        let settings = SettingsHash(Sha256::digest(&bytes));
        let simulator = sporo_core::hash::tuple_bytes(
            "sporo/simid/v1",
            &[
                Name(m["name"].as_str().unwrap()),
                Name(m["version"].as_str().unwrap()),
                Hash(self.simulator),
                Hash(settings.0),
            ],
        )
        .map_err(|e| Error::Setup(format!("{e:?}")))?;
        let measures = MeasureId(
            hash_tuple(
                "sporo/measureid/v1",
                &[
                    Hash(self.judging),
                    Hash(self.declarations),
                    Hash(settings.0),
                ],
            )
            .unwrap(),
        );
        Ok(Identity {
            simulator,
            measures,
            settings: bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn fixture() -> (Dir, Value, Value) {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "identity-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("sim"), b"play").unwrap();
        fs::write(path.join("judge"), b"judge").unwrap();
        let m = json!({"format":1,"name":"game","version":"1","protocol":1,"command":["./sim","{dir}/sim"],
            "simulator":{"files":["sim"]},"judging":{"files":["judge"]},"units":{"tags":{}},
            "measures":[],"checks":[],"timeouts":{"start_ms":1,"call_ms":2,"case_ms":3}});
        let h = json!({"protocol":1,"language":"python","language_version":"cpython-3.12.8","sdk":"sporo-sim",
            "sdk_version":"0.1.0","platform":"linux","checks":[],"measures":[]});
        (Dir(path), m, h)
    }
    /// AC-M1-31. A long-lived peer must never keep another child's pipes open.
    #[cfg(unix)]
    #[test]
    fn overlapping_children() {
        use crate::process::Process;
        use std::{sync::Barrier, thread};
        let (dir, m, _) = fixture();
        let mut short = Habitat::read(&dir.0, &m).unwrap();
        short.argv = vec!["/bin/sh".into(), "-c".into(), "exit 0".into()];
        let mut long = Habitat::read(&dir.0, &m).unwrap();
        long.argv = vec!["/bin/cat".into()];
        for _ in 0..16 {
            let start = Barrier::new(12);
            thread::scope(|scope| {
                let mut peers = vec![];
                for _ in 0..6 {
                    peers.push(scope.spawn(|| {
                        start.wait();
                        Process::spawn(&long).unwrap()
                    }));
                    scope.spawn(|| {
                        start.wait();
                        Process::spawn(&short).unwrap().finish().unwrap();
                    });
                }
                // Keep cat waiting for input until every short process has finished.
                peers
                    .into_iter()
                    .map(|p| p.join().unwrap())
                    .collect::<Vec<_>>()
            })
            .into_iter()
            .for_each(|mut peer| peer.finish().unwrap());
        }
    }

    fn ids(dir: &Dir, m: &Value, h: &Value) -> Ids {
        let habitat = Habitat::read(&dir.0, m).unwrap();
        habitat
            .ids(&serde_json::from_value(h.clone()).unwrap())
            .unwrap()
    }
    fn result(ids: Ids) -> ResultKey {
        ids.result_key(Sha256::digest(b"output"), Sha256::digest(b"case"))
    }
    fn assert_changes(old: Ids, new: Ids, sim: bool, measure: bool, settings: bool) {
        assert_eq!(old.sim != new.sim, sim);
        assert_eq!(old.measures != new.measures, measure);
        assert_eq!(old.settings != new.settings, settings);
        assert_eq!(result(old) != result(new), sim || settings);
    }

    /// D-99. A request of exactly 64 MiB fits and one more byte does not, for each kind of request.
    #[test]
    fn requests_at_the_limit() {
        const LIMIT: usize = 64 * 1024 * 1024;
        let (dir, mut m, _) = fixture();
        let zeros = "0".repeat(64);
        let summary = [
            format!(r#"{{"cases":[{{"case":"{zeros}","input":{{"a":""#),
            r#""},"result":0,"units":[{"id":"u","tags":{}}]}],"op":"summarize","seq":0}"#.into(),
        ];
        let simulate = [
            format!(r#"{{"cases":[{{"case":"{zeros}","input":{{"a":"","b":""#),
            format!(r#""}},"seed":"7"}}],"op":"simulate","seq":0,"tuned_hash":"{zeros}"}}"#),
        ];
        m["judging"]["summarize_input"] = json!(["a"]);
        let habitat = Habitat::read(&dir.0, &m).unwrap();
        for (field, frame) in [("a", summary), ("b", simulate)] {
            // The line also ends with a newline.
            let room = LIMIT - 1 - frame.concat().len();
            for (size, fits) in [(room, true), (room + 1, false)] {
                let mut input = json!({"a":""});
                input[field] = json!("x".repeat(size));
                let mut row = json!({"case":zeros,"seed":"7","input":input,
                    "units":[{"id":"u","tags":{}}]});
                let case = crate::Case::parse_row(&mut row).unwrap().0;
                let cases = [case];
                let batch = (field == "b").then_some(&cases[..]);
                assert_eq!(
                    habitat.check_requests(&cases, batch).is_ok(),
                    fits,
                    "{field} {size}"
                );
            }
        }
    }

    /// AC-M1-05, D-66. Check each contribution independently.
    #[test]
    fn identity_inputs_and_result_key() {
        let (dir, m, h) = fixture();
        let old = ids(&dir, &m, &h);
        for fields in [json!([]), json!(["ids", "numbers"])] {
            let mut changed = m.clone();
            changed["judging"]["summarize_input"] = fields;
            assert_changes(old, ids(&dir, &changed, &h), false, true, false);
        }
        let (other, _, _) = fixture();
        assert_eq!(old, ids(&other, &m, &h));
        for key in [
            "language",
            "language_version",
            "sdk",
            "sdk_version",
            "protocol",
            "platform",
        ] {
            let mut peer = h.clone();
            peer[key] = if key == "protocol" {
                json!(2)
            } else {
                json!("other")
            };
            let changes = key != "platform";
            assert_changes(old, ids(&dir, &m, &peer), changes, changes, changes);
        }
        for key in [
            "version", "name", "command", "units", "measures", "checks", "timeouts",
        ] {
            let mut manifest = m.clone();
            manifest[key] = match key {
                "command" => json!(["./sim", "extra"]),
                "units" => json!({"tags":{"style":["fast"]}}),
                "measures" => json!([{"name":"wins","kind":"records","scope":"all"}]),
                "checks" => json!([{"name":"valid","params":{}}]),
                "timeouts" => json!({"start_ms":11,"call_ms":12,"case_ms":13}),
                _ => json!("new"),
            };
            assert_changes(
                old,
                ids(&dir, &manifest, &h),
                matches!(key, "name" | "version" | "command"),
                matches!(key, "units" | "measures" | "checks" | "command"),
                key == "command",
            );
        }
        for (file, sim) in [("sim", true), ("judge", false)] {
            let path = dir.0.join(file);
            let bytes = fs::read(&path).unwrap();
            fs::write(&path, b"changed").unwrap();
            assert_changes(old, ids(&dir, &m, &h), sim, !sim, false);
            fs::write(path, bytes).unwrap();
        }
        let hash = Sha256::digest(b"different");
        assert_ne!(result(old), old.result_key(hash, Sha256::digest(b"case")));
        assert_ne!(result(old), old.result_key(Sha256::digest(b"output"), hash));
        assert_ne!(
            result(old),
            result(Ids {
                settings: SettingsHash(hash),
                ..old
            })
        );
    }
}
