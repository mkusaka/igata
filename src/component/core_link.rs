//! Link a closed, ordered set of core instances with the component validator
//! checking import subtyping before any index substitutions.
use super::*;
use wasm_encoder::{Component, InstanceSection, ModuleArg, RawSection};

/// Instantiate providers in order and expose the final module's exports.
/// Every provider is instantiated once. Replay its start before later active segments.
pub fn link_core(providers: &[(&str, &[u8])], consumer: &[u8]) -> Result<Vec<u8>, String> {
    link_core_named(providers, consumer, false)
}

/// Optionally expose provider functions as `provider/export` on the same linked instance.
/// Ambiguous export names are rejected.
pub fn link_core_named(providers: &[(&str, &[u8])], consumer: &[u8], expose: bool) -> Result<Vec<u8>, String> {
    link(providers, consumer, expose).map_err(|e| e.to_string())
}
fn link<'a>(providers: &[(&'a str, &'a [u8])], consumer: &'a [u8], expose: bool) -> Res<Vec<u8>> {
    let mut component = Component::new();
    let mut declarations = InstanceSection::new();
    let mut names = BTreeMap::new();
    let mut args = vec![];
    let mut exports = vec![];
    let mut code = vec![];
    for (i, (_, module)) in providers
        .iter()
        .copied()
        .chain(std::iter::once(("", consumer)))
        .enumerate()
    {
        if !Parser::is_core_wasm(module) {
            return Err("expected a core module".into());
        }
        component.section(&RawSection {
            id: 1,
            data: module,
        });
        let mut imports = BTreeSet::new();
        for part in Parser::new(0).parse_all(module) {
            match part? {
                Payload::ImportSection(s) => {
                    for imp in s.into_imports() {
                        imports.insert(imp?.module);
                    }
                }
                Payload::ExportSection(s) if i == providers.len() => {
                    for e in s {
                        exports.push(e?)
                    }
                }
                _ => {}
            }
        }
        let bindings = imports
            .into_iter()
            .map(|name| {
                let index = *names.get(name).ok_or("unresolved module name")?;
                Ok(InstantiationArg {
                    name,
                    index,
                    kind: InstantiationArgKind::Instance,
                })
            })
            .collect::<Res<Vec<_>>>()?;
        declarations.instantiate(
            i as u32,
            bindings
                .iter()
                .map(|a| (a.name, ModuleArg::Instance(a.index))),
        );
        args.push(bindings);
        code.push(module);
        if let Some(&(name, _)) = providers.get(i) {
            names.insert(name, i as u32);
        }
    }
    component.section(&declarations);
    let mut validator = Validator::new_with_features(WasmFeatures::all());
    if let Err(error) = validator.validate_all(&component.finish()) {
        // Component type checking loses precision on inexact re-exports.
        // Core instantiation instead checks the original function object.
        if !dynamic_functions(providers, consumer)? {
            return Err(error.into());
        }
        validator = Validator::new_with_features(WasmFeatures::all());
    }
    let mut linker = Linker::default();
    let mut instances = vec![];
    for (module, args) in code.into_iter().zip(args) {
        let exports = linker.instantiate(module, &args, &instances)?;
        if let Some(start) = linker.start.take() {
            linker.core_starts.push(start);
            linker.after_start = true;
        }
        instances.push(exports);
    }
    let result = instances.last().unwrap();
    for e in exports {
        let sym = *result.get(e.name).ok_or("missing linked export")?;
        if matches!(e.kind, ExternalKind::Func | ExternalKind::FuncExact) {
            linker.exports.insert(e.name.into(), sym);
        } else {
            linker.public_items.push((e.name, e.kind, sym.defined()?));
        }
    }
    if expose {
        let mut used = result.keys().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        for ((name, module), instance) in providers.iter().zip(&instances) {
            for part in Parser::new(0).parse_all(module) {
                if let Payload::ExportSection(section) = part? {
                    for e in section {
                        let e = e?;
                        if matches!(e.kind, ExternalKind::Func | ExternalKind::FuncExact) {
                            let key = format!("{name}/{}", e.name);
                            if !used.insert(key.clone()) {
                                return Err("ambiguous linked export".into());
                            }
                            linker.exports.insert(key, instance[e.name]);
                        }
                    }
                }
            }
        }
    }
    let bytes = linker.encode()?;
    validator.reset();
    validator.validate_all(&bytes)?;
    Ok(bytes)
}

