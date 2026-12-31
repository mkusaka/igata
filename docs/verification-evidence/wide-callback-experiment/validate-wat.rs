use std::path::Path;
use wasmparser::{Validator, WasmFeatures};
fn main() {
    for name in std::env::args().skip(1) {
        let path=Path::new(&name);
        let bytes=wat::parse_file(path).expect("independent text parse");
        let types=Validator::new_with_features(WasmFeatures::all()).validate_all(&bytes)
            .expect("independent valid core Wasm");
        let stem=path.file_stem().unwrap().to_str().unwrap();
        if stem=="ambiguous" {
            let types=types.as_ref();
            assert_ne!(types.core_type_at_in_module(2),types.core_type_at_in_module(3),
                       "distinct same-shape canonical types required");
            println!("AMBIGUOUS_TYPES_DISTINCT true");
        }
        println!("VALID {stem} {}",bytes.len());
    }
}
