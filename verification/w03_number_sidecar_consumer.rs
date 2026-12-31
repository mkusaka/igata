//! Untrusted input is guarded locally before calling the imported verified primitive.
extern crate igata_w03_number_proof as number;
use vstd::prelude::*;
verus! {
pub fn try_read(b:&[u8])->(r:Option<u64>)
    ensures if b@.len()<=8 { r==Some(number::value(b@)) } else { r.is_none() },
{
    if b.len()>8 {None} else {Some(number::read_checked(b))}
}
pub fn read_field(a:u8,b:u8,c:u8,d:u8)->(r:u64)
    ensures r==(a as u64 | ((b as u64)<<8u64) | ((c as u64)<<16u64) | ((d as u64)<<24u64)),
{
    let field=[a,b,c,d];let r=number::read_checked(&field);
    proof { number::four_bytes(a,b,c,d); assert(field@ =~= seq![a,b,c,d]); }
    r
}
} // verus!
