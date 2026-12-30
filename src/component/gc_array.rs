//! Signature witnesses and storage checks for canonical GC array constructors.
use super::*;
use wasm_encoder as e;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Array {
    pub tag: u8,
    pub dst: u32,
    pub src: u32,
}
impl Array {
    pub fn from(op: &CanonicalFunction) -> Option<Self> {
        use CanonicalOption::{CoreType as T, Memory as M};
        let CanonicalFunction::ErrorContextNew { options } = op else {
            return None;
        };
        match **options {
            [T(u32::MAX), T(tag @ 0x43..=0x45), T(dst), T(src) | M(src)] => Some(Self {
                tag: tag as u8,
                dst,
                src,
            }),
            _ => None,
        }
    }
    pub fn name(self, wide: bool) -> String {
        format!(
            "array-{}-{}-{}-{}",
            self.tag, self.dst, self.src, wide as u8
        )
    }
    pub fn signature(self, types: &mut e::TypeSection, wide: bool) {
        use e::ValType::{I32, I64, Ref};
        let reference = |i, nullable| {
            Ref(e::RefType {
                nullable,
                heap_type: e::HeapType::Concrete(i),
            })
        };
        let params = if self.tag == 0x43 {
            vec![reference(self.src, true), I32, I32]
        } else {
            vec![if wide { I64 } else { I32 }, I32]
        };
        types.ty().function(params, [reference(self.dst, false)]);
    }
}

