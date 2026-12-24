//! Architecture §4.3 dependency, purity and isolation checks (R-ARC-09, AC-M1-03).

use proc_macro2::{TokenStream, TokenTree};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const PURE_CRATES: &[&str] = &[
    "sporo-core",
    "sporo-plan",
    "sporo-judge",
    "sporo-organs",
    "sporo-engine",
];
const REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";
const TRANSITIVE: &[&str] = &[
    "block-buffer",
    "cfg-if",
    "cpufeatures",
    "crypto-common",
    "digest",
    "generic-array",
    "itoa",
    "libc",
    "memchr",
    "proc-macro2",
    "quote",
    "serde_core",
    "serde_derive",
    "syn",
    "typenum",
    "unicode-ident",
    "version_check",
    "zmij",
];
const ALLOWED: &[&str] = &["serde", "serde_json", "sha2", "toml"];
const TOML: &[&str] = &[
    "toml_datetime",
    "toml_parser",
    "toml_writer",
    "winnow",
    "serde_spanned",
    "indexmap",
    "equivalent",
    "hashbrown",
];
const LEGACY_DIR: &str = "mvp0";
const LEGACY_PACKAGE: &str = "sporo0";

fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn check_dependencies(metadata: &Value) -> Result<(), String> {
    let workspace = metadata["workspace_members"].as_array().unwrap();
    let packages: BTreeMap<_, _> = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pkg| (pkg["id"].as_str().unwrap(), pkg))
        .collect();
    let core = workspace
        .iter()
        .map(|id| packages[id.as_str().unwrap()])
        .find(|pkg| pkg["name"] == "sporo-core")
        .expect("missing workspace sporo-core");

    // Check declarations too, so disabled optional dependencies cannot bypass L-1.
    for dep in core["dependencies"].as_array().unwrap() {
        let name = dep["name"].as_str().unwrap();
        let tokenizer = dep["kind"] == "dev" && name == "proc-macro2";
        if !dep["path"].is_null()
            || dep["source"] != REGISTRY
            || !(tokenizer || ALLOWED.contains(&name))
        {
            return Err(format!("L-1: prohibited dependency {name}"));
        }
        // D-80. The fossil's spelling must not come from a library, so core links the parser alone.
        if name == "toml"
            && (dep["req"] != "=0.9.2"
                || dep["uses_default_features"] != false
                || dep["features"] != json!(["parse", "serde", "std"]))
        {
            return Err("L-1: toml is allowed as a pinned parser only".into());
        }
    }

    // A registry patch can change the resolved package without changing the declaration.
    let nodes: BTreeMap<_, _> = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| (node["id"].as_str().unwrap(), node))
        .collect();
    let root = core["id"].as_str().unwrap();
    let mut pending = vec![root];
    let mut visited = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        for dep in nodes[id]["deps"].as_array().unwrap() {
            let kinds = dep["dep_kinds"].as_array().unwrap();
            if !kinds
                .iter()
                .any(|k| k["kind"].is_null() || (id != root && k["kind"] == "build"))
            {
                continue;
            }
            let target = dep["pkg"].as_str().unwrap();
            let pkg = packages[target];
            let name = pkg["name"].as_str().unwrap();
            let transitive = TRANSITIVE.contains(&name)
                || TOML.contains(&name)
                || (name == "foldhash" && foldhash_only_in_sandbox());
            let allowed = ALLOWED.contains(&name) || (id != root && transitive);
            if !allowed || pkg["source"] != REGISTRY || workspace.contains(&pkg["id"]) {
                return Err(format!(
                    "L-1: prohibited resolved package {target} via {id}"
                ));
            }
            pending.push(target);
        }
    }
    Ok(())
}

/// AC-M1-03 L-1. Check declarations and the locked graph of normal dependencies.
#[test]
fn core_has_only_pure_external_dependencies() {
    let result = Command::new(env!("CARGO"))
        .args(["metadata", "--offline", "--locked", "--format-version", "1"])
        .current_dir(crate_dir())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let mut metadata: Value = serde_json::from_slice(&result.stdout).unwrap();
    check_dependencies(&metadata).unwrap();
    check_plan(&metadata).unwrap();
    check_adapters(&metadata);
    check_cap(&metadata).unwrap();
    reject_planted_cap_edges(&metadata);
    check_links(&metadata).unwrap();
    reject_planted_links(&metadata);
    let mut bad = metadata.clone();
    let engine = bad["packages"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["name"] == "sporo-engine")
        .unwrap();
    engine["dependencies"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"name":"sporo-queue-mem","kind":null}));
    assert_eq!(
        check_plan(&bad).unwrap_err(),
        "L-11: prohibited engine dependency sporo-queue-mem"
    );
    assert!(PURE_CRATES.contains(&"sporo-engine"));
    // AC-M1-29. Only the CLI composes these two adapters for input import.
    let cli = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "sporo")
        .unwrap();
    for name in ["sporo-store-sqlite", "sporo-store-fs", "sporo-worker"] {
        assert!(
            cli["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .any(|dep| dep["name"] == name && dep["kind"].is_null() && dep["source"].is_null()),
            "missing {name}"
        );
    }
    let habitat = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "sporo-habitat")
        .unwrap();
    let allowed = |name: &str| {
        matches!(
            name,
            "sporo-core" | "sporo-sandbox" | "serde" | "serde_json"
        )
    };
    for dep in habitat["dependencies"].as_array().unwrap() {
        assert!(allowed(dep["name"].as_str().unwrap()), "L-4: {dep}");
    }
    assert!(!allowed("sporo-engine") && !allowed("sporo-plan"));
    // AC-M1-14, AC-M1-16, L-3. A path dependency is forbidden even if Cargo never resolves it.
    let path = Path::new(habitat["manifest_path"].as_str().unwrap())
        .parent()
        .unwrap()
        .to_owned();
    for (optional, kind) in [(false, None), (true, None), (false, Some("dev"))] {
        let dep = serde_json::json!({
            "name":"sporo-habitat", "path":path, "source":null, "optional":optional, "kind":kind
        });
        for name in ["judge", "organs"] {
            let mut planted = metadata.clone();
            let package = planted["packages"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|p| p["name"] == format!("sporo-{name}"))
                .unwrap();
            package["dependencies"]
                .as_array_mut()
                .unwrap()
                .push(dep.clone());
            assert_eq!(
                check_plan(&planted).unwrap_err(),
                format!("L-3: prohibited {name} dependency {dep}")
            );
        }
    }
    let plan = metadata["packages"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["name"] == "sporo-plan")
        .unwrap();
    plan["dependencies"].as_array_mut().unwrap().push(
        serde_json::json!({"name":"sporo-core","rename":"other","optional":true,"path":"../other"}),
    );
    assert_eq!(
        check_plan(&metadata).unwrap_err(),
        "L-3: prohibited dependency sporo-core"
    );
}
// Cargo metadata merges Cranelift's hashbrown features into the optional
// toml -> indexmap path. Verify the actual reverse edges before excluding it.
fn sandbox_foldhash(tree: &str) -> bool {
    let names: BTreeSet<_> = tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    ["foldhash", "hashbrown", "wasmtime", "sporo-sandbox"]
        .iter()
        .all(|name| names.contains(name))
        && !names.contains("sporo-plan")
        && !names.contains("toml")
}

