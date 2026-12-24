//! D-61 retries re-establish the handshake, tuned value and current record table.
use crate::Case;
use crate::{
    Error, Habitat, Ids, Result, canonical,
    identity::Hello,
    process::{Process, request},
};
use serde_json::{Value, json};
use sporo_core::hash::Sha256;
use sporo_core::season::{Identity, Session, Simulator};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Table {
    rows: Vec<Value>,
    hash: String,
}
impl Table {
    pub fn rows(&self) -> &[Value] {
        &self.rows
    }
    pub fn units(&self) -> Vec<crate::Unit> {
        self.rows
            .iter()
            .map(|row| crate::Unit {
                id: row["unit"].as_str().expect("validated unit").into(),
                tags: serde_json::from_value(row["tags"].clone()).expect("validated unit tags"),
            })
            .collect()
    }
    /// D-56. The same bytes used for the protocol table digest.
    pub fn canonical_rows(&self) -> Result<Vec<u8>> {
        canonical(&json!(self.rows))
    }
    fn load(&self) -> Value {
        json!({"op":"table","rows":self.rows,"table":self.hash})
    }
}

enum Retry {
    Same,
    Isolate,
    Timeout,
}

pub struct ProcessSimulator<'a> {
    habitat: &'a Habitat,
    process: Option<Process>,
    ids: Option<Identity>,
    load: Value,
    table: Option<Table>,
    case: String,
}

fn bad(s: impl ToString) -> Error {
    Error::InfraError(s.to_string())
}
fn ack(v: Value) -> Result<()> {
    if v != json!({}) {
        return Err(bad("expected empty acknowledgement"));
    }
    Ok(())
}
fn values(mut v: Value, key: &str, n: usize) -> Result<Vec<Value>> {
    match v.get_mut(key).map(Value::take) {
        Some(Value::Array(rows)) if rows.len() == n => Ok(rows),
        _ => Err(bad(format!("expected {n} {key}"))),
    }
}
fn number(v: &Value) -> Result<f64> {
    match v.as_str() {
        Some("nan") => Ok(f64::NAN),
        Some("inf") => Ok(f64::INFINITY),
        Some("-inf") => Ok(f64::NEG_INFINITY),
        _ => v.as_f64().ok_or_else(|| bad("expected measure number")),
    }
}

fn simulation(cases: &[Case], tuned_hash: &Value) -> Value {
    let rows: Vec<_> = cases
        .iter()
        .map(|c| json!({"case":c.case,"input":c.input,"seed":c.seed}))
        .collect();
    json!({"op":"simulate","cases":rows,"tuned_hash":tuned_hash})
}

