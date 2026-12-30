//! Lower the stringref draft's text syntax to compiler-owned typed call sites.
//! External references provide the transport representation. Guest code never
//! indexes the string arena without a bounds and namespace check.
use super::*;
use wast::lexer::{Lexer, TokenKind};
const OPS: &[(&str, u8)] = &[
    ("string.new_utf8", 0x80),
    ("string.new_wtf16", 0x81),
    ("string.const", 0x82),
    ("string.measure_utf8", 0x83),
    ("string.measure_wtf8", 0x84),
    ("string.measure_wtf16", 0x85),
    ("string.encode_utf8", 0x86),
    ("string.encode_wtf16", 0x87),
    ("string.concat", 0x88),
    ("string.eq", 0x89),
    ("string.is_usv_sequence", 0x8a),
    ("string.new_lossy_utf8", 0x8b),
    ("string.new_wtf8", 0x8c),
    ("string.encode_lossy_utf8", 0x8d),
    ("string.encode_wtf8", 0x8e),
    ("string.as_wtf8", 0x90),
    ("stringview_wtf8.advance", 0x91),
    ("stringview_wtf8.encode_utf8", 0x92),
    ("stringview_wtf8.slice", 0x93),
    ("stringview_wtf8.encode_lossy_utf8", 0x94),
    ("stringview_wtf8.encode_wtf8", 0x95),
    ("string.as_wtf16", 0x98),
    ("stringview_wtf16.length", 0x99),
    ("stringview_wtf16.get_codeunit", 0x9a),
    ("stringview_wtf16.encode", 0x9b),
    ("stringview_wtf16.slice", 0x9c),
    ("string.as_iter", 0xa0),
    ("stringview_iter.next", 0xa1),
    ("stringview_iter.advance", 0xa2),
    ("stringview_iter.rewind", 0xa3),
    ("stringview_iter.slice", 0xa4),
    ("string.new_utf8_array", 0xb0),
    ("string.new_wtf16_array", 0xb1),
    ("string.encode_utf8_array", 0xb2),
    ("string.encode_wtf16_array", 0xb3),
    ("string.new_lossy_utf8_array", 0xb4),
    ("string.new_wtf8_array", 0xb5),
    ("string.encode_lossy_utf8_array", 0xb6),
    ("string.encode_wtf8_array", 0xb7),
];
fn opcode(word: &str) -> Option<u8> {
    OPS.iter().find(|(w, _)| *w == word).map(|(_, op)| *op)
}
pub(super) fn binary(op: u8) -> Option<(&'static str, bool)> {
    let name = OPS.iter().find(|(_, code)| *code == op)?.0;
    Some((name, signature(op).0.contains('p')))
}
#[derive(Debug, Clone)]
pub struct Site {
    op: u8,
    memory: usize,
    lit: Vec<u8>,
    params: usize,
    results: usize,
}
fn signature(op: u8) -> (&'static str, &'static str) {
    match op {
        0x80 | 0x81 | 0x8b | 0x8c => ("pi", "s"),
        0x82 => ("", "s"),
        0x86 | 0x87 | 0x8d | 0x8e => ("sp", "i"),
        0x88 => ("ss", "s"),
        0x89 => ("ss", "i"),
        0x90 => ("s", "w"),
        0x98 => ("s", "u"),
        0xa0 => ("s", "t"),
        0x91 => ("wii", "i"),
        0x92 | 0x94 | 0x95 => ("wpii", "ii"),
        0x93 => ("wii", "s"),
        0x99 => ("u", "i"),
        0x9c => ("uii", "s"),
        0x9a => ("ui", "i"),
        0xa1 => ("t", "i"),
        0xa2 | 0xa3 => ("ti", "i"),
        0x9b => ("upii", "i"),
        0xa4 => ("ti", "s"),
        0xb0 | 0xb1 | 0xb4 | 0xb5 => ("aii", "s"),
        0xb2 | 0xb3 | 0xb6 | 0xb7 => ("sai", "i"),
        _ => ("s", "i"),
    }
}
fn types(s: &str, wide: bool) -> String {
    s.chars()
        .map(|c| match c {
            's' => "stringref ",
            'w' => "stringview_wtf8 ",
            'u' => "stringview_wtf16 ",
            't' => "stringview_iter ",
            'p' if wide => "i64 ",
            'a' => "arrayref ",
            _ => "i32 ",
        })
        .collect()
}
// Validate the draft before erasing all four types to externref. These
// disjoint shared heap types are temporary and never reach generated code.
pub(super) fn transport(text: &str, check: bool) -> Res<String> {
    let mut out = String::with_capacity(text.len());
    let mut prev = "";
    for t in Lexer::new(text).iter(0) {
        let t = t?;
        let word = t.src(text);
        let heap = match word {
            "string" | "stringref" => Some("extern"),
            "stringview_wtf8" => Some("i31"),
            "stringview_wtf16" => Some("struct"),
            "stringview_iter" => Some("array"),
            _ => None,
        };
        if let Some(heap) = heap {
            let bare = word == "string"
                || matches!(prev, "ref.null" | "null" | "ref" | "ref.test" | "ref.cast");
            if check {
                if !bare {
                    out.push_str("(ref null ");
                }
                write!(out, "(shared {heap})")?;
                if !bare {
                    out.push(')');
                }
            } else {
                out.push_str(if bare { "extern" } else { "externref" });
            }
        } else {
            out.push_str(word);
        }
        if !matches!(
            t.kind,
            TokenKind::Whitespace | TokenKind::BlockComment | TokenKind::LineComment
        ) {
            prev = word;
        }
    }
    Ok(out)
}