fn foldhash_only_in_sandbox() -> bool {
    let result = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--offline",
            "--locked",
            "--workspace",
            "--target",
            "all",
            "--prefix",
            "none",
            "--invert",
            "foldhash",
        ])
        .current_dir(crate_dir())
        .output()
        .unwrap();
    result.status.success() && sandbox_foldhash(&String::from_utf8_lossy(&result.stdout))
}

/// AC-M1-09, L-3. The runtime must not add a dependency to the plan.
#[test]
fn ac_m1_09_foldhash_must_stay_out_of_plan() {
    let runtime = "foldhash v0.2.0\nhashbrown v0.17.1\nwasmtime v52.0.0\nsporo-sandbox v0.1.0";
    assert!(sandbox_foldhash(runtime));
    assert!(!sandbox_foldhash(""));
    for package in ["toml", "sporo-plan"] {
        assert!(!sandbox_foldhash(&format!("{runtime}\n{package} v0.1.0")));
    }
}

fn check_plan(metadata: &Value) -> Result<(), String> {
    let packages = metadata["packages"].as_array().unwrap();
    let workspace = metadata["workspace_members"].as_array().unwrap();
    let member = |name: &str| {
        packages
            .iter()
            .find(|p| p["name"] == name && workspace.contains(&p["id"]))
            .unwrap()
    };
    let worker = member("sporo-worker");
    assert!(
        !PURE_CRATES.contains(&"sporo-worker"),
        "L-2: thread adapter is outside the pure rings"
    );
    assert!(!worker["dependencies"].as_array().unwrap().is_empty());
    for dep in worker["dependencies"].as_array().unwrap() {
        assert_eq!(
            dep["name"], "sporo-core",
            "L-4/L-5/L-6/L-11: worker links {dep}"
        );
    }
    let engine = member("sporo-engine");
    for dep in engine["dependencies"].as_array().unwrap() {
        if dep["kind"] == "dev" {
            continue;
        }
        let name = dep["name"].as_str().unwrap();
        if !matches!(
            name,
            "sporo-core" | "sporo-plan" | "sporo-organs" | "sporo-judge"
        ) || dep["path"].as_str().map(Path::new)
            != Some(crate_dir().parent().unwrap().join(name).as_path())
        {
            return Err(format!("L-11: prohibited engine dependency {name}"));
        }
    }
    let plan = member("sporo-plan");
    let core = member("sporo-core");
    // AC-M1-14, AC-M1-16, L-3. Include optional and test-only declarations.
    for name in ["judge", "organs"] {
        for dep in member(&format!("sporo-{name}"))["dependencies"]
            .as_array()
            .unwrap()
        {
            if name == "organs"
                && matches!(dep["name"].as_str(), Some("serde" | "serde_json"))
                && dep["source"] == REGISTRY
            {
                continue;
            }
            if dep["name"] != "sporo-core"
                || !dep["source"].is_null()
                || dep["path"].as_str().map(Path::new)
                    != Path::new(core["manifest_path"].as_str().unwrap()).parent()
            {
                return Err(format!("L-3: prohibited {name} dependency {dep}"));
            }
        }
    }
    let pure = ["toml", "serde", "serde_json"];
    for dep in plan["dependencies"].as_array().unwrap() {
        let name = dep["name"].as_str().unwrap();
        if !(name == "sporo-core"
            && dep["source"].is_null()
            && dep["path"].as_str().map(Path::new)
                == Path::new(core["manifest_path"].as_str().unwrap()).parent()
            || pure.contains(&name) && dep["source"] == REGISTRY)
        {
            return Err(format!("L-3: prohibited dependency {name}"));
        }
    }
    let nodes = metadata["resolve"]["nodes"].as_array().unwrap();
    let mut stack = vec![&plan["id"]];
    let mut visited = BTreeSet::new();
    while let Some(id) = stack.pop() {
        if !visited.insert(id.as_str().unwrap()) {
            continue;
        }
        let node = nodes.iter().find(|n| n["id"] == *id).unwrap();
        for dep in node["deps"].as_array().unwrap() {
            let target = &dep["pkg"];
            if *target == core["id"] && *id == plan["id"] {
                continue;
            }
            let pkg = packages.iter().find(|p| p["id"] == *target).unwrap();
            let name = pkg["name"].as_str().unwrap();
            if name == "foldhash" && pkg["source"] == REGISTRY && foldhash_only_in_sandbox() {
                stack.push(target);
                continue;
            }
            if pkg["source"] != REGISTRY
                || !(pure.contains(&name) || TRANSITIVE.contains(&name) || TOML.contains(&name))
            {
                return Err(format!("L-3: prohibited package {name}"));
            }
            stack.push(target);
        }
    }
    Ok(())
}

/// AC-M1-03 L-1. A local crate cannot take an allowlisted name.
#[test]
fn dependency_check_rejects_planted_edges() {
    for dep in [
        json!({"name":"sporo-plan","path":"crates/sporo-plan"}),
        json!({"name":"sha2","path":"crates/sha2"}),
        json!({"name":"reqwest","rename":"serde","source":REGISTRY}),
    ] {
        let fixture = json!({"workspace_members":["core"],
            "packages":[{"id":"core","name":"sporo-core","dependencies":[dep]}]});
        assert_eq!(
            check_dependencies(&fixture),
            Err(format!(
                "L-1: prohibited dependency {}",
                dep["name"].as_str().unwrap()
            ))
        );
    }
}

