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

mod linker;
use linker::{Exports, Linker, Symbol};
use std::collections::BTreeMap;
use wasmparser::component_types as ct;
use wasmparser::types::Types;

pub(super) struct Linked {
    pub wasm: Vec<u8>,
    pub bindings: String,
}

#[derive(Clone)]
enum Func<'a> {
    Imported(&'a str, &'a str),
    Lifted(String),
}

#[derive(Clone)]
enum Interface<'a> {
    Imported(&'a str),
    Local(BTreeMap<&'a str, Func<'a>>),
}
impl<'a> Interface<'a> {
    fn get(&self, name: &'a str) -> Res<Func<'a>> {
        Ok(match self {
            Self::Imported(iface) => Func::Imported(iface, name),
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
}
impl Schema<'_> {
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
            D::Primitive(PrimitiveValType::ErrorContext) => {
                return Err("async error-context is unsupported".into());
            }
            D::Primitive(p) => format!("T::{p:?}"),
            D::List(elem) => format!("T::List(&{})", sub(elem)?),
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
            D::Own(_) | D::Borrow(_) => "T::Handle".into(),
            D::Flags(names) if names.len() <= 32 => format!("T::Flags({})", names.len()),
            D::Enum(names) => format!("T::Sum(&[T::Unit;{}])", names.len()),
            D::Option(t) => format!("T::Sum(&[T::Unit,{}])", sub(t)?),
            D::Result { ok, err } => format!(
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
        let mut memory = 0;
        let mut realloc = None;
        let mut post = None;
        let mut encoding = 0;
        for option in options {
            use CanonicalOption::*;
            match *option {
                UTF8 => encoding = 0,
                UTF16 => encoding = 1,
                CompactUTF16 => encoding = 2,
                Memory(i) => memory = core[ExternalKind::Memory as usize][i as usize].defined()?,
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
            "Sig{{params:&[{params}],result:{result},memory:{memory},realloc:{realloc:?},post:{post:?},encoding:{encoding}}}"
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
                            .find(|a| a.name == imp.name.0 && a.kind == K::Func)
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
                        exports.insert(exp.name.0, f.clone());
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
    let types =
        Validator::new_with_features(WasmFeatures::default() | WasmFeatures::COMPONENT_MODEL)
            .validate_all(bytes)?;
    let mut schema = Schema {
        types: &types,
        remaining: 65536,
    };
    let mut linker = Linker::default();
    let mut core: [Vec<Symbol>; 5] = Default::default();
    let mut cores: Vec<Exports<'_>> = vec![];
    let mut modules = vec![];
    let mut nested = vec![];
    let mut instances = vec![];
    let mut funcs = vec![];
    let mut lowers = vec![];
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
            ModuleSection {
                unchecked_range, ..
            } => {
                modules.push(&bytes[unchecked_range]);
                depth = 1;
            }
            ComponentSection {
                unchecked_range, ..
            } => {
                nested.push(&bytes[unchecked_range]);
                depth = 1;
            }
            ComponentImportSection(s) => {
                for imp in s {
                    let imp = imp?;
                    match imp.ty {
                        ComponentTypeRef::Func(_) => funcs.push(Func::Imported("", imp.name.0)),
                        ComponentTypeRef::Instance(_) => {
                            instances.push(Interface::Imported(imp.name.0))
                        }
                        ComponentTypeRef::Type(_) => {}
                        _ => return Err("unsupported component import".into()),
                    }
                }
            }
            InstanceSection(s) => {
                for inst in s {
                    let group = match inst? {
                        wasmparser::Instance::FromExports(items) => items
                            .iter()
                            .map(|e| (e.name, core[e.kind as usize][e.index as usize]))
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
                                .map(|e| (e.name.0, funcs[e.index as usize].clone()))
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
                        } => core[kind as usize].push(
                            *cores[instance_index as usize]
                                .get(name)
                                .ok_or("missing linked export")?,
                        ),
                        ComponentAlias::InstanceExport {
                            kind: K::Func,
                            instance_index,
                            name,
                        } => funcs.push(instances[instance_index as usize].get(name)?),
                        ComponentAlias::InstanceExport { kind: K::Type, .. } => {}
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
                            let Func::Imported(interface, name) = funcs[func_index as usize] else {
                                return Err("re-lowering guest functions is unsupported".into());
                            };
                            let sig = schema.signature(func_index, &options, &core, &mut linker)?;
                            core[f].push(Symbol::Import(lowers.len()));
                            lowers.push(format!("({interface:?},{name:?},{sig})"));
                        }
                        CanonicalFunction::ResourceDrop { resource } => {
                            core[f].push(Symbol::Import(lowers.len()));
                            lowers.push(format!(r#"("resource-drop","{resource}",Sig{{params:&[T::Handle],result:T::Unit,memory:0,realloc:None,post:None,encoding:0}})"#));
                        }
                        _ => return Err("unsupported canonical instruction".into()),
                    }
                }
            }
            ComponentExportSection(s) => {
                for exp in s {
                    let exp = exp?;
                    match exp.kind {
                        K::Func => {
                            let func = funcs[exp.index as usize].clone();
                            exports.insert(exp.name.0.to_string(), func.clone());
                            funcs.push(func);
                        }
                        K::Instance => {
                            let group = instances[exp.index as usize].clone();
                            let Interface::Local(members) = &group else {
                                return Err("re-exported imports are unsupported".into());
                            };
                            for (name, func) in members {
                                exports.insert(format!("{}#{name}", exp.name.0), func.clone());
                            }
                            instances.push(group);
                        }
                        K::Type => {}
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
    bindings.push_str(include_str!("component/preview.in"));
    bindings.push_str(include_str!("component/files.in"));
    writeln!(
        bindings,
        "static LOWER:&[(&str,&str,Sig)]=&[{}];",
        lowers.join(",")
    )?;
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
