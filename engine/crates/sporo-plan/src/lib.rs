//! Stable diagnostics for the compiler and CLI.
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Value, json};
use sporo_core::{hash::Sha256, plan::Plan};
use std::collections::{BTreeMap, BTreeSet};
use toml::Spanned;

mod language;
pub use language::shown;

/// Stable public codes, in numeric order. Never renumber existing entries.
pub const HELP: [(&str, &str); 106] = [
    (
        "SP0001",
        "Use valid TOML syntax. A file in the setup language needs a name that ends in .sporo.",
    ),
    ("SP0002", "Remove the unknown key or correct its spelling."),
    ("SP0003", "Use format = 1 in sporo-project.toml."),
    (
        "SP0004",
        "Check that the requested file exists and is readable.",
    ),
    (
        "SP0005",
        "Use sporo plan check FILE, sporo plan show FILE, sporo habitat check FILE [--cases FILE.jsonl], \
         sporo inputs import --split train|promotion FILE.jsonl, sporo run FILE [--workers N], \
         sporo run abandon RUN_ID, sporo fossil check FILE, sporo fossil export FOSSIL BUNDLE, sporo why CAND [PATH], \
         sporo diff [LEFT] RIGHT, sporo debug CAND [CASE] or sporo explain CODE. CAND, LEFT and RIGHT are a full \
         candidate id or a fossil or bundle file.",
    ),
    ("SP0006", "Use a UTF-8 setup path."),
    (
        "SP0007",
        "Put sporo-project.toml above the resolved setup file.",
    ),
    ("SP0008", "Save the document as UTF-8."),
    ("SP0009", "Set simulator protocol to 1."),
    ("SP0010", "Use simulator manifest format 1."),
    ("SP0011", "Use the declared value type for this field."),
    ("SP0012", "Supply the required field in its table or part."),
    (
        "SP0013",
        "Match the manifest name to its lowercase file stem.",
    ),
    ("SP0014", "Supply a nonempty array of command strings."),
    (
        "SP0015",
        "Use relative file paths with only leading parent segments.",
    ),
    ("SP0016", "List a file only once per section."),
    ("SP0017", "Specify a positive timeout in milliseconds."),
    ("SP0018", "Limit names to 255 UTF-8 bytes."),
    ("SP0019", "Declare distinct nonempty strings for each tag."),
    (
        "SP0020",
        "Rename the parameter. check and measure select gates.",
    ),
    ("SP0021", "Declare int, float, string or bool parameters."),
    ("SP0022", "Remove scope from the output measure."),
    ("SP0023", "Declare all or niche for a records measure."),
    ("SP0024", "Choose records or output as the measure kind."),
    ("SP0025", "Give each declaration a nonempty name."),
    ("SP0026", "Declare each name once per category."),
    (
        "SP0027",
        "Start with a lowercase letter and use up to 64 lowercase letters, digits or underscores.",
    ),
    ("SP0028", "Set cases_per_season in habitat."),
    ("SP0029", "Remove one of the two season count aliases."),
    (
        "SP0030",
        "Choose a value inside the allowed range for this field.",
    ),
    ("SP0031", "Use fast mode and patch fossil frequency."),
    ("SP0032", "Give each gene a distinct name."),
    ("SP0033", "Set the minimum below the maximum."),
    ("SP0034", "Supply at least one gene."),
    ("SP0035", "Declare a scoring measure under less or more."),
    (
        "SP0036",
        "Use an unsigned 64-bit seed. Quote decimal values above i64 maximum.",
    ),
    (
        "SP0037",
        "Compile with the manifest selected by habitat.simulate.",
    ),
    ("SP0038", "Choose a tag declared in units.tags."),
    ("SP0039", "Use a check declared by the simulator."),
    ("SP0040", "Provide all parameters declared by the check."),
    (
        "SP0041",
        "Match the parameter type in the check declaration.",
    ),
    ("SP0042", "Remove the undeclared check parameter."),
    ("SP0043", "Select a declared measure."),
    ("SP0044", "Supply exactly one of at_least or at_most."),
    ("SP0045", "Use a positive weight or scale."),
    (
        "SP0046",
        "Use all or declare niches before selecting niche scope.",
    ),
    (
        "SP0047",
        "Use finite numbers. Dates and times are unsupported.",
    ),
    (
        "SP0048",
        "Remove the NUL character from the command argument.",
    ),
    (
        "SP0049",
        "No train inputs. Run sporo inputs import --split train FILE.jsonl or pass --cases FILE.jsonl.",
    ),
    (
        "SP0050",
        "Supply a valid baseline with unique JSON keys and train cases with string seeds, declared units and tags.",
    ),
    (
        "SP0051",
        "Check the simulator files, command, versions and registered names.",
    ),
    (
        "SP0052",
        "Check the simulator protocol reply, stderr and deadlines.",
    ),
    (
        "SP0053",
        "Remove state and use only the supplied case seed.",
    ),
    (
        "SP0054",
        "Use a new case id for changed content, including its seed, units and tags.",
    ),
    ("SP0055", "Keep a case in its original split."),
    (
        "SP0056",
        "Keep every unit in its original split, even across different cases.",
    ),
    (
        "SP0057",
        "Match the row's split to --split or omit the row's split.",
    ),
    (
        "SP0058",
        "Keep the original tags for a unit id in every case.",
    ),
    ("SP0059", "Choose a fresh promotion set. This set is spent."),
    (
        "SP0060",
        "Use a lowercase ASCII item kind matching [a-z][a-z0-9_]{0,63}.",
    ),
    ("SP0061", "Use a gene name matching [a-z][a-z0-9_]{0,63}."),
    (
        "SP0062",
        "Use a lowercase name or a canonical decimal id of at most 15 digits.",
    ),
    (
        "SP0063",
        "Limit the complete dotted gene path to 255 bytes.",
    ),
    (
        "SP0064",
        "Check template format, pins, component hash, imports and WIT world.",
    ),
    (
        "SP0065",
        "Keep the template under 50 code lines and check fixture outputs and traces.",
    ),
    (
        "SP0066",
        "Use a number-tuning item kind and integer gene within its manifest bounds.",
    ),
    (
        "SP0067",
        "Use at least 20 distinct promotion units in every declared stratum.",
    ),
    (
        "SP0068",
        "Use at least 60 distinct promotion units in total.",
    ),
    ("SP0069", "Choose a positive integer for --workers."),
    (
        "SP0070",
        "Check the full 64-digit run id. Only an unfinished run can be abandoned.",
    ),
    (
        "SP0071",
        "An abandoned run cannot continue. Change the setup to start a different run.",
    ),
    (
        "SP0072",
        "Check the named case for simulator state or unseeded choices. Fix the simulator before running again.",
    ),
    (
        "SP0073",
        "Correct the baseline so it passes every gate before starting the search.",
    ),
    (
        "SP0074",
        "Check the simulator, worker and store errors. Retry the same setup to resume.",
    ),
    (
        "SP0075",
        "Set judging.summarize_input to an array of distinct top-level input field names (strings).",
    ),
    (
        "SP0076",
        "A promotion test needs a finished run and one of its own candidates. Finish this run or start another.",
    ),
    (
        "SP0077",
        "The simulator, its measures or its manifest changed since the search. Restore them or start another run.",
    ),
    (
        "SP0078",
        "A promotion row is missing or damaged in the vault. Import the same promotion file again.",
    ),
    (
        "SP0079",
        "A promotion input does not fit the manifest or the plan, or the set is too large for one simulator request. Check its units, tags and summarize_input fields.",
    ),
    (
        "SP0080",
        "Another test claimed this run, or the promotion inputs changed meanwhile. Run the setup again.",
    ),
    (
        "SP0081",
        "The recorded promotion test does not match its vault files. Restore .sporo/vault from a copy.",
    ),
    (
        "SP0082",
        "The simulator failed during the promotion test. Fix the cause and run the same setup again to finish the test.",
    ),
    (
        "SP0083",
        "The promotion test could not read or write the project store. Check .sporo and run the same setup again.",
    ),
    (
        "SP0084",
        "The promotion runner did not start or answer. Keep sporo-judge-runner from the same build next to sporo.",
    ),
    (
        "SP0085",
        "A claimed promotion input expired before the test finished. Import a fresh set and change the setup for a new run.",
    ),
    (
        "SP0086",
        "The file is neither an engine fossil nor a bundle. Pass a file from fossils/ or one that sporo fossil export wrote.",
    ),
    (
        "SP0087",
        "This is an MVP 0 fossil. The MVP 0 tool reads it, and this engine does not.",
    ),
    (
        "SP0088",
        "The fossil or bundle has a format this engine does not know. Use an engine version that reads it.",
    ),
    (
        "SP0089",
        "The fossil's bytes were changed after it was written. Restore the file from version control, with fossils/*.toml -text in .gitattributes.",
    ),
    (
        "SP0090",
        "The bundle is damaged, incomplete or over its size limits. Export it again from the fossil's project.",
    ),
    (
        "SP0091",
        "The fossil pins more fuel, memory or table space than this engine allows, or a judge version it does not have. Use the engine that wrote it.",
    ),
    (
        "SP0092",
        "The project store lacks something the fossil needs, or it is damaged. Restore .sporo from a copy, or check a bundle instead.",
    ),
    (
        "SP0093",
        "A value in the fossil differs from what its parts or recordings give. Do not trust this file.",
    ),
    (
        "SP0094",
        "The winner did not grow the recorded output again. Do not trust this file on this engine.",
    ),
    (
        "SP0095",
        "The run's fossil could not be built or checked, so this command started no promotion test. Fix the cause and run the setup again.",
    ),
    (
        "SP0096",
        "The test passed, but its fossil was not finished. Run the setup again with the same engine version, train inputs and simulator.",
    ),
    (
        "SP0097",
        "Another file has the fossil's name and was left alone. Move it away, then run the setup again with the same engine version, train inputs and simulator.",
    ),
    (
        "SP0098",
        "The bundle was not written. Name a file that does not exist yet, in a folder you can write to.",
    ),
    (
        "SP0099",
        "The candidate cannot be explained, compared or debugged. The message names what is missing, damaged or different. Use the project and engine that made it.",
    ),
    (
        "SP0100",
        "Name a case id of the train inputs that the candidate's run searched on.",
    ),
    (
        "SP0101",
        "The body or the simulator no longer gives what the store holds. Restore the engine, template and simulator of the run.",
    ),
    (
        "SP0102",
        "Write bare words, plain numbers and quoted strings. Write a hidden character as a \\u escape.",
    ),
    (
        "SP0103",
        "A word is missing, wrong, extra or wrongly quoted. Write the line in the setup language's form.",
    ),
    (
        "SP0104",
        "Write each part, one-value line, option and parameter only once.",
    ),
    (
        "SP0105",
        "The file is TOML. Give it a name that ends in .toml.",
    ),
    (
        "SP0106",
        "Set matches_per_season or cases_per_season to the number of train inputs in the store, or import the missing ones.",
    ),
];
#[derive(Debug)]
pub struct Error {
    pub line: usize,
    pub code: &'static str,
    pub message: String,
}
type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
enum Part {
    Key(String),
    Index(usize),
}
type Location = Vec<Part>;
struct Node {
    value: Value,
    offsets: BTreeMap<Location, usize>,
}
struct Reader;
impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        d.deserialize_any(Reader)
    }
}
impl Node {
    fn scalar(value: Value) -> Self {
        Self {
            value,
            offsets: BTreeMap::new(),
        }
    }
    fn add(&mut self, key: String, offset: usize, node: Node) {
        let part = match self.value.as_array() {
            Some(a) => Part::Index(a.len()),
            None => Part::Key(key.clone()),
        };
        self.offsets.insert(vec![part.clone()], offset);
        for (k, v) in node.offsets {
            self.offsets
                .insert(std::iter::once(part.clone()).chain(k).collect(), v);
        }
        if let Some(a) = self.value.as_array_mut() {
            a.push(node.value)
        } else {
            self.value[key] = node.value
        }
    }
}
impl<'de> Visitor<'de> for Reader {
    type Value = Node;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("setup value")
    }
    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Node, E> {
        Ok(Node::scalar(json!(v)))
    }
    fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<Node, E> {
        Ok(Node::scalar(json!(v)))
    }
    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Node, E> {
        Ok(Node::scalar(json!(v)))
    }
    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Node, E> {
        Ok(Node::scalar(json!(v)))
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Node, E> {
        if !v.is_finite() {
            return Err(E::custom("nonfinite number"));
        }
        Ok(Node::scalar(json!(v)))
    }
    fn visit_map<M: MapAccess<'de>>(self, mut m: M) -> std::result::Result<Node, M::Error> {
        let mut n = Node::scalar(json!({}));
        while let Some(k) = m.next_key::<Spanned<String>>()? {
            let pos = k.span().start;
            n.add(k.into_inner(), pos, m.next_value()?);
        }
        Ok(n)
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut s: S) -> std::result::Result<Node, S::Error> {
        let mut n = Node::scalar(json!([]));
        let mut i = 0;
        while let Some(v) = s.next_element::<Spanned<Node>>()? {
            n.add(i.to_string(), v.span().start, v.into_inner());
            i += 1;
        }
        Ok(n)
    }
}
struct Doc {
    data: Value,
    lines: BTreeMap<Location, usize>,
    /// Read from the setup language, so messages use its words.
    language: bool,
}
fn line(bytes: &[u8], pos: usize) -> usize {
    1 + bytes.iter().take(pos).filter(|&&b| b == b'\n').count()
}
impl Doc {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(bytes).map_err(|e| Error {
            line: line(bytes, e.valid_up_to()),
            code: "SP0008",
            message: e.to_string(),
        })?;
        let node: Node = toml::from_str(text).map_err(|e| Error {
            line: line(bytes, e.span().map_or(0, |s| s.start)),
            code: if toml::from_str::<toml::Table>(text).is_ok() {
                "SP0047"
            } else {
                "SP0001"
            },
            message: e.message().into(),
        })?;
        Ok(Self {
            language: false,
            data: node.value,
            lines: node
                .offsets
                .into_iter()
                .map(|(k, p)| (k, line(bytes, p)))
                .collect(),
        })
    }
    // Only schema paths use dot notation. User keys are single components.
    fn location(&self, path: &str) -> Location {
        let mut value = &self.data;
        let mut parts = Vec::new();
        if !path.is_empty() {
            for part in path.split('.') {
                if value.is_array()
                    && let Ok(i) = part.parse::<usize>()
                {
                    parts.push(Part::Index(i));
                    value = &value[i];
                } else {
                    parts.push(Part::Key(part.into()));
                    value = &value[part];
                }
            }
        }
        parts
    }
    fn err(&self, path: &str, code: &'static str, msg: &str) -> Error {
        self.at(self.location(path), code, msg)
    }
    fn field(&self, path: &str, key: &str, code: &'static str, msg: &str) -> Error {
        let mut loc = self.location(path);
        loc.push(Part::Key(key.into()));
        self.at(loc, code, msg)
    }
    fn at(&self, mut loc: Location, code: &'static str, msg: &str) -> Error {
        let message = if self.language {
            language::words(&self.data, &loc, code, msg)
        } else {
            let path = loc
                .iter()
                .map(|p| match p {
                    Part::Key(k) => k.clone(),
                    Part::Index(i) => i.to_string(),
                })
                .collect::<Vec<_>>()
                .join(".");
            format!("{path} {msg}")
        };
        while !loc.is_empty() && !self.lines.contains_key(&loc) {
            loc.pop();
        }
        Error {
            line: self.lines.get(&loc).copied().unwrap_or(1),
            code,
            message,
        }
    }
    fn version(&self, key: &str, name: &str) -> Result<()> {
        let v = &self.data[key];
        if v != 1 {
            let code = match name {
                "project" => "SP0003",
                "simulator" => "SP0009",
                _ => "SP0010",
            };
            return Err(self.err(key, code, &format!("unsupported {name} {key} {v}")));
        }
        Ok(())
    }
    fn schema(&self, path: &str, v: &Value, spec: &str) -> Result<()> {
        let table = v
            .as_object()
            .ok_or_else(|| self.err(path, "SP0011", "expected table"))?;

        let keys: BTreeSet<_> = spec
            .split_whitespace()
            .map(|f| f.split_once(':').unwrap().0)
            .collect();
        for k in table.keys() {
            if !keys.contains(k.as_str()) {
                return Err(self.field(path, k, "SP0002", "unknown key"));
            }
        }
        for field in spec.split_whitespace() {
            let (k, t) = field.split_once(':').unwrap();
            if t.ends_with('?') && !table.contains_key(k) {
                continue;
            }
            if !table.contains_key(k) {
                return Err(self.field(path, k, "SP0012", "missing key"));
            }
            if !typed(&v[k], t.trim_end_matches('?')) {
                return Err(self.field(path, k, "SP0011", &format!("expected {t}")));
            }
        }
        Ok(())
    }
}
fn typed(v: &Value, t: &str) -> bool {
    match t {
        "seed" => v.is_string() || v.is_i64() || v.is_u64(),
        "str" | "string" => v.is_string(),
        "int" => v.is_i64(),
        "float" => v.is_number(),
        "bool" => v.is_boolean(),
        "array" => v.is_array(),
        "table" => v.is_object(),
        _ => false,
    }
}
use sporo_core::plan::valid_name;
/// D-71. Validate the original bytes, including for numeric item ids.
pub fn gene_path(table: &str, id: &str, gene: &str) -> Result<String> {
    sporo_core::plan::gene_path(table, id, gene).map_err(|code| Error {
        code,
        line: 1,
        message: format!("invalid gene path {table}.{id}.{gene}"),
    })
}

