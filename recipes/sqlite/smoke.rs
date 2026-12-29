use igata_sqlite_core::{Instance, Limits};

#[test]
fn sql_completion() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    assert_eq!(vm.export_sqlite3_libversion_number().unwrap(), 3_049_001);
    let offset = vm.rt.memory.len() - 128;
    for (query, expected) in [("SELECT 1;", 1), ("SELECT 1", 0), ("SELECT ';'", 0)] {
        vm.rt.memory[offset..offset + query.len()].copy_from_slice(query.as_bytes());
        vm.rt.memory[offset + query.len()] = 0;
        assert_eq!(vm.export_sqlite3_complete(offset as i32).unwrap(), expected);
    }
}
