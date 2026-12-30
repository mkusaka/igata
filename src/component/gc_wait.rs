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

// Cooperative spawn operations have a sharedness byte in the draft.
// Keep the temporary representation private to the validation view.
pub(super) fn local_spawn(op: &CanonicalFunction) -> Option<(u8, u32, u32)> {
    use CanonicalOption::CoreType as T;
    let CanonicalFunction::ErrorContextNew { options } = op else {
        return None;
    };
    match **options {
        [T(SENTINEL), T(tag @ 0x40..=0x42), T(ty), T(table)] => Some((tag as u8, ty, table)),
        _ => None,
    }
}

enum Hint {
    Keep,
    Array,
    Auto,
    Spawn(bool),
}
type Hints = Option<std::collections::VecDeque<Hint>>;

// Existing WAT omits the shared keyword even for shared closures. Resolve
// unqualified spawns from declarations, including imported outer types.
fn resolve_spawns(bytes: &[u8], hints: &mut std::collections::VecDeque<Hint>) -> Res<()> {
    if !hints.iter().any(|h| matches!(h, Hint::Auto)) {
        return Ok(());
    }
    let mut entries = hints.iter_mut();
    let mut types = vec![];
    let mut stack = vec![];
    for item in Parser::new(0).parse_all(bytes) {
        match item? {
            Payload::Version { .. } => stack.push(std::mem::take(&mut types)),
            Payload::End(_) => types = stack.pop().ok_or("invalid spawn scope")?,
            Payload::CoreTypeSection(section) => {
                for ty in section {
                    match ty? {
                        CoreType::Module(_) => types.push(false),
                        CoreType::Rec(group) => {
                            types.extend(group.types().map(|t| t.composite_type.shared));
                        }
                    }
                }
            }
            Payload::ComponentAliasSection(section) => {
                for alias in section {
                    if let ComponentAlias::Outer {
                        kind: ComponentOuterAliasKind::CoreType,
                        count,
                        index,
                    } = alias?
                    {
                        let origin = if count == 0 {
                            &types
                        } else {
                            &stack[stack
                                .len()
                                .checked_sub(count as usize)
                                .ok_or("bad outer depth")?]
                        };
                        types.push(*origin.get(index as usize).ok_or("bad outer type")?);
                    }
                }
            }
            Payload::ComponentCanonicalSection(section) => {
                use CanonicalFunction::*;
                for op in section {
                    match op? {
                        ThreadSpawnRef { func_ty_index }
                        | ThreadSpawnIndirect { func_ty_index, .. } => {
                            if let Some(hint @ Hint::Auto) = entries.next() {
                                let bit = types.get(func_ty_index as usize).ok_or("bad closure")?;
                                *hint = Hint::Spawn(*bit);
                            }
                        }
                        ThreadAvailableParallelism | ThreadNewIndirect { .. } => {
                            entries.next();
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

// Even when the legacy parser succeeds, unqualified closures can be
// private. Reuse the parsed component when resolving their sharedness.
pub(crate) fn parsed_wat(text: &str, bytes: Vec<u8>) -> Res<Vec<u8>> {
    if Parser::is_component(&bytes)
        && text.contains("thread.spawn-")
        && let Some(adapted) = wat_impl(text, Some(&bytes))?
    {
        return Ok(adapted);
    }
    Ok(bytes)
}

pub(crate) fn wat(text: &str) -> Res<Option<Vec<u8>>> {
    wat_impl(text, None)
}

fn wat_impl(text: &str, parsed: Option<&[u8]>) -> Res<Option<Vec<u8>>> {
    if !text.contains("waitable-set.")
        && !text.contains("array.new-")
        && !text.contains("resource.")
        && !text.contains("error-context.drop")
        && !text.contains("thread.")
    {
        return Ok(None);
    }
    let mut prev = [""; 3];
    let mut out = String::new();
    let mut at = 0;
    let mut count = 0;
    let lexer = Lexer::new(text);
    let tokens=lexer.iter(0).filter(|t| !matches!(t,Ok(t) if matches!(t.kind,TokenKind::Whitespace|TokenKind::LineComment|TokenKind::BlockComment)));
    let mut tokens = tokens.peekable();
    let mut canon_start = 0;
    let mut tables = std::collections::VecDeque::new();
    while let Some(tok) = tokens.next() {
        let tok = tok?;
        let word = tok.src(text);
        if prev[1..] == ["(", "canon"] {
            canon_start = tok.offset;
            match word {
                // Resolve operands in their original index spaces with wast.
                "thread.new-indirect" => tables.push_back(Hint::Keep),
                "thread.spawn-ref"
                | "thread.spawn-indirect"
                | "thread.available-parallelism"
                | "thread.available_parallelism" => {
                    let shared =
                        matches!(tokens.peek(), Some(Ok(next)) if next.src(text) == "shared");
                    if shared || word == "thread.available-parallelism" {
                        let end = if shared {
                            tokens.next().ok_or("missing shared option")??.offset + "shared".len()
                        } else {
                            tok.offset + word.len()
                        };
                        out.push_str(&text[at..tok.offset]);
                        out.push_str(if word == "thread.available-parallelism" {
                            "thread.available_parallelism"
                        } else {
                            word
                        });
                        out.push(' ');
                        at = end;
                        tables.push_back(Hint::Spawn(shared));
                        count += 1;
                    } else if word == "thread.available_parallelism" {
                        tables.push_back(Hint::Spawn(true));
                        count += 1;
                    } else {
                        tables.push_back(Hint::Auto);
                        count += 1;
                    }
                }
                "array.new-table" => {
                    tables.push_back(Hint::Array);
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
    let lowered;
    let bytes = if let Some(bytes) = parsed {
        bytes
    } else {
        out.push_str(&text[at..]);
        lowered = wat::parse_str(out)?;
        &lowered
    };
    resolve_spawns(bytes, &mut tables)?;
    let mut converted = 0;
    let bytes = rewrite(bytes, 0, &mut Some(tables), &mut converted)?;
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
    encode: &mut Hints,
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
            8 => match canonical(raw, encode, count, false) {
                Ok(data) => data,
                Err(original) if encode.is_none() => {
                    // Pinned binaries use 0x08 plus an index for core-type.
                    // Prefer that grammar whenever the section parses.
                    if let Ok(data) = canonical(raw, encode, count, true) {
                        data
                    } else if let Some(data) = [false, true].into_iter().find_map(|draft| {
                        let view = draft_gc(raw, draft).ok()??;
                        let parsed = canonical(&view, encode, count, draft).ok()?;
                        Some(parsed.into_owned())
                    }) {
                        Cow::Owned(data)
                    } else {
                        return Err(original);
                    }
                }
                Err(err) => return Err(err),
            },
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
    encode: &mut Hints,
    count: &mut usize,
    draft: bool,
) -> Res<Cow<'a, [u8]>> {
    let mut reader = BinaryReader::new(raw, 0);
    let mut output = Vec::new();
    let mut at = 0;
    let n = reader.read_var_u32()?;
    for _ in 0..n {
        let start = reader.original_position() as usize;
        let tag = reader.clone().read_u8()?;
        if draft && matches!(tag, 0x40..=0x42) {
            reader.read_u8()?;
            let shared = reader.read_u8()?;
            let ty = if tag == 0x42 {
                0
            } else {
                reader.read_var_u32()?
            };
            let table = if tag == 0x41 {
                reader.read_var_u32()?
            } else {
                0
            };
            output.extend_from_slice(&raw[at..start]);
            match shared {
                0 => {
                    output.extend_from_slice(&[0x1c, 4, 8]);
                    SENTINEL.encode(&mut output);
                    output.extend_from_slice(&[8, tag, 8]);
                    ty.encode(&mut output);
                    output.push(8);
                    table.encode(&mut output);
                }
                1 => {
                    output.push(tag);
                    if tag != 0x42 {
                        ty.encode(&mut output);
                    }
                    if tag == 0x41 {
                        table.encode(&mut output);
                    }
                }
                _ => return Err("invalid thread sharedness".into()),
            }
        } else if encode.is_none() && tag == 0x48 {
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
            if local_spawn(&op).is_some() {
                return Err("invalid cooperative spawn marker".into());
            }
            if matches!(tag, 0x40..=0x42)
                && let Some(hints) = encode.as_mut()
                && let Some(Hint::Spawn(shared)) = hints.pop_front()
            {
                output.extend_from_slice(&raw[at..start]);
                output.extend_from_slice(&[tag, u8::from(shared)]);
                at = reader.original_position() as usize;
                output.extend_from_slice(&raw[start + 1..at]);
                *count += 1;
                continue;
            }
            let array = match (&op, encode.as_mut()) {
                (
                    CanonicalFunction::ThreadNewIndirect {
                        func_ty_index,
                        table_index,
                    },
                    Some(tables),
                ) => matches!(tables.pop_front(), Some(Hint::Array)).then_some(gc_array::Array {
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

// Draft #773 assigns bare option byte 0x08 to GC. Never search raw bytes
// for it. Follow canonical instruction boundaries and skip all immediates.
fn draft_gc(raw: &[u8], draft_threads: bool) -> Res<Option<Vec<u8>>> {
    let mut r = BinaryReader::new(raw, 0);
    let n = r.read_var_u32()?;
    let mut converted = None;
    for _ in 0..n {
        let tag = r.clone().read_u8()?;
        match tag {
            0 | 1 => {
                r.read_u8()?;
                if r.read_u8()? != 0 {
                    return Err("invalid canonical sort".into());
                }
                r.read_var_u32()?;
            }
            9 => {
                r.read_u8()?;
                match r.read_u8()? {
                    0 => {
                        r.read::<wasmparser::ComponentValType>()?;
                    }
                    1 if r.read_u8()? == 0 => {}
                    _ => return Err("invalid task result".into()),
                }
            }
            0x0f | 0x10 | 0x16 | 0x17 => {
                r.read_u8()?;
                r.read_var_u32()?;
            }
            0x1c | 0x1d => {
                r.read_u8()?;
            }
            0x40..=0x42 if draft_threads => {
                r.read_u8()?;
                if r.read_u8()? > 1 {
                    return Err("invalid thread sharedness".into());
                }
                if tag != 0x42 {
                    r.read_var_u32()?;
                }
                if tag == 0x41 {
                    r.read_var_u32()?;
                }
                continue;
            }
            0x43..=0x45 => {
                r.read_u8()?;
                r.read_var_u32()?;
                r.read_var_u32()?;
                continue;
            }
            0x46 | 0x47 => {
                r.read_u8()?;
                continue;
            }
            0x48 => {
                r.read_u8()?;
                if r.read_var_u32()? != 1 || r.read_u8()? != 8 {
                    return Err("invalid GC option prefix".into());
                }
                match r.read_u8()? {
                    2..=4 => {
                        r.read_var_u32()?;
                    }
                    0x1e => {}
                    _ => return Err("invalid canonical handle".into()),
                }
                continue;
            }
            _ => {
                r.read::<CanonicalFunction>()?;
                continue;
            }
        }
        for _ in 0..r.read_var_u32()? {
            let i = r.original_position() as usize;
            match r.read_u8()? {
                0..=2 | 6 => {}
                3..=5 | 7 => {
                    r.read_var_u32()?;
                }
                8 => {
                    converted.get_or_insert_with(|| raw.to_vec())[i] = 9;
                }
                _ => return Err("invalid draft canonical option".into()),
            }
        }
        if tag == 0 {
            r.read_var_u32()?;
        }
    }
    if !r.eof() {
        return Err("trailing bytes in draft canonical section".into());
    }
    Ok(converted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(raw: &[u8]) -> Vec<u8> {
        let mut bytes = wasm_encoder::Component::new().finish();
        bytes.push(8);
        raw.encode(&mut bytes);
        bytes
    }

    #[test]
    fn waitable_set_legacy_cancellation_byte_is_reserved() {
        for tag in [0x20, 0x21] {
            let bytes = section(&[1, tag, 0, 0]);
            assert_eq!(decode(&bytes).unwrap().as_ref(), bytes);
            assert!(decode(&section(&[1, tag, 1, 0])).is_err());
        }
    }

    #[test]
    fn bare_gc_does_not_consume_spawn_immediates() {
        for (tag, operands) in [(0x40, &[8][..]), (0x41, &[8, 8][..]), (0x42, &[][..])] {
            for shared in [false, true] {
                let mut input = vec![2, tag];
                if shared {
                    input.push(1);
                }
                input.extend_from_slice(operands);
                input.extend_from_slice(&[0x1c, 1, 8]);
                let mut pinned = vec![2, tag];
                pinned.extend_from_slice(operands);
                pinned.extend_from_slice(&[0x1c, 1, 9]);
                assert_eq!(decode(&section(&input)).unwrap().as_ref(), section(&pinned));
            }
        }
        let indexed = section(&[2, 0x42, 0x1c, 1, 8, 8]);
        assert_eq!(decode(&indexed).unwrap().as_ref(), indexed);
        assert!(decode(&section(&[2, 0x42, 2, 0x1c, 1, 8])).is_err());
    }
}
