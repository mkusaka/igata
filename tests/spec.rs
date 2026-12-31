//! Run selected, pinned WebAssembly specification scripts on generated code.
use std::{collections::BTreeMap, fmt::Write, fs, path::Path, process::Command};
use wast::{
    Wast, WastArg, WastDirective, WastExecute, WastRet,
    core::{
        NanPattern as Nan, V128Const as V, V128Pattern as Pattern, WastArgCore as Arg,
        WastRetCore as Ret,
    },
    parser,
};

fn argument(value: WastArg<'_>) -> Option<u128> {
    Some(match value {
        WastArg::Core(Arg::RefNull(_)) => u64::MAX.into(),
        WastArg::Core(Arg::RefExtern(n) | Arg::RefHost(n)) => n.into(),
        WastArg::Core(Arg::I32(n)) => n as u32 as u128,
        WastArg::Core(Arg::I64(n)) => n as u64 as u128,
        WastArg::Core(Arg::F32(n)) => n.bits as u128,
        WastArg::Core(Arg::F64(n)) => n.bits as u128,
        WastArg::Core(Arg::V128(n)) => u128::from_le_bytes(n.to_le_bytes()),
        _ => return None,
    })
}

fn expected(value: WastRet<'_>) -> Option<String> {
    Some(match value {
        WastRet::Core(Ret::Either(choices)) => {
            let patterns = choices
                .into_iter()
                .map(|v| expected(WastRet::Core(v)))
                .collect::<Option<Vec<_>>>()?;
            if patterns.is_empty() {
                return None;
            }
            patterns.join("|")
        }
        WastRet::Core(Ret::V128(pattern)) => {
            let v = match pattern {
                Pattern::I8x16(x) => V::I8x16(x),
                Pattern::I16x8(x) => V::I16x8(x),
                Pattern::I32x4(x) => V::I32x4(x),
                Pattern::I64x2(x) => V::I64x2(x),
                Pattern::F32x4(x) => {
                    return Some(format!(
                        "f32:{}",
                        x.map(|n| expected(WastRet::Core(Ret::F32(n))).unwrap())
                            .join(",")
                    ));
                }
                Pattern::F64x2(x) => {
                    return Some(format!(
                        "f64:{}",
                        x.map(|n| expected(WastRet::Core(Ret::F64(n))).unwrap())
                            .join(",")
                    ));
                }
            };
            u128::from_le_bytes(v.to_le_bytes()).to_string()
        }
        WastRet::Core(Ret::RefEq) => "eqref".into(),
        WastRet::Core(Ret::RefStruct) => "struct".into(),
        WastRet::Core(Ret::RefArray) => "array".into(),
        WastRet::Core(Ret::RefI31 | Ret::RefI31Shared) => "i31".into(),
        WastRet::Core(Ret::RefNull(_)) => u64::MAX.to_string(),
        WastRet::Core(Ret::RefExtern(Some(n)) | Ret::RefHost(n)) => n.to_string(),
        WastRet::Core(Ret::RefFunc(None) | Ret::RefExtern(None) | Ret::RefAny) => "nonnull".into(),
        WastRet::Core(Ret::I32(n)) => (n as u32).to_string(),
        WastRet::Core(Ret::I64(n)) => (n as u64).to_string(),
        WastRet::Core(Ret::F32(Nan::Value(n))) => n.bits.to_string(),
        WastRet::Core(Ret::F64(Nan::Value(n))) => n.bits.to_string(),
        WastRet::Core(Ret::F32(Nan::CanonicalNan)) => "canonical32".into(),
        WastRet::Core(Ret::F64(Nan::CanonicalNan)) => "canonical64".into(),
        WastRet::Core(Ret::F32(Nan::ArithmeticNan)) => "arithmetic32".into(),
        WastRet::Core(Ret::F64(Nan::ArithmeticNan)) => "arithmetic64".into(),
        _ => return None,
    })
}

