//! Binary codecs and byte-oriented GoogleSQL overloads.
use super::*;
#[path = "googlesql_binary_functions.rs"]
mod functions;

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const B32: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const HEX: &[u8] = b"0123456789abcdef";

fn encode_bits(bytes: &[u8], alphabet: &[u8], bits: usize, block: usize) -> String {
    let mut output =
        String::with_capacity((8 * bytes.len()).div_ceil(bits).next_multiple_of(block));
    let (mut acc, mut n) = (0usize, 0);
    for &b in bytes {
        acc = (acc << 8) | usize::from(b);
        n += 8;
        while n >= bits {
            n -= bits;
            output.push(alphabet[(acc >> n) & (alphabet.len() - 1)] as char);
        }
    }
    if n > 0 {
        output.push(alphabet[(acc << (bits - n)) & (alphabet.len() - 1)] as char)
    }
    while !output.len().is_multiple_of(block) {
        output.push('=')
    }
    output
}

fn decode_bits(s: &str, alphabet: &[u8], bits: usize, block: usize) -> ResultOf<Vec<u8>> {
    let mut table = [u8::MAX; 256];
    for (i, &v) in alphabet.iter().enumerate() {
        table[usize::from(v)] = i as u8
    }
    let mut out = Vec::with_capacity(s.len() * bits / 8);
    let (mut acc, mut n) = (
        0usize,
        if bits == 4 && !s.len().is_multiple_of(2) {
            4
        } else {
            0
        },
    );
    let mut pads = 0;
    let mut digits = 0usize;
    for mut b in s.bytes() {
        if bits == 4 {
            b = b.to_ascii_lowercase()
        } else if b == b'=' {
            pads += 1;
            continue;
        } else if bits == 6 && b.is_ascii_whitespace() {
            continue;
        }
        let code = table[usize::from(b)];
        if code == u8::MAX || pads > 0 {
            return Err("invalid encoded BYTES".into());
        }
        digits += 1;
        acc = (acc << bits) | usize::from(code);
        n += bits;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
        }
    }
    if n >= bits || (pads > 0 && digits.next_multiple_of(block) - digits != pads) {
        return Err("invalid encoded BYTES length".into());
    }
    Ok(out)
}

pub fn base64(b: &[u8]) -> String {
    encode_bits(b, B64, 6, 4)
}
pub fn from_base64(s: &str) -> ResultOf<Vec<u8>> {
    decode_bits(s, B64, 6, 4)
}
pub(super) fn supported(name: &str) -> bool {
    functions::supports(name)
        || matches!(
            name,
            "to_base64"
                | "from_base64"
                | "to_hex"
                | "from_hex"
                | "to_base32"
                | "from_base32"
                | "code_points_to_bytes"
                | "safe_convert_bytes_to_string"
        )
}

// A one-to-one byte to code point map lets the two overloads share
// indexing rules without interpreting arbitrary binary payloads as UTF-8.
fn widen(v: &Value) -> Value {
    match v {
        Bytes(b) => Text(b.iter().copied().map(char::from).collect()),
        Array(a) => Array(a.iter().map(widen).collect()),
        _ => v.clone(),
    }
}
fn narrow(v: Value) -> Value {
    match v {
        Text(s) => Bytes(s.chars().map(|c| c as u8).collect()),
        Array(a) => Array(a.into_iter().map(narrow).collect()),
        _ => v,
    }
}

pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    if functions::supports(name) {
        return functions::eval(name, args, db);
    }
    Ok(match (name, args) {
        ("to_base64", [Bytes(b)]) => Text(base64(b)),
        ("from_base64", [Text(s)]) => Bytes(from_base64(s)?),
        ("to_base32", [Bytes(b)]) => Text(encode_bits(b, B32, 5, 8)),
        ("from_base32", [Text(s)]) => Bytes(decode_bits(s, B32, 5, 8)?),
        ("to_hex", [Bytes(b)]) => Text(encode_bits(b, HEX, 4, 1)),
        ("from_hex", [Text(s)]) => Bytes(decode_bits(s, HEX, 4, 1)?),
        ("code_points_to_bytes", [Array(values)]) => {
            let mut bytes = Vec::with_capacity(values.len());
            for v in values {
                if v == &Null {
                    return Ok(Null);
                }
                let Int(i) = v else {
                    return Err("expected integer byte".into());
                };
                bytes.push(u8::try_from(*i).map_err(|_| "byte out of range")?)
            }
            Bytes(bytes)
        }
        ("safe_convert_bytes_to_string", [Bytes(b)]) => {
            Text(String::from_utf8_lossy(b).into_owned())
        }
        ("lower", [Bytes(b)]) => Bytes(b.to_ascii_lowercase()),
        ("upper", [Bytes(b)]) => Bytes(b.to_ascii_uppercase()),
        ("ascii", [Bytes(b)]) => Int(i64::from(b.first().copied().unwrap_or(0))),
        ("length" | "byte_length", [Bytes(b)]) => Int(b.len() as i64),
        ("bit_count", [Bytes(b)]) => Int(b.iter().map(|x| i64::from(x.count_ones())).sum()),
        ("$bitwise_not", [Bytes(b)]) => Bytes(b.iter().map(|x| !x).collect()),
        ("$bitwise_and" | "$bitwise_or" | "$bitwise_xor", [Bytes(a), Bytes(b)]) => {
            if a.len() != b.len() {
                return Err("unequal byte lengths".into());
            }
            Bytes(
                a.iter()
                    .zip(b)
                    .map(|(x, y)| match name {
                        "$bitwise_and" => x & y,
                        "$bitwise_or" => x | y,
                        _ => x ^ y,
                    })
                    .collect(),
            )
        }
        ("$bitwise_left_shift" | "$bitwise_right_shift", [Bytes(b), Int(n)]) => {
            let n = u64::try_from(*n).map_err(|_| "negative shift")?;
            let whole = n / 8;
            if whole >= b.len() as u64 {
                return Ok(Bytes(vec![0; b.len()]));
            }
            let whole = whole as usize;
            let touched = b.len() - whole;
            db.work(touched)?;
            if n == 0 {
                return Ok(Bytes(b.clone()));
            }
            let bits = (n % 8) as u32;
            let left = name == "$bitwise_left_shift";
            let mut result = vec![0; b.len()];
            let (dest, source) = if left {
                (&mut result[..touched], &b[whole..])
            } else {
                (&mut result[whole..], &b[..touched])
            };
            if bits == 0 {
                dest.copy_from_slice(source);
            } else if left {
                let following = source.iter().skip(1).copied().chain([0]);
                for ((out, &byte), next) in dest.iter_mut().zip(source).zip(following) {
                    *out = (byte << bits) | (next >> (8 - bits));
                }
            } else {
                let preceding = std::iter::once(0).chain(source.iter().copied());
                for ((out, &byte), previous) in dest.iter_mut().zip(source).zip(preceding) {
                    *out = (byte >> bits) | (previous << (8 - bits));
                }
            }
            Bytes(result)
        }
        (
            "concat" | "split" | "array_to_string" | "starts_with" | "ends_with" | "reverse"
            | "repeat" | "trim" | "ltrim" | "rtrim" | "substr" | "left" | "right" | "replace"
            | "strpos" | "instr" | "lpad" | "rpad" | "translate" | "to_code_points" | "$like",
            _,
        ) => narrow(Expr::scalar(name, args.iter().map(widen).collect(), db)?),
        _ => return Err(format!("unsupported byte function {name}")),
    })
}

