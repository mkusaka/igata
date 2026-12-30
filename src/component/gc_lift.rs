//! Async GC lifts return a callback status or nothing, independent of the
//! task result. The pinned validator instead requires a direct GC result.
//! Validate the original signature separately and preserve the function type
//! in its surrounding component via a validation-only linear lift. This
//! also handles flattened record and tuple slots on synchronous lifts.
use super::*;
use ct::{ComponentDefinedType as D, ComponentValType as C};
use wasm_encoder::{
    self as e,
    reencode::{Reencode, ReencodeComponent},
};
use wasmparser::{PrimitiveValType as P, types::TypesRef};

#[derive(Default)]
pub(super) struct Scope {
    modules: Vec<u32>,
    instances: Vec<u32>,
    funcs: Vec<u32>,
    memories: Vec<u32>,
    start: u64,
    pub reps: BTreeMap<ct::ResourceId, ValType>,
}
impl Scope {
    pub fn memory(&self, i: u32) -> u32 {
        adjust(i, &self.memories)
    }

    pub fn record_reps(
        &mut self,
        t: TypesRef<'_>,
        s: &ComponentTypeSectionReader<'_>,
        reps: &mut impl Iterator<Item = ValType>,
    ) -> Res<()> {
        let base = t
            .component_type_count()
            .checked_sub(s.count())
            .ok_or("missing resource types")?;
        for (index, ty) in s.clone().into_iter().enumerate() {
            if let ComponentType::Resource { rep, .. } = ty?
                && let ct::ComponentAnyTypeId::Resource(id) =
                    t.component_any_type_at(base + index as u32)
            {
                self.reps.insert(id.resource(), reps.next().unwrap_or(rep));
            }
        }
        Ok(())
    }
}
pub(super) struct Types {
    pub raw: wasmparser::types::Types,
    pub shifts: Scope,
}
impl std::ops::Deref for Types {
    type Target = wasmparser::types::Types;
    fn deref(&self) -> &Self::Target {
        &self.raw
    }
}
impl Types {
    pub fn func(&self, i: u32) -> wasmparser::types::CoreTypeId {
        self.raw
            .as_ref()
            .core_function_at(adjust(i, &self.shifts.funcs))
    }
    pub fn funcs(&self) -> u32 {
        self.raw.as_ref().function_count() - self.shifts.funcs.len() as u32
    }
    pub fn memory(&self, i: u32) -> u32 {
        self.shifts.memory(i)
    }
}
#[derive(Default)]
struct Remap(Vec<Scope>);
fn adjust(index: u32, points: &[u32]) -> u32 {
    index.saturating_add(points.partition_point(|&i| i <= index) as u32)
}
impl Reencode for Remap {
    type Error = std::convert::Infallible;
    fn function_index(&mut self, i: u32) -> Result<u32, e::reencode::Error<Self::Error>> {
        Ok(adjust(i, &self.0.last().unwrap().funcs))
    }
    fn memory_index(&mut self, i: u32) -> Result<u32, e::reencode::Error<Self::Error>> {
        Ok(adjust(i, &self.0.last().unwrap().memories))
    }
}
impl ReencodeComponent for Remap {
    fn instance_index(&mut self, index: u32) -> u32 {
        adjust(index, &self.0.last().unwrap().instances)
    }
    fn module_index(&mut self, index: u32) -> u32 {
        adjust(index, &self.0.last().unwrap().modules)
    }
    fn outer_module_index(&mut self, count: u32, index: u32) -> u32 {
        if let Some(i) = self.0.len().checked_sub(count as usize + 1) {
            adjust(index, &self.0[i].modules)
        } else {
            u32::MAX
        }
    }
}

