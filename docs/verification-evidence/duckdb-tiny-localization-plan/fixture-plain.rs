//! Test-only tiny localization fixture, independent of the giant module.
#[path = "duckdb-init-host.rs"]
mod duckdb_init_host;
#[path = "duckdb-loader-host.rs"]
mod duckdb_loader_host;
#[path = "duckdb-table-fixture.rs"]
mod duckdb_table_fixture;
use duckdb_loader_host::ConstructorHost;
use duckdb_table_fixture::parse_bindings;
use igata_guest::{Instance, Limits, SIGNATURES};

const BINDINGS: &str = "memory\tenv\tmemory\t1\n\
    table\tenv\t__indirect_function_table\t1\n\
    global\tenv\t__memory_base\t19\n";
#[derive(Clone, Copy)]
enum Case { Positive, WrongCount, WrongNull, WrongReloc }
impl Case {
    fn name(self) -> &'static str {
        match self {
            Self::Positive => "staged_positive",
            Self::WrongCount => "staged_wrong_count",
            Self::WrongNull => "staged_wrong_null",
            Self::WrongReloc => "staged_wrong_reloc",
        }
    }
}
fn read32(memory: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(memory[offset..offset + 4].try_into().unwrap())
}
fn run(case: Case) {
    let mut instance = Instance::new(
        ConstructorHost::new(parse_bindings(BINDINGS).unwrap()),
        Limits::default(),
    ).unwrap();
    assert_eq!(instance.rt.size(), 1);
    assert_eq!(instance.rt.table_size_at(0), 1);
    assert_eq!(instance.rt.globals[0], 19);
    assert!(instance.host.calls.is_empty());

    let got_grow = instance.rt.table_grow(u64::MAX, 1);
    let want_grow = 1;
    // OBSERVE table_grow count got_grow want_grow
    assert_eq!(got_grow, want_grow, "tiny_table_grow");
    assert_eq!(instance.rt.table_size_at(0), 2);
    let got_null = instance.rt.table_get(1).unwrap();
    let want_null = if matches!(case, Case::WrongNull) { 0 } else { u64::MAX };
    // OBSERVE slot_null equal got_null want_null
    assert_eq!(got_null, want_null, "tiny_slot_null");
    // Unique generated export_slot_target must bind Wasm function 5
    // before the test is launched. The WAT has exactly five function imports.
    assert!(5 < SIGNATURES.len());
    instance.rt.table_set(1, 5).unwrap();
    assert_eq!(instance.rt.table_get(1), Ok(5));
    assert_eq!(instance.invoke("slot_target", &[]), Ok(vec![19]));
    assert_eq!(instance.invoke("slot_call", &[]), Ok(vec![19]));
    assert!(instance.host.calls.is_empty());

    assert_eq!(read32(&instance.rt.memory, 8), 0);
    assert_eq!(instance.invoke("relocate", &[]), Ok(vec![]));
    let got_word = read32(&instance.rt.memory, 8);
    let want_word = if matches!(case, Case::WrongReloc) { 0x01020305 } else { 0x01020304 };
    // OBSERVE relocation_word equal got_word want_word
    assert_eq!(got_word, want_word, "tiny_relocation_word");
    assert!(instance.host.calls.is_empty());

    assert_eq!(instance.invoke("initialize", &[]), Ok(vec![19]));
    let got_count = instance.host.calls.values().sum::<usize>();
    let want_count = if matches!(case, Case::WrongCount) { 3 } else { 4 };
    // OBSERVE host_count count got_count want_count
    assert_eq!(got_count, want_count, "tiny_host_count");
    assert_eq!(instance.host.registered_types(), 1);
}
#[test]
fn staged_positive() { run(Case::Positive); }
#[test]
fn staged_wrong_count() { run(Case::WrongCount); }
#[test]
fn staged_wrong_null() { run(Case::WrongNull); }
#[test]
fn staged_wrong_reloc() { run(Case::WrongReloc); }
