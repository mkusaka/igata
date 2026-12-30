//! Recover the final core type indices after module relocation. The canonical
//! validator already checked each record field and array element type.
use super::*;

fn slot(t: ValType) -> u32 {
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

pub(super) fn emit(wasm: &[u8], lifts: usize, lowers: usize, out: &mut String) -> Res<()> {
    let mut funcs = Vec::new();
    let mut shapes = Vec::new();
    let mut lift = vec![u32::MAX; lifts];
    let mut lower = vec![u32::MAX; lowers];
    if !wasm.is_empty() {
        for payload in Parser::new(0).parse_all(wasm) {
            match payload? {
                Payload::TypeSection(groups) => {
                    for group in groups {
                        for ty in group?.into_types() {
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
    }
    writeln!(out, "static GC_LIFTS:&[u32]=&{lift:?};")?;
    writeln!(out, "static GC_LOWERS:&[u32]=&{lower:?};")?;
    out.push_str("static GC_SHAPES:&[(bool,&[u32])]=&[");
    for (array, slots) in shapes {
        writeln!(out, "({array},&{slots:?}),")?;
    }
    out.push_str("];\n");
    Ok(())
}