use e::ValType::{F32, F64, I32, I64};
fn flat(
    scope: &Scope,
    t: TypesRef<'_>,
    ty: C,
    dst: &mut Vec<e::ValType>,
    budget: &mut usize,
    depth: usize,
) -> Res<()> {
    if dst.len() > 16 {
        return Ok(());
    }
    if depth > 48 || *budget == 0 {
        return Err("GC proxy parameter complexity limit".into());
    }
    *budget -= 1;
    let primitive;
    let d = match ty {
        C::Primitive(p) => {
            primitive = D::Primitive(p);
            &primitive
        }
        C::Type(id) => &t[id],
    };
    let mut cases = |values: Vec<C>| -> Res<()> {
        dst.push(I32);
        let offset = dst.len();
        for ty in values {
            let mut part = vec![];
            flat(scope, t, ty, &mut part, budget, depth + 1)?;
            for (j, v) in part.into_iter().enumerate() {
                if let Some(prev) = dst.get_mut(offset + j) {
                    if *prev != v {
                        *prev = if matches!(*prev, I64 | F64) || matches!(v, I64 | F64) {
                            I64
                        } else {
                            I32
                        };
                    }
                } else {
                    dst.push(v)
                }
            }
        }
        Ok(())
    };
    match d {
        D::Primitive(P::String) | D::Map { .. } | D::List { .. } => dst.extend([I32, I32]),
        D::Primitive(P::S64 | P::U64) => dst.push(I64),
        D::Primitive(P::F64) => dst.push(F64),
        D::Primitive(P::F32) => dst.push(F32),
        D::Borrow(r) if scope.reps.get(&r.resource()) == Some(&ValType::I64) => dst.push(I64),
        D::Tuple(p) => {
            for &v in &p.types {
                flat(scope, t, v, dst, budget, depth + 1)?;
            }
        }
        D::Record(r) => {
            for &v in r.fields.values() {
                flat(scope, t, v, dst, budget, depth + 1)?;
            }
        }
        D::FixedLengthList {
            element, length, ..
        } => {
            for _ in 0..(*length).min(17) {
                flat(scope, t, *element, dst, budget, depth + 1)?;
            }
        }
        D::Option { ty, .. } => cases(vec![*ty])?,
        D::Result { ok, err, .. } => cases(ok.iter().chain(err).copied().collect())?,
        D::Variant(v) => cases(v.cases.values().filter_map(|c| c.ty).collect())?,
        D::Flags(names) if names.is_empty() => {}
        _ => dst.push(I32),
    }
    Ok(())
}

