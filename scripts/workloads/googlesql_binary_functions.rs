//! Binary builtins. Streaming decompression cannot allocate a frame's
//! declared content size before checking the caller's requested bound.
use super::*;
use sha2::Digest;
use std::io::Read;

pub(super) fn supports(name: &str) -> bool {
    matches!(
        name,
        "rand"
            | "generate_uuid"
            | "md5"
            | "sha1"
            | "sha256"
            | "sha512"
            | "farm_fingerprint"
            | "zstd_compress"
            | "zstd_decompress_to_string"
            | "zstd_decompress_to_bytes"
            | "bit_cast_to_bytes"
            | "bit_cast_to_double"
            | "bit_cast_to_int64"
            | "bit_cast_to_uint64"
            | "bit_cast_to_int32"
            | "bit_cast_to_uint32"
            | "bit_cast_to_float"
    )
}

fn entropy<const N: usize>() -> ResultOf<[u8; N]> {
    let mut data = [0; N];
    getrandom::fill(&mut data).map_err(|_| "entropy source unavailable")?;
    Ok(data)
}

fn uuid() -> ResultOf<String> {
    let mut b = entropy::<16>()?;
    b[6] = b[6] & 15 | 64;
    b[8] = b[8] & 63 | 128;
    let hex = encode_bits(&b, HEX, 4, 1);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

fn bit_cast(name: &str, args: &[Value]) -> ResultOf<Value> {
    let (v, order) = args.split_first().ok_or("missing cast input")?;
    let reverse = match order {
        [] => false,
        [Enum { name, .. }] if name.contains("LITTLE") => false,
        [Enum { name, .. }] if name.contains("BIG") => true,
        _ => return Err("invalid bit cast byte order".into()),
    };
    let mut bits = match v {
        Int(x) => x.to_le_bytes().to_vec(),
        Int32(x) => x.to_le_bytes().to_vec(),
        Uint32(x) => x.to_le_bytes().to_vec(),
        Uint64(x) => x.to_le_bytes().to_vec(),
        Float32(x) => (x.get() as f32).to_le_bytes().to_vec(),
        Double(x) => x.get().to_le_bytes().to_vec(),
        Bytes(b) if b.len() == 4 || b.len() == 8 => b.clone(),
        Bytes(_) => return Err("invalid bit cast size".into()),
        _ => return Err("unsupported bit cast source".into()),
    };
    if reverse {
        bits.reverse()
    }
    let size = "wrong bit cast size";
    Ok(match name {
        "bit_cast_to_int64" => Int(i64::from_le_bytes(bits.try_into().map_err(|_| size)?)),
        "bit_cast_to_uint64" => Uint64(u64::from_le_bytes(bits.try_into().map_err(|_| size)?)),
        "bit_cast_to_int32" => Int32(i32::from_le_bytes(bits.try_into().map_err(|_| size)?)),
        "bit_cast_to_uint32" => Uint32(u32::from_le_bytes(bits.try_into().map_err(|_| size)?)),
        "bit_cast_to_float" => {
            widths::float(f32::from_le_bytes(bits.try_into().map_err(|_| size)?))
        }
        "bit_cast_to_double" => ieee(f64::from_le_bytes(bits.try_into().map_err(|_| size)?)),
        _ => Bytes(bits),
    })
}

pub(super) fn eval(name: &str, args: &[Value], db: &Execution<'_>) -> ResultOf<Value> {
    if name == "rand" {
        return number((u64::from_le_bytes(entropy()?) >> 11) as f64 / (1u64 << 53) as f64);
    }
    if name == "generate_uuid" {
        return uuid().map(Text);
    }
    if name.starts_with("bit_cast_") {
        return bit_cast(name, args);
    }
    let (input, rest) = args.split_first().ok_or("missing binary input")?;
    let data = match input {
        Bytes(b) => b.as_slice(),
        Text(t) => t.as_bytes(),
        _ => return Err("expected STRING or BYTES".into()),
    };
    db.work(data.len())?;
    Ok(match name {
        "md5" => Bytes(md5::Md5::digest(data).to_vec()),
        "sha1" => Bytes(sha1::Sha1::digest(data).to_vec()),
        "sha256" => Bytes(sha2::Sha256::digest(data).to_vec()),
        "sha512" => Bytes(sha2::Sha512::digest(data).to_vec()),
        "farm_fingerprint" => Int(farmhash::fingerprint64(data) as i64),
        "zstd_compress" => {
            let level = match rest {
                [] => 3,
                [Int(level)] => i32::try_from(*level).map_err(|_| "invalid compression level")?,
                _ => return Err("invalid compression level".into()),
            };
            if !zstd::compression_level_range().contains(&level) {
                return Err("invalid compression level".into());
            }
            let bytes =
                zstd::bulk::compress(data, level).map_err(|_| "Zstandard compression failed")?;
            db.bytes(bytes.len())?;
            Bytes(bytes)
        }
        "zstd_decompress_to_string" | "zstd_decompress_to_bytes" => {
            let limit = match rest {
                [] => 10 << 20,
                [Int(n)] if *n >= 0 => *n as u64,
                _ => return Err("invalid decompressed size".into()),
            };
            let bound = limit.min(db.bytes.get() as u64);
            let mut decoder =
                zstd::stream::read::Decoder::new(data).map_err(|_| "invalid Zstandard stream")?;
            decoder
                .window_log_max(27)
                .map_err(|_| "invalid Zstandard window")?;
            let mut bytes = Vec::new();
            decoder
                .take(bound + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "invalid Zstandard stream")?;
            db.bytes(bytes.len())?;
            if bytes.len() as u64 > limit {
                return Err("decompressed size exceeded".into());
            }
            if name == "zstd_decompress_to_bytes" {
                Bytes(bytes)
            } else {
                Text(String::from_utf8(bytes).map_err(|_| "invalid UTF-8 in decompressed data")?)
            }
        }
        _ => return Err("unsupported binary call".into()),
    })
}

#[test]
fn guest_digests_and_fingerprint() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT TO_HEX(MD5('abc')),TO_HEX(SHA1(b'abc')),TO_HEX(SHA256('abc')),BYTE_LENGTH(SHA512('abc')),FARM_FINGERPRINT('abc'),FARM_FINGERPRINT(b'abc')")?;
    assert_eq!(
        r.rows,
        [vec![
            Text("900150983cd24fb0d6963f7d28e17f72".into()),
            Text("a9993e364706816aba3e25717850c26c9cd0d89d".into()),
            Text("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into()),
            Int(64),
            Int(2640714258260161385),
            Int(2640714258260161385),
        ]]
    );
    Ok(())
}
#[test]
fn guest_random_functions() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query("SELECT RAND(),GENERATE_UUID() FROM UNNEST([1,2])")?;
    for row in &r.rows {
        let [Double(n), Text(id)] = row.as_slice() else {
            panic!("unexpected random type")
        };
        assert!((0.0..1.0).contains(&n.get()));
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!("89ab".contains(&id[19..20]));
    }
    assert_ne!(r.rows[0], r.rows[1]);
    Ok(())
}
#[test]
fn guest_bit_cast_and_zstd() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT BIT_CAST_TO_INT64(BIT_CAST_TO_BYTES(-123)),BIT_CAST_TO_DOUBLE(BIT_CAST_TO_BYTES(1.25)),SAFE.BIT_CAST_TO_INT64(b'bad')")?;
    assert_eq!(r.rows, [vec![Int(-123), number(1.25)?, Null]]);
    Ok(())
}
#[test]
fn guest_zstd() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ZSTD_DECOMPRESS_TO_BYTES(ZSTD_COMPRESS(b'abc')),ZSTD_DECOMPRESS_TO_STRING(ZSTD_COMPRESS('日本',3)),SAFE.ZSTD_DECOMPRESS_TO_BYTES(ZSTD_COMPRESS('abc'),size_limit=>2),SAFE.ZSTD_DECOMPRESS_TO_BYTES(b'not a frame')")?;
    assert_eq!(
        r.rows,
        [vec![
            Bytes(b"abc".to_vec()),
            Text("日本".into()),
            Null,
            Null
        ]]
    );
    Ok(())
}