pub fn project(bytes: &[u8]) -> Result<()> {
    let d = Doc::parse(bytes)?;
    d.version("format", "project")?;
    d.schema("", &d.data, "format:int")
}

fn path_ok(path: &str) -> bool {
    let mut file = false;
    for p in path.split('/') {
        match p {
            ".." if !file => continue,
            "" | "." | ".." => return false,
            _ if p.contains(['\\', ':', '\0']) => return false,
            _ => file = true,
        }
    }
    file
}
fn rows(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn strings(v: &Value) -> bool {
    !rows(v).is_empty()
        && rows(v)
            .iter()
            .all(|x| x.as_str().is_some_and(|s| !s.is_empty()))
}
fn unique(v: &Value) -> bool {
    strings(v)
        && rows(v)
            .iter()
            .filter_map(Value::as_str)
            .collect::<BTreeSet<_>>()
            .len()
            == rows(v).len()
}
pub struct Manifest {
    data: Value,
    raw: Vec<u8>,
}
impl Manifest {
    /// Validated format-1 declarations for the habitat adapter.
    pub fn data(&self) -> &Value {
        &self.data
    }

    pub fn bytes(&self) -> &[u8] {
        &self.raw
    }
}
pub fn manifest(bytes: &[u8], stem: &str) -> Result<Manifest> {
    let d = Doc::parse(bytes)?;
    let m = &d.data;
    d.version("format", "simulator manifest")?;
    d.version("protocol", "simulator")?;
    d.schema("",m,"format:int protocol:int name:str version:str command:array simulator:table judging:table units:table measures:array checks:array? timeouts:table")?;
    if !valid_name(stem) || m["name"] != stem {
        return Err(d.err("name", "SP0013", "must match simulator stem"));
    }
    for (i, arg) in rows(&m["command"]).iter().enumerate() {
        if arg.as_str().is_some_and(|s| s.contains('\0')) {
            return Err(d.err(&format!("command.{i}"), "SP0048", "NUL in command"));
        }
    }
    if !strings(&m["command"]) {
        return Err(d.err("command", "SP0014", "expected command strings"));
    }
    for section in ["simulator", "judging"] {
        let schema = if section == "judging" {
            if let Some(fields) = m[section].get("summarize_input") {
                let mut names = BTreeSet::new();
                if !fields.as_array().is_some_and(|items| {
                    items
                        .iter()
                        .all(|item| item.as_str().is_some_and(|name| names.insert(name)))
                }) {
                    return Err(d.err(
                        "judging.summarize_input",
                        "SP0075",
                        "expected distinct input field names",
                    ));
                }
            }
            "files:array summarize_input:array?"
        } else {
            "files:array"
        };
        d.schema(section, &m[section], schema)?;
        let mut seen = BTreeSet::new();
        for (i, v) in rows(&m[section]["files"]).iter().enumerate() {
            if !v.as_str().is_some_and(path_ok) {
                return Err(d.err(&format!("{section}.files.{i}"), "SP0015", "invalid path"));
            }
            if !seen.insert(v.as_str().unwrap()) {
                return Err(d.err(&format!("{section}.files.{i}"), "SP0016", "duplicate path"));
            }
        }
    }
    d.schema(
        "timeouts",
        &m["timeouts"],
        "start_ms:int case_ms:int call_ms:int",
    )?;
    for (k, v) in m["timeouts"].as_object().unwrap() {
        if v.as_i64().unwrap() <= 0 {
            return Err(d.err(
                &format!("timeouts.{k}"),
                "SP0017",
                "expected positive timeout",
            ));
        }
    }
    d.schema("units", &m["units"], "tags:table")?;
    for (k, v) in m["units"]["tags"].as_object().unwrap() {
        if k.len() > 255 {
            return Err(d.field("units.tags", k, "SP0018", "name too long"));
        }
        for (i, x) in rows(v).iter().enumerate() {
            if x.as_str().is_some_and(|n| n.len() > 255) {
                let mut loc = d.location("units.tags");
                loc.extend([Part::Key(k.clone()), Part::Index(i)]);
                return Err(d.at(loc, "SP0018", "name too long"));
            }
        }
        if !unique(v) {
            return Err(d.field("units.tags", k, "SP0019", "expected distinct tag values"));
        }
    }
    for section in ["measures", "checks"] {
        let mut names = BTreeSet::new();
        for (i, r) in rows(&m[section]).iter().enumerate() {
            let p = format!("{section}.{i}");
            if section == "checks" {
                d.schema(&p, r, "name:str params:table")?;
                for (key, t) in r["params"].as_object().unwrap() {
                    if key.len() > 255 {
                        return Err(d.field(
                            &format!("{p}.params"),
                            key,
                            "SP0018",
                            "name too long",
                        ));
                    }
                    if matches!(key.as_str(), "check" | "measure") {
                        return Err(d.field(
                            &format!("{p}.params"),
                            key,
                            "SP0020",
                            "reserved parameter",
                        ));
                    }
                    if !matches!(
                        t.as_str(),
                        Some("int" | "str" | "string" | "float" | "bool")
                    ) {
                        return Err(d.field(
                            &format!("{p}.params"),
                            key,
                            "SP0021",
                            "unknown parameter type",
                        ));
                    }
                }
            } else {
                d.schema(&p, r, "name:str kind:str scope:str?")?;
                match r["kind"].as_str() {
                    Some("records") if matches!(r["scope"].as_str(), Some("all" | "niche")) => (),
                    Some("output") if r["scope"].is_null() => (),
                    Some("output") => {
                        return Err(d.err(
                            &format!("{p}.scope"),
                            "SP0022",
                            "output takes no scope",
                        ));
                    }
                    Some("records") => {
                        return Err(d.err(
                            &format!("{p}.scope"),
                            "SP0023",
                            "invalid default scope",
                        ));
                    }
                    _ => return Err(d.err(&format!("{p}.kind"), "SP0024", "invalid measure kind")),
                }
            }
            let name = r["name"].as_str().unwrap();
            if name.len() > 255 {
                return Err(d.err(&format!("{p}.name"), "SP0018", "name too long"));
            }
            if name.is_empty() {
                return Err(d.err(&format!("{p}.name"), "SP0025", "empty declaration"));
            }
            if !names.insert(name) {
                return Err(d.err(&format!("{p}.name"), "SP0026", "duplicate declaration"));
            }
        }
    }
    Ok(Manifest {
        data: d.data,
        raw: bytes.to_vec(),
    })
}
pub struct Setup(Doc, u64);
fn seed(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| {
        let s = v.as_str()?;
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse().ok())
            .flatten()
    })
}
/// Reads a setup file written in TOML.
pub fn setup(bytes: &[u8]) -> Result<Setup> {
    check(Doc::parse(bytes)?)
}
/// Reads a setup file written in the setup language (RFC 0004). The same meaning compiles to the same plan.
pub fn language_setup(bytes: &[u8]) -> Result<Setup> {
    check(language::parse(bytes)?)
}
fn check(d: Doc) -> Result<Setup> {
    let s = &d.data;
    d.schema(
        "",
        s,
        "habitat:table seed:table thrive:table breed:table niches:table? run:table fossil:table",
    )?;
    for (k, spec) in [
        (
            "habitat",
            "name:str input:str simulate:str matches_per_season:int? cases_per_season:int?",
        ),
        ("seed", "name:str genes:array"),
        (
            "thrive",
            "must:array less:array? more:array? population:int baseline:str",
        ),
        (
            "breed",
            "parents_top_pct:int mutate_pct:int mutate_step_pct:int? mix_from_parents:int",
        ),
        ("run", "project_seed:seed seasons:int mode:str"),
        ("fossil", "every:str"),
    ] {
        d.schema(k, &s[k], spec)?;
    }
    if !s["niches"].is_null() {
        d.schema("niches", &s["niches"], "by:str")?
    }
    for (section, key) in [
        ("habitat", "name"),
        ("habitat", "input"),
        ("seed", "name"),
        ("niches", "by"),
    ] {
        if s[section][key].as_str().is_some_and(|v| v.len() > 255) {
            return Err(d.field(section, key, "SP0018", "name too long"));
        }
    }
    let h = &s["habitat"];
    if !valid_name(h["simulate"].as_str().unwrap()) {
        return Err(d.err("habitat.simulate", "SP0027", "invalid simulator name"));
    }
    if h["matches_per_season"].is_null() && h["cases_per_season"].is_null() {
        return Err(d.err("habitat", "SP0028", "missing season count"));
    }
    if !h["matches_per_season"].is_null() && !h["cases_per_season"].is_null() {
        return Err(d.err(
            "habitat.cases_per_season",
            "SP0029",
            "use exactly one season count",
        ));
    }
    for (section, k, min, max) in [
        (
            "habitat",
            if h["cases_per_season"].is_null() {
                "matches_per_season"
            } else {
                "cases_per_season"
            },
            1,
            i64::MAX,
        ),
        ("run", "seasons", 1, 1 << 32),
        ("thrive", "population", 3, 1 << 32),
        ("breed", "parents_top_pct", 1, 100),
        ("breed", "mutate_pct", 0, 100),
        ("breed", "mutate_step_pct", 1, 100),
        ("breed", "mix_from_parents", 2, 2),
    ] {
        // The schemas above leave only an optional key without an integer.
        if s[section][k]
            .as_i64()
            .is_some_and(|n| !(min..=max).contains(&n))
        {
            return Err(d.err(&format!("{section}.{k}"), "SP0030", "out of range"));
        }
    }
    for (section, k, v) in [("run", "mode", "fast"), ("fossil", "every", "patch")] {
        if s[section][k] != v {
            return Err(d.err(&format!("{section}.{k}"), "SP0031", "unsupported value"));
        }
    }
    let mut names = BTreeSet::new();
    for (i, g) in rows(&s["seed"]["genes"]).iter().enumerate() {
        let p = format!("seed.genes.{i}");
        d.schema(&p, g, "name:str each:str min:int max:int")?;
        if !valid_name(g["each"].as_str().unwrap()) {
            return Err(d.field(&p, "each", "SP0060", "invalid item kind"));
        }
        let name = g["name"].as_str().unwrap();
        if !valid_name(name) {
            return Err(d.field(&p, "name", "SP0061", "invalid gene name"));
        }
        if !names.insert(name) {
            return Err(d.err(&format!("{p}.name"), "SP0032", "duplicate gene"));
        }
        if g["min"].as_i64() >= g["max"].as_i64() {
            return Err(d.err(&p, "SP0033", "invalid bounds"));
        }
    }
    if names.is_empty() {
        return Err(d.err("seed.genes", "SP0034", "expected genes"));
    }
    if ["less", "more"]
        .iter()
        .all(|k| rows(&s["thrive"][k]).is_empty())
    {
        return Err(d.err("thrive", "SP0035", "expected less or more"));
    }
    let n = seed(&s["run"]["project_seed"])
        .ok_or_else(|| d.err("run.project_seed", "SP0036", "invalid seed"))?;
    Ok(Setup(d, n))
}
impl Setup {
    /// True for a file in the setup language, whose text a message must show through [`shown`].
    pub fn is_language(&self) -> bool {
        self.0.language
    }
    pub fn simulator(&self) -> &str {
        self.0.data["habitat"]["simulate"].as_str().unwrap()
    }
    pub fn baseline(&self) -> &str {
        self.0.data["thrive"]["baseline"].as_str().unwrap()
    }
    pub fn compile(&self, template_text: &str, m: &Manifest, baseline: &[u8]) -> Result<Plan> {
        let d = &self.0;
        let mut s = d.data.clone();
        if m.data["name"] != self.simulator() {
            return Err(d.err("habitat.simulate", "SP0037", "manifest mismatch"));
        }
        let template: Value = toml::from_str(template_text)
            .map_err(|_| d.err("seed.genes", "SP0064", "invalid template manifest"))?;
        for (i, g) in rows(&s["seed"]["genes"]).iter().enumerate() {
            let name = g["name"].as_str().unwrap();
            let each = g["each"].as_str().unwrap();
            let rule = &template["rules"][name];
            if !template["tables"][each].is_string()
                || rule["kind"] != "integer"
                || !rule["min"].is_i64()
                || !rule["max"].is_i64()
                || g["min"].as_i64() < rule["min"].as_i64()
                || g["max"].as_i64() > rule["max"].as_i64()
            {
                return Err(d.err(
                    &format!("seed.genes.{i}"),
                    "SP0066",
                    &format!("unsupported number-tuning gene or range: {each}.{name}"),
                ));
            }
        }
        // Other baseline shapes are checked by their habitat. Visit table and id keys in byte order.
        let doc = match parse_baseline(baseline) {
            Ok(doc) => Some(doc),
            Err(_) if serde_json::from_slice::<Value>(baseline).is_ok() => {
                return Err(d.err("thrive.baseline", "SP0050", "invalid JSON baseline"));
            }
            Err(_) => None,
        };
        if let Some(Value::Object(tables)) = doc {
            for (table, items) in tables {
                if let Value::Object(items) = items {
                    for id in items.keys() {
                        for g in rows(&s["seed"]["genes"]) {
                            gene_path(&table, id, g["name"].as_str().unwrap()).map_err(
                                |mut e| {
                                    if let Ok(doc) = Doc::parse(baseline) {
                                        let loc = [Part::Key(table.clone()), Part::Key(id.clone())];
                                        e.line = doc
                                            .lines
                                            .get(if e.code == "SP0060" {
                                                &loc[..1]
                                            } else {
                                                &loc[..]
                                            })
                                            .copied()
                                            .unwrap_or(1);
                                    }
                                    e
                                },
                            )?;
                        }
                    }
                }
            }
        }
        let h = s["habitat"].as_object_mut().unwrap();
        if let Some(n) = h.remove("matches_per_season") {
            h.insert("cases_per_season".into(), n);
        }
        let b = s["breed"].as_object_mut().unwrap();
        if b.get("mutate_step_pct") == b.get("mutate_pct") {
            b.remove("mutate_step_pct");
        }
        s["run"]["project_seed"] = json!(self.1.to_string());
        let tag = s["niches"]["by"].clone();
        let mut values = Vec::new();
        if let Some(k) = tag.as_str() {
            let tags = &m.data["units"]["tags"][k];
            if tags.is_null() {
                return Err(d.err("niches.by", "SP0038", "unknown tag"));
            }
            values.extend(rows(tags).iter().map(|x| x.as_str().unwrap()));
            values.sort();
        }
        s["niches"] = json!({"by":tag,"values":values});
        let t = &mut s["thrive"];
        t.as_object_mut().unwrap().remove("baseline");
        for key in ["must", "less", "more"] {
            if t[key].is_null() {
                t[key] = json!([])
            }
            for (i, r) in t[key].as_array_mut().unwrap().iter_mut().enumerate() {
                let p = format!("thrive.{key}.{i}");
                if !r.is_object() {
                    return Err(d.err(&p, "SP0011", "expected a rule table"));
                }
                let selector = if key == "must" && r.get("check").is_some() {
                    "check"
                } else {
                    "measure"
                };
                if r.get(selector).is_none() {
                    return Err(d.err(&p, "SP0012", "missing rule selector"));
                }
                if !r[selector].is_string() {
                    return Err(d.err(&format!("{p}.{selector}"), "SP0011", "expected a name"));
                }
                if r[selector].as_str().unwrap().len() > 255 {
                    return Err(d.field(&p, selector, "SP0018", "name too long"));
                }
                if selector == "check" {
                    let check = rows(&m.data["checks"])
                        .iter()
                        .find(|x| x["name"] == r["check"])
                        .ok_or_else(|| d.err(&format!("{p}.check"), "SP0039", "unknown check"))?;
                    let params = check["params"].as_object().unwrap();
                    for (k, v) in params {
                        if r.get(k).is_none() {
                            return Err(d.err(&p, "SP0040", "missing check parameter"));
                        }
                        if !typed(&r[k], v.as_str().unwrap()) {
                            return Err(d.field(&p, k, "SP0041", "wrong check parameter type"));
                        }
                        if v == "float" {
                            let x = r[k].as_f64().unwrap();
                            // RFC 8785 renders these as integer tokens. Check arguments
                            // carry no type information in the persisted plan.
                            r[k] = if (9007199254740992.0..1e21).contains(&x.abs()) {
                                json!(x.to_string())
                            } else {
                                json!(x)
                            };
                        }
                    }
                    for k in r.as_object().unwrap().keys() {
                        if k != "check" && !params.contains_key(k) {
                            return Err(d.field(&p, k, "SP0042", "unknown parameter"));
                        }
                    }
                    continue;
                }
                let measure = rows(&m.data["measures"])
                    .iter()
                    .find(|x| x["name"] == r["measure"])
                    .ok_or_else(|| d.err(&format!("{p}.measure"), "SP0043", "unknown measure"))?;
                if key == "must" {
                    d.schema(&p, r, "measure:str at_least:float? at_most:float?")?;
                    if r["at_least"].is_null() == r["at_most"].is_null() {
                        return Err(d.err(&p, "SP0044", "expected exactly one threshold"));
                    }
                    for k in ["at_least", "at_most"] {
                        if let Some(x) = r[k].as_f64() {
                            r[k] = json!(x)
                        }
                    }
                    r["scope"] = json!("all");
                } else {
                    d.schema(&p, r, "measure:str weight:float scale:float? scope:str?")?;
                    for k in ["weight", "scale"] {
                        let Some(x) = r[k].as_f64() else { continue };
                        r[k] = json!(x);
                        if x <= 0. {
                            return Err(d.field(&p, k, "SP0045", "expected positive score factor"));
                        }
                    }
                    if measure["kind"] == "output" {
                        if !r["scope"].is_null() {
                            return Err(d.err(
                                &format!("{p}.scope"),
                                "SP0022",
                                "output takes no scope",
                            ));
                        }
                        r["scope"] = Value::Null;
                    } else {
                        if r["scope"].is_null() {
                            r["scope"] = measure["scope"].clone();
                            if tag.is_null() {
                                r["scope"] = json!("all")
                            }
                        }
                        match r["scope"].as_str() {
                            Some("all") => (),
                            Some("niche") if !tag.is_null() => r["tag"] = tag.clone(),
                            _ => {
                                return Err(d.err(
                                    &format!("{p}.scope"),
                                    "SP0046",
                                    "invalid scope or missing niches",
                                ));
                            }
                        }
                    }
                }
                r["kind"] = measure["kind"].clone();
            }
        }
        s["format"] = json!(1);
        s["manifest_hash"] = json!(Sha256::digest(m.bytes()).to_string());
        s["baseline_hash"] = json!(Sha256::digest(baseline).to_string());
        sporo_core::wire::encode_large_integers(&mut s);
        Ok(Plan::read(s.to_string().as_bytes()).expect("validated compiler output"))
    }
}

/// Preserve signed integers for growth before conversion to the habitat wire format.
pub fn parse_baseline(bytes: &[u8]) -> std::result::Result<Value, String> {
    fn finite(v: &toml::Value) -> bool {
        match v {
            toml::Value::Float(n) => n.is_finite(),
            toml::Value::Array(items) => items.iter().all(finite),
            toml::Value::Table(items) => items.values().all(finite),
            _ => true,
        }
    }
    if let Ok(v) = serde_json::from_slice(bytes) {
        sporo_core::json::parse(bytes).map_err(|e| format!("invalid baseline: {e:?}"))?;
        return Ok(v);
    }
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let value = toml::from_str(text).map_err(|e| format!("invalid baseline {e}"))?;
    if !finite(&value) {
        return Err("non-finite baseline number".into());
    }
    serde_json::to_value(value).map_err(|e| format!("invalid baseline {e}"))
}
