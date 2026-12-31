//! Minimal pinned constructor host. Unsupported imports trap if called.
//! This is not a general JS/Embind implementation.

use super::duckdb_init_host::{ENVIRONMENT, Hook, InitError, InitHost};
use super::duckdb_table_fixture::{Binding, Kind};
use igata_guest::{Host, Trap, wasi::Wasi};
use std::collections::BTreeMap;

pub struct ConstructorHost {
    initial: Vec<Binding<'static>>,
    init: InitHost,
    wasi: Wasi,
    pub calls: BTreeMap<String, usize>,
}

impl ConstructorHost {
    pub fn new(initial: Vec<Binding<'static>>) -> Self {
        let mut wasi = Wasi::builder();
        for &(key, value) in ENVIRONMENT {
            wasi = wasi.env(key, value);
        }
        Self {
            initial,
            init: InitHost::default(),
            wasi: wasi.build(),
            calls: BTreeMap::new(),
        }
    }

    fn binding(&self, kind: Kind, module: &str, name: &str) -> Result<u64, Trap> {
        self.initial
            .iter()
            .find(|b| (b.kind, b.module, b.name) == (kind, module, name))
            .map(|b| b.value)
            .ok_or(Trap::UnknownImport)
    }

    pub fn registered_types(&self) -> usize {
        self.init.type_count()
    }
}

fn trap(error: InitError) -> Trap {
    match error {
        InitError::UnknownImport => Trap::UnknownImport,
        InitError::Bounds => Trap::MemoryOutOfBounds,
        InitError::Arguments | InitError::DuplicateType => Trap::InvalidArguments,
        InitError::TypeLimit | InitError::CountOverflow => Trap::ResourceLimitExceeded,
    }
}

fn is_env(module: &str, name: &str) -> bool {
    module == "wasi_snapshot_preview1" && matches!(name, "environ_sizes_get" | "environ_get")
}

impl Host for ConstructorHost {
    fn global(&mut self, module: &str, name: &str) -> Result<u64, Trap> {
        self.binding(Kind::Global, module, name)
    }

    fn imported_table_size(&self, module: &str, name: &str) -> Result<Option<u64>, Trap> {
        self.binding(Kind::Table, module, name).map(Some)
    }

    fn validate_import(
        &self,
        module: &str,
        name: &str,
        params: &[&str],
        results: &[&str],
    ) -> Result<(), Trap> {
        if is_env(module, name) {
            self.wasi.validate_import(module, name, params, results)?;
        } else if module == "env"
            && let Some(hook) = Hook::from_name(name)
        {
            if params.len() != hook.arity()
                || params.iter().any(|p| *p != "i32")
                || !results.is_empty()
            {
                return Err(Trap::InvalidArguments);
            }
        }
        // Unknown imports remain lazy: validating the signature does
        // not grant the capability. Unknown calls below fail explicitly.
        Ok(())
    }

    fn call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        memory: &mut [u8],
    ) -> Result<Vec<u64>, Trap> {
        let result = if is_env(module, name) {
            self.wasi.call(module, name, args, memory)?
        } else if module == "env" {
            self.init.call(name, args, memory).map_err(trap)?;
            vec![]
        } else {
            return Err(Trap::UnknownImport);
        };
        let count = self.calls.entry(format!("{module}.{name}")).or_default();
        *count = count.checked_add(1).ok_or(Trap::ResourceLimitExceeded)?;
        Ok(result)
    }
}
