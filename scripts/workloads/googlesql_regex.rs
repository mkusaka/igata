//! SQL regular expressions use character positions for STRING and raw
//! byte positions for BYTES. Avoid recompilation across rows of a scan.
use super::*;
use regex::bytes::{Regex, RegexBuilder};
use std::cell::RefCell;

pub(super) fn supported(name: &str) -> bool {
    matches!(
        name,
        "regexp_contains"
            | "regexp_match"
            | "regexp_extract"
            | "regexp_extract_all"
            | "regexp_extract_groups"
            | "regexp_replace"
            | "regexp_instr"
    )
}
fn compile(pattern: &[u8], binary: bool, full: bool) -> ResultOf<Regex> {
    type Record = (bool, bool, Vec<u8>, Regex);
    thread_local! {
        static CACHE:RefCell<Vec<Record>>=const{RefCell::new(Vec::new())};
    }
    CACHE.with_borrow_mut(|cache| {
        if let Some(item) = cache
            .iter()
            .find(|(b, f, p, _)| *b == binary && *f == full && p == pattern)
        {
            return Ok(item.3.clone());
        }
        if pattern.len() > 1 << 18 {
            return Err("regexp pattern too large".into());
        }
        let mut text = String::new();
        if full {
            text.push_str(r"\A(?:")
        }
        if binary {
            use std::fmt::Write;
            for &b in pattern {
                if b.is_ascii() {
                    text.push(char::from(b))
                } else {
                    write!(&mut text, "\\x{b:02x}").unwrap()
                }
            }
        } else {
            text.push_str(std::str::from_utf8(pattern).map_err(|_| "invalid pattern")?)
        }
        if full {
            text.push_str(r")\z")
        }
        let re = RegexBuilder::new(&text)
            .unicode(!binary)
            .size_limit(2 << 20)
            .dfa_size_limit(1 << 20)
            .build()
            .map_err(|_| "invalid or excessive regexp")?;
        if cache.len() == 8 {
            cache.remove(0);
        }
        cache.push((binary, full, pattern.to_vec(), re.clone()));
        Ok(re)
    })
}
fn raw(v: &Value) -> ResultOf<&[u8]> {
    match v {
        Text(s) => Ok(s.as_bytes()),
        Bytes(b) => Ok(b),
        _ => Err("invalid regexp input".into()),
    }
}
fn value(data: &[u8], binary: bool) -> ResultOf<Value> {
    Ok(if binary {
        Bytes(data.to_vec())
    } else {
        Text(
            std::str::from_utf8(data)
                .map_err(|_| "regexp split a UTF-8 character")?
                .to_owned(),
        )
    })
}
fn replace(
    re: &Regex,
    s: &[u8],
    replacement: &[u8],
    db: &Execution<'_>,
    binary: bool,
) -> ResultOf<Value> {
    enum Piece<'a> {
        Literal(&'a [u8]),
        Group(usize),
    }
    let mut parts = vec![];
    let mut rest = replacement;
    while let Some(i) = rest.iter().position(|c| *c == b'\\') {
        parts.push(Piece::Literal(&rest[..i]));
        let token = rest.get(i + 1).ok_or("incomplete regexp replacement")?;
        match *token {
            b'\\' => parts.push(Piece::Literal(b"\\")),
            b'0'..=b'9' if usize::from(*token - b'0') < re.captures_len() => {
                parts.push(Piece::Group(usize::from(*token - b'0')))
            }
            _ => return Err("invalid regexp replacement".into()),
        }
        rest = &rest[i + 2..];
    }
    parts.push(Piece::Literal(rest));
    let mut out = vec![];
    let mut start = 0;
    for cap in re.captures_iter(s) {
        let m = cap.get(0).unwrap();
        if !binary && m.is_empty() && s.get(m.start()).is_some_and(|b| *b & 0xc0 == 0x80) {
            continue;
        }
        db.work(parts.len())?;
        out.extend_from_slice(&s[start..m.start()]);
        for part in &parts {
            let piece = match part {
                Piece::Literal(b) => *b,
                Piece::Group(n) => cap.get(*n).map_or(&[][..], |g| g.as_bytes()),
            };
            if out.len() + piece.len() > 16 << 20 {
                return Err("regexp result too large".into());
            }
            out.extend_from_slice(piece);
        }
        start = m.end();
    }
    out.extend_from_slice(&s[start..]);
    value(&out, binary)
}
pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    let [source, pattern, rest @ ..] = args else {
        return Err("expected regexp arguments".into());
    };
    let binary = matches!(source, Bytes(_));
    let s = raw(source)?;
    let pattern = raw(pattern)?;
    let re = compile(pattern, binary, name == "regexp_match")?;
    db.work(s.len())?;
    match (name, rest) {
        ("regexp_contains" | "regexp_match", []) => return Ok(Bool(re.is_match(s))),
        ("regexp_replace", [r]) => return replace(&re, s, raw(r)?, db, binary),
        ("regexp_extract_groups", []) => {
            let Some(caps) = re.captures(s) else {
                return Ok(Null);
            };
            let mut fields = vec![];
            for (i, label) in re.capture_names().enumerate().skip(1) {
                let v = match caps.get(i) {
                    Some(c) => value(c.as_bytes(), binary)?,
                    None => Null,
                };
                fields.push((label.unwrap_or_default().to_owned(), v));
            }
            return Ok(Struct(fields));
        }
        _ => {}
    }
    let (pos, occurrence, end) = match rest {
        [] => (1, 1, 0),
        [Int(p)] => (*p, 1, 0),
        [Int(p), Int(n)] => (*p, *n, 0),
        [Int(p), Int(n), Int(e)] => (*p, *n, *e),
        _ => return Err("invalid regexp arguments".into()),
    };
    if pos < 1 || occurrence < 1 || !(0..=1).contains(&end) {
        return Err("invalid regexp position, occurrence or return option".into());
    }
    let absent = if name == "regexp_instr" { Int(0) } else { Null };
    let pos = pos as u64;
    // The guest bounds positions by byte length before converting STRING
    // positions to character offsets. Empty extraction at position 1 is valid.
    if name == "regexp_instr" && pattern.is_empty()
        || pos > s.len() as u64 && !(s.is_empty() && pos == 1 && name != "regexp_instr")
    {
        return Ok(absent);
    }
    if re.captures_len() > 2 {
        return Err("regexp extraction expects at most one capture group".into());
    }
    let index = (pos - 1) as usize;
    let offset = match source {
        Text(t) => t
            .char_indices()
            .map(|(i, _)| i)
            .nth(index)
            .unwrap_or(s.len()),
        _ => index,
    };
    // Search from the offset without making it a new start of the string.
    let all = name == "regexp_extract_all";
    let mut found = vec![];
    let mut search = offset;
    let mut count = 0;
    while let Some(caps) = re.captures_at(s, search) {
        let m = caps.get(0).unwrap();
        if !binary && m.is_empty() && s.get(m.start()).is_some_and(|b| *b & 0xc0 == 0x80) {
            search = m.start() + 1;
            continue;
        }
        let mut next = m.end();
        if m.is_empty() && next < s.len() {
            next += 1;
            while !binary && s.get(next).is_some_and(|b| *b & 0xc0 == 0x80) {
                next += 1;
            }
        }
        db.work(1)?;
        count += 1;
        let cap = caps.get(re.captures_len() - 1);
        if all {
            // The guest emits an empty string or byte sequence for a
            // nonparticipating capture in the array.
            let item = value(cap.map_or(&[][..], |c| c.as_bytes()), binary)?;
            db.rows(1)?;
            found.push(item);
        } else if count == occurrence {
            let Some(c) = cap else {
                return Ok(absent);
            };
            if name != "regexp_instr" {
                return value(c.as_bytes(), binary);
            }
            // The guest uses the advanced cursor for an empty whole match.
            let stop = if re.captures_len() == 1 { next } else { c.end() };
            let position = if end == 1 { stop } else { stop - (c.end() - c.start()) };
            let n = if binary {
                position
            } else {
                std::str::from_utf8(&s[..position])
                    .map_err(|_| "invalid regexp boundary")?
                    .chars()
                    .count()
            };
            return Ok(Int(n as i64 + 1));
        }
        if next == s.len() {
            break;
        }
        search = next;
    }
    Ok(if all { Array(found) } else { absent })
}
#[test]
fn regexp_strings_and_positions() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r"SELECT REGEXP_CONTAINS('山bc',r'^山'),REGEXP_MATCH('abc','b'),REGEXP_EXTRACT('山1a2',r'(\d)',2,2),REGEXP_INSTR('山1a2',r'(\d)',1,2,1),REGEXP_EXTRACT_ALL('山1a2',r'(\d)'),REGEXP_REPLACE('山1a2',r'(\d)',r'<\1>'),REGEXP_EXTRACT_GROUPS('abc',r'(?P<a>a)(?P<b>b)').b")?;
    assert_eq!(
        r.rows,
        [vec![
            Bool(true),
            Bool(false),
            Text("2".into()),
            Int(5),
            Array(vec![Text("1".into()), Text("2".into())]),
            Text("山<1>a<2>".into()),
            Text("b".into())
        ]]
    );
    Ok(())
}
#[test]
fn regexp_positions_at_input_boundaries() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "regex_inputs".into(),
        columns: vec![
            ("s".into(), Type::String),
            ("b".into(), Type::Bytes),
            ("multibyte".into(), Type::String),
            ("empty_text".into(), Type::String),
            ("empty_bytes".into(), Type::Bytes),
        ],
        rows: vec![vec![
            Text("abc".into()),
            Bytes(b"abc".to_vec()),
            Text("山".into()),
            Text(String::new()),
            Bytes(vec![]),
        ]],
    }])?;
    let r = db.query(
        "SELECT REGEXP_EXTRACT(s, '$', 4), REGEXP_INSTR(s, '$', 4),
           REGEXP_EXTRACT(b, b'$', 4), REGEXP_INSTR(b, b'$', 4),
           REGEXP_EXTRACT(s, '$', 3), REGEXP_INSTR(s, '$', 3),
           REGEXP_EXTRACT(empty_text, '$', 1), REGEXP_INSTR(empty_text, '$', 1),
           REGEXP_EXTRACT(empty_bytes, b'$', 1), REGEXP_INSTR(empty_bytes, b'$', 1),
           REGEXP_EXTRACT(multibyte, '$', 3), REGEXP_INSTR(multibyte, '$', 3),
           REGEXP_EXTRACT(multibyte, '$', 4), REGEXP_INSTR(multibyte, '$', 4),
           REGEXP_EXTRACT(s, '$', 4294967297), REGEXP_INSTR(s, '$', 4294967297)
         FROM regex_inputs",
    )?;
    let empty = Text(String::new());
    assert_eq!(
        r.rows,
        [vec![
            Null,
            Int(0),
            Null,
            Int(0),
            empty.clone(),
            Int(4),
            empty.clone(),
            Int(0),
            Bytes(vec![]),
            Int(0),
            empty,
            Int(2),
            Null,
            Int(0),
            Null,
            Int(0),
        ]]
    );
    Ok(())
}

