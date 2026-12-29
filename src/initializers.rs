//! Build constant expressions as straight-line Rust. Naming each intermediate
//! avoids nested mutable heap borrows and preserves the order of allocations.
use super::*;

fn pop(stack: &mut Vec<usize>) -> Res<usize> {
    stack
        .pop()
        .ok_or_else(|| "missing initializer operand".into())
}

fn fields(stack: &mut Vec<usize>, count: usize) -> Res<String> {
    let start = stack
        .len()
        .checked_sub(count)
        .ok_or("missing initializer fields")?;
    Ok(stack
        .drain(start..)
        .map(|i| format!("v{i}"))
        .collect::<Vec<_>>()
        .join(","))
}

pub(super) fn value(m: &Module, e: ConstExpr) -> Res<String> {
    use Operator::*;
    let mut reader = e.get_operators_reader();
    let mut code = String::from("{");
    let mut stack = Vec::new();
    let mut id = 0;
    loop {
        let op = reader.read()?;
        let expr = match op {
            End => break,
            I32Const { value } => (value as u32).to_string(),
            I64Const { value } => (value as u64).to_string(),
            F32Const { value } => value.bits().to_string(),
            F64Const { value } => value.bits().to_string(),
            V128Const { value } => u128::from_le_bytes(*value.bytes()).to_string(),
            RefNull { .. } => u64::MAX.to_string(),
            RefFunc { function_index } => function_index.to_string(),
            GlobalGet { global_index: i } => {
                format!("(rt.globals[{i}] as u128)|((rt.high_globals[{i}] as u128)<<64)")
            }
            AnyConvertExtern | ExternConvertAny => continue,
            RefI31 | RefI31Shared => format!("u128::from(gc::i31(v{} as u64))", pop(&mut stack)?),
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
                let desc = if matches!(op, StructNewDesc { .. } | StructNewDefaultDesc { .. }) {
                    Some(pop(&mut stack)?)
                } else {
                    None
                };
                let layout = &m.fields[t as usize];
                let args = if matches!(op, StructNew { .. } | StructNewDesc { .. }) {
                    fields(&mut stack, layout.len())?
                } else {
                    layout
                        .iter()
                        .map(|f| f.default.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                };
                if let Some(d) = desc {
                    format!("u128::from(rt.heap.described(init_types[{t}],&[{args}],v{d} as u64)?)")
                } else {
                    format!("u128::from(rt.heap.struct_new(init_types[{t}],&[{args}])?)")
                }
            }
            ArrayNew {
                array_type_index: t,
            }
            | ArrayNewDefault {
                array_type_index: t,
            } => {
                let n = pop(&mut stack)?;
                let init = if matches!(op, ArrayNew { .. }) {
                    format!("v{}", pop(&mut stack)?)
                } else {
                    m.fields[t as usize][0].default.to_string()
                };
                format!("u128::from(rt.heap.array_new(init_types[{t}],{init},v{n} as u64)?)")
            }
            ArrayNewFixed {
                array_type_index: t,
                array_size: n,
            } => {
                let args = fields(&mut stack, n as usize)?;
                format!("u128::from(rt.heap.array_fixed(init_types[{t}],&[{args}])?)")
            }
            I32Add | I32Sub | I32Mul | I64Add | I64Sub | I64Mul => {
                let right = pop(&mut stack)?;
                let left = pop(&mut stack)?;
                let ty = if matches!(op, I32Add | I32Sub | I32Mul) {
                    "u32"
                } else {
                    "u64"
                };
                let method = match op {
                    I32Add | I64Add => "add",
                    I32Sub | I64Sub => "sub",
                    _ => "mul",
                };
                format!("u128::from((v{left} as {ty}).wrapping_{method}(v{right} as {ty}))")
            }
            _ => return Err(format!("unsupported initializer {op:?}").into()),
        };
        let expr = match op {
            StructNew {
                struct_type_index: t,
            }
            | StructNewDefault {
                struct_type_index: t,
            }
            | StructNewDesc {
                struct_type_index: t,
            }
            | StructNewDefaultDesc {
                struct_type_index: t,
            }
            | ArrayNew {
                array_type_index: t,
            }
            | ArrayNewDefault {
                array_type_index: t,
            }
            | ArrayNewFixed {
                array_type_index: t,
                ..
            } if m.shared_types[t as usize] => format!("rt.entities(true,|rt|Ok({expr}))?"),
            _ => expr,
        };
        if id == 0 && reader.is_end_then_eof() && expr.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(format!("{expr}u128"));
        }
        write!(code, "let v{id}:u128={expr};")?;
        stack.push(id);
        id += 1;
    }
    if stack.len() != 1 {
        return Err("invalid initializer stack height".into());
    }
    write!(code, "v{}}}", stack[0])?;
    Ok(code)
}
