//! Draft stringref and views, using UTF-16 as the lossless internal format.
use super::{Runtime, Trap};
use std::sync::Arc;
type Result<T> = std::result::Result<T, Trap>;
const BAD: Trap = Trap::InvalidReference;
const LIMIT: Trap = Trap::ResourceLimitExceeded;
const OOB: Trap = Trap::MemoryOutOfBounds;
const TAG: u64 = 0xd000_0000_0000_0000;
fn index(h: u64) -> Result<usize> {
    if h == u64::MAX {
        return Err(Trap::NullReference);
    }
    usize::try_from(h.checked_sub(TAG).ok_or(BAD)?).map_err(|_| BAD)
}
fn get(rt: &Runtime, h: u64) -> Result<Arc<[u16]>> {
    Ok(rt.string_pool.get(index(h)?).ok_or(BAD)?.0.clone())
}
fn save(rt: &mut Runtime, s: Arc<[u16]>, iter: bool) -> Result<u64> {
    let size = if iter { 1 } else { s.len() + 1 };
    let used = rt
        .string_units
        .checked_add(size)
        .filter(|&n| n <= rt.limits.max_stack_values)
        .ok_or(LIMIT)?;
    if s.len() > i32::MAX as usize {
        return Err(LIMIT);
    }
    rt.string_pool.try_reserve(1).map_err(|_| LIMIT)?;
    let h = TAG + rt.string_pool.len() as u64;
    rt.string_pool.push((s, iter.then_some(0)));
    rt.string_units = used;
    Ok(h)
}
fn mem(rt: &mut Runtime, i: usize) -> Result<&mut Runtime> {
    if i == 0 {
        Ok(rt)
    } else {
        rt.extra.get_mut(i - 1).ok_or(OOB)
    }
}
fn span(ptr: u64, len: usize) -> Result<std::ops::Range<usize>> {
    let p = usize::try_from(ptr).map_err(|_| OOB)?;
    Ok(p..p.checked_add(len).ok_or(OOB)?)
}
fn write_mem(rt: &mut Runtime, i: usize, ptr: u64, b: &[u8]) -> Result<()> {
    let range = span(ptr, b.len())?;
    mem(rt, i)?.with_memory_mut(|buf| {
        buf.get_mut(range).ok_or(OOB)?.copy_from_slice(b);
        Ok(())
    })
}
pub(crate) fn decode(b: &[u8], mode: u8) -> Result<Vec<u16>> {
    if mode == 1 {
        return Ok(String::from_utf8_lossy(b).encode_utf16().collect());
    }
    if mode == 3 {
        return Ok(b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect());
    }
    let mut v = Vec::new();
    let mut rest = b;
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(s) => {
                v.extend(s.encode_utf16());
                break;
            }
            Err(e) => {
                let (ok, tail) = rest.split_at(e.valid_up_to());
                v.extend(std::str::from_utf8(ok).map_err(|_| BAD)?.encode_utf16());
                if mode != 2 || !matches!(tail, [0xed, 0xa0..=0xbf, 0x80..=0xbf, ..]) {
                    return Err(BAD);
                }
                let u = 0xd000 | ((tail[1] as u16 & 63) << 6) | (tail[2] as u16 & 63);
                if u >= 0xdc00 && matches!(v.last(), Some(0xd800..=0xdbff)) {
                    return Err(BAD);
                }
                v.push(u);
                rest = &tail[3..];
            }
        }
    }
    Ok(v)
}
fn encode(s: &[u16], mode: u8) -> Result<Vec<u8>> {
    if mode == 3 {
        return Ok(s.iter().flat_map(|u| u.to_le_bytes()).collect());
    }
    let mut b = Vec::new();
    for item in char::decode_utf16(s.iter().copied()) {
        match item {
            Ok(c) => b.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            Err(_) if mode == 0 => return Err(BAD),
            Err(_) if mode == 1 => b.extend_from_slice("�".as_bytes()),
            Err(e) => {
                let u = e.unpaired_surrogate();
                b.extend([0xed, 0x80 | ((u >> 6) & 63) as u8, 0x80 | (u & 63) as u8]);
            }
        }
    }
    Ok(b)
}
fn boundary(b: &[u8], n: usize) -> usize {
    let mut p = n.min(b.len());
    while p < b.len() && b[p] & 192 == 128 {
        p += 1
    }
    p
}
fn point(s: &[u16], p: usize) -> (u32, usize) {
    if p >= s.len() {
        return (u32::MAX, p);
    }
    let u = s[p];
    if (0xd800..0xdc00).contains(&u) && matches!(s.get(p + 1), Some(0xdc00..=0xdfff)) {
        (
            0x10000 + ((u as u32 - 0xd800) << 10) + s[p + 1] as u32 - 0xdc00,
            p + 2,
        )
    } else {
        (u as u32, p + 1)
    }
}
pub fn eval(
    rt: &mut Runtime,
    op: u8,
    memory: usize,
    lit: &[u8],
    args: &[u64],
    arrays: &[(u32, usize, bool)],
) -> Result<[u64; 2]> {
    let mut a = [0u64; 4];
    a[..args.len()].copy_from_slice(args);
    let [h, b, c, d] = a;
    let j = b as u32 as usize;
    let k = c as u32 as usize;
    let mode = match op {
        0x81 | 0x87 | 0x9b | 0xb1 | 0xb3 => 3,
        0x8b | 0x8d | 0x94 | 0xb4 | 0xb6 => 1,
        0x84 | 0x8c | 0x8e | 0x95 | 0xb5 | 0xb7 => 2,
        _ => 0,
    };
    let width = if mode == 3 { 2 } else { 1 };
    let check = |rt: &Runtime, r, write: bool| -> Result<()> {
        let t = rt.heap.type_id(r)?;
        if arrays
            .iter()
            .any(|&(ty, w, m)| ty == t && w == width && (!write || m))
        {
            Ok(())
        } else {
            Err(BAD)
        }
    };
    let v = match op {
        0x82 => save(rt, decode(lit, 2)?.into(), false)?,
        0x80 | 0x81 | 0x8b | 0x8c => {
            if mode == 3 && h & 1 != 0 {
                return Err(OOB);
            }
            let range = span(h, j.checked_mul(width).ok_or(OOB)?)?;
            if j > rt.limits.max_stack_values.saturating_mul(3) {
                return Err(LIMIT);
            }
            let data =
                mem(rt, memory)?.with_memory(|bytes| decode(bytes.get(range).ok_or(OOB)?, mode))?;
            save(rt, data.into(), false)?
        }
        0xb0 | 0xb1 | 0xb4 | 0xb5 => {
            check(rt, h, false)?;
            if j > k || k as u64 > rt.heap.array_len(h)? {
                return Err(Trap::ArrayOutOfBounds);
            }
            let mut bytes = Vec::new();
            for n in j..k {
                bytes.extend_from_slice(&rt.heap.array_get(h, n as u64)?.to_le_bytes()[..width]);
            }
            save(rt, decode(&bytes, mode)?.into(), false)?
        }
        0x89 if h == u64::MAX || b == u64::MAX => (h == b) as u64,
        _ => {
            let s = get(rt, h)?;
            match op {
                0x83 | 0x84 => encode(&s, mode)
                    .ok()
                    .filter(|v| v.len() <= i32::MAX as usize)
                    .map_or(u32::MAX as u64, |v| v.len() as u64),
                0x85 | 0x99 => s.len() as u64,
                0x86 | 0x87 | 0x8d | 0x8e | 0x9b | 0xb2 | 0xb3 | 0xb6 | 0xb7 => {
                    let slice = if op == 0x9b {
                        let p = k.min(s.len());
                        &s[p..p.saturating_add(d as usize).min(s.len())]
                    } else {
                        &s[..]
                    };
                    let bytes = encode(slice, mode)?;
                    let n = bytes.len() / width;
                    if op >= 0xb0 {
                        check(rt, b, true)?;
                        if n as u64 + c > rt.heap.array_len(b)? {
                            return Err(Trap::ArrayOutOfBounds);
                        }
                        for (i, t) in bytes.chunks_exact(width).enumerate() {
                            rt.heap.array_set(
                                b,
                                c + i as u64,
                                u16::from_le_bytes([t[0], *t.get(1).unwrap_or(&0)]) as u128,
                            )?
                        }
                    } else {
                        if mode == 3 && b & 1 != 0 {
                            return Err(OOB);
                        }
                        write_mem(rt, memory, b, &bytes)?;
                    }
                    n as u64
                }
                0x88 => save(rt, [&s[..], &get(rt, b)?[..]].concat().into(), false)?,
                0x89 => (s == get(rt, b)?) as u64,
                0x8a => char::decode_utf16(s.iter().copied()).all(|x| x.is_ok()) as u64,
                0x90 | 0x98 => h,
                0x91..=0x95 => {
                    let bytes = encode(&s, 2)?;
                    let (p, n) = if matches!(op, 0x91 | 0x93) {
                        (j, k)
                    } else {
                        (k, d as u32 as usize)
                    };
                    let start = boundary(&bytes, p);
                    if op == 0x93 {
                        let end = boundary(&bytes, n).max(start);
                        save(rt, decode(&bytes[start..end], 2)?.into(), false)?
                    } else {
                        let mut end = start.saturating_add(n).min(bytes.len());
                        while end > start && end < bytes.len() && bytes[end] & 192 == 128 {
                            end -= 1
                        }
                        if op != 0x91 {
                            let part = decode(&bytes[start..end], 2)?;
                            write_mem(rt, memory, b, &encode(&part, mode)?)?;
                            return Ok([end as u64, (end - start) as u64]);
                        }
                        end as u64
                    }
                }
                0x9a => *s.get(j).ok_or(Trap::ArrayOutOfBounds)? as u64,
                0x9c => {
                    let start = j.min(s.len());
                    save(rt, s[start..k.min(s.len()).max(start)].into(), false)?
                }
                0xa0 => save(rt, s, true)?,
                0xa1..=0xa4 => {
                    let p = rt.string_pool[index(h)?].1.as_mut().ok_or(BAD)?;
                    let mut next = *p;
                    if op == 0xa1 {
                        let (u, n) = point(&s, next);
                        *p = n;
                        u as u64
                    } else {
                        let mut count = 0;
                        while count < j {
                            if op == 0xa3 {
                                if next == 0 {
                                    break;
                                }
                                next -= 1;
                                if next > 0 && point(&s, next - 1).1 == next + 1 {
                                    next -= 1
                                }
                            } else {
                                if next >= s.len() {
                                    break;
                                }
                                next = point(&s, next).1;
                            }
                            count += 1;
                        }
                        if op == 0xa4 {
                            let slice = Arc::from(&s[*p..next]);
                            save(rt, slice, false)?
                        } else {
                            *p = next;
                            count as u64
                        }
                    }
                }
                _ => return Err(BAD),
            }
        }
    };
    Ok([v, 0])
}
