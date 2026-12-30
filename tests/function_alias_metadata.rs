use std::{fs, process::Command};
use wasmparser::{Operator, Parser, Payload};

#[test]
fn identical_validation_bodies_keep_distinct_proposal_sites() {
    let root = std::env::temp_dir().join(format!("igata-alias-sites-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("input.wasm");
    let out = root.join("guest");
    let mut wat = String::from("(module (memory 1)");
    for name in ["plain", "alias", "up", "down"] {
        wat.push_str(&format!(
            r#"
            (func (export "{name}") (param f32 f32) (result f32)
                local.get 0 local.get 1 f32.add nop nop)"#
        ));
    }
    for name in ["load_single", "load_alias", "load_half"] {
        wat.push_str(&format!(
            r#"
            (func (export "{name}") (param i32) (result f32)
                local.get 0 f32.load align=2 nop)"#
        ));
    }
    wat.push(')');
    let mut bytes = wat::parse_str(wat).unwrap();
    let offsets = Parser::new(0)
        .parse_all(&bytes)
        .filter_map(|payload| match payload.unwrap() {
            Payload::CodeSectionEntry(body) => Some(
                body.get_operators_reader()
                    .unwrap()
                    .into_iter_with_offsets()
                    .find_map(|op| {
                        let (op, offset) = op.unwrap();
                        matches!(op, Operator::F32Add | Operator::F32Load { .. })
                            .then_some(offset as usize)
                    })
                    .unwrap(),
            ),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [_, _, up, down, _, _, half] = offsets.as_slice() else {
        panic!("expected four additions and three loads");
    };
    // Both directed instructions lower to the exact original validation
    // bytes, f32.add followed by two nops. Only their site metadata differ.
    for (offset, code) in [(*up, 0x81), (*down, 0x95)] {
        assert_eq!(&bytes[offset..offset + 3], &[0x92, 0x01, 0x01]);
        bytes[offset..offset + 3].copy_from_slice(&[0xfc, code, 0x01]);
    }
    let half = *half;
    // The f16 load decodes to f32.load with the same memarg plus one
    // validator-only nop. The actual nop in the ordinary loads stays charged.
    assert_eq!(&bytes[half..half + 4], &[0x2a, 1, 0, 1]);
    bytes[half..half + 4].copy_from_slice(&[0xfc, 0x30, 1, 0]);
    fs::write(&input, bytes).unwrap();
    igata::generate(
        &input,
        &out,
        &igata::Options {
            debug_map: true,
            ..Default::default()
        },
    )
    .unwrap();
    let map: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(out.join("functions.json")).unwrap()).unwrap();
    assert_eq!(
        map.iter()
            .map(|entry| entry["emitted"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [0, 0, 2, 3, 4, 4, 6]
    );
    let source = fs::read_to_string(out.join("src/part0.rs")).unwrap();
    assert_eq!(source.matches(".load(0x2f,").count(), 1);
    fs::write(
        out.join("src/main.rs"),
        r#"
        use igata_guest::{Instance, Limits, Trap};

        fn main() {
            let mut guest = Instance::new((), Limits::default()).unwrap();
            let half_ulp = f32::from_bits(0x3380_0000);
            for (input, nearest, upward, downward) in [
                (0x3f80_0000, 0x3f80_0000, 0x3f80_0001, 0x3f80_0000),
                (0x3f80_0001, 0x3f80_0002, 0x3f80_0002, 0x3f80_0001),
            ] {
                let input = f32::from_bits(input);
                assert_eq!(guest.export_plain(input, half_ulp).unwrap().to_bits(), nearest);
                assert_eq!(guest.export_alias(input, half_ulp).unwrap().to_bits(), nearest);
                assert_eq!(guest.export_up(input, half_ulp).unwrap().to_bits(), upward);
                assert_eq!(guest.export_down(input, half_ulp).unwrap().to_bits(), downward);
            }

            guest.rt.memory[..4].copy_from_slice(&[0x00, 0x3c, 0x80, 0x3f]);
            assert_eq!(guest.export_load_single(0).unwrap().to_bits(), 0x3f80_3c00);
            assert_eq!(guest.export_load_alias(0).unwrap().to_bits(), 0x3f80_3c00);
            assert_eq!(guest.export_load_half(0).unwrap().to_bits(), 0x3f80_0000);

            guest.rt.memory[65534..].copy_from_slice(&[0x00, 0x80]);
            assert_eq!(guest.export_load_half(65534).unwrap().to_bits(), 0x8000_0000);
            assert_eq!(guest.export_load_single(65534), Err(Trap::MemoryOutOfBounds));
            assert_eq!(guest.export_load_alias(65534), Err(Trap::MemoryOutOfBounds));
        }
        "#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
        .arg(out.join("Cargo.toml"))
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}
