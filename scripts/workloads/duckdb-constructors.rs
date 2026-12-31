//! Executed inside the generated DuckDB MVP Cargo project. Reference
//! captures are test inputs, never copied into the guest's live memory.

#[path = "duckdb-init-host.rs"]
mod duckdb_init_host;
#[path = "duckdb-loader-host.rs"]
mod duckdb_loader_host;
#[path = "duckdb-table-fixture.rs"]
mod duckdb_table_fixture;

use duckdb_loader_host::ConstructorHost;
use duckdb_table_fixture::{
    Binding, Kind, check_linked_order, parse_bindings, parse_guest_slots, parse_host_counts,
};
use igata_guest::{Instance, Limits, SIGNATURES};

fn memory_equal(memory: &[u8], expected: &[u8]) {
    assert_eq!(memory.len(), expected.len());
    if let Some(offset) = memory.iter().zip(expected).position(|(a, b)| a != b) {
        panic!(
            "linear memory mismatch at byte {offset}: {} != {}",
            memory[offset], expected[offset]
        );
    }
}

fn check_bound_state(vm: &Instance<ConstructorHost>, expected: &[Binding<'_>]) {
    let mut globals = 0;
    for b in expected {
        match b.kind {
            Kind::Global => {
                assert_eq!(
                    vm.rt.globals[globals], b.value,
                    "imported global {}",
                    b.name
                );
                globals += 1;
            }
            Kind::Table => {
                assert_eq!(vm.rt.table_size_at(0), b.value);
            }
            Kind::Memory => assert_eq!(vm.rt.size(), b.value),
        }
    }
    assert_eq!(globals, 285);
}

#[test]
fn constructors_match_the_official_worker() {
    let initial = parse_bindings(include_str!("loader.tsv")).unwrap();
    let linked = parse_bindings(include_str!("linked.tsv")).unwrap();
    let before = parse_bindings(include_str!("before-ctors-bindings.tsv")).unwrap();
    let after = parse_bindings(include_str!("after-ctors-bindings.tsv")).unwrap();
    for b in [&linked, &before, &after] {
        check_linked_order(&initial, b).unwrap();
    }

    let slots = parse_guest_slots(
        include_str!("guest-slots.tsv"),
        42171,
        69632,
        SIGNATURES.len(),
        27184,
    )
    .unwrap();
    let expected_host = parse_host_counts(include_str!("ctor-host-calls.tsv")).unwrap();
    assert_eq!(expected_host.len(), 12);
    assert_eq!(expected_host.values().sum::<usize>(), 43);
    let mut vm = Instance::new(ConstructorHost::new(initial.clone()), Limits::default()).unwrap();
    assert!(vm.host.calls.is_empty());
    check_bound_state(&vm, &initial);

    // Apply exactly the reference's observed imported binding values.
    // Validate slot bounds and original function IDs before mutating the
    // generated table. The memories themselves are initialized by the
    // generated guest, never filled from the reference snapshots.
    let mut globals = 0;
    for (a, b) in initial.iter().zip(&linked) {
        match b.kind {
            Kind::Global => {
                vm.rt.globals[globals] = b.value;
                globals += 1;
            }
            Kind::Table => {
                let delta = b.value.checked_sub(a.value).unwrap();
                assert_eq!(vm.rt.table_grow(u64::MAX, delta), a.value);
            }
            Kind::Memory => assert_eq!(b.value, a.value),
        }
    }
    assert_eq!(globals, 285);
    for slot in &slots {
        assert_eq!(vm.rt.table_get(u64::from(slot.slot)).unwrap(), u64::MAX);
    }
    for slot in slots {
        vm.rt
            .table_set(u64::from(slot.slot), u64::from(slot.function))
            .unwrap();
    }
    check_bound_state(&vm, &linked);

    // The remaining GOT-labelled appended slots have not yet been
    // supplied with host implementations. They remain null; a call to
    // one cannot accidentally succeed. Observed direct constructor
    // wrappers target only original table entries.
    assert_eq!(vm.invoke("__wasm_apply_data_relocs", &[]), Ok(vec![]));
    assert!(vm.host.calls.is_empty());
    check_bound_state(&vm, &before);
    let before_memory = std::fs::read("tests/before-ctors.bin").unwrap();
    let after_memory = std::fs::read("tests/after-ctors.bin").unwrap();
    assert_eq!(before_memory.len(), 256 * 65536);
    assert_eq!(after_memory.len(), before_memory.len());
    memory_equal(&vm.rt.memory, &before_memory);

    assert_eq!(vm.invoke("__wasm_call_ctors", &[]), Ok(vec![]));
    check_bound_state(&vm, &after);
    memory_equal(&vm.rt.memory, &after_memory);
    assert_eq!(vm.host.calls, expected_host);
    assert!(vm.host.registered_types() > 0);
}
