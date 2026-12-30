//! Check the shape behind each GC case before emitting conversion code.
//! wasmparser checks only the empty supertype of a sum. A case must also
//! inhabit the declared recursion group and contain the right payload.
use super::*;
use ct::{ComponentDefinedType as D, ComponentValType as C};
use wasmparser::{PrimitiveValType as P, types::CoreTypeId};

struct Check<'a> {
    types: &'a Types,
    remaining: usize,
    witness: usize,
    encoding: CanonicalOption,
    lift_params: bool,
}

fn discriminant_storage(count: usize) -> StorageType {
    match count {
        ..=256 => StorageType::I8,
        257..=65536 => StorageType::I16,
        _ => StorageType::Val(ValType::I32),
    }
}

impl Check<'_> {
    fn cases(
        &mut self,
        base: CoreTypeId,
        cases: impl ExactSizeIterator<Item = Option<C>>,
        depth: usize,
    ) -> bool {
        let types = self.types.as_ref();
        let mut group = types.rec_group_elements(types.rec_group_id_of(base));
        if group.next() != Some(base) || group.len() != cases.len() {
            return false;
        }
        let CompositeInnerType::Struct(base_fields) = &self.types[base].composite_type.inner else {
            return false;
        };
        let tag_width = discriminant_storage(cases.len());
        let tagged = match base_fields.fields.as_ref() {
            [] => false,
            [field]
                if !field.mutable
                    && field.element_type == tag_width
                    && types.supertype_of(base).is_none() =>
            {
                true
            }
            _ => return false,
        };
        for (case, payload) in group.zip(cases) {
            if types.supertype_of(case) != Some(base) {
                return false;
            }
            let CompositeInnerType::Struct(s) = &self.types[case].composite_type.inner else {
                return false;
            };
            let fields = if tagged {
                if !self.types[case].is_final
                    || s.fields.iter().any(|f| f.mutable)
                    || s.fields.first() != base_fields.fields.first()
                {
                    return false;
                }
                &s.fields[1..]
            } else {
                s.fields.as_ref()
            };
            match (payload, fields) {
                (None, []) => {}
                (Some(t), [f]) if self.value(t, f.element_type, depth + 1) => {}
                _ => return false,
            }
        }
        true
    }

    fn value(&mut self, ty: C, field: StorageType, depth: usize) -> bool {
        if depth > 48 || self.remaining == 0 {
            return false;
        }
        self.remaining -= 1;
        let primitive;
        let def = match ty {
            C::Primitive(p) => {
                primitive = D::Primitive(p);
                &primitive
            }
            C::Type(id) => &self.types[id],
        };
        let StorageType::Val(ValType::Ref(r)) = field else {
            return match def {
                D::Primitive(P::U8 | P::S8 | P::Bool) => {
                    if depth > 0 {
                        field == StorageType::I8
                    } else {
                        field == StorageType::Val(ValType::I32)
                    }
                }
                D::Primitive(P::U16 | P::S16) => {
                    if depth > 0 {
                        field == StorageType::I16
                    } else {
                        field == StorageType::Val(ValType::I32)
                    }
                }
                D::Borrow(r) if self.lift_params => self
                    .types
                    .shifts
                    .reps
                    .get(&r.resource())
                    .is_some_and(|rep| field == StorageType::Val(*rep)),
                D::Primitive(P::U64 | P::S64) => field == StorageType::Val(ValType::I64),
                D::Primitive(P::F32) => field == StorageType::Val(ValType::F32),
                D::Primitive(P::F64) => field == StorageType::Val(ValType::F64),
                D::Flags(names) if depth > 0 && field != StorageType::Val(ValType::I32) => {
                    match names.len() {
                        ..=8 => field == StorageType::I8,
                        9..=16 => field == StorageType::I16,
                        _ => false,
                    }
                }
                D::Enum(names) if depth > 0 && field != StorageType::Val(ValType::I32) => {
                    field == discriminant_storage(names.len())
                }
                D::Primitive(P::U32 | P::S32 | P::Char)
                | D::Flags(_)
                | D::Enum(_)
                | D::Stream { .. }
                | D::Future { .. } => field == StorageType::Val(ValType::I32),
                _ => false,
            };
        };
        if ValType::Ref(r) == gc_handles::ANY
            && self.lift_params
            && let D::Borrow(id) = def
        {
            return self.types.shifts.reps.get(&id.resource()) == Some(&gc_handles::ANY);
        }
        let id = match r.heap_type() {
            HeapType::Concrete(i) | HeapType::Exact(i) => i.as_core_type_id(),
            HeapType::Abstract {
                ty: AbstractHeapType::Array,
                shared: false,
            } => {
                return matches!(def, D::Primitive(P::String))
                    && self.encoding == CanonicalOption::CompactUTF16;
            }
            HeapType::Abstract {
                ty: AbstractHeapType::Extern,
                ..
            } => {
                return matches!(
                    def,
                    D::Primitive(P::ErrorContext)
                        | D::Own(_)
                        | D::Borrow(_)
                        | D::Stream { .. }
                        | D::Future { .. }
                );
            }
            _ => None,
        };
        let Some(id) = id else { return false };
        if self.witness != 0 {
            let t = self.types.as_ref();
            if t.rec_group_elements(t.rec_group_id_of(id)).len() == self.witness {
                return matches!(def, D::Primitive(P::String))
                    && self.encoding == CanonicalOption::CompactUTF16;
            }
        }
        let core = &self.types[id].composite_type;
        match (&core.inner, def) {
            (CompositeInnerType::Array(a), D::Primitive(P::String)) => match self.encoding {
                CanonicalOption::UTF8 | CanonicalOption::CompactUTF16 => {
                    a.0.element_type == StorageType::I8
                }
                CanonicalOption::UTF16 => a.0.element_type == StorageType::I16,
                _ => false,
            },
            (
                CompositeInnerType::Array(a),
                D::List { element, .. } | D::FixedLengthList { element, .. },
            ) => self.value(*element, a.0.element_type, depth + 1),
            (CompositeInnerType::Array(a), D::Map { key, value, .. }) => {
                let StorageType::Val(ValType::Ref(r)) = a.0.element_type else {
                    return false;
                };
                let (HeapType::Concrete(i) | HeapType::Exact(i)) = r.heap_type() else {
                    return false;
                };
                let Some(pair) = i.as_core_type_id() else {
                    return false;
                };
                let CompositeInnerType::Struct(s) = &self.types[pair].composite_type.inner else {
                    return false;
                };
                s.fields.len() == 2
                    && self.value(*key, s.fields[0].element_type, depth + 2)
                    && self.value(*value, s.fields[1].element_type, depth + 2)
            }
            (CompositeInnerType::Struct(s), D::Record(r)) => {
                s.fields.len() == r.fields.len()
                    && s.fields
                        .iter()
                        .zip(r.fields.values())
                        .all(|(f, t)| self.value(*t, f.element_type, depth + 1))
            }
            (CompositeInnerType::Struct(s), D::Tuple(t)) => {
                s.fields.len() == t.types.len()
                    && s.fields
                        .iter()
                        .zip(t.types.iter())
                        .all(|(f, t)| self.value(*t, f.element_type, depth + 1))
            }
            // Variants always inhabit a case subtype. An exact reference
            // to the base struct cannot hold any of those objects.
            (CompositeInnerType::Struct(_), _) if matches!(r.heap_type(), HeapType::Exact(_)) => {
                false
            }
            (CompositeInnerType::Struct(_), _) => match def {
                D::Variant(v) => self.cases(id, v.cases.values().map(|case| case.ty), depth),
                D::Option { ty, .. } => self.cases(id, [None, Some(*ty)].into_iter(), depth),
                D::Result { ok, err, .. } => self.cases(id, [*ok, *err].into_iter(), depth),
                _ => false,
            },
            _ => false,
        }
    }
}

