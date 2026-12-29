use igata_guest::{Instance, Limits};

#[test]
fn lexical_api() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    assert_eq!(vm.export_sqlite3_libversion_number().unwrap(), 3_055_000);
    let offset = vm.rt.memory.len() - 512;
    for (word, expected) in [("sElEcT", 1), ("WITH", 1), ("igata", 0), ("RECURSIVE", 1)] {
        vm.rt.memory[offset..offset + word.len()].copy_from_slice(word.as_bytes());
        assert_eq!(
            vm.export_sqlite3_keyword_check(offset as i32, word.len() as i32)
                .unwrap(),
            expected
        );
    }
    for (a, b, equal) in [
        ("IGATA", "igata", true),
        ("x", "xyz", false),
        ("7", "7", true),
    ] {
        for (i, s) in [(offset, a), (offset + 256, b)] {
            vm.rt.memory[i..i + s.len()].copy_from_slice(s.as_bytes());
            vm.rt.memory[i + s.len()] = 0;
        }
        assert_eq!(
            vm.export_sqlite3_stricmp(offset as i32, offset as i32 + 256)
                .unwrap()
                == 0,
            equal
        );
    }
}
