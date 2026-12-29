//! Opt-in WebAssembly JavaScript string builtins. Store UTF-16 code units
//! so unpaired surrogates survive substring, concatenation and array copies.
use super::{Host, STRING_ARRAYS, Trap, gc::Heap};
use std::{collections::BTreeMap, sync::Arc};

const JS: &str = "wasm:js-string";
const ENCODER: &str = "wasm:text-encoder";
const DECODER: &str = "wasm:text-decoder";
const NULL: u64 = u64::MAX;
// Separate string handles from i31, GC object and function references.
const TAG: u64 = 3 << 62;

pub(crate) fn builtin(module: &str) -> bool {
    matches!(module, JS | ENCODER | DECODER)
}

/// A per-instance string arena. Clones retain existing immutable strings
/// but intern new strings independently. The quota counts UTF-16 units
/// plus one unit per distinct string, including the empty string.
#[derive(Clone)]
pub struct StringHost<H = ()> {
    pub inner: H,
    strings: Vec<Arc<[u16]>>,
    interned: BTreeMap<Arc<[u16]>, u64>,
    remaining: usize,
}

impl Default for StringHost<()> {
    fn default() -> Self {
        Self::new((), 1 << 20)
    }
}

impl<H> StringHost<H> {
    pub fn new(inner: H, max_units: usize) -> Self {
        Self {
            inner,
            strings: vec![],
            interned: BTreeMap::new(),
            remaining: max_units,
        }
    }

    pub fn insert(&mut self, s: &str) -> Result<u64, Trap> {
        self.insert_utf16(&s.encode_utf16().collect::<Vec<_>>())
    }

    pub fn insert_utf16(&mut self, units: &[u16]) -> Result<u64, Trap> {
        if let Some(&handle) = self.interned.get(units) {
            return Ok(handle);
        }
        if units.len() >= self.remaining || units.len() > u32::MAX as usize {
            return Err(Trap::ResourceLimitExceeded);
        }
        self.strings
            .try_reserve(1)
            .map_err(|_| Trap::ResourceLimitExceeded)?;
        self.remaining -= units.len() + 1;
        let handle = TAG | self.strings.len() as u64;
        let data: Arc<[u16]> = units.into();
        self.interned.insert(data.clone(), handle);
        self.strings.push(data);
        Ok(handle)
    }

    pub fn get(&self, handle: u64) -> Result<&[u16], Trap> {
        if handle == NULL {
            return Err(Trap::NullReference);
        }
        let i = usize::try_from(handle ^ TAG).map_err(|_| Trap::InvalidReference)?;
        self.strings
            .get(i)
            .map(AsRef::as_ref)
            .ok_or(Trap::InvalidReference)
    }

    fn text(&self, handle: u64) -> Result<String, Trap> {
        Ok(String::from_utf16_lossy(self.get(handle)?))
    }

