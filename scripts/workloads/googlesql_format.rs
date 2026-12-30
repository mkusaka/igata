//! Shared date and clock directives for the SQL FORMAT_* and PARSE_* calls.
use super::*;
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MISMATCH: &str = "input does not match temporal format";
enum Token {
    Literal(char),
    Field(char),
    Fraction(usize),
    Offset,
}

fn tokens(fmt: &str, out: &mut Vec<Token>) -> ResultOf<()> {
    let mut chars = fmt.chars();
    while let Some(c) = chars.next() {
        if out.len() > 65536 {
            return Err("format directive limit exceeded".into());
        }
        if c != '%' {
            out.push(Token::Literal(c));
            continue;
        }
        let mut kind = chars.next().ok_or(MISMATCH)?;
        if kind == 'O' {
            kind = chars.next().ok_or(MISMATCH)?
        }
        match kind {
            'F' => tokens("%Y-%m-%d", out)?,
            'D' | 'x' => tokens("%m/%d/%y", out)?,
            'T' | 'X' => tokens("%H:%M:%S", out)?,
            'R' => tokens("%H:%M", out)?,
            'r' => tokens("%I:%M:%S %p", out)?,
            'c' => tokens("%a %b %e %H:%M:%S %Y", out)?,
            'E' => {
                let c = chars.next().ok_or(MISMATCH)?;
                if c == 'z' {
                    out.push(Token::Offset);
                    continue;
                }
                let suffix = chars.next().ok_or(MISMATCH)?;
                if (c, suffix) == ('4', 'Y') {
                    out.push(Token::Field('Y'));
                    continue;
                }
                let n = if c == '*' {
                    7
                } else {
                    c.to_digit(10).ok_or(MISMATCH)? as usize
                };
                if n > 7 || suffix != 'S' {
                    return Err(MISMATCH.into());
                }
                out.push(Token::Field('S'));
                out.push(Token::Fraction(n))
            }
            '%' => out.push(Token::Literal('%')),
            'n' => out.push(Token::Literal('\n')),
            't' => out.push(Token::Literal('\t')),
            other => out.push(Token::Field(other)),
        }
    }
    Ok(())
}
pub(super) fn format(fmt: &str, v: &Value, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    let mut fields = vec![];
    tokens(fmt, &mut fields)?;
    db.work(fields.len())?;
    let z = zone(args)?;
    let local = civil(v, z)?;
    let stamp = match v {
        Timestamp(t) => *t,
        _ => SqlTimestamp(local.0),
    };
    let date = local.date();
    let (year, month, day) = date.components();
    let t = local.time().0;
    let dow = (date.days() + 4).rem_euclid(7) as usize;
    let month_name = MONTHS[month as usize - 1];
    let extract = |part| match date.extract(part)? {
        Int(i) => Ok::<i64, String>(i),
        _ => Err(MISMATCH.into()),
    };
    let mut out = String::new();
    for token in fields {
        match token {
            Token::Literal(c) => out.push(c),
            Token::Offset => out.push_str(&z.format(stamp, true, false)),
            Token::Fraction(n) => {
                let digits = format!("{:06}", t % SECOND);
                let frac = if n == 7 {
                    digits.trim_end_matches('0')
                } else {
                    &digits[..n]
                };
                if !frac.is_empty() {
                    out.push('.');
                    out.push_str(frac)
                }
            }
            Token::Field(kind) => {
                let text = match kind {
                    'Y' => format!("{year:04}"),
                    'y' => format!("{:02}", year % 100),
                    'C' => format!("{:02}", year / 100),
                    'm' => format!("{month:02}"),
                    'd' => format!("{day:02}"),
                    'e' => format!("{day:2}"),
                    'a' => DAYS[dow][..3].into(),
                    'A' => DAYS[dow].into(),
                    'b' | 'h' => month_name[..3].into(),
                    'B' => month_name.into(),
                    'j' => format!("{:03}", extract(5)?),
                    'J' => format!("{:03}", date.days() - date.truncate(17, false)?.days() + 1),
                    'Q' => extract(6)?.to_string(),
                    'G' => format!("{:04}", extract(17)?),
                    'g' => format!("{:02}", extract(17)? % 100),
                    'V' => format!("{:02}", extract(18)?),
                    'w' => dow.to_string(),
                    'u' => ((dow + 6) % 7 + 1).to_string(),
                    'U' => format!("{:02}", extract(14)?),
                    'W' => format!("{:02}", extract(19)?),
                    'H' => format!("{:02}", t / HOUR),
                    'k' => format!("{:2}", t / HOUR),
                    'I' => format!("{:02}", (t / HOUR + 11) % 12 + 1),
                    'l' => format!("{:2}", (t / HOUR + 11) % 12 + 1),
                    'M' => format!("{:02}", t / MINUTE % 60),
                    'S' => format!("{:02}", t / SECOND % 60),
                    'p' => if t < 12 * HOUR { "AM" } else { "PM" }.into(),
                    'P' => if t < 12 * HOUR { "am" } else { "pm" }.into(),
                    's' => stamp.0.div_euclid(SECOND).to_string(),
                    'z' => z.format(stamp, false, false),
                    'Z' => {
                        if z.offset(stamp.0) == 0 {
                            "UTC".into()
                        } else {
                            format!("UTC{}", z.format(stamp, true, true))
                        }
                    }
                    _ => return Err(format!("unsupported time directive %{kind}")),
                };
                out.push_str(&text)
            }
        }
    }
    Ok(Text(out))
}

