//! Derive draft GC lower and builtin signatures directly from validated
//! component types. A private module supplies the derived core function
//! during validation. Generated guests only contain their own modules.
use super::*;
use ct::{ComponentDefinedType as D, ComponentValType as C};
use wasm_encoder::{self as e, StorageType as S, ValType as V};
use wasmparser::{PrimitiveValType as P, types::TypesRef};

struct Builder<'a> {
    t: TypesRef<'a>,
    defs: e::TypeSection,
    next: u32,
    remaining: usize,
    encoding: CanonicalOption,
}
fn reference(heap_type: e::HeapType) -> V {
    V::Ref(e::RefType {
        nullable: false,
        heap_type,
    })
}
fn field(element_type: S, mutable: bool) -> e::FieldType {
    e::FieldType {
        element_type,
        mutable,
    }
}
fn discriminant(n: usize) -> S {
    match n {
        ..=256 => S::I8,
        257..=65536 => S::I16,
        _ => S::Val(V::I32),
    }
}

impl Builder<'_> {
    fn check(&mut self, depth: usize) -> Res<()> {
        if self.remaining == 0 || depth > 48 {
            return Err("inferred GC signature exceeds limits".into());
        }
        self.remaining -= 1;
        Ok(())
    }
    fn allocate(&mut self) -> V {
        let id = self.next;
        self.next += 1;
        reference(e::HeapType::Concrete(id))
    }
    fn array(&mut self, elem: S, mutable: bool) -> V {
        self.defs.ty().array(&elem, mutable);
        self.allocate()
    }
    fn cell(&mut self, t: C) -> Res<V> {
        let mut s = self.storage(t, 0)?;
        if let S::Val(V::Ref(r)) = &mut s {
            r.nullable = true;
        }
        self.defs.ty().struct_([field(s, true)]);
        Ok(self.allocate())
    }
    fn product(&mut self, parts: impl Iterator<Item = C>, depth: usize) -> Res<V> {
        let mut fields = Vec::new();
        for t in parts {
            fields.push(field(self.storage(t, depth + 1)?, false));
        }
        self.defs.ty().struct_(fields);
        Ok(self.allocate())
    }
    fn variant(&mut self, cases: impl ExactSizeIterator<Item = Option<C>>, depth: usize) -> Res<V> {
        let tag = field(discriminant(cases.len()), false);
        let mut all = vec![vec![tag]];
        for c in cases {
            self.check(depth)?;
            let mut fields = vec![tag];
            if let Some(t) = c {
                fields.push(field(self.storage(t, depth + 1)?, false));
            }
            all.push(fields);
        }
        let base = self.next;
        self.next += all.len() as u32;
        self.defs
            .ty()
            .rec(all.into_iter().enumerate().map(|(i, fields)| e::SubType {
                is_final: i != 0,
                supertype_idxs: if i == 0 { vec![] } else { vec![base] },
                composite_type: e::CompositeType {
                    shared: false,
                    descriptor: None,
                    describes: None,
                    inner: e::CompositeInnerType::Struct(e::StructType {
                        fields: fields.into(),
                    }),
                },
            }));
        Ok(reference(e::HeapType::Concrete(base)))
    }
    fn storage(&mut self, t: C, depth: usize) -> Res<S> {
        self.check(depth)?;
        let types = self.t;
        let primitive;
        let d = match t {
            C::Primitive(p) => {
                primitive = D::Primitive(p);
                &primitive
            }
            C::Type(id) => &types[id],
        };
        let v = match d {
            D::Primitive(P::Bool | P::S8 | P::U8) => return Ok(S::I8),
            D::Primitive(P::S16 | P::U16) => return Ok(S::I16),
            D::Primitive(P::S32 | P::U32 | P::Char) | D::Stream { .. } | D::Future { .. } => V::I32,
            D::Primitive(P::S64 | P::U64) => V::I64,
            D::Primitive(P::F32) => V::F32,
            D::Primitive(P::F64) => V::F64,
            D::Primitive(P::String) => match self.encoding {
                CanonicalOption::CompactUTF16 => reference(e::HeapType::Abstract {
                    shared: false,
                    ty: e::AbstractHeapType::Array,
                }),
                CanonicalOption::UTF16 => self.array(S::I16, false),
                _ => self.array(S::I8, false),
            },
            D::Own(_) | D::Borrow(_) | D::Primitive(P::ErrorContext) => {
                reference(e::HeapType::EXTERN)
            }
            D::Enum(names) => return Ok(discriminant(names.len())),
            D::Flags(names) => {
                return Ok(match names.len() {
                    ..=8 => S::I8,
                    9..=16 => S::I16,
                    _ => S::Val(V::I32),
                });
            }
            D::List { element, .. } | D::FixedLengthList { element, .. } => {
                let elem = self.storage(*element, depth + 1)?;
                self.array(elem, false)
            }
            D::Map { key, value, .. } => {
                let pair = self.product([*key, *value].into_iter(), depth + 1)?;
                self.array(S::Val(pair), false)
            }
            D::Tuple(t) => self.product(t.types.iter().copied(), depth)?,
            D::Record(r) => self.product(r.fields.values().copied(), depth)?,
            D::Variant(v) => self.variant(v.cases.values().map(|c| c.ty), depth)?,
            D::Option { ty, .. } => self.variant([None, Some(*ty)].into_iter(), depth)?,
            D::Result { ok, err, .. } => self.variant([*ok, *err].into_iter(), depth)?,
        };
        Ok(S::Val(v))
    }
    // Postpone emitting storage types until the width is known. A spilled
    // signature never needs definitions for the discarded flat candidate.
    fn flat(
        &mut self,
        t: C,
        dst: &mut Vec<(C, usize)>,
        depth: usize,
        limit: usize,
    ) -> Res<()> {
        self.check(depth)?;
        let types = self.t;
        if let C::Type(id) = t {
            match &types[id] {
                D::Record(r) => {
                    for &part in r.fields.values() {
                        self.flat(part, dst, depth + 1, limit)?;
                        if dst.len() > limit {
                            break;
                        }
                    }
                    return Ok(());
                }
                D::Tuple(r) => {
                    for &part in &r.types {
                        self.flat(part, dst, depth + 1, limit)?;
                        if dst.len() > limit {
                            break;
                        }
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        dst.push((t, depth));
        Ok(())
    }
    fn result(&mut self, t: Option<C>, out: &mut Vec<V>) -> Res<()> {
        if let Some(t) = t {
            let mut leaves = Vec::new();
            self.flat(t, &mut leaves, 0, 16)?;
            if leaves.len() > 16 {
                out.push(self.storage(t, 0)?.unpack());
            } else {
                for (ty, depth) in leaves {
                    out.push(self.storage(ty, depth)?.unpack());
                }
            }
        }
        Ok(())
    }
    fn defined(&self, index: u32) -> Res<ct::ComponentDefinedTypeId> {
        if index < self.t.component_type_count()
            && let ct::ComponentAnyTypeId::Defined(id) = self.t.component_any_type_at(index)
        {
            return Ok(id);
        }
        Err("invalid inferred GC type".into())
    }
    fn signature(&mut self, op: &CanonicalFunction, asynchronous: bool) -> Res<(Vec<V>, Vec<V>)> {
        use CanonicalFunction::*;
        let types = self.t;
        let (mut args, mut results) = (vec![], vec![]);
        match *op {
            Lower { func_index, .. } => {
                if func_index >= types.component_function_count() {
                    return Err("unknown inferred GC function".into());
                }
                let sig = &types[types.component_function_at(func_index)];
                if sig.async_ != asynchronous {
                    return Err("GC function async mismatch".into());
                }
                let limit = if asynchronous { 4 } else { 16 };
                let mut leaves = Vec::new();
                for &(_, t) in &sig.params {
                    self.flat(t, &mut leaves, 0, limit)?;
                    if leaves.len() > limit {
                        break;
                    }
                }
                if leaves.len() > limit {
                    args.push(self.product(sig.params.iter().map(|v| v.1), 0)?);
                } else {
                    for (ty, depth) in leaves {
                        args.push(self.storage(ty, depth)?.unpack());
                    }
                }
                if asynchronous {
                    if let Some(t) = sig.result {
                        args.push(self.cell(t)?);
                    }
                    results.push(V::I32);
                } else {
                    self.result(sig.result, &mut results)?;
                }
            }
            TaskReturn { result, .. } => {
                let value = match result {
                    Some(wasmparser::ComponentValType::Type(i)) => Some(C::Type(self.defined(i)?)),
                    Some(wasmparser::ComponentValType::Primitive(p)) => Some(C::Primitive(p)),
                    None => None,
                };
                self.result(value, &mut args)?;
            }
            ErrorContextNew { .. } | ErrorContextDebugMessage { .. } => {
                args.push(self.storage(C::Primitive(P::String), 0)?.unpack());
                results.push(reference(e::HeapType::EXTERN));
                if matches!(op, ErrorContextDebugMessage { .. }) {
                    std::mem::swap(&mut args, &mut results);
                }
            }
            StreamRead { ty, .. }
            | StreamWrite { ty, .. }
            | FutureRead { ty, .. }
            | FutureWrite { ty, .. } => {
                args.push(V::I32);
                results.push(V::I32);
                match (op, &types[self.defined(ty)?]) {
                    (StreamRead { .. } | StreamWrite { .. }, D::Stream { ty, .. }) => {
                        if let Some(t) = ty {
                            let mut elem = self.storage(*t, 0)?;
                            let read = matches!(op, StreamRead { .. });
                            if read && let S::Val(V::Ref(r)) = &mut elem {
                                r.nullable = true;
                            }
                            args.extend([self.array(elem, read), V::I32]);
                        }
                        args.push(V::I32);
                    }
                    (FutureRead { .. } | FutureWrite { .. }, D::Future { ty, .. }) => {
                        if let Some(t) = ty {
                            args.push(if matches!(op, FutureRead { .. }) {
                                self.cell(*t)?
                            } else {
                                self.storage(*t, 0)?.unpack()
                            });
                        }
                    }
                    _ => return Err("invalid inferred GC channel type".into()),
                }
            }
            _ => return Err("unknown inferred GC operation".into()),
        }
        Ok((args, results))
    }
}

pub(super) fn witness(
    t: TypesRef<'_>,
    op: &CanonicalFunction,
    opts: &[CanonicalOption],
) -> Res<Vec<u8>> {
    let encoding = opts
        .iter()
        .copied()
        .find(|o| matches!(o, CanonicalOption::UTF16 | CanonicalOption::CompactUTF16))
        .unwrap_or(CanonicalOption::UTF8);
    let mut builder = Builder {
        t,
        defs: e::TypeSection::new(),
        next: 0,
        remaining: 65536,
        encoding,
    };
    let (args, results) = builder.signature(op, opts.contains(&CanonicalOption::Async))?;
    builder.defs.ty().function(args, results);
    let mut module = e::Module::new();
    module.section(&builder.defs);
    module.section(e::FunctionSection::new().function(builder.next));
    module.section(e::ExportSection::new().export("f", e::ExportKind::Func, 0));
    let mut f = e::Function::new([]);
    f.instruction(&e::Instruction::Unreachable)
        .instruction(&e::Instruction::End);
    module.section(e::CodeSection::new().function(&f));
    let mut c = e::Component::new();
    c.section(&e::ModuleSection(&module));
    c.section(
        e::InstanceSection::new().instantiate(t.module_count(), [] as [(&str, e::ModuleArg); 0]),
    );
    c.section(
        e::ComponentAliasSection::new().alias(e::Alias::CoreInstanceExport {
            instance: t.core_instance_count(),
            kind: e::ExportKind::Func,
            name: "f",
        }),
    );
    Ok(c.finish())
}