/// L-1, D-80. Core may link the pinned TOML parser, never its writer or another version.
#[test]
fn core_links_only_the_toml_parser() {
    let check = |req: &str, defaults: bool, features: Value| {
        let dep = json!({"name":"toml","source":REGISTRY,"req":req,
            "uses_default_features":defaults,"features":features});
        check_dependencies(&json!({"workspace_members":["core"],
            "packages":[{"id":"core","name":"sporo-core","dependencies":[dep]}],
            "resolve":{"nodes":[{"id":"core","deps":[]}]}}))
    };
    let parser = json!(["parse", "serde", "std"]);
    assert_eq!(check("=0.9.2", false, parser.clone()), Ok(()));
    let refused = Err("L-1: toml is allowed as a pinned parser only".to_string());
    assert_eq!(check("0.9.2", false, parser.clone()), refused);
    assert_eq!(check("=0.9.2", true, parser), refused);
    let writer = json!(["display", "parse", "serde", "std"]);
    assert_eq!(check("=0.9.2", false, writer), refused);
}

fn generated_directory(relative: &Path) -> bool {
    if relative == Path::new("engine/target") {
        return true;
    }
    for project in [LEGACY_DIR, "sdk/python"] {
        if let Ok(path) = relative.strip_prefix(project) {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            return name == "__pycache__"
                || (path.components().count() == 1
                    && (matches!(
                        name,
                        ".venv" | ".pytest_cache" | ".ruff_cache" | ".mypy_cache"
                    ) || name.ends_with(".egg-info")));
        }
    }
    false
}

fn sources(repo: &Path, root: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            if !generated_directory(path.strip_prefix(repo).unwrap()) {
                paths.extend(sources(repo, &path));
            }
        } else if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("rs" | "py" | "pyi" | "toml" | "sh" | "json" | "lock")
        ) {
            paths.push(path);
        }
    }
    paths.sort();
    paths
}

fn check_purity(source: &str) -> Result<(), String> {
    let tokens = source
        .parse::<TokenStream>()
        .map_err(|err| format!("L-2: invalid Rust: {err}"))?;
    check_tokens(tokens)
}

fn check_tokens(tokens: TokenStream) -> Result<(), String> {
    const FORBIDDEN: &[&str] = &[
        "fs",
        "exists",
        "try_exists",
        "is_file",
        "is_dir",
        "is_symlink",
        "canonicalize",
        "metadata",
        "symlink_metadata",
        "read_dir",
        "read_link",
        "net",
        "process",
        "thread",
        "env",
        "option_env",
        "SystemTime",
        "Instant",
        "RandomState",
        "random_range",
        "random_bool",
        "random_ratio",
        "from_os_rng",
        "try_from_os_rng",
        "thread_rng",
        "rng",
        "random",
        "getrandom",
        "OsRng",
        "ThreadRng",
        "async",
        "libm",
        "HashMap",
        "HashSet",
        "stdin",
        "stdout",
        "stderr",
        "println",
        "eprintln",
        "print",
        "eprint",
        "dbg",
        "include_bytes",
        "include_str",
        "sin_cos",
        "ln_1p",
        "exp_m1",
        "asinh",
        "acosh",
        "atanh",
        "sin",
        "cos",
        "tan",
        "asin",
        "acos",
        "atan",
        "atan2",
        "exp",
        "exp2",
        "ln",
        "log",
        "log2",
        "log10",
        "powf",
        "powi",
        "hypot",
        "cbrt",
        "sinh",
        "cosh",
        "tanh",
    ];
    for token in tokens {
        match token {
            TokenTree::Group(group) => check_tokens(group.stream())?,
            TokenTree::Ident(ident) => {
                let name = ident.to_string();
                let word = name.strip_prefix("r#").unwrap_or(&name);
                if matches!(
                    word,
                    "sporo_grow"
                        | "sporo_habitat"
                        | "sporo_store_sqlite"
                        | "sporo_store_fs"
                        | "sporo_worker"
                        | "sporo_queue_mem"
                        | "sporo_sandbox"
                ) {
                    return Err(format!("L-11: named adapter {word}"));
                }
                if FORBIDDEN.contains(&word) {
                    return Err(format!("L-2: prohibited API {word}"));
                }
            }
            TokenTree::Literal(_) | TokenTree::Punct(_) => {}
        }
    }
    Ok(())
}

/// AC-M1-03 L-2. The list grows as ring 1 and 2 crates appear.
#[test]
fn pure_crates_avoid_forbidden_apis() {
    for name in PURE_CRATES {
        let root = crate_dir().parent().unwrap().join(name).join("src");
        let files = sources(crate_dir().ancestors().nth(3).unwrap(), &root);
        assert!(
            files.iter().any(|p| p.ends_with("lib.rs")),
            "missing sources for {name}"
        );
        for path in files.iter().filter(|p| p.extension().unwrap() == "rs") {
            check_purity(&fs::read_to_string(path).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
    }
}

/// AC-M1-03 L-2. Cover paths, grouped imports, macros and calls.
#[test]
fn purity_check_rejects_planted_apis() {
    assert_eq!(
        check_purity("use sporo_habitat::Habitat;").unwrap_err(),
        "L-11: named adapter sporo_habitat"
    );
    for api in [
        "std::fs::read",
        "use std::{fmt, net};",
        "std::time::SystemTime",
        "std::time::Instant",
        "std::env::var",
        "std::process::Command",
        "use sporo_worker::Workers;",
        "std::thread::spawn",
        "rand::thread_rng()",
        "rand::rng()",
        "env!(\"HOME\")",
        "async fn run()",
        "x.sin()",
        "HashMap::new()",
    ] {
        assert!(check_purity(api).is_err(), "{api}");
    }
}

fn check_python_imports(source: &str, forbidden: &[&str]) -> Result<(), String> {
    for line in source.replace("\\\n", " ").lines() {
        for statement in line.split('#').next().unwrap().split(';') {
            let Some((keyword, names)) = statement.trim().split_once(char::is_whitespace) else {
                continue;
            };
            // "from a.b import x, y" has one module, "import a.b as x, c" has two.
            let count = match keyword {
                "from" => 1,
                "import" => usize::MAX,
                _ => continue,
            };
            for name in names.split(',').take(count) {
                let root = name
                    .trim_start()
                    .split(|c: char| c == '.' || c.is_whitespace())
                    .next()
                    .unwrap();
                if forbidden.contains(&root) {
                    return Err(format!("L-13: import of {root}"));
                }
            }
        }
    }
    Ok(())
}

fn check_isolation(path: &Path, source: &str, legacy: bool) -> Result<(), String> {
    let python = matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("py" | "pyi")
    );
    let modules: &[&str] = if legacy {
        &["engine", "sdk", "sporo", "sporo_sim", "sporo_core"]
    } else {
        &[LEGACY_DIR, LEGACY_PACKAGE]
    };
    if python {
        check_python_imports(source, modules)?;
    }
    if legacy {
        // Keep path and package checks separate from Python's import grammar.
        let normalized = source.replace('\\', "/");
        for token in
            normalized.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '/')))
        {
            if token
                .split('/')
                .any(|part| matches!(part, "engine" | "sdk"))
                && token.contains('/')
            {
                return Err(format!("L-13: path to {token}"));
            }
            if matches!(token, "sporo-sim" | "sporo-core")
                || (!python && matches!(token, "sporo_sim" | "sporo_core"))
            {
                return Err(format!("L-13: reference to {token}"));
            }
        }
    } else {
        for line in source.lines() {
            // Only the two scanner constants and the R-M0-16 vector may name the legacy code.
            if path == Path::new("crates/sporo-core/tests/layering.rs")
                && (line.starts_with("const LEGACY_DIR:")
                    || line.starts_with("const LEGACY_PACKAGE:"))
            {
                continue;
            }
            let line = if path == Path::new("crates/sporo-core/tests/hash.rs") {
                line.replace(&format!("\"{LEGACY_PACKAGE}/season/v1\""), "")
            } else {
                line.to_owned()
            };
            for name in [LEGACY_DIR, LEGACY_PACKAGE] {
                if line
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|part| part == name)
                {
                    return Err(format!("L-13: reference to {name}"));
                }
            }
        }
    }
    Ok(())
}

