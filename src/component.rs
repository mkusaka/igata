//! Validate a component before selecting a nested core module. Module indices
//! here enumerate definitions in binary order, excluding imported modules.
use super::*;
pub(super) fn modules(bytes: &[u8]) -> Res<Vec<&[u8]>> {
    if !Parser::is_component(bytes) {
        return Err("expected a WebAssembly component".into());
    }
    if Validator::new_with_features(features())
        .validate_all(bytes)
        .is_err()
    {
        link(bytes, false)?;
    }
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
mod core_link;
pub(crate) mod draft;
mod linker;
mod result_types;
pub use core_link::{CoreStore, link_core, link_core_store};
fn features() -> WasmFeatures {
    WasmFeatures::default()
        | WasmFeatures::COMPONENT_MODEL
        | core_features()
        | WasmFeatures::CM_THREADING
        | WasmFeatures::CM_VALUES
        | WasmFeatures::CM_ASYNC
        | WasmFeatures::CM_ASYNC_STACKFUL
        | WasmFeatures::CM_FORWARD
        | WasmFeatures::CM_MAP
        | WasmFeatures::CM_GC
        | WasmFeatures::CM_FIXED_LENGTH_LISTS
        | WasmFeatures::CM_CANON_NAMES
        | WasmFeatures::CM_ACCESSORS
        | WasmFeatures::CM64
        | WasmFeatures::CM_MORE_ASYNC_BUILTINS
        | WasmFeatures::CM_ERROR_CONTEXT
        | WasmFeatures::CM_NESTED_NAMES
}
use gc_lift::Types;
use linker::{Exports, Linker, Symbol};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use wasmparser::component_types as ct;

// Exact function references share the function index space.
fn core_space(kind: ExternalKind) -> usize {
    match kind {
        ExternalKind::FuncExact => ExternalKind::Func as usize,
        _ => kind as usize,
    }
}

pub(super) struct Linked {
    pub overlay: draft::Overlay,
    pub wasm: Vec<u8>,
    pub bindings: String,
    pub threads: bool,
}

#[derive(Clone)]
enum LinkedItem<'a> {
    Module(&'a [u8]),
    Component(graph::Definition<'a>),
    Imported(Cow<'a, str>, Cow<'a, str>),
    Lifted(usize),
    Resource(u32),
    Value(usize),
}

#[derive(Clone)]
enum Interface<'a> {
    Imported(Cow<'a, str>),
    Local(BTreeMap<Cow<'a, str>, LinkedItem<'a>>),
}
impl<'a> Interface<'a> {
    fn get(&self, name: &'a str) -> Res<LinkedItem<'a>> {
        Ok(match self {
            Self::Imported(iface) => LinkedItem::Imported(iface.clone(), name.into()),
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
    witness: usize,
    resources: BTreeMap<ct::ResourceId, u32>,
    wide_resources: BTreeSet<u32>,
    lift_borrows: bool,
    channels: BTreeMap<u32, String>,
    results: result_types::Identities<'a>,
    owner: u32,
}
impl Schema<'_> {
    fn resource(&mut self, ty: ct::AliasableResourceId) -> u32 {
        let n = (self.owner << 20) | self.resources.len() as u32;
        *self.resources.entry(ty.resource()).or_insert(n)
    }
    fn resource_type(&mut self, index: u32) -> Option<u32> {
        match self.types.component_any_type_at(index) {
            ct::ComponentAnyTypeId::Resource(ty) => Some(self.resource(ty)),
            _ => None,
        }
    }
    fn bind_resource(&mut self, index: u32, identity: u32) -> Res<()> {
        let ct::ComponentAnyTypeId::Resource(ty) = self.types.component_any_type_at(index) else {
            return Err("resource alias mismatch".into());
        };
        if self
            .resources
            .insert(ty.resource(), identity)
            .is_some_and(|old| old != identity)
        {
            return Err("inconsistent component resource identity".into());
        }
        Ok(())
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
            D::Future { ty, .. } | D::Stream { ty, .. } => {
                let future = matches!(def, D::Future { .. });
                let kind = if future { "Future" } else { "Stream" };
                let item = self.optional(ty, depth)?;
                let element = self.result_id(ty);
                let id = self.results.channel(future, element);
                let descriptor = format!("T::{kind}((&{item},{id}))");
                self.channels.insert(id, descriptor.clone());
                descriptor
            }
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
            D::Borrow(id) => {
                if self.lift_borrows
                    && self.types.shifts.reps.get(&id.resource()) == Some(&gc_handles::ANY)
                {
                    return Err("a local reference borrow requires a GC lift".into());
                }
                let kind = self.resource(id);
                let wide = self.lift_borrows && self.wide_resources.contains(&kind);
                format!("T::Borrow(({kind},{wide}))")
            }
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
        core_index: u32,
        func: u32,
        options: &[CanonicalOption],
        core: &[Vec<Symbol>; 5],
        linker: &mut Linker,
        lower: bool,
    ) -> Res<String> {
        let id = self.types.component_function_at(func);
        let sig = &self.types[id];
        let gc = options.contains(&CanonicalOption::Gc);
        let plan = if gc {
            linker.gc_abi = true;
            let limit = if lower {
                self.types.funcs()
            } else {
                core[ExternalKind::Func as usize].len() as u32
            };
            Some(self.check_gc_call(func, core_index, options, lower, limit)?)
        } else {
            None
        };
        self.lift_borrows = !lower && !gc;
        let params = sig
            .params
            .iter()
            .map(|(_, ty)| self.ty(*ty, 0))
            .collect::<Res<Vec<_>>>()?
            .join(",");
        self.lift_borrows = false;
        let result = self.optional(sig.result, 0)?;
        let value = sig.result;
        let async_type = sig.async_;
        let mut sig = Self::descriptor(params, result, options, core, linker, gc)?;
        if async_type && !options.contains(&CanonicalOption::Async) {
            sig = format!("Sig{{async_type:true,..{sig}}}");
        }
        if !lower && options.contains(&CanonicalOption::Async) {
            sig = self.stamp_result(value, sig);
        }
        Ok(match plan {
            Some(plan) => plan.apply(sig),
            None => sig,
        })
    }
    fn descriptor(
        params: String,
        result: String,
        options: &[CanonicalOption],
        core: &[Vec<Symbol>; 5],
        linker: &mut Linker,
        gc: bool,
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
                // Channel and error-context builtins retain their memory
                // buffers even when a GC core signature was requested.
                CoreType(_) | Gc => {}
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
            }
        }
        linker.compact_strings |= gc && encoding == 2;
        let word = if has_memory && linker.memory64[memory as usize] {
            8
        } else {
            4
        };
        Ok(format!(
            "Sig{{params:&[{params}],result:{result},result_id:0,memory:{memory},word:{word},realloc:{realloc:?},post:{post:?},encoding:{encoding},has_memory:{has_memory},gc:{gc},input:&[],output:Form::One,spill:false,reuse:false,packed:false,async_type:{async_},async_:{async_},callback:{callback:?}}}"
        ))
    }
}

mod gc_array;
mod gc_builtins;
mod gc_compact;
mod gc_handles;
mod gc_infer;
mod gc_lift;
mod gc_maps;
mod gc_shapes;
mod gc_validate;
pub(crate) mod gc_wait;
mod graph;
mod imports;
pub use imports::bind_imports;
fn gc_extension(err: &BinaryReaderError) -> bool {
    err.message()
        .contains("GC lowering for component `map` type")
}

/// Decode either a component binary or text, including draft GC waitables.
pub fn read_component(input: &Path) -> Result<Vec<u8>, String> {
    let (bytes, _) = super::half_text::read(input).map_err(|e| e.to_string())?;
    if !Parser::is_component(&bytes) {
        return Err("expected a WebAssembly component".into());
    }
    Ok(bytes)
}

pub(super) fn link(bytes: &[u8], legacy_shared: bool) -> Res<Linked> {
    let decoded = gc_wait::decode(bytes)?;
    let bytes = decoded.as_ref();
    match link_inner(bytes, legacy_shared) {
        Err(err)
            if err
                .downcast_ref::<BinaryReaderError>()
                .is_some_and(gc_extension) =>
        {
            link_inner(&gc_maps::normalize(bytes)?, legacy_shared)
        }
        result => result,
    }
}

fn link_inner(bytes: &[u8], legacy_shared: bool) -> Res<Linked> {
    let (normalized, drafts) = draft::prepare(bytes)?;
    let bytes = normalized.as_ref();
    let mut graph = graph::Graph::with_legacy_shared_draft(legacy_shared);
    let exports = graph.build(bytes)?;
    let graph::Graph {
        linker,
        resource_types,
        object_types,
        forwards,
        starts,
        threads,
        lowers,
        lifts,
        channels,
        ..
    } = graph;
    let mut bindings = String::from("pub mod component {use super::*;\n");
    let gc = linker.gc_abi;
    let compact = linker.compact_strings;
    let (wasm, overlay) = linker.encode_drafts(&drafts)?;
    gc_shapes::emit(
        if gc { &wasm } else { &[] },
        lifts.len(),
        lowers.len(),
        compact,
        &mut bindings,
    )?;
    bindings.push_str(include_str!("component/runtime.in"));
    bindings.push_str(include_str!("component/gc.in"));
    bindings.push_str(include_str!("component/bridge.in"));
    bindings.push_str(include_str!("component/start.in"));
    bindings.push_str(include_str!("component/thread.in"));
    bindings.push_str(include_str!("component/agents.in"));
    writeln!(bindings, "static STARTS:&[Init]=&[{}];", starts.join(","))?;
    bindings.push_str(include_str!("component/async.in"));
    bindings.push_str(include_str!("component/future.in"));
    bindings.push_str(include_str!("component/channels.in"));
    bindings.push_str(include_str!("component/preview.in"));
    bindings.push_str(include_str!("component/resources.in"));
    writeln!(bindings, "static OBJECT_TYPES:&[u32]=&{object_types:?};")?;
    writeln!(
        bindings,
        "static LOCAL_RESOURCES:&[(u32,bool,Option<&str>)]=&{resource_types:?};"
    )?;
    bindings.push_str(include_str!("component/files.in"));
    writeln!(
        bindings,
        "static CHANNELS:&[T]=&[{}];",
        channels.into_values().collect::<Vec<_>>().join(",")
    )?;
    writeln!(bindings, "static LOWER:&[Lower]=&[{}];", lowers.join(","))?;
    writeln!(
        bindings,
        "static LIFT:&[(u32,&str,Sig)]=&[{}];",
        lifts.join(",")
    )?;
    writeln!(
        bindings,
        "static FORWARDS:&[(usize,&str,&str)]=&{forwards:?};"
    )?;
    let mut values = Vec::new();
    let mut modules = Vec::new();
    let mut components = Vec::new();
    bindings.push_str("static EXPORTED:&[(&str,usize)]=&[");
    for (name, func) in exports {
        match func {
            LinkedItem::Module(_) => modules.push(name),
            LinkedItem::Component(_) => components.push(name),
            LinkedItem::Value(slot) => values.push((name, slot)),
            LinkedItem::Resource(_) => {}
            LinkedItem::Lifted(binding) => writeln!(bindings, "({name:?},{binding}),")?,
            LinkedItem::Imported(..) => return Err("unresolved forwarded function".into()),
        }
    }
    writeln!(
        bindings,
        "];\nstatic VALUES:&[(&str,usize)]=&{values:?};\n\
         pub static MODULE_EXPORTS:&[&str]=&{modules:?};\n\
         pub static COMPONENT_EXPORTS:&[&str]=&{components:?};\n}}"
    )?;
    Ok(Linked {
        overlay,
        wasm,
        threads,
        bindings,
    })
}

#[cfg(feature = "wit")]
mod wit_exports;

/// Print the world reconstructed from the validated component, with the
/// packages providing imported and exported interfaces included inline.
#[cfg(feature = "wit")]
pub fn wit(input: &Path) -> Result<String, String> {
    let bytes = read_component(input)?;
    let decoded = match wit_component::decode(&bytes) {
        Ok(decoded) => decoded,
        Err(original) => {
            // The validation views for draft event and array signatures
            // preserve all component-level names and function types.
            link(&bytes, false).map_err(|e| format!("cannot decode WIT: {e}"))?;
            let raw = gc_wait::decode(&bytes).map_err(|e| e.to_string())?;
            let view = gc_builtins::project(&raw, false).map_err(|e| e.to_string())?;
            let bytes = view.as_ref().map_or(raw.as_ref(), |v| v.0.as_slice());
            let lifted = gc_lift::project(bytes).ok().flatten();
            let bytes = lifted.as_ref().map_or(bytes, |v| v.0.as_slice());
            let interface = wit_exports::project(bytes).map_err(|e| e.to_string())?;
            let bytes = interface
                .as_ref()
                .map_or(bytes, |(view, _)| view.as_slice());
            let mut decoded = match wit_component::decode(bytes) {
                Ok(decoded) => decoded,
                Err(e)
                    if e.downcast_ref::<BinaryReaderError>()
                        .is_some_and(gc_extension) =>
                {
                    gc_maps::wit(bytes).map_err(|e| format!("cannot decode WIT: {e}"))?
                }
                Err(_) => {
                    let compact = gc_compact::project(bytes)
                        .map_err(|_| format!("cannot decode WIT: {original:#}"))?;
                    wit_component::decode(&compact.bytes)
                        .map_err(|e| format!("cannot decode WIT: {e:#}"))?
                }
            };
            if let Some((_, name)) = interface {
                wit_exports::restore(&mut decoded, name)?;
            }
            decoded
        }
    };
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
