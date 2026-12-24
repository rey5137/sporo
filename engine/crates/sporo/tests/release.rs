//! AC-M1-27, R-REL-10. The changelog follows Keep a Changelog, and the release and its fossils give one version.
use sporo_core::fossil::Fossil;
use std::{fs, path::Path};

/// Checks the headings and returns the newest released version.
fn released(changelog: &str) -> Result<&str, String> {
    if !changelog.starts_with("# Changelog\n") {
        return Err("no title".into());
    }
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let mut unreleased = false;
    let mut versions: Vec<([u64; 3], &str)> = Vec::new();
    for line in changelog.lines() {
        if line == "## [Unreleased]" {
            if unreleased || !versions.is_empty() {
                return Err("Unreleased comes once, first".into());
            }
            unreleased = true;
        } else if let Some(release) = line.strip_prefix("## ") {
            let parsed = release
                .strip_prefix('[')
                .and_then(|r| r.split_once("] - "))
                .filter(|(_, date)| {
                    let d: Vec<&str> = date.split('-').collect();
                    d.len() == 3 && digits(d[0], 4) && digits(d[1], 2) && digits(d[2], 2)
                })
                .and_then(|(version, _)| {
                    let n: Vec<u64> = version.split('.').filter_map(|p| p.parse().ok()).collect();
                    let [major, minor, patch] = n[..] else {
                        return None;
                    };
                    (format!("{major}.{minor}.{patch}") == version)
                        .then_some(([major, minor, patch], version))
                })
                .ok_or_else(|| format!("bad release heading: {line}"))?;
            if !unreleased || versions.last().is_some_and(|last| last.0 <= parsed.0) {
                return Err(format!("out of order: {line}"));
            }
            versions.push(parsed);
        } else if let Some(group) = line.strip_prefix("### ")
            && (versions.is_empty() && !unreleased
                || ![
                    "Added",
                    "Changed",
                    "Deprecated",
                    "Removed",
                    "Fixed",
                    "Security",
                ]
                .contains(&group))
        {
            return Err(format!("unknown group: {group}"));
        }
    }
    versions
        .first()
        .map(|v| v.1)
        .ok_or_else(|| "no release".into())
}

fn read(path: &Path) -> toml::Table {
    toml::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// AC-M1-27.
#[test]
fn one_version() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    let changelog = fs::read_to_string(repo.join("CHANGELOG.md")).unwrap();
    let version = released(&changelog).unwrap();
    assert_eq!(version, "0.1.0");
    assert_eq!(version, env!("CARGO_PKG_VERSION"));
    let mut crates = 0;
    for entry in fs::read_dir(repo.join("engine/crates")).unwrap() {
        let manifest = entry.unwrap().path().join("Cargo.toml");
        if manifest.is_file() {
            crates += 1;
            assert_eq!(
                read(&manifest)["package"]["version"].as_str(),
                Some(version),
                "{}",
                manifest.display()
            );
        }
    }
    assert!(crates > 15, "only {crates} crates");
    let mut fossils = 0;
    for entry in fs::read_dir(repo.join("fossils")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let fossil = read(&path);
        // MVP 0's older format names itself `fossil.format`; it has no engine.
        if !fossil.contains_key("engine_fossil")
            && fossil.get("fossil").and_then(|f| f.get("format")).is_some()
        {
            continue;
        }
        fossils += 1;
        // AC-M1-20, AC-M1-24, AC-M1-25. The strict reader checks every field and hash of the evidence.
        let read = Fossil::read(&fs::read(&path).unwrap());
        let read = read.unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
        let name = path.file_name().unwrap().to_str().unwrap();
        assert_eq!(name, format!("{}.toml", read.stem()));
        assert_eq!(
            fossil["engine_fossil"]["engine"].as_str(),
            Some(version),
            "{}",
            path.display()
        );
    }
    assert!(fossils >= 2, "only {fossils} engine fossils were checked");
}

/// AC-M1-27. The heading check can fail.
#[test]
fn headings_are_checked() {
    let good = "# Changelog\n\n## [Unreleased]\n\n## [0.2.0] - 2027-01-02\n### Fixed\n## [0.1.0] - 2026-12-24\n";
    assert_eq!(released(good), Ok("0.2.0"));
    for (old, new) in [
        ("# Changelog", "# Changes"),
        ("## [Unreleased]\n", ""),
        ("[0.2.0]", "0.2.0"),
        ("[0.2.0]", "[0.2]"),
        ("2027-01-02", "2 January 2027"),
        ("### Fixed", "### Fixes"),
        ("[0.1.0]", "[0.3.0]"),
    ] {
        assert!(released(&good.replace(old, new)).is_err(), "{new}");
    }
}
