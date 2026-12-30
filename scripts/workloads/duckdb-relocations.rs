use super::*;

fn check_memory(memory: &[u8], expected: &[u8]) {
    assert_eq!(memory.len(), expected.len());
    if let Some(offset) = memory.iter().zip(expected).position(|(a, b)| a != b) {
        panic!(
            "memory mismatch at byte {offset}: {} != {}",
            memory[offset], expected[offset]
        );
    }
}

#[test]
fn mvp_data_relocations() {
    let mut vm = Instance::new(
        FeatureHost {
            response: 0,
            calls: 0,
        },
        Limits::default(),
    )
    .unwrap();
    let before = std::fs::read("tests/before.bin").unwrap();
    let after = std::fs::read("tests/after.bin").unwrap();
    assert_eq!(before.len(), 256 * 65536);
    assert_eq!(
        before.iter().zip(&after).filter(|(a, b)| a != b).count(),
        57_730
    );
    check_memory(&vm.rt.memory, &before);

    // The loader resolves imported globals in Wasm import order before relocation.
    let mut globals = 0;
    for line in include_str!("linked.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let [kind, module, name, value] = fields[..] else {
            panic!("invalid loader record");
        };
        let initial = binding(kind, module, name).unwrap();
        let linked = value.parse::<u64>().unwrap();
        match kind {
            "global" => {
                assert_eq!(vm.rt.globals[globals], initial);
                vm.rt.globals[globals] = linked;
                globals += 1;
            }
            "table" => {
                assert_eq!(vm.rt.table_grow(u64::MAX, linked - initial), initial);
                assert_eq!(vm.rt.table_size_at(0), linked);
            }
            "memory" => assert_eq!(vm.rt.size(), linked),
            _ => panic!("unexpected loader binding"),
        }
    }
    assert_eq!(globals, 285);
    assert_eq!(vm.invoke("__wasm_apply_data_relocs", &[]), Ok(vec![]));
    assert_eq!(vm.host.calls, 0);
    check_memory(&vm.rt.memory, &after);
}
