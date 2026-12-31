//! Host services observed by the pinned DuckDB worker's normal, bounded
//! in-memory SQL case. Unobserved operations and exception handling remain
//! unsupported; the caller supplies explicit clock and random capabilities.

use super::duckdb_loader_host::ConstructorHost;
use super::duckdb_table_fixture::Binding;
use igata_guest::{Host, Instance, TableCallbackType, Trap, wasi::Wasi};
use std::collections::BTreeMap;

const PROTOCOL: &str = "duckdb_web_fs_get_default_data_protocol";
const FEATURE: &str = "duckdb_web_test_platform_feature";
const HEAP_MAX: u64 = 4_294_901_760;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callback {
    Protocol,
    Feature,
}
impl Callback {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            PROTOCOL => Some(Self::Protocol),
            FEATURE => Some(Self::Feature),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Protocol => PROTOCOL,
            Self::Feature => FEATURE,
        }
    }
    fn kind(self) -> TableCallbackType {
        match self {
            Self::Protocol => TableCallbackType::I32,
            Self::Feature => TableCallbackType::I32ToI32,
        }
    }
    fn wrapper(self) -> &'static str {
        match self {
            Self::Protocol => "invoke_i",
            Self::Feature => "invoke_ii",
        }
    }
}

/// Validate the two observed callback identities and wrapper signatures
/// before installing either. Other GOT entries remain unsupported.
pub fn callback_fixture(
    source: &str,
    initial: u32,
    linked: u32,
) -> Result<Vec<(u32, Callback)>, Trap> {
    let mut result = Vec::new();
    for line in source.lines() {
        let parts: Vec<_> = line.split('\t').collect();
        let [index, name, wrapper] = parts[..] else {
            return Err(Trap::InvalidArguments);
        };
        let index: u32 = index.parse().map_err(|_| Trap::InvalidArguments)?;
        let callback = Callback::from_name(name).ok_or(Trap::UnknownImport)?;
        if index < initial
            || index >= linked
            || wrapper != callback.wrapper()
            || result
                .iter()
                .any(|&(old, kind)| old == index || kind == callback)
        {
            return Err(Trap::InvalidArguments);
        }
        result.push((index, callback));
    }
    if result.len() != 2 {
        return Err(Trap::InvalidArguments);
    }
    Ok(result)
}

pub fn install_callbacks(
    instance: &mut Instance<ConnectionHost>,
    slots: &[(u32, Callback)],
) -> Result<(), Trap> {
    if slots.len() != 2 || slots[0].0 == slots[1].0 || slots[0].1 == slots[1].1 {
        return Err(Trap::InvalidArguments);
    }
    for &(slot, _) in slots {
        if instance.rt.table_get(u64::from(slot))? != u64::MAX {
            return Err(Trap::InvalidArguments);
        }
    }
    for &(slot, callback) in slots {
        instance.install_table_callback(slot, "env", callback.name(), callback.kind())?;
    }
    Ok(())
}

pub struct ConnectionHost {
    pub init: ConstructorHost,
    pub calls: BTreeMap<String, usize>,
    random: Wasi,
    now: fn() -> Option<f64>,
}
impl ConnectionHost {
    pub fn new(
        initial: Vec<Binding<'static>>,
        random: fn(&mut [u8]) -> bool,
        now: fn() -> Option<f64>,
    ) -> Self {
        Self {
            init: ConstructorHost::new(initial),
            calls: BTreeMap::new(),
            random: Wasi::builder().random(random).build(),
            now,
        }
    }
}

fn env_signature(name: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match name {
        PROTOCOL
        | "emscripten_get_heap_max"
        | "_emscripten_get_now_is_monotonic"
        | "__cxa_uncaught_exceptions" => (&[], &["i32"]),
        FEATURE => (&["i32"], &["i32"]),
        "_emscripten_memcpy_js" => (&["i32", "i32", "i32"], &[]),
        "emscripten_date_now" => (&[], &["f64"]),
        _ => return None,
    })
}

fn copy(memory: &mut [u8], args: &[u64]) -> Result<(), Trap> {
    let [dest, src, len] = args else {
        return Err(Trap::InvalidArguments);
    };
    let offset = |v: u64| {
        usize::try_from(u32::try_from(v).map_err(|_| Trap::InvalidArguments)?)
            .map_err(|_| Trap::InvalidArguments)
    };
    let (dest, src, len) = (offset(*dest)?, offset(*src)?, offset(*len)?);
    let end = src
        .checked_add(len)
        .filter(|&end| end <= memory.len())
        .ok_or(Trap::MemoryOutOfBounds)?;
    dest.checked_add(len)
        .filter(|&end| end <= memory.len())
        .ok_or(Trap::MemoryOutOfBounds)?;
    memory.copy_within(src..end, dest);
    Ok(())
}

impl Host for ConnectionHost {
    fn global(&mut self, module: &str, name: &str) -> Result<u64, Trap> {
        self.init.global(module, name)
    }
    fn imported_table_size(&self, module: &str, name: &str) -> Result<Option<u64>, Trap> {
        self.init.imported_table_size(module, name)
    }
    fn validate_import(
        &self,
        module: &str,
        name: &str,
        params: &[&str],
        results: &[&str],
    ) -> Result<(), Trap> {
        match (module, name) {
            ("wasi_snapshot_preview1", "random_get") => {
                self.random.validate_import(module, name, params, results)
            }
            ("env", _) if env_signature(name).is_some() => {
                if env_signature(name) != Some((params, results)) {
                    return Err(Trap::InvalidArguments);
                }
                Ok(())
            }
            _ => self.init.validate_import(module, name, params, results),
        }
    }
    fn call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        memory: &mut [u8],
    ) -> Result<Vec<u64>, Trap> {
        let result = match (module, name) {
            ("wasi_snapshot_preview1", "random_get") => {
                if args.len() != 2 || args.iter().any(|a| u32::try_from(*a).is_err()) {
                    return Err(Trap::InvalidArguments);
                }
                self.random.call(module, name, args, memory)?
            }
            ("env", _) if env_signature(name).is_some() => {
                let (params, _) = env_signature(name).unwrap();
                if params.len() != args.len() || args.iter().any(|a| u32::try_from(*a).is_err()) {
                    return Err(Trap::InvalidArguments);
                }
                match name {
                    PROTOCOL => vec![2],
                    FEATURE => vec![u64::from(args[0] == 1)],
                    // The reported Emscripten heap ceiling is not permission
                    // to exceed the explicit generated Runtime memory limit.
                    "emscripten_get_heap_max" => vec![HEAP_MAX],
                    "_emscripten_get_now_is_monotonic" => vec![1],
                    // The normal path starts with zero pending exceptions;
                    // throwing/rethrowing/unwinding still traps as unsupported.
                    "__cxa_uncaught_exceptions" => vec![0],
                    "_emscripten_memcpy_js" => {
                        copy(memory, args)?;
                        vec![]
                    }
                    "emscripten_date_now" => {
                        let now = (self.now)()
                            .filter(|value| value.is_finite() && *value >= 0.0)
                            .ok_or(Trap::InvalidArguments)?;
                        vec![now.to_bits()]
                    }
                    _ => return Err(Trap::UnknownImport),
                }
            }
            _ => return self.init.call(module, name, args, memory),
        };
        let count = self.calls.entry(format!("{module}.{name}")).or_default();
        *count = count.checked_add(1).ok_or(Trap::ResourceLimitExceeded)?;
        Ok(result)
    }
}