fn link_script(name: &str) -> bool {
    name.starts_with("link-")
        || matches!(name, "stack-cont" | "shared-i31")
        || matches!(
            name,
            "proposals/compact-import-section/imports-compact"
                | "proposals/compact-import-section/binary-compact-imports"
                | "proposals/custom-descriptors/ref_get_desc"
                | "proposals/custom-descriptors/struct_new_desc"
                | "proposals/custom-descriptors/exact-func-import"
        )
        || name.starts_with("proposals/custom-page-sizes/")
        || matches!(
            name,
            "data1"
                | "linking"
                | "linking1"
                | "exports"
                | "proposals/threads/exports"
                | "global"
                | "instance"
                | "data"
                | "elem"
                | "legacy/try_catch"
                | "proposals/wide-arithmetic/legacy/no_wide_arithmetic"
                | "imports"
                | "proposals/threads/imports"
                | "legacy/no_standard_eh"
                | "proposals/compact-import-section/legacy/no_compact_imports"
                | "imports4"
                | "extern"
                | "imports0"
                | "imports2"
                | "imports3"
                | "linking0"
                | "linking2"
                | "linking3"
                | "load1"
                | "memory"
                | "proposals/threads/memory"
                | "memory64"
                | "memory64-imports"
                | "memory_grow"
                | "memory_grow64"
                | "memory_size_import"
                | "store2"
                | "store1"
                | "table_copy"
                | "table_copy64"
                | "table64"
                | "table"
                | "table_grow64"
                | "table_grow"
                | "type-equivalence"
                | "type-rec"
                | "type-subtyping"
                | "tag"
                | "ref_func"
                | "table_init"
                | "table_init64"
                | "simd_linking"
        )
}