fn take_digits(s: &mut &str, n: usize) -> ResultOf<i64> {
    let len = s.bytes().take(n).take_while(u8::is_ascii_digit).count();
    let v = digits(&s[..len])?;
    *s = &s[len..];
    Ok(v)
}
fn named(s: &mut &str, names: &[&str], short: bool) -> ResultOf<i64> {
    for (i, name) in names.iter().enumerate() {
        let name = if short { &name[..3] } else { name };
        if s.get(..name.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(name))
        {
            *s = &s[name.len()..];
            return Ok(i as i64);
        }
    }
    Err(MISMATCH.into())
}
fn short_year(n: i64) -> i64 {
    if n >= 69 { 1900 + n } else { 2000 + n }
}
pub(super) fn parse(
    name: &str,
    fmt: &str,
    s: &str,
    args: &[Value],
    db: &Execution<'_>,
) -> ResultOf<Value> {
    let mut fields = vec![];
    tokens(fmt, &mut fields)?;
    db.work(fields.len())?;
    let mut s = s.trim();
    let mut z = zone(args)?;
    let (mut y, mut m, mut d) = (1970, 1, 1);
    let (mut h, mut minute, mut second, mut frac) = (0, 0, 0, 0);
    let (mut meridian, mut doy, mut epoch, mut week) = (None, None, None, None);
    let mut weekday = None;
    let mut century = None;
    let mut year_suffix = None;
    for item in fields {
        match item {
            Token::Literal(c) if c.is_whitespace() => s = s.trim_start(),
            Token::Literal(c) => s = s.strip_prefix(c).ok_or(MISMATCH)?,
            Token::Fraction(n) => {
                if n > 0
                    && let Some(rest) = s.strip_prefix('.')
                {
                    let len = rest
                        .bytes()
                        .take(n.min(6))
                        .take_while(u8::is_ascii_digit)
                        .count();
                    frac = fractional(&rest[..len])?;
                    s = &rest[len..];
                }
            }
            Token::Offset | Token::Field('z') => {
                if let Some(rest) = s.strip_prefix('Z') {
                    z = Zone::Fixed(0);
                    s = rest;
                    continue;
                }
                let n = if s.as_bytes().get(3) == Some(&b':') {
                    6
                } else {
                    5
                };
                let raw = s.get(..n).ok_or(MISMATCH)?;
                z = Zone::find(raw)?;
                s = &s[n..];
            }
            Token::Field(c) => {
                if matches!(c, 'e' | 'k' | 'l') {
                    s = s.trim_start()
                }
                match c {
                    'Y' | 'G' => {
                        y = take_digits(&mut s, 4)?;
                        century = None;
                        year_suffix = None;
                    }
                    'y' | 'g' => {
                        let suffix = take_digits(&mut s, 2)?;
                        year_suffix = Some(suffix);
                        y = century.map_or_else(|| short_year(suffix), |c| c * 100 + suffix);
                    }
                    'C' => {
                        let c = take_digits(&mut s, 2)?;
                        century = Some(c);
                        y = c * 100 + year_suffix.unwrap_or(0);
                    }
                    'm' => m = take_digits(&mut s, 2)?,
                    'd' | 'e' => d = take_digits(&mut s, 2)?,
                    'H' | 'k' | 'I' | 'l' => h = take_digits(&mut s, 2)?,
                    'M' => minute = take_digits(&mut s, 2)?,
                    'S' => second = take_digits(&mut s, 2)?,
                    'j' | 'J' => doy = Some((c == 'J', take_digits(&mut s, 3)?)),
                    'p' | 'P' => meridian = Some(named(&mut s, &["AM", "PM"], false)?),
                    'B' | 'b' | 'h' => m = named(&mut s, &MONTHS, c != 'B')? + 1,
                    'a' | 'A' => weekday = Some(named(&mut s, &DAYS, c == 'a')?),
                    'u' | 'w' => {
                        let day = take_digits(&mut s, 1)?;
                        let start = i64::from(c == 'u');
                        if !(start..start + 7).contains(&day) {
                            return Err(RANGE.into());
                        }
                        weekday = Some(day % 7);
                    }
                    'V' | 'W' | 'U' => week = Some((c, take_digits(&mut s, 2)?)),
                    'Q' => m = 3 * take_digits(&mut s, 1)? - 2,
                    'Z' => {
                        let n = s.find(char::is_whitespace).unwrap_or(s.len());
                        z = Zone::find(&s[..n])?;
                        s = &s[n..]
                    }
                    's' => {
                        let negative = s.starts_with('-');
                        s = s.strip_prefix('-').unwrap_or(s);
                        epoch = Some((if negative { -1 } else { 1 }) * take_digits(&mut s, 14)?)
                    }
                    _ => return Err(format!("unsupported time directive %{c}")),
                }
            }
        }
    }
    if !s.is_empty() {
        return Err(MISMATCH.into());
    }
    if let Some(seconds) = epoch {
        let stamp = SqlTimestamp::new(seconds.checked_mul(SECOND).ok_or(RANGE)?)?;
        return Ok(match name {
            "parse_timestamp" => Timestamp(stamp),
            "parse_date" => Date(z.local(stamp)?.date()),
            "parse_datetime" => DateTime(z.local(stamp)?),
            _ => Time(z.local(stamp)?.time()),
        });
    }
    if let Some(half) = meridian {
        if !(1..=12).contains(&h) {
            return Err(RANGE.into());
        }
        h = h % 12 + 12 * half;
    }
    let t = TimeOfDay::build(h, minute, second, frac)?;
    let day = if let Some((kind, w)) = week {
        let (base, part) = match kind {
            'V' => (CivilDate::build(y, 1, 4)?.truncate(18, false)?, 17),
            'U' => (CivilDate::build(y, 1, 7)?.truncate(14, false)?, 1),
            _ => (CivilDate::build(y, 1, 7)?.truncate(19, false)?, 1),
        };
        let first = i64::from(kind != 'U');
        let offset = (weekday.unwrap_or(first) - first).rem_euclid(7);
        let date = base.add((w - 1) * 7 + offset, 3)?;
        if date.extract(part)? != Int(y) {
            return Err(RANGE.into());
        }
        date
    } else if let Some((iso, n)) = doy {
        let (base, part) = if iso {
            (CivilDate::build(y, 1, 4)?.truncate(18, false)?, 17)
        } else {
            (CivilDate::build(y, 1, 1)?, 1)
        };
        let date = base.add(n - 1, 3)?;
        if date.extract(part)? != Int(y) {
            return Err(RANGE.into());
        }
        date
    } else {
        CivilDate::build(y, m, d)?
    };
    let dt = CivilDateTime::build(day, t);
    Ok(match name {
        "parse_date" => Date(day),
        "parse_time" => Time(t),
        "parse_datetime" => DateTime(dt),
        _ => Timestamp(z.instant(dt)?),
    })
}

