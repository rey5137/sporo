//! `sporo why`, `diff` and `debug`: read one project's stores and print (D-84).
use sporo_core::{
    fossil::printable,
    genome::GeneValue,
    hash::Sha256,
    input::Case,
    measure::Value,
    store::reference,
    wire::{canonical, decode},
};
use sporo_engine::{
    Error,
    fossil::Fault,
    inspect::{Body, Diff, Reader, Why},
};
use sporo_grow::{Grow, Profiled};
use sporo_habitat::{Habitat, ProcessSimulator};
use sporo_store_fs::Folder;
use sporo_store_sqlite::Sqlite;
use std::{env, ffi::OsStr, fmt::Write, path::Path, path::PathBuf};

/// The most rules a fuel profile names.
const PROFILE_RULES: usize = 10;

fn refuse(code: &str, reason: impl std::fmt::Display) -> String {
    format!("sporo:1: {code} {}", printable(&reason.to_string()))
}

fn engine_error(error: Error) -> String {
    let message = match error {
        Error::Replay(fault) | Error::Fossil(fault) => {
            if let Fault::Differs(what) = &fault
                && (what.contains(" has template ") || what.contains(" has sandbox "))
            {
                return refuse("SP0064", what);
            }
            fault.to_string()
        }
        Error::EngineVersion { stored, running } => {
            format!("the run was made by engine version {stored}, and this is {running}")
        }
        Error::Invalid(reason) => reason,
        Error::Store(e) => super::store_message(e),
        other => format!("{other:?}"),
    };
    refuse("SP0099", message)
}

/// One project's stores, read only.
struct Project {
    root: PathBuf,
    database: PathBuf,
    meta: Sqlite,
    blobs: Folder,
    now: i64,
    template: Grow,
}

impl Project {
    fn open() -> Result<Self, String> {
        let cwd = env::current_dir().map_err(|e| refuse("SP0004", e))?;
        let root = super::project_root(&cwd, "sporo").map_err(|e| printable(&e))?;
        let root = root.to_owned();
        let dir = root.join(".sporo");
        let database = dir.join("store.sqlite");
        if !database.is_file() {
            return Err(refuse("SP0099", "this project has no store"));
        }
        let store = |e| refuse("SP0099", super::store_message(e));
        Ok(Self {
            meta: Sqlite::read_only(&database).map_err(store)?,
            blobs: Folder::existing(dir.join("blobs")).map_err(store)?,
            now: super::search::now().map_err(|e| refuse("SP0099", e))?,
            template: super::habitat::template("template")?,
            root,
            database,
        })
    }

    fn reader(&self) -> Reader<'_> {
        Reader {
            meta: &self.meta,
            blobs: &self.blobs,
            now: self.now,
            version: env!("CARGO_PKG_VERSION"),
        }
    }
}

/// A full candidate id, or the fossil or bundle file that names one.
fn candidate(given: &OsStr) -> Result<Sha256, String> {
    match given.to_str().map(reference) {
        Some(Ok(id)) => Ok(id),
        _ => super::fossil::candidate(Path::new(given)),
    }
}

fn gene(value: GeneValue) -> String {
    match value {
        GeneValue::Int(n) => n.to_string(),
        GeneValue::Choice(i) => i.to_string(),
        GeneValue::Float(bits) => f64::from_bits(bits).to_string(),
    }
}

pub fn why(cand: &OsStr, path: Option<&OsStr>) -> Result<(), String> {
    let id = candidate(cand)?;
    let project = Project::open()?;
    let why = project
        .reader()
        .why(&project.template, id)
        .map_err(engine_error)?;
    let path = path.map(|p| p.to_string_lossy());
    print!("{}", explanation(id, &why, path.as_deref())?);
    Ok(())
}