    fn scalar(&mut self, module: &str, name: &str, args: &[u64]) -> Result<u64, Trap> {
        let index = |i: u64| i as u32 as usize;
        match (module, name, args) {
            (JS, "test", &[s]) => Ok(self.get(s).is_ok() as u64),
            (JS, "cast", &[s]) => self.get(s).map(|_| s),
            (JS, "fromCharCode", &[ch]) => self.insert_utf16(&[ch as u16]),
            (JS, "fromCodePoint", &[cp]) => match cp as u32 {
                c @ 0..=0xffff => self.insert_utf16(&[c as u16]),
                c @ 0x10000..=0x10ffff => {
                    let c = c - 0x10000;
                    self.insert_utf16(&[0xd800 + (c >> 10) as u16, 0xdc00 + (c & 1023) as u16])
                }
                _ => Err(Trap::InvalidArguments),
            },
            (JS, "charCodeAt" | "codePointAt", &[s, i]) => {
                let units = self.get(s)?;
                let pos = index(i);
                let &first = units.get(pos).ok_or(Trap::ArrayOutOfBounds)?;
                if name == "codePointAt"
                    && (0xd800..=0xdbff).contains(&first)
                    && let Some(&second @ 0xdc00..=0xdfff) = units.get(pos + 1)
                {
                    return Ok(0x10000
                        + (u64::from(first - 0xd800) << 10)
                        + u64::from(second - 0xdc00));
                }
                Ok(first.into())
            }
            (JS, "length", &[s]) => Ok(self.get(s)?.len() as u64),
            (JS, "concat", &[a, b]) => {
                let (a, b) = (self.get(a)?, self.get(b)?);
                let mut joined = Vec::new();
                joined
                    .try_reserve(
                        a.len()
                            .checked_add(b.len())
                            .ok_or(Trap::ResourceLimitExceeded)?,
                    )
                    .map_err(|_| Trap::ResourceLimitExceeded)?;
                joined.extend_from_slice(a);
                joined.extend_from_slice(b);
                self.insert_utf16(&joined)
            }
            (JS, "substring", &[s, start, end]) => {
                let text = self.get(s)?;
                let units = text
                    .get(index(start)..index(end).min(text.len()))
                    .unwrap_or_default()
                    .to_vec();
                self.insert_utf16(&units)
            }
            (JS, "equals", &[a, b]) => {
                if a != NULL {
                    self.get(a)?;
                }
                if b != NULL {
                    self.get(b)?;
                }
                Ok(u64::from(a == b))
            }
            (JS, "compare", &[a, b]) => Ok(self.get(a)?.cmp(self.get(b)?) as i32 as u32 as u64),
            (ENCODER, "measureStringAsUTF8", &[s]) => {
                let n = char::decode_utf16(self.get(s)?.iter().copied())
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER).len_utf8() as u64)
                    .sum::<u64>();
                if n > u64::from(u32::MAX) {
                    return Err(Trap::ResourceLimitExceeded);
                }
                Ok(n)
            }
            _ => Err(Trap::InvalidArguments),
        }
    }

    fn builtin_call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        heap: &mut Heap,
    ) -> Result<u64, Trap> {
        match (module, name, args) {
            (JS, "fromCharCodeArray", &[a, start, end]) => {
                let range = span(heap, a, 16, start, end)?;
                let units = range
                    .map(|i| heap.array_get(a, i).map(|v| v as u16))
                    .collect::<Result<Vec<_>, _>>()?;
                self.insert_utf16(&units)
            }
            (JS, "intoCharCodeArray", &[s, a, start]) => {
                let units = self.get(s)?;
                copy(heap, a, 16, start, units.iter().copied())
            }
            (ENCODER, "encodeStringIntoUTF8Array", &[s, a, start]) => {
                let bytes = self.text(s)?;
                copy(heap, a, 8, start, bytes.bytes())
            }
            (ENCODER, "encodeStringToUTF8Array", &[s]) => {
                let bytes = self.text(s)?;
                let a = heap.array_new(array_type(8)?, 0, bytes.len() as u64)?;
                copy(heap, a, 8, 0, bytes.bytes())?;
                Ok(a)
            }
            (DECODER, "decodeStringFromUTF8Array", &[a, start, end]) => {
                let range = span(heap, a, 8, start, end)?;
                let bytes = range
                    .map(|i| heap.array_get(a, i).map(|v| v as u8))
                    .collect::<Result<Vec<_>, _>>()?;
                // TextDecoder defaults to replacement mode and consumes one BOM.
                let data = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
                self.insert(&String::from_utf8_lossy(data))
            }
            _ => self.scalar(module, name, args),
        }
    }
}

fn array_type(bits: u8) -> Result<u32, Trap> {
    STRING_ARRAYS
        .iter()
        .find(|x| x.3 == bits)
        .map(|x| x.2)
        .ok_or(Trap::InvalidArguments)
}

fn span(heap: &Heap, a: u64, bits: u8, start: u64, end: u64) -> Result<std::ops::Range<u64>, Trap> {
    if heap.type_id(a)? != array_type(bits)? {
        return Err(Trap::InvalidReference);
    }
    let start = u64::from(start as u32);
    let end = u64::from(end as u32);
    if start > end || end > heap.array_len(a)? {
        return Err(Trap::ArrayOutOfBounds);
    }
    Ok(start..end)
}