impl Habitat {
    pub fn validate(&self, cases: &[Case]) -> Result<()> {
        if cases.is_empty() {
            return Err(Error::Case("empty sample".into()));
        }
        let tags = self.manifest["units"]["tags"].as_object().unwrap();
        let mut units = BTreeMap::new();
        for c in cases {
            c.validate_structure().map_err(Error::Case)?;
            if let Some(fields) = &self.summarize_input {
                for field in fields {
                    if c.input.get(field).is_none() {
                        return Err(Error::Setup(format!(
                            "case {} missing summarize_input field {field}",
                            c.case
                        )));
                    }
                }
            }
            for unit in &c.units {
                if unit.tags.len() != tags.len()
                    || unit.tags.iter().any(|(k, v)| {
                        tags.get(k)
                            .and_then(Value::as_array)
                            .is_none_or(|vs| !vs.iter().any(|x| x == v))
                    })
                    || units
                        .insert(&unit.id, &unit.tags)
                        .is_some_and(|old| old != &unit.tags)
                {
                    return Err(Error::Case(format!(
                        "{} invalid tags for {}",
                        c.case, unit.id
                    )));
                }
            }
        }
        Ok(())
    }
    /// D-99. Refuse cases that no summary can carry, or a batch that no simulate request can.
    /// `0` is the shortest result, so cases that fit are never refused.
    pub fn check_requests<'c>(
        &self,
        cases: &[Case],
        batches: impl IntoIterator<Item = &'c [Case]>,
    ) -> Result<()> {
        let fits = |mut msg: Value| {
            msg["seq"] = 0.into();
            request(&msg).map(drop)
        };
        let hash = json!(Sha256([0; 32]).to_string());
        for batch in batches {
            fits(simulation(batch, &hash))?;
        }
        fits(self.summary(cases, std::iter::repeat(&json!(0))))
    }
    fn summary<'v>(&self, cases: &[Case], results: impl IntoIterator<Item = &'v Value>) -> Value {
        let rows = cases
            .iter()
            .zip(results)
            .map(|(c, r)| {
                let input = match &self.summarize_input {
                    None => c.input.clone(),
                    Some(fields) => Value::Object(
                        fields
                            .iter()
                            .map(|k| (k.clone(), c.input[k].clone()))
                            .collect(),
                    ),
                };
                let mut row = json!({"case":c.case,"result":r,"units":c.units});
                row["input"] = input;
                row
            })
            .collect();
        let mut msg = json!({"op":"summarize"});
        msg["cases"] = Value::Array(rows);
        msg
    }
    fn handshake(&self, p: &mut Process) -> Result<Identity> {
        let hello = p.call(json!({"op":"hello","protocol":[1]}), self.timeouts.start_ms)?;
        if !hello.is_object() {
            return Err(bad("expected handshake object"));
        }
        let h: Hello = serde_json::from_value(hello).map_err(bad)?;
        if [
            &h.language,
            &h.language_version,
            &h.sdk,
            &h.sdk_version,
            &h.platform,
        ]
        .iter()
        .any(|s| s.is_empty())
        {
            return Err(bad("empty handshake field"));
        }
        if h.protocol != 1 {
            return Err(Error::Setup(format!("protocol 1, peer {}", h.protocol)));
        }
        for (key, names) in [("measures", &h.measures), ("checks", &h.checks)] {
            let expected: BTreeSet<_> = self.manifest[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|d| d["name"].as_str().unwrap())
                .collect();
            if names.len() != expected.len()
                || names.iter().map(String::as_str).collect::<BTreeSet<_>>() != expected
            {
                return Err(Error::Setup(format!(
                    "registered {key} differ from manifest"
                )));
            }
        }
        if self.diagnostics {
            eprintln!("simulator {} on {}", self.argv[0], h.platform);
        }
        self.preimages(&h)
    }
}

impl<'a> ProcessSimulator<'a> {
    pub fn start(habitat: &'a Habitat, tuned: &Value, case: &str) -> Result<Self> {
        let hash = Sha256::digest(&canonical(tuned)?).to_string();
        let mut sim = Self {
            habitat,
            process: None,
            ids: None,
            table: None,
            case: case.into(),
            load: json!({"op":"load","tuned":tuned,"tuned_hash":hash}),
        };
        sim.retry(4, |_| Ok(()))?;
        Ok(sim)
    }
    pub fn identity(&self) -> Ids {
        Ids::from(self.ids.as_ref().unwrap())
    }
    fn connect(&mut self) -> Result<()> {
        self.process = Some(Process::spawn(self.habitat)?);
        let p = self.process.as_mut().unwrap();
        let ids = self.habitat.handshake(p)?;
        if self.ids.as_ref().is_some_and(|old| *old != ids) {
            return Err(Error::Setup("identity changed on restart".into()));
        }
        self.ids = Some(ids);
        let ms = self.habitat.timeouts.call_ms;
        ack(p.call(self.load.clone(), ms)?)?;
        if let Some(table) = &self.table {
            ack(p.call(table.load(), ms)?)?;
        }
        Ok(())
    }
    /// Close stdin and validate stdout through EOF before accepting the run.
    pub fn finish(mut self) -> Result<()> {
        self.close()
    }
    fn close(&mut self) -> Result<()> {
        if let Some(mut process) = self.process.take() {
            process.finish().map_err(|e| match e {
                Error::InfraError(reason) => bad(format!("{} {reason}", self.case)),
                other => other,
            })?;
        }
        Ok(())
    }

