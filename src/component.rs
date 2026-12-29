//! Validate a component before selecting a nested core module. Module indices
//! here enumerate definitions in binary order, excluding imported modules.
use super::*;
pub(super) fn modules(bytes: &[u8]) -> Res<Vec<&[u8]>> {
    if !Parser::is_component(bytes) {
        return Err("expected a WebAssembly component".into());
    }
    Validator::new_with_features(features()).validate_all(bytes)?;
    let mut result = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::ModuleSection {
            unchecked_range, ..
        } = payload?
        {
            let module = bytes
                .get(unchecked_range.start.try_into()?..unchecked_range.end.try_into()?)
                .ok_or("invalid component module range")?;
            if !Parser::is_core_wasm(module) {
                return Err("invalid nested module".into());
            }
            result.push(module)
        }
    }
    Ok(result)
}

mod asynchronous;
mod linker;
fn features() -> WasmFeatures {
    WasmFeatures::default()
        | WasmFeatures::COMPONENT_MODEL
        | WasmFeatures::CM_ASYNC
        | WasmFeatures::CM_ASYNC_STACKFUL
        | WasmFeatures::CM_FORWARD
        | WasmFeatures::CM_MAP
        | WasmFeatures::CM_FIXED_LENGTH_LISTS
        | WasmFeatures::CM_CANON_NAMES
        | WasmFeatures::CM_ACCESSORS
        | WasmFeatures::CM64
        | WasmFeatures::CM_MORE_ASYNC_BUILTINS
        | WasmFeatures::CM_ERROR_CONTEXT
        | WasmFeatures::CM_NESTED_NAMES
}
use linker::{Exports, Linker, Symbol};
use std::borrow::Cow;
use std::collections::BTreeMap;
use wasmparser::component_types as ct;
use wasmparser::types::Types;

// Exact function references share the function index space.
fn core_space(kind: ExternalKind) -> usize {
    match kind {
        ExternalKind::FuncExact => ExternalKind::Func as usize,
        _ => kind as usize,
    }
}

pub(super) struct Linked {
    pub wasm: Vec<u8>,
    pub bindings: String,
}

#[derive(Clone)]
enum Func<'a> {
    Imported(Cow<'a, str>, Cow<'a, str>),
    Lifted(String),
}