fn explanation(id: Sha256, why: &Why, path: Option<&str>) -> Result<String, String> {
    let (rules, others) = why.select(path).ok_or_else(|| {
        let path = path.unwrap_or_default();
        refuse("SP0099", format!("no rule of this trace is under {path}"))
    })?;
    let parents: Vec<_> = why.parents.iter().map(ToString::to_string).collect();
    let none = |text: String| {
        if text.is_empty() { "none".into() } else { text }
    };
    let mut out = format!(
        "candidate {id}\nrun {}\nseason {}\nniche {}\nchild {}\nkind {}\nparents {}\ngate {}\n",
        why.run,
        why.season,
        none(printable(&why.niche)),
        why.child,
        why.kind,
        none(parents.join(" ")),
        printable(&why.gate),
    );
    for rule in rules {
        let (name, baseline) = (printable(&rule.path), gene(rule.baseline));
        let _ = write!(
            out,
            "rule {name} baseline {baseline} value {}",
            gene(rule.value)
        );
        if let Some(o) = &rule.origin {
            let _ = write!(out, " from {} season {} {}", o.candidate, o.season, o.kind);
            if o.cut {
                out.push_str(" (line cut there)");
            }
        }
        out.push('\n');
    }
    if path.is_none() {
        let _ = writeln!(out, "{others} other rules keep the baseline value");
    }
    Ok(out)
}

pub fn diff(left: Option<&OsStr>, right: &OsStr) -> Result<(), String> {
    let left = left.map(candidate).transpose()?;
    let right = candidate(right)?;
    let project = Project::open()?;
    let diff = project
        .reader()
        .diff(&project.template, left, right)
        .map_err(engine_error)?;
    print!("{}", comparison(left, right, &diff));
    Ok(())
}

fn number(value: Option<f64>) -> String {
    value.map_or("none".into(), |v| v.to_string())
}
fn leaf(value: &Option<Value>) -> String {
    value
        .as_ref()
        .map_or("none".into(), |v| printable(&v.to_string()))
}

fn comparison(left: Option<Sha256>, right: Sha256, d: &Diff) -> String {
    let left = left.map_or("baseline".into(), |id| id.to_string());
    let mut out = format!(
        "left {left}\nright {right}\nanswers changed {} of {} cases stored for both sides\n\
         missing left {} right {} of {}\n",
        d.changed, d.compared, d.missing[0], d.missing[1], d.cases
    );
    for change in &d.biggest {
        let case = printable(&change.case);
        let _ = writeln!(out, "change {case} size {}", change.size);
        for (path, a, b) in &change.leaves {
            let _ = writeln!(out, "  {} {} -> {}", printable(path), leaf(a), leaf(b));
        }
    }
    for scope in &d.scopes {
        let name = match &scope.niche {
            None => "overall".into(),
            Some(niche) => format!("niche {}", printable(niche)),
        };
        let [a, b] = scope.score.map(number);
        let _ = writeln!(out, "scope {name} score left {a} right {b}");
        for line in &scope.lines {
            let [a, b] = line.values.map(number);
            let (measure, base) = (printable(&line.measure), line.baseline);
            let _ = writeln!(out, "  {measure} baseline {base} left {a} right {b}");
        }
    }
    let [a, b] = [&d.gates[0], &d.gates[1]].map(|g| printable(g));
    let change = match (a.as_str(), b.as_str()) {
        ("pass", "pass") => "unchanged",
        (_, "pass") => "newly passes",
        ("pass", _) => "newly fails",
        _ => "unchanged",
    };
    let _ = writeln!(out, "gate left {a}\ngate right {b}\ngate change {change}");
    let _ = writeln!(out, "body fuel left {} right {}", d.fuel[0], d.fuel[1]);
    out
}

/// The simulator that the run's plan names, if its manifest is still the same bytes.
fn habitat(root: &Path, body: &Body) -> Result<Habitat, String> {
    let changed = |reason: &str| refuse("SP0077", reason);
    let plan = decode(body.plan.bytes()).map_err(|e| refuse("SP0099", e))?;
    let name = plan["habitat"]["simulate"].as_str().unwrap_or_default();
    let dir = root.join("habitats");
    let file = dir.join(format!("{name}.sim.toml"));
    let bytes = super::read(&file).map_err(|e| printable(&e))?;
    if plan["manifest_hash"] != Sha256::digest(&bytes).to_string() {
        return Err(changed("the manifest changed"));
    }
    let manifest = sporo_plan::manifest(&bytes, name).map_err(|e| changed(&e.message))?;
    // The error names the owner's files (R-SEC-08).
    Habitat::read(&dir, manifest.data()).map_err(|e| printable(&e.to_string()))
}

