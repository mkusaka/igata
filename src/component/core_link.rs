//! Link a closed, ordered set of core instances with the component validator
//! checking import subtyping before any index substitutions.
use super::*;
use wasm_encoder::{Component, InstanceSection, ModuleArg, RawSection};

/// Instantiate providers in order and expose the final module's exports.
/// Every provider is instantiated once. Replay its start before later active segments.
pub fn link_core(providers: &[(&str, &[u8])], consumer: &[u8]) -> Result<Vec<u8>, String> {
    link(providers, consumer, None).map_err(|e| e.to_string())
}

/// A linked store whose active segments and start functions are deferred.
/// Call each nonempty initializer in order, before accessing that instance.
/// Function exports are named `index/export`. Earlier instances remain
/// accessible even if a later initializer traps.
pub struct CoreStore {
    pub module: Vec<u8>,
    pub initializers: Vec<Option<String>>,
    pub globals: BTreeMap<(usize, String), u32>,
}

/// Link ordered instances for a host that interleaves calls with instantiation.
/// Empty registration names are private to the host.
pub fn link_core_store(instances: &[(&str, &[u8])]) -> Result<CoreStore, String> {
    let mut store = CoreStore {
        module: Vec::new(),
        initializers: Vec::new(),
        globals: BTreeMap::new(),
    };
    store.module =
        link(instances, b"\0asm\x01\0\0\0", Some(&mut store)).map_err(|e| e.to_string())?;
    Ok(store)
}

fn link<'a>(
    providers: &[(&'a str, &'a [u8])],
    consumer: &'a [u8],
    mut store: Option<&mut CoreStore>,
) -> Res<Vec<u8>> {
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
        if let Some(&(name, _)) = providers.get(i)
            && (!name.is_empty() || store.is_none())
        {
            names.insert(name, i as u32);
        }
    }
    component.section(&declarations);
    let mut validator = Validator::new_with_features(WasmFeatures::all());
    if let Err(error) = validator.validate_all(&component.finish()) {
        // Component type checking loses precision on inexact re-exports.
        // Core instantiation instead checks the original function object.
        if !dynamic_functions(providers, consumer, store.is_some())? {
            return Err(error.into());
        }
        validator = Validator::new_with_features(WasmFeatures::all());
    }
    let mut linker = Linker::default();
    let mut instances = vec![];
    linker.after_start = store.is_some();
    linker.staged_limits = store.is_some();
    for (module, args) in code.into_iter().zip(args) {
        let exports = linker.instantiate(module, &args, &instances)?;
        if let Some(store) = store.as_deref_mut() {
            let index = instances.len();
            if index < providers.len() {
                let init = linker.start.take().map(|start| {
                    let key = format!("init/{index}");
                    linker.exports.insert(key.clone(), start);
                    key
                });
                store.initializers.push(init);
            }
        } else if let Some(start) = linker.start.take() {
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
    if let Some(store) = store {
        for (index, ((_, module), instance)) in providers.iter().zip(&instances).enumerate() {
            for part in Parser::new(0).parse_all(module) {
                if let Payload::ExportSection(section) = part? {
                    for e in section {
                        let e = e?;
                        let sym = *instance.get(e.name).ok_or("missing linked export")?;
                        match e.kind {
                            ExternalKind::Func | ExternalKind::FuncExact => {
                                linker.exports.insert(format!("{index}/{}", e.name), sym);
                            }
                            ExternalKind::Global => {
                                store
                                    .globals
                                    .insert((index, e.name.to_string()), sym.defined()?);
                            }
                            _ => {}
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

fn dynamic_functions<'a>(
    providers: &[(&'a str, &'a [u8])],
    consumer: &'a [u8],
    staged: bool,
) -> Res<bool> {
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
                                if compatible(actual, expected) {
                                    continue;
                                }
                                if staged
                                    && match (actual, expected) {
                                        (EntityType::Memory(_), EntityType::Memory(mut b)) => {
                                            b.initial = 0;
                                            compatible(actual, EntityType::Memory(b))
                                        }
                                        (EntityType::Table(_), EntityType::Table(mut b)) => {
                                            b.initial = 0;
                                            compatible(actual, EntityType::Table(b))
                                        }
                                        _ => false,
                                    }
                                {
                                    needs_core_rules = true;
                                    continue;
                                }
                                if let (EntityType::Global(a), EntityType::Global(b)) =
                                    (actual, expected)
                                    && !a.mutable
                                    && !b.mutable
                                    && a.shared == b.shared
                                    && let (
                                        wasmparser::ValType::Ref(x),
                                        wasmparser::ValType::Ref(y),
                                    ) = (a.content_type, b.content_type)
                                    && (!x.is_nullable() || y.is_nullable())
                                {
                                    use wasmparser::{CompositeInnerType, HeapType};
                                    let mut subtype = x.heap_type() == y.heap_type();
                                    if y.heap_type() == HeapType::FUNC
                                        && let HeapType::Concrete(idx) = x.heap_type()
                                        && let Some(id) = idx.as_core_type_id()
                                        && matches!(
                                            t[id].composite_type.inner,
                                            CompositeInnerType::Func(_)
                                        )
                                        && !t[id].composite_type.shared
                                    {
                                        subtype = true;
                                    }
                                    if subtype {
                                        needs_core_rules = true;
                                        continue;
                                    }
                                }
                                return Ok(false);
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
