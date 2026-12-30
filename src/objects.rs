//! Object layouts are derived from validated module types. All object storage
//! uses generation-checked handles. A null reference is represented by all ones.
use super::*;
use Operator::*;

#[derive(Clone, Copy)]
pub(super) struct Field {
    pub(super) ty: FieldType,
    bits: u8,
    pub(super) bytes: usize,
    pub(super) default: u64,
}
impl Field {
    pub fn new(ty: FieldType) -> Self {
        let bits = match ty.element_type {
            StorageType::I8 => 8,
            StorageType::I16 => 16,
            _ => 0,
        };
        Self {
            ty,
            bits,
            bytes: match ty.element_type {
                StorageType::I8 => 1,
                StorageType::I16 => 2,
                StorageType::Val(ValType::I32 | ValType::F32) => 4,
                StorageType::Val(ValType::I64 | ValType::F64) => 8,
                StorageType::Val(ValType::V128) => 16,
                StorageType::Val(ValType::Ref(_)) => 0,
            },
            default: if matches!(ty.element_type, StorageType::Val(ValType::Ref(_))) {
                u64::MAX
            } else {
                0
            },
        }
    }
}
pub(super) fn lower(m: &Module, op: &Operator, top: usize, out: &mut String) -> Res<()> {
    let a = top.saturating_sub(1);
    let b = top.saturating_sub(2);
    let c = top.saturating_sub(3);
    let word = |i: usize| {
        if m.wide {
            format!("combine(x[{i}],hi[{i}])")
        } else {
            format!("x[{i}] as u128")
        }
    };
    let list = |lo: usize| {
        if m.wide {
            format!("&({lo}..{top}).map(|j|combine(x[j],hi[j])).collect::<Vec<u128>>()")
        } else {
            format!("&x[{lo}..{top}].iter().map(|&v|u128::from(v)).collect::<Vec<_>>()")
        }
    };
    let get = |i: usize, expr: String, field: Field, signed: bool| {
        format!(
            "{{let v=gc::unpack({expr},{},{signed}); x[{i}]=v as u64;if WIDE{{hi[{i}]=(v>>64) as u64;}}}}",
            field.bits
        )
    };
    let fields = |ty: u32| &m.fields[ty as usize];
    // Collect only at an allocation site, before its operands are consumed.
    // Locals and the operand stack are live in the prefix ending at top.
    let allocation = match op {
        StructNewDesc {
            struct_type_index: t,
        }
        | StructNewDefaultDesc {
            struct_type_index: t,
        }
        | StructNew {
            struct_type_index: t,
        }
        | StructNewDefault {
            struct_type_index: t,
        } => Some(fields(*t).len().to_string()),
        ArrayNewFixed { array_size, .. } => Some(array_size.to_string()),
        ArrayNew { .. } | ArrayNewDefault { .. } | ArrayNewData { .. } | ArrayNewElem { .. } => {
            Some(format!("x[{a}]"))
        }
        _ => None,
    };
    if let Some(fields) = allocation {
        writeln!(
            out,
            "if rt.heap.pressure({fields}){{rt.collect(&x[..{top}])?;}}"
        )?;
    }
    match op {
        // Host extern identifiers use the low 32 bits. A guest reference
        // round-tripped through externref retains its tagged representation.
        AnyConvertExtern | ExternConvertAny => {}
        RefEq => writeln!(out, "x[{b}]=(x[{b}]==x[{a}]) as u64;")?,
        RefI31 => writeln!(out, "x[{a}]=gc::i31(x[{a}]);")?,
        I31GetS | I31GetU => writeln!(
            out,
            "x[{a}]=gc::i31_get(x[{a}],{})?;",
            matches!(op, I31GetS)
        )?,
        StructNewDesc {
            struct_type_index: t,
        }
        | StructNewDefaultDesc {
            struct_type_index: t,
        }
        | StructNew {
            struct_type_index: t,
        }
        | StructNewDefault {
            struct_type_index: t,
        } => {
            let desc = matches!(op, StructNewDesc { .. } | StructNewDefaultDesc { .. });
            let top = top - usize::from(desc);
            let layout = fields(*t);
            let (dst, values) = if matches!(op, StructNew { .. } | StructNewDesc { .. }) {
                let lo = top - layout.len();
                (
                    lo,
                    if desc && m.wide {
                        format!("&({lo}..{top}).map(|j|combine(x[j],hi[j])).collect::<Vec<u128>>()")
                    } else if desc {
                        format!("&x[{lo}..{top}].iter().map(|&v|u128::from(v)).collect::<Vec<_>>()")
                    } else {
                        list(lo)
                    },
                )
            } else {
                let vals = layout.iter().map(|f| f.default).collect::<Vec<_>>();
                (top, format!("&{vals:?}"))
            };
            if desc {
                writeln!(
                    out,
                    "x[{dst}]=rt.heap.described({},{values},x[{top}])?;",
                    m.canonical(*t)
                )?
            } else {
                writeln!(
                    out,
                    "x[{dst}]=rt.heap.struct_new({},{values})?;",
                    m.canonical(*t)
                )?
            }
        }
        StructGet {
            struct_type_index: t,
            field_index: i,
        }
        | StructGetS {
            struct_type_index: t,
            field_index: i,
        }
        | StructGetU {
            struct_type_index: t,
            field_index: i,
        } => out.push_str(&get(
            a,
            format!("rt.heap.struct_get(x[{a}],{i})?"),
            fields(*t)[*i as usize],
            matches!(op, StructGetS { .. }),
        )),
        StructSet { field_index: i, .. } => {
            writeln!(out, "rt.heap.struct_set(x[{b}],{i},{})?;", word(a))?
        }
        ArrayNewData {
            array_type_index: t,
            array_data_index: d,
        } => writeln!(
            out,
            "x[{b}]=rt.heap.array_new_data({},rt.data[{d}],x[{b}],x[{a}],{})?;",
            m.canonical(*t),
            fields(*t)[0].bytes
        )?,
        ArrayInitData {
            array_type_index: t,
            array_data_index: d,
        } => writeln!(
            out,
            "rt.heap.array_init_data(x[{}],x[{c}],rt.data[{d}],x[{b}],x[{a}],{})?;",
            top - 4,
            fields(*t)[0].bytes
        )?,
        ArrayNewElem {
            array_type_index: t,
            array_elem_index: e,
        } => writeln!(
            out,
            "x[{b}]=rt.heap.array_new_elem({},&rt.elements[{e}],x[{b}],x[{a}])?;",
            m.canonical(*t)
        )?,
        ArrayInitElem {
            array_elem_index: e,
            ..
        } => writeln!(
            out,
            "rt.heap.array_init_elem(x[{}],x[{c}],&rt.elements[{e}],x[{b}],x[{a}])?;",
            top - 4
        )?,
        ArrayNew {
            array_type_index: t,
        } => writeln!(
            out,
            "x[{b}]=rt.heap.array_new({},{},x[{a}])?;",
            m.canonical(*t),
            word(b)
        )?,
        ArrayNewDefault {
            array_type_index: t,
        } => writeln!(
            out,
            "x[{a}]=rt.heap.array_new({},{},x[{a}])?;",
            m.canonical(*t),
            fields(*t)[0].default
        )?,
        ArrayNewFixed {
            array_type_index: t,
            array_size: n,
        } => {
            let lo = top - *n as usize;
            writeln!(
                out,
                "x[{lo}]=rt.heap.array_fixed({},{})?;",
                m.canonical(*t),
                list(lo)
            )?
        }
        ArrayLen => writeln!(out, "x[{a}]=rt.heap.array_len(x[{a}])?;")?,
        ArrayGet {
            array_type_index: t,
        }
        | ArrayGetS {
            array_type_index: t,
        }
        | ArrayGetU {
            array_type_index: t,
        } => out.push_str(&get(
            b,
            format!("rt.heap.array_get(x[{b}],x[{a}])?"),
            fields(*t)[0],
            matches!(op, ArrayGetS { .. }),
        )),
        ArraySet { .. } => writeln!(out, "rt.heap.array_set(x[{c}],x[{b}],{})?;", word(a))?,
        ArrayFill { .. } => writeln!(
            out,
            "rt.heap.array_fill(x[{}],x[{c}],{},x[{a}])?;",
            top - 4,
            word(b)
        )?,
        ArrayCopy {
            array_type_index_dst: dst,
            array_type_index_src: src,
        } => {
            let shared = m.shared_types[*dst as usize];
            let args = format!("x[{}],x[{}],x[{c}],x[{b}],x[{a}]", top - 5, top - 4);
            if shared != m.shared_types[*src as usize] {
                writeln!(out, "rt.copy_across_heaps({shared},{args})?;")?;
            } else if shared {
                writeln!(out, "rt.entities(true,|rt|rt.heap.array_copy({args}))?;")?;
            } else {
                writeln!(out, "rt.heap.array_copy({args})?;")?;
            }
        }
        RefGetDesc { .. } => writeln!(out, "x[{a}]=rt.heap.descriptor(x[{a}])?;")?,
        RefCastDescEqNonNull { .. } | RefCastDescEqNullable { .. } => writeln!(
            out,
            "if !rt.heap.matches_descriptor(x[{b}],x[{a}],{})?{{return Err(Trap::InvalidReference)}}",
            matches!(op, RefCastDescEqNullable { .. })
        )?,
        RefCastNullable { hty }
        | RefCastNonNull { hty }
        | RefTestNullable { hty }
        | RefTestNonNull { hty } => {
            let nullable = matches!(op, RefCastNullable { .. } | RefTestNullable { .. });
            let check = test(m, *hty, a, nullable)?;
            if matches!(op, RefCastNullable { .. } | RefCastNonNull { .. }) {
                writeln!(out, "if !({check}){{return Err(Trap::InvalidReference)}}")?
            } else {
                writeln!(out, "x[{a}]=({check}) as u64;")?
            }
        }
        _ => return Err(format!("unsupported GC operator {op:?}").into()),
    }
    Ok(())
}
// Share the validated single-inheritance graph across all ref.test, ref.cast
// and br_on_cast sites. Parent IDs are canonical, including for type aliases.
// Roots point to themselves. Exact matches avoid touching the table.
pub(super) fn emit_subtyping(m: &Module, out: &mut String) -> Res<()> {
    let parents = if m.parents.iter().any(Option::is_some) {
        m.parents
            .iter()
            .enumerate()
            .map(|(i, &parent)| m.canonical(parent.unwrap_or(i as u32)))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    writeln!(out, "static GC_PARENTS:&[u32]=&{parents:?};")?;
    out.push_str(
        r#"#[inline]
pub fn gc_subtype(mut actual: u32, target: u32) -> bool {
    while actual != target {
        let Some(&parent) = GC_PARENTS.get(actual as usize) else { return false };
        if parent == actual { return false; }
        actual = parent;
    }
    true
}
"#,
    );
    Ok(())
}

pub(super) fn test(m: &Module, ty: HeapType, slot: usize, nullable: bool) -> Res<String> {
    use AbstractHeapType::*;
    let r = format!("x[{slot}]");
    let check = match ty {
        HeapType::Exact(idx) => {
            let i = idx.as_module_index().ok_or("non-module exact type")?;
            let id = m.canonical(i);
            if m.object[i as usize] {
                format!("rt.heap.type_id({r})==Ok({id})")
            } else {
                let slot = format!("usize::try_from({r}).ok()");
                format!("{slot}.and_then(|i|function_signature(rt,i))==Some({id})")
            }
        }
        HeapType::Concrete(index) => {
            let i = index.as_module_index().ok_or("non-module heap type")?;
            if m.object[i as usize] {
                format!(
                    "rt.heap.type_id({r}).is_ok_and(|id|gc_subtype(id,{}))",
                    m.canonical(i)
                )
            } else {
                format!("indirect_at({r},{},rt).is_ok()", m.canonical(i))
            }
        }
        HeapType::Abstract { ty, .. } => match ty {
            Any | Func | Extern | Exn => "true".into(),
            Eq if !m.private.is_empty() => {
                format!("gc::is_i31({r})||rt.heap.type_id({r}).is_ok_and(|id|!gc_private(id))")
            }
            Struct if !m.private.is_empty() => format!(
                "rt.heap.type_id({r}).is_ok_and(|id|!gc_private(id))&&!rt.heap.is_array({r})"
            ),
            Eq => format!("gc::is_i31({r})||rt.heap.type_id({r}).is_ok()"),
            Struct => format!("rt.heap.type_id({r}).is_ok()&&!rt.heap.is_array({r})"),
            Array => format!("rt.heap.is_array({r})"),
            I31 => format!("gc::is_i31({r})"),
            None | NoFunc | NoExtern | NoExn => "false".into(),
            _ => return Err("unsupported abstract heap type".into()),
        },
    };
    Ok(format!("if {r}==u64::MAX{{{nullable}}}else{{{check}}}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cast_site_size_is_independent_of_descendant_count() {
        fn check(n: usize) -> String {
            let source = format!(
                "(module (type (sub (struct))) {})",
                "(type (sub 0 (struct (field i32))))".repeat(n)
            );
            let bytes = wat::parse_str(source).unwrap();
            let (module, _) = parse(&bytes).unwrap();
            let ty = HeapType::Concrete(UnpackedIndex::Module(0));
            test(&module, ty, 0, false).unwrap()
        }
        assert_eq!(check(1), check(4096));
    }
}
