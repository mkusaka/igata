use igata::{Host, Trap, strings::StringHost};
use std::{fs, process::Command};

#[test]
fn arena_bounds_are_per_instance_and_duplicate_strings_are_free() {
    let mut host = StringHost::new((), 4);
    let a = host.insert("a").unwrap();
    let mut copy = host.clone();
    assert_eq!(host.insert_utf16(&[97]), Ok(a));
    host.insert("b").unwrap();
    assert_eq!(host.insert("x"), Err(Trap::ResourceLimitExceeded));
    let c = copy.insert("c").unwrap();
    assert_eq!(copy.get(c), Ok(&[99][..]));
    assert_eq!(copy.get(igata::gc::i31(1)), Err(Trap::InvalidReference));
    assert_eq!(copy.get(u64::MAX), Err(Trap::NullReference));
    assert_eq!(
        copy.call("env", "missing", &[], &mut []),
        Err(Trap::UnknownImport)
    );
}

#[test]
fn invalid_builtin_signatures_are_rejected_before_instantiation() {
    let host = StringHost::default();
    for (name, args, result) in [
        ("length", &["i64"][..], "i32"),
        ("length", &["externref"][..], "i64"),
        (
            "fromCharCodeArray",
            &["arrayref", "i32", "i32"][..],
            "(ref extern)",
        ),
        ("cast", &["externref"][..], "externref"),
    ] {
        assert_eq!(
            host.validate_import("wasm:js-string", name, args, &[result]),
            Err(Trap::InvalidArguments)
        );
    }
}