fn dynamic_functions<'a>(providers: &[(&'a str, &'a [u8])], consumer: &'a [u8]) -> Res<bool> {
    use wasmparser::{TypeRef, types::EntityType};
    let mut validator = Validator::new_with_features(WasmFeatures::all());
    let mut instances = BTreeMap::<_, BTreeMap<_, EntityType>>::new();
    let mut needs_core_rules = false;
    for (name, module) in providers
        .iter()
        .copied()
        .chain(std::iter::once(("", consumer)))
    {
        let types = validator.validate_all(module)?;
        let t = types.as_ref();
        let mut dynamic = vec![];
        let mut fields = BTreeSet::new();
        let mut tables = 0;
        let mut globals = 0;
        let mut exports = BTreeMap::new();
        for part in Parser::new(0).parse_all(module) {
            match part? {
                Payload::ImportSection(s) => {
                    for imp in s.into_imports() {
                        let imp = imp?;
                        // Component imports require unique fields. A core
                        // module may bind the same field at several types.
                        // Check each requested type against the same object.
                        needs_core_rules |= !fields.insert((imp.module, imp.name));
                        let Some(&actual) = instances.get(imp.module).and_then(|m| m.get(imp.name))
                        else {
                            return Ok(false);
                        };
                        let (idx, exact) = match imp.ty {
                            TypeRef::Func(i) => (i, false),
                            TypeRef::FuncExact(i) => (i, true),
                            _ => {
                                // Obtain canonical reference types, never compare module-local indices.
                                let expected = match imp.ty {
                                    TypeRef::Table(_) => {
                                        tables += 1;
                                        EntityType::Table(t.table_at(tables - 1))
                                    }
                                    TypeRef::Global(_) => {
                                        globals += 1;
                                        EntityType::Global(t.global_at(globals - 1))
                                    }
                                    _ => t.entity_type_from_import(&imp).ok_or("unknown import")?,
                                };
                                if !compatible(actual, expected) {
                                    return Ok(false);
                                }
                                continue;
                            }
                        };
                        let EntityType::Func(actual) = actual else {
                            return Ok(false);
                        };
                        needs_core_rules |= exact;
                        let required = t.core_type_at_in_module(idx);
                        let mut ty = actual;
                        while ty != required {
                            if exact {
                                return Ok(false);
                            }
                            let Some(parent) = t.supertype_of(ty) else {
                                return Ok(false);
                            };
                            ty = parent;
                        }
                        dynamic.push(actual);
                    }
                }
                Payload::ExportSection(s) => {
                    for e in s {
                        let e = e?;
                        let ty = if matches!(e.kind, ExternalKind::Func | ExternalKind::FuncExact) {
                            EntityType::Func(
                                dynamic
                                    .get(e.index as usize)
                                    .copied()
                                    .unwrap_or_else(|| t.core_function_at(e.index)),
                            )
                        } else {
                            t.entity_type_from_export(&e).ok_or("unknown export")?
                        };
                        exports.insert(e.name, ty);
                    }
                }
                _ => {}
            }
        }
        instances.insert(name, exports);
        // Preserve the canonical type arena across distinct module index spaces.
        validator.reset();
    }
    Ok(needs_core_rules)
}

fn compatible(
    actual: wasmparser::types::EntityType,
    expected: wasmparser::types::EntityType,
) -> bool {
    use wasmparser::types::EntityType::{Memory, Table};
    let limits = |a, b: Option<u64>, x, y: Option<u64>| {
        a >= x && y.is_none_or(|y| b.is_some_and(|b| b <= y))
    };
    match (actual, expected) {
        (Memory(a), Memory(b)) => {
            limits(a.initial, a.maximum, b.initial, b.maximum)
                && a == wasmparser::MemoryType {
                    initial: a.initial,
                    maximum: a.maximum,
                    ..b
                }
        }
        (Table(a), Table(b)) => {
            limits(a.initial, a.maximum, b.initial, b.maximum)
                && a == wasmparser::TableType {
                    initial: a.initial,
                    maximum: a.maximum,
                    ..b
                }
        }
        _ => actual == expected,
    }
}
