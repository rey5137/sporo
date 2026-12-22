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
    fn check_counts(&self, module: &wasmtime::Module) -> wasmtime::Result<()> {
        // A fresh store instantiates exactly one core module with no imports.
        let required = module.resources_required();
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
                store.data().check_counts(&self.module)?;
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
