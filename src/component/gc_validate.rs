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
        for (case, payload) in group.zip(cases) {
            if types.supertype_of(case) != Some(base) {
                return false;
            }
            let CompositeInnerType::Struct(s) = &self.types[case].composite_type.inner else {
                return false;
            };
            match (payload, s.fields.as_ref()) {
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
                D::Primitive(P::U64 | P::S64) => field == StorageType::Val(ValType::I64),
                D::Primitive(P::F32) => field == StorageType::Val(ValType::F32),
                D::Primitive(P::F64) => field == StorageType::Val(ValType::F64),
                D::Primitive(P::U32 | P::S32 | P::Char) | D::Flags(_) | D::Enum(_) => {
                    field == StorageType::Val(ValType::I32)
                }
                _ => false,
            };
        };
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
                let HeapType::Concrete(i) = r.heap_type() else {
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
            (CompositeInnerType::Struct(s), _) if s.fields.is_empty() => match def {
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
            witness: self.witness,
            encoding: options
                .iter()
                .copied()
                .find(|o| matches!(o, CanonicalOption::UTF16 | CanonicalOption::CompactUTF16))
                .unwrap_or(CanonicalOption::UTF8),
        }
    }

    pub(super) fn check_gc(
        &self,
        args: impl Iterator<Item = C>,
        core_index: u32,
        options: &[CanonicalOption],
    ) -> Res<()> {
        let id = self.types.as_ref().core_function_at(core_index);
        let core = self.types[id].unwrap_func();
        let mut check = self.gc_check(options);
        if options
            .iter()
            .any(|o| matches!(o, CanonicalOption::Callback(_)))
            && core.results() != [ValType::I32]
        {
            return Err("GC callback requires a single i32 control result".into());
        }
        if !args
            .zip(core.params().iter().chain(core.results()))
            .all(|(ty, &val)| check.value(ty, StorageType::Val(val), 0))
        {
            return Err("unsupported GC canonical layout".into());
        }
        Ok(())
    }
}

impl Check<'_> {
    // Oversized GC argument vectors use one immutable struct, with packed
    // integer storage just like nested component record fields.
    fn params(
        &mut self,
        params: impl ExactSizeIterator<Item = C>,
        core: &[ValType],
        limit: usize,
    ) -> Option<usize> {
        let n = params.len();
        if n <= limit || core.len() >= n {
            return (core.len() >= n
                && params
                    .zip(core)
                    .all(|(ty, v)| self.value(ty, StorageType::Val(*v), 0)))
            .then_some(n);
        }
        let ValType::Ref(r) = core.first()? else {
            return None;
        };
        let HeapType::Concrete(i) = r.heap_type() else {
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
        let HeapType::Concrete(i) = r.heap_type() else {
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
        let core = types.core_function_at(index);
        let declared = options.iter().find_map(|o| {
            if let CanonicalOption::CoreType(t) = o {
                Some(*t)
            } else {
                None
            }
        });
        let Some(i) = declared else {
            return Err("missing GC builtin core type".into());
        };
        let i = i
            .checked_add(self.witness as u32)
            .ok_or("core type index overflow")?;
        if i >= types.core_type_count_in_component()
            || types.core_type_at_in_component(i) != ct::ComponentCoreTypeId::Sub(core)
        {
            return Err("GC builtin core type mismatch".into());
        }
        if let Lower { func_index, .. } = op {
            self.check_async_lower(*func_index, index, options)?;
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
impl Schema<'_> {
    pub(super) fn check_async_lower(
        &self,
        func: u32,
        index: u32,
        options: &[CanonicalOption],
    ) -> Res<bool> {
        if func >= self.types.component_function_count() {
            return Err("unknown asynchronous function".into());
        }
        let sig = &self.types[self.types.component_function_at(func)];
        let core = self.types[self.types.as_ref().core_function_at(index)].unwrap_func();
        if !sig.async_ {
            return Err("asynchronous GC lowering requires an async function".into());
        }
        let mut check = self.gc_check(options);
        let n = check
            .params(sig.params.iter().map(|(_, ty)| *ty), core.params(), 4)
            .ok_or("invalid GC subtask argument type")?;
        if n == sig.params.len()
            && core.params().len() == n
            && core.results().len() == usize::from(sig.result.is_some())
        {
            if let Some(t) = sig.result
                && !check.value(t, StorageType::Val(core.results()[0]), 0)
            {
                return Err("invalid direct GC result type".into());
            }
            return Ok(false);
        }
        if core.results() != [ValType::I32]
            || core.params().len() != n + usize::from(sig.result.is_some())
            || sig
                .result
                .is_some_and(|t| !check.buffer(t, core.params()[n], false, true))
        {
            return Err("invalid GC subtask result cell or status".into());
        }
        Ok(true)
    }
}

impl Schema<'_> {
    pub(super) fn check_async_lift(
        &self,
        func: u32,
        index: u32,
        options: &[CanonicalOption],
        limit: u32,
    ) -> Res<()> {
        use CanonicalOption::*;
        let t = self.types.as_ref();
        if func >= t.component_function_count() || index >= limit || limit > t.function_count() {
            return Err("unknown asynchronous GC lift".into());
        }
        let mut flags = 0;
        let mut callback = false;
        for option in options {
            let bit = match option {
                UTF8 | UTF16 | CompactUTF16 => 1,
                Gc => 2,
                Async => 4,
                Callback(i) if *i < limit => {
                    let f = self.types[t.core_function_at(*i)].unwrap_func();
                    if f.params() != [ValType::I32; 3] || f.results() != [ValType::I32] {
                        return Err("invalid GC callback signature".into());
                    }
                    callback = true;
                    8
                }
                _ => return Err("invalid async GC lift option".into()),
            };
            if flags & bit != 0 {
                return Err("duplicate async GC lift option".into());
            }
            flags |= bit;
        }
        let sig = &self.types[t.component_function_at(func)];
        let core = self.types[t.core_function_at(index)].unwrap_func();
        let mut check = self.gc_check(options);
        if !sig.async_
            || check.params(sig.params.iter().map(|(_, ty)| *ty), core.params(), 16)
                != Some(core.params().len())
        {
            return Err("invalid async GC lift arguments".into());
        }
        if callback {
            if core.results() != [ValType::I32] {
                return Err("GC callback requires a single i32 control result".into());
            }
        } else if !core.results().is_empty()
            && !(core.results().len() == 1
                && sig
                    .result
                    .is_some_and(|ty| check.value(ty, StorageType::Val(core.results()[0]), 0)))
        {
            return Err("invalid async GC lift result".into());
        }
        Ok(())
    }
}