#[test]
fn temporal_format_and_parse() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT FORMAT_DATE('%A %d %B %G-W%V-%u',DATE '2024-02-29'),PARSE_DATE('%G-W%V-%u','2024-W09-4'),PARSE_TIME('%I:%M:%S %p','12:04:05 AM'),FORMAT_DATETIME('%F %T',DATETIME '2024-06-23 15:03:01'),SAFE.PARSE_DATE('%F','2024-02-31')")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("Thursday 29 February 2024-W09-4".into()),
            Date("2024-02-29".parse()?),
            Time("00:04:05".parse()?),
            Text("2024-06-23 15:03:01".into()),
            Null
        ]]
    );
    Ok(())
}
#[test]
fn temporal_format_fractional_offsets() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT FORMAT_TIMESTAMP('%FT%H:%M:%E3S%Ez',TIMESTAMP '2000-01-01 00:00:00.123456Z','Asia/Kathmandu'),PARSE_TIMESTAMP('%FT%H:%M:%E*S%Ez','2000-01-01T05:45:00.123456+05:45')")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("2000-01-01T05:45:00.123+05:45".into()),
            Timestamp("2000-01-01 00:00:00.123456Z".parse()?)
        ]]
    );
    Ok(())
}

#[test]
fn week_and_ordinal_round_trips() -> ResultOf<()> {
    let db = Execution::new(&[]);
    let base = CivilDate::build(2019, 12, 29)?;
    for n in 0..380 {
        let date = Date(base.add(n, 3)?);
        for fmt in ["%C%y-%U-%w", "%Y-%W-%u", "%G-%J", "%G-%V-%a", "%y-%j"] {
            let Text(text) = format(fmt, &date, &[], &db)? else {
                unreachable!()
            };
            assert_eq!(
                parse("parse_date", fmt, &text, &[], &db)?,
                date,
                "{fmt} {text}"
            );
        }
    }
    Ok(())
}

#[test]
fn guest_week_zero_and_iso_year_boundary() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query("SELECT PARSE_DATE('%Y-%U-%w','2024-00-1'), PARSE_DATE('%Y-%W-%u','2024-01-1'), PARSE_DATE('%G-%J','2020-371'), SAFE.PARSE_DATE('%Y-%U-%w','2024-01-7'), SAFE.PARSE_DATE('%G-%J','2021-371')")?;
    assert_eq!(
        r.rows,
        [vec![
            Date("2024-01-01".parse()?),
            Date("2024-01-01".parse()?),
            Date("2021-01-03".parse()?),
            Null,
            Null,
        ]]
    );
    Ok(())
}
