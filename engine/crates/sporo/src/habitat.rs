use serde_json::Value;
use sporo_habitat::{Habitat, decode};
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
    plan: &[u8],
) -> Result<(), String> {
    let cases = match path {
        Some(path) => super::inputs::fixtures(root, path)?,
        None => super::inputs::train(root)?,
    };
    let case = &cases.first().ok_or("SP0050 empty cases file")?.case;
    let habitat = Habitat::read(&root.join("habitats"), manifest.data())
        .map_err(|e| format!("{e} case {case}"))?;
    let plan: Value = serde_json::from_slice(plan).map_err(|e| format!("SP0051 {e}"))?;
    let seed = plan["run"]["project_seed"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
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
    let ids = habitat
        .check(
            &baseline,
            cases,
            seed,
            plan["thrive"]["must"].as_array().unwrap(),
        )
        .map_err(|e| e.to_string())?;
    println!(
        "habitat ok\nSimId {}\nMeasureId {}\nsettings_hash {}",
        ids.sim.0, ids.measures.0, ids.settings.0
    );
    Ok(())
}
