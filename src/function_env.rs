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
}

fn body(data: &[u8], env: &Env) -> Res<String> {
    use Operator::*;
    let b = FunctionBody::new(BinaryReader::new(data, 0));
    let mut s = String::new();
    let mut slots = 0;
    for local in b.get_locals_reader()? {
        let (n, t) = local?;
        if !matches!(t, ValType::I32 | ValType::I64) || n > 256 - slots {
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
                ty: ty @ (ValType::I32 | ValType::I64),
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
                    BlockType::Type(t @ (ValType::I32 | ValType::I64)) => {
                        write!(s, " (result {t})")?
                    }
                    _ => return Err("unsupported environment block type".into()),
                }
            }
            LocalGet { local_index } => write!(s, " local.get {local_index}")?,
            LocalSet { local_index } => write!(s, " local.set {local_index}")?,
            LocalTee { local_index } => write!(s, " local.tee {local_index}")?,
            I32Const { value } => write!(s, " i32.const {value}")?,
            I64Const { value } => write!(s, " i64.const {value}")?,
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
        for (kind, names) in [("func", &env.funcs), ("global", &env.globals)] {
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