#[test]
fn bytes_shifts_match_per_bit_reference_and_charge_destination_bytes() -> ResultOf<()> {
    fn bit_reference(bytes: &[u8], count: u64, left: bool) -> Value {
        let width = 8 * bytes.len();
        let mut result = vec![0; bytes.len()];
        if count < width as u64 {
            let count = count as usize;
            for i in 0..width - count {
                let (from, to) = if left { (i + count, i) } else { (i, i + count) };
                result[to / 8] |= ((bytes[from / 8] >> (7 - from % 8)) & 1) << (7 - to % 8);
            }
        }
        Bytes(result)
    }

    let db = Execution::new(&[]);
    for (name, left) in [("$bitwise_left_shift", true), ("$bitwise_right_shift", false)] {
        for bytes in [vec![], vec![0], vec![0x81], vec![0x80, 1], vec![0xab, 0, 0x73, 0xff]] {
            let counts = (0..=(8 * bytes.len() + 8) as i64).chain([1_i64 << 32, i64::MAX]);
            for count in counts {
                assert_eq!(
                    eval(name, &[Bytes(bytes.clone()), Int(count)], &db)?,
                    bit_reference(&bytes, count as u64, left),
                    "{name} {bytes:?} by {count}"
                );
            }
        }
        let bytes = vec![0x80, 1, 0xff];
        let input = Bytes(bytes.clone());
        assert_eq!(
            eval(name, &[input.clone(), Int(i64::MIN)], &db).unwrap_err(),
            "negative shift"
        );
        db.work.set(1);
        assert_eq!(
            eval(name, &[input.clone(), Int(9)], &db).unwrap_err(),
            "native query limit exceeded"
        );
        db.work.set(2);
        assert_eq!(
            eval(name, &[input.clone(), Int(9)], &db)?,
            bit_reference(&bytes, 9, left)
        );
        assert_eq!(db.work.get(), 0);
        assert_eq!(
            eval(name, &[input.clone(), Int(24)], &db)?,
            Bytes(vec![0, 0, 0])
        );
        db.work.set(3);
        assert_eq!(eval(name, &[input, Int(0)], &db)?, Bytes(bytes));
        assert_eq!(db.work.get(), 0);
        db.work.set(20_000_000);
    }
    Ok(())
}

#[test]
fn bytes_shifts_accept_large_nonnegative_int64_counts() -> ResultOf<()> {
    let input = Bytes(vec![0x80, 0x01]);
    let mut db = Database::new(vec![Table {
        name: "byte_shifts".into(),
        columns: vec![("b".into(), Type::Bytes), ("n".into(), Type::Int64)],
        rows: [15, 16, 1_i64 << 32, i64::MAX]
            .into_iter()
            .map(|n| vec![input.clone(), Int(n)])
            .collect(),
    }])?;
    let zero = Bytes(vec![0, 0]);
    assert_eq!(
        db.query("SELECT b << n, b >> n FROM byte_shifts ORDER BY n")?.rows,
        [
            vec![Bytes(vec![0x80, 0]), Bytes(vec![0, 1])],
            vec![zero.clone(), zero.clone()],
            vec![zero.clone(), zero.clone()],
            vec![zero.clone(), zero],
        ]
    );
    assert!(db.query("SELECT b << -n FROM byte_shifts").is_err());
    assert!(db.query("SELECT b >> -n FROM byte_shifts").is_err());
    Ok(())
}

#[test]
fn binary_codecs_and_operators() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query(r"SELECT TO_HEX(b'\xff\x00'),FROM_HEX('abc'),TO_BASE64(b'\xff'),FROM_BASE64('/w=='),TO_BASE32(b'a'),FROM_BASE32('ME======'),TO_CODE_POINTS(b'\xff'), CODE_POINTS_TO_BYTES([0,233]),SAFE_CONVERT_BYTES_TO_STRING(b'\xff'),b'\x80\x01'>>1,b'\x80\x01'<<1")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("ff00".into()),
            Bytes(vec![10, 188]),
            Text("/w==".into()),
            Bytes(vec![255]),
            Text("ME======".into()),
            Bytes(vec![97]),
            Array(vec![Int(255)]),
            Bytes(vec![0, 233]),
            Text("�".into()),
            Bytes(vec![64, 0]),
            Bytes(vec![0, 2])
        ]]
    );
    for n in 0..256 {
        let data: Vec<u8> = (0..n).map(|i| i as u8).collect();
        assert_eq!(from_base64(&base64(&data))?, data);
    }
    for malformed in ["A", "==", "A==A", "?", "QQ==="] {
        assert!(from_base64(malformed).is_err())
    }
    Ok(())
}
#[test]
fn binary_catalog_and_aggregate() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.script(r"CREATE TABLE t(b BYTES); INSERT t VALUES(b'\xffa'),(b'b');SELECT STRING_AGG(b,b':' ORDER BY b), MAX(LENGTH(b)),COUNT(SAFE_CAST(b AS STRING)),ARRAY_AGG(SUBSTR(b,1,1) ORDER BY b) FROM t;")?;
    assert_eq!(
        r.rows,
        [vec![
            Bytes(vec![98, 58, 255, 97]),
            Int(2),
            Int(1),
            Array(vec![Bytes(vec![98]), Bytes(vec![255])])
        ]]
    );
    Ok(())
}