fn script(dir: &Path, name: &str, source: &str) -> (usize, usize) {
    use WastDirective::*;
    let normalized = igata::legacy_text::normalize(source).unwrap();
    let source = normalized.as_ref();
    let mut lexer = wast::lexer::Lexer::new(source);
    lexer.allow_confusing_unicode(true);
    let buf = parser::ParseBuffer::new_with_lexer(lexer).unwrap();
    let script = parser::parse::<Wast<'_>>(&buf).unwrap();
    let input = dir.join("input.wasm");
    let out = dir.join(name);
    let options = igata::Options {
        // Core 3 requires a subtype. The descriptor proposal only checks
        // that both branch types belong to the same hierarchy.
        wasm_profile: if matches!(name, "br_on_cast" | "br_on_cast_fail" | "tag") {
            "core3".into()
        } else if name.starts_with("shared-") {
            "shared-draft".into()
        } else if name.contains("legacy/") {
            "legacy-eh".into()
        } else if name.starts_with("proposals/threads/") {
            "threads-v1".into()
        } else {
            String::new()
        },
        ..Default::default()
    };
    let mut lines = String::new();
    let mut invoked = 0;
    let mut negative = 0;
    let mut unsupported = 0;
    #[cfg(feature = "components")]
    let mut providers = Vec::<(&str, Vec<u8>)>::new();
    #[cfg(feature = "components")]
    let mut current = Vec::new();
    #[cfg(feature = "components")]
    let staged = matches!(
        name,
        "new-threaded"
            | "imports4"
            | "table_grow"
            | "proposals/threads/exports"
            | "load1"
            | "store1"
            | "exports"
            | "linking"
            | "elem"
            | "linking0"
            | "linking1"
            | "linking2"
            | "linking3"
    );
    #[cfg(feature = "components")]
    let mut ids = BTreeMap::new();
    #[cfg(feature = "components")]
    let mut events = Vec::new();
    let mut current_id = None;
    #[cfg(feature = "components")]
    let mut definitions = BTreeMap::new();
    #[cfg(feature = "components")]
    if matches!(
        name,
        "global"
            | "stack-cont"
            | "proposals/threads/imports"
            | "proposals/threads/memory"
            | "linking"
            | "imports"
            | "imports2"
            | "imports4"
            | "data"
            | "data1"
            | "elem"
            | "table"
            | "table64"
            | "linking0"
            | "linking3"
    ) {
        providers.push((
            "spectest",
            wat::parse_str(
                r#"(module
            (memory (export "memory") 1 2)
            (memory (export "shared_memory") 1 2 shared)
            (table (export "table") 10 20 funcref)
            (table (export "table64") i64 10 20 funcref)
            (global (export "global_i32") i32 (i32.const 666))
            (global (export "global_i64") i64 (i64.const 666))
            (global (export "global_f32") f32 (f32.const 666.6))
            (global (export "global_f64") f64 (f64.const 666.6))
            (func (export "print"))
            (func (export "print_i32") (param i32))
            (func (export "print_i64") (param i64))
            (func (export "print_f32") (param f32))
            (func (export "print_f64") (param f64))
            (func (export "print_i32_f32") (param i32 f32))
            (func (export "print_f64_f64") (param f64 f64))
        )"#,
            )
            .unwrap(),
        ));
    }
    let mut registered = false;
    let mut registration = None;
    let mut exported = None;
    let mut imported = None;
    let mut globals = BTreeMap::new();
    for directive in script.directives {
        let line = directive.span().linecol_in(source).0 + 1;
        #[cfg(feature = "components")]
        let mut directive = directive;
        #[cfg(feature = "components")]
        if staged {
            let module = match &mut directive {
                Thread(t) => {
                    let [
                        Register {
                            name: alias,
                            module: Some(shared),
                            ..
                        },
                        Module(module),
                        Invoke(call),
                    ] = t.directives.as_mut_slice()
                    else {
                        panic!("unexpected thread body at {name}:{line}");
                    };
                    assert_eq!(Some(*shared), t.shared_module);
                    let origin: usize = ids[&Some(shared.name())];
                    assert_eq!(providers[origin].0, *alias);
                    assert!(call.module.is_none() && call.args.is_empty());
                    let i = providers.len();
                    events.push((lines.len(), i, None, "invoke".into(), line));
                    providers.push(("", module.encode().unwrap()));
                    writeln!(lines, "spawn\t{}\t{i}/{}", t.name.name(), call.name).unwrap();
                    invoked += 1;
                    continue;
                }
                Wait { thread, .. } => {
                    writeln!(lines, "wait\t{}", thread.name()).unwrap();
                    continue;
                }
                Module(module) => {
                    let id = module.name().map(|id| id.name());
                    Some((id, module.encode().unwrap(), "invoke"))
                }
                AssertTrap {
                    exec: WastExecute::Wat(m),
                    message,
                    ..
                } => {
                    negative += 1;
                    Some((None, m.encode().unwrap(), *message))
                }
                Register { name, module, .. } => {
                    let i: usize = ids[&module.map(|id| id.name())];
                    providers[i].0 = name;
                    continue;
                }
                AssertReturn {
                    exec: WastExecute::Get { module, global, .. },
                    results,
                    ..
                } => {
                    let i = ids[&module.map(|id| id.name())];
                    assert_eq!(results.len(), 1);
                    let value = results.pop().unwrap();
                    events.push((
                        lines.len(),
                        i,
                        Some(*global),
                        expected(value).unwrap(),
                        line,
                    ));
                    invoked += 1;
                    continue;
                }
                _ => None,
            };
            if let Some((id, bytes, message)) = module {
                let i = providers.len();
                if id.is_some() {
                    ids.insert(id, i);
                }
                if message == "invoke" {
                    ids.insert(None, i);
                }
                events.push((lines.len(), i, None, message.to_owned(), line));
                providers.push(("", bytes));
                continue;
            }
        }
        let case = match directive {
            Register {
                name: "test",
                module: None,
                ..
            } if name == "try_table" => {
                // Register the fixture only after checking the source guest
                // really throws its exported e0 tag on a call to test.throw.
                registration = Some(exported.expect("missing e0 export"));
                continue;
            }
            Register {
                name: "env",
                module: None,
                ..
            } if name == "i31" => {
                writeln!(
                    lines,
                    "register-global\t{}",
                    globals.get("g").expect("missing global export")
                )
                .unwrap();
                continue;
            }
            #[cfg(feature = "components")]
            Register { name: alias, .. } if link_script(name) => {
                assert!(!current.is_empty());
                providers.push((alias, current.clone()));
                continue;
            }
            #[cfg(feature = "components")]
            AssertUnlinkable { mut module, .. } if link_script(name) => {
                let bytes = module.encode().unwrap();
                wasmparser::Validator::new_with_features(wasmparser::WasmFeatures::all())
                    .validate_all(&bytes)
                    .unwrap();
                let inputs = providers
                    .iter()
                    .map(|(n, b)| (*n, b.as_slice()))
                    .collect::<Vec<_>>();
                assert!(
                    igata::component::link_core(&inputs, &bytes).is_err(),
                    "{name}:{line}: unexpectedly linked"
                );
                negative += 1;
                continue;
            }
            ModuleDefinition(mut module) => {
                let bytes = module.encode().unwrap();
                #[cfg(feature = "components")]
                definitions.insert(module.name().map(|id| id.name()), bytes.clone());
                fs::write(&input, bytes).unwrap();
                igata::compile(&input, &dir.join("definition")).unwrap();
                continue;
            }
            #[cfg(feature = "components")]
            ModuleInstance {
                instance, module, ..
            } if link_script(name) => {
                let _ = instance;
                current = definitions[&module.map(|id| id.name())].clone();
                continue;
            }
            AssertTrap {
                exec: WastExecute::Wat(mut module),
                message,
                ..
            } => {
                let bytes = module.encode().unwrap();
                #[cfg(feature = "components")]
                let bytes = if link_script(name) {
                    let inputs = providers
                        .iter()
                        .map(|(n, b)| (*n, b.as_slice()))
                        .collect::<Vec<_>>();
                    igata::component::link_core(&inputs, &bytes)
                        .unwrap_or_else(|e| panic!("{name}:{line}: {e}"))
                } else {
                    bytes
                };
                fs::write(&input, bytes).unwrap();
                let bad = dir.join("init-trap");
                igata::compile(&input, &bad).unwrap();
                execute_module(&bad, name, &format!("init:{message}"), None, None);
                negative += 1;
                continue;
            }
            AssertReturn {
                exec: WastExecute::Get { module, global, .. },
                results,
                ..
            } if module.is_none() || module.map(|id| id.name()) == current_id => {
                assert_eq!(results.len(), 1);
                let value = expected(results.into_iter().next().unwrap()).unwrap();
                let index = globals
                    .get(global)
                    .unwrap_or_else(|| panic!("{name}:{line}: unknown global {global}"));
                writeln!(lines, "get-value\t{index}\t{value}").unwrap();
                invoked += 1;
                continue;
            }
            Module(mut module) => {
                current_id = module.name().map(|id| id.name());
                if out.exists() {
                    execute_module(&out, name, &lines, imported, registration);
                    registered |= registration.take().is_some();
                    lines.clear();
                }
                let bytes = module.encode().unwrap();
                if matches!(
                    name,
                    "shared-types" | "shared-globals" | "shared-tables" | "shared-builtins"
                ) {
                    // Declaration-only scripts import even non-null references to
                    // uninhabited bottom types. Validate and lower each definition.
                    fs::write(&input, &bytes).unwrap();
                    igata::generate(&input, &dir.join("definition"), &options)
                        .unwrap_or_else(|e| panic!("{name}:{line}: {e}"));
                    continue;
                }
                #[cfg(feature = "components")]
                let bytes = if link_script(name) {
                    current = bytes;
                    let inputs = providers
                        .iter()
                        .map(|(n, b)| (*n, b.as_slice()))
                        .collect::<Vec<_>>();
                    igata::component::link_core(&inputs, &current)
                        .unwrap_or_else(|e| panic!("{name}:{line}: {e}"))
                } else {
                    bytes
                };
                if name.starts_with("custom/")
                    || name.starts_with("proposals/extended-name-section/")
                {
                    igata::validate_metadata(&bytes)
                        .unwrap_or_else(|e| panic!("{name}:{line}: {e}"));
                }
                let (tag_export, tag_import) = fixture_bindings(&bytes, &mut globals);
                exported = tag_export;
                imported = registered.then_some(tag_import.unwrap_or(u32::MAX));
                fs::write(&input, bytes).unwrap();
                let mut linked = igata::Options::default();
                if !link_script(name) {
                    linked.wasm_profile.clone_from(&options.wasm_profile);
                }
                igata::generate(&input, &out, &linked)
                    .unwrap_or_else(|err| panic!("{name}:{line}: {err}"));
                continue;
            }
            AssertMalformedCustom { mut module, .. } | AssertInvalidCustom { mut module, .. } => {
                if let Ok(bytes) = module.encode() {
                    assert!(
                        igata::validate_metadata(&bytes).is_err(),
                        "{name}:{line} accepted invalid custom annotation"
                    );
                }
                negative += 1;
                continue;
            }
            AssertInvalid { mut module, .. } | AssertMalformed { mut module, .. } => {
                if let wast::QuoteWat::QuoteModule(_, fragments) = &module {
                    let quoted = fragments
                        .iter()
                        .map(|(_, b)| *b)
                        .collect::<Vec<_>>()
                        .join(&b' ');
                    if let Ok(text) = std::str::from_utf8(&quoted)
                        && igata::legacy_text::normalize(text).is_err()
                    {
                        negative += 1;
                        continue;
                    }
                }
                if let Ok(bytes) = module.encode() {
                    fs::write(&input, bytes).unwrap();
                    assert!(
                        igata::generate(&input, &dir.join("invalid"), &options).is_err(),
                        "{name}:{line} accepted invalid input"
                    );
                }
                negative += 1;
                continue;
            }
            AssertReturn {
                exec: WastExecute::Invoke(call),
                results,
                ..
            } => {
                let values = results
                    .into_iter()
                    .map(expected)
                    .collect::<Option<Vec<_>>>();
                values.map(|v| (call, v.join(" ")))
            }
            AssertSuspension {
                exec: WastExecute::Invoke(call),
                ..
            } => Some((call, "suspension".to_string())),
            AssertException {
                exec: WastExecute::Invoke(call),
                ..
            } => Some((call, "exception".to_string())),
            Invoke(call) => Some((call, "invoke".to_string())),
            AssertExhaustion { call, message, .. } => Some((call, message.into())),
            AssertTrap {
                exec: WastExecute::Invoke(call),
                message,
                ..
            } => Some((call, message.into())),
            _ => None,
        };
        let Some((call, result)) = case else {
            unsupported += 1;
            continue;
        };
        let args = call
            .args
            .into_iter()
            .map(argument)
            .collect::<Option<Vec<_>>>();
        let Some(args) = args else {
            unsupported += 1;
            continue;
        };
        let args = args
            .iter()
            .map(u128::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        invoked += 1;
        let export = match call.module.map(|id| id.name()) {
            Some(provider) if Some(provider) != current_id => format!("{provider}/{}", call.name),
            _ => call.name.to_owned(),
        };
        #[cfg(feature = "components")]
        let export = if staged {
            let i = ids[&call.module.map(|id| id.name())];
            format!("{i}/{}", call.name)
        } else {
            export
        };
        let export = export
            .as_bytes()
            .iter()
            .fold(String::from("call:"), |mut out, byte| {
                write!(out, "{byte:02x}").unwrap();
                out
            });
        writeln!(lines, "{export}\t{args}\t{result}\t{name}:{line}").unwrap();
    }
    #[cfg(feature = "components")]
    if staged {
        let inputs = providers
            .iter()
            .map(|(n, b)| (*n, b.as_slice()))
            .collect::<Vec<_>>();
        let store = igata::component::link_core_store(&inputs).unwrap();
        let mut all = String::new();
        let mut pos = 0;
        for (at, index, global, expected, line) in events {
            all.push_str(&lines[pos..at]);
            pos = at;
            if let Some(global) = global {
                let id = store.globals[&(index, global.to_owned())];
                writeln!(all, "get-value\t{id}\t{expected}").unwrap();
            } else if let Some(init) = &store.initializers[index] {
                writeln!(all, "start:{init}\t\t{expected}\t{name}:{line}").unwrap();
            } else {
                assert_eq!(expected, "invoke");
            }
        }
        all.push_str(&lines[pos..]);
        lines = all;
        fs::write(&input, store.module).unwrap();
        igata::compile(&input, &out).unwrap();
    }
    println!(
        "{name}: {invoked} invocations, {negative} negative cases, {unsupported} unsupported directives"
    );
    assert_eq!(
        unsupported, 0,
        "new unsupported directives in pinned scripts"
    );
    // Validation-only suites can finish without producing a guest.
    assert!(
        invoked + negative > 0 || out.exists(),
        "empty script {name}"
    );
    if out.exists() {
        execute_module(&out, name, &lines, imported, registration);
    } else {
        assert_eq!(invoked, 0, "invocation without a module in {name}");
    }
    (invoked, negative)
}

