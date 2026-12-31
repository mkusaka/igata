//! Intentionally false client postcondition against the unchanged exported artifact.
extern crate igata_w03_tag_proof;
use igata_w03_tag_proof::{classify,verified_tag_width};
use vstd::prelude::*;
verus! {
fn incorrect_consumer_256_requires_two_bytes() -> (w:usize)
    ensures w==2,
{
    let w=verified_tag_width(256);
    proof { classify(256,w); }
    w
}
} // verus!
