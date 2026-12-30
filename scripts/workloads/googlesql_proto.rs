//! Value wrappers for the analyzer's known Google protocol buffer types.
//! Hold scalar values until a wire-format cast actually needs their bytes.
use super::*;
use std::{fmt, str::FromStr};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SqlUuid(pub [u8; 16]);

impl fmt::Display for SqlUuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, b) in self.0.iter().enumerate() {
            if matches!(i, 4 | 6 | 8 | 10) {
                f.write_str("-")?
            }
            write!(f, "{b:02x}")?;
        }
        Ok(())
    }
}
impl FromStr for SqlUuid {
    type Err = String;
    fn from_str(s: &str) -> ResultOf<Self> {
        if !s.is_ascii() || !matches!(s.len(), 32 | 36) {
            return Err("invalid UUID".into());
        }
        let mut bytes = [0; 16];
        let mut pos = 0;
        for (i, b) in bytes.iter_mut().enumerate() {
            if s.len() == 36 && matches!(i, 4 | 6 | 8 | 10) {
                if s.as_bytes()[pos] != b'-' {
                    return Err("invalid UUID".into());
                }
                pos += 1;
            }
            let pair = &s[pos..pos + 2];
            if !pair.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err("invalid UUID".into());
            }
            *b = u8::from_str_radix(pair, 16).map_err(|_| "invalid UUID")?;
            pos += 2;
        }
        Ok(Self(bytes))
    }
}
fn components(v: &Value) -> ResultOf<Vec<(&'static str, i64)>> {
    Ok(match v {
        Timestamp(t) => vec![
            ("seconds", t.micros().div_euclid(1_000_000)),
            ("nanos", t.micros().rem_euclid(1_000_000) * 1000),
        ],
        Date(d) => {
            let (y, m, d) = d.components();
            vec![("year", y.into()), ("month", m.into()), ("day", d.into())]
        }
        Time(t) => {
            let n = t.micros();
            vec![
                ("hours", n / 3_600_000_000),
                ("minutes", n / 60_000_000 % 60),
                ("seconds", n / 1_000_000 % 60),
                ("nanos", n % 1_000_000 * 1000),
            ]
        }
        Interval(v) => {
            let (months, days, micros) = v.parts();
            if months != 0 {
                return Err("duration cannot represent calendar months".into());
            }
            let n = days * 86_400_000_000 + micros;
            if n.unsigned_abs() > 315_576_000_000_000_000 {
                return Err("duration out of range".into());
            }
            vec![("seconds", n / 1_000_000), ("nanos", n % 1_000_000 * 1000)]
        }
        _ => vec![],
    })
}
pub(super) fn field(v: Value, name: &str, has: bool) -> ResultOf<Value> {
    let Proto(inner) = v else {
        return if v == Null {
            Ok(Null)
        } else {
            Err("expected PROTO".into())
        };
    };
    if let Enum {
        number,
        name: label,
    } = &*inner
    {
        return match (name, has) {
            ("name" | "number", true) => Ok(Bool(true)),
            ("name", false) => Ok(Text(label.clone())),
            ("number", false) => Ok(Int32(
                i32::try_from(*number).map_err(|_| "enum out of range")?,
            )),
            _ => Err("unknown enum descriptor field".into()),
        };
    }
    if name == "value" {
        return if has {
            Ok(Bool(!wire(&inner)?.is_empty()))
        } else {
            Ok(*inner)
        };
    }
    for (key, n) in components(&inner)? {
        if key == name {
            return Ok(if has { Bool(n != 0) } else { Int(n) });
        }
    }
    Err("unknown protocol buffer field".into())
}
fn integer(out: &mut Vec<u8>, tag: u8, value: i64) {
    if value == 0 {
        return;
    }
    out.push(tag);
    let mut bits = value as u64;
    while bits >= 128 {
        out.push(bits as u8 | 128);
        bits >>= 7;
    }
    out.push(bits as u8);
}

