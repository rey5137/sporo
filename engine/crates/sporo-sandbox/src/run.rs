//! Fresh stores, guest limits and epoch retries (R-IFC-04, R-DET-06..07, D-61).

use crate::CheckedModule;
use wasmtime::{Error, Instance, ResourceLimiter, Store, Trap, WasmParams, WasmResults};

const MAX_RETRIES: u8 = 3;

#[derive(Debug)]
pub struct Run<T> {
    pub outcome: Outcome<T>,
    pub retries: u8,
    /// Only the final attempt counts. Infrastructure failures have no fuel result.
    pub fuel_used: Option<u64>,
}

#[derive(Debug)]
pub enum Outcome<T> {
    Ok(T),
    OutOfFuel,
    OutOfMemory,
    Trap(Trap),
    /// Stop the run. No score or candidate rejection is valid.
    InfraError(Error),
}

#[derive(Debug)]
struct GuestLimit;

impl std::fmt::Display for GuestLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("guest resource limit exceeded")
    }
}

impl std::error::Error for GuestLimit {}

struct Limits {
    initial_limit: Option<u64>,
    table_remaining: usize,
    #[cfg(test)]
    fail_allocation: bool,
}

impl Limits {
    fn check_counts(&self, required: &wasmtime::ResourcesRequired) -> wasmtime::Result<()> {
        if self.instances() == 0
            || required.num_tables as usize > self.tables()
            || required.num_memories as usize > self.memories()
        {
            return Err(Error::new(GuestLimit));
        }
        Ok(())
    }
}

impl ResourceLimiter for Limits {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        _: Option<usize>,
    ) -> wasmtime::Result<bool> {
        // Wasmtime calls this once at creation, including for zero-page memories.
        if let Some(limit) = self.initial_limit.take() {
            if desired as u64 > limit {
                return Err(Error::new(GuestLimit));
            }
            #[cfg(test)]
            if self.fail_allocation {
                return Err(Error::new(wasmtime::OutOfMemory::new(desired)));
            }
        } else if desired > current {
            return Err(Error::new(GuestLimit));
        }
        Ok(true)
    }

    fn memory_grow_failed(&mut self, _: Error) -> wasmtime::Result<()> {
        // An unrepresentable delta can bypass memory_growing. No actual
        // reallocation is possible after the fixed initial allocation.
        Err(Error::new(GuestLimit))
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        max: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let remaining = self
            .table_remaining
            .checked_sub(desired - current)
            .ok_or_else(|| Error::new(GuestLimit))?;
        // A failed grow against the table's own maximum consumes no budget.
        if max.is_some_and(|limit| desired > limit) {
            return Ok(false);
        }
        self.table_remaining = remaining;
        Ok(true)
    }

    fn table_grow_failed(&mut self, error: Error) -> wasmtime::Result<()> {
        Err(error)
    }
}

