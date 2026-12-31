//! Actual small generated callbacks and explicit host capabilities. Random
//! and clock data here are deterministic test inputs, not production sources.
#[path = "duckdb-init-host.rs"]
mod duckdb_init_host;
#[path = "duckdb-loader-host.rs"]
mod duckdb_loader_host;
#[path = "duckdb-sql-host.rs"]
mod duckdb_sql_host;
#[path = "duckdb-table-fixture.rs"]
mod duckdb_table_fixture;

use duckdb_sql_host::{ConnectionHost, callback_fixture, install_callbacks};
use duckdb_table_fixture::parse_bindings;
use igata_guest::{Host, Instance, Limits, Trap};

const BINDINGS: &str = "memory\tenv\tmemory\t1\n\
    table\tenv\t__indirect_function_table\t1\n";
const CALLBACKS: &str = "1\tduckdb_web_fs_get_default_data_protocol\tinvoke_i\n\
    2\tduckdb_web_test_platform_feature\tinvoke_ii\n";
fn sample_random(out: &mut [u8]) -> bool {
    out.fill(0x75);
    true
}
fn sample_time() -> Option<f64> {
    Some(12345.0)
}
fn instance() -> Instance<ConnectionHost> {
    Instance::new(
        ConnectionHost::new(
            parse_bindings(BINDINGS).unwrap(),
            sample_random,
            sample_time,
        ),
        Limits::default(),
    )
    .unwrap()
}

#[test]
fn actual_generated_callbacks_and_observed_normal_imports() {
    let mut vm = instance();
    assert_eq!(vm.rt.table_grow(u64::MAX, 2), 1);
    assert_eq!(
        vm.invoke("forward_zero", &[1]),
        Err(Trap::UninitializedElement)
    );
    let callbacks = callback_fixture(CALLBACKS, 1, 3).unwrap();
    install_callbacks(&mut vm, &callbacks).unwrap();
    assert_eq!(vm.invoke("forward_zero", &[1]), Ok(vec![2]));
    assert_eq!(vm.invoke("forward_one", &[2, 1]), Ok(vec![1]));
    assert_eq!(vm.invoke("forward_one", &[2, 99]), Ok(vec![0]));
    assert_eq!(vm.invoke("indirect_zero", &[1]), Ok(vec![2]));
    assert_eq!(vm.invoke("indirect_one", &[2, 1]), Ok(vec![1]));
    assert_eq!(
        vm.invoke("indirect_zero", &[2]),
        Err(Trap::IndirectCallTypeMismatch)
    );
    assert_eq!(vm.invoke("heap", &[]), Ok(vec![4294901760]));
    assert_eq!(vm.invoke("monotonic", &[]), Ok(vec![1]));
    assert_eq!(vm.invoke("clock", &[]), Ok(vec![12345.0f64.to_bits()]));
    assert_eq!(vm.invoke("exception_count", &[]), Ok(vec![0]));
    assert_eq!(vm.invoke("copy", &[18, 16, 4]), Ok(vec![]));
    assert_eq!(&vm.rt.memory[16..22], b"ababcd");
    assert_eq!(vm.invoke("random", &[30, 4]), Ok(vec![0]));
    assert_eq!(&vm.rt.memory[30..34], &[0x75; 4]);
    assert_eq!(vm.invoke("unavailable", &[]), Err(Trap::UnknownImport));
    assert_eq!(vm.host.calls.values().sum::<usize>(), 11);
    assert_eq!(vm.host.init.registered_types(), 0);
}

#[test]
fn reject_malformed_callbacks_imports_and_bounds() {
    let mut vm = instance();
    assert_eq!(vm.rt.table_grow(u64::MAX, 2), 1);
    for malformed in [
        CALLBACKS.replace("invoke_i\n", "invoke_ii\n"),
        CALLBACKS.replace("2\t", "1\t"),
        CALLBACKS.replace("2\t", "3\t"),
        CALLBACKS.replace("duckdb_web_test_platform_feature", "unknown"),
    ] {
        assert!(callback_fixture(&malformed, 1, 3).is_err());
    }
    assert_eq!(vm.rt.table_get(1), Ok(u64::MAX));
    assert_eq!(vm.rt.table_get(2), Ok(u64::MAX));
    assert_eq!(
        vm.invoke("copy", &[65535, 16, 4]),
        Err(Trap::MemoryOutOfBounds)
    );
    assert_eq!(
        vm.invoke("copy", &[16, 65535, 4]),
        Err(Trap::MemoryOutOfBounds)
    );
    assert_eq!(&vm.rt.memory[16..22], b"abcdef");
    assert_eq!(
        vm.host
            .validate_import("env", "emscripten_date_now", &[], &["i32"]),
        Err(Trap::InvalidArguments)
    );
    assert_eq!(
        vm.host.call("env", "__cxa_throw", &[1, 2, 3], &mut [0; 16]),
        Err(Trap::UnknownImport)
    );
    assert!(vm.host.calls.is_empty());
}