impl Site {
    #[cfg(feature = "components")]
    pub(super) fn relocate(
        &mut self,
        mut item: impl FnMut(ExternalKind, u32) -> Res<u32>,
    ) -> Res<()> {
        if signature(self.op).0.contains('p') {
            self.memory = item(ExternalKind::Memory, self.memory as u32)? as usize;
        }
        Ok(())
    }

    pub fn emit(&self, h: usize, out: &mut String) -> Res<()> {
        let dst = h - self.params;
        writeln!(
            out,
            "{{let r=stringref::eval(rt,{},{},&{:?},&x[{dst}..{h}],STRING_TYPES)?;x[{dst}..{}].copy_from_slice(&r[..{}]);}}",
            self.op,
            self.memory,
            self.lit,
            dst + self.results,
            self.results
        )?;
        Ok(())
    }
}
// Key literals by defined global ordinal, excluding both forms of import.
pub type Globals = std::collections::BTreeMap<usize, Vec<u8>>;
pub fn encode(text: &str, globals: &mut Globals) -> Res<(Vec<u8>, constructors::Map)> {
    use TokenKind::{BlockComment, Id, Integer, LineComment, RParen, Whitespace};
    if !text.contains("string") {
        return arrays(text);
    }
    let lexer = Lexer::new(text);
    let mut ts = lexer
        .iter(0)
        .filter_map(|t| match t {
            Ok(t) if matches!(t.kind, BlockComment | LineComment | Whitespace) => None,
            _ => Some(t),
        })
        .peekable();
    let mut prefix = "$__igata_str".to_string();
    while text.contains(&prefix) {
        prefix.push('_')
    }
    let mut source = String::new();
    let mut sites = Vec::new();
    let mut end = None;
    let mut at = 0;
    let mut depth = 0usize;
    let mut in_global = false;
    let mut defined = 0;
    while let Some(t) = ts.next() {
        let t = t?;
        end = Some(t);
        let word = t.src(text);
        match word {
            "(" => depth += 1,
            ")" => {
                if depth == 2 && in_global {
                    defined += 1;
                    in_global = false;
                }
                depth = depth.checked_sub(1).ok_or("unexpected closing delimiter")?;
            }
            "global" if depth == 2 => in_global = true,
            "import" if depth == 3 => in_global = false,
            "string.const" if in_global => {
                let literal = ts.next().ok_or("missing global string literal")??;
                if literal.kind != TokenKind::String
                    || globals
                        .insert(defined, literal.string(text).into_owned())
                        .is_some()
                {
                    return Err("expected a single string literal".into());
                }
                source.push_str(&text[at..t.offset]);
                source.push_str("ref.null string ");
                at = literal.offset + literal.len as usize;
                continue;
            }
            _ => {}
        }
        if let Some(op) = opcode(word) {
            source.push_str(&text[at..t.offset]);
            write!(source, "call {prefix}{} ", sites.len())?;
            at = t.offset + t.len as usize;
            let (p, r) = signature(op);
            let mut lit = Vec::new();
            let mut mem = "0";
            if op == 0x82 {
                let literal = ts.next().ok_or("missing string literal")??;
                if literal.kind != TokenKind::String {
                    return Err("expected literal".into());
                }
                lit = literal.string(text).into_owned();
                at = literal.offset + literal.len as usize;
            } else if p.contains('p')
                && matches!(ts.peek(),Some(Ok(t)) if matches!(t.kind,Id|Integer(_)))
            {
                let n = ts.next().unwrap()?;
                mem = n.src(text);
                at = n.offset + n.len as usize;
            }
            sites.push((
                Site {
                    op,
                    memory: 0,
                    lit,
                    params: p.len(),
                    results: r.len(),
                },
                mem,
            ));
        }
    }
    let t = end
        .filter(|t| t.kind == RParen && t.offset >= at)
        .ok_or("expected module")?;
    source.push_str(&text[at..t.offset]);
    let mut probe = source.clone();
    for (i, (site, mem)) in sites.iter().enumerate() {
        let check = if signature(site.op).0.contains('p') {
            format!("memory.size {mem} drop")
        } else {
            String::new()
        };
        write!(probe, "(func {prefix}{i} {check} unreachable)")?;
    }
    probe.push_str(&text[t.offset..]);
    let (mut bytes, nested) = arrays(&transport(&probe, false)?)?;
    super::half_lower::decode(&mut bytes)?;
    let (m, bodies) = parse(&bytes)?;
    let mut map = constructors::Map::new();
    let start = bodies
        .len()
        .checked_sub(sites.len() + nested.len())
        .ok_or("invalid string helper count")?;
    for ((f, b), (mut site, _)) in bodies[start..].iter().zip(sites) {
        let (p, r) = signature(site.op);
        let mut wide = false;
        if p.contains('p') {
            let Operator::MemorySize { mem } = b.get_operators_reader()?.read()? else {
                return Err("invalid memory reference".into());
            };
            site.memory = mem as usize;
            wide = m
                .memories
                .get(site.memory)
                .ok_or("unknown memory")?
                .memory64;
        }
        write!(
            source,
            "(func {prefix}{} (param {}) (result {}) unreachable)",
            map.len(),
            types(p, wide),
            types(r, wide)
        )?;
        map.insert(f.index, constructors::Constructor::string(site));
    }
    source.push_str(&text[t.offset..]);
    let (bytes, inner) = arrays(&transport(&source, false)?)?;
    let (mut typed, _) = arrays(&transport(&source, true)?)?;
    super::half_lower::decode(&mut typed)?;
    if let Err(problem) = Validator::new_with_features(WasmFeatures::all()).validate_all(&typed) {
        // Outer passes occasionally ask for an intentionally incomplete
        // signature probe. It has to pass validation on the final pass.
        let mut erased = bytes.clone();
        super::half_lower::decode(&mut erased)?;
        if Validator::new_with_features(WasmFeatures::all())
            .validate_all(&erased)
            .is_ok()
        {
            return Err(format!("invalid string or view type: {problem}").into());
        }
    }
    map.extend(inner);
    Ok((bytes, map))
}

fn arrays(text: &str) -> Res<(Vec<u8>, constructors::Map)> {
    if ["array.new_memory", "array.new_table", "array.new_array"]
        .iter()
        .any(|op| text.contains(op))
    {
        constructors::encode(text)
    } else {
        Ok((super::half_text::encode(text)?, Default::default()))
    }
}