fn copy<T: Into<u128>>(
    heap: &mut Heap,
    a: u64,
    bits: u8,
    start: u64,
    values: impl ExactSizeIterator<Item = T>,
) -> Result<u64, Trap> {
    let len = values.len() as u64;
    let end = u64::from(start as u32)
        .checked_add(len)
        .filter(|&n| n <= u64::from(u32::MAX))
        .ok_or(Trap::ArrayOutOfBounds)?;
    let range = span(heap, a, bits, start, end)?;
    for (i, v) in range.zip(values) {
        heap.array_set(a, i, v.into())?;
    }
    Ok(len)
}

fn signature(module: &str, name: &str, params: &[&str], results: &[&str]) -> bool {
    let array = |s: &str, bits, nullable| {
        STRING_ARRAYS
            .iter()
            .any(|&(a, b, _, width)| width == bits && s == if nullable { a } else { b })
    };
    const REF: &str = "externref";
    const STRING: &str = "(ref extern)";
    match (module, name, params, results) {
        (JS, "cast", [REF], [STRING])
        | (JS, "test" | "length", [REF], ["i32"])
        | (JS, "fromCharCode" | "fromCodePoint", ["i32"], [STRING])
        | (JS, "charCodeAt" | "codePointAt", [REF, "i32"], ["i32"])
        | (JS, "concat", [REF, REF], [STRING])
        | (JS, "substring", [REF, "i32", "i32"], [STRING])
        | (JS, "equals" | "compare", [REF, REF], ["i32"])
        | (ENCODER, "measureStringAsUTF8", [REF], ["i32"]) => true,
        (JS, "fromCharCodeArray", [a, "i32", "i32"], [STRING])
        | (JS, "intoCharCodeArray", [REF, a, "i32"], ["i32"]) => array(a, 16, true),
        (DECODER, "decodeStringFromUTF8Array", [a, "i32", "i32"], [STRING])
        | (ENCODER, "encodeStringIntoUTF8Array", [REF, a, "i32"], ["i32"]) => array(a, 8, true),
        (ENCODER, "encodeStringToUTF8Array", [REF], [a]) => array(a, 8, false),
        _ => false,
    }
}

impl<H: Host> Host for StringHost<H> {
    fn validate_import(&self, m: &str, n: &str, p: &[&str], r: &[&str]) -> Result<(), Trap> {
        if !builtin(m) {
            return self.inner.validate_import(m, n, p, r);
        }
        if signature(m, n, p, r) {
            Ok(())
        } else {
            Err(Trap::InvalidArguments)
        }
    }
    fn string_constant(&mut self, value: &str) -> Result<u64, Trap> {
        self.insert(value)
    }
    fn global(&mut self, module: &str, name: &str) -> Result<u64, Trap> {
        self.inner.global(module, name)
    }
    fn global128(&mut self, module: &str, name: &str) -> Result<u128, Trap> {
        self.inner.global128(module, name)
    }
    fn call128(&mut self, m: &str, n: &str, a: &[u128], b: &mut [u8]) -> Result<Vec<u128>, Trap> {
        self.inner.call128(m, n, a, b)
    }
    fn call_gc(
        &mut self,
        m: &str,
        n: &str,
        args: &[u64],
        heap: &mut Heap,
    ) -> Option<Result<Vec<u64>, Trap>> {
        if builtin(m) {
            Some(self.builtin_call(m, n, args, heap).map(|v| vec![v]))
        } else {
            self.inner.call_gc(m, n, args, heap)
        }
    }
    fn call(&mut self, m: &str, n: &str, args: &[u64], mem: &mut [u8]) -> Result<Vec<u64>, Trap> {
        if builtin(m) {
            self.scalar(m, n, args).map(|v| vec![v])
        } else {
            self.inner.call(m, n, args, mem)
        }
    }
}