    fn attempt<T>(
        &mut self,
        action: impl FnOnce(&mut Process) -> Result<T>,
    ) -> std::result::Result<T, (Error, Retry)> {
        let ready = if self.process.is_none() {
            self.connect()
        } else {
            Ok(())
        };
        match ready.and_then(|_| action(self.process.as_mut().unwrap())) {
            Err(Error::InfraError(s)) => {
                let Some(mut p) = self.process.take() else {
                    return Err((bad(format!("{} {s}", self.case)), Retry::Same));
                };
                let stderr = p.abort();
                let case = p.peer_case.as_ref().unwrap_or(&self.case);
                let retry = if p.batch_timeout {
                    Retry::Timeout
                } else if p.peer_case.is_none() {
                    Retry::Isolate
                } else {
                    Retry::Same
                };
                Err((bad(format!("{case} {s} {stderr}")), retry))
            }
            Err(Error::Setup(s)) => Err((
                Error::Setup(format!(
                    "{} {} {s}",
                    self.habitat.manifest["name"], self.case
                )),
                Retry::Same,
            )),
            Err(e) => Err((e, Retry::Same)),
            Ok(value) => Ok(value),
        }
    }
    fn retry<T>(
        &mut self,
        attempts: u32,
        mut action: impl FnMut(&mut Process) -> Result<T>,
    ) -> Result<T> {
        for attempt in 1..=attempts {
            match self.attempt(&mut action) {
                Err((Error::InfraError(_), _)) if attempt < attempts => continue,
                other => return other.map_err(|(e, _)| e),
            }
        }
        unreachable!()
    }
    fn batch(&mut self, cases: &[Case], remaining: &mut u32) -> Result<Vec<Value>> {
        let msg = simulation(cases, &self.load["tuned_hash"]);
        let ms = self
            .habitat
            .timeouts
            .case_ms
            .saturating_mul(cases.len() as u64);
        loop {
            self.case.clone_from(&cases[0].case);
            match self.attempt(|p| values(p.call(msg.clone(), ms)?, "results", cases.len())) {
                Err((err @ Error::InfraError(_), retry)) if *remaining > 0 => {
                    *remaining -= 1;
                    if cases.len() == 1 || matches!(retry, Retry::Same) {
                        continue;
                    }
                    // D-61: the split and any subsequent restart share the original budget.
                    let mut results = Vec::new();
                    for case in cases {
                        results.extend(self.batch(std::slice::from_ref(case), remaining)?);
                    }
                    if matches!(retry, Retry::Timeout) {
                        return Ok(results);
                    }
                    // Successful singles must not hide a malformed batch-only reply.
                    if *remaining == 0 {
                        return Err(err);
                    }
                    *remaining -= 1;
                    self.close()?;
                }
                other => return other.map_err(|(e, _)| e),
            }
        }
    }
    pub fn simulate(&mut self, cases: &[Case]) -> Result<Vec<Value>> {
        self.habitat.validate(cases)?;
        self.batch(cases, &mut 3)
    }