impl Schema<'_> {
    fn gc_check(&self, options: &[CanonicalOption]) -> Check<'_> {
        Check {
            types: self.types,
            remaining: self.remaining,
            lift_params: false,
            witness: self.witness,
            encoding: options
                .iter()
                .copied()
                .find(|o| matches!(o, CanonicalOption::UTF16 | CanonicalOption::CompactUTF16))
                .unwrap_or(CanonicalOption::UTF8),
        }
    }
}

impl Check<'_> {
    // Oversized GC argument vectors use one immutable struct, with packed
    // integer storage just like nested component record fields.
    fn spill(
        &mut self,
        params: impl ExactSizeIterator<Item = C>,
        core: &[ValType],
    ) -> Option<usize> {
        let n = params.len();
        let ValType::Ref(r) = core.first()? else {
            return None;
        };
        let (HeapType::Concrete(i) | HeapType::Exact(i)) = r.heap_type() else {
            return None;
        };
        let id = i.as_core_type_id()?;
        let ty = &self.types[id];
        let types = self.types.as_ref();
        if ty.composite_type.shared
            || !ty.is_final
            || !ty.supertype_idxs.is_empty()
            || types.rec_group_elements(types.rec_group_id_of(id)).len() != 1
        {
            return None;
        }
        let CompositeInnerType::Struct(s) = &ty.composite_type.inner else {
            return None;
        };
        (s.fields.len() == n
            && params
                .zip(&s.fields)
                .all(|(p, f)| !f.mutable && self.value(p, f.element_type, 1)))
        .then_some(1)
    }

    // Data flows into a mutable array for stream.read or a one-field
    // struct for future.read. The guest can supply a nullable reference,
    // but a null value traps before registering the pending operation.
    fn buffer(&mut self, ty: C, t: ValType, array: bool, read: bool) -> bool {
        let ValType::Ref(r) = t else { return false };
        let (HeapType::Concrete(i) | HeapType::Exact(i)) = r.heap_type() else {
            return false;
        };
        let Some(id) = i.as_core_type_id() else {
            return false;
        };
        let core = &self.types[id];
        let types = self.types.as_ref();
        if core.composite_type.shared
            || !core.is_final
            || !core.supertype_idxs.is_empty()
            || types.rec_group_elements(types.rec_group_id_of(id)).len() != 1
        {
            return false;
        }
        let field = match &core.composite_type.inner {
            CompositeInnerType::Array(a) if array => a.0,
            CompositeInnerType::Struct(s) if !array && s.fields.len() == 1 => s.fields[0],
            _ => return false,
        };
        if field.mutable != read
            || (read
                && matches!(field.element_type,StorageType::Val(ValType::Ref(r)) if !r.is_nullable()))
        {
            return false;
        }
        self.value(ty, field.element_type, 1)
    }
}

