//! A local SQL engine using the translated GoogleSQL analyzer and a Rust row executor.
use igata_guest::{Host, Instance, Limits, Trap, wasi::Wasi};

mod googlesql_execute;
#[cfg(feature = "opendp")]
pub use googlesql_execute::OpenDpCount;
pub use googlesql_execute::{
    CivilDate, CivilDateTime, Contribution, Database, Float64, Json, KeyInput, KeyProvider,
    Numeric, Parameter, PrivacyCall, PrivacyMode, PrivacyProvider, PrivacyRequest, Query,
    ResultSet, SqlInterval, SqlRange, SqlTimestamp, SqlUuid, Table, TimeOfDay, Type, Value, base64,
    from_base64,
};
type ResultOf<T> = Result<T, String>;
type Vm = Instance<SqlHost>;

// The builtin registry logs during initialization. The pinned C++ runtime
// passes a wasm32 string_view to Abseil before it initializes logging.
struct SqlHost {
    wasi: Wasi,
    diagnostics: Vec<u8>,
}

impl Host for SqlHost {
    fn validate_import(
        &self,
        module: &str,
        name: &str,
        params: &[&str],
        results: &[&str],
    ) -> Result<(), Trap> {
        self.wasi.validate_import(module, name, params, results)
    }

    fn call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        memory: &mut [u8],
    ) -> Result<Vec<u64>, Trap> {
        if module != "env" {
            return self.wasi.call(module, name, args, memory);
        }
        let suffix = name
            .strip_prefix("_ZN4absl12lts_2026081712log_internal")
            .ok_or(Trap::UnknownImport)?;
        match (suffix, args) {
            // No initialized process logger or custom timezone.
            ("13IsInitializedEv" | "8TimeZoneEv", []) => Ok(vec![0]),
            (
                "13WriteToStderrENSt3__217basic_string_viewIcNS2_11char_traitsIcEEEENS0_11LogSeverityE",
                &[view, _],
            ) => {
                let view = memory
                    .get(view as u32 as usize..)
                    .and_then(|b| b.first_chunk::<8>())
                    .ok_or(Trap::MemoryOutOfBounds)?;
                let ptr = u32::from_le_bytes(view[..4].try_into().unwrap()) as usize;
                let len = u32::from_le_bytes(view[4..].try_into().unwrap()) as usize;
                let msg = memory
                    .get(ptr..)
                    .and_then(|b| b.get(..len))
                    .ok_or(Trap::MemoryOutOfBounds)?;
                if len > 65536 - self.diagnostics.len() {
                    return Err(Trap::ResourceLimitExceeded);
                }
                self.diagnostics.extend_from_slice(msg);
                Ok(vec![])
            }
            _ => Err(Trap::UnknownImport),
        }
    }
}

