// Nonlinear-memory atomics share a single sequentially consistent lock.
// This also implements the weaker acquire/release contract.
use super::*;

pub(super) fn guard(m: &Module, op: &Operator<'_>, h: usize) -> Option<String> {
    if !m.entities() {
        return None;
    }
    let ty = match *op {
        GlobalGet { global_index: i } | GlobalSet { global_index: i }
            if m.global_types[i as usize].shared =>
        {
            return Some("false".into());
        }
        TableGet { .. }
        | TableSet { .. }
        | TableSize { .. }
        | TableGrow { .. }
        | TableCopy { .. }
        | TableFill { .. }
        | Operator::TableInit { .. }
            if !m.shared_tables.is_empty() =>
        {
            return Some("false".into());
        }
        StructNew {
            struct_type_index: i,
        }
        | StructNewDefault {
            struct_type_index: i,
        }
        | StructNewDesc {
            struct_type_index: i,
        }
        | StructNewDefaultDesc {
            struct_type_index: i,
        }
        | StructGet {
            struct_type_index: i,
            ..
        }
        | StructGetS {
            struct_type_index: i,
            ..
        }
        | StructGetU {
            struct_type_index: i,
            ..
        }
        | StructSet {
            struct_type_index: i,
            ..
        }
        | ArrayNew {
            array_type_index: i,
        }
        | ArrayNewDefault {
            array_type_index: i,
        }
        | ArrayNewFixed {
            array_type_index: i,
            ..
        }
        | ArrayNewData {
            array_type_index: i,
            ..
        }
        | ArrayNewElem {
            array_type_index: i,
            ..
        }
        | ArrayGet {
            array_type_index: i,
        }
        | ArrayGetS {
            array_type_index: i,
        }
        | ArrayGetU {
            array_type_index: i,
        }
        | ArraySet {
            array_type_index: i,
        }
        | ArrayFill {
            array_type_index: i,
        }
        | ArrayInitData {
            array_type_index: i,
            ..
        }
        | ArrayInitElem {
            array_type_index: i,
            ..
        }
        | RefGetDesc { type_index: i } => i,
        ArrayLen
        | RefCastNullable { .. }
        | RefCastNonNull { .. }
        | RefTestNullable { .. }
        | RefTestNonNull { .. }
        | RefCastDescEqNonNull { .. }
        | RefCastDescEqNullable { .. } => return Some(format!("gc::is_shared(x[{}])", h - 1)),
        _ => return None,
    };
    m.shared_types[ty as usize].then(|| "true".into())
}

pub(super) fn atomic(
    m: &Module,
    out: &mut String,
    r: &mut BinaryReader<'_>,
    op: u32,
    h: usize,
) -> Res<()> {
    if op == 0x72 {
        writeln!(out, "x[{}]=gc::i31(x[{}]);", h - 1, h - 1)?;
        return Ok(());
    }
    r.read_u8()?; // validated ordering
    let index = r.read_var_u32()? as usize;
    // Common operation indices: get, get_s, get_u, set, add through cmpxchg.
    let (operation, base, bytes, shared, field) = match op {
        0x4f..=0x57 => {
            let g = m.global_types[index];
            (
                if op == 0x4f { 0 } else { op - 0x50 + 3 },
                0,
                if g.content_type == ValType::I32 { 4 } else { 8 },
                false,
                0,
            )
        }
        0x58..=0x5b => ([0, 3, 9, 10][op as usize - 0x58], 1, 8, false, 0),
        0x5c..=0x66 => {
            let field = r.read_var_u32()? as usize;
            (
                op - 0x5c,
                1,
                m.fields[index][field].bytes,
                m.shared_types[index],
                field,
            )
        }
        0x67..=0x71 => (
            op - 0x67,
            2,
            m.fields[index][0].bytes,
            m.shared_types[index],
            0,
        ),
        _ => return Err("invalid managed atomic opcode".into()),
    };
    let args = match operation {
        0..=2 => 0,
        10 => 2,
        _ => 1,
    };
    let dst = h.checked_sub(base + args).ok_or("missing atomic operand")?;
    let second = dst + 1;
    let bound = (0x4f..=0x57).contains(&op) && m.bound_global(index);
    let (read, write) = match op {
        _ if bound => (
            format!("rt.decode_global({index},*cell) as u64"),
            format!("*cell=rt.encode_global({index},new as u128)?;"),
        ),
        0x4f..=0x57 => (
            format!("rt.globals[{index}]"),
            format!("rt.globals[{index}]=new;"),
        ),
        0x58..=0x5b => (
            format!("rt.table_get_at({index},x[{dst}])?"),
            format!("rt.table_set_at({index},x[{dst}],new)?;"),
        ),
        0x5c..=0x66 => (
            format!("rt.heap.struct_get(x[{dst}],{field})? as u64"),
            format!("rt.heap.struct_set(x[{dst}],{field},new as u128)?;"),
        ),
        _ => (
            format!("rt.heap.array_get(x[{dst}],x[{second}])? as u64"),
            format!("rt.heap.array_set(x[{dst}],x[{second}],new as u128)?;"),
        ),
    };
    let mask = match bytes {
        1 => 255,
        2 => 65535,
        4 => u32::MAX as u64,
        _ => u64::MAX,
    };
    write!(out, "rt.entities({shared},|rt|{{")?;
    if bound {
        write!(
            out,
            "let mut cell=rt.bound_global({index}).ok_or(Trap::UnknownImport)?.lock().map_err(|_|Trap::ResourceLimitExceeded)?;"
        )?;
    }
    write!(out, "let old=({read})&{mask}u64;")?;
    if args != 0 {
        let arg = h - 1;
        let new = match operation {
            3 | 9 => format!("x[{arg}]"),
            4 => format!("old.wrapping_add(x[{arg}])"),
            5 => format!("old.wrapping_sub(x[{arg}])"),
            6 => format!("old&x[{arg}]"),
            7 => format!("old|x[{arg}]"),
            8 => format!("old^x[{arg}]"),
            10 => format!("if old==(x[{}]&{mask}u64){{x[{arg}]}}else{{old}}", arg - 1),
            _ => return Err("invalid atomic action".into()),
        };
        write!(out, "let new=({new})&{mask}u64;{write}")?;
    }
    if operation == 1 {
        write!(
            out,
            "x[{dst}]=gc::unpack(old as u128,{},true) as u64;",
            bytes * 8
        )?;
    } else if operation != 3 {
        write!(out, "x[{dst}]=old;")?;
    }
    writeln!(out, "Ok(())}})?;")?;
    Ok(())
}