// The core instance aliases and memory/table widths are known at the alias
// site. Resolve them in scope order, including aliases of imported modules.
// Both function witnesses are present in the synthetic validation module.
pub(super) fn address_widths(bytes: &mut [u8]) -> Res<()> {
    let mut positions = Vec::new();
    for p in Parser::new(0).parse_all(bytes) {
        if let Payload::ComponentAliasSection(s) = p?
            && constructor(&s).is_some()
        {
            positions.push(s.range().end as usize - 1);
        }
    }
    let mut normalized = false;
    let mut compact = false;
    let mut view = Cow::Borrowed(&*bytes);
    let patch = loop {
        match wide_aliases(&view, positions.len()) {
            Err(e)
                if !normalized
                    && e.downcast_ref::<BinaryReaderError>()
                        .is_some_and(gc_extension) =>
            {
                view = Cow::Owned(gc_maps::normalize(&view)?);
                normalized = true;
            }
            Err(e)
                if !compact
                    && e.downcast_ref::<BinaryReaderError>()
                        .is_some_and(gc_compact::mismatch) =>
            {
                view = Cow::Owned(gc_compact::project(&view)?.bytes);
                compact = true;
            }
            result => break result?,
        }
    };
    if positions.len() != patch.len() {
        return Err("constructor resolution mismatch".into());
    }
    for (i, wide) in positions.into_iter().zip(patch) {
        if wide {
            bytes[i] = b'1';
        }
    }
    Ok(())
}
fn constructor<'a>(s: &ComponentAliasSectionReader<'a>) -> Option<&'a str> {
    if s.count() != 1 {
        return None;
    }
    let ComponentAlias::CoreInstanceExport {
        instance_index: 0,
        name,
        ..
    } = s.clone().into_iter().next()?.ok()?
    else {
        return None;
    };
    name.strip_prefix("array-")
        .or_else(|| name.strip_prefix("handle-"))
}
fn wide_aliases(bytes: &[u8], count: usize) -> Res<Vec<bool>> {
    let mut validator = Validator::new_with_features(features());
    let mut parser = Parser::new(0);
    parser.set_features(features());
    let mut patches = Vec::new();
    let mut wide_resources = BTreeSet::new();
    for payload in parser.parse_all(bytes) {
        if patches.len() == count {
            break;
        }
        let payload = payload?;
        if let Payload::ComponentTypeSection(s) = &payload {
            validator.payload(&payload)?;
            let types = validator.types(0).ok_or("missing resource types")?;
            let base = types.component_type_count() - s.count();
            for (i, ty) in s.clone().into_iter().enumerate() {
                if let ComponentType::Resource {
                    rep: ValType::I64, ..
                } = ty?
                    && let ct::ComponentAnyTypeId::Resource(id) =
                        types.component_any_type_at(base + i as u32)
                {
                    wide_resources.insert(id.resource());
                }
            }
            continue;
        }
        if let Payload::ComponentAliasSection(items) = &payload
            && let Some(suffix) = constructor(items)
        {
            let mut parts = suffix.split('-');
            let tag = parts.next();
            let src = parts
                .nth(1)
                .ok_or("missing constructor source")?
                .parse::<u32>()?;
            let types = validator.types(0).ok_or("unknown constructor scope")?;
            let wide = match tag {
                Some("2" | "4") if src < types.component_type_count() => {
                    let ct::ComponentAnyTypeId::Resource(id) = types.component_any_type_at(src)
                    else {
                        return Err("expected a resource type".into());
                    };
                    wide_resources.contains(&id.resource())
                }
                Some("3" | "30" | "67") => false,
                Some("68") if src < types.memory_count() => types.memory_at(src).memory64,
                Some("69") if src < types.table_count() => types.table_at(src).table64,
                _ => return Err("unknown constructor source".into()),
            };
            patches.push(wide);
            if wide {
                let r = items.range();
                let mut tmp = bytes[r.start as usize..r.end as usize].to_vec();
                *tmp.last_mut().ok_or("empty alias")? = b'1';

                let section = ComponentAliasSectionReader::new(BinaryReader::new(&tmp, r.start))?;
                validator.payload(&Payload::ComponentAliasSection(section))?;
                continue;
            }
        }
        validator.payload(&payload)?;
    }
    Ok(patches)
}
impl Array {
    pub fn check(self, types: &Types, witness: usize) -> Res<(usize, bool)> {
        let t = types.as_ref();
        let array = |idx: u32| -> Res<StorageType> {
            let i = idx
                .checked_add(witness as u32)
                .ok_or("array index overflow")?;
            if i < t.core_type_count_in_component()
                && let ct::ComponentCoreTypeId::Sub(id) = t.core_type_at_in_component(i)
                && let CompositeInnerType::Array(a) = types[id].composite_type.inner
            {
                return Ok(a.0.element_type);
            }
            Err("constructor requires an array type".into())
        };
        let dst = array(self.dst)?;
        let (src, table) = match self.tag {
            0x43 => (array(self.src)?, false),
            0x44 if types.memory(self.src) < t.memory_count() => {
                let width = match dst {
                    StorageType::I8 => 1,
                    StorageType::I16 => 2,
                    StorageType::Val(ValType::I32 | ValType::F32) => 4,
                    StorageType::Val(ValType::I64 | ValType::F64) => 8,
                    StorageType::Val(ValType::V128) => 16,
                    _ => return Err("expected a numeric array for memory".into()),
                };
                return Ok((width, false));
            }
            0x45 if self.src < t.table_count() => {
                let table = t.table_at(self.src);
                (
                    StorageType::Val(ValType::Ref(table.element_type)),
                    table.shared,
                )
            }
            _ => return Err("unknown constructor source".into()),
        };
        if src != dst
            && !matches!((src,dst),(StorageType::Val(ValType::Ref(a)),StorageType::Val(ValType::Ref(b))) if matches_ref(types,a,b))
        {
            return Err("incompatible array constructor elements".into());
        }
        Ok((0, table))
    }
}
fn matches_ref(types: &Types, a: RefType, b: RefType) -> bool {
    if a.is_nullable() && !b.is_nullable() {
        return false;
    }
    use AbstractHeapType as A;
    use HeapType::*;
    match (a.heap_type(), b.heap_type()) {
        (x, y) if x == y => true,
        (Abstract { shared: x, ty: a }, Abstract { shared: y, ty: b }) => {
            x == y && abstract_subtype(a, b)
        }
        (Concrete(a) | Exact(a), Concrete(b)) => {
            let (Some(mut id), Some(dst)) = (a.as_core_type_id(), b.as_core_type_id()) else {
                return false;
            };
            while id != dst {
                let Some(base) = types.as_ref().supertype_of(id) else {
                    return false;
                };
                id = base;
            }
            true
        }
        (Concrete(a) | Exact(a), Abstract { shared, ty }) => {
            let Some(id) = a.as_core_type_id() else {
                return false;
            };
            let src = &types[id].composite_type;
            shared == src.shared
                && abstract_subtype(
                    match src.inner {
                        CompositeInnerType::Array(_) => A::Array,
                        CompositeInnerType::Struct(_) => A::Struct,
                        CompositeInnerType::Func(_) => A::Func,
                        CompositeInnerType::Cont(_) => A::Cont,
                    },
                    ty,
                )
        }
        (Abstract { shared, ty }, Concrete(i) | Exact(i)) => {
            let Some(id) = i.as_core_type_id() else {
                return false;
            };
            let dst = &types[id].composite_type;
            shared == dst.shared
                && match dst.inner {
                    CompositeInnerType::Array(_) | CompositeInnerType::Struct(_) => ty == A::None,
                    CompositeInnerType::Func(_) => ty == A::NoFunc,
                    CompositeInnerType::Cont(_) => ty == A::NoCont,
                }
        }
        _ => false,
    }
}

fn abstract_subtype(a: AbstractHeapType, b: AbstractHeapType) -> bool {
    use AbstractHeapType::*;
    a == b
        || match a {
            None => matches!(b, Any | Eq | Struct | Array | I31),
            Struct | Array | I31 => matches!(b, Any | Eq),
            Eq => b == Any,
            NoFunc => b == Func,
            NoCont => b == Cont,
            NoExn => b == Exn,
            NoExtern => b == Extern,
            _ => false,
        }
}