#[derive(Clone)]
enum Interface<'a> {
    Imported(Cow<'a, str>),
    Local(BTreeMap<Cow<'a, str>, Func<'a>>),
}
impl<'a> Interface<'a> {
    fn get(&self, name: &'a str) -> Res<Func<'a>> {
        Ok(match self {
            Self::Imported(iface) => Func::Imported(iface.clone(), name.into()),
            Self::Local(fields) => fields
                .get(name)
                .ok_or("missing component function")?
                .clone(),
        })
    }
}

// A validated type DAG can represent a much larger expanded signature.
// Bound both recursion and total descriptor emission.
struct Schema<'a> {
    types: &'a Types,
    remaining: usize,
    resources: BTreeMap<ct::ResourceId, u32>,
}
impl Schema<'_> {
    fn resource(&mut self, ty: ct::AliasableResourceId) -> u32 {
        let n = self.resources.len() as u32;
        *self.resources.entry(ty.resource()).or_insert(n)
    }
    fn resource_at(&mut self, index: u32) -> Res<u32> {
        if index >= self.types.as_ref().component_type_count() {
            return Err("unknown resource type".into());
        }
        let ct::ComponentAnyTypeId::Resource(id) = self.types.component_any_type_at(index) else {
            return Err("expected a resource type".into());
        };
        Ok(self.resource(id))
    }
    fn ty(&mut self, t: ct::ComponentValType, depth: usize) -> Res<String> {
        if depth > 48 || self.remaining == 0 {
            return Err("component value schema exceeds limits".into());
        }
        self.remaining -= 1;
        use ct::ComponentDefinedType as D;
        let def = match t {
            ct::ComponentValType::Primitive(p) => D::Primitive(p),
            ct::ComponentValType::Type(i) => self.types[i].clone(),
        };
        let depth = depth + 1;
        let mut sub = |x| self.ty(x, depth);
        Ok(match def {
            D::Future { ty, .. } => format!("T::Future(&{})", self.optional(ty, depth)?),
            D::Stream { ty, .. } => format!("T::Stream(&{})", self.optional(ty, depth)?),
            D::Primitive(p) => format!("T::{p:?}"),
            D::List { element: elem, .. } => format!("T::List(&{})", sub(elem)?),
            D::Map { key, value, .. } => {
                format!("T::List(&T::Product(&[{},{}]))", sub(key)?, sub(value)?)
            }
            D::FixedLengthList {
                element, length, ..
            } => {
                // Fixed lists flatten just like tuples. Charge the full expanded
                // shape even when Rust's repeat syntax makes the output small.
                let before = self.remaining;
                let elem = self.ty(element, depth)?;
                let expanded = (before - self.remaining)
                    .checked_mul(length as usize)
                    .ok_or("fixed list schema overflow")?;
                self.remaining = before
                    .checked_sub(expanded)
                    .ok_or("fixed list schema exceeds limits")?;
                format!("T::Product(&[{elem};{length}])")
            }
            D::Record(r) => format!(
                "T::Product(&[{}])",
                r.fields
                    .values()
                    .map(|t| sub(*t))
                    .collect::<Res<Vec<_>>>()?
                    .join(",")
            ),
            D::Tuple(t) => format!(
                "T::Product(&[{}])",
                t.types
                    .iter()
                    .map(|t| sub(*t))
                    .collect::<Res<Vec<_>>>()?
                    .join(",")
            ),
            D::Own(id) => format!("T::Own({})", self.resource(id)),
            D::Borrow(id) => format!("T::Borrow({})", self.resource(id)),
            D::Flags(names) if names.len() <= 32 => format!("T::Flags({})", names.len()),
            D::Enum(names) => format!("T::Sum(&[T::Unit;{}])", names.len()),
            D::Option { ty: t, .. } => format!("T::Sum(&[T::Unit,{}])", sub(t)?),
            D::Result { ok, err, .. } => format!(
                "T::Sum(&[{},{}])",
                self.optional(ok, depth)?,
                self.optional(err, depth)?
            ),
            D::Variant(v) => format!(
                "T::Sum(&[{}])",
                v.cases
                    .values()
                    .map(|c| self.optional(c.ty, depth))
                    .collect::<Res<Vec<_>>>()?
                    .join(",")
            ),
            _ => return Err("unsupported canonical value type".into()),
        })
    }
    fn optional(&mut self, t: Option<ct::ComponentValType>, depth: usize) -> Res<String> {
        match t {
            Some(t) => self.ty(t, depth),
            None => Ok("T::Unit".into()),
        }
    }
    fn signature(
        &mut self,
        func: u32,
        options: &[CanonicalOption],
        core: &[Vec<Symbol>; 5],
        linker: &mut Linker,
    ) -> Res<String> {
        let id = self.types.component_function_at(func);
        let sig = &self.types[id];
        let params = sig
            .params
            .iter()
            .map(|(_, ty)| self.ty(*ty, 0))
            .collect::<Res<Vec<_>>>()?
            .join(",");
        let result = self.optional(sig.result, 0)?;
        Self::descriptor(params, result, options, core, linker)
    }
    fn descriptor(
        params: String,
        result: String,
        options: &[CanonicalOption],
        core: &[Vec<Symbol>; 5],
        linker: &mut Linker,
    ) -> Res<String> {
        let mut async_ = false;
        let mut callback = None;
        let mut memory = 0;
        let mut has_memory = false;
        let mut realloc = None;
        let mut post = None;
        let mut encoding = 0;
        for option in options {
            use CanonicalOption::*;
            match *option {
                UTF8 => encoding = 0,
                UTF16 => encoding = 1,
                CompactUTF16 => encoding = 2,
                Memory(i) => {
                    has_memory = true;
                    memory = core[ExternalKind::Memory as usize][i as usize].defined()?;
                }
                // The validator has already checked exact parameter and result types.
                CoreType(_) => {}
                Async => async_ = true,
                Callback(i) => {
                    let name = format!("callback-{}", linker.exports.len());
                    linker
                        .exports
                        .insert(name.clone(), core[ExternalKind::Func as usize][i as usize]);
                    callback = Some(name)
                }
                Realloc(i) | PostReturn(i) => {
                    let name = format!("cabi-{}", linker.exports.len());
                    linker
                        .exports
                        .insert(name.clone(), core[ExternalKind::Func as usize][i as usize]);
                    if matches!(option, Realloc(_)) {
                        realloc = Some(name)
                    } else {
                        post = Some(name)
                    }
                }
                _ => return Err("unsupported canonical ABI option".into()),
            }
        }
        Ok(format!(
            "Sig{{params:&[{params}],result:{result},memory:{memory},realloc:{realloc:?},post:{post:?},encoding:{encoding},has_memory:{has_memory},async_:{async_},callback:{callback:?}}}"
        ))
    }
}