fn invoke(vm: &mut Vm, method: &str, bytes: &[u8]) -> ResultOf<Vec<u8>> {
    let length = i32::try_from(bytes.len()).map_err(|_| "message too long")?;
    let ptr = if length == 0 {
        0
    } else {
        let p = vm.export_wasm_alloc(length).map_err(|e| e.to_string())?;
        if p == 0 {
            return Err("guest allocation failed".into());
        }
        let start = p as u32 as usize;
        vm.rt
            .memory
            .get_mut(start..)
            .and_then(|m| m.get_mut(..bytes.len()))
            .ok_or("invalid input buffer")?
            .copy_from_slice(bytes);
        p
    };
    let response = vm.invoke(method, &[ptr as u32 as u64, length as u64]);
    if ptr != 0 {
        vm.export_wasm_free(ptr).map_err(|e| e.to_string())?;
    }
    let packed = response.map_err(|e| format!("{method}: {e}"))?[0];
    let result = (packed >> 32) as usize;
    let len = packed as u32 as usize;
    let bytes = vm
        .rt
        .memory
        .get(result..)
        .and_then(|m| m.get(..len))
        .ok_or("invalid output buffer")?
        .to_vec();
    if result != 0 {
        vm.export_wasm_free(result as i32)
            .map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}

fn encode(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut data = vec![tag];
    let mut n = payload.len();
    while n >= 128 {
        data.push((n as u8) | 128);
        n >>= 7;
    }
    data.push(n as u8);
    data.extend_from_slice(payload);
    data
}

fn take_field(tag: u8, data: &[u8]) -> ResultOf<(&[u8], &[u8])> {
    if data.first() != Some(&tag) {
        return Err(format!("expected protobuf tag {tag}"));
    }
    let mut n = 0usize;
    for (i, &b) in data[1..].iter().take(5).enumerate() {
        n |= usize::from(b & 127) << (7 * i);
        if b < 128 {
            return data[2 + i..]
                .split_at_checked(n)
                .ok_or_else(|| "truncated protobuf field".into());
        }
    }
    Err("invalid protobuf length".into())
}

fn instance() -> ResultOf<Vm> {
    let mut host = Wasi::builder().env("TZDIR", "/tz");
    for (name, record) in googlesql_execute::temporal::zones() {
        host = host
            .mount_readonly(&format!("tz/{name}"), record.to_vec())
            .map_err(|_| "cannot mount timezone")?;
    }
    let host = host
        .clock(|_| Some(1_000_000_000))
        .random(|buf| {
            buf.fill(1);
            true
        })
        .build();
    let mut vm = Instance::new(
        SqlHost {
            wasi: host,
            diagnostics: Vec::new(),
        },
        Limits {
            max_pages: 2048,
            max_call_depth: 4096,
            fuel: 20_000_000_000,
            ..Limits::default()
        },
    )
    .map_err(|e| e.to_string())?;
    vm.export__initialize().map_err(|e| e.to_string())?;
    if vm.export_wasm_init().map_err(|e| e.to_string())? != 0 {
        return Err("GoogleSQL initialization failed".into());
    }
    Ok(vm)
}

#[cfg(test)]
fn field(tag: u8, data: &[u8]) -> &[u8] {
    take_field(tag, data).unwrap().0
}

#[cfg(test)]
fn call(vm: &mut Vm, method: &str, data: &[u8]) -> Vec<u8> {
    invoke(vm, method, data).unwrap()
}

#[test]
fn parse_format_and_recover() {
    let mut vm = instance().unwrap();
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
#[ignore = "opt-in parser timing experiment"]
fn time_raw_parser() {
    use std::time::Instant;

    const COLD_SAMPLES: usize = 101;
    const STEADY_SAMPLES: usize = 201;
    const SQL: [&str; 3] = [
        "select 1",
        "select a,b from t where a=42",
        "select count(*) from t group by a",
    ];

    fn with_parser_options(
        vm: &mut Vm,
        run: impl FnOnce(&mut Vm, &[u8]) -> ResultOf<()>,
    ) -> ResultOf<()> {
        let options = invoke(vm, "w_765_0", &[])?;
        let result = run(vm, &options);
        let release = invoke(vm, "w_765_16", &encode(10, &options));
        result?;
        if !release?.is_empty() {
            return Err("unexpected ParserOptions release response".into());
        }
        Ok(())
    }

    fn validate_and_release(vm: &mut Vm, response: &[u8]) -> ResultOf<()> {
        let (output, _) = take_field(18, response).map_err(|err| {
            if let Ok((message, _)) = take_field(122, response) {
                format!("parse failed: {}", String::from_utf8_lossy(message))
            } else {
                err
            }
        })?;
        let output = encode(10, output);
        let kind = (|| {
            let statement = invoke(vm, "w_766_6", &output)?;
            let ast = encode(10, take_field(10, &statement)?.0);
            invoke(vm, "w_380_31", &ast)
        })();
        let release = invoke(vm, "w_766_9", &output);
        if kind? != [8, 2] {
            return Err("expected AST_QUERY_STATEMENT".into());
        }
        if !release?.is_empty() {
            return Err("unexpected ParserOutput release response".into());
        }
        Ok(())
    }

    fn report(phase: &str, samples: &mut [u128]) {
        samples.sort_unstable();
        let percentile = |p: usize| samples[(p * samples.len()).div_ceil(100) - 1];
        println!(
            "raw_parser {phase} samples {} p50_ns {} p95_ns {} p99_ns {}",
            samples.len(),
            percentile(50),
            percentile(95),
            percentile(99),
        );
    }

    let mut initialization = Vec::with_capacity(COLD_SAMPLES);
    let mut first_parse = Vec::with_capacity(COLD_SAMPLES);
    for i in 0..COLD_SAMPLES {
        let sql = SQL[i % SQL.len()];
        let start = Instant::now();
        let mut vm = instance().unwrap();
        initialization.push(start.elapsed().as_nanos());
        with_parser_options(&mut vm, |vm, options| {
            let mut request = encode(10, sql.as_bytes());
            request.extend(encode(18, options));
            let response = invoke(vm, "w_0_11", &request)?;
            first_parse.push(start.elapsed().as_nanos());
            validate_and_release(vm, &response)
        })
        .unwrap();
    }

    let mut vm = instance().unwrap();
    let mut steady_parse = Vec::with_capacity(STEADY_SAMPLES);
    let mut throughput = 0.0;
    let mut steady_fuel = (0, 0);
    with_parser_options(&mut vm, |vm, options| {
        let requests = SQL.map(|sql| {
            let mut request = encode(10, sql.as_bytes());
            request.extend(encode(18, options));
            request
        });
        for request in &requests {
            let response = invoke(vm, "w_0_11", request)?;
            validate_and_release(vm, &response)?;
        }
        let fuel_before = vm.rt.limits.fuel;
        let batch_start = Instant::now();
        for i in 0..STEADY_SAMPLES {
            let request = &requests[i % requests.len()];
            let start = Instant::now();
            let response = invoke(vm, "w_0_11", request)?;
            steady_parse.push(start.elapsed().as_nanos());
            validate_and_release(vm, &response)?;
        }
        let seconds = batch_start.elapsed().as_secs_f64();
        steady_fuel = (fuel_before, vm.rt.limits.fuel);
        assert!(seconds > 0.0);
        throughput = STEADY_SAMPLES as f64 / seconds;
        Ok(())
    })
    .unwrap();

    report("initialization", &mut initialization);
    report("first_parse", &mut first_parse);
    report("steady_parse", &mut steady_parse);
    println!("raw_parser steady_throughput parses_per_s {throughput:.3}");
    println!(
        "raw_parser steady_fuel before {} after {}",
        steady_fuel.0, steady_fuel.1
    );
}

#[test]
fn analyze_literals_and_reject_unknown_table() {
    let mut vm = instance().unwrap();
    let options = call(&mut vm, "w_611_0", &[]);
    let factory = call(&mut vm, "w_1561_0", &[]);
    let mut request = encode(10, b"catalog");
    request.extend(encode(18, &factory));
    let catalog = call(&mut vm, "w_1482_0", &request);
    for handle in [&options, &factory, &catalog] {
        assert_eq!(handle[0], 8);
        assert!(handle[1..].iter().any(|b| b & 127 != 0));
    }
    let request = |sql: &str| {
        let mut request = encode(10, sql.as_bytes());
        request.extend(encode(18, &options));
        request.extend(encode(26, &catalog));
        request.extend(encode(34, &factory));
        request
    };
    let missing = "select * from unknown_table";
    for sql in ["select 1", missing, "select 123 as answer", "select 'ok'"] {
        let analyzed = call(&mut vm, "w_0_2", &request(sql));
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
    // AnalyzeExpression can fold a cast into a typed ResolvedLiteral.
    // Read the Value while the AnalyzerOutput still owns the expression.
    enum Expected<'a> {
        Literal(u8, &'a str, &'a [u8]),
        NullInt64,
        DeferredCast,
        Error(&'a [u8]),
    }
    use Expected::*;
    for (sql, expected) in [
        ("CAST('42' AS INT64)", Literal(3, "w_1570_137", &[8, 42])),
        ("SAFE_CAST('oops' AS INT64)", NullInt64),
        ("CAST('oops' AS INT64)", DeferredCast),
        ("DATE '2025-02-29'", Error(b"Invalid DATE literal [at 1:1]")),
        // 19,782 days since the epoch, encoded as a protobuf varint.
        (
            "CAST('2024-02-29' AS DATE)",
            Literal(11, "w_1570_121", &[8, 0xc6, 0x9a, 1]),
        ),
        (
            "CAST(42 AS STRING)",
            Literal(9, "w_1570_155", b"\x0a\x0242"),
        ),
        ("CAST('true' AS BOOL)", Literal(6, "w_1570_118", &[8, 1])),
        ("CAST('false' AS BOOL)", Literal(6, "w_1570_118", &[])),
    ] {
        let result = call(&mut vm, "w_0_0", &request(sql));
        if let Error(message) = expected {
            assert_eq!(field(122, &result), message, "{sql}");
            continue;
        }
        let output = encode(10, field(18, &result));
        let expr = call(&mut vm, "w_615_7", &output);
        let resolved = encode(10, field(10, &expr));
        let kind = call(&mut vm, "w_1293_23", &resolved);
        if matches!(expected, DeferredCast) {
            assert_eq!(kind, [8, 12], "{sql}");
        } else {
            assert_eq!(kind, [8, 4], "{sql}");
            let literal = call(&mut vm, "w_1247_17", &resolved);
            let value = encode(10, field(10, &literal));
            let ty = call(&mut vm, "w_1570_158", &value);
            let is_null = call(&mut vm, "w_1570_140", &value);
            if let Literal(type_id, getter, bytes) = expected {
                assert_eq!(ty, [8, type_id], "{sql}");
                assert!(is_null.is_empty(), "{sql}");
                assert_eq!(call(&mut vm, getter, &value), bytes, "{sql}");
            } else {
                assert_eq!(ty, [8, 3], "{sql}");
                assert_eq!(is_null, [8, 1], "{sql}");
            }
        }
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
