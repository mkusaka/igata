//! The upstream decoder lacks half precision, directed rounding and pause. Decode at instruction
//! boundaries and validate with equivalent stack signatures, keeping all
//! offsets (including those of user metadata) intact. Only the original
//! operations reach the Rust emitter.
use super::*;
use std::collections::BTreeMap;
pub type Sites = BTreeMap<usize, (u32, u8)>;
/// Only compiler-introduced padding is excluded from fuel and instruction indices.
pub fn padding(sites: &Sites, offset: u64) -> bool {
    !sites.is_empty() && sites.get(&(offset as usize)) == Some(&(0, 0))
}
pub fn affected(sites: &Sites, body: &FunctionBody) -> bool {
    !sites.is_empty()
        && sites
            .range(body.range().start as usize..body.range().end as usize)
            .next()
            .is_some()
}
fn pad(sites: &mut Sites, range: std::ops::Range<usize>) {
    for i in range {
        sites.insert(i, (0, 0));
    }
}

// Only skip immediates here. The validating pass checks the real frame stack.
pub(super) struct Skip(pub(super) u8);
impl FrameStack for Skip {
    fn current_frame(&self) -> Option<FrameKind> {
        Some(match self.0 {
            5 => FrameKind::If,
            7 | 0x18 | 0x19 => FrameKind::LegacyTry,
            _ => FrameKind::Block,
        })
    }
}
macro_rules! skip_ops {
    ($( @$prop:ident $op:ident $({$($arg:ident:$ty:ty),*})? => $visit:ident ($($ann:tt)*))*)=>{
        $(fn $visit(&mut self $($(,_:$ty)*)?){})*
    }
}
impl<'a> VisitOperator<'a> for Skip {
    type Output = ();
    fn simd_visitor(&mut self) -> Option<&mut dyn VisitSimdOperator<'a, Output = ()>> {
        Some(self)
    }
    wasmparser::for_each_visit_operator!(skip_ops);
}
impl<'a> VisitSimdOperator<'a> for Skip {
    wasmparser::for_each_visit_simd_operator!(skip_ops);
}

pub fn decode(bytes: &mut [u8]) -> Res<Sites> {
    let (sites, patches) = scan(bytes)?;
    for (pos, p) in patches {
        bytes[pos..pos + p.len()].copy_from_slice(&p);
    }
    Ok(sites)
}

type Patches = Vec<(usize, Vec<u8>)>;
pub(super) fn scan(bytes: &[u8]) -> Res<(Sites, Patches)> {
    let mut sites = Sites::new();
    let mut parser = Parser::new(0);
    parser.set_features(WasmFeatures::all());
    let mut patches = Vec::new();
    for part in parser.parse_all(bytes) {
        let Payload::CodeSectionEntry(body) = part? else {
            continue;
        };
        if !body.as_bytes().windows(2).any(
            |v| matches!(v,[0xfe,4|0x84]|[0xfd,0xa0..=0xa2|0xb0..=0xcf]|[0xfc,0x30|0x31|0x80..=0xbb]),
        ) {
            continue;
        }
        let mut r = body.get_operators_reader()?.get_binary_reader();
        while !r.eof() {
            let pos = r.original_position() as usize;
            let tag = bytes[pos];
            if matches!(tag, 0xfc..=0xfe) {
                let mut p = r.clone();
                p.read_u8()?;
                let op = p.read_var_u32()?;
                if tag == 0xfc && (128..188).contains(&op) {
                    let k = ((op - 128) % 20) as u8;
                    let mut patch = vec![1; p.original_position() as usize - pos];
                    patch[0] = match k {
                        0..=4 => 0x91 + k,
                        5..=9 => 0x9f + k - 5,
                        _ => 0xb2 + k - 10,
                    };
                    pad(&mut sites, pos + 1..p.original_position() as usize);
                    sites.insert(pos, (op, 0));
                    patches.push((pos, patch));
                    r = p;
                    continue;
                }
                if tag == 0xfe && op == 4 {
                    // Preserve byte offsets for the spin hint, including padded LEBs.
                    sites.insert(pos, (op, 0));
                    pad(&mut sites, pos + 1..p.original_position() as usize);
                    patches.push((pos, vec![1; p.original_position() as usize - pos]));
                    r = p;
                    continue;
                }
                if tag == 0xfd && matches!(op,0x120..=0x122|0x130..=0x14f) {
                    let replacement = match op {
                        0x120 => 19,
                        0x121 => 31,
                        0x122 => 32,
                        0x137..=0x144 => 0x4e,
                        0x14e | 0x14f => 0x52,
                        _ => 0x4d,
                    };
                    let end = p.original_position() as usize;
                    let mut patch = vec![0x80; end - pos - 1];
                    patch[0] |= replacement;
                    *patch.last_mut().unwrap() = 0;
                    let lane = if matches!(op, 0x121 | 0x122) {
                        let n = p.read_u8()?;
                        if n >= 8 {
                            return Err("invalid binary16 lane".into());
                        }
                        patch.push(0);
                        n
                    } else {
                        0
                    };
                    sites.insert(pos, (op, lane));
                    patches.push((pos + 1, patch));
                    r = p;
                    continue;
                }
                if tag == 0xfc && matches!(op, 0x30 | 0x31) {
                    let flags = p.read_var_u32()?;
                    if flags & 15 > 1 || flags & !0x6f != 0 {
                        return Err("invalid binary16 memory alignment".into());
                    }
                    let rest = p.original_position() as usize;
                    let mut patch = vec![if op == 0x30 { 0x2a } else { 0x38 }, flags as u8];
                    if flags & 96 != 0 {
                        p.read_var_u32()?;
                    }
                    p.read_var_u64()?;
                    let end = p.original_position() as usize;
                    patch.extend(&bytes[rest..end]);
                    pad(&mut sites, pos + patch.len()..end);
                    patch.resize(end - pos, 1);
                    sites.insert(pos, (op, 0));
                    patches.push((pos, patch));
                    r = p;
                    continue;
                }
            }
            r.visit_operator(&mut Skip(tag))?;
        }
    }
    Ok((sites, patches))
}

pub fn emit(out: &mut String, op: u32, lane: u8, h: usize) -> Res<()> {
    let arity = match op {
        0x122 | 0x137..=0x144 => 2,
        0x14e | 0x14f => 3,
        _ => 1,
    };
    let dst = h.checked_sub(arity).ok_or("invalid half operands")?;
    let src = |i| {
        if i < arity {
            format!("combine(x[{0}],hi[{0}])", dst + i)
        } else {
            "0".to_string()
        }
    };
    writeln!(
        out,
        "{{let v=half::eval({op},{lane},{},{},{})?;x[{dst}]=v as u64;hi[{dst}]=(v>>64) as u64;}}",
        src(0),
        src(1),
        src(2)
    )?;
    Ok(())
}