// This fixture models a single stateless no-argument throwing import.
// Resolve its identity from each guest's own tag namespace.
fn fixture_bindings(
    bytes: &[u8],
    globals: &mut BTreeMap<String, u32>,
) -> (Option<u32>, Option<u32>) {
    // Negative directives reuse the input file without replacing the active guest.
    globals.clear();
    use wasmparser::{ExternalKind, Parser, Payload, TypeRef};
    let mut index = 0;
    let mut imported = None;
    let mut exported = None;
    for section in Parser::new(0).parse_all(bytes) {
        match section.unwrap() {
            Payload::ImportSection(imports) => {
                for import in imports.into_imports() {
                    let i = import.unwrap();
                    if let TypeRef::Tag(_) = i.ty {
                        if i.module == "test" && i.name == "e0" {
                            imported.get_or_insert(index);
                        }
                        index += 1;
                    }
                }
            }
            Payload::ExportSection(exports) => {
                for export in exports {
                    let e = export.unwrap();
                    if e.kind == ExternalKind::Global {
                        globals.insert(e.name.to_owned(), e.index);
                    }
                    if e.kind == ExternalKind::Tag && e.name == "e0" {
                        exported = Some(e.index);
                    }
                }
            }
            _ => {}
        }
    }
    (exported, imported)
}

