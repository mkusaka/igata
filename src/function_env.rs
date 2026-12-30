//! Closed-world specialization for the JIT interface experiment. Code is
//! restricted to whole, named candidate data segments. The compiler validates
//! each candidate under the declared environment. Runtime selection compares
//! the entire byte sequence with those compiled into the guest.
use super::*;
use std::collections::BTreeMap;
use wast::lexer::{Lexer, TokenKind};
#[derive(Default)]
struct Env<'a> {
    funcs: Vec<&'a str>,
    globals: Vec<&'a str>,
    memories: Vec<&'a str>,
}

impl Env<'_> {
    fn memory(&self, index: u32) -> Res<&str> {
        self.memories
            .get(index as usize)
            .copied()
            .ok_or_else(|| "memory outside environment".into())
    }

    fn access(&self, s: &mut String, name: &str, arg: MemArg) -> Res<()> {
        // The binary reader decodes proposal flags as well. Never erase an
        // ordering, array target or invalid alignment during WAT conversion.
        let MemArgTarget::Memory(index) = arg.target else {
            return Err("expected linear memory".into());
        };
        if arg.ordering.is_some() || arg.align > arg.max_align {
            return Err("invalid environment memory access".into());
        }
        write!(
            s,
            " {name} {} offset={} align={}",
            self.memory(index)?,
            arg.offset,
            1u32 << arg.align
        )?;
        Ok(())
    }
}

// Emit an integer significand and binary exponent, preserving every bit
// including negative zero and the original sign and payload of each NaN.
fn float_literal(bits: u64, fraction_bits: u32, exponent_bits: u32) -> String {
    let sign = if bits >> (fraction_bits + exponent_bits) == 0 {
        ""
    } else {
        "-"
    };
    let mask = (1 << exponent_bits) - 1;
    let exponent = (bits >> fraction_bits) & mask;
    let implicit = 1 << fraction_bits;
    let fraction = bits & (implicit - 1);
    if exponent == mask {
        if fraction == 0 {
            return format!("{sign}inf");
        }
        return format!("{sign}nan:0x{fraction:x}");
    }
    let significand = if exponent == 0 {
        fraction
    } else {
        fraction | implicit
    };
    let power = exponent.max(1) as i32 - (mask / 2) as i32 - fraction_bits as i32;
    format!("{sign}0x{significand:x}p{power}")
}

