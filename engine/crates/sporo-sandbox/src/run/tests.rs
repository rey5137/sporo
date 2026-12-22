//! Guest execution and cache tests (AC-M1-08, AC-M1-09).

use super::Stage;
use crate::{CheckError, CheckedModule, Gene, Outcome, Sandbox, SandboxSettings, Value};
use wasmtime::Trap;

const SETTINGS: SandboxSettings = SandboxSettings::new(100, 1);
const ECHO: &str = "(module (func (export \"f\") (param i32) (result i32) local.get 0))";

fn check(wat: &str) -> CheckedModule {
    Sandbox::new(SETTINGS)
        .unwrap()
        .check(&wat::parse_str(wat).unwrap())
        .unwrap()
}

/// AC-M1-08. Settings and the runtime identity agree with the build.
#[test]
fn ac_m1_08_pinned_config() {
    let config = Sandbox::new(SETTINGS).unwrap().engine;
    assert!(config.get_consume_fuel());
    assert!(config.get_epoch_interruption());
    assert!(!config.get_memory_init_cow());
    assert_eq!(config.get_cranelift_nan_canonicalization(), Some(true));
    assert!(
        !config
            .get_wasm_features()
            .contains(wasmtime::WasmFeatures::RELAXED_SIMD)
    );
    let manifest = include_str!("../../../../Cargo.toml");
    assert!(manifest.contains(&format!(
        "wasmtime = {{ version = \"={}\"",
        SandboxSettings::VERSION
    )));
}

/// AC-M1-08. No forbidden import gets past check, even on a repeated request.
#[test]
fn ac_m1_08_refuse_import_before_start() {
    let wasm = wat::parse_str(
        r#"(module (import "env" "random" (func)) (func $s unreachable) (start $s))"#,
    )
    .unwrap();
    let mut sandbox = Sandbox::new(SETTINGS).unwrap();
    for _ in 0..2 {
        assert!(matches!(sandbox.check(&wasm),
            Err(CheckError::ForbiddenImport { module, name }) if module == "env" && name == "random"));
    }
    assert!(sandbox.modules.is_empty());
    assert!(matches!(
        sandbox.check(b"invalid"),
        Err(CheckError::Compile(_))
    ));
}

