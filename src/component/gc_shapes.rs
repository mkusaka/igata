//! Recover the final core type indices after module relocation. The canonical
//! validator already checked each record field and array element type.
use super::*;

const ARRAY_REF: u32 = u32::MAX - 1;
const EXTERN_REF: u32 = u32::MAX - 2;
fn slot(t: ValType) -> u32 {
    if let ValType::Ref(r) = t
        && matches!(
            r.heap_type(),
            HeapType::Abstract {
                ty: AbstractHeapType::Extern,
                ..
            }
        )
    {
        return EXTERN_REF;
    }
    if let ValType::Ref(r) = t
        && matches!(
            r.heap_type(),
            HeapType::Abstract {
                ty: AbstractHeapType::Array,
                shared: false
            }
        )
    {
        return ARRAY_REF;
    }
    if let ValType::Ref(r) = t
        && let HeapType::Concrete(i) | HeapType::Exact(i) = r.heap_type()
        && let Some(index) = i.as_module_index()
    {
        return index;
    }
    u32::MAX
}

fn field(t: StorageType) -> u32 {
    match t {
        StorageType::Val(t) => slot(t),
        _ => u32::MAX,
    }
}

pub(super) fn emit(
    wasm: &[u8],
    lifts: usize,
    lowers: usize,
    compact: bool,
    out: &mut String,
) -> Res<()> {
    let mut funcs = Vec::new();
    let mut shapes = Vec::new();
    let mut shared = Vec::new();
    let mut immutable = Vec::new();
    let mut cases = Vec::new();
    let mut packed = [u32::MAX; 2];
    let mut lift = vec![u32::MAX; lifts];
    let mut lower = vec![u32::MAX; lowers];
    if !wasm.is_empty() {
        let mut validator = Validator::new_with_features(features());
        for payload in Parser::new(0).parse_all(wasm) {
            let payload = payload?;
            if matches!(payload, Payload::Version { .. } | Payload::TypeSection(_)) {
                validator.payload(&payload)?;
            }
            match payload {
                Payload::TypeSection(groups) => {
                    for group in groups {
                        let group = group?;
                        let base = shapes.len() as u32;
                        let variant = group.types().len() > 1
                            && group.types().skip(1).all(|t| {
                                t.is_final && matches!(t.supertype_idxs.as_slice(), [id] if id.as_module_index() == Some(base))
                            });
                        for ty in group.into_types() {
                            // A validated variant can only inhabit a concrete
                            // case in its own group. Its enclosing containers
                            // are reusable when every case is immutable.
                            let variant_base = variant && shapes.len() as u32 == base;
                            for parent in &ty.supertype_idxs {
                                if let Some(index) = parent.as_module_index() {
                                    cases.push((index as usize, shapes.len()));
                                }
                            }
                            shared.push(ty.composite_type.shared);
                            immutable.push(
                                (ty.is_final || variant_base)
                                    && match &ty.composite_type.inner {
                                        CompositeInnerType::Array(a) => !a.0.mutable,
                                        CompositeInnerType::Struct(s) => {
                                            s.fields.iter().all(|f| !f.mutable)
                                        }
                                        _ => false,
                                    },
                            );
                            let data = match ty.composite_type.inner {
                                CompositeInnerType::Array(a) => {
                                    (true, vec![field(a.0.element_type)])
                                }
                                CompositeInnerType::Struct(s) => (
                                    false,
                                    s.fields.iter().map(|f| field(f.element_type)).collect(),
                                ),
                                CompositeInnerType::Func(f) => (
                                    false,
                                    f.params()
                                        .iter()
                                        .chain(f.results())
                                        .copied()
                                        .map(slot)
                                        .collect(),
                                ),
                                _ => (false, Vec::new()),
                            };
                            shapes.push(data);
                        }
                    }
                }
                Payload::ImportSection(items) => {
                    for item in items.into_imports() {
                        let i = item?;
                        if let TypeRef::Func(t) | TypeRef::FuncExact(t) = i.ty {
                            funcs.push(t);
                            lower[i.name.parse::<usize>()?] = t;
                        }
                    }
                }
                Payload::FunctionSection(items) => {
                    for item in items {
                        funcs.push(item?);
                    }
                }
                Payload::ExportSection(items) => {
                    for item in items {
                        let e = item?;
                        if let Some(id) = e.name.strip_prefix("lift-") {
                            lift[id.parse::<usize>()?] = funcs[e.index as usize];
                        }
                    }
                }
                _ => {}
            }
        }
        // Wasm instructions allocate using the first equivalent type in
        // the linked module. Adapters must use those same heap type IDs.
        let types = validator.types(0).ok_or("missing linked types")?;
        let mut seen = std::collections::HashMap::new();
        let canonical: Vec<_> = (0..types.core_type_count_in_module())
            .map(|i| *seen.entry(types.core_type_at_in_module(i)).or_insert(i))
            .collect();
        for (parent, child) in &mut cases {
            *parent = canonical[*parent] as usize;
            *child = canonical[*child] as usize;
        }
        if compact {
            packed.copy_from_slice(&canonical[canonical.len() - 2..]);
        }
        for (_, fields) in &mut shapes {
            for child in fields {
                if *child < EXTERN_REF {
                    *child = canonical[*child as usize];
                }
            }
        }
    }
    writeln!(
        out,
        "const GC_EXTERN_REF:u32={EXTERN_REF}; const GC_ARRAY_REF:u32={ARRAY_REF};const GC_PACKED:[u32;2]={packed:?};"
    )?;
    // Propagate mutability through references once, including cycles.
    // An immutable container of mutable children must still be copied.
    let mut parents = vec![Vec::new(); shapes.len()];
    for (base, case) in cases {
        parents[case].push(base);
    }
    let mut queue = vec![];
    for (i, (_, children)) in shapes.iter().enumerate() {
        if !immutable[i] || children.contains(&EXTERN_REF) {
            immutable[i] = false;
            queue.push(i);
        } else {
            for &child in children {
                if child < EXTERN_REF {
                    parents[child as usize].push(i);
                }
            }
        }
    }
    while let Some(i) = queue.pop() {
        for &parent in &parents[i] {
            if std::mem::replace(&mut immutable[parent], false) {
                queue.push(parent);
            }
        }
    }
    writeln!(out, "static GC_IMMUTABLE:&[bool]=&{immutable:?};")?;
    writeln!(out, "static GC_SHARED:&[bool]=&{shared:?};")?;
    writeln!(out, "static GC_LIFTS:&[u32]=&{lift:?};")?;
    writeln!(out, "static GC_LOWERS:&[u32]=&{lower:?};")?;
    out.push_str("static GC_SHAPES:&[(bool,&[u32])]=&[");
    for (array, slots) in shapes {
        writeln!(out, "({array},&{slots:?}),")?;
    }
    out.push_str("];\n");
    Ok(())
}