/// AC-M1-03 L-13. Check both directions, including tests and package manifests.
#[test]
fn engine_and_sdk_are_isolated_from_legacy_code() {
    let repo = crate_dir().ancestors().nth(3).unwrap();
    for (dir, required) in [
        ("engine", "Cargo.toml"),
        ("sdk", "python/pyproject.toml"),
        (LEGACY_DIR, "pyproject.toml"),
    ] {
        let root = repo.join(dir);
        let files = sources(repo, &root);
        assert!(files.contains(&root.join(required)), "missing {required}");
        for path in files {
            let source = fs::read_to_string(&path).unwrap();
            check_isolation(
                path.strip_prefix(&root).unwrap(),
                &source,
                dir == LEGACY_DIR,
            )
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
    }
}

/// Every name the habitats and the template declare: folder, simulator, tag, measure, check and table names.
fn game_words(repo: &Path) -> BTreeSet<String> {
    let read = |path: &Path| -> toml::Table {
        toml::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    };
    let mut words = BTreeSet::new();
    for entry in fs::read_dir(repo.join("habitats")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if path.is_dir() {
            words.insert(name.to_owned());
        } else if let Some(stem) = name.strip_suffix(".sim.toml") {
            words.insert(stem.to_owned());
            let manifest = read(&path);
            for (tag, values) in manifest["units"]["tags"].as_table().unwrap() {
                words.insert(tag.clone());
                words.extend(
                    values
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_owned()),
                );
            }
            for list in ["measures", "checks"] {
                for line in manifest[list].as_array().unwrap() {
                    words.insert(line["name"].as_str().unwrap().to_owned());
                }
            }
        }
    }
    let template = read(&repo.join("templates/number-tuning/template.toml"));
    words.extend(template["tables"].as_table().unwrap().keys().cloned());
    words
}

fn check_game_words(path: &Path, source: &str, words: &BTreeSet<String>) -> Result<(), String> {
    let source = source.to_lowercase();
    // "fast" (a run mode), "slow" and "worker" are the engine's own words too. The template's self-test plants one known table.
    let fixture = path == Path::new("sporo-grow/src/lib.rs");
    match words.iter().find(|word| {
        !matches!(word.as_str(), "fast" | "slow" | "worker")
            && !(fixture && *word == "creature")
            && source.contains(word.as_str())
    }) {
        Some(word) => Err(format!("FF-12: engine source names {word}")),
        None => Ok(()),
    }
}