fn execute_module(
    out: &Path,
    name: &str,
    lines: &str,
    imported: Option<u32>,
    registration: Option<u32>,
) {
    fs::write(out.join("cases.txt"), lines).unwrap();
    fs::write(out.join("src/main.rs"), include_str!("fixtures/spec.in")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "-j1", "--quiet", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", out.join("target"))
            // Each generated crate is built exactly once.
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_PROFILE_DEV_DEBUG", "0")
            .env("IGATA_G_FILE", out.with_extension("global"))
            .env("IGATA_SPEC_CASE", name)
            .env(
                "IGATA_TAG_IMPORT",
                imported.map(|n| n.to_string()).unwrap_or_default()
            )
            .env(
                "IGATA_TAG_EXPORT",
                registration.map(|n| n.to_string()).unwrap_or_default()
            )
            .status()
            .unwrap()
            .success(),
        "{name} failed"
    );
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn mixed_reference_results() {
    let dir = std::env::temp_dir().join(format!("igata-spec-mixed-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let source = r#"
        (module $active
          (type $s (struct))
          (global $n (export "n") (mut i32) (i32.const 42))
          (global $lanes (export "lanes") (mut v128) (v128.const i64x2 7 -2))
          (func (export "update")
            v128.const i64x2 13 -3 global.set $lanes
            i32.const 23 global.set $n)
          (func (export "mixed") (result i32 i31ref structref)
            i32.const 7
            i32.const 3 ref.i31
            struct.new $s))
        (assert_invalid (module (func (result i32))) "type mismatch")
        (assert_return (get $active "n") (i32.const 42))
        (assert_return (get "lanes") (v128.const i64x2 7 -2))
        (assert_return (invoke "update"))
        (assert_return (get "n") (i32.const 23))
        (assert_return (get "lanes") (v128.const i64x2 13 -3))
        (assert_return (invoke "mixed") (i32.const 7) (ref.i31) (ref.struct))
    "#;
    assert_eq!(script(&dir, "mixed", source), (6, 1));
    fs::remove_dir_all(dir).unwrap();
}

const SPEC_NAMES: &str = include_str!("fixtures/spec-files.txt");
const PINNED_TOTALS: (usize, usize, usize) = (328, 60_160, 6_369);

#[test]
fn pinned_spec_manifest() {
    let mut names = std::collections::BTreeSet::new();
    for name in SPEC_NAMES.lines() {
        assert!(!name.is_empty() && name.trim() == name);
        assert!(names.insert(name), "duplicate spec script: {name}");
    }
    assert_eq!(names.len(), PINNED_TOTALS.0);
}

#[test]
#[ignore = "requires pinned upstream fixtures via scripts/spec.sh"]
fn upstream_spec() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("igata-spec-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let fixtures = std::env::var("IGATA_SPEC_DIR").expect("run scripts/spec.sh");
    let prefix = std::env::var("IGATA_SPEC_PREFIX").unwrap_or_default();
    let names = SPEC_NAMES
        .lines()
        .filter(|s| s.starts_with(&prefix))
        .collect::<Vec<_>>();
    let count = names.len();
    assert!(count > 0, "no matching spec scripts");
    let queue = std::sync::Mutex::new(names.into_iter());
    let run = || {
        let mut totals = (0, 0);
        loop {
            let Some(name) = queue.lock().unwrap().next() else {
                return totals;
            };
            let source =
                fs::read_to_string(Path::new(&fixtures).join(format!("{name}.wast"))).unwrap();
            let work = dir.join(name);
            fs::create_dir_all(&work).unwrap();
            let (invoked, negative) = script(&work, name, &source);
            totals.0 += invoked;
            totals.1 += negative;
            fs::remove_dir_all(work).unwrap();
        }
    };
    let (invocations, negatives) = std::thread::scope(|scope| {
        let workers = (0..count.min(4))
            .map(|_| scope.spawn(run))
            .collect::<Vec<_>>();
        workers.into_iter().fold((0, 0), |(a, b), worker| {
            let (c, d) = worker.join().unwrap();
            (a + c, b + d)
        })
    });
    fs::remove_dir_all(dir).unwrap();
    if prefix.is_empty() && std::env::var("IGATA_CHECK_SPEC_TOTALS").as_deref() == Ok("1") {
        let (scripts, min_invocations, min_negatives) = PINNED_TOTALS;
        assert_eq!(count, scripts);
        assert!(
            invocations >= min_invocations && negatives >= min_negatives,
            "coverage fell to {invocations} invocations and {negatives} negative cases"
        );
    }
    println!("Passed {count} scripts, {invocations} invocations and {negatives} negative cases");
}