#[test]
fn regexp_positions_keep_haystack_context() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "regex_context".into(),
        columns: vec![
            ("s".into(), Type::String),
            ("joined".into(), Type::String),
            ("spaced".into(), Type::String),
            ("lines".into(), Type::String),
            ("overlap".into(), Type::String),
            ("b".into(), Type::Bytes),
        ],
        rows: vec![vec![
            Text("abc".into()),
            Text("foobar".into()),
            Text("foo bar".into()),
            Text("a\nb".into()),
            Text("aaa".into()),
            Bytes(vec![0xff, b'b']),
        ]],
    }])?;
    let r = db.query(
        r"SELECT REGEXP_EXTRACT(s, '^b', 2), REGEXP_INSTR(s, '^b', 2),
           REGEXP_EXTRACT(joined, r'\bbar', 4), REGEXP_INSTR(joined, r'\bbar', 4),
           REGEXP_EXTRACT(spaced, r'\bbar', 5), REGEXP_INSTR(spaced, r'\bbar', 5),
           REGEXP_EXTRACT(lines, '(?m)^b', 3), REGEXP_INSTR(lines, '(?m)^b', 3),
           REGEXP_EXTRACT(overlap, 'aa', 2), REGEXP_INSTR(overlap, 'aa', 2),
           REGEXP_EXTRACT(b, b'^b', 2), REGEXP_INSTR(b, b'^b', 2)
         FROM regex_context",
    )?;
    assert_eq!(
        r.rows,
        [vec![
            Null,
            Int(0),
            Null,
            Int(0),
            Text("bar".into()),
            Int(5),
            Text("b".into()),
            Int(3),
            Text("aa".into()),
            Int(2),
            Null,
            Int(0),
        ]]
    );
    Ok(())
}

