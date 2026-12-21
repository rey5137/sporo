use serde_json::Value;
use sporo_habitat::{Case, Habitat, decode};
use std::path::Path;

fn fixtures(root: &Path, path: &Path) -> Result<Vec<Case>, String> {
    if sporo_habitat::is_promotion(root, path).map_err(|e| format!("SP0004 {e}"))? {
        return Err("SP0050 promotion inputs refused".into());
    }
    let bytes = super::read(path)?;
    let mut cases = Vec::new();
    for (i, line) in bytes.split(|&b| b == b'\n').enumerate() {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let loc = format!("{}:{}: SP0050", path.display(), i + 1);
        let mut data = decode(line).map_err(|e| format!("{loc} {e}"))?;
        let case = data["case"].as_str().unwrap_or("missing case").to_owned();
        if let Some(split) = data.as_object_mut().and_then(|row| row.remove("split"))
            && split != "train"
        {
            return Err(format!("{loc} {case} refused split {split}"));
        }
        cases.push(serde_json::from_value(data).map_err(|e| format!("{loc} {case} {e}"))?);
    }
    Ok(cases)
}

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
    path: &Path,
    manifest: &sporo_plan::Manifest,
    baseline: &[u8],
    plan: &[u8],
) -> Result<(), String> {
    let cases = fixtures(root, path)?;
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