// wit-component produces small nested components to re-export a typed
// interface from imported functions. These are structural, with no code.
fn forwarded<'a>(
    bytes: &'a [u8],
    args: &[ComponentInstantiationArg<'a>],
    funcs: &[Func<'a>],
) -> Res<Interface<'a>> {
    use ComponentExternalKind as K;
    let mut imports = Vec::new();
    let mut exports = BTreeMap::new();
    for p in Parser::new(0).parse_all(bytes) {
        use Payload::*;
        match p? {
            ComponentImportSection(s) => {
                for imp in s {
                    let imp = imp?;
                    if matches!(imp.ty, ComponentTypeRef::Func(_)) {
                        let a = args
                            .iter()
                            .find(|a| a.name == imp.name.name && a.kind == K::Func)
                            .ok_or("missing interface binding")?;
                        imports.push(funcs[a.index as usize].clone());
                    } else if !matches!(imp.ty, ComponentTypeRef::Type(_)) {
                        return Err("nested interface accepts non-function import".into());
                    }
                }
            }
            ComponentExportSection(s) => {
                for exp in s {
                    let exp = exp?;
                    if exp.kind == K::Func {
                        let f = imports
                            .get(exp.index as usize)
                            .ok_or("unknown forwarded function")?
                            .clone();
                        exports.insert(exp.name.full_name(), f.clone());
                        imports.push(f);
                    }
                }
            }
            ComponentAliasSection(s) => {
                for a in s {
                    if !matches!(
                        a?,
                        ComponentAlias::Outer {
                            kind: ComponentOuterAliasKind::Type,
                            ..
                        }
                    ) {
                        return Err("unsupported nested interface alias".into());
                    }
                }
            }
            Version { .. } | End(_) | CustomSection(_) | ComponentTypeSection(_) => {}
            _ => {
                return Err("nested components with executable definitions are unsupported".into());
            }
        }
    }
    Ok(Interface::Local(exports))
}

