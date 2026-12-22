//! Import historical tests independently of the input splits (D-60).
use sporo_core::hash::Sha256;
use sporo_store_sqlite::{Sqlite, promotion::Attempt};
use std::{fs, path::Path};

pub fn import(root: &Path, path: &Path) -> Result<(), String> {
    let error = |e: String| format!("{}:1: SP0004 {e}", path.display());
    let mut rows = vec![];
    if path != Path::new("--public-only") {
        let raw = fs::read_to_string(path).map_err(|e| error(e.to_string()))?;
        rows = parse(&raw).ok_or_else(|| error("invalid promotion log".into()))?;
    }
    let dir = root.join(".sporo");
    fs::create_dir_all(&dir).map_err(|e| error(e.to_string()))?;
    Sqlite::open(dir.join("store.sqlite"))
        .and_then(|mut s| s.import_history(&rows))
        .map_err(|e| error(super::store_message(e)))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Log {
    tests: Vec<Test>,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Test {
    promotion_hash: String,
    train_hash: String,
    setup_hash: String,
    baseline_hash: String,
    cards_hash: String,
    run_id: String,
    project_seed: u64,
    seasons: u64,
    genome_hash: String,
    resamples: u64,
    index: u64,
    minimum_gain: String,
    lower: String,
    whole: String,
    verdict: String,
}

// MVP 0 writes finite Python float.hex() strings, including signed zero and subnormals.
fn score(text: &str) -> Option<f64> {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (mantissa, power) = unsigned.strip_prefix("0x")?.split_once('p')?;
    if mantissa == "0.0" && power == "+0" {
        return Some(0.0);
    }
    let (leading, fraction) = mantissa.split_once('.')?;
    let exp = power.parse::<i32>().ok()?;
    if fraction.len() != 13
        || !fraction
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        || !(-1022..=1023).contains(&exp)
        || format!("{exp:+}") != power
    {
        return None;
    }
    let low = u64::from_str_radix(fraction, 16).ok()?;
    let high = match leading {
        "1" => (exp + 1023) as u64,
        "0" if exp == -1022 && low != 0 => 0,
        _ => return None,
    };
    let value = f64::from_bits(high << 52 | low);
    Some(if text.starts_with('-') { -value } else { value })
}

fn parse(raw: &str) -> Option<Vec<Attempt>> {
    use std::fmt::Write;
    let log: Log = toml::from_str(raw).ok()?;
    let mut seen = std::collections::BTreeSet::new();
    let mut canonical = String::new();
    let mut attempts = vec![];
    for row in log.tests {
        for hash in [
            &row.promotion_hash,
            &row.train_hash,
            &row.setup_hash,
            &row.baseline_hash,
            &row.cards_hash,
            &row.run_id,
            &row.genome_hash,
        ] {
            if hash.len() != 64
                || !hash
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            {
                return None;
            }
        }
        if !seen.insert(row.promotion_hash.clone())
            || !(1..=1 << 32).contains(&row.seasons)
            || row.index >= row.resamples
        {
            return None;
        }
        let minimum = score(&row.minimum_gain)?;
        if row.whole != "undefined" {
            score(&row.whole)?;
        }
        let verdict = if row.lower == "undefined" {
            "undefined"
        } else if row.whole == "undefined" {
            return None;
        } else if score(&row.lower)? > minimum {
            "pass"
        } else {
            "fail"
        };
        if row.verdict != verdict {
            return None;
        }
        // All validated strings are ASCII without escapes. Rebuild tomli_w field order and spelling.
        let mut fields = serde_json::to_value(&row).ok()?;
        if !canonical.is_empty() {
            canonical.push('\n');
        }
        canonical.push_str("[[tests]]\n");
        for key in [
            "promotion_hash",
            "train_hash",
            "setup_hash",
            "baseline_hash",
            "cards_hash",
            "run_id",
            "project_seed",
            "seasons",
            "genome_hash",
            "resamples",
            "index",
            "minimum_gain",
            "lower",
            "whole",
            "verdict",
        ] {
            writeln!(canonical, "{key} = {}", fields[key]).ok()?;
        }
        for key in ["promotion_hash", "genome_hash", "lower", "whole", "verdict"] {
            fields.as_object_mut()?.remove(key);
        }
        attempts.push(Attempt {
            candidate: row.genome_hash,
            hash: row.promotion_hash,
            settings: Sha256::digest(&serde_json::to_vec(&fields).ok()?),
            verdict: row.verdict,
        });
    }
    (!attempts.is_empty() && canonical == raw).then_some(attempts)
}
