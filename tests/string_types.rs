use std::{fs, path::PathBuf};
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("igata-{label}-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn string_view_type_matrix_survives_calls_and_branch_joins() {
    let dir = Temp::new("view_types");
    let path = dir.0.join("view.wat");
    let types = [
        "stringref",
        "stringview_wtf8",
        "stringview_wtf16",
        "stringview_iter",
        "externref",
    ];
    for src in types {
        for dest in types {
            let text = format!(
                r#"(module
          (func $consume (param {dest}) (result i32) local.get 0 ref.is_null)
          (func (export "test") (param {src}) (result i32)
           i32.const 1 if (result {src}) local.get 0 else local.get 0 end call $consume))"#
            );
            fs::write(&path, text).unwrap();
            let result = igata::compile(&path, &dir.0.join("out"));
            assert_eq!(
                result.is_ok(),
                src == dest,
                "{src} -> {dest}: {:?}",
                result.err()
            );
        }
    }
}
#[test]
fn binary_iteration_requires_an_iterator() {
    let dir = Temp::new("view_binary");
    let path = dir.0.join("view.wasm");
    for src in [0x61, 0x62, 0x63, 0x64, 0x6f] {
        let mut bytes = b"\0asm\x01\0\0\0".to_vec();
        bytes.extend([
            1, 6, 1, 0x60, 1, src, 1, 0x7f, 3, 2, 1, 0, 10, 9, 1, 7, 0, 0x20, 0, 0xfb, 0xa1, 1, 0xb,
        ]);
        fs::write(&path, bytes).unwrap();
        let opts = igata::Options {
            binary_draft: "stringref".into(),
            ..Default::default()
        };
        let result = igata::generate(&path, &dir.0.join("out"), &opts);
        assert_eq!(result.is_ok(), src == 0x61, "{src}: {:?}", result.err());
    }
}
