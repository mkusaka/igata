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
            End if r.eof() => return Ok(s),
            LocalGet { local_index } => write!(s, " local.get {local_index}")?,
            LocalSet { local_index } => write!(s, " local.set {local_index}")?,
            LocalTee { local_index } => write!(s, " local.tee {local_index}")?,
            I32Const { value } => write!(s, " i32.const {value}")?,
            I64Const { value } => write!(s, " i64.const {value}")?,
            Br { relative_depth } => write!(s, " br {relative_depth}")?,
            BrIf { relative_depth } => write!(s, " br_if {relative_depth}")?,
            Call { function_index } => write!(
                s,
                " call {}",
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
                    Block {
                        blockty: BlockType::Empty,
                    } => "block",
                    Loop {
                        blockty: BlockType::Empty,
                    } => "loop",
                    If {
                        blockty: BlockType::Empty,
                    } => "if",
                    Else => "else",
                    End => "end",
                    Return => "return",
                    Select => "select",
                    Unreachable => "unreachable",
                    Drop => "drop",
                    Nop => "nop",
                    I32Add => "i32.add",
                    I32Sub => "i32.sub",
                    I32Mul => "i32.mul",
                    I32DivS => "i32.div_s",
                    I32DivU => "i32.div_u",
                    I32Eqz => "i32.eqz",
                    I32Eq => "i32.eq",
                    I32And => "i32.and",
                    I32Or => "i32.or",
                    I32Xor => "i32.xor",
                    I32LtS => "i32.lt_s",
                    I32LtU => "i32.lt_u",
                    I32GtS => "i32.gt_s",
                    I32GtU => "i32.gt_u",
                    I64Add => "i64.add",
                    I64Sub => "i64.sub",
                    I64Mul => "i64.mul",
                    I64Eqz => "i64.eqz",
                    I64Eq => "i64.eq",
                    I64And => "i64.and",
                    I64Or => "i64.or",
                    I64Xor => "i64.xor",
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
        || sites.len().saturating_mul(candidates.len()) > 64
    {
        return Err("invalid AOT environment or too many specializations".into());
    }
    let mut probe = s.clone();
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
            for (k, &byte) in data.iter().enumerate() {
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