/// Run one case in a fresh process, on the SimId and settings the run searched with.
fn simulate(root: &Path, body: &Body, tuned: &[u8], case: &Case) -> Result<Vec<u8>, String> {
    let habitat = habitat(root, body)?;
    let tuned = decode(tuned).map_err(|e| refuse("SP0099", e))?;
    let failed = |e: sporo_habitat::Error| printable(&e.to_string());
    let mut sim = ProcessSimulator::start(&habitat, &tuned, &case.case).map_err(failed)?;
    let ids = sim.identity();
    if (ids.sim, ids.settings) != (body.sim, body.settings) {
        return Err(refuse("SP0077", "the simulator changed since the search"));
    }
    let results = sim.simulate(std::slice::from_ref(case)).map_err(failed)?;
    sim.finish().map_err(failed)?;
    let [result] = results.as_slice() else {
        return Err(refuse("SP0099", "the simulator gave another result count"));
    };
    canonical(result).map_err(|e| refuse("SP0099", e))
}

fn same(equal: bool) -> &'static str {
    if equal { "same" } else { "different" }
}

/// The fuel of each rule in trace order. The fuel since the previous call belongs to the rule that
/// the call names, and the rest follows the last call.
fn parts(marks: &[(String, u64)], total: u64) -> (Vec<(&str, u64)>, u64) {
    let mut before = 0;
    let rules = marks.iter().map(|(path, used)| {
        let part = used - before;
        before = *used;
        (path.as_str(), part)
    });
    let rules = rules.collect();
    (rules, total - before)
}

/// What the store has of a body run.
struct Stored<'a> {
    output: &'a Result<Vec<u8>, String>,
    trace: &'a [Sha256],
    fuel: i64,
}

/// The part of a debug report that growing the body again gives. Also whether it matches the store.
fn growth_report(stored: Stored, grown: &Profiled) -> (String, bool) {
    let again = &grown.growth;
    let mut out = String::new();
    let outcome = match &again.output {
        Ok(_) => "ok".into(),
        Err(reason) if grown.stopped => format!("stopped {reason}"),
        Err(reason) => format!("gate {reason}"),
    };
    let _ = writeln!(out, "outcome {}", printable(&outcome));
    let output = again.output == *stored.output;
    let trace = again.trace == stored.trace;
    let fuel = i64::try_from(again.fuel) == Ok(stored.fuel);
    let _ = writeln!(out, "output {}\ntrace {}", same(output), same(trace));
    let _ = write!(out, "fuel {} {}", again.fuel, same(fuel));
    if !fuel {
        let _ = write!(out, " (stored {})", stored.fuel);
    }
    out.push('\n');

    let (rules, rest) = parts(&grown.profile.marks, again.fuel);
    let mut largest = rules.clone();
    largest.sort_by_key(|(_, fuel)| std::cmp::Reverse(*fuel));
    let shown = largest.len().min(PROFILE_RULES);
    out.push_str("fuel profile\n");
    for (path, fuel) in &largest[..shown] {
        let _ = writeln!(out, "  {} {fuel}", printable(path));
    }
    if shown < largest.len() {
        let sum: u64 = largest[shown..].iter().map(|r| r.1).sum();
        let _ = writeln!(out, "  {} other rules {sum}", largest.len() - shown);
    }
    let _ = writeln!(out, "  after the last rule {rest}");

    if grown.stopped {
        let last = rules.last().map_or("none".into(), |r| printable(r.0));
        let _ = writeln!(out, "last rule {last}\nbacktrace");
        for (i, frame) in grown.profile.frames.iter().enumerate() {
            let offset = frame.offset.map_or("?".into(), |o| format!("{o:#x}"));
            let function = printable(&frame.function);
            let _ = writeln!(out, "  #{i} {function} at {offset}");
        }
    }
    (out, output && trace && fuel)
}