pub(super) fn link(bytes: &[u8]) -> Res<Linked> {
    let types = Validator::new_with_features(features()).validate_all(bytes)?;
    let mut schema = Schema {
        types: &types,
        remaining: 65536,
        resources: Default::default(),
    };
    let mut linker = Linker::default();
    let mut core: [Vec<Symbol>; 5] = Default::default();
    let mut cores: Vec<Exports<'_>> = vec![];
    let mut modules = vec![];
    let mut nested = vec![];
    let mut instances = vec![];
    let mut funcs = vec![];
    let mut lowers = vec![];
    let mut resource_types = vec![];
    let mut type_count = 0;
    let mut exports = BTreeMap::new();
    let mut depth = 0;
    use ComponentExternalKind as K;
    let f = ExternalKind::Func as usize;
    for p in Parser::new(0).parse_all(bytes) {
        use Payload::*;
        let p = p?;
        if depth != 0 {
            match p {
                ModuleSection { .. } | ComponentSection { .. } => depth += 1,
                End(_) => depth -= 1,
                _ => {}
            }
            continue;
        }
        match p {
            ComponentTypeSection(s) => {
                for ty in s {
                    if let ComponentType::Resource { rep, dtor } = ty? {
                        if rep != ValType::I32 {
                            return Err("only i32 resource representations are supported".into());
                        }
                        let id = schema.resource_at(type_count)?;
                        let dtor = dtor.map(|i| {
                            let name = format!("resource-destructor-{id}");
                            linker.exports.insert(name.clone(), core[f][i as usize]);
                            name
                        });
                        resource_types.push((id, dtor));
                    }
                    type_count += 1;
                }
            }
            ModuleSection {
                unchecked_range, ..
            } => {
                modules.push(
                    &bytes[usize::try_from(unchecked_range.start)?
                        ..usize::try_from(unchecked_range.end)?],
                );
                depth = 1;
            }
            ComponentSection {
                unchecked_range, ..
            } => {
                nested.push(
                    &bytes[usize::try_from(unchecked_range.start)?
                        ..usize::try_from(unchecked_range.end)?],
                );
                depth = 1;
            }
            ComponentImportSection(s) => {
                for imp in s {
                    let imp = imp?;
                    match imp.ty {
                        ComponentTypeRef::Func(_) => {
                            funcs.push(Func::Imported("".into(), imp.name.full_name()))
                        }
                        ComponentTypeRef::Instance(_) => {
                            instances.push(Interface::Imported(imp.name.full_name()))
                        }
                        ComponentTypeRef::Type(_) => type_count += 1,
                        _ => return Err("unsupported component import".into()),
                    }
                }
            }
            InstanceSection(s) => {
                for inst in s {
                    let group = match inst? {
                        wasmparser::Instance::FromExports(items) => items
                            .iter()
                            .map(|e| (e.name, core[core_space(e.kind)][e.index as usize]))
                            .collect(),
                        wasmparser::Instance::Instantiate { module_index, args } => {
                            linker.instantiate(modules[module_index as usize], &args, &cores)?
                        }
                    };
                    cores.push(group);
                }
            }
            ComponentInstanceSection(s) => {
                for inst in s {
                    let group = match inst? {
                        ComponentInstance::FromExports(items) => Interface::Local(
                            items
                                .iter()
                                .filter(|e| e.kind == K::Func)
                                .map(|e| (e.name.full_name(), funcs[e.index as usize].clone()))
                                .collect(),
                        ),
                        ComponentInstance::Instantiate {
                            component_index,
                            args,
                        } => forwarded(nested[component_index as usize], &args, &funcs)?,
                    };
                    instances.push(group);
                }
            }
            ComponentAliasSection(s) => {
                for alias in s {
                    match alias? {
                        ComponentAlias::CoreInstanceExport {
                            kind,
                            instance_index,
                            name,
                        } => core[core_space(kind)].push(
                            *cores[instance_index as usize]
                                .get(name)
                                .ok_or("missing linked export")?,
                        ),
                        ComponentAlias::InstanceExport {
                            kind: K::Func,
                            instance_index,
                            name,
                        } => funcs.push(instances[instance_index as usize].get(name)?),
                        ComponentAlias::InstanceExport { kind: K::Type, .. } => type_count += 1,
                        _ => return Err("unsupported component alias".into()),
                    }
                }
            }
            ComponentCanonicalSection(s) => {
                for item in s {
                    match item? {
                        CanonicalFunction::Lift {
                            core_func_index,
                            options,
                            ..
                        } => {
                            let sig = schema.signature(
                                funcs.len() as u32,
                                &options,
                                &core,
                                &mut linker,
                            )?;
                            let name = format!("lift-{}", funcs.len());
                            linker
                                .exports
                                .insert(name.clone(), core[f][core_func_index as usize]);
                            funcs.push(Func::Lifted(format!("({name:?},{sig})")));
                        }
                        CanonicalFunction::Lower {
                            func_index,
                            options,
                        } => {
                            let Func::Imported(interface, name) = &funcs[func_index as usize]
                            else {
                                return Err("re-lowering guest functions is unsupported".into());
                            };
                            let sig = schema.signature(func_index, &options, &core, &mut linker)?;
                            core[f].push(Symbol::Import(lowers.len()));
                            lowers.push(format!("Lower::Host({interface:?},{name:?},{sig})"));
                        }
                        intrinsic @ (CanonicalFunction::ResourceDrop { resource }
                        | CanonicalFunction::ResourceNew { resource }
                        | CanonicalFunction::ResourceRep { resource }) => {
                            let kind = match intrinsic {
                                CanonicalFunction::ResourceNew { .. } => "New",
                                CanonicalFunction::ResourceRep { .. } => "Rep",
                                _ => "Drop",
                            };
                            let ty = schema.resource_at(resource)?;
                            core[f].push(Symbol::Import(lowers.len()));
                            lowers.push(format!("Lower::{kind}({ty})"));
                        }
                        builtin => {
                            core[f].push(Symbol::Import(lowers.len()));
                            lowers.push(schema.intrinsic(builtin, &core, &mut linker)?);
                        }
                    }
                }
            }
            ComponentExportSection(s) => {
                for exp in s {
                    let exp = exp?;
                    match exp.kind {
                        K::Func => {
                            let func = funcs[exp.index as usize].clone();
                            exports.insert(exp.name.full_name().into_owned(), func.clone());
                            funcs.push(func);
                        }
                        K::Instance => {
                            let group = instances[exp.index as usize].clone();
                            let Interface::Local(members) = &group else {
                                return Err("re-exported imports are unsupported".into());
                            };
                            for (name, func) in members {
                                exports.insert(
                                    format!("{}#{name}", exp.name.full_name()),
                                    func.clone(),
                                );
                            }
                            instances.push(group);
                        }
                        K::Type => type_count += 1,
                        _ => return Err("unsupported component export".into()),
                    }
                }
            }
            ComponentStartSection { .. } => {
                return Err("component start functions are unsupported".into());
            }
            _ => {}
        }
    }
    let mut bindings = String::from("pub mod component {use super::*;\n");
    bindings.push_str(include_str!("component/runtime.in"));
    bindings.push_str(include_str!("component/async.in"));
    bindings.push_str(include_str!("component/future.in"));
    bindings.push_str(include_str!("component/channels.in"));
    bindings.push_str(include_str!("component/preview.in"));
    bindings.push_str(include_str!("component/resources.in"));
    writeln!(
        bindings,
        "static LOCAL_RESOURCES:&[(u32,Option<&str>)]=&{resource_types:?};"
    )?;
    bindings.push_str(include_str!("component/files.in"));
    writeln!(bindings, "static LOWER:&[Lower]=&[{}];", lowers.join(","))?;
    bindings.push_str("static LIFT:&[(&str,(&str,Sig))]=&[");
    for (name, func) in exports {
        let Func::Lifted(binding) = func else {
            return Err("cannot directly export a host function".into());
        };
        writeln!(bindings, "({name:?},{binding}),")?;
    }
    bindings.push_str("];\n}\n");
    Ok(Linked {
        wasm: linker.encode()?,
        bindings,
    })
}

/// Print the world reconstructed from the validated component, with the
/// packages providing imported and exported interfaces included inline.
#[cfg(feature = "wit")]
pub fn wit(input: &Path) -> Result<String, String> {
    let bytes = wat::parse_file(input).map_err(|e| e.to_string())?;
    if !Parser::is_component(&bytes) {
        return Err("expected a WebAssembly component".into());
    }
    let decoded = wit_component::decode(&bytes).map_err(|e| format!("cannot decode WIT: {e:#}"))?;
    let mut printer = wit_component::WitPrinter::default();
    let root = decoded.package();
    let packages = decoded
        .resolve()
        .packages
        .iter()
        .filter_map(|(id, _)| (id != root).then_some(id))
        .collect::<Vec<_>>();
    printer
        .emit_docs(false)
        .print(decoded.resolve(), root, &packages)
        .map_err(|e| format!("cannot print WIT: {e:#}"))?;
    Ok(printer.output.into())
}
