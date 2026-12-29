//! The small-message subset of the pinned wasmify ABI needed for these fixed queries.
use igata_guest::{Instance, Limits, wasi::Wasi};

type Vm = Instance<Wasi>;

fn call(vm: &mut Vm, method: &str, bytes: &[u8]) -> Vec<u8> {
    let length = i32::try_from(bytes.len()).unwrap();
    let ptr = if length == 0 {
        0
    } else {
        let p = vm.export_wasm_alloc(length).unwrap();
        assert_ne!(p, 0);
        let start = p as u32 as usize;
        vm.rt.memory[start..start + bytes.len()].copy_from_slice(bytes);
        p
    };
    let packed = vm
        .invoke(method, &[ptr as u32 as u64, length as u64])
        .unwrap()[0];
    let result = (packed >> 32) as usize;
    let len = packed as u32 as usize;
    let out = if len == 0 {
        Vec::new()
    } else {
        assert_ne!(result, 0);
        let value = vm.rt.memory[result..result + len].to_vec();
        vm.export_wasm_free(result as i32).unwrap();
        value
    };
    if ptr != 0 {
        vm.export_wasm_free(ptr).unwrap();
    }
    out
}

// All tested messages fit in a single-byte protobuf length.
fn encode(tag: u8, payload: &[u8]) -> Vec<u8> {
    assert!(payload.len() < 128);
    let mut data = vec![tag, payload.len() as u8];
    data.extend_from_slice(payload);
    data
}

fn field(tag: u8, data: &[u8]) -> &[u8] {
    assert_eq!(data[0], tag, "unexpected response {data:?}");
    assert!(data[1] < 128);
    &data[2..2 + usize::from(data[1])]
}

fn instance() -> Vm {
    let host = Wasi::builder()
        .env("TZDIR", "/tz")
        .mount_readonly(
            "tz/America/Los_Angeles",
            include_bytes!("Los_Angeles").to_vec(),
        )
        .unwrap()
        .clock(|_| Some(1_000_000_000))
        .random(|buf| {
            buf.fill(1);
            true
        })
        .build();
    let mut vm = Instance::new(
        host,
        Limits {
            max_pages: 2048,
            max_call_depth: 4096,
            fuel: 20_000_000_000,
            ..Limits::default()
        },
    )
    .unwrap();
    vm.export__initialize().unwrap();
    assert_eq!(vm.export_wasm_init().unwrap(), 0);
    vm
}

#[test]
fn parse_format_and_recover() {
    let mut vm = instance();
    let options = call(&mut vm, "w_765_0", &[]);
    assert_eq!(options[0], 8);
    assert!(options[1..].iter().any(|b| b & 127 != 0));
    for (sql, formatted) in [
        ("select 1", Some("SELECT\n  1;")),
        (
            "select a,b from t where a=42",
            Some("SELECT\n  a,\n  b\nFROM\n  t\nWHERE\n  a = 42;"),
        ),
        ("select from", None),
        (
            "select count(*) from t group by a",
            Some("SELECT\n  count(*)\nFROM\n  t\nGROUP BY a;"),
        ),
    ] {
        let mut request = encode(10, sql.as_bytes());
        let pretty = call(&mut vm, "w_0_5", &request);
        request.extend_from_slice(&encode(18, &options));
        let result = call(&mut vm, "w_0_11", &request);
        if let Some(expected) = formatted {
            assert_eq!(field(18, &pretty), expected.as_bytes());
            let output = encode(10, field(18, &result));
            let statement = call(&mut vm, "w_766_6", &output);
            let ast = encode(10, field(10, &statement));
            // AST_QUERY_STATEMENT, before releasing its owning ParserOutput.
            assert_eq!(call(&mut vm, "w_380_31", &ast), [8, 2]);
            assert!(call(&mut vm, "w_766_9", &output).is_empty());
        } else {
            for response in [&pretty, &result] {
                assert!(
                    field(122, response)
                        .starts_with(b"Syntax error: SELECT list must not be empty")
                );
            }
        }
    }
    assert!(call(&mut vm, "w_765_16", &encode(10, &options)).is_empty());
}

#[test]
fn analyze_literals_and_reject_unknown_table() {
    let mut vm = instance();
    let options = call(&mut vm, "w_611_0", &[]);
    let factory = call(&mut vm, "w_1561_0", &[]);
    let mut request = encode(10, b"catalog");
    request.extend(encode(18, &factory));
    let catalog = call(&mut vm, "w_1482_0", &request);
    for handle in [&options, &factory, &catalog] {
        assert_eq!(handle[0], 8);
        assert!(handle[1..].iter().any(|b| b & 127 != 0));
    }
    let missing = "select * from unknown_table";
    for sql in ["select 1", missing, "select 123 as answer", "select 'ok'"] {
        let mut request = encode(10, sql.as_bytes());
        request.extend(encode(18, &options));
        request.extend(encode(26, &catalog));
        request.extend(encode(34, &factory));
        let analyzed = call(&mut vm, "w_0_2", &request);
        if sql == missing {
            assert_eq!(
                field(122, &analyzed),
                b"Table not found: unknown_table [at 1:15]"
            );
            continue;
        }
        let output = encode(10, field(18, &analyzed));
        let statement = call(&mut vm, "w_615_9", &output);
        let resolved = encode(10, field(10, &statement));
        // ResolvedQueryStmt from the analyzer, independent of the parser AST kind.
        assert_eq!(call(&mut vm, "w_1293_23", &resolved), [8, 39]);
        assert!(call(&mut vm, "w_615_12", &output).is_empty());
    }
    for (release, handle) in [
        ("w_1482_129", catalog),
        ("w_1561_69", factory),
        ("w_611_87", options),
    ] {
        assert!(call(&mut vm, release, &encode(10, &handle)).is_empty());
    }
}