/// AC-M1-25 FF-12. A game is only its own files: no shipped engine source may name one. Test files may.
#[test]
fn ff_12_engine_source_names_no_game() {
    let repo = crate_dir().ancestors().nth(3).unwrap();
    let words = game_words(repo);
    for word in ["locm", "bot_matches", "economy", "clicker", "decks_played"] {
        assert!(words.contains(word), "missing {word}");
    }
    let crates = repo.join("engine/crates");
    let mut read = 0;
    for path in sources(repo, &crates) {
        let relative = path.strip_prefix(&crates).unwrap();
        if relative.components().nth(1).unwrap().as_os_str() != "src" || path.ends_with("tests.rs")
        {
            continue;
        }
        read += 1;
        check_game_words(relative, &fs::read_to_string(&path).unwrap(), &words)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
    assert!(read > 40, "only {read} sources");
}

/// AC-M1-25 FF-12. A planted name must fail in code, in a longer name and in a string.
#[test]
fn ff_12_rejects_planted_names() {
    let words = game_words(crate_dir().ancestors().nth(3).unwrap());
    let check = |path: &str, source| check_game_words(Path::new(path), source, &words);
    for source in [
        "if habitat == \"economy\" {}",
        "struct EconomyRules;",
        "fn score_decks_played() {}",
        "let table = \"creatures\";",
    ] {
        assert!(
            check("sporo-engine/src/lib.rs", source).is_err(),
            "{source}"
        );
    }
    assert!(check("sporo-grow/src/lib.rs", "\"economy\"").is_err());
    check("sporo-grow/src/lib.rs", "\"creatures\"").unwrap();
    check(
        "sporo-core/src/plan.rs",
        "mode == \"fast\"; let workers = 2;",
    )
    .unwrap();
}

/// AC-M1-03 L-13. Imports and paths in either direction must fail the real check.
#[test]
fn isolation_check_rejects_planted_references() {
    let path = Path::new("example.py");
    for source in [
        format!("from {LEGACY_PACKAGE} import x"),
        format!("../{LEGACY_DIR}/"),
    ] {
        assert!(check_isolation(path, &source, false).is_err());
    }
    for source in [
        "from sporo_sim import x",
        "import engine",
        "../sdk/python",
        "../engine/Cargo.toml",
    ] {
        assert!(check_isolation(path, source, true).is_err());
    }
}

/// AC-M1-03 L-1. Patches leave the manifest's dependency declaration unchanged.
#[test]
fn dependency_check_follows_resolved_packages() {
    let mut graph = json!({
        "workspace_members": ["core"],
        "packages": [
            {"id":"core","name":"sporo-core","dependencies":[{"name":"sha2","source":REGISTRY}]},
            {"id":"direct","name":"sha2","source":REGISTRY},
            {"id":"indirect","name":"digest","source":REGISTRY}
        ],
        "resolve":{"nodes":[
            {"id":"core","deps":[{"name":"alias","pkg":"direct","dep_kinds":[{"kind":null}]}]},
            {"id":"direct","deps":[{"name":"digest","pkg":"indirect","dep_kinds":[{"kind":null}]}]},
            {"id":"indirect","deps":[]}
        ]}
    });
    check_dependencies(&graph).unwrap();
    graph["workspace_members"] = json!(["core", "direct"]);
    graph["packages"][1]["source"] = Value::Null;
    assert!(
        check_dependencies(&graph).is_err(),
        "patched workspace sha2"
    );
    graph["packages"][1]["source"] = json!(REGISTRY);
    assert!(check_dependencies(&graph).is_err(), "workspace member");
    graph["workspace_members"] = json!(["core"]);
    graph["packages"][2]["source"] = json!("git+https://example.invalid/digest");
    assert!(check_dependencies(&graph).is_err(), "transitive git source");
    graph["packages"][2]["source"] = Value::Null;
    assert!(
        check_dependencies(&graph).is_err(),
        "transitive path source"
    );
    graph["packages"][2]["source"] = json!(REGISTRY);
    graph["packages"][2]["name"] = json!("reqwest");
    assert!(
        check_dependencies(&graph).is_err(),
        "renamed transitive dependency"
    );
}

/// AC-M1-03 L-2. These calls reach the host without directly naming fs or rand.
#[test]
fn purity_check_covers_indirect_apis() {
    for api in [
        r#"Path::new("flag").exists()"#,
        "path.try_exists()",
        "path.is_file()",
        "path.read_dir()",
        "std::hash::RandomState::new()",
        "x.exp_m1()",
        "x.ln_1p()",
        "x.sin_cos()",
    ] {
        assert!(check_purity(api).is_err(), "{api}");
    }
}

/// AC-M1-03 L-2. Macro arguments remain visible after a URL.
#[test]
fn purity_check_inspects_macro_arguments() {
    let code = r#"format!("https://host/{}", std::process::id())"#;
    assert_eq!(
        check_purity(code),
        Err("L-2: prohibited API process".into())
    );
}

/// AC-M1-03 L-2. Comments and literal contents never name APIs.
#[test]
fn purity_check_ignores_non_code() {
    check_purity(
        r##"let s = "random"; let t = r#"std::fs"#; let c = '/';
        /* outer /* process */ thread */ // net
        let b = b"env";"##,
    )
    .unwrap();
}

/// AC-M1-03 L-2 and L-13. Ordinary module directories must be traversed.
#[test]
fn source_scan_reaches_nested_modules() {
    let root = std::env::temp_dir().join(format!("sporo-layering-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let rust = root.join("engine/crates/sporo-core/src/baseline/mod.rs");
    let python = root.join("sdk/python/sporo_sim/runs/helper.py");
    for path in [&rust, &python] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
    }
    fs::write(&rust, "std::fs::read(path)").unwrap();
    fs::write(&python, format!("import {LEGACY_PACKAGE}")).unwrap();
    let cache = root.join("engine/target/.fingerprint/dependency.json");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    fs::write(&cache, "{}").unwrap();
    let files = sources(&root, &root);
    let found_rust =
        files.contains(&rust) && check_purity(&fs::read_to_string(&rust).unwrap()).is_err();
    let found_python = files.contains(&python)
        && check_isolation(&python, &fs::read_to_string(&python).unwrap(), false).is_err();
    fs::remove_dir_all(&root).unwrap();
    assert!(!files.contains(&cache));
    assert!(found_rust, "baseline/mod.rs");
    assert!(found_python, "runs/helper.py");
}

/// AC-M1-03 L-13. Import roots must be compared as entire names.
#[test]
fn isolation_check_reads_all_import_names() {
    let path = Path::new("example.py");
    for source in [
        "import sys, engine",
        "import os, sdk.python as sdk_module",
        "from engine.core import value",
        "import sporo",
    ] {
        assert!(check_isolation(path, source, true).is_err(), "{source}");
    }
}

/// AC-M1-03 L-13. Prefixes are not imports of the engine or SDK.
#[test]
fn isolation_check_accepts_unrelated_modules() {
    for source in [
        "from engine_utils import parse",
        "import sdk_tools",
        "from sporo_sim_helpers import cases",
    ] {
        check_isolation(Path::new("example.py"), source, true).unwrap();
    }
}

/// AC-M1-03 L-13. Generated directories are relative to the project owning them.
#[test]
fn source_exclusions_are_project_relative() {
    for path in [
        "engine/target",
        "sdk/python/.venv",
        "sdk/python/.pytest_cache",
        "sdk/python/sporo_sim.egg-info",
        "sdk/python/sporo_sim/__pycache__",
    ] {
        assert!(generated_directory(Path::new(path)), "{path}");
    }
    for path in [
        "engine/crates/sporo-core/src/target",
        "sdk/python/sporo_sim/build",
        "sdk/python/sporo_sim/dist",
        "sdk/python/sporo_sim/.venv",
    ] {
        assert!(!generated_directory(Path::new(path)), "{path}");
    }
}

/// AC-M1-11. Compare data files without importing legacy code.
#[test]
fn unchanged_examples() {
    let root = crate_dir().ancestors().nth(3).unwrap();
    for name in ["cardgame.toml", "baseline_cards.toml"] {
        let path = Path::new("examples").join(name);
        assert_eq!(
            fs::read(root.join(&path)).unwrap(),
            fs::read(root.join(LEGACY_DIR).join(path)).unwrap()
        );
    }
}

/// AC-M1-11, D-76. The short card setup differs from the full one only in its season count.
#[test]
fn short_example() {
    let examples = crate_dir().ancestors().nth(3).unwrap().join("examples");
    let full = fs::read_to_string(examples.join("cardgame.toml")).unwrap();
    assert_eq!(full.matches("seasons = 100").count(), 1);
    assert_eq!(
        fs::read_to_string(examples.join("cardgame_short.toml")).unwrap(),
        full.replace("seasons = 100", "seasons = 25")
    );
}

/// AC-M1-11, D-87. The wide card setup differs from the short one only in its match count.
#[test]
fn wide_example() {
    let examples = crate_dir().ancestors().nth(3).unwrap().join("examples");
    let short = fs::read_to_string(examples.join("cardgame_short.toml")).unwrap();
    let from = "matches_per_season = 3480  # the size of the train set;";
    let to = "matches_per_season = 14280  # the size of the wide train set;";
    assert_eq!(short.matches(from).count(), 1);
    assert_eq!(
        fs::read_to_string(examples.join("cardgame_wide.toml")).unwrap(),
        short.replace(from, to)
    );
}

/// AC-M1-11, D-89. The long card setup is the wide one with one population of 60, no niches and 100 seasons.
#[test]
fn long_example() {
    let examples = crate_dir().ancestors().nth(3).unwrap().join("examples");
    let mut setup = fs::read_to_string(examples.join("cardgame_wide.toml")).unwrap();
    for (from, to) in [
        (
            "population = 20            # children for each niche in each season",
            "population = 60            # children in each season",
        ),
        (
            "[niches]\nby = \"play_style\"          # fast, slow, combo\n\n",
            "",
        ),
        ("seasons = 25", "seasons = 100"),
    ] {
        assert_eq!(setup.matches(from).count(), 1);
        setup = setup.replace(from, to);
    }
    assert_eq!(
        fs::read_to_string(examples.join("cardgame_long.toml")).unwrap(),
        setup
    );
}

fn driver(target: &str) -> bool {
    matches!(
        target,
        "rusqlite"
            | "libsqlite3-sys"
            | "sqlx"
            | "postgres"
            | "tokio-postgres"
            | "object_store"
            | "aws-sdk-s3"
            | "diesel"
    )
}
fn check_adapters(metadata: &Value) {
    let packages = metadata["packages"].as_array().unwrap();
    let names: BTreeMap<_, _> = packages
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect();
    let graph: BTreeMap<_, _> = metadata["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| (n["id"].as_str().unwrap(), n))
        .collect();
    let members = metadata["workspace_members"].as_array().unwrap();
    for package in metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| members.contains(&p["id"]))
    {
        let name = package["name"].as_str().unwrap();
        let store = matches!(name, "sporo-store-sqlite" | "sporo-store-fs");
        if !store && !graph.is_empty() {
            let mut stack = vec![package["id"].as_str().unwrap()];
            let mut seen = BTreeSet::new();
            while let Some(id) = stack.pop() {
                if !seen.insert(id)
                    || (members.iter().any(|m| m == id)
                        && matches!(names[id], "sporo-store-sqlite" | "sporo-store-fs"))
                {
                    continue;
                }
                assert!(!driver(names[id]), "L-6: {name} links {}", names[id]);
                for edge in graph[id]["deps"].as_array().unwrap() {
                    if edge["dep_kinds"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|k| k["kind"].is_null())
                    {
                        stack.push(edge["pkg"].as_str().unwrap());
                    }
                }
            }
        }
        for dep in package["dependencies"].as_array().unwrap() {
            let target = dep["name"].as_str().unwrap();
            if !store {
                assert!(!driver(target), "L-6: {name} links {target}");
            }
            if (store || matches!(name, "sporo-queue-mem" | "sporo-conformance" | "sporo-grow"))
                && dep["source"].is_null()
            {
                let conformance_test = name == "sporo-conformance"
                    && matches!(
                        target,
                        "sporo-store-sqlite" | "sporo-store-fs" | "sporo-queue-mem"
                    );
                assert!(
                    target == "sporo-core"
                        || (store && target == CAP && dep["kind"].is_null())
                        || (name == "sporo-grow"
                            && (target == "sporo-sandbox"
                                || (dep["kind"] == "dev"
                                    && matches!(target, "sporo-plan" | "sporo-habitat"))))
                        || (dep["kind"] == "dev"
                            && (conformance_test || target == "sporo-conformance")),
                    "L-4: {name} links {target}"
                );
            }
        }
    }
}

/// L-5, L-7, L-8. The rule, the packages it names and the only crates that may link them.
struct Link {
    rule: &'static str,
    drivers: &'static [&'static str],
    owners: &'static [&'static str],
}
const LINKS: &[Link] = &[
    Link {
        rule: "L-5",
        drivers: &["wasmtime", "wasmtime-wasi"],
        owners: &["sporo-sandbox", "sporo-runtime"],
    },
    Link {
        rule: "L-7",
        drivers: &[
            "async-openai",
            "attohttpc",
            "awc",
            "curl",
            "curl-sys",
            "hyper",
            "hyper-util",
            "isahc",
            "minreq",
            "quinn",
            "reqwest",
            "socket2",
            "tiny_http",
            "tonic",
            "tungstenite",
            "ureq",
        ],
        owners: &["sporo-proposer"],
    },
    // `minisign-verify` only verifies, so it is not listed.
    Link {
        rule: "L-8",
        drivers: &[
            "ed25519-compact",
            "ed25519-dalek",
            "ed25519-zebra",
            "minisign",
            "rsign2",
        ],
        owners: &["sporo-signer"],
    },
];
/// L-12. What `sporo-runtime` never depends on.
const RUNTIME: &str = "sporo-runtime";
const NOT_IN_RUNTIME: &[&str] = &[
    "sporo-engine",
    "sporo-proposer",
    "sporo-signer",
    "sporo-store-fs",
    "sporo-store-sqlite",
];

