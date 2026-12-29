//! Run selected, pinned WebAssembly specification scripts on generated code.
use std::{fmt::Write, fs, path::Path, process::Command};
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
        WastArg::Core(Arg::RefExtern(n)) => n.into(),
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
        WastRet::Core(Ret::RefNull(_)) => u64::MAX.to_string(),
        WastRet::Core(Ret::RefExtern(Some(n))) => n.to_string(),
        WastRet::Core(Ret::RefFunc(None) | Ret::RefExtern(None)) => "nonnull".into(),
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

fn script(dir: &Path, name: &str, source: &str) {
    use WastDirective::*;
    let buf = parser::ParseBuffer::new(source).unwrap();
    let script = parser::parse::<Wast<'_>>(&buf).unwrap();
    let input = dir.join("input.wasm");
    let out = dir.join(name);
    let mut lines = String::new();
    let mut invoked = 0;
    let mut negative = 0;
    let mut unsupported = 0;
    for directive in script.directives {
        let line = directive.span().linecol_in(source).0 + 1;
        let case = match directive {
            Module(mut module) => {
                if out.exists() {
                    execute_module(&out, name, &lines);
                    lines.clear();
                }
                fs::write(&input, module.encode().unwrap()).unwrap();
                igata::compile(&input, &out).unwrap_or_else(|err| panic!("{name}:{line}: {err}"));
                continue;
            }
            AssertInvalid { mut module, .. } | AssertMalformed { mut module, .. } => {
                if let Ok(bytes) = module.encode() {
                    fs::write(&input, bytes).unwrap();
                    assert!(
                        igata::compile(&input, &dir.join("invalid")).is_err(),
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
        let Some(args) = args.filter(|_| call.module.is_none()) else {
            unsupported += 1;
            continue;
        };
        let args = args
            .iter()
            .map(u128::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        invoked += 1;
        writeln!(lines, "{}\t{args}\t{result}\t{name}:{line}", call.name).unwrap();
    }
    println!(
        "{name}: {invoked} invocations, {negative} negative cases, {unsupported} unsupported directives"
    );
    assert_eq!(
        unsupported, 0,
        "new unsupported directives in pinned scripts"
    );
    assert!(invoked > 0);
    execute_module(&out, name, &lines);
}

fn execute_module(out: &Path, name: &str, lines: &str) {
    fs::write(out.join("cases.txt"), lines).unwrap();
    fs::write(out.join("src/main.rs"), include_str!("fixtures/spec.in")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "-j1", "--quiet", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", out.join("target"))
            .status()
            .unwrap()
            .success(),
        "{name} failed"
    );
    fs::remove_dir_all(out).unwrap();
}

#[test]
#[ignore = "requires pinned upstream fixtures via scripts/spec.sh"]
fn upstream_spec() {
    let dir = std::env::temp_dir().join(format!("igata-spec-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let fixtures = std::env::var("IGATA_SPEC_DIR").expect("run scripts/spec.sh");
    let prefix = std::env::var("IGATA_SPEC_PREFIX").unwrap_or_default();
    let mut count = 0;
    for name in include_str!("fixtures/spec-files.txt")
        .lines()
        .filter(|s| s.starts_with(&prefix))
    {
        count += 1;
        let source = fs::read_to_string(Path::new(&fixtures).join(format!("{name}.wast"))).unwrap();
        script(&dir, name, &source);
    }
    assert!(count > 0, "no matching spec scripts");
    fs::remove_dir_all(dir).unwrap();
}
