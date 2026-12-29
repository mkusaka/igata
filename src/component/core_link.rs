//! Link a closed, ordered set of core instances with the component validator
//! checking import subtyping before any index substitutions.
use super::*;
use wasm_encoder::{Component, InstanceSection, ModuleArg, RawSection};

/// Instantiate providers in order and expose the final module's exports.
/// Every provider is instantiated exactly once. Starts would require barriers
/// between data initializers, so this static operation rejects them.
pub fn link_core(providers: &[(&str, &[u8])], consumer: &[u8]) -> Result<Vec<u8>, String> {
    link(providers, consumer).map_err(|e| e.to_string())
}
fn link<'a>(providers: &[(&'a str, &'a [u8])], consumer: &'a [u8]) -> Res<Vec<u8>> {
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
                Payload::StartSection { .. } => {
                    return Err("ordered core link requires start-free modules".into());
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
    let bytes = linker.encode()?;
    validator.reset();
    validator.validate_all(&bytes)?;
    Ok(bytes)
}

fn dynamic_functions<'a>(providers: &[(&'a str, &'a [u8])], consumer: &'a [u8]) -> Res<bool> {
    use wasmparser::TypeRef;
    let mut validator = Validator::new_with_features(WasmFeatures::all());
    let mut instances = BTreeMap::<_, BTreeMap<_, wasmparser::types::CoreTypeId>>::new();
    let mut exact_seen = false;
    for (name, module) in providers
        .iter()
        .copied()
        .chain(std::iter::once(("", consumer)))
    {
        let types = validator.validate_all(module)?;
        let t = types.as_ref();
        let mut dynamic = vec![];
        let mut exports = BTreeMap::new();
        for part in Parser::new(0).parse_all(module) {
            match part? {
                Payload::ImportSection(s) => {
                    for imp in s.into_imports() {
                        let imp = imp?;
                        let (idx, exact) = match imp.ty {
                            TypeRef::Func(i) => (i, false),
                            TypeRef::FuncExact(i) => (i, true),
                            _ => return Ok(false),
                        };
                        exact_seen |= exact;
                        let Some(&actual) = instances.get(imp.module).and_then(|m| m.get(imp.name))
                        else {
                            return Ok(false);
                        };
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
                        if matches!(e.kind, ExternalKind::Func | ExternalKind::FuncExact) {
                            exports.insert(
                                e.name,
                                dynamic
                                    .get(e.index as usize)
                                    .copied()
                                    .unwrap_or_else(|| t.core_function_at(e.index)),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        instances.insert(name, exports);
        // Preserve the canonical type arena across distinct module index spaces.
        validator.reset();
    }
    Ok(exact_seen)
}