/// Declared edges of every kind count, and so do the resolved ones behind them. For a driver the walk stops at
/// the next crate of this workspace, which is checked by itself.
fn check_links(metadata: &Value) -> Result<(), String> {
    let list = |v: &Value| v.as_array().unwrap().clone();
    let names: BTreeMap<_, _> = list(&metadata["packages"])
        .iter()
        .map(|p| {
            (
                p["id"].clone().to_string(),
                p["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let graph: BTreeMap<_, _> = list(&metadata["resolve"]["nodes"])
        .iter()
        .map(|n| (n["id"].to_string(), list(&n["deps"])))
        .collect();
    let members = list(&metadata["workspace_members"]);
    for package in list(&metadata["packages"])
        .iter()
        .filter(|p| members.contains(&p["id"]))
    {
        let name = package["name"].as_str().unwrap();
        let walk = |rule: &str, targets: &[&str], through_members: bool| {
            let refuse = |target: &str| Err(format!("{rule}: {name} links {target}"));
            for dep in list(&package["dependencies"]) {
                let target = dep["name"].as_str().unwrap();
                if targets.contains(&target) {
                    return refuse(target);
                }
            }
            let mut stack = vec![package["id"].clone()];
            let mut seen = BTreeSet::new();
            while let Some(id) = stack.pop() {
                let key = id.to_string();
                let target = names[&key].as_str();
                if !seen.insert(key.clone()) {
                    continue;
                }
                if targets.contains(&target) {
                    return refuse(target);
                }
                if id != package["id"] && members.contains(&id) && !through_members {
                    continue;
                }
                for edge in &graph[&key] {
                    // Another crate's test-only edges link nothing here.
                    if id == package["id"]
                        || list(&edge["dep_kinds"]).iter().any(|k| k["kind"] != "dev")
                    {
                        stack.push(edge["pkg"].clone());
                    }
                }
            }
            Ok(())
        };
        for link in LINKS.iter().filter(|l| !l.owners.contains(&name)) {
            walk(link.rule, link.drivers, false)?;
        }
        if name == RUNTIME {
            walk("L-12", NOT_IN_RUNTIME, true)?;
        }
    }
    Ok(())
}

/// AC-M1-03, L-5, L-7, L-8, L-12. The crates of later slices are planted too.
fn reject_planted_links(metadata: &Value) {
    // Add `from -> to` as a declaration, or as a resolved edge through the external package `via`.
    let plant = |from: &str, to: &str, kind: Option<&str>, via: bool| {
        let mut bad = metadata.clone();
        let mut id = |name: &str, member: bool| {
            let packages = bad["packages"].as_array_mut().unwrap();
            if let Some(p) = packages.iter().find(|p| p["name"] == name) {
                return p["id"].clone();
            }
            packages.push(json!({"id":name,"name":name,"dependencies":[]}));
            let nodes = bad["resolve"]["nodes"].as_array_mut().unwrap();
            nodes.push(json!({"id":name,"deps":[]}));
            if member {
                bad["workspace_members"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!(name));
            }
            json!(name)
        };
        let source = id(from, true);
        if via {
            let path = [
                source,
                id("harmless", false),
                id(to, to.starts_with("sporo-")),
            ];
            for pair in path.windows(2) {
                let nodes = bad["resolve"]["nodes"].as_array_mut().unwrap();
                let node = nodes.iter_mut().find(|n| n["id"] == pair[0]).unwrap();
                node["deps"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"pkg":pair[1],"dep_kinds":[{"kind":kind}]}));
            }
        } else {
            let packages = bad["packages"].as_array_mut().unwrap();
            let package = packages.iter_mut().find(|p| p["id"] == source).unwrap();
            package["dependencies"]
                .as_array_mut()
                .unwrap()
                .push(json!({"name":to,"rename":"harmless","kind":kind}));
        }
        check_links(&bad)
    };
    let all = |rule: &str, from: &str, to: &str| {
        let refused = Err(format!("{rule}: {from} links {to}"));
        for kind in [None, Some("dev"), Some("build")] {
            assert_eq!(plant(from, to, kind, false), refused, "{kind:?}");
        }
        assert_eq!(plant(from, to, None, true), refused, "indirect");
    };
    for link in LINKS {
        for from in ["sporo", "sporo-engine", "sporo-habitat"] {
            for to in link.drivers {
                all(link.rule, from, to);
            }
        }
        for owner in link.owners {
            for via in [false, true] {
                assert_eq!(plant(owner, link.drivers[0], None, via), Ok(()));
            }
        }
    }
    for to in NOT_IN_RUNTIME {
        all("L-12", RUNTIME, to);
    }
    assert_eq!(plant("sporo", "minisign-verify", None, false), Ok(()));
    assert_eq!(plant(RUNTIME, "sporo-sandbox", None, true), Ok(()));
}

const CAP: &str = "sporo-promotion-cap";
const RUNNER: &str = "sporo-judge-runner";
const CAP_STORES: &[&str] = &["sporo-store-fs", "sporo-store-sqlite"];

/// L-9. Read declarations, so optional, build and test-only edges count as well.
fn check_cap(metadata: &Value) -> Result<(), String> {
    let members = metadata["workspace_members"].as_array().unwrap();
    let mut found = BTreeSet::new();
    for package in metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| members.contains(&p["id"]))
    {
        let name = package["name"].as_str().unwrap();
        for dep in package["dependencies"].as_array().unwrap() {
            let target = dep["name"].as_str().unwrap();
            if name == CAP {
                return Err(format!("L-9: {CAP} links {target}"));
            }
            if target == RUNNER || (target == CAP && name != RUNNER && !CAP_STORES.contains(&name))
            {
                return Err(format!("L-9: {name} links {target}"));
            }
            let local = [
                "sporo-core",
                "sporo-judge",
                "sporo-habitat",
                "sporo-store-sqlite",
                "sporo-store-fs",
                CAP,
            ];
            if name == RUNNER && target.starts_with("sporo") && !local.contains(&target) {
                return Err(format!("L-9: {name} links {target}"));
            }
            if target == CAP {
                found.insert(name);
            }
        }
    }
    let holders = BTreeSet::from([RUNNER, CAP_STORES[0], CAP_STORES[1]]);
    if found != holders {
        return Err(format!("L-9: {CAP} is held by {found:?}"));
    }
    Ok(())
}

/// AC-M1-19, L-9. Every search crate and each kind of edge must fail.
fn reject_planted_cap_edges(metadata: &Value) {
    let plant = |package: &str, dep: Value| {
        let mut bad = metadata.clone();
        bad["packages"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|p| p["name"] == package)
            .unwrap()["dependencies"]
            .as_array_mut()
            .unwrap()
            .push(dep);
        check_cap(&bad)
    };
    for (kind, optional) in [
        (None, false),
        (None, true),
        (Some("dev"), false),
        (Some("build"), false),
    ] {
        let dep = |name: &str| json!({"name":name,"rename":"harmless","kind":kind,"optional":optional,"source":null});
        for name in [
            "sporo",
            "sporo-engine",
            "sporo-organs",
            "sporo-worker",
            "sporo-plan",
            "sporo-judge",
            "sporo-habitat",
            "sporo-conformance",
        ] {
            for target in [CAP, RUNNER] {
                assert_eq!(
                    plant(name, dep(target)),
                    Err(format!("L-9: {name} links {target}"))
                );
            }
        }
        for name in ["sporo-engine", "sporo-organs", "sporo-plan", "sporo-worker"] {
            assert_eq!(
                plant(RUNNER, dep(name)),
                Err(format!("L-9: {RUNNER} links {name}"))
            );
        }
        assert_eq!(
            plant(CAP, dep("sporo-core")),
            Err(format!("L-9: {CAP} links sporo-core"))
        );
    }
}

fn flatten(tokens: TokenStream, out: &mut Vec<String>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                out.push("(".into());
                flatten(group.stream(), out);
                out.push(")".into());
            }
            TokenTree::Literal(_) => out.push("literal".into()),
            other => out.push(other.to_string().trim_start_matches("r#").into()),
        }
    }
}

