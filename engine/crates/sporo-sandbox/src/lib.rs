//! Wasmtime checks and in-memory compilation (R-DET-07..08, R-SEC-02..03, R-SCL-06, D-59).
//!
//! A store limiter fixes the single linear memory at its initial size, capped by
//! `memory_pages`. Even an unexported memory with a higher declared maximum
//! cannot grow. A refused increase traps instead of returning -1 to the guest.
//! All tables share one element budget across creation and growth.

mod run;
pub use run::{Field, Frame, Gene, Item, Profile, Template, Tuned, Value};

pub use run::{Outcome, Run};
pub use sporo_core::hash::SandboxSettings;
use sporo_core::hash::{SettingsHash, Sha256};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct WasmHash(pub Sha256);
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use wasmtime::{
    Config, Engine, InstanceAllocationStrategy, Module, OptLevel, RegallocAlgorithm, Strategy,
    WasmBacktraceDetails,
};

pub const RUST_IMPORTS: &[(&str, &str)] = &[];

#[derive(Debug)]
pub enum CheckError {
    Compile(wasmtime::Error),
    ForbiddenImport { module: String, name: String },
}

fn config(settings: SandboxSettings) -> Config {
    let mut config = Config::new();
    config
        .strategy(Strategy::Cranelift)
        .cranelift_opt_level(OptLevel::Speed)
        .cranelift_regalloc_algorithm(RegallocAlgorithm::Backtracking)
        .cranelift_debug_verifier(false)
        .cranelift_wasmtime_debug_checks(false)
        .consume_fuel(SandboxSettings::COUNT_FUEL)
        .cranelift_nan_canonicalization(SandboxSettings::CANONICAL_NANS)
        .wasm_simd(true)
        .wasm_relaxed_simd(SandboxSettings::RELAXED_SIMD)
        .memory_init_cow(SandboxSettings::MEMORY_COW)
        .epoch_interruption(SandboxSettings::EPOCH_INTERRUPTION)
        .wasm_multi_memory(false)
        .wasm_memory64(false)
        .wasm_stack_switching(false)
        .wasm_custom_page_sizes(false)
        .allocation_strategy(InstanceAllocationStrategy::OnDemand)
        .memory_reservation(u64::from(settings.memory_pages) << 16)
        .memory_reservation_for_growth(0)
        .memory_may_move(false)
        .memory_guard_size(65536)
        .guard_before_linear_memory(true)
        .max_wasm_stack(512 * 1024)
        .signals_based_traps(true)
        .macos_use_mach_ports(false)
        .native_unwind_info(true)
        .wasm_backtrace_details(WasmBacktraceDetails::Disable);
    config
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct CacheKey {
    body: WasmHash,
    version: &'static str,
    settings: SettingsHash,
    machine: u64,
}

pub struct Sandbox {
    engine: Engine,
    settings: SandboxSettings,
    machine: u64,
    components: BTreeMap<CacheKey, run::Template>,
    component_compiles: usize,
    modules: BTreeMap<CacheKey, Module>,
    #[cfg(test)]
    compilations: usize,
}

#[derive(Clone, Debug)]
pub struct CheckedModule {
    module: Module,
    settings: SandboxSettings,
    body: WasmHash,
}

impl CheckedModule {
    pub fn wasm_hash(&self) -> WasmHash {
        self.body
    }

    pub fn settings(&self) -> SandboxSettings {
        self.settings
    }
}

impl Sandbox {
    pub fn settings(&self) -> SandboxSettings {
        self.settings
    }
    pub fn new(settings: SandboxSettings) -> wasmtime::Result<Self> {
        let engine = Engine::new(&config(settings))?;
        // Wasmtime includes the compiler target triple and ISA flags here.
        let mut hasher = DefaultHasher::new();
        engine.precompile_compatibility_hash().hash(&mut hasher);
        Ok(Self {
            engine,
            settings,
            machine: hasher.finish(),
            components: BTreeMap::new(),
            component_compiles: 0,
            modules: BTreeMap::new(),
            #[cfg(test)]
            compilations: 0,
        })
    }

    /// The caller may interrupt active attempts from its safety watchdog.
    pub fn epoch_clock(&self) -> impl Fn() + Send + Sync + 'static {
        let engine = self.engine.clone();
        move || engine.increment_epoch()
    }

    pub fn check(&mut self, wasm: &[u8]) -> Result<CheckedModule, CheckError> {
        let key = self.cache_key(wasm);
        let module = if let Some(module) = self.modules.get(&key) {
            module.clone()
        } else {
            let module = self.compile_source(wasm).map_err(CheckError::Compile)?;
            for import in module.imports() {
                if !RUST_IMPORTS.contains(&(import.module(), import.name())) {
                    return Err(CheckError::ForbiddenImport {
                        module: import.module().to_owned(),
                        name: import.name().to_owned(),
                    });
                }
            }
            self.modules.insert(key, module.clone());
            module
        };
        Ok(CheckedModule {
            module,
            settings: self.settings,
            body: key.body,
        })
    }

    fn cache_key(&self, wasm: &[u8]) -> CacheKey {
        CacheKey {
            body: WasmHash(Sha256::digest(wasm)),
            version: SandboxSettings::VERSION,
            settings: self.settings.hash(),
            machine: self.machine,
        }
    }

    fn compile_source(&mut self, wasm: &[u8]) -> wasmtime::Result<Module> {
        #[cfg(test)]
        {
            self.compilations += 1;
        }
        Module::from_binary(&self.engine, wasm)
    }
}