fn proxy(t: TypesRef<'_>, ty: u32, scope: &mut Scope) -> Res<Vec<u8>> {
    if ty >= t.component_type_count() {
        return Err("unknown async GC function type".into());
    }
    let ct::ComponentAnyTypeId::Func(id) = t.component_any_type_at(ty) else {
        return Err("expected an async GC function type".into());
    };
    let mut params = Vec::new();
    let mut budget = 65536;
    for (_, ty) in &t[id].params {
        flat(scope, t, *ty, &mut params, &mut budget, 0)?;
    }
    if params.len() > 16 {
        params = vec![I32];
    }
    let mut results = Vec::new();
    if !t[id].async_
        && let Some(ty) = t[id].result
    {
        flat(scope, t, ty, &mut results, &mut budget, 0)?;
    }
    if results.len() > 1 {
        results = vec![I32];
    }
    let c = t.module_count();
    let i = t.core_instance_count();
    let f = t.function_count();
    let m = t.memory_count();
    scope.modules.push(c - scope.modules.len() as u32);
    scope.instances.push(i - scope.instances.len() as u32);
    scope.funcs.extend([f - scope.funcs.len() as u32; 2]);
    scope.memories.push(m - scope.memories.len() as u32);
    let mut module = e::Module::new();
    let mut types = e::TypeSection::new();
    types.ty().function([I32; 4], [I32]);
    types.ty().function(params, results);
    module.section(&types);
    let mut functions = e::FunctionSection::new();
    functions.function(0).function(1);
    module.section(&functions);
    let mut memories = e::MemorySection::new();
    memories.memory(e::MemoryType {
        minimum: 1,
        maximum: None,
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    module.section(&memories);
    let mut exports = e::ExportSection::new();
    exports
        .export("m", e::ExportKind::Memory, 0)
        .export("r", e::ExportKind::Func, 0)
        .export("f", e::ExportKind::Func, 1);
    module.section(&exports);
    let mut code = e::CodeSection::new();
    let mut body = e::Function::new([]);
    body.instruction(&e::Instruction::Unreachable)
        .instruction(&e::Instruction::End);
    code.function(&body).function(&body);
    module.section(&code);
    let mut bytes = e::Component::new();
    bytes.section(&e::ModuleSection(&module));
    let mut instances = e::InstanceSection::new();
    instances.instantiate(c, [] as [(&str, e::ModuleArg); 0]);
    bytes.section(&instances);
    let mut aliases = e::ComponentAliasSection::new();
    for (kind, name) in [
        (e::ExportKind::Func, "r"),
        (e::ExportKind::Func, "f"),
        (e::ExportKind::Memory, "m"),
    ] {
        aliases.alias(e::Alias::CoreInstanceExport {
            instance: i,
            kind,
            name,
        });
    }
    bytes.section(&aliases);
    let mut lift = e::CanonicalFunctionSection::new();
    let mut options = vec![
        e::CanonicalOption::Memory(m),
        e::CanonicalOption::Realloc(f),
    ];
    if t[id].async_ {
        options.push(e::CanonicalOption::Async);
    }
    lift.lift(f + 1, ty, options);
    bytes.section(&lift);
    Ok(bytes.finish())
}

pub(super) fn candidate(options: &[CanonicalOption]) -> bool {
    options.contains(&CanonicalOption::Gc)
}
fn feed(v: &mut Validator, bytes: &[u8]) -> Res<()> {
    let mut p = Parser::new(0);
    p.set_features(features());
    let mut depth = 0;
    for item in p.parse_all(bytes) {
        let item = item?;
        match item {
            Payload::Version { .. } => {
                depth += 1;
                if depth == 1 {
                    continue;
                }
            }
            Payload::End(_) => {
                depth -= 1;
                if depth == 0 {
                    continue;
                }
            }
            _ => {}
        }
        v.payload(&item)?;
    }
    Ok(())
}
pub(super) type View = (Vec<u8>, BTreeMap<u64, Scope>);
pub(super) fn project(bytes: &[u8]) -> Res<Option<View>> {
    let mut parser = Parser::new(0);
    parser.set_features(features());
    let mut found = false;
    'find: for item in parser.clone().parse_all(bytes) {
        if let Payload::ComponentCanonicalSection(s) = item? {
            for op in s {
                let op = op?;
                if matches!(&op,CanonicalFunction::Lift {options,..} if candidate(options))
                    || gc_builtins::inferred(&op).is_some()
                {
                    found = true;
                    break 'find;
                }
            }
        }
    }
    if !found {
        return Ok(None);
    }
    walk(parser, bytes, None, &[])
}

// A GC lift may precede a constructor or resource builtin whose signature
// depends on a 64-bit alias. Resolve widths in the same projected environment.
pub(super) fn widths(bytes: &[u8], count: usize, reps: &[ValType]) -> Res<Vec<u8>> {
    let mut parser = Parser::new(0);
    parser.set_features(features());
    let mut widths = Vec::with_capacity(count);
    walk(parser, bytes, Some((&mut widths, count)), reps)?;
    Ok(widths)
}

fn walk(
    parser: Parser,
    bytes: &[u8],
    mut widths: Option<(&mut Vec<u8>, usize)>,
    reps: &[ValType],
) -> Res<Option<View>> {
    let mut v = Validator::new_with_features(features());
    let mut reps = reps.iter().copied();
    let mut keep = BTreeMap::new();
    let mut remap = Remap::default();
    let mut output = vec![];
    let mut stack = vec![];
    let mut module = false;
    for payload in parser.parse_all(bytes) {
        if widths.as_ref().is_some_and(|(w, n)| w.len() == *n) {
            return Ok(None);
        }
        let p = payload?;
        if module {
            v.payload(&p)?;
            if matches!(p, Payload::End(_)) {
                module = false;
            }
            continue;
        }
        match p {
            Payload::Version { ref range, .. } => {
                v.payload(&p)?;
                remap.0.push(Scope {
                    start: range.start,
                    ..Default::default()
                });
                output.extend_from_slice(&bytes[..8]);
            }
            Payload::ComponentSection { .. } => {
                v.payload(&p)?;
                stack.push(std::mem::take(&mut output));
            }
            Payload::End(_) => {
                v.payload(&p)?;
                let scope = remap.0.pop().ok_or("unexpected GC scope end")?;
                keep.insert(scope.start, scope);
                if let Some(mut parent) = stack.pop() {
                    parent.push(4);
                    e::Encode::encode(&output.as_slice(), &mut parent);
                    output = parent;
                }
            }
            Payload::ComponentCanonicalSection(s) => {
                for op in s {
                    let op = op?;
                    if let CanonicalFunction::Lift {
                        type_index,
                        ref options,
                        ..
                    } = op
                        && candidate(options)
                    {
                        let stub = proxy(
                            v.types(0).ok_or("missing GC component")?,
                            type_index,
                            remap.0.last_mut().unwrap(),
                        )?;
                        feed(&mut v, &stub)?;
                        output.extend_from_slice(&stub[8..]);
                    } else if let Some(options) = gc_builtins::inferred(&op) {
                        let types = v.types(0).ok_or("missing inferred GC scope")?;
                        let scope = remap.0.last_mut().ok_or("missing inferred GC scope")?;
                        let stub = gc_infer::witness(types, &op, options)?;
                        scope
                            .modules
                            .push(types.module_count() - scope.modules.len() as u32);
                        scope
                            .instances
                            .push(types.core_instance_count() - scope.instances.len() as u32);
                        feed(&mut v, &stub)?;
                        output.extend_from_slice(&stub[8..]);
                    } else {
                        let mut section = e::CanonicalFunctionSection::new();
                        remap.parse_component_canonical(&mut section, op)?;
                        let mut temp = e::Component::new();
                        temp.section(&section);
                        let buf = temp.finish();
                        feed(&mut v, &buf)?;
                        output.extend_from_slice(&buf[8..]);
                    }
                }
            }
            Payload::ComponentAliasSection(_)
            | Payload::InstanceSection(_)
            | Payload::ComponentTypeSection(_)
            | Payload::ComponentInstanceSection(_)
            | Payload::ComponentExportSection(_) => {
                let mut temp = e::Component::new();
                let mut wide = 0;
                if let Some((out, _)) = &mut widths
                    && let Payload::ComponentAliasSection(items) = &p
                    && let Some(suffix) = gc_array::constructor(items)
                {
                    wide = gc_array::wide(
                        suffix,
                        v.types(0).ok_or("missing constructor types")?,
                        remap.0.last().ok_or("unknown constructor scope")?,
                    )?;
                    out.push(wide);
                }
                let decls = match &p {
                    Payload::ComponentTypeSection(s) => Some(s.clone()),
                    _ => None,
                };
                remap.parse_component_payload(&mut temp, p, bytes)?;
                let mut buf = temp.finish();
                if wide != 0 {
                    *buf.last_mut().ok_or("empty constructor alias")? = b'0' + wide;
                }
                feed(&mut v, &buf)?;
                if let Some(s) = decls {
                    remap.0.last_mut().ok_or("unknown component")?.record_reps(
                        v.types(0).ok_or("missing component types")?,
                        &s,
                        &mut reps,
                    )?;
                }
                output.extend_from_slice(&buf[8..]);
            }
            _ => {
                module = matches!(p, Payload::ModuleSection { .. });
                v.payload(&p)?;
                let (id, r) = p.as_section().ok_or("unknown component section")?;
                output.push(id);
                e::Encode::encode(&&bytes[r.start as usize..r.end as usize], &mut output);
            }
        }
    }
    Ok(Some((output, keep)))
}