/// D-84 item 5. The category and the unit count of this candidate's test, and nothing else of it.
fn promotion(project: &Project, run: Sha256, id: Sha256) -> Result<Option<String>, String> {
    let store = |e| refuse("SP0099", super::store_message(e));
    // A second handle, because the reader's port has no view of claims.
    let tested = Sqlite::read_only(&project.database)
        .and_then(|store| store.tested_category(run, id))
        .map_err(store)?;
    let Some((verdict, units)) = tested else {
        return Ok(None);
    };
    let category = match verdict.as_deref() {
        None => "no verdict",
        Some("pass") => "pass",
        Some("fail") => "fail",
        Some("undefined") => "undefined",
        Some(_) => return Err(refuse("SP0099", "damaged promotion result")),
    };
    Ok(Some(format!("promotion {category} units {units}")))
}

pub fn debug(cand: &OsStr, case: Option<&OsStr>) -> Result<(), String> {
    let id = candidate(cand)?;
    let project = Project::open()?;
    let reader = project.reader();
    let body = reader.body(&project.template, id).map_err(engine_error)?;
    // The same message for every other case, and nothing about it is looked up.
    let case = case
        .map(|given| {
            let found = match given.to_str() {
                Some(given) => reader.case(&body, given).map_err(engine_error)?,
                None => None,
            };
            found.ok_or_else(|| refuse("SP0100", "not a train case of this run"))
        })
        .transpose()?;
    let grown = project
        .template
        .profiled(&body.plan, &body.baseline, &body.genome)
        .map_err(|e| refuse("SP0099", format!("{e:?}")))?;
    let stored = Stored {
        output: &body.output,
        trace: &body.trace,
        fuel: body.fuel,
    };
    let (report, matches) = growth_report(stored, &grown);
    let tested = promotion(&project, body.run, id)?;
    print!("candidate {id}\n{report}");
    let mut differs = vec![];
    // Kept until the rest of the report is out.
    let mut failure = None;
    if !matches {
        differs.push("body");
    }
    if let Some((case, stored)) = case {
        println!("case {}", printable(&case.case));
        match &body.output {
            Err(_) => println!("case not run, the body has no output"),
            Ok(tuned) => match simulate(&project.root, &body, tuned, &case) {
                Err(e) => failure = Some(e),
                Ok(result) => {
                    println!("result {}", printable(&String::from_utf8_lossy(&result)));
                    let found = match &stored {
                        None => "not stored",
                        Some(stored) => same(*stored == result),
                    };
                    println!("case {found}");
                    if found == "different" {
                        differs.push("simulator");
                    }
                }
            },
        }
    }
    if let Some(line) = tested {
        println!("{line}");
    }
    let mut errors = vec![];
    if !differs.is_empty() {
        let parts = differs.join(" and ");
        let reason = format!("the {parts} differs from the store");
        errors.push(refuse("SP0101", reason));
    }
    errors.extend(failure);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sporo_core::season::Growth;
    use sporo_engine::inspect::{Line, Scope, changes};
    use sporo_grow::{Frame, Profile};

    fn id(byte: u8) -> Sha256 {
        Sha256([byte; 32])
    }

    /// AC-M1-22. Another template or sandbox and another engine have their own codes.
    #[test]
    fn refusal_codes() {
        let differs = |what: &str| engine_error(Error::Replay(Fault::Differs(what.into())));
        for part in ["template", "sandbox"] {
            let refused = differs(&format!("Season row 1 has {part} 2, not 3"));
            assert!(refused.starts_with("sporo:1: SP0064 "), "{refused}");
        }
        assert!(differs("Run row 1 is not what").starts_with("sporo:1: SP0099 "));
        let version = Error::EngineVersion {
            stored: "0.0.1\n".into(),
            running: "0.1.0".into(),
        };
        assert_eq!(
            engine_error(version),
            "sporo:1: SP0099 the run was made by engine version 0.0.1\\u000a, and this is 0.1.0"
        );
    }

    /// AC-M1-22. Hand-made results give these bytes, so the size is the sum of each leaf's step
    /// over its range, larger first and then by case id.
    #[test]
    fn comparison_text() {
        let pairs: [(&str, &str, &str); 3] = [
            (
                "c2",
                r#"{"gap":1,"kind":"a\u001b"}"#,
                r#"{"gap":3,"kind":"b"}"#,
            ),
            (
                "c3",
                r#"{"gap":5,"kind":"a"}"#,
                r#"{"gap":5,"kind":"a","x":2}"#,
            ),
            ("c1", r#"{"gap":1,"kind":"a"}"#, r#"{"gap":5,"kind":"a"}"#),
        ];
        let pairs: Vec<_> = pairs
            .iter()
            .map(|(c, l, r)| (*c, l.as_bytes(), r.as_bytes()))
            .collect();
        let (changed, biggest) = changes(&pairs).unwrap();
        let diff = Diff {
            cases: 5,
            compared: 3,
            changed,
            missing: [1, 2],
            biggest,
            scopes: vec![Scope {
                niche: Some("fa\nst".into()),
                score: [Some(0.5), None],
                lines: vec![Line {
                    measure: "gap".into(),
                    baseline: 2.5,
                    values: [Some(1.0), None],
                }],
            }],
            gates: ["pass".into(), "open: no".into()],
            fuel: [10, 12],
        };
        let right = id(1);
        assert_eq!(
            comparison(None, right, &diff),
            format!(
                "left baseline\nright {right}\n\
                 answers changed 3 of 3 cases stored for both sides\nmissing left 1 right 2 of 5\n\
                 change c2 size 1.5\n  gap 1 -> 3\n  kind \"a\\u001b\" -> \"b\"\n\
                 change c1 size 1\n  gap 1 -> 5\n\
                 change c3 size 1\n  x none -> 2\n\
                 scope niche fa\\u000ast score left 0.5 right none\n  gap baseline 2.5 left 1 right none\n\
                 gate left pass\ngate right open: no\ngate change newly fails\nbody fuel left 10 right 12\n"
            )
        );
    }

    fn grown(stopped: bool, marks: &[(&str, u64)], fuel: u64) -> Profiled {
        let output = if stopped {
            Err("OutOfFuel".into())
        } else {
            Ok(vec![1])
        };
        Profiled {
            growth: Growth {
                output,
                trace: vec![],
                fuel,
            },
            profile: Profile {
                marks: marks.iter().map(|&(p, f)| (p.into(), f)).collect(),
                frames: vec![Frame {
                    function: "template::decide".into(),
                    offset: Some(26),
                }],
            },
            stopped,
        }
    }

    /// AC-M1-22, R-ARC-07. The parts sum to the total, the ten largest are named, and a stopped
    /// body names its last rule and its frames. A stored run that differs is told apart.
    #[test]
    fn profile_text() {
        let names: Vec<_> = (0..12).map(|i| format!("cards.{i}.attack")).collect();
        // Rule `i` used `i + 1`, but the last two tie at 3.
        let parts = [1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 3, 3];
        let mut used = 0;
        let marks: Vec<_> = names
            .iter()
            .zip(parts)
            .map(|(n, p)| {
                used += p;
                (n.as_str(), used)
            })
            .collect();
        let body = grown(true, &marks, 100);
        let same = Stored {
            output: &body.growth.output,
            trace: &[],
            fuel: 100,
        };
        let (report, matches) = growth_report(same, &body);
        assert!(matches);
        assert_eq!(
            report,
            "outcome stopped OutOfFuel\noutput same\ntrace same\nfuel 100 same\nfuel profile\n  \
             cards.9.attack 11\n  cards.8.attack 10\n  cards.7.attack 9\n  cards.6.attack 8\n  \
             cards.5.attack 7\n  cards.4.attack 6\n  cards.3.attack 5\n  cards.2.attack 4\n  \
             cards.10.attack 3\n  cards.11.attack 3\n  2 other rules 3\n  after the last rule 31\n\
             last rule cards.11.attack\nbacktrace\n  #0 template::decide at 0x1a\n"
        );

        let body = grown(false, &[("cards.1.attack", 7)], 9);
        let altered = Stored {
            output: &Ok(vec![2]),
            trace: &[id(3)],
            fuel: 8,
        };
        let (report, matches) = growth_report(altered, &body);
        assert!(!matches);
        assert_eq!(
            report,
            "outcome ok\noutput different\ntrace different\nfuel 9 different (stored 8)\n\
             fuel profile\n  cards.1.attack 7\n  after the last rule 2\n"
        );
    }
}
