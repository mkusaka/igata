//! Validate a component before selecting a nested core module. Module indices
//! here enumerate definitions in binary order, excluding imported modules.
use super::*;
pub(super) fn modules(bytes: &[u8]) -> Res<Vec<&[u8]>> {
    if !Parser::is_component(bytes) {
        return Err("expected a WebAssembly component".into());
    }
    Validator::new_with_features(WasmFeatures::default() | WasmFeatures::COMPONENT_MODEL)
        .validate_all(bytes)?;
    let mut result = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::ModuleSection {
            unchecked_range, ..
        } = payload?
        {
            let module = bytes
                .get(unchecked_range)
                .ok_or("invalid component module range")?;
            if !Parser::is_core_wasm(module) {
                return Err("invalid nested module".into());
            }
            result.push(module)
        }
    }
    Ok(result)
}
