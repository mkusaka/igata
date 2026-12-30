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
        adjust(i, &self.shifts.memories)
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

fn flat(
    t: TypesRef<'_>,
    ty: C,
    dst: &mut Vec<&'static str>,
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
        dst.push("i32");
        let offset = dst.len();
        for ty in values {
            let mut part = vec![];
            flat(t, ty, &mut part, budget, depth + 1)?;
            for (j, v) in part.into_iter().enumerate() {
                if let Some(prev) = dst.get_mut(offset + j) {
                    if *prev != v {
                        *prev = if matches!(*prev, "i64" | "f64") || matches!(v, "i64" | "f64") {
                            "i64"
                        } else {
                            "i32"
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
        D::Primitive(P::String) | D::Map { .. } | D::List { .. } => dst.extend(["i32", "i32"]),
        D::Primitive(P::S64 | P::U64) => dst.push("i64"),
        D::Primitive(P::F64) => dst.push("f64"),
        D::Primitive(P::F32) => dst.push("f32"),
        D::Tuple(p) => {
            for &v in &p.types {
                flat(t, v, dst, budget, depth + 1)?;
            }
        }
        D::Record(r) => {
            for &v in r.fields.values() {
                flat(t, v, dst, budget, depth + 1)?;
            }
        }
        D::FixedLengthList {
            element, length, ..
        } => {
            for _ in 0..(*length).min(17) {
                flat(t, *element, dst, budget, depth + 1)?;
            }
        }
        D::Option { ty, .. } => cases(vec![*ty])?,
        D::Result { ok, err, .. } => cases(ok.iter().chain(err).copied().collect())?,
        D::Variant(v) => cases(v.cases.values().filter_map(|c| c.ty).collect())?,
        D::Flags(names) if names.is_empty() => {}
        _ => dst.push("i32"),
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
        flat(t, *ty, &mut params, &mut budget, 0)?;
    }
    let params = if params.len() > 16 {
        "i32".into()
    } else {
        params.join(" ")
    };
    let mut results = Vec::new();
    if !t[id].async_
        && let Some(ty) = t[id].result
    {
        flat(t, ty, &mut results, &mut budget, 0)?;
    }
    let results = if results.len() > 1 {
        "i32".into()
    } else {
        results.join(" ")
    };
    let c = t.module_count();
    let i = t.core_instance_count();
    let f = t.function_count();
    let m = t.memory_count();
    scope.modules.push(c - scope.modules.len() as u32);
    scope.instances.push(i - scope.instances.len() as u32);
    scope.funcs.extend([f - scope.funcs.len() as u32; 2]);
    scope.memories.push(m - scope.memories.len() as u32);
    let body = wat::parse_str(format!(
        r#"(module
            (memory (export "m") 1)
            (func (export "r") (param i32 i32 i32 i32) (result i32) unreachable)
            (func (export "f") (param {params}) (result {results}) unreachable))"#
    ))?;
    let mut bytes = e::Component::new();
    bytes.section(&e::RawSection { id: 1, data: &body });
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
                if let CanonicalFunction::Lift { options, .. } = op?
                    && candidate(&options)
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
    let mut v = Validator::new_with_features(features());
    let mut keep = BTreeMap::new();
    let mut remap = Remap::default();
    let mut output = vec![];
    let mut stack = vec![];
    let mut module = false;
    for payload in parser.parse_all(bytes) {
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
                remap.parse_component_payload(&mut temp, p, bytes)?;
                let buf = temp.finish();
                feed(&mut v, &buf)?;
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
