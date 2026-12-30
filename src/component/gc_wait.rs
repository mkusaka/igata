//! Memory-free waits and array constructors have distinct opcodes. Translate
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
    if !text.contains("waitable-set.")
        && !text.contains("array.new-")
        && !text.contains("resource.")
        && !text.contains("error-context.drop")
    {
        return Ok(None);
    }
    let mut prev = [""; 3];
    let mut out = String::new();
    let mut at = 0;
    let mut count = 0;
    let lexer = Lexer::new(text);
    let mut tokens=lexer.iter(0).filter(|t| !matches!(t,Ok(t) if matches!(t.kind,TokenKind::Whitespace|TokenKind::LineComment|TokenKind::BlockComment)));
    let mut canon_start = 0;
    let mut tables = std::collections::VecDeque::new();
    while let Some(tok) = tokens.next() {
        let tok = tok?;
        let word = tok.src(text);
        if prev[1..] == ["(", "canon"] {
            canon_start = tok.offset;
            match word {
                // Resolve operands in their original index spaces with wast.
                "thread.new-indirect" => tables.push_back(false),
                "array.new-table" => {
                    tables.push_back(true);
                    out.push_str(&text[at..tok.offset]);
                    out.push_str("thread.new-indirect");
                    at = tok.offset + word.len();
                    count += 1;
                }
                "array.new-memory" | "array.new-array" => {
                    let dst = tokens.next().ok_or("missing destination")??.src(text);
                    let source = tokens.next().ok_or("missing source")??;
                    let src = source.src(text);
                    let (tag, kind) = if word == "array.new-memory" {
                        (68, "memory")
                    } else {
                        (67, "core-type")
                    };
                    out.push_str(&text[at..tok.offset]);
                    write!(
                        out,
                        "error-context.new (core-type 4294967295) (core-type {tag}) (core-type {dst}) ({kind} {src})"
                    )?;
                    at = source.offset + src.len();
                    count += 1;
                }
                _ => {}
            }
        }
        if word == "gc" {
            let handle = match prev {
                ["canon", "resource.new", ty] => Some((2, ty)),
                ["canon", "resource.drop", ty] => Some((3, ty)),
                ["canon", "resource.rep", ty] => Some((4, ty)),
                ["(", "canon", "error-context.drop"] => Some((30, "0")),
                _ => None,
            };
            if let Some((tag, ty)) = handle
                && canon_start >= at
            {
                out.push_str(&text[at..canon_start]);
                write!(
                    out,
                    "future.read {ty} (core-type 4294967295) (core-type {tag})"
                )?;
                at = tok.offset + word.len();
                count += 1;
            }
        }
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
    let bytes = rewrite(&bytes, 0, &mut Some(tables), &mut converted)?;
    if count != converted {
        return Err("invalid canonical GC operation marker".into());
    }
    Ok(Some(bytes.into_owned()))
}

pub(super) fn decode(bytes: &[u8]) -> Res<Cow<'_, [u8]>> {
    rewrite(bytes, 0, &mut None, &mut 0)
}

fn rewrite<'a>(
    bytes: &'a [u8],
    depth: usize,
    encode: &mut Option<std::collections::VecDeque<bool>>,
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

fn canonical<'a>(
    raw: &'a [u8],
    encode: &mut Option<std::collections::VecDeque<bool>>,
    count: &mut usize,
) -> Res<Cow<'a, [u8]>> {
    let mut reader = BinaryReader::new(raw, 0);
    let mut output = Vec::new();
    let mut at = 0;
    let n = reader.read_var_u32()?;
    for _ in 0..n {
        let start = reader.original_position() as usize;
        let tag = reader.clone().read_u8()?;
        if encode.is_none() && tag == 0x48 {
            reader.read_u8()?;
            if reader.read_var_u32()? != 1 || reader.read_u8()? != 8 {
                return Err("expected GC option on canonical handle".into());
            }
            let op = reader.read_u8()?;
            let ty = match op {
                2..=4 => reader.read_var_u32()?,
                0x1e => 0,
                _ => return Err("invalid add-opts instruction".into()),
            };
            output.extend_from_slice(&raw[at..start]);
            output.push(0x16);
            ty.encode(&mut output);
            output.extend_from_slice(&[2, 8]);
            SENTINEL.encode(&mut output);
            output.extend_from_slice(&[8, op]);
        } else if encode.is_none() && matches!(tag, 0x43..=0x45) {
            reader.read_u8()?;
            let dst = reader.read_var_u32()?;
            let src = reader.read_var_u32()?;
            output.extend_from_slice(&raw[at..start]);
            output.extend_from_slice(&[0x1c, 4, 8]);
            SENTINEL.encode(&mut output);
            output.extend_from_slice(&[8, tag, 8]);
            dst.encode(&mut output);
            output.push(8);
            src.encode(&mut output);
        } else if encode.is_none() && matches!(tag, 0x46 | 0x47) {
            reader.read_u8()?;
            output.extend_from_slice(&raw[at..start]);
            output.extend_from_slice(&[tag - 0x26, 0]);
            SENTINEL.encode(&mut output);
        } else {
            let op = reader.read::<CanonicalFunction>()?;
            let array = match (&op, encode.as_mut()) {
                (
                    CanonicalFunction::ThreadNewIndirect {
                        func_ty_index,
                        table_index,
                    },
                    Some(tables),
                ) => tables
                    .pop_front()
                    .unwrap_or(false)
                    .then_some(gc_array::Array {
                        tag: 0x45,
                        dst: *func_ty_index,
                        src: *table_index,
                    }),
                _ => gc_array::Array::from(&op),
            };
            if let Some(handle) = gc_handles::Handle::from(&op) {
                if encode.is_none() {
                    return Err("invalid canonical handle marker".into());
                }
                output.extend_from_slice(&raw[at..start]);
                output.extend_from_slice(&[0x48, 1, 8, handle.tag]);
                if handle.tag != 0x1e {
                    handle.resource.encode(&mut output);
                }
            } else if let Some(array) = array {
                if encode.is_none() {
                    return Err("invalid array constructor marker".into());
                }
                output.extend_from_slice(&raw[at..start]);
                output.push(array.tag);
                array.dst.encode(&mut output);
                array.src.encode(&mut output);
            } else if is_event(&op) {
                if encode.is_none() {
                    return Err("invalid waitable-set memory index".into());
                }
                output.extend_from_slice(&raw[at..start]);
                output.push(tag + 0x26);
            } else {
                continue;
            }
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