#[test]
fn all_builtins_in_a_generated_guest() {
    let dir = std::env::temp_dir().join(format!("igata-strings-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("strings.wat");
    let output = dir.join("guest");
    fs::write(&input,r#"(module
        (type $bytes (array (mut i8)))
        (type $chars (array (mut i16)))
        (import "strings" "A😀" (global $s (ref extern)))
        (import "wasm:js-string" "test" (func $test (param externref) (result i32)))
        (import "wasm:js-string" "cast" (func $cast (param externref) (result (ref extern))))
        (import "wasm:js-string" "length" (func $len (param externref) (result i32)))
        (import "wasm:js-string" "charCodeAt" (func $char (param externref i32) (result i32)))
        (import "wasm:js-string" "codePointAt" (func $point (param externref i32) (result i32)))
        (import "wasm:js-string" "fromCharCode" (func $unit (param i32) (result (ref extern))))
        (import "wasm:js-string" "fromCodePoint" (func $cp (param i32) (result (ref extern))))
        (import "wasm:js-string" "fromCharCodeArray" (func $from (param (ref null $chars) i32 i32) (result (ref extern))))
        (import "wasm:js-string" "intoCharCodeArray" (func $into (param externref (ref null $chars) i32) (result i32)))
        (import "wasm:js-string" "concat" (func $concat (param externref externref) (result (ref extern))))
        (import "wasm:js-string" "substring" (func $slice (param externref i32 i32) (result (ref extern))))
        (import "wasm:js-string" "equals" (func $equal (param externref externref) (result i32)))
        (import "wasm:js-string" "compare" (func $compare (param externref externref) (result i32)))
        (import "wasm:text-encoder" "encodeStringToUTF8Array" (func $encode (param externref) (result (ref $bytes))))
        (import "wasm:text-encoder" "encodeStringIntoUTF8Array" (func $write (param externref (ref null $bytes) i32) (result i32)))
        (import "wasm:text-encoder" "measureStringAsUTF8" (func $size (param externref) (result i32)))
        (import "wasm:text-decoder" "decodeStringFromUTF8Array" (func $decode (param (ref null $bytes) i32 i32) (result (ref extern))))
        (export "test" (func $test)) (export "cast" (func $cast)) (export "len" (func $len))
        (export "char" (func $char)) (export "point" (func $point))
        (export "unit" (func $unit)) (export "cp" (func $cp))
        (export "from" (func $from)) (export "into" (func $into))
        (export "concat" (func $concat)) (export "slice" (func $slice))
        (export "equal" (func $equal)) (export "compare" (func $compare))
        (export "encode" (func $encode)) (export "write" (func $write))
        (export "size" (func $size)) (export "decode" (func $decode))
        (func (export "constant") (result externref) global.get $s)
        (func (export "chars") (result (ref $chars)) i32.const 5 array.new_default $chars)
        (func (export "bad") (result (ref $bytes))
            i32.const 239 i32.const 187 i32.const 191 i32.const 65 i32.const 255 array.new_fixed $bytes 5)
        (func (export "roundtrip") (param externref) (result externref)
            local.get 0 call $encode i32.const 0 local.get 0 call $size call $decode))"#).unwrap();
    igata::generate(
        &input,
        &output,
        &igata::Options {
            jobs: 1,
            split: 2,
            split_crates: 2,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(
        output.join("src/main.rs"),
        r#"
use igata_guest::{Instance,Limits,Trap,strings::StringHost};
fn main(){
    let mut vm=Instance::new(StringHost::default(),Limits::default()).unwrap();
    macro_rules! get {($n:literal $(,$arg:expr)*)=>{vm.invoke($n,&[$($arg),*]).unwrap()[0]}}
    let s=get!("constant");
    assert_eq!(vm.host.get(s).unwrap(),[65,0xd83d,0xde00]);
    assert_eq!(get!("test",s),1);
    assert_eq!(get!("test",1),0);
    assert_eq!(get!("test",u64::MAX),0);
    assert_eq!(get!("cast",s),s);
    assert_eq!(vm.invoke("cast",&[u64::MAX]),Err(Trap::NullReference));
    assert_eq!(vm.invoke("cast",&[1]),Err(Trap::InvalidReference));
    assert_eq!(get!("len",s),3);
    assert_eq!(get!("char",s,1),0xd83d);
    assert_eq!(get!("point",s,1),0x1f600);
    assert_eq!(get!("point",s,2),0xde00);
    assert_eq!(vm.invoke("char",&[s,3]),Err(Trap::ArrayOutOfBounds));
    assert_eq!(vm.invoke("cp",&[0x110000]),Err(Trap::InvalidArguments));
    let a=get!("unit",0x10041);
    let emoji=get!("cp",0x1f600);
    let combined=get!("concat",a,emoji);
    assert_eq!(get!("equal",combined,s),1);
    assert_eq!(get!("equal",u64::MAX,u64::MAX),1);
    assert_eq!(get!("equal",a,u64::MAX),0);
    assert_eq!(get!("compare",a,s),u32::MAX as u64);
    assert_eq!(get!("slice",s,1,u32::MAX as u64),emoji);
    let empty=get!("slice",s,2,1);
    assert_eq!(get!("len",empty),0);
    let high=get!("slice",s,1,2);
    assert_eq!(get!("cp",0xd83d),high);
    assert_eq!(get!("size",high),3);
    let replaced=get!("roundtrip",high);
    assert_eq!(vm.host.get(replaced).unwrap(),[0xfffd]);
    assert_eq!(get!("size",s),5);
    assert_eq!(get!("roundtrip",s),s);
    let chars=get!("chars");
    assert_eq!(get!("into",s,chars,1),3);
    assert_eq!(get!("from",chars,1,4),s);
    assert_eq!(vm.invoke("into",&[s,chars,3]),Err(Trap::ArrayOutOfBounds));
    assert_eq!(get!("from",chars,1,4),s);
    assert_eq!(vm.invoke("from",&[chars,3,2]),Err(Trap::ArrayOutOfBounds));
    let bytes=get!("bad");
    assert_eq!(vm.invoke("from",&[bytes,0,1]),Err(Trap::InvalidReference));
    let decoded=get!("decode",bytes,0,5);
    assert_eq!(vm.host.get(decoded).unwrap(),[65,0xfffd]);
    assert_eq!(vm.invoke("write",&[s,bytes,1]),Err(Trap::ArrayOutOfBounds));
    assert_eq!(get!("decode",bytes,0,5),decoded);
    assert_eq!(get!("write",s,bytes,0),5);
    assert_eq!(get!("decode",bytes,0,5),s);
    let encoded=get!("encode",s);
    assert_eq!(vm.rt.heap.array_get(encoded,1).unwrap(),240);
}
"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(output.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::write(&input, "(module (func (export \"plain\")))").unwrap();
    igata::compile(&input, &output).unwrap();
    assert!(
        !fs::read_to_string(output.join("src/lib.rs"))
            .unwrap()
            .contains("pub mod strings;")
    );
    let plain = dir.join("plain");
    igata::compile(&input, &plain).unwrap();
    assert!(!plain.join("src/strings.rs").exists());
    fs::remove_dir_all(dir).unwrap();
}
