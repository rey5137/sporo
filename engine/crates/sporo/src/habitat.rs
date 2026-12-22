use serde_json::Value;
use sporo_habitat::{Habitat, decode};
use sporo_sandbox::{Sandbox, SandboxSettings};
use std::path::Path;

fn finite(value: &toml::Value) -> bool {
    match value {
        toml::Value::Float(n) => n.is_finite(),
        toml::Value::Array(items) => items.iter().all(finite),
        toml::Value::Table(items) => items.values().all(finite),
        _ => true,
    }
}

pub fn check(
    root: &Path,
    path: Option<&Path>,
    manifest: &sporo_plan::Manifest,
    baseline: &[u8],
    plan: &sporo_core::plan::Plan,
) -> Result<(), String> {
    let cases = match path {
        Some(path) => super::inputs::fixtures(root, path)?,
        None => super::inputs::train(root)?,
    };
    let case = &cases.first().ok_or("SP0050 empty cases file")?.case;
    let habitat = Habitat::read(&root.join("habitats"), manifest.data())
        .map_err(|e| format!("{e} case {case}"))?
        .with_diagnostics();
    let baseline: Value = match decode(baseline) {
        Ok(v) => v,
        Err(_) => {
            let value =
                toml::from_str(std::str::from_utf8(baseline).map_err(|e| format!("SP0050 {e}"))?)
                    .map_err(|e| format!("SP0050 invalid baseline {e}"))?;
            if !finite(&value) {
                return Err("SP0050 non-finite baseline number".into());
            }
            serde_json::to_value(value).map_err(|e| format!("SP0050 invalid baseline {e}"))?
        }
    };
    let setup_error = |e: String| format!("SP0064 {case} {e}");
    let grow = template(case)?;
    let genome = grow
        .manifest()
        .baseline_genome(plan, &baseline)
        .map_err(setup_error)?;
    let body = grow
        .grow(plan, &baseline, &genome)
        .map_err(|e| setup_error(e.to_string()))?;
    let tuned = decode(&body.tuned).map_err(|e| setup_error(e.to_string()))?;
    let case = case.clone();
    let (ids, table) = habitat
        .check(&tuned, &baseline, cases, plan)
        .map_err(|e| e.to_string())?;
    let mut sim = sporo_habitat::ProcessSimulator::start(&habitat, &tuned, &case)
        .map_err(|e| e.to_string())?;
    let judged = sporo_judge::Baseline::new(plan, &baseline, &genome, &mut sim, |sim| {
        let units = table.units();
        sim.table(table)?;
        Ok(units)
    });
    sim.finish().map_err(|e| e.to_string())?;
    match judged {
        Ok(_) => (),
        Err(sporo_judge::Error::Infra(e)) => return Err(e.to_string()),
        Err(sporo_judge::Error::Gate(reason) | sporo_judge::Error::Setup(reason)) => {
            return Err(format!("SP0051 {case} baseline {reason}"));
        }
        Err(e) => return Err(format!("SP0051 {case} baseline {e:?}")),
    }
    println!(
        "habitat ok\nSimId {}\nMeasureId {}\nsettings_hash {}",
        ids.sim.0, ids.measures.0, ids.settings.0
    );
    Ok(())
}

/// The settings of every body, and the most a fossil from elsewhere may ask for (D-82).
pub const SETTINGS: SandboxSettings = SandboxSettings::new(10_000_000, 64);
pub const COMPONENT: &[u8] =
    include_bytes!("../../../../templates/number-tuning/number-tuning.wasm");

pub fn template(case: &str) -> Result<sporo_grow::Grow, String> {
    let setup_error = |e: String| format!("SP0064 {case} {e}");
    let mut sandbox = Sandbox::new(SETTINGS).map_err(|e| setup_error(e.to_string()))?;
    let template = sporo_grow::Manifest::read(super::NUMBER_TUNING, SandboxSettings::VERSION)
        .map_err(setup_error)?;
    sporo_grow::Grow::from_component(template, COMPONENT, &mut sandbox).map_err(setup_error)
}
