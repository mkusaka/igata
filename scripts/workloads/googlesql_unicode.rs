//! The build step emits sorted normalization and composition tables.
//! Lookups borrow UTF-8 directly from the packed data.
use super::*;

fn word(x: &[u8]) -> u32 {
    u32::from_le_bytes(x[..4].try_into().unwrap())
}

struct Tables {
    map: &'static [[u8; 20]],
    pairs: &'static [[u8; 12]],
    text: &'static [u8],
}
impl Tables {
    fn load() -> Self {
        let data = include_bytes!("unicode.bin");
        let (map, tail) = data[8..].split_at(word(data) as usize);
        let (pairs, text) = tail.split_at(word(&data[4..]) as usize);
        Self {
            map: map.as_chunks().0,
            pairs: pairs.as_chunks().0,
            text,
        }
    }
    fn entry(&self, c: char) -> Option<&[u8; 20]> {
        self.map
            .binary_search_by_key(&(c as u32), |v| word(v))
            .ok()
            .map(|i| &self.map[i])
    }
    fn class(&self, c: char) -> u8 {
        if c.is_ascii() {
            0
        } else {
            self.entry(c).map_or(0, |e| e[16])
        }
    }
    fn expansion(&self, c: char, field: usize) -> Option<&str> {
        let at = word(&self.entry(c)?[field..]) as usize;
        if at == 0 {
            return None;
        }
        let n = self.text[at] as usize;
        Some(std::str::from_utf8(&self.text[at + 1..at + 1 + n]).unwrap())
    }
    fn combine(&self, a: char, b: char) -> Option<char> {
        let i = self
            .pairs
            .binary_search_by_key(&(a as u32, b as u32), |v| (word(v), word(&v[4..])))
            .ok()?;
        char::from_u32(word(&self.pairs[i][8..]))
    }
    fn run(&self, s: &str, mode: &str, db: &Execution<'_>) -> ResultOf<String> {
        let field = if mode.starts_with("NFK") { 8 } else { 4 };
        let mut decomposed = vec![];
        for c in s.chars() {
            if let Some(d) = self.expansion(c, field) {
                decomposed.extend(d.chars().map(|x| (x, self.class(x))));
            } else {
                decomposed.push((c, self.class(c)));
            }
            if decomposed.len() > 1 << 22 {
                return Err("normalization length limit".into());
            }
        }
        db.work(decomposed.len())?;
        db.bytes(std::mem::size_of_val(decomposed.as_slice()))?;
        let mut start = 0;
        for i in 0..=decomposed.len() {
            if i == decomposed.len() || decomposed[i].1 == 0 {
                if i > start + 1 {
                    decomposed[start..i].sort_by_key(|x| x.1);
                }
                start = i + 1;
            }
        }
        if mode.ends_with('D') {
            return Ok(decomposed.into_iter().map(|x| x.0).collect());
        }
        let mut out: Vec<char> = Vec::with_capacity(decomposed.len());
        let mut starter = None;
        let mut prev = 0;
        for (c, class) in decomposed {
            if let Some(i) = starter
                && (prev == 0 || prev < class)
                && let Some(x) = self.combine(out[i], c)
            {
                out[i] = x;
                continue;
            }
            if class == 0 {
                starter = Some(out.len());
            }
            prev = class;
            out.push(c);
        }
        Ok(out.into_iter().collect())
    }
}

pub(super) fn normalize(
    s: &str,
    rest: &[Value],
    fold: bool,
    db: &Execution<'_>,
) -> ResultOf<Value> {
    let mode = match rest {
        [] => "NFC",
        [Enum { name, .. }] if matches!(name.as_str(), "NFC" | "NFD" | "NFKC" | "NFKD") => name,
        _ => return Err("invalid normalization mode".into()),
    };
    db.work(s.len())?;
    if s.is_ascii() {
        return Ok(Text(if fold {
            s.to_ascii_lowercase()
        } else {
            s.to_owned()
        }));
    }
    let tables = Tables::load();
    let normalized = tables.run(s, mode, db)?;
    if !fold {
        return Ok(Text(normalized));
    }
    let mut folded = String::new();
    for c in normalized.chars() {
        if let Some(s) = tables.expansion(c, 12) {
            folded.push_str(s);
        } else {
            folded.push(c);
        }
    }
    tables.run(&folded, mode, db).map(Text)
}

#[test]
fn unicode_guest_modes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query("SELECT NORMALIZE('e\u{301}'), NORMALIZE('é',NFD), NORMALIZE('Ⅸ',NFKC), NORMALIZE_AND_CASEFOLD('Straße'), NORMALIZE_AND_CASEFOLD('Å',NFKD), NORMALIZE('각')")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("é".into()),
            Text("e\u{301}".into()),
            Text("IX".into()),
            Text("strasse".into()),
            Text("a\u{30a}".into()),
            Text("각".into()),
        ]]
    );
    Ok(())
}

#[test]
fn unicode_canonical_roundtrips() -> ResultOf<()> {
    let db = Execution::new(&[]);
    let tables = Tables::load();
    // Check every composition pair, including algorithmic Hangul.
    for pair in tables.pairs {
        let c = char::from_u32(word(&pair[8..])).unwrap();
        let input = c.to_string();
        let d = tables.run(&input, "NFD", &db)?;
        assert_eq!(tables.run(&d, "NFC", &db)?, input);
    }
    assert_eq!(tables.run("a\u{315}\u{300}", "NFC", &db)?, "à\u{315}");
    Ok(())
}
