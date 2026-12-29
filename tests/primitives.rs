use igata::{Host, Trap, strings::StringHost};
use std::{fs, process::Command};

#[test]
fn value_identity_and_arena_bounds() {
    let mut host = StringHost::new((), 3);
    let n = host.insert_number(-0.0).unwrap();
    let b = host.insert_bigint(55).unwrap();
    let s = host.symbol().unwrap();
    assert_eq!(host.number(n).unwrap().to_bits(), (-0.0f64).to_bits());
    assert_eq!(host.insert_number(-0.0), Ok(n));
    assert_eq!(host.insert_bigint(55), Ok(b));
    assert_eq!(host.bigint_key(b), Ok(55));
    assert_eq!(host.bigint_key(n), Err(Trap::InvalidReference));
    assert_eq!(host.insert_number(0.0), Ok(igata::gc::i31(0)));
    assert_eq!(host.symbol(), Err(Trap::ResourceLimitExceeded));
    assert_eq!(host.insert_number(1.25), Err(Trap::ResourceLimitExceeded));
    assert_eq!(host.insert(""), Err(Trap::ResourceLimitExceeded));
    let mut other = host.clone();
    assert_eq!(
        other.call("wasm:js-symbol", "equals", &[s, s], &mut []),
        Ok(vec![1])
    );
    for (m, n, p, r) in [
        ("number", "fromF64", "i64", "(ref extern)"),
        ("number", "toF64", "externref", "i64"),
        ("boolean", "cast", "externref", "externref"),
        ("undefined", "test", "(ref extern)", "i32"),
        ("bigint", "fromI64", "i64", "(ref extern)"),
        ("symbol", "equals", "externref", "i32"),
        ("string", "fromI64", "i32", "(ref extern)"),
    ] {
        assert_eq!(
            host.validate_import(&format!("wasm:js-{m}"), n, &[p], &[r]),
            Err(Trap::InvalidArguments)
        );
    }
}

#[test]
fn generated_primitives_match_javascript() {
    let dir = std::env::temp_dir().join(format!("igata-primitives-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let out = dir.join("out");
    igata::generate(
        "tests/guests/primitives.wat".as_ref(),
        &out,
        &igata::Options {
            split: 1,
            split_crates: 2,
            ..Default::default()
        },
    )
    .unwrap();
    fs::copy("tests/fixtures/primitives.in", out.join("src/main.rs")).unwrap();
    let expected = dir.join("expected");
    assert!(
        Command::new("node")
            .arg("tests/fixtures/primitives.js")
            .stdout(fs::File::create(&expected).unwrap())
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(out.join("Cargo.toml"))
            .stdin(fs::File::open(expected).unwrap())
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}
