//! Import and export descriptors for linkers. Ignore custom sections so local
//! symbol names and debug paths never enter the interface.
use super::*;
use serde_json::{Value, json};
use wasmparser::types::EntityType;

fn describe(entity: EntityType, types: &wasmparser::types::Types) -> Value {
    let (kind, mut ty) = match entity {
        EntityType::Func(id) | EntityType::FuncExact(id) | EntityType::Tag(id) => {
            let f = types[id].unwrap_func();
            let list = |a: &[ValType]| a.iter().map(ToString::to_string).collect::<Vec<_>>();
            (
                if matches!(entity, EntityType::Tag(_)) {
                    "tag"
                } else {
                    "function"
                },
                json!({"parameters":list(f.params()),"results":list(f.results())}),
            )
        }
        EntityType::Memory(m) => (
            "memory",
            json!({"minimum":m.initial,"maximum":m.maximum,"shared":m.shared,"address":if m.memory64{"i64"}else{"i32"},"pageSize":1u64<<m.page_size_log2.unwrap_or(16)}),
        ),
        EntityType::Table(t) => (
            "table",
            json!({"minimum":t.initial,"maximum":t.maximum,"shared":t.shared,"address":if t.table64{"i64"}else{"i32"},"element":t.element_type.to_string()}),
        ),
        EntityType::Global(g) => (
            "global",
            json!({"mutable":g.mutable,"shared":g.shared,"value":g.content_type.to_string()}),
        ),
    };
    if ty["maximum"].is_null() {
        ty.as_object_mut().unwrap().remove("maximum");
    }
    if matches!(entity, EntityType::FuncExact(_)) {
        ty["exact"] = json!(true)
    }
    json!({"kind":kind,"type":ty})
}
fn read(path: &Path) -> Res<Value> {
    let (mut bytes, _) = half_text::read(path)?;
    if !Parser::is_core_wasm(&bytes) {
        return Err("expected a core module".into());
    }
    half_lower::decode(&mut bytes)?;
    let mut validator = Validator::new_with_features(WasmFeatures::all());
    let types = validator.validate_all(&bytes)?;
    let mut imports = vec![];
    let mut exports = vec![];
    for p in Parser::new(0).parse_all(&bytes) {
        match p? {
            Payload::ImportSection(section) => {
                for imp in section.into_imports() {
                    let i = imp?;
                    let mut v = describe(
                        types
                            .as_ref()
                            .entity_type_from_import(&i)
                            .ok_or("invalid import type")?,
                        &types,
                    );
                    v["module"] = json!(i.module);
                    v["name"] = json!(i.name);
                    imports.push(v)
                }
            }
            Payload::ExportSection(section) => {
                for e in section {
                    let e = e?;
                    let mut v = describe(
                        types
                            .as_ref()
                            .entity_type_from_export(&e)
                            .ok_or("invalid export type")?,
                        &types,
                    );
                    v["name"] = json!(e.name);
                    exports.push(v)
                }
            }
            _ => {}
        }
    }
    Ok(json!({"imports":imports,"exports":exports}))
}
pub fn interface(path: &Path, esm: bool) -> Result<String, String> {
    let value = read(path).map_err(|e| e.to_string())?;
    if esm {
        // Encode the descriptor as JSON data. Imported names are never identifiers.
        let data = serde_json::to_string(&value.to_string()).unwrap();
        Ok(format!(
            "export const descriptor = JSON.parse({data});\n{}",
            include_str!("reflect.mjs")
        ))
    } else {
        serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
    }
}