#[test]
fn regexp_occurrences_advance_past_empty_matches() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query_with(
        r"SELECT REGEXP_EXTRACT(@s, '(?:)', 1, 2),
           REGEXP_EXTRACT(@s, '(?:)', 1, 3),
           REGEXP_INSTR(@s, '(?:)', 1, 1),
           REGEXP_INSTR(@s, '(?:)', 1, 2),
           REGEXP_INSTR(@s, '()', 1, 2),
           REGEXP_INSTR(@s, '$', 1),
           REGEXP_INSTR(@b, b'(?:)', 2),
           REGEXP_EXTRACT_ALL(@digits, r'\d(\d)\d')",
        &[
            Parameter::named("s", Type::String, Text("山川".into())),
            Parameter::named("b", Type::Bytes, Bytes(vec![0xff, b'b'])),
            Parameter::named("digits", Type::String, Text("123456".into())),
        ],
    )?;
    assert_eq!(
        r.rows,
        [vec![
            Text(String::new()),
            Null,
            Int(2),
            Int(3),
            Int(2),
            Int(3),
            Int(3),
            Array(vec![Text("2".into()), Text("5".into())]),
        ]]
    );
    Ok(())
}

#[test]
fn regexp_extract_all_advances_past_empty_matches_until_end() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query_with(
        r"SELECT REGEXP_EXTRACT_ALL(@ascii, r'(?:)'),
           REGEXP_EXTRACT_ALL(@mixed, r'a|b*'),
           REGEXP_EXTRACT_ALL(@unicode, r'(?:)'),
           REGEXP_EXTRACT_ALL(@blob, b'(?:)'),
           REGEXP_EXTRACT_ALL(@empty, r'(?:)'),
           REGEXP_EXTRACT_ALL(@ascii, r'$'),
           REGEXP_EXTRACT_ALL(@ascii, r'ab|$'),
           REGEXP_EXTRACT_ALL(@mixed, r'a(b)?'),
           REGEXP_EXTRACT_ALL(@blob, b'\xFF(x)?')",
        &[
            Parameter::named("ascii", Type::String, Text("ab".into())),
            Parameter::named("mixed", Type::String, Text("acb".into())),
            Parameter::named("unicode", Type::String, Text("山川".into())),
            Parameter::named("blob", Type::Bytes, Bytes(vec![0xff, 0])),
            Parameter::named("empty", Type::String, Text(String::new())),
        ],
    )?;
    let empty = Text(String::new());
    assert_eq!(
        r.rows,
        [vec![
            Array(vec![empty.clone(), empty.clone()]),
            Array(vec![Text("a".into()), empty.clone(), Text("b".into())]),
            Array(vec![empty.clone(), empty.clone()]),
            Array(vec![Bytes(vec![]), Bytes(vec![])]),
            Array(vec![empty.clone()]),
            Array(vec![empty.clone()]),
            Array(vec![Text("ab".into())]),
            Array(vec![empty]),
            Array(vec![Bytes(vec![])]),
        ]]
    );
    Ok(())
}

#[test]
fn regexp_raw_bytes_and_errors() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r"SELECT REGEXP_EXTRACT(b'\xffa',b'.'),REGEXP_REPLACE(b'\xffa',b'a',b'\x00'),REGEXP_INSTR(b'\xffa',b'a'),REGEXP_EXTRACT('abc','q'),SAFE.REGEXP_CONTAINS('abc','['),REGEXP_REPLACE('山','', '_')")?;
    assert_eq!(
        r.rows,
        [vec![
            Bytes(vec![255]),
            Bytes(vec![255, 0]),
            Int(2),
            Null,
            Null,
            Text("_山_".into())
        ]]
    );
    for q in [
        r"SELECT REGEXP_EXTRACT('a','(a)(b)')",
        r"SELECT REGEXP_REPLACE('a','a',r'\1')",
        r"SELECT REGEXP_INSTR('a','a',0)",
    ] {
        assert!(db.query(q).is_err(), "{q}")
    }
    Ok(())
}