pub(super) fn wire(v: &Value) -> ResultOf<Vec<u8>> {
    let mut bytes = vec![];
    match v {
        Enum { number, name } => {
            bytes = encode(10, name.as_bytes());
            // EnumValueDescriptorProto has explicit proto2 field presence.
            if *number == 0 {
                bytes.extend([16, 0])
            } else {
                integer(&mut bytes, 16, *number)
            }
        }
        Int32(n) => integer(&mut bytes, 8, i64::from(*n)),
        Uint32(n) => integer(&mut bytes, 8, i64::from(*n)),
        Uint64(n) => integer(&mut bytes, 8, *n as i64),
        Float32(f) => {
            if (f.get() as f32).to_bits() != 0 {
                bytes.push(13);
                bytes.extend((f.get() as f32).to_le_bytes());
            }
        }
        Int(n) => integer(&mut bytes, 8, *n),
        Bool(b) => integer(&mut bytes, 8, i64::from(*b)),
        Double(x) => {
            if x.get().to_bits() != 0 {
                bytes.push(9);
                bytes.extend(x.get().to_le_bytes());
            }
        }
        Text(t) => {
            if !t.is_empty() {
                bytes = encode(10, t.as_bytes())
            }
        }
        Bytes(b) => {
            if !b.is_empty() {
                bytes = encode(10, b)
            }
        }
        Date(_) | Timestamp(_) | Time(_) | Interval(_) => {
            for (i, (_, v)) in components(v)?.into_iter().enumerate() {
                integer(&mut bytes, 8 * (i as u8 + 1), v)
            }
        }
        _ => return Err("unsupported protocol buffer wrapper".into()),
    }
    Ok(bytes)
}
pub(super) fn convert(name: &str, v: &Value) -> ResultOf<Value> {
    match (name, v) {
        (_, Null) => Ok(Null),
        ("enum_value_descriptor_proto", Enum { .. }) => Ok(Proto(Box::new(v.clone()))),
        ("from_proto", Proto(x)) => Ok((**x).clone()),
        ("to_proto", Proto(_)) | ("from_proto", _) => Ok(v.clone()),
        ("to_proto", _) => {
            if matches!(v, Interval(_)) {
                components(v)?;
            }
            Ok(Proto(Box::new(v.clone())))
        }
        _ => Err("invalid protocol conversion".into()),
    }
}

#[test]
fn proto_scalar_round_trips() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT FROM_PROTO(TO_PROTO(42)), FROM_PROTO(TO_PROTO(b'abc')), FROM_PROTO(TO_PROTO(FALSE)), FROM_PROTO(TO_PROTO(CAST(NULL AS STRING))), FROM_PROTO(TO_PROTO(DATE '2024-02-29'))")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(42),
            Bytes(b"abc".to_vec()),
            Bool(false),
            Null,
            Date("2024-02-29".parse()?)
        ]]
    );
    Ok(())
}
#[test]
fn proto_fields_and_wire() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT p.value,CAST(p AS BYTES),d.month,t.seconds,t.nanos FROM (SELECT TO_PROTO(123) p,TO_PROTO(DATE '2024-02-29') d,TO_PROTO(TIMESTAMP '1969-12-31 23:59:59.999999+00') t)")?;
    assert_eq!(
        r.rows,
        [vec![
            Int(123),
            Bytes(vec![8, 123]),
            Int(2),
            Int(-1),
            Int(999999000)
        ]]
    );
    Ok(())
}
#[test]
fn uuid_scalar_and_catalog() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script("CREATE TABLE ids(id UUID); INSERT ids VALUES(NEW_UUID()),(CAST('00112233-4455-4677-8899-aabbccddeeff' AS UUID)); SELECT COUNT(DISTINCT id),MIN(LENGTH(CAST(id AS STRING))) FROM ids;")?;
    assert_eq!(r.rows, [vec![Int(2), Int(36)]]);
    Ok(())
}

#[test]
fn uuid_map_literal_bytes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query(
        "SELECT CAST(MAP_GET(MAP{1:CAST('00112233-4455-4677-8899-aabbccddeeff' AS UUID)},1) AS STRING)",
    )?;
    assert_eq!(
        r.rows,
        [vec![Text("00112233-4455-4677-8899-aabbccddeeff".into())]]
    );
    Ok(())
}
#[test]
fn nested_arrays_query_and_flatten() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query("WITH chunks AS (SELECT [[1,2],[3]] AS a) SELECT FLATTEN(a), a[OFFSET(1)][OFFSET(0)] FROM chunks")?;
    assert_eq!(r.rows, [vec![Array(vec![Int(1), Int(2), Int(3)]), Int(3)]]);
    Ok(())
}

#[test]
fn enum_descriptor_fields_and_bytes() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH d AS (SELECT ENUM_VALUE_DESCRIPTOR_PROTO(CAST('PAD' AS ARRAY_ZIP_MODE)) AS value) SELECT value.name, value.number, CAST(value AS BYTES) FROM d")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("PAD".into()),
            Int32(1),
            Bytes(vec![10, 3, 80, 65, 68, 16, 1])
        ]]
    );
    Ok(())
}
