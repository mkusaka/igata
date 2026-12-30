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
    pub(super) fn check_gc(
        &self,
        args: impl Iterator<Item = C>,
        core_index: u32,
        options: &[CanonicalOption],
    ) -> Res<()> {
        let id = self.types.as_ref().core_function_at(core_index);
        let core = self.types[id].unwrap_func();
        let mut check = Check {
            types: self.types,
            remaining: self.remaining,
            witness: self.witness,
            encoding: options
                .iter()
                .copied()
                .find(|o| matches!(o, CanonicalOption::UTF16 | CanonicalOption::CompactUTF16))
                .unwrap_or(CanonicalOption::UTF8),
        };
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
