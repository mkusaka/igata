//! Additional lane checks for draft vector modules. These marker types
//! only exist during validation. Generated guests continue using v128.
use super::*;
use wast::lexer::{Lexer, TokenKind};

pub const LANES: [&str; 6] = ["i8", "i16", "i32", "i64", "f32", "f64"];
pub const MARKERS: [u8; 6] = [0x6f, 0x6c, 0x6b, 0x6a, 0x70, 0x69];
const TYPES: [&str; 6] = [
    "(ref null (shared extern))",
    "(ref null (shared i31))",
    "(ref null (shared struct))",
    "(ref null (shared array))",
    "(ref null (shared func))",
    "(ref null (shared exn))",
];

pub fn restore(text: &str, positions: Option<&std::collections::BTreeSet<usize>>) -> Res<String> {
    let mut out = String::new();
    let mut at = 0;
    for token in Lexer::new(text).iter(0) {
        let t = token?;
        if t.offset < at
            || t.kind != TokenKind::LParen
            || positions.is_some_and(|set| !set.contains(&(t.offset + "(ref null (shared ".len())))
        {
            continue;
        }
        if let Some(i) = TYPES.iter().position(|m| text[t.offset..].starts_with(m)) {
            out.push_str(&text[at..t.offset]);
            write!(out, "vec.{}", LANES[i])?;
            at = t.offset + TYPES[i].len();
        }
    }
    out.push_str(&text[at..]);
    Ok(out)
}

fn signature(i: usize, op: &str, ptr: &'static str) -> (Vec<&'static str>, &'static str) {
    let v = TYPES[i];
    let scalar = if i < 2 { "i32" } else { LANES[i] };
    match op {
        "length" => (vec![], "i32"),
        "load" => (vec![ptr], v),
        "store" => (vec![ptr, v], ""),
        "splat" => (vec![scalar], v),
        "any_true" | "all_true" => (vec![v], "i32"),
        "neg" | "abs" | "not" | "sqrt" | "reverse" | "dup_odd" => (vec![v], v),
        "convert_s" => (vec![TYPES[i - 2]], v),
        "bitselect" => (vec![v, v, v], v),
        "shl" | "shr_u" | "shr_s" | "lshl" | "lshr" => (vec![v, "i32"], v),
        "replace_lane_imm" => (vec![v, scalar], v),
        "replace_lane" | "replace_lane_mod" => (vec![v, "i32", scalar], v),
        _ if op.starts_with("extract_lane_imm") => (vec![v], scalar),
        _ if op.starts_with("extract_lane") => (vec![v, "i32"], scalar),
        _ if op.starts_with("widen") => (vec![v], TYPES[i + 1]),
        _ if op.starts_with("narrow") => (vec![v, v], TYPES[i - 1]),
        _ => (vec![v, v], v),
    }
}

pub fn check(text: &str, m: &Module, erased: &[u8]) -> Res<()> {
    use TokenKind::{BlockComment, Id, Integer, LineComment, RParen, Whitespace};
    let mut name = "$__igata_lane".to_owned();
    while text.contains(&name) {
        name.push('_');
    }
    let mut names = std::collections::BTreeMap::new();
    if m.memories.len() > 1 {
        let mut index = 0;
        for field in type_link::fields(text)? {
            match field.tokens.as_slice() {
                ["(", "memory", id, ..] | ["(", "import", _, _, "(", "memory", id, ..] => {
                    if id.starts_with('$') {
                        names.insert(*id, index);
                    }
                    index += 1;
                }
                _ => {}
            }
        }
    }
    let lexer = Lexer::new(text);
    let mut tokens = lexer
        .iter(0)
        .filter(|t| !matches!(t,Ok(t) if matches!(t.kind,Whitespace|LineComment|BlockComment)))
        .peekable();
    let mut out = String::new();
    let mut extra = String::new();
    let mut end = 0;
    let mut has_declarations = false;
    let mut untyped = false;
    while let Some(t) = tokens.next() {
        let t = t?;
        let token = t.src(text);
        if t.kind == RParen {
            end = out.len();
        }
        if token == "v128" {
            untyped = true;
        }
        let Some(rest) = token.strip_prefix("vec.") else {
            write!(out, "{token} ")?;
            continue;
        };
        let (lane, op) = rest.split_once('.').unwrap_or((rest, ""));
        let i = LANES
            .iter()
            .position(|&l| lane == l)
            .ok_or("unknown lane")?;
        if op.is_empty() {
            has_declarations = true;
            write!(out, "{} ", TYPES[i])?;
            continue;
        }
        if op.contains("_imm") {
            tokens.next().ok_or("missing lane")??;
        }
        let mut wide = m.memories.first().is_some_and(|ty| ty.memory64);
        if matches!(op, "load" | "store") {
            if let Some(Ok(arg)) = tokens.peek()
                && matches!(arg.kind, Id | Integer(_))
            {
                let token = arg.src(text);
                let index = if arg.kind == Id {
                    if m.memories.len() == 1 {
                        0
                    } else {
                        *names.get(token).ok_or("unknown vector memory")?
                    }
                } else {
                    let number = token.replace('_', "");
                    if let Some(h) = number.strip_prefix("0x") {
                        usize::from_str_radix(h, 16)?
                    } else {
                        number.parse()?
                    }
                };
                wide = m
                    .memories
                    .get(index)
                    .ok_or("unknown vector memory")?
                    .memory64;
                tokens.next();
            }
            while matches!(tokens.peek(),Some(Ok(arg)) if arg.src(text).starts_with("offset=")||arg.src(text).starts_with("align="))
            {
                tokens.next();
            }
        }
        let (params, result) = signature(i, op, if wide { "i64" } else { "i32" });
        let id = extra.len();
        write!(
            extra,
            "(func {name}{id} (param {}) (result {result}) unreachable)",
            params.join(" ")
        )?;
        write!(out, "call {name}{id} ")?;
    }
    // Plain v128 signatures carry no draft lane information.
    if untyped && !has_declarations {
        return Ok(());
    }
    out.insert_str(end, &extra);
    let (mut checked, _) = super::string_text::encode(&out, &mut Default::default())?;
    super::half_lower::decode(&mut checked)?;
    if let Err(problem) = Validator::new_with_features(WasmFeatures::all()).validate_all(&checked)
        && Validator::new_with_features(WasmFeatures::all())
            .validate_all(erased)
            .is_ok()
    {
        return Err(format!("incompatible flexible vector lanes: {problem}").into());
    }
    Ok(())
}
