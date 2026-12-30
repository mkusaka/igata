//! Similarity metrics and search functions for STRING and BYTES.
use super::*;
#[path = "googlesql_unicode.rs"]
mod unicode;
pub(super) fn supported(name: &str) -> bool {
    matches!(
        name,
        "edit_distance"
            | "jarowinkler_similarity"
            | "soundex"
            | "split_substr"
            | "unicode"
            | "normalize"
            | "normalize_and_casefold"
    )
}
fn soundex(word: &str) -> String {
    let class = |b| match b {
        b'B' | b'F' | b'P' | b'V' => '1',
        b'C' | b'G' | b'J' | b'K' | b'Q' | b'S' | b'X' | b'Z' => '2',
        b'D' | b'T' => '3',
        b'L' => '4',
        b'M' | b'N' => '5',
        b'R' => '6',
        _ => '0',
    };
    let mut letters = word
        .bytes()
        .filter(u8::is_ascii_alphabetic)
        .map(|x| x.to_ascii_uppercase());
    let Some(first) = letters.next() else {
        return String::new();
    };
    let mut out = String::from(char::from(first));
    let mut last = class(first);
    for letter in letters {
        if matches!(letter, b'H' | b'W') {
            continue;
        }
        let c = class(letter);
        if c != '0' && last != c {
            out.push(c);
            if out.len() == 4 {
                break;
            }
        }
        last = c;
    }
    while out.len() < 4 {
        out.push('0')
    }
    out
}
fn edit<T: Eq>(a: &[T], b: &[T], bound: usize, db: &Execution<'_>) -> ResultOf<Value> {
    let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    if a.len() - b.len() >= bound {
        return Ok(Int(bound as i64));
    }
    let k = bound.min(a.len());
    db.work(a.len().saturating_mul(b.len().min(k.saturating_mul(2) + 1)))?;
    db.bytes((b.len() + 1) * std::mem::size_of::<usize>())?;
    let mut row: Vec<_> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let start = i.saturating_sub(k);
        let end = (i + k + 1).min(b.len());
        let mut diag = row[start];
        row[start] = if start == 0 { i + 1 } else { k };
        for j in start..end {
            let old = row[j + 1];
            row[j + 1] = (old.min(row[j]) + 1).min(diag + usize::from(*x != b[j]));
            diag = old;
        }
        if end < b.len() {
            row[end + 1] = k
        }
    }
    Ok(Int(row[b.len()].min(bound) as i64))
}
fn jaro<T: Eq>(a: &[T], b: &[T], options: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    let option = |i: usize, default| match options.get(i) {
        None => Ok(default),
        Some(Double(n)) => Ok(n.get()),
        _ => Err("invalid similarity parameter"),
    };
    let factor = option(0, 0.1)?;
    let threshold = option(1, 0.7)?;
    if !(0.0..=0.25).contains(&factor) || !(0.0..=1.0).contains(&threshold) {
        return Err("invalid similarity parameter".into());
    }
    if a == b {
        return number(1.);
    }
    let radius = (a.len().max(b.len()) / 2).saturating_sub(1);
    let mut used = vec![false; b.len()];
    let mut matched = vec![];
    for (i, x) in a.iter().enumerate() {
        let range = i.saturating_sub(radius)..(i + radius + 1).min(b.len());
        db.work(range.len())?;
        if let Some(j) = range.into_iter().find(|j| !used[*j] && *x == b[*j]) {
            matched.push(x);
            used[j] = true;
        }
    }
    if matched.is_empty() {
        return number(0.);
    }
    let n = matched.len() as f64;
    let trans = matched
        .into_iter()
        .zip(b.iter().zip(used).filter(|(_, u)| *u).map(|(y, _)| y))
        .filter(|(x, y)| x != y)
        .count() as f64
        / 2.;
    let score = (n / a.len() as f64 + n / b.len() as f64 + (n - trans) / n) / 3.;
    let prefix = a.iter().zip(b).take(4).take_while(|(x, y)| x == y).count();
    number(if score > threshold {
        score + prefix as f64 * factor * (1. - score)
    } else {
        score
    })
}
fn metric<T: Eq>(
    name: &str,
    a: &[T],
    b: &[T],
    rest: &[Value],
    db: &Execution<'_>,
) -> ResultOf<Value> {
    if name == "edit_distance" {
        let bound = match rest {
            [] => usize::MAX,
            [Int(n)] => usize::try_from(*n).map_err(|_| "negative max_distance")?,
            _ => return Err("invalid edit distance options".into()),
        };
        edit(a, b, bound, db)
    } else {
        jaro(a, b, rest, db)
    }
}
pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    match (name, args) {
        ("normalize" | "normalize_and_casefold", [Text(s), rest @ ..]) => {
            unicode::normalize(s, rest, name == "normalize_and_casefold", db)
        }
        ("soundex", [Text(s)]) => Ok(Text(soundex(s))),
        ("unicode", [Text(s)]) => Ok(Int(s.chars().next().map_or(0, |ch| ch as i64))),
        ("split_substr", [Text(s), Text(delimiter), Int(start), rest @ ..]) => {
            if delimiter.is_empty() {
                return Err("empty delimiter".into());
            }
            let count = match rest {
                [] => usize::MAX,
                [Int(n)] => usize::try_from(*n).map_err(|_| "negative substring count")?,
                _ => return Err("invalid substring count".into()),
            };
            let parts = s.split(delimiter);
            let offset = if *start < 0 {
                parts
                    .clone()
                    .count()
                    .saturating_sub(start.unsigned_abs() as usize)
            } else {
                (*start as usize).saturating_sub(1)
            };
            let mut selected = parts.skip(offset).take(count);
            let Some(first) = selected.next() else {
                return Ok(Text(String::new()));
            };
            let last = selected.last().unwrap_or(first);
            let start = first.as_ptr() as usize - s.as_ptr() as usize;
            let end = last.as_ptr() as usize - s.as_ptr() as usize + last.len();
            Ok(Text(s[start..end].to_owned()))
        }
        (_, [Text(a), Text(b), rest @ ..]) => {
            db.bytes((a.len() + b.len()).saturating_mul(4))?;
            metric(
                name,
                &a.chars().collect::<Vec<_>>(),
                &b.chars().collect::<Vec<_>>(),
                rest,
                db,
            )
        }
        (_, [Bytes(a), Bytes(b), rest @ ..]) => metric(name, a, b, rest, db),
        _ => Err("invalid string arguments".into()),
    }
}
#[test]
fn advanced_strings_metrics() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT EDIT_DISTANCE('kitten','sitting'),EDIT_DISTANCE('山川','川',max_distance=>1),JAROWINKLER_SIMILARITY('abc','abc'),JAROWINKLER_SIMILARITY(b'x',b'y')")?;
    assert_eq!(r.rows, [vec![Int(3), Int(1), number(1.)?, number(0.)?]]);
    for a in ["", "ab", "日本語", "access", "test", "abcde"] {
        for b in ["", "a", "bcd", "日本", "system", "abcd"] {
            let x = a.chars().collect::<Vec<_>>();
            let y = b.chars().collect::<Vec<_>>();
            let db = Execution::new(&[]);
            let Int(full) = edit(&x, &y, usize::MAX, &db)? else {
                unreachable!()
            };
            for n in 0..8 {
                assert_eq!(edit(&x, &y, n, &db)?, Int(full.min(n as i64)))
            }
        }
    }
    Ok(())
}
#[test]
fn advanced_strings_phonetic_substrings() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT SOUNDEX('Robert'),SOUNDEX('Rupert'),UNICODE('山'),SPLIT_SUBSTR('a::b::c','::',-2,1),SPLIT_SUBSTR('abc/d/e','/',2)")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("R163".into()),
            Text("R163".into()),
            Int('山' as i64),
            Text("b".into()),
            Text("d/e".into())
        ]]
    );
    Ok(())
}
