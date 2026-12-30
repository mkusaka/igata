//! Fallback for text operators that the pinned WAT parser cannot spell yet.
//! Keep folded expression order by tracking actual instruction spans.
use super::Res;
use std::{collections::BTreeMap, path::Path};
use wasmparser::{Parser, Payload};
use wast::{
    Wat,
    core::{FuncKind, ModuleField, ModuleKind},
    lexer::Lexer,
    parser,
};

pub fn read(path: &Path) -> Res<(Vec<u8>, BTreeMap<u32, super::constructors::Constructor>)> {
    read_with_globals(path, &mut BTreeMap::new())
}

pub fn read_with_globals(
    path: &Path,
    globals: &mut super::string_text::Globals,
) -> Res<(Vec<u8>, super::constructors::Map)> {
    match wat::parse_file(path) {
        Ok(bytes) => {
            // Legacy wat also accepts unqualified private spawns, but loses
            // their sharedness. Resolve those before discarding text syntax.
            #[cfg(feature = "components")]
            if wasmparser::Parser::is_component(&bytes)
                && let Ok(text) = std::fs::read_to_string(path)
                && !text.starts_with('\0')
                && text.contains("thread.spawn-")
                && let Some(adapted) = super::component::gc_wait::wat(&text)?
            {
                return Ok((adapted, BTreeMap::new()));
            }
            Ok((bytes, BTreeMap::new()))
        }
        Err(e) => {
            let Ok(text) = std::fs::read_to_string(path) else {
                return Err(e.into());
            };
            fallback(&text, globals, e)
        }
    }
}