/// Is the item keyword at `i` preceded by `pub` or `pub(...)`?
fn public(tokens: &[String], i: usize) -> bool {
    let before = &tokens[..i];
    match before.last().map(String::as_str) {
        Some("pub") => true,
        Some(")") => {
            let mut depth = 0;
            let open = before.iter().rposition(|t| {
                depth += i32::from(t == ")") - i32::from(t == "(");
                depth == 0
            });
            open.is_some_and(|open| open > 0 && before[open - 1] == "pub")
        }
        _ => false,
    }
}

/// L-9. A store may import the type privately and take `&PromotionCap`. It never builds one or
/// passes it on. Only the runner may use it freely.
fn check_cap_source(name: &str, source: &str) -> Result<(), String> {
    let mut tokens = vec![];
    flatten(
        source.parse().map_err(|e| format!("L-9: {name}: {e}"))?,
        &mut tokens,
    );
    let import = ["use", "sporo_promotion_cap", ":", ":", "PromotionCap", ";"];
    let imported =
        |i: usize| tokens[i..].starts_with(&import.map(String::from)) && !public(&tokens, i);
    for (i, token) in tokens.iter().enumerate() {
        let allowed = match token.as_str() {
            "sporo_promotion_cap" => i >= 1 && imported(i - 1),
            "PromotionCap" => {
                let borrowed = i >= 1
                    && tokens[i - 1] == "&"
                    && tokens.get(i + 1).is_none_or(|next| next != ":");
                name == RUNNER || borrowed || (i >= 4 && imported(i - 4))
            }
            _ => continue,
        };
        if name != CAP && (!allowed || (name != RUNNER && !CAP_STORES.contains(&name))) {
            return Err(format!("L-9: {name} names {token}"));
        }
    }
    Ok(())
}