impl Schema<'_> {
    pub(super) fn check_builtin(
        &self,
        op: &CanonicalFunction,
        options: &[CanonicalOption],
        index: u32,
    ) -> Res<()> {
        use CanonicalFunction::*;
        use ValType::I32;
        let types = self.types.as_ref();
        let core = self.types.func(index);
        let declared = options.iter().find_map(|o| {
            if let CanonicalOption::CoreType(t) = o {
                Some(*t)
            } else {
                None
            }
        });
        if let Some(i) = declared {
            let i = i
                .checked_add(self.witness as u32)
                .ok_or("core type index overflow")?;
            if i >= types.core_type_count_in_component()
                || types.core_type_at_in_component(i) != ct::ComponentCoreTypeId::Sub(core)
            {
                return Err("GC builtin core type mismatch".into());
            }
        }
        if let TaskReturn { result, .. } = op {
            let ty = self.value(*result)?;
            self.check_gc_return(ty, index, options)?;
            return Ok(());
        }
        if let Lower { func_index, .. } = op {
            self.check_gc_call(*func_index, index, options, true, self.types.funcs())?;
            return Ok(());
        }
        let sig = self.types[core].unwrap_func();
        let mut check = self.gc_check(options);
        let msg = C::Primitive(P::String);
        let ok = match (op, sig.params(), sig.results()) {
            (ErrorContextNew { .. }, [v], [h]) | (ErrorContextDebugMessage { .. }, [h], [v])
                if *h == I32
                    || matches!(h,ValType::Ref(r) if !r.is_nullable()&& matches!(r.heap_type(),HeapType::Abstract{shared:false,ty:AbstractHeapType::Extern})) =>
            {
                check.value(msg, StorageType::Val(*v), 0)
            }
            (
                StreamRead { ty, .. }
                | StreamWrite { ty, .. }
                | FutureRead { ty, .. }
                | FutureWrite { ty, .. },
                args,
                [I32],
            ) if *ty < types.component_type_count() => {
                let ct::ComponentAnyTypeId::Defined(d) = types.component_any_type_at(*ty) else {
                    return Err("invalid GC channel type".into());
                };
                match (op, &self.types[d], args) {
                    (
                        StreamRead { .. } | StreamWrite { .. },
                        D::Stream { ty: None, .. },
                        [I32, I32],
                    )
                    | (FutureRead { .. } | FutureWrite { .. }, D::Future { ty: None, .. }, [I32]) => {
                        true
                    }
                    (
                        StreamRead { .. } | StreamWrite { .. },
                        D::Stream { ty: Some(t), .. },
                        [I32, v, I32, I32],
                    ) => check.buffer(*t, *v, true, matches!(op, StreamRead { .. })),
                    (FutureRead { .. }, D::Future { ty: Some(t), .. }, [I32, v]) => {
                        check.buffer(*t, *v, false, true)
                    }
                    (FutureWrite { .. }, D::Future { ty: Some(t), .. }, [I32, v]) => {
                        check.value(*t, StorageType::Val(*v), 0)
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !ok {
            return Err("invalid GC builtin storage type or signature".into());
        }
        Ok(())
    }
}
mod flat;