    pub fn summarize(&mut self, cases: &[Case], results: &[Value]) -> Result<Table> {
        self.habitat.validate(cases)?;
        self.case = cases[0].case.clone();
        if results.len() != cases.len() {
            return Err(Error::Case(format!("{} result count", self.case)));
        }
        let units: BTreeMap<_, _> = cases
            .iter()
            .flat_map(|c| &c.units)
            .map(|u| (u.id.as_str(), &u.tags))
            .collect();
        let habitat = self.habitat;
        let ms = self.habitat.timeouts.call_ms;
        self.retry(4, |p| {
            let records = values(
                p.call(habitat.summary(cases, results), ms)?,
                "records",
                units.len(),
            )?;
            let mut sorted = BTreeMap::new();
            for r in records {
                let id = r["unit"].as_str().ok_or_else(|| bad("missing unit"))?;
                let tags = units
                    .get(id)
                    .ok_or_else(|| bad(format!("unknown unit {id}")))?;
                if r.get("record").is_none()
                    || sorted
                        .insert(
                            id.to_owned(),
                            json!({"unit":id,"tags":tags,"record":r["record"]}),
                        )
                        .is_some()
                {
                    return Err(bad(format!("invalid record {id}")));
                }
            }
            let rows: Vec<_> = sorted.into_values().collect();
            let hash = Sha256::digest(&canonical(&json!(rows))?).to_string();
            Ok(Table { rows, hash })
        })
    }
    pub fn table(&mut self, table: Table) -> Result<()> {
        if self.table.is_some() {
            self.forget()?;
        }
        let ms = self.habitat.timeouts.call_ms;
        self.retry(4, |p| ack(p.call(table.load(), ms)?))?;
        self.table = Some(table);
        Ok(())
    }
    pub fn forget(&mut self) -> Result<()> {
        if let Some(table) = &self.table {
            let msg = json!({"op":"forget","table":table.hash});
            let ms = self.habitat.timeouts.call_ms;
            self.retry(4, |p| ack(p.call(msg.clone(), ms)?))?;
            self.table = None;
        }
        Ok(())
    }
    pub fn measure(&mut self, name: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>> {
        let table = self.table.as_ref().ok_or_else(|| bad("missing table"))?;
        if selections.is_empty() || selections.iter().flatten().any(|&i| i >= table.rows.len()) {
            return Err(bad("invalid selection"));
        }
        let msg = json!({"op":"measure","measure":name,"selections":selections,"table":table.hash});
        let ms = self
            .habitat
            .timeouts
            .call_ms
            .saturating_mul(selections.len() as u64);
        self.retry(4, |p| {
            values(p.call(msg.clone(), ms)?, "values", selections.len())?
                .iter()
                .map(number)
                .collect()
        })
    }
    pub fn measure_output(&mut self, name: &str, baseline: &Value) -> Result<f64> {
        let msg = json!({"op":"measure_output","measure":name,"tuned":self.load["tuned"],"baseline":baseline});
        let ms = self.habitat.timeouts.call_ms;
        self.retry(4, |p| number(&p.call(msg.clone(), ms)?["value"]))
    }
    pub fn check(&mut self, name: &str, params: &Value, baseline: &Value) -> Result<Value> {
        let msg = json!({"op":"check","check":name,"params":params,"tuned":self.load["tuned"],"baseline":baseline});
        let ms = self.habitat.timeouts.call_ms;
        self.retry(4, |p| {
            let v = p.call(msg.clone(), ms)?;
            if !v["pass"].is_boolean() || v.get("reason").is_some_and(|s| !s.is_string()) {
                return Err(bad("invalid check reply"));
            }
            Ok(v)
        })
    }
}

/// AC-M1-12, D-56
#[test]
fn summarize_preserves_unit_tags_and_records() {
    let table = Table {
        rows: vec![json!({"unit":"u","tags":{"map":"a"},"record":{"wins":2}})],
        hash: String::new(),
    };
    assert_eq!(
        table.canonical_rows().unwrap(),
        br#"[{"record":{"wins":2},"tags":{"map":"a"},"unit":"u"}]"#
    );
}

impl sporo_core::measure::MeasureSet for ProcessSimulator<'_> {
    type Error = Error;
    fn check(&mut self, name: &str, params: &Value, baseline: &Value) -> Result<Option<String>> {
        let reply = self.check(name, params, baseline)?;
        Ok((reply["pass"] == false)
            .then(|| reply["reason"].as_str().unwrap_or_default().to_owned()))
    }
    fn measure(&mut self, name: &str, selections: &[Vec<usize>]) -> Result<Vec<f64>> {
        self.measure(name, selections)
    }
    fn measure_output(&mut self, name: &str, baseline: &Value) -> Result<f64> {
        self.measure_output(name, baseline)
    }
}

impl Simulator for Habitat {
    type Error = Error;
    type Session<'a> = ProcessSimulator<'a>;
    fn validate_cases(&self, cases: &[Case]) -> Result<()> {
        self.validate(cases)
    }
    fn identity(&self, baseline: &Value, case: &str) -> Result<Identity> {
        let session = ProcessSimulator::start(self, baseline, case)?;
        let id = session.ids.clone().unwrap();
        session.finish()?;
        Ok(id)
    }
    fn start(
        &self,
        tuned: &Value,
        case: &str,
        expected: &Identity,
    ) -> Result<ProcessSimulator<'_>> {
        let session = ProcessSimulator::start(self, tuned, case)?;
        if session.ids.as_ref() != Some(expected) {
            return Err(Error::Setup("identity changed during search".into()));
        }
        Ok(session)
    }
}
impl Session for ProcessSimulator<'_> {
    fn simulate(&mut self, cases: &[Case]) -> Result<Vec<Value>> {
        self.simulate(cases)
    }
    fn summarize(&mut self, cases: &[Case], results: &[Value]) -> Result<Vec<crate::Unit>> {
        let table = self.summarize(cases, results)?;
        let units = table.units();
        self.table(table)?;
        Ok(units)
    }
    fn finish(self) -> Result<()> {
        self.finish()
    }
}