/// AC-M1-08. Start and export traps share the guest classification.
#[test]
fn ac_m1_08_fuel_and_traps() {
    let spin = check(r#"(module (func (export "f") (loop br 0)))"#);
    let run = spin.run::<_, ()>("f", ());
    assert!(matches!(run.outcome, Outcome::OutOfFuel));
    assert_eq!(run.retries, 0);
    assert_eq!(run.fuel_used, Some(SETTINGS.fuel));
    for wat in [
        r#"(module (func (export "f") unreachable))"#,
        r#"(module (func $s unreachable) (start $s))"#,
    ] {
        let run = check(wat).run::<_, ()>("f", ());
        assert!(matches!(
            run.outcome,
            Outcome::Trap(Trap::UnreachableCodeReached)
        ));
        assert_eq!(run.retries, 0);
    }
}

/// AC-M1-08. The limiter also traps ignored, overflowing and zero-base increases.
#[test]
fn ac_m1_08_guest_memory_limit() {
    for (pages, delta) in [("1 1", 1), ("0 2", 1), ("1", 1), ("1", -1), ("2", 0)] {
        let module = check(&format!(
            r#"(module (memory {pages})
            (func (export "f") i32.const {delta} memory.grow drop))"#
        ));
        let run = module.run::<_, ()>("f", ());
        assert!(
            matches!(run.outcome, Outcome::OutOfMemory),
            "{pages}, {delta}: {run:?}"
        );
        assert_eq!(run.retries, 0);
    }
    let module =
        check(r#"(module (memory 1) (func (export "f") (result i32) i32.const 0 memory.grow))"#);
    assert!(matches!(
        module.run::<_, i32>("f", ()).outcome,
        Outcome::Ok(1)
    ));
}

/// AC-M1-08. Host allocation failure and export lookup errors are never guest faults.
#[test]
fn ac_m1_08_host_failure() {
    let module = check(r#"(module (memory 1) (func (export "f")))"#);
    let run = module.run_with::<_, ()>("f", (), |_, _, store| {
        store.data_mut().fail_allocation = true
    });
    assert_eq!(run.fuel_used, None);
    assert!(matches!(run.outcome, Outcome::InfraError(e) if e.is::<wasmtime::OutOfMemory>()));
    assert_eq!(run.retries, 0);
    assert!(matches!(
        module.run::<_, ()>("missing", ()).outcome,
        Outcome::InfraError(_)
    ));
}

/// AC-M1-08. A real epoch interrupt consumes a retry and no fuel on the next store.
#[test]
fn ac_m1_08_epoch_budget() {
    let mut sandbox = Sandbox::new(SETTINGS).unwrap();
    let tick = sandbox.epoch_clock();
    let module = sandbox.check(&wat::parse_str(ECHO).unwrap()).unwrap();
    let stopped = module.run_with::<_, i32>("f", 42, |_, _, _| tick());
    assert_eq!(stopped.retries, 3);
    assert!(matches!(stopped.outcome, Outcome::InfraError(e)
        if matches!(e.downcast_ref::<Trap>(), Some(Trap::Interrupt))));
    let transient = module.run_with::<_, i32>("f", 42, |attempt, stage, _| {
        if attempt == 0 && stage == Stage::Instantiate {
            tick()
        }
    });
    assert_eq!(transient.retries, 1);
    assert!(matches!(transient.outcome, Outcome::Ok(42)));
    assert_eq!(transient.fuel_used, module.run::<_, i32>("f", 42).fuel_used);
}

/// AC-M1-08. Reuse compiled code while resetting mutable state and fuel.
#[test]
fn ac_m1_08_same_input_same_output_and_fuel() {
    let module = check(
        r#"(module (memory 1)
        (func (export "f") (param i32) (result i32)
            i32.const 0 i32.load local.get 0 i32.add
            i32.const 0 i32.const 1 i32.store))"#,
    );
    let run = || {
        let result = module.run::<_, i32>("f", 42);
        let Outcome::Ok(output) = result.outcome else {
            panic!("{result:?}")
        };
        assert_eq!(result.retries, 0);
        assert!(result.fuel_used.unwrap() > 0);
        (output, result.fuel_used)
    };
    let first = run();
    assert_eq!(first.0, 42);
    assert_eq!(first, run());
}

/// AC-M1-09. A near match in any one field must force a fresh compilation.
#[test]
fn ac_m1_09_exact_cache_key() {
    use crate::{CacheKey, SettingsHash, Sha256, WasmHash};
    let mut sandbox = Sandbox::new(SETTINGS).unwrap();
    let bytes = wat::parse_str(ECHO).unwrap();
    let checked = sandbox.check(&bytes).unwrap();
    assert_eq!(checked.settings(), SETTINGS);
    assert_eq!(checked.wasm_hash(), WasmHash(Sha256::digest(&bytes)));
    let (key, module) = sandbox.modules.pop_first().unwrap();
    assert_eq!(
        key,
        CacheKey {
            body: checked.wasm_hash(),
            version: SandboxSettings::VERSION,
            settings: SETTINGS.hash(),
            machine: sandbox.machine,
        }
    );
    for other in [
        CacheKey {
            body: WasmHash(Sha256::digest(b"other")),
            ..key
        },
        CacheKey {
            version: "other",
            ..key
        },
        CacheKey {
            settings: SettingsHash(Sha256::digest(b"other")),
            ..key
        },
        CacheKey {
            machine: key.machine ^ 1,
            ..key
        },
    ] {
        sandbox.modules.insert(other, module.clone());
    }
    sandbox.check(&bytes).unwrap();
    assert_eq!(sandbox.compilations, 2);
    sandbox.check(&bytes).unwrap();
    assert_eq!(sandbox.compilations, 2);
}

// Mirror Wasmtime 52's CodeBuilder::compile_cached and ModuleCacheEntry
// for binary input without a DWARF package or unsafe intrinsics.
fn disk_entry(engine: &wasmtime::Engine, wasm: &[u8]) -> std::path::PathBuf {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use sporo_core::hash::Sha256;
    use std::hash::{Hash, Hasher};

    struct KeyBytes(Vec<u8>);
    impl Hasher for KeyBytes {
        fn write(&mut self, bytes: &[u8]) {
            self.0.extend_from_slice(bytes);
        }
        fn finish(&self) -> u64 {
            unreachable!("Wasmtime hashes the byte stream with SHA-256")
        }
    }
    let mut bytes = KeyBytes(Vec::new());
    (
        engine.precompile_compatibility_hash(),
        wasm,
        None::<&[u8]>,
        None::<&str>,
    )
        .hash(&mut bytes);
    std::path::Path::new("modules")
        .join(format!("wasmtime-{}", SandboxSettings::VERSION))
        .join(URL_SAFE_NO_PAD.encode(Sha256::digest(&bytes.0).0))
}

const CACHE_ROOTS: &[&str] = &[
    "Library/Caches/BytecodeAlliance.wasmtime",
    ".cache/wasmtime",
    "AppData/Local/BytecodeAlliance/wasmtime/cache",
];

/// AC-M1-09. Give the child an isolated home, cache and current directory.
#[test]
fn ac_m1_09_disk_artifacts_ignored() {
    use std::{env, fs, path::PathBuf, process::Command};

    if env::var_os("SPORO_CACHE_TEST_CHILD").is_some() {
        let mut sandbox = Sandbox::new(SETTINGS).unwrap();
        let wasm = wat::parse_str(ECHO).unwrap();
        let entry = disk_entry(&sandbox.engine, &wasm);
        for dir in CACHE_ROOTS {
            assert!(std::path::Path::new(dir).join(&entry).is_file());
        }
        // An internal disk hit would also enter our compile wrapper. The
        // resolved feature guard in cache_policy.rs proves that path cannot
        // exist. A positive cache control would enable the forbidden feature.
        let checked = sandbox.check(&wasm).unwrap();
        assert_eq!(sandbox.compilations, 1);
        assert!(matches!(
            checked.run::<_, i32>("f", 42).outcome,
            Outcome::Ok(42)
        ));
        return;
    }

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    let root = env::temp_dir().join(format!("sporo-cache-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let root = Scratch(root);
    // Put different native code under the requested module's exact key.
    let decoy = check(r#"(module (func (export "f") (param i32) (result i32) i32.const 99))"#);
    let entry = disk_entry(decoy.module.engine(), &wat::parse_str(ECHO).unwrap());
    let artifact = decoy.module.serialize().unwrap();
    let compressed = zstd::encode_all(&artifact[..], zstd::DEFAULT_COMPRESSION_LEVEL).unwrap();
    for dir in CACHE_ROOTS {
        let path = root.0.join(dir).join(&entry);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, &compressed).unwrap();
    }
    let output = Command::new(env::current_exe().unwrap())
        .current_dir(&root.0)
        .env_clear()
        .env("HOME", &root.0)
        .env("TMPDIR", &root.0)
        .env("XDG_CACHE_HOME", root.0.join(".cache"))
        .env("LOCALAPPDATA", root.0.join("AppData/Local"))
        .env("SPORO_CACHE_TEST_CHILD", "1")
        .args(["--exact", "run::tests::ac_m1_09_disk_artifacts_ignored"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{output:?}"
    );
}

/// AC-M1-08. Empty tables exhaust the store count independently of element storage.
#[test]
fn ac_m1_08_table_count_is_a_guest_limit() {
    let tables = "(table 0 funcref)".repeat(10_001);
    let module = check(&format!(r#"(module {tables} (func (export "f")))"#));
    let run = module.run::<_, ()>("f", ());
    assert!(matches!(run.outcome, Outcome::OutOfMemory), "{run:?}");
    assert_eq!(run.retries, 0);
}

/// AC-M1-08. Table creation and growth share a single budget per attempt.
#[test]
fn ac_m1_08_table_element_budget() {
    for body in [
        "(table 1000000 funcref)",
        "(table 6000 funcref) (table 4001 funcref)",
        r#"(table 6000 funcref) (table 3999 funcref)
            (func $start
                ref.null func i32.const 1 table.grow 0 drop
                ref.null func i32.const 1 table.grow 1 drop)
            (start $start)"#,
    ] {
        let module = check(&format!(r#"(module {body} (func (export "f")))"#));
        let run = module.run::<_, ()>("f", ());
        assert!(
            matches!(run.outcome, Outcome::OutOfMemory),
            "{body}: {run:?}"
        );
        assert_eq!(run.retries, 0);
    }
}

/// AC-M1-08. A failed growth against a declared maximum reserves no elements.
#[test]
fn ac_m1_08_table_budget_boundary() {
    let wasm = wat::parse_str(
        r#"(module
        (table 1 1 funcref) (table 1 funcref)
        (func (export "f") (result i32)
            ref.null func i32.const 1 table.grow 0 drop
            ref.null func i32.const 1 table.grow 1))"#,
    )
    .unwrap();
    for max_table_elements in [2, 3] {
        let mut sandbox = Sandbox::new(SandboxSettings {
            max_table_elements,
            ..SETTINGS
        })
        .unwrap();
        let module = sandbox.check(&wasm).unwrap();
        for _ in 0..2 {
            let run = module.run::<_, i32>("f", ());
            match max_table_elements {
                2 => assert!(matches!(run.outcome, Outcome::OutOfMemory)),
                _ => assert!(matches!(run.outcome, Outcome::Ok(1))),
            }
        }
    }
}

/// AC-M1-08. Epoch timing cannot leak through the final fuel report.
#[test]
fn ac_m1_08_interrupt_timing_is_unobservable() {
    let mut sandbox = Sandbox::new(SETTINGS).unwrap();
    let tick = sandbox.epoch_clock();
    let module = sandbox
        .check(
            &wat::parse_str(
                r#"(module
        (func $start i32.const 42 drop) (start $start)
        (func (export "f") (result i32) i32.const 1))"#,
            )
            .unwrap(),
        )
        .unwrap();
    let interrupt = |point| {
        let run = module.run_with::<_, i32>("f", (), |_, stage, store| {
            if stage == point {
                let remaining = store.get_fuel().unwrap();
                match stage {
                    Stage::Instantiate => assert_eq!(remaining, SETTINGS.fuel),
                    Stage::Call => assert!(remaining < SETTINGS.fuel),
                }
                tick();
            }
        });
        let Outcome::InfraError(error) = run.outcome else {
            panic!("{run:?}")
        };
        (
            *error.downcast_ref::<Trap>().unwrap(),
            run.retries,
            run.fuel_used,
        )
    };
    let early = interrupt(Stage::Instantiate);
    assert_eq!(early, (Trap::Interrupt, 3, None));
    assert_eq!(early, interrupt(Stage::Call));
}

/// AC-M1-10. Even an unused import cannot extend the trace sink.
#[test]
fn only_trace_is_allowed() {
    let mut sandbox = Sandbox::new(SETTINGS).unwrap();
    for extra in ["read", "reset", "edit"] {
        let bytes = wat::parse_str(format!(
            r#"(component
            (import "trace" (func (param "path" string)))
            (import "{extra}" (func)))"#
        ))
        .unwrap();
        let error = sandbox.template(&bytes).err().unwrap();
        assert!(
            error.to_string().contains("expected only trace import"),
            "{error}"
        );
    }
    let bytes =
        wat::parse_str(r#"(component (import "trace" (func (param "path" string))))"#).unwrap();
    let error = sandbox.template(&bytes).err().unwrap();
    assert!(
        error.to_string().contains("no export `tune` found"),
        "{error:#}"
    );
}

fn trace_state() -> super::State {
    super::State {
        limits: super::Limits {
            initial_limit: None,
            table_remaining: 0,
            fail_allocation: false,
        },
        trace: vec![],
        remaining: ["a".into(), "b".into()].into(),
        marks: None,
    }
}
#[test]
fn fabricated_trace() {
    use super::NumberTuningImports;
    assert!(trace_state().trace("other".into()).is_err());
}
#[test]
fn repeated_trace() {
    use super::NumberTuningImports;
    let mut state = trace_state();
    state.trace("a".into()).unwrap();
    assert!(state.trace("a".into()).is_err());
}
#[test]
fn excess_is_guest_failure() {
    use super::NumberTuningImports;
    let mut state = trace_state();
    state.trace("a".into()).unwrap();
    state.trace("b".into()).unwrap();
    assert!(matches!(
        Outcome::<()>::classify(state.trace("b".into()).unwrap_err()),
        Outcome::Trap(_)
    ));
}

#[test]
fn component_table_count_is_a_guest_limit() {
    let mut bytes =
        include_bytes!("../../../../../templates/number-tuning/number-tuning.wasm").to_vec();
    // Append an extra core module and its instantiation after the three shipped modules.
    let extra = wat::parse_str(format!(
        "(component (core module) (core module) (core module) (core module {}) (core instance (instantiate 3)))",
        "(table 0 funcref)".repeat(10001)
    ))
    .unwrap();
    assert_eq!(&extra[8..10], &[1, 8]);
    bytes.extend_from_slice(&extra[38..]);
    let mut sandbox = Sandbox::new(SandboxSettings::new(10000000, 64)).unwrap();
    let template = sandbox.template(&bytes).unwrap();
    let run = template.tune(&[], &[]);
    assert!(matches!(run.outcome, Outcome::OutOfMemory), "{run:?}");
}
#[test]
fn incomplete_trace() {
    assert!(matches!(trace_state().finish(Ok(vec![])), Outcome::Trap(_)));
    assert!(matches!(
        trace_state().finish(Err("gate".into())),
        Outcome::Ok((Err(_), _))
    ));
}

/// A number-tuning component that traces its first gene, then runs `body` in a named function.
fn tuning(body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(component
  (type $value' (variant (case "int" s64) (case "choice" u32)))
  (export $value "value" (type $value'))
  (type $gene' (record (field "path" string) (field "setting" $value)))
  (export $gene "gene" (type $gene'))
  (type $field' (record (field "name" string) (field "setting" $value)))
  (export $field "field" (type $field'))
  (type $item' (record (field "table" string) (field "id" string) (field "fields" (list $field))))
  (export $item "item" (type $item'))
  (import "trace" (func $trace (param "path" string)))
  (core module $libc
    (memory (export "memory") 1)
    (global $next (mut i32) (i32.const 1024))
    (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
      (local $at i32)
      global.get $next i32.const 7 i32.add i32.const -8 i32.and local.tee $at
      local.get 3 i32.add global.set $next
      local.get $at))
  (core instance $libc (instantiate $libc))
  (core func $lowered (canon lower (func $trace) (memory (core memory $libc "memory"))))
  (core module $main
    (import "env" "trace" (func $trace (param i32 i32)))
    (import "env" "memory" (memory 1))
    (func $decide_card {body})
    (func (export "tune") (param i32 i32 i32 i32) (result i32)
      local.get 2 i32.load local.get 2 i32.load offset=4 call $trace
      call $decide_card
      i32.const 0))
  (core instance $main (instantiate $main (with "env" (instance
    (export "trace" (func $lowered))
    (export "memory" (memory $libc "memory"))))))
  (func (export "tune") (param "baseline" (list $item)) (param "genes" (list $gene))
    (result (result (list $item) (error string)))
    (canon lift (core func $main "tune") (memory (core memory $libc "memory")) (realloc (core func $libc "cabi_realloc")))))"#
    ))
    .unwrap()
}

/// AC-M1-22, R-ARC-07. A stopped call names its guest frames and the last rule, and the marks count its fuel.
#[test]
fn profile_names_a_trap_and_a_fuel_stop() {
    let genes = [Gene {
        path: "creatures.1.attack".into(),
        setting: Value::Int(1),
    }];
    let mut sandbox = Sandbox::new(SandboxSettings::new(10_000, 2)).unwrap();
    for (body, stop) in [
        ("unreachable", "trap"),
        ("loop br 0 end", "fuel"),
        ("i32.const 1 memory.grow drop", "memory"),
    ] {
        let template = sandbox.template(&tuning(body)).unwrap();
        let (run, profile) = template.profile(&[], &genes);
        match run.outcome {
            Outcome::Trap(Trap::UnreachableCodeReached) => assert_eq!(stop, "trap"),
            Outcome::OutOfFuel => assert_eq!(stop, "fuel"),
            Outcome::OutOfMemory => assert_eq!(stop, "memory"),
            other => panic!("{other:?}"),
        }
        let [(path, used)] = profile.marks.as_slice() else {
            panic!("{:?}", profile.marks)
        };
        assert_eq!(path, "creatures.1.attack");
        assert!(*used > 0 && *used <= run.fuel_used.unwrap());
        let names: Vec<_> = profile.frames.iter().map(|f| f.function.as_str()).collect();
        assert_eq!(names, ["decide_card", "<wasm function 2>"]);
        assert!(profile.frames.iter().all(|f| f.offset.is_some()));

        // The same call without a profile costs the same, so a profile never changes a result.
        let plain = template.tune(&[], &genes);
        assert_eq!(plain.fuel_used, run.fuel_used);
        let again = template.profile(&[], &genes).1;
        assert_eq!(again.marks, profile.marks);
        assert_eq!(again.frames, profile.frames);
    }
}
