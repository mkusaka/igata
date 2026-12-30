//! Memory-free waitable-set operations have distinct binary opcodes. Translate
//! only canonical entries, never strings, module bytes or instruction operands.
use super::*;
use wasm_encoder::Encode;
use wast::lexer::{Lexer, TokenKind};

pub(super) const SENTINEL: u32 = u32::MAX;
pub(super) fn is_event(op: &CanonicalFunction) -> bool {
    matches!(
        op,
        CanonicalFunction::WaitableSetWait { memory: SENTINEL }
            | CanonicalFunction::WaitableSetPoll { memory: SENTINEL }
    )
}

pub(crate) fn wat(text: &str) -> Res<Option<Vec<u8>>> {
    if !text.contains("waitable-set.") {
        return Ok(None);
    }
    let mut prev = [""; 3];
    let mut out = String::new();
    let mut at = 0;
    let mut count = 0;
    for tok in Lexer::new(text).iter(0) {
        let tok = tok?;
        if matches!(
            tok.kind,
            TokenKind::Whitespace | TokenKind::LineComment | TokenKind::BlockComment
        ) {
            continue;
        }
        let word = tok.src(text);
        if matches!(
            prev,
            ["(", "canon", "waitable-set.wait" | "waitable-set.poll"]
        ) && word == "gc"
        {
            out.push_str(&text[at..tok.offset]);
            out.push_str("(memory 4294967295)");
            at = tok.offset + word.len();
            count += 1;
        }
        prev = [prev[1], prev[2], word];
    }
    if count == 0 {
        return Ok(None);
    }
    out.push_str(&text[at..]);
    let bytes = wat::parse_str(out)?;
    let mut converted = 0;
    let bytes = rewrite(&bytes, 0, true, &mut converted)?;
    if count != converted {
        return Err("invalid waitable-set memory index".into());
    }
    Ok(Some(bytes.into_owned()))
}

pub(super) fn decode(bytes: &[u8]) -> Res<Cow<'_, [u8]>> {
    rewrite(bytes, 0, false, &mut 0)
}

fn rewrite<'a>(
    bytes: &'a [u8],
    depth: usize,
    encode: bool,
    count: &mut usize,
) -> Res<Cow<'a, [u8]>> {
    if depth > 100 || !Parser::is_component(bytes) {
        return Err("invalid component nesting".into());
    }
    let mut r = BinaryReader::new(&bytes[8..], 8);
    let mut result = Vec::new();
    let mut at = 0;
    while !r.eof() {
        let start = r.original_position() as usize;
        let id = r.read_u8()?;
        let len = r.read_var_u32()? as usize;
        let raw = r.read_bytes(len)?;
        let changed = match id {
            4 => rewrite(raw, depth + 1, encode, count)?,
            8 => canonical(raw, encode, count)?,
            _ => continue,
        };
        if let Cow::Owned(changed) = changed {
            result.extend_from_slice(&bytes[at..start]);
            result.push(id);
            changed.as_slice().encode(&mut result);
            at = r.original_position() as usize;
        }
    }
    if at == 0 {
        return Ok(Cow::Borrowed(bytes));
    }
    result.extend_from_slice(&bytes[at..]);
    Ok(Cow::Owned(result))
}

fn canonical<'a>(raw: &'a [u8], encode: bool, count: &mut usize) -> Res<Cow<'a, [u8]>> {
    let mut reader = BinaryReader::new(raw, 0);
    let mut output = Vec::new();
    let mut at = 0;
    let n = reader.read_var_u32()?;
    for _ in 0..n {
        let start = reader.original_position() as usize;
        let tag = reader.clone().read_u8()?;
        if !encode && matches!(tag, 0x46 | 0x47) {
            reader.read_u8()?;
            output.extend_from_slice(&raw[at..start]);
            output.extend_from_slice(&[tag - 0x26, 0]);
            SENTINEL.encode(&mut output);
        } else {
            let op = reader.read::<CanonicalFunction>()?;
            if !is_event(&op) {
                continue;
            }
            if !encode {
                return Err("invalid waitable-set memory index".into());
            }
            output.extend_from_slice(&raw[at..start]);
            output.push(tag + 0x26);
        }
        *count += 1;
        at = reader.original_position() as usize;
    }
    if !reader.eof() {
        return Err("trailing bytes in canonical section".into());
    }
    if at == 0 {
        return Ok(Cow::Borrowed(raw));
    }
    output.extend_from_slice(&raw[at..]);
    Ok(Cow::Owned(output))
}