/// AC-M1-19, L-9. Scan every engine source, including tests and build scripts.
#[test]
fn ac_m1_19_only_the_runner_builds_the_cap() {
    let root = crate_dir().parent().unwrap();
    let mut named = BTreeSet::new();
    for entry in fs::read_dir(root).unwrap() {
        let dir = entry.unwrap().path();
        let name = dir.file_name().unwrap().to_str().unwrap();
        for path in sources(crate_dir().ancestors().nth(3).unwrap(), &dir) {
            if path.extension().unwrap() != "rs" {
                continue;
            }
            let source = fs::read_to_string(&path).unwrap();
            check_cap_source(name, &source).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            if source.contains("&PromotionCap") {
                named.insert(name.to_owned());
            }
        }
    }
    for name in CAP_STORES.iter().chain(&[RUNNER]) {
        assert!(named.contains(*name), "{name} no longer uses the cap");
    }
}

/// AC-M1-19, L-9. Each way to build, rename or pass on the cap must fail.
#[test]
fn cap_source_check_rejects_planted_code() {
    let import = "use sporo_promotion_cap::PromotionCap;";
    let read = format!("{import} fn read(_: &PromotionCap, n: u8) {{}}");
    for name in CAP_STORES.iter().chain(&[RUNNER]) {
        check_cap_source(name, &read).unwrap();
        check_cap_source(name, &format!("fn f() {{}} {import}")).unwrap();
        for planted in [
            format!("pub {import}"),
            format!("pub(crate) {import}"),
            "use sporo_promotion_cap::PromotionCap as Key;".into(),
            "use sporo_promotion_cap::*;".into(),
            "use sporo_promotion_cap as cap;".into(),
            "pub extern crate sporo_promotion_cap;".into(),
        ] {
            assert!(
                check_cap_source(name, &planted).is_err(),
                "{name}: {planted}"
            );
        }
    }
    for planted in [
        "fn f() { let cap = PromotionCap::grant(); }",
        "fn f() { read(&PromotionCap::grant()); }",
        "fn f() { sporo_promotion_cap::PromotionCap::grant(); }",
        "pub type Key = PromotionCap;",
        "pub struct Key(pub PromotionCap);",
        "macro_rules! cap { () => { PromotionCap::grant() } }",
    ] {
        for name in CAP_STORES {
            assert!(
                check_cap_source(name, planted).is_err(),
                "{name}: {planted}"
            );
        }
    }
    for name in ["sporo", "sporo-engine", "sporo-organs", "sporo-worker"] {
        assert!(check_cap_source(name, import).is_err());
        assert!(check_cap_source(name, "fn read(_: &PromotionCap) {}").is_err());
    }
}

/// AC-M1-03, L-6
#[test]
#[should_panic(expected = "L-6")]
fn reject_queue_database_driver() {
    check_adapters(&json!({
        "workspace_members": ["q"],
        "packages": [{"id":"q", "name":"sporo-queue-mem", "dependencies":[{"name":"rusqlite"}]}]
    }));
}

fn indirect_driver(caller: &str, via: &str, members: &[&str]) -> Value {
    json!({
        "workspace_members": members,
        "packages": [
            {"id":"caller", "name":caller, "dependencies":[]},
            {"id":"via", "name":via, "dependencies":[]},
            {"id":"db", "name":"rusqlite"}
        ],
        "resolve": {"nodes":[
            {"id":"caller","deps":[{"pkg":"via","dep_kinds":[{"kind":null}]}]},
            {"id":"via","deps":[{"pkg":"db","dep_kinds":[{"kind":null}]}]},
            {"id":"db","deps":[]}
        ]}
    })
}

/// AC-M1-03, L-6
#[test]
#[should_panic(expected = "L-6")]
fn reject_indirect_driver() {
    check_adapters(&indirect_driver(
        "sporo-queue-mem",
        "r2d2_sqlite",
        &["caller"],
    ));
}

/// AC-M1-03, L-6
#[test]
fn cli_composes_store() {
    check_adapters(&indirect_driver(
        "sporo",
        "sporo-store-sqlite",
        &["caller", "via"],
    ));
}

/// AC-M1-03, L-6. An external package with a familiar name is still an ordinary dependency.
#[test]
#[should_panic(expected = "L-6")]
fn reject_external_store_lookalike() {
    check_adapters(&indirect_driver("sporo", "sporo-store-sqlite", &["caller"]));
}

/// AC-M1-03, L-4
#[test]
#[should_panic(expected = "L-4")]
fn reject_adapter_test_dependency() {
    check_adapters(&json!({
        "workspace_members":["s"],
        "packages":[{"id":"s","name":"sporo-store-sqlite",
            "dependencies":[{"name":"sporo-queue-mem","kind":"dev","source":null}]}]
    }));
}
