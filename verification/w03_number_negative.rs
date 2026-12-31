//! Three incorrect changes to the same executable helper; no replacement for missing support.
#[path="w03_number.rs"] pub mod positive;
use positive::{value,conversion_bridge};
use vstd::prelude::*;
verus! {
    fn incorrect_nonzero_padding(bytes: &[u8]) -> (r: u64)
        requires bytes@.len()<=8,
        ensures r==value(bytes@),
 {
        let mut x = [1; 8];
        x[..bytes.len()].copy_from_slice(bytes);
        proof { conversion_bridge(x@); }
        u64::from_le_bytes(x)
    }

    fn incorrect_big_endian_result(bytes: &[u8]) -> (r: u64)
        requires bytes@.len()<=8,
        ensures r==value(bytes@),
 {
        let mut x = [0; 8];
        x[..bytes.len()].copy_from_slice(bytes);
        proof { conversion_bridge(x@); }
        u64::from_le_bytes([x[7],x[6],x[5],x[4],x[3],x[2],x[1],x[0]])
    }

    fn incorrect_full_width_not_copied(bytes: &[u8]) -> (r: u64)
        requires bytes@.len()<=8,
        ensures r==value(bytes@),
 {
        let mut x = [0; 8];
        if bytes.len() < 8 { x[..bytes.len()].copy_from_slice(bytes); }
        proof { conversion_bridge(x@); }
        u64::from_le_bytes(x)
    }

} // verus!
