//! Intentionally missing slice guard and a wrong byte order, same imported provider.
extern crate igata_w03_number_proof as number;
use vstd::prelude::*;
verus! {
fn incorrect_unguarded_length(b:&[u8])->u64 {
    number::read_checked(b)
}
fn incorrect_two_byte_order()->(r:u64)
    ensures r==258,
{
    let field=[1u8,2u8];number::read_checked(&field)
}
} // verus!
