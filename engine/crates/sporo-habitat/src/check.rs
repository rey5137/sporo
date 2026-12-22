//! RFC 0002 §8. Exercise every fixture, in precheck stream order.
use crate::{Case, Error, Habitat, Ids, ProcessSimulator, Result, Table, canonical};
use serde_json::{Value, json};
use sporo_core::plan::Plan;
use sporo_core::streams::{Stream, precheck_key};

struct Observation {
    ids: Ids,
    results: Vec<Value>,
    table: Table,
    measures: Vec<(String, Vec<u64>)>,
    checks: Vec<(String, Vec<u8>)>,
}

fn changed(case: &Case, what: &str) -> Error {
    Error::Determinism(format!("{} {what} differs", case.case))
}

fn selections(table: &Table) -> Vec<Vec<usize>> {
    let n = table.rows().len();
    vec![(0..n).collect(), (0..n).rev().collect(), vec![0, 0]]
}

fn check_singles(
    sim: &mut ProcessSimulator<'_>,
    first: &Case,
    name: &str,
    selections: &[Vec<usize>],
    expected: &[u64],
) -> Result<()> {
    for (selection, &bits) in selections.iter().zip(expected) {
        let single = sim.measure(name, std::slice::from_ref(selection))?[0];
        if bits != single.to_bits() {
            return Err(changed(first, &format!("measure {name} chunk")));
        }
    }
    Ok(())
}

fn compare(cases: &[Case], a: &[Value], b: &[Value]) -> Result<()> {
    for ((case, left), right) in cases.iter().zip(a).zip(b) {
        if canonical(left)? != canonical(right)? {
            return Err(changed(case, "simulation"));
        }
    }
    Ok(())
}

impl Habitat {
    fn observe(
        &self,
        tuned: &Value,
        baseline: &Value,
        cases: &[Case],
        plan: &Plan,
    ) -> Result<Observation> {
        let first = &cases[0];
        let mut sim = ProcessSimulator::start(self, tuned, &first.case)?;
        let mut checks = Vec::new();
        for decl in self.manifest["checks"].as_array().into_iter().flatten() {
            let name = decl["name"].as_str().unwrap();
            let mut params: Vec<_> = plan
                .checks()
                .filter(|(n, _)| *n == name)
                .map(|(_, params)| params)
                .collect();
            if params.is_empty() {
                if decl["params"] != json!({}) {
                    return Err(Error::Setup(format!(
                        "{} no parameters for {name} in thrive.must",
                        first.case
                    )));
                }
                params.push(json!({}));
            }
            for args in params {
                let reply = sim.check(name, &args, baseline)?;
                if reply["pass"] == false && plan.checks().any(|(n, _)| n == name) {
                    return Err(Error::Setup(format!(
                        "{} baseline {name} failed: {}",
                        first.case, reply["reason"]
                    )));
                }
                checks.push((name.into(), canonical(&reply)?));
            }
        }
        let results = sim.simulate(cases)?;
        let table = sim.summarize(cases, &results)?;
        let selections = selections(&table);
        sim.table(table.clone())?;
        let mut measures = Vec::new();
        for declaration in self.manifest["measures"].as_array().unwrap() {
            let name = declaration["name"].as_str().unwrap();
            let bits = if declaration["kind"] == "output" {
                vec![sim.measure_output(name, baseline)?.to_bits()]
            } else {
                let chunk: Vec<_> = sim
                    .measure(name, &selections)?
                    .into_iter()
                    .map(f64::to_bits)
                    .collect();
                check_singles(&mut sim, first, name, &selections, &chunk)?;
                chunk
            };
            measures.push((name.to_owned(), bits));
        }
        sim.forget()?;
        let ids = sim.identity();
        sim.finish()?;
        Ok(Observation {
            ids,
            results,
            table,
            measures,
            checks,
        })
    }

    pub fn check(
        &self,
        tuned: &Value,
        baseline: &Value,
        mut cases: Vec<Case>,
        plan: &Plan,
    ) -> Result<(Ids, Table)> {
        self.validate(&cases)?;
        Stream::new(precheck_key(plan.project_seed())).shuffle(&mut cases);
        let a = self.observe(tuned, baseline, &cases, plan)?;
        let b = self.observe(tuned, baseline, &cases, plan)?;
        let first = &cases[0];
        if a.ids != b.ids {
            return Err(changed(first, "identity"));
        }
        compare(&cases, &a.results, &b.results)?;
        if canonical(&json!(a.table.rows()))? != canonical(&json!(b.table.rows()))? {
            return Err(changed(first, "summary"));
        }
        if a.measures != b.measures {
            return Err(changed(first, "measures"));
        }
        if a.checks != b.checks {
            return Err(changed(first, "checks"));
        }
        let mut singles = ProcessSimulator::start(self, tuned, &first.case)?;
        if a.ids != singles.identity() {
            return Err(changed(first, "identity"));
        }
        // Repeat without a preceding chunk that could have populated a selection cache.
        let selections = selections(&a.table);
        singles.table(a.table.clone())?;
        for (decl, (name, bits)) in self.manifest["measures"]
            .as_array()
            .unwrap()
            .iter()
            .zip(&a.measures)
        {
            if decl["kind"] != "output" {
                check_singles(&mut singles, first, name, &selections, bits)?;
            }
        }
        singles.forget()?;
        for (case, result) in cases.iter().zip(&a.results) {
            let one = std::slice::from_ref(case);
            compare(one, std::slice::from_ref(result), &singles.simulate(one)?)?;
        }
        singles.finish()?;
        let mut reverse = cases.clone();
        reverse.reverse();
        let mut sim = ProcessSimulator::start(self, tuned, &reverse[0].case)?;
        if a.ids != sim.identity() {
            return Err(changed(&reverse[0], "identity"));
        }
        let mut reversed = sim.simulate(&reverse)?;
        sim.finish()?;
        reversed.reverse();
        compare(&cases, &a.results, &reversed)?;
        Ok((a.ids, a.table))
    }
}