pub fn fallback(
    text: &str,
    globals: &mut super::string_text::Globals,
    original: wat::Error,
) -> Res<(Vec<u8>, super::constructors::Map)> {
    #[cfg(feature = "components")]
    if let Some(bytes) = super::component::draft::wat(text)? {
        return Ok((bytes, BTreeMap::new()));
    }
    #[cfg(feature = "components")]
    if let Some(bytes) = super::component::gc_wait::wat(text)? {
        return Ok((bytes, BTreeMap::new()));
    }
    // Each stage appends its helpers after the previous stage. Probe
    // passes discount the inner helper suffix to preserve function IDs.
    let mut draft = false;
    let mut private = false;
    let mut phase = false;
    let mut jit = false;
    for token in Lexer::new(text).iter(0) {
        let word = token?.src(text);
        private |= matches!(
            word,
            "private" | "igata.opaque" | "private.new" | "private.get"
        );
        phase |= word == "phase";
        jit |= matches!(word, "func.new" | "env");
        draft |= word == "ref.freeze"
            || word.starts_with("vec.")
            || word.starts_with("string")
            || word.starts_with("array.new_")
            || word.contains("f16")
            || word.ends_with("_ceil")
            || word.ends_with("_floor")
            || word.ends_with("_trunc");
    }
    let normalized;
    let text = if private {
        normalized = super::private::lower(text)?;
        draft = true;
        normalized.as_str()
    } else {
        text
    };
    if phase {
        let (lowered, env) = super::phase::lower(text)?;
        return if jit {
            super::function_env::encode_with_phase(&lowered, globals, Some(&env))
        } else {
            super::freeze::encode(&lowered, globals)
        };
    }
    if jit {
        return super::function_env::encode(text, globals);
    }
    if !draft {
        return Err(original.into());
    }
    super::freeze::encode(text, globals)
}
const ROUND: &[(&str, u32)] = &[
    ("f32.sqrt_ceil", 0x80),
    ("f32.add_ceil", 0x81),
    ("f32.sub_ceil", 0x82),
    ("f32.mul_ceil", 0x83),
    ("f32.div_ceil", 0x84),
    ("f64.sqrt_ceil", 0x85),
    ("f64.add_ceil", 0x86),
    ("f64.sub_ceil", 0x87),
    ("f64.mul_ceil", 0x88),
    ("f64.div_ceil", 0x89),
    ("f32.convert_ceil_i32_s", 0x8a),
    ("f32.convert_ceil_i32_u", 0x8b),
    ("f32.convert_ceil_i64_s", 0x8c),
    ("f32.convert_ceil_i64_u", 0x8d),
    ("f32.demote_ceil_f64", 0x8e),
    ("f64.convert_ceil_i32_s", 0x8f),
    ("f64.convert_ceil_i32_u", 0x90),
    ("f64.convert_ceil_i64_s", 0x91),
    ("f64.convert_ceil_i64_u", 0x92),
    ("f64.promote_ceil_f32", 0x93),
    ("f32.sqrt_floor", 0x94),
    ("f32.add_floor", 0x95),
    ("f32.sub_floor", 0x96),
    ("f32.mul_floor", 0x97),
    ("f32.div_floor", 0x98),
    ("f64.sqrt_floor", 0x99),
    ("f64.add_floor", 0x9a),
    ("f64.sub_floor", 0x9b),
    ("f64.mul_floor", 0x9c),
    ("f64.div_floor", 0x9d),
    ("f32.convert_floor_i32_s", 0x9e),
    ("f32.convert_floor_i32_u", 0x9f),
    ("f32.convert_floor_i64_s", 0xa0),
    ("f32.convert_floor_i64_u", 0xa1),
    ("f32.demote_floor_f64", 0xa2),
    ("f64.convert_floor_i32_s", 0xa3),
    ("f64.convert_floor_i32_u", 0xa4),
    ("f64.convert_floor_i64_s", 0xa5),
    ("f64.convert_floor_i64_u", 0xa6),
    ("f64.promote_floor_f32", 0xa7),
    ("f32.sqrt_trunc", 0xa8),
    ("f32.add_trunc", 0xa9),
    ("f32.sub_trunc", 0xaa),
    ("f32.mul_trunc", 0xab),
    ("f32.div_trunc", 0xac),
    ("f64.sqrt_trunc", 0xad),
    ("f64.add_trunc", 0xae),
    ("f64.sub_trunc", 0xaf),
    ("f64.mul_trunc", 0xb0),
    ("f64.div_trunc", 0xb1),
    ("f32.convert_trunc_i32_s", 0xb2),
    ("f32.convert_trunc_i32_u", 0xb3),
    ("f32.convert_trunc_i64_s", 0xb4),
    ("f32.convert_trunc_i64_u", 0xb5),
    ("f32.demote_trunc_f64", 0xb6),
    ("f64.convert_trunc_i32_s", 0xb7),
    ("f64.convert_trunc_i32_u", 0xb8),
    ("f64.convert_trunc_i64_s", 0xb9),
    ("f64.convert_trunc_i64_u", 0xba),
    ("f64.promote_trunc_f32", 0xbb),
];
const OPS: &[(&str, u32)] = &[
    ("f32.load_f16", 0x30),
    ("f32.store_f16", 0x31),
    ("f16x8.splat", 0x120),
    ("f16x8.extract_lane", 0x121),
    ("f16x8.replace_lane", 0x122),
    ("f16x8.abs", 0x130),
    ("f16x8.neg", 0x131),
    ("f16x8.sqrt", 0x132),
    ("f16x8.ceil", 0x133),
    ("f16x8.floor", 0x134),
    ("f16x8.trunc", 0x135),
    ("f16x8.nearest", 0x136),
    ("f16x8.eq", 0x137),
    ("f16x8.ne", 0x138),
    ("f16x8.lt", 0x139),
    ("f16x8.gt", 0x13a),
    ("f16x8.le", 0x13b),
    ("f16x8.ge", 0x13c),
    ("f16x8.add", 0x13d),
    ("f16x8.sub", 0x13e),
    ("f16x8.mul", 0x13f),
    ("f16x8.div", 0x140),
    ("f16x8.min", 0x141),
    ("f16x8.max", 0x142),
    ("f16x8.pmin", 0x143),
    ("f16x8.pmax", 0x144),
    ("i16x8.trunc_sat_f16x8_s", 0x145),
    ("i16x8.trunc_sat_f16x8_u", 0x146),
    ("f16x8.convert_i16x8_s", 0x147),
    ("f16x8.convert_i16x8_u", 0x148),
    ("f16x8.demote_f32x4_zero", 0x149),
    ("f16x8.demote_f64x2_zero", 0x14a),
    ("f32x4.promote_low_f16x8", 0x14b),
    ("i16x8.trunc_f16x8_s", 0x14c),
    ("i16x8.trunc_f16x8_u", 0x14d),
    ("f16x8.madd", 0x14e),
    ("f16x8.nmadd", 0x14f),
];
// The ambiguous binary profiles cross a WAT boundary. Reuse the same
// opcode inventory in both directions, including explicit memory targets.
pub(super) fn binary(
    prefix: u8,
    p: &mut wasmparser::BinaryReader<'_>,
    relocate: Option<&super::type_link::Relocation>,
) -> Res<Option<String>> {
    bound_binary(prefix, p, |array, index| {
        if array && let Some(map) = relocate {
            return Ok(map
                .index(index)
                .ok_or("invalid binary16 array type")?
                .to_string());
        }
        Ok(index.to_string())
    })
}