fn body(data: &[u8], env: &Env) -> Res<String> {
    use Operator::*;
    let b = FunctionBody::new(BinaryReader::new(data, 0));
    let mut s = String::new();
    let mut slots = 0;
    for local in b.get_locals_reader()? {
        let (n, t) = local?;
        if !matches!(t, ValType::I32 | ValType::I64 | ValType::F32 | ValType::F64)
            || n > 256 - slots
        {
            return Err("unsupported environment local".into());
        }
        slots += n;
        for _ in 0..n {
            write!(s, "(local {t})")?
        }
    }
    let mut r = b.get_operators_reader()?;
    while !r.eof() {
        let op = r.read()?;
        match op {
            End if r.eof() => {
                // An end closing an inner block cannot also close the function.
                r.finish()?;
                return Ok(s);
            }
            Operator::BrTable { targets } => {
                s.push_str(" br_table");
                for target in targets.targets() {
                    write!(s, " {}", target?)?;
                }
                write!(s, " {}", targets.default())?;
            }
            TypedSelect {
                ty: ty @ (ValType::I32 | ValType::I64 | ValType::F32 | ValType::F64),
            } => {
                write!(s, " select (result {ty})")?;
            }
            Block { blockty } | Loop { blockty } | If { blockty } => {
                let keyword = match op {
                    Block { .. } => "block",
                    Loop { .. } => "loop",
                    _ => "if",
                };
                write!(s, " {keyword}")?;
                match blockty {
                    BlockType::Empty => {}
                    BlockType::Type(
                        t @ (ValType::I32 | ValType::I64 | ValType::F32 | ValType::F64),
                    ) => write!(s, " (result {t})")?,
                    _ => return Err("unsupported environment block type".into()),
                }
            }
            LocalGet { local_index } => write!(s, " local.get {local_index}")?,
            LocalSet { local_index } => write!(s, " local.set {local_index}")?,
            LocalTee { local_index } => write!(s, " local.tee {local_index}")?,
            I32Const { value } => write!(s, " i32.const {value}")?,
            I64Const { value } => write!(s, " i64.const {value}")?,
            F32Const { value } => write!(
                s,
                " f32.const {}",
                float_literal(value.bits().into(), 23, 8)
            )?,
            F64Const { value } => write!(s, " f64.const {}", float_literal(value.bits(), 52, 11))?,
            I32Load { memarg } => env.access(&mut s, "i32.load", memarg)?,
            I64Load { memarg } => env.access(&mut s, "i64.load", memarg)?,
            F32Load { memarg } => env.access(&mut s, "f32.load", memarg)?,
            F64Load { memarg } => env.access(&mut s, "f64.load", memarg)?,
            I32Load8S { memarg } => env.access(&mut s, "i32.load8_s", memarg)?,
            I32Load8U { memarg } => env.access(&mut s, "i32.load8_u", memarg)?,
            I32Load16S { memarg } => env.access(&mut s, "i32.load16_s", memarg)?,
            I32Load16U { memarg } => env.access(&mut s, "i32.load16_u", memarg)?,
            I64Load8S { memarg } => env.access(&mut s, "i64.load8_s", memarg)?,
            I64Load8U { memarg } => env.access(&mut s, "i64.load8_u", memarg)?,
            I64Load16S { memarg } => env.access(&mut s, "i64.load16_s", memarg)?,
            I64Load16U { memarg } => env.access(&mut s, "i64.load16_u", memarg)?,
            I64Load32S { memarg } => env.access(&mut s, "i64.load32_s", memarg)?,
            I64Load32U { memarg } => env.access(&mut s, "i64.load32_u", memarg)?,
            I32Store { memarg } => env.access(&mut s, "i32.store", memarg)?,
            I64Store { memarg } => env.access(&mut s, "i64.store", memarg)?,
            F32Store { memarg } => env.access(&mut s, "f32.store", memarg)?,
            F64Store { memarg } => env.access(&mut s, "f64.store", memarg)?,
            I32Store8 { memarg } => env.access(&mut s, "i32.store8", memarg)?,
            I32Store16 { memarg } => env.access(&mut s, "i32.store16", memarg)?,
            I64Store8 { memarg } => env.access(&mut s, "i64.store8", memarg)?,
            I64Store16 { memarg } => env.access(&mut s, "i64.store16", memarg)?,
            I64Store32 { memarg } => env.access(&mut s, "i64.store32", memarg)?,
            MemorySize { mem } => write!(s, " memory.size {}", env.memory(mem)?)?,
            MemoryGrow { mem } => write!(s, " memory.grow {}", env.memory(mem)?)?,
            MemoryFill { mem } => write!(s, " memory.fill {}", env.memory(mem)?)?,
            MemoryCopy { dst_mem, src_mem } => write!(
                s,
                " memory.copy {} {}",
                env.memory(dst_mem)?,
                env.memory(src_mem)?
            )?,
            Br { relative_depth } => write!(s, " br {relative_depth}")?,
            BrIf { relative_depth } => write!(s, " br_if {relative_depth}")?,
            Call { function_index } | ReturnCall { function_index } => write!(
                s,
                " {} {}",
                if matches!(op, Call { .. }) {
                    "call"
                } else {
                    "return_call"
                },
                env.funcs
                    .get(function_index as usize)
                    .ok_or("function outside environment")?
            )?,
            GlobalGet { global_index } => write!(
                s,
                " global.get {}",
                env.globals
                    .get(global_index as usize)
                    .ok_or("global outside environment")?
            )?,
            GlobalSet { global_index } => write!(
                s,
                " global.set {}",
                env.globals
                    .get(global_index as usize)
                    .ok_or("global outside environment")?
            )?,
            other => {
                s.push(' ');
                s.push_str(match other {
                    Else => "else",
                    End => "end",
                    Return => "return",
                    Select => "select",
                    Unreachable => "unreachable",
                    Drop => "drop",
                    Nop => "nop",
                    I32Eqz => "i32.eqz",
                    I32Eq => "i32.eq",
                    I32Ne => "i32.ne",
                    I32LtS => "i32.lt_s",
                    I32LtU => "i32.lt_u",
                    I32GtS => "i32.gt_s",
                    I32GtU => "i32.gt_u",
                    I32LeS => "i32.le_s",
                    I32LeU => "i32.le_u",
                    I32GeS => "i32.ge_s",
                    I32GeU => "i32.ge_u",
                    I32Clz => "i32.clz",
                    I32Ctz => "i32.ctz",
                    I32Popcnt => "i32.popcnt",
                    I32Add => "i32.add",
                    I32Sub => "i32.sub",
                    I32Mul => "i32.mul",
                    I32DivS => "i32.div_s",
                    I32DivU => "i32.div_u",
                    I32RemS => "i32.rem_s",
                    I32RemU => "i32.rem_u",
                    I32And => "i32.and",
                    I32Or => "i32.or",
                    I32Xor => "i32.xor",
                    I32Shl => "i32.shl",
                    I32ShrS => "i32.shr_s",
                    I32ShrU => "i32.shr_u",
                    I32Rotl => "i32.rotl",
                    I32Rotr => "i32.rotr",
                    I32Extend8S => "i32.extend8_s",
                    I32Extend16S => "i32.extend16_s",
                    I32WrapI64 => "i32.wrap_i64",
                    I64Eqz => "i64.eqz",
                    I64Eq => "i64.eq",
                    I64Ne => "i64.ne",
                    I64LtS => "i64.lt_s",
                    I64LtU => "i64.lt_u",
                    I64GtS => "i64.gt_s",
                    I64GtU => "i64.gt_u",
                    I64LeS => "i64.le_s",
                    I64LeU => "i64.le_u",
                    I64GeS => "i64.ge_s",
                    I64GeU => "i64.ge_u",
                    I64Clz => "i64.clz",
                    I64Ctz => "i64.ctz",
                    I64Popcnt => "i64.popcnt",
                    I64Add => "i64.add",
                    I64Sub => "i64.sub",
                    I64Mul => "i64.mul",
                    I64DivS => "i64.div_s",
                    I64DivU => "i64.div_u",
                    I64RemS => "i64.rem_s",
                    I64RemU => "i64.rem_u",
                    I64And => "i64.and",
                    I64Or => "i64.or",
                    I64Xor => "i64.xor",
                    I64Shl => "i64.shl",
                    I64ShrS => "i64.shr_s",
                    I64ShrU => "i64.shr_u",
                    I64Rotl => "i64.rotl",
                    I64Rotr => "i64.rotr",
                    I64Extend8S => "i64.extend8_s",
                    I64Extend16S => "i64.extend16_s",
                    I64Extend32S => "i64.extend32_s",
                    I64ExtendI32S => "i64.extend_i32_s",
                    I64ExtendI32U => "i64.extend_i32_u",
                    F32Eq => "f32.eq",
                    F32Ne => "f32.ne",
                    F32Lt => "f32.lt",
                    F32Gt => "f32.gt",
                    F32Le => "f32.le",
                    F32Ge => "f32.ge",
                    F32Abs => "f32.abs",
                    F32Neg => "f32.neg",
                    F32Ceil => "f32.ceil",
                    F32Floor => "f32.floor",
                    F32Trunc => "f32.trunc",
                    F32Nearest => "f32.nearest",
                    F32Sqrt => "f32.sqrt",
                    F32Add => "f32.add",
                    F32Sub => "f32.sub",
                    F32Mul => "f32.mul",
                    F32Div => "f32.div",
                    F32Min => "f32.min",
                    F32Max => "f32.max",
                    F32Copysign => "f32.copysign",
                    F32ConvertI32S => "f32.convert_i32_s",
                    I32TruncF32S => "i32.trunc_f32_s",
                    I32TruncSatF32S => "i32.trunc_sat_f32_s",
                    F32ConvertI32U => "f32.convert_i32_u",
                    I32TruncF32U => "i32.trunc_f32_u",
                    I32TruncSatF32U => "i32.trunc_sat_f32_u",
                    F32ConvertI64S => "f32.convert_i64_s",
                    I64TruncF32S => "i64.trunc_f32_s",
                    I64TruncSatF32S => "i64.trunc_sat_f32_s",
                    F32ConvertI64U => "f32.convert_i64_u",
                    I64TruncF32U => "i64.trunc_f32_u",
                    I64TruncSatF32U => "i64.trunc_sat_f32_u",
                    I32ReinterpretF32 => "i32.reinterpret_f32",
                    F32ReinterpretI32 => "f32.reinterpret_i32",
                    F32DemoteF64 => "f32.demote_f64",
                    F64Eq => "f64.eq",
                    F64Ne => "f64.ne",
                    F64Lt => "f64.lt",
                    F64Gt => "f64.gt",
                    F64Le => "f64.le",
                    F64Ge => "f64.ge",
                    F64Abs => "f64.abs",
                    F64Neg => "f64.neg",
                    F64Ceil => "f64.ceil",
                    F64Floor => "f64.floor",
                    F64Trunc => "f64.trunc",
                    F64Nearest => "f64.nearest",
                    F64Sqrt => "f64.sqrt",
                    F64Add => "f64.add",
                    F64Sub => "f64.sub",
                    F64Mul => "f64.mul",
                    F64Div => "f64.div",
                    F64Min => "f64.min",
                    F64Max => "f64.max",
                    F64Copysign => "f64.copysign",
                    F64ConvertI32S => "f64.convert_i32_s",
                    I32TruncF64S => "i32.trunc_f64_s",
                    I32TruncSatF64S => "i32.trunc_sat_f64_s",
                    F64ConvertI32U => "f64.convert_i32_u",
                    I32TruncF64U => "i32.trunc_f64_u",
                    I32TruncSatF64U => "i32.trunc_sat_f64_u",
                    F64ConvertI64S => "f64.convert_i64_s",
                    I64TruncF64S => "i64.trunc_f64_s",
                    I64TruncSatF64S => "i64.trunc_sat_f64_s",
                    F64ConvertI64U => "f64.convert_i64_u",
                    I64TruncF64U => "i64.trunc_f64_u",
                    I64TruncSatF64U => "i64.trunc_sat_f64_u",
                    I64ReinterpretF64 => "i64.reinterpret_f64",
                    F64ReinterpretI64 => "f64.reinterpret_i64",
                    F64PromoteF32 => "f64.promote_f32",
                    _ => return Err("outside the AOT environment subset".into()),
                })
            }
        }
    }
    Err("missing end".into())
}
pub fn encode(text: &str, globals: &mut string_text::Globals) -> Res<(Vec<u8>, constructors::Map)> {
    use TokenKind::{BlockComment, Id, LineComment, RParen, Whitespace};
    let mut tokens = vec![];
    for t in Lexer::new(text).iter(0) {
        let t = t?;
        if !matches!(t.kind, LineComment | BlockComment | Whitespace) {
            tokens.push(t)
        }
    }
    let mut prefix = "$__igata_dynamic".to_string();
    while text.contains(&prefix) {
        prefix.push('_')
    }
    let name = |i: usize| -> Res<&str> {
        let t = tokens
            .get(i)
            .filter(|t| matches!(t.kind, Id | TokenKind::Integer(_)))
            .ok_or("expected named environment operand")?;
        Ok(t.src(text))
    };
    let word = |i: usize| tokens.get(i).map(|t| t.src(text)).unwrap_or("");
    let mut i = 0;
    let mut s = String::new();
    let mut envs = BTreeMap::new();
    let mut sites = vec![];
    let mut candidates = vec![];
    while i + 1 < tokens.len() {
        if word(i) == "(" && word(i + 1) == "env" {
            let id = name(i + 2)?;
            i += 3;
            let mut env = Env::default();
            while word(i) == "(" {
                let dest = match word(i + 1) {
                    "func" => &mut env.funcs,
                    "global" => &mut env.globals,
                    "memory" => &mut env.memories,
                    _ => return Err("unsupported AOT environment kind".into()),
                };
                i += 2;
                while word(i) != ")" {
                    dest.push(name(i)?);
                    i += 1;
                }
                i += 1;
            }
            if word(i) != ")" || envs.insert(id, env).is_some() {
                return Err("invalid environment".into());
            }
            i += 1;
            continue;
        }
        if word(i) == "func.new" {
            write!(s, "call {prefix}{} ", sites.len())?;
            sites.push((name(i + 1)?, name(i + 2)?, name(i + 3)?));
            i += 4;
            continue;
        }
        if word(i) == "(" && word(i + 1) == "data" && word(i + 2).starts_with("$code_") {
            let mut depth = 1;
            let mut bytes = Vec::new();
            for t in &tokens[i + 3..] {
                match t.kind {
                    TokenKind::LParen => depth += 1,
                    RParen => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    TokenKind::String if depth == 1 => bytes.extend_from_slice(&t.string(text)),
                    _ => {}
                }
            }
            if bytes.len() > 4096 {
                return Err("AOT code candidate exceeds 4096 bytes".into());
            }
            candidates.push(bytes);
        }
        s.push_str(word(i));
        s.push(' ');
        i += 1;
    }
    if tokens.last().is_none_or(|t| t.kind != RParen)
        || sites.is_empty()
        || sites.len() > 64
        || sites.len().saturating_mul(candidates.len()) > 64
    {
        return Err("invalid AOT environment or too many specializations".into());
    }
    let mut probe = s.clone();
    // Resolve every binding even if no valid candidate happens to use it.
    // Probe exports are never present in the generated guest.
    for (i, env) in envs.values().enumerate() {
        for (kind, names) in [
            ("func", &env.funcs),
            ("global", &env.globals),
            ("memory", &env.memories),
        ] {
            for (j, id) in names.iter().enumerate() {
                write!(probe, r#"(export "{prefix}_{kind}_{i}_{j}" ({kind} {id}))"#)?;
            }
        }
    }
    for (i, (mem, ty, _)) in sites.iter().enumerate() {
        write!(
            probe,
            "(func {prefix}{i} (param i32 i32) (result (ref {ty})) memory.size {mem} drop unreachable)"
        )?;
    }
    probe.push(')');
    let (mut bytes, nested) = freeze::encode(&probe, &mut Default::default())?;
    half_lower::decode(&mut bytes)?;
    let (m, bodies) = parse(&bytes)?;
    let offset = bodies
        .len()
        .checked_sub(sites.len() + nested.len())
        .ok_or("invalid site count")?;
    // Numeric bindings must not reach the private site functions appended
    // to the probe. Parse WAT numbers exactly, including hexadecimal indices.
    for env in envs.values() {
        for id in &env.funcs {
            if !id.starts_with('$') {
                let buf = wast::parser::ParseBuffer::new(id)?;
                if wast::parser::parse::<u32>(&buf)? as usize >= m.imports.len() + offset {
                    return Err("function outside original module".into());
                }
            }
        }
    }
    let mut funcs = String::new();
    for (i, &(mem, ty, id)) in sites.iter().enumerate() {
        let env = envs.get(id).ok_or("unknown environment")?;
        let Operator::MemorySize { mem: index } =
            bodies[offset + i].1.get_operators_reader()?.read()?
        else {
            return Err("invalid code memory".into());
        };
        let memory = m.memories.get(index as usize).ok_or("unknown memory")?;
        if memory.shared {
            return Err("shared code memory is not supported".into());
        }
        let at = memory.index_type();
        write!(
            s,
            "(func {prefix}{i} (param {at} {at}) (result (ref {ty})) "
        )?;
        for (j, data) in candidates.iter().enumerate() {
            let Ok(code) = body(data, env) else { continue };
            let label = format!("{prefix}{i}_{j}");
            // Validate each generated body as a separate, unexported function.
            let f = format!("(func {label} (type {ty}) {code})(elem declare func {label})");
            let (mut trial, nested) = freeze::encode(
                &format!("{}{f})", &probe[..probe.len() - 1]),
                &mut Default::default(),
            )?;
            half_lower::decode(&mut trial)?;
            let (_, fs) = parse(&trial)?;
            let Some((func, b)) = fs.into_iter().nth_back(nested.len()) else {
                continue;
            };
            if func
                .into_validator(Default::default())
                .validate(&b)
                .is_err()
            {
                continue;
            }
            funcs.push_str(&f);
            write!(
                s,
                "local.get 1 {at}.const {} {at}.eq if i32.const 1 ",
                data.len()
            )?;
            // Compare full little-endian words and the exact tail. The
            // address remains a Wasm operand with checked displacements.
            let (words, tail) = data.as_chunks::<8>();
            for (k, &word) in words.iter().enumerate() {
                let value = i64::from_le_bytes(word);
                write!(
                    s,
                    "local.get 0 i64.load {mem} offset={} i64.const {value} i64.eq i32.and ",
                    k * 8
                )?;
            }
            for (j, &byte) in tail.iter().enumerate() {
                let k = data.len() - tail.len() + j;
                write!(
                    s,
                    "local.get 0 i32.load8_u {mem} offset={k} i32.const {byte} i32.eq i32.and "
                )?;
            }
            write!(s, "if ref.func {label} return end end ")?;
        }
        s.push_str(" unreachable)");
    }
    s.push_str(&funcs);
    s.push(')');
    freeze::encode(&s, globals)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_must_resolve_inside_the_original_module() {
        let module = r#"(module
            (type $t (func))
            (memory 1)
            (global $g i32 (i32.const 42))
            (env $e (func $entry) (global $g))
            (func $entry i32.const 0 i32.const 0 func.new 0 0 $e drop))"#;
        let validate = |s: &str| encode(s, &mut Default::default()).is_ok();
        assert!(validate(module));
        for id in ["0", "0x0", "1", "$missing"] {
            let with_memory = module.replace("(env $e", &format!("(env $e (memory {id})"));
            assert_eq!(validate(&with_memory), matches!(id, "0" | "0x0"));
        }
        assert!(validate(&module.replace("(func $entry)", "(func 0x0)")));
        // Index one is the private site wrapper in the probe.
        for bad in ["$missing", "1", "0x1", "0xffff_ffff"] {
            assert!(!validate(
                &module.replace("(func $entry)", &format!("(func {bad})"))
            ));
        }
        assert!(!validate(&module.replace("(global $g)", "(global 1)")));
        assert!(!validate(
            &module.replace("(memory 1)", "(memory 1 1 shared)")
        ));
    }

    #[test]
    fn integer_mnemonics_round_trip_to_the_same_opcode() {
        let env = Env::default();
        for opcode in (0x45..=0x5a)
            .chain(0x67..=0x8a)
            .chain([0xa7, 0xac, 0xad])
            .chain(0xc0..=0xc4)
        {
            // Isolate spelling and opcode identity. Candidate validation
            // and execution with actual operands are covered separately.
            let code = [0, opcode, 0x0b];
            let text = body(&code, &env).unwrap();
            let bytes = wat::parse_str(format!("(module (func {text}))")).unwrap();
            assert!(bytes.ends_with(&code), "{opcode:#x}: {text}");
        }
    }

    #[test]
    fn float_instructions_round_trip_bit_for_bit() {
        let round_trip = |code: &[u8]| {
            let text = body(code, &Env::default()).unwrap();
            let bytes = wat::parse_str(format!("(module (func {text}))")).unwrap();
            assert!(bytes.ends_with(code), "{code:x?}: {text}");
        };
        for opcode in (0x5b..=0x66)
            .chain(0x8b..=0xa6)
            .chain(0xa8..=0xab)
            .chain(0xae..=0xbf)
        {
            round_trip(&[0, opcode, 0x0b]);
        }
        for sub in 0..=7 {
            round_trip(&[0, 0xfc, sub, 0x0b]);
        }
        // Exercise each exponent, including zero and all ones, with both
        // signs and several fractions (subnormal, quiet and signaling NaN).
        for (opcode, mantissa, exponent, width) in [(0x43, 23, 8, 4), (0x44, 52, 11, 8)] {
            for e in 0..1u64 << exponent {
                for f in [0, 1, 1u64 << (mantissa - 1), (1u64 << mantissa) - 1] {
                    for sign in [0u64, 1] {
                        let bits = ((sign << exponent | e) << mantissa) | f;
                        let mut code = vec![0, opcode];
                        code.extend_from_slice(&bits.to_le_bytes()[..width]);
                        code.push(0x0b);
                        round_trip(&code);
                    }
                }
            }
        }
    }

    #[test]
    fn memory_instructions_round_trip_with_nonzero_bindings() {
        let env = Env {
            memories: vec!["0", "1"],
            ..Default::default()
        };
        let round_trip = |code: &[u8]| {
            let text = body(code, &env).unwrap();
            let bytes = wat::parse_str(format!("(module (memory 1) (memory i64 1) (func {text}))"))
                .unwrap();
            assert!(bytes.ends_with(code), "{code:x?}: {text}");
        };
        for opcode in 0x28..=0x3e {
            round_trip(&[0, opcode, 0x40, 1, 0x80, 0x80, 0x80, 0x80, 0x10, 0x0b]);
            assert!(body(&[0, opcode, 0x44, 1, 0, 0x0b], &env).is_err());
            assert!(body(&[0, opcode, 0x40, 2, 0, 0x0b], &env).is_err());
        }
        for op in [0x3f, 0x40] {
            round_trip(&[0, op, 1, 0x0b]);
        }
        round_trip(&[0, 0xfc, 10, 1, 0, 0x0b]);
        round_trip(&[0, 0xfc, 11, 1, 0x0b]);
    }

    #[test]
    fn unbound_memory_never_defaults_to_the_code_memory() {
        let env = Env::default();
        for opcode in 0x28..=0x3e {
            assert!(body(&[0, opcode, 0, 0, 0x0b], &env).is_err());
        }
        for opcode in [0x3f, 0x40] {
            assert!(body(&[0, opcode, 0, 0x0b], &env).is_err());
        }
        for op in [&[0, 0xfc, 10, 0, 0, 0x0b][..], &[0, 0xfc, 11, 0, 0x0b]] {
            assert!(body(op, &env).is_err());
        }
    }

    #[test]
    fn candidate_boundaries_are_exact() {
        let env = Env::default();
        for body_bytes in [
            &[0, 2, 0x40, 0x0b][..], // Ends the block but not the function.
            &[0, 0x0b, 0x0b],
            &[0, 0x41, 0x80],
            &[0, 0x0e, 2, 0, 0x0b],
            &[0, 0x10, 0, 0x0b],
            &[0, 0x23, 0, 0x0b],
        ] {
            assert!(body(body_bytes, &env).is_err(), "{body_bytes:?}");
        }
        assert!(body(&[0, 2, 0x40, 0x0b, 0x0b], &env).is_ok());
    }
}
