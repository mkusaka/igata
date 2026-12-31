//! Consumes only the exported proof artifacts; no producer source module.
extern crate igata_w03_tag_proof;
use igata_w03_tag_proof::{classify,verified_tag_width};
use vstd::prelude::*;

verus! {
pub fn downstream_width(n:usize) -> (w:usize)
    ensures w==(if n<=256 {1usize} else if n<=65536 {2usize} else {4usize}),
{
    let w=verified_tag_width(n);
    proof { classify(n,w); }
    w
}
pub fn boundary_pair() -> (v:(usize,usize))
    ensures v==(1usize,4usize),
{
    (downstream_width(256),downstream_width(65537))
}
} // verus!