pub(super) fn bound_binary(
    prefix: u8,
    p: &mut wasmparser::BinaryReader<'_>,
    target: impl FnOnce(bool, u32) -> Res<String>,
) -> Res<Option<String>> {
    let op = p.read_var_u32()?;
    if !matches!((prefix, op), (0xfc, 0x30 | 0x31 | 0x80..=0xbb)
        | (0xfd, 0x120..=0x122 | 0x130..=0x14f))
    {
        return Ok(None);
    }
    let &(name, _) = OPS
        .iter()
        .chain(ROUND)
        .find(|&&(_, id)| id == op)
        .ok_or("unrecognized binary16 or directed operation")?;
    let mut text = name.to_owned();
    match op {
        0x121 | 0x122 => {
            let lane = p.read_u8()?;
            if lane >= 8 {
                return Err("invalid binary16 lane".into());
            }
            text.push_str(&format!(" {lane}"));
        }
        0x30 | 0x31 => {
            let flags = p.read_var_u32()?;
            if flags & !0x61 != 0 || flags & 0x60 == 0x60 {
                return Err("invalid binary16 memory flags".into());
            }
            let index = if flags & 0x60 == 0 {
                0
            } else {
                p.read_var_u32()?
            };
            let array = flags & 0x20 != 0;
            let resolved = target(array, index)?;
            if array {
                text.push_str(&format!(" (type {resolved})"));
            } else {
                text.push_str(&format!(" {resolved}"));
            }
            text.push_str(&format!(
                " offset={} align={}",
                p.read_var_u64()?,
                1 << (flags & 1)
            ));
        }
        _ => {}
    }
    Ok(Some(text))
}
fn leb(mut n: usize, v: &mut Vec<u8>) {
    while n > 127 {
        v.push(n as u8 | 128);
        n >>= 7;
    }
    v.push(n as u8);
}
pub fn encode(text: &str) -> Res<Vec<u8>> {
    let mut input = String::new();
    let mut marks = BTreeMap::new();
    for token in Lexer::new(text).iter(0) {
        let word = token?.src(text);
        if let Some(&(_, op)) = OPS.iter().chain(ROUND).find(|&&(name, _)| name == word) {
            marks.insert(input.len(), op);
            input.push_str(match op {
                0x30 => "i32.load16_u",
                0x31 => "i32.store16",
                0x121 => "i16x8.extract_lane_u",
                0x122 => "i16x8.replace_lane",
                _ => "nop",
            });
        } else {
            input.push_str(word)
        }
    }
    let mut buf = parser::ParseBuffer::new(&input)?;
    buf.track_instr_spans(!marks.is_empty());
    let Wat::Module(mut m) = parser::parse(&buf)? else {
        return Err("expected a core module".into());
    };
    if marks.is_empty() {
        return Ok(m.encode()?);
    }
    let mut ops = Vec::new();
    if let ModuleKind::Text(fields) = &m.kind {
        for field in fields {
            if let ModuleField::Func(f) = field
                && let FuncKind::Inline { expression, .. } = &f.kind
            {
                ops.push(
                    expression
                        .instr_spans
                        .as_ref()
                        .ok_or("missing spans")?
                        .iter()
                        .map(|s| marks.remove(&s.offset()))
                        .collect::<Vec<_>>(),
                );
            }
        }
    }
    if !marks.is_empty() {
        return Err("binary16 operator outside function".into());
    }
    let bytes = m.encode()?;
    let mut section = None;
    let mut code = Vec::new();
    let mut ops = ops.into_iter();
    for p in Parser::new(0).parse_all(&bytes) {
        match p? {
            Payload::CodeSectionStart {
                unchecked_range: range,
                count,
                ..
            } => {
                section = Some(range.start as usize..range.end as usize);
                leb(count as usize, &mut code);
            }
            Payload::CodeSectionEntry(body) => {
                let mut r = body.get_operators_reader()?;
                let mut b = Vec::new();
                let mut at = body.range().start;
                for op in ops.next().ok_or("missing function")? {
                    let pos = r.original_position();
                    r.read()?;
                    let Some(op) = op else { continue };
                    b.extend(&bytes[at as usize..pos as usize]);
                    b.push(if op < 256 { 0xfc } else { 0xfd });
                    leb(op as usize, &mut b);
                    at = pos + if matches!(op, 0x121 | 0x122) { 2 } else { 1 };
                }
                b.extend(&bytes[at as usize..body.range().end as usize]);
                leb(b.len(), &mut code);
                code.extend(b);
            }
            _ => {}
        }
    }
    let range = section.ok_or("missing code section")?;
    let mut start = range.start.checked_sub(1).ok_or("missing section length")?;
    while start > 0 && bytes[start - 1] & 128 != 0 {
        start -= 1;
    }
    let mut out = bytes[..start].to_vec();
    leb(code.len(), &mut out);
    out.extend(code);
    out.extend(&bytes[range.end..]);
    Ok(out)
}

#[test]
fn folded_and_flat() {
    assert_eq!(OPS.len(), 37);
    let bytes=encode(r#"(module (memory 1) (data (i32.const 0) "f16x8.mul")
 (func (export "f16x8.neg") (param f32) (result f32)
 (f32.store_f16 offset=17 (i32.const 0) (local.get 0))
 (f16x8.extract_lane 7 (f16x8.add (f16x8.splat (f32.load_f16 offset=17 (i32.const 0))) (f16x8.splat (local.get 0)))))
 (func (param v128 f32) (result v128) local.get 0 local.get 1 f16x8.replace_lane 6 (; f16x8.trunc ;)))"#).unwrap();
    let mut b = bytes;
    let ops = super::half_lower::decode(&mut b).unwrap();
    assert_eq!(
        ops.values().copied().collect::<Vec<_>>(),
        [
            (49, 0),
            (0, 0), // padding, excluded from guest fuel
            (48, 0),
            (0, 0),
            (288, 0),
            (288, 0),
            (317, 0),
            (289, 7),
            (290, 6)
        ]
    );
    wasmparser::Validator::new().validate_all(&b).unwrap();
}
