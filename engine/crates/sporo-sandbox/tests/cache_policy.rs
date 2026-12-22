//! Source and feature guards for in-memory compilation (R-SEC-03, D-59).

use std::{fs, path::Path, process::Command};

fn forbidden_api(source: &str) -> Option<&'static str> {
    let compact: String = source.split_whitespace().collect();
    ["deserialize", "cache_config", "cache("]
        .into_iter()
        .find(|name| compact.contains(name))
}

fn check_sources(dir: &Path) -> usize {
    let mut files = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files += check_sources(&path);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = fs::read_to_string(&path).unwrap();
            if let Some(api) = forbidden_api(&source) {
                panic!("{path:?} mentions {api}");
            }
            files += 1;
        }
    }
    files
}

/// AC-M1-09. Keep native code loading and Wasmtime's disk cache unavailable.
#[test]
fn ac_m1_09_no_native_code_loading() {
    for example in [
        "Module::deserialize_file(engine, path)",
        "config.cache_config_load_default()",
        "config.cache (Some(cache))",
    ] {
        assert!(forbidden_api(example).is_some());
    }
    assert!(check_sources(Path::new("src")) > 0);
    let workspace = include_str!("../../../Cargo.toml");
    let runtime = workspace
        .lines()
        .find(|line| line.starts_with("wasmtime ="))
        .unwrap();
    assert!(runtime.contains("default-features = false"));
    assert!(!runtime.contains("\"cache\""));
    assert!(include_str!("../Cargo.toml").contains("wasmtime.workspace = true"));
}

fn cache_disabled(tree: &str) -> bool {
    tree.contains("wasmtime feature \"runtime\"")
        && tree.contains("wasmtime feature \"cranelift\"")
        && tree.contains("wasmtime feature \"component-model\"")
        && !tree.contains("wasmtime feature \"cache\"")
}

/// AC-M1-09. A dependency of another workspace member can unify Wasmtime features.
#[test]
fn ac_m1_09_no_cache_feature_in_workspace() {
    let result = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--offline",
            "--locked",
            "--workspace",
            "--all-features",
            "--target",
            "all",
            "--prefix",
            "none",
            "-e",
            "features",
            "-i",
            "wasmtime",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let tree = String::from_utf8(result.stdout).unwrap();
    assert!(cache_disabled(&tree), "{tree}");
    assert!(!cache_disabled(""));
    assert!(!cache_disabled(&format!(
        "{tree}\nwasmtime feature \"cache\""
    )));
}