impl<T> Outcome<T> {
    fn classify(error: Error) -> Self {
        match error.downcast_ref::<Trap>() {
            Some(Trap::OutOfFuel) => Self::OutOfFuel,
            Some(Trap::AllocationTooLarge) => Self::OutOfMemory,
            Some(Trap::Interrupt) => Self::InfraError(error),
            Some(trap) => Self::Trap(*trap),
            None if error.is::<GuestLimit>() => Self::OutOfMemory,
            None => Self::InfraError(error),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Instantiate,
    Call,
}

impl CheckedModule {
    /// Call one typed export. Start functions share its limits and retry budget.
    pub fn run<P: WasmParams + Copy, T: WasmResults>(&self, export: &str, input: P) -> Run<T> {
        self.run_with(export, input, |_, _, _| {})
    }

    fn run_with<P: WasmParams + Copy, T: WasmResults>(
        &self,
        export: &str,
        input: P,
        mut before: impl FnMut(u8, Stage, &mut Store<Limits>),
    ) -> Run<T> {
        let mut retries = 0;
        loop {
            let mut store = Store::new(
                self.module.engine(),
                Limits {
                    initial_limit: Some(u64::from(self.settings.memory_pages) << 16),
                    table_remaining: self.settings.max_table_elements as usize,
                    #[cfg(test)]
                    fail_allocation: false,
                },
            );
            store.limiter(|limits| limits);
            store.set_epoch_deadline(1);
            let fuel = self.settings.fuel;
            let result = (|| {
                store.set_fuel(fuel)?;
                store
                    .data()
                    .check_counts(&self.module.resources_required())?;
                before(retries, Stage::Instantiate, &mut store);
                let instance = Instance::new(&mut store, &self.module, &[])?;
                let func = instance.get_typed_func::<P, T>(&mut store, export)?;
                before(retries, Stage::Call, &mut store);
                func.call(&mut store, input)
            })();
            let outcome = match result {
                Ok(output) => Outcome::Ok(output),
                Err(error)
                    if matches!(error.downcast_ref::<Trap>(), Some(Trap::Interrupt))
                        && retries < MAX_RETRIES =>
                {
                    retries += 1;
                    continue;
                }
                Err(error) => Outcome::classify(error),
            };
            let fuel_used = match outcome {
                Outcome::InfraError(_) => None,
                _ => store.get_fuel().ok().map(|remaining| fuel - remaining),
            };
            return Run {
                outcome,
                retries,
                fuel_used,
            };
        }
    }
}

#[cfg(test)]
mod tests;

use sporo_core::hash::{SandboxSettings, Sha256, rule_id};
use wasmtime::component::{Component, Linker};

wasmtime::component::bindgen!({
    path: "../sporo-body-sdk/wit",
    world: "number-tuning",
    imports: {default: trappable},
});

struct State {
    limits: Limits,
    trace: Vec<Sha256>,
    remaining: std::collections::VecDeque<String>,
}

impl State {
    fn finish(&mut self, output: Result<Vec<Item>, String>) -> Outcome<Tuned> {
        if output.is_ok() && !self.remaining.is_empty() {
            return Outcome::Trap(Trap::UnreachableCodeReached);
        }
        Outcome::Ok((output, std::mem::take(&mut self.trace)))
    }
}
impl NumberTuningImports for State {
    fn trace(&mut self, path: String) -> wasmtime::Result<()> {
        if self.remaining.pop_front().as_deref() != Some(&path) {
            return Err(Error::new(Trap::UnreachableCodeReached));
        }
        self.trace
            .push(rule_id(&path).map_err(|_| Error::new(Trap::UnreachableCodeReached))?);
        Ok(())
    }
}

#[derive(Clone)]
pub struct Template {
    pre: NumberTuningPre<State>,
    resources: std::sync::Arc<wasmtime::ResourcesRequired>,
    settings: SandboxSettings,
}

impl crate::Sandbox {
    pub fn component_compiles(&self) -> usize {
        self.component_compiles
    }

    pub fn template(&mut self, bytes: &[u8]) -> wasmtime::Result<Template> {
        let key = crate::CacheKey {
            body: crate::WasmHash(Sha256::digest(bytes)),
            version: SandboxSettings::VERSION,
            settings: self.settings.hash(),
            machine: self.machine,
        };
        if let Some(t) = self.components.get(&key) {
            return Ok(t.clone());
        }
        self.component_compiles += 1;
        let component = Component::from_binary(&self.engine, bytes)?;
        wasmtime::ensure!(
            component
                .component_type()
                .imports(&self.engine)
                .map(|(name, _)| name)
                .eq(["trace"]),
            "expected only trace import"
        );
        let mut linker = Linker::new(&self.engine);
        NumberTuning::add_to_linker::<_, wasmtime::component::HasSelf<_>>(&mut linker, |s| s)?;
        let pre = NumberTuningPre::new(linker.instantiate_pre(&component)?)?;
        let resources = component
            .resources_required()
            .ok_or_else(|| Error::msg("unknown component resources"))?;
        let template = Template {
            resources: std::sync::Arc::new(resources),
            pre,
            settings: self.settings,
        };
        self.components.insert(key, template.clone());
        Ok(template)
    }
}

pub type Tuned = (Result<Vec<Item>, String>, Vec<Sha256>);

impl Template {
    pub fn tune(&self, baseline: &[Item], genes: &[Gene]) -> Run<Tuned> {
        let mut retries = 0;
        loop {
            let mut store = Store::new(
                self.pre.engine(),
                State {
                    limits: Limits {
                        initial_limit: Some(u64::from(self.settings.memory_pages) << 16),
                        table_remaining: self.settings.max_table_elements as usize,
                        #[cfg(test)]
                        fail_allocation: false,
                    },
                    trace: Vec::new(),
                    remaining: genes.iter().map(|g| g.path.clone()).collect(),
                },
            );
            store.limiter(|s| &mut s.limits);
            store.set_epoch_deadline(1);
            let fuel = self.settings.fuel;
            let result = (|| {
                store.set_fuel(fuel)?;
                store.data().limits.check_counts(&self.resources)?;
                let instance = self.pre.instantiate(&mut store)?;
                instance.call_tune(&mut store, baseline, genes)
            })();
            let outcome = match result {
                Ok(output) => store.data_mut().finish(output),
                Err(e)
                    if matches!(e.downcast_ref::<Trap>(), Some(Trap::Interrupt))
                        && retries < MAX_RETRIES =>
                {
                    retries += 1;
                    continue;
                }
                Err(e) => Outcome::classify(e),
            };
            let fuel_used = match outcome {
                Outcome::InfraError(_) => None,
                _ => store.get_fuel().ok().map(|r| fuel - r),
            };
            return Run {
                outcome,
                retries,
                fuel_used,
            };
        }
    }
}
