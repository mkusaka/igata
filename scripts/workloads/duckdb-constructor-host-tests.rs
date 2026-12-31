//! Exercise the adapter through a small real generated guest, separately
//! from the large pinned DuckDB constructor equivalence test.
#[path = "duckdb-init-host.rs"]
mod duckdb_init_host;
#[path = "duckdb-loader-host.rs"]
mod duckdb_loader_host;
#[path = "duckdb-table-fixture.rs"]
mod duckdb_table_fixture;

use duckdb_init_host::{ENVIRONMENT, PROGRAM};
use duckdb_loader_host::ConstructorHost;
use duckdb_table_fixture::parse_bindings;
use igata_guest::{Host, Instance, Limits, Trap};

const BINDINGS: &str = "memory\tenv\tmemory\t1\n\
    table\tenv\t__indirect_function_table\t1\n\
    global\tenv\t__memory_base\t19\n";

fn read32(memory: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(memory[offset..offset + 4].try_into().unwrap())
}

#[test]
fn generated_guest_calls_only_known_constructor_hooks() {
    let mut instance = Instance::new(
        ConstructorHost::new(parse_bindings(BINDINGS).unwrap()),
        Limits::default(),
    )
    .unwrap();
    assert_eq!(instance.rt.size(), 1);
    assert_eq!(instance.rt.table_size_at(0), 1);
    assert_eq!(instance.rt.globals[0], 19);
    assert!(instance.host.calls.is_empty());
    assert_eq!(instance.invoke("initialize", &[]), Ok(vec![19]));
    assert_eq!(instance.host.registered_types(), 1);
    assert_eq!(instance.host.calls.values().sum::<usize>(), 4);
    let memory = &instance.rt.memory;
    assert_eq!(&memory[32..32 + PROGRAM.len()], PROGRAM);
    assert_eq!(memory[32 + PROGRAM.len()], 0);
    assert_eq!(read32(memory, 64) as usize, ENVIRONMENT.len());
    let mut cursor = 112;
    for (index, &(key, value)) in ENVIRONMENT.iter().enumerate() {
        assert_eq!(read32(memory, 80 + index * 4) as usize, cursor);
        let env = format!("{key}={value}\0");
        assert_eq!(&memory[cursor..cursor + env.len()], env.as_bytes());
        cursor += env.len();
    }
    assert_eq!(read32(memory, 68) as usize, cursor - 112);
    assert_eq!(
        instance.invoke("unavailable", &[]),
        Err(Trap::UnknownImport)
    );
    assert_eq!(instance.host.calls.values().sum::<usize>(), 4);
}

#[test]
fn adapter_rejects_wrong_supported_signatures_and_malformed_calls() {
    let mut host = ConstructorHost::new(parse_bindings(BINDINGS).unwrap());
    assert_eq!(
        host.validate_import("env", "_embind_register_integer", &["i32"], &[]),
        Err(Trap::InvalidArguments)
    );
    assert_eq!(
        host.call(
            "env",
            "_emscripten_get_progname",
            &[u64::MAX, 4],
            &mut [0; 16]
        ),
        Err(Trap::InvalidArguments)
    );
    assert_eq!(
        host.call("env", "_emscripten_get_progname", &[15, 4], &mut [0; 16]),
        Err(Trap::MemoryOutOfBounds)
    );
    assert!(host.calls.is_empty());
}
