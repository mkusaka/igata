//! Normalize legacy folded exception handlers using token spans. No strings
//! or comments are rewritten. Keep the old syntax separate from try_table.
use std::borrow::Cow;
use wast::lexer::{Lexer, TokenKind};

pub fn normalize(text: &str) -> Result<Cow<'_, str>, String> {
    if !text.contains("try")
        && !text.contains("\\u{")
        && !text.contains("tag")
        && !text.contains("acq_rel")
        && !text.contains("thread.")
    {
        return Ok(Cow::Borrowed(text));
    }
    struct Frame<'a> {
        name: &'a str,
        start: usize,
        handler: bool,
        body: bool,
        delegate: bool,
        tag: bool,
        imported: bool,
    }
    let mut stack = Vec::<Frame<'_>>::new();
    let mut lexer = Lexer::new(text);
    lexer.allow_confusing_unicode(true);
    let mut edits = Vec::<(usize, usize, &str)>::new();
    let mut top_tag = false;
    for token in lexer.iter(0) {
        let token = token.map_err(|e| e.to_string())?;
        let at = token.offset;
        let word = token.src(text);
        if word == "thread.spawn" {
            edits.push((at, at + word.len(), "thread.spawn-ref"));
        } else if word == "thread.hw_concurrency" {
            edits.push((at, at + word.len(), "thread.available-parallelism"));
        }
        if word == "acq_rel" {
            edits.push((at, at + word.len(), "acqrel"));
        }
        match token.kind {
            TokenKind::Whitespace | TokenKind::LineComment | TokenKind::BlockComment => continue,
            TokenKind::LParen => stack.push(Frame {
                name: "",
                start: at,
                handler: false,
                body: false,
                delegate: false,
                tag: false,
                imported: false,
            }),
            TokenKind::RParen => {
                let Some(frame) = stack.pop() else {
                    return Err("unexpected ')'".into());
                };
                if frame.name == "try" && frame.body {
                    edits.push((frame.start, frame.start + 1, " "));
                    edits.push((at, at + 1, if frame.delegate { " " } else { " end " }));
                } else if frame.handler {
                    edits.push((at, at + 1, " "));
                }
                let seen = match stack.last_mut() {
                    Some(parent) if parent.name == "module" => &mut parent.tag,
                    None => &mut top_tag,
                    _ => continue,
                };
                if (frame.name == "import" || frame.imported) && *seen {
                    return Err("import after tag".into());
                }
                *seen |= frame.name == "tag" && !frame.imported;
            }
            TokenKind::String => {
                let mut bytes = word.bytes().peekable();
                while let Some(b) = bytes.next() {
                    if b != b'\\' || bytes.next() != Some(b'u') || bytes.next() != Some(b'{') {
                        continue;
                    }
                    let mut digits = false;
                    for c in bytes.by_ref() {
                        if c == b'}' {
                            break;
                        }
                        if c == b'_' && !digits {
                            return Err("illegal escape".into());
                        }
                        digits = c.is_ascii_hexdigit();
                    }
                    if !digits {
                        return Err("illegal escape".into());
                    }
                }
            }
            _ => {
                let Some((frame, rest)) = stack.split_last_mut() else {
                    continue;
                };
                if !frame.name.is_empty() {
                    continue;
                }
                frame.name = word;
                let Some(parent) = rest.last_mut() else {
                    continue;
                };
                parent.imported |= word == "import"
                    && matches!(parent.name, "func" | "memory" | "global" | "table" | "tag");
                if parent.name == "try"
                    && (word == "do"
                        || (parent.body && matches!(word, "catch" | "catch_all" | "delegate")))
                {
                    if word == "do" && parent.body || parent.delegate {
                        return Err("unexpected legacy handler".into());
                    }
                    parent.body = true;
                    parent.delegate = word == "delegate";
                    frame.handler = true;
                    edits.push((frame.start, frame.start + 1, " "));
                    if word == "do" {
                        edits.push((at, at + 2, "  "));
                    }
                }
            }
        }
    }
    if edits.is_empty() {
        return Ok(Cow::Borrowed(text));
    }
    edits.sort_unstable_by_key(|edit| edit.0);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end, value) in edits {
        out.push_str(&text[cursor..start]);
        out.push_str(value);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    Ok(Cow::Owned(out))
}
