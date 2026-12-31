//! Three one-token changes in the actual function body, with the same width contract.
//! The three mutant functions have distinct names only to run them in one crate.
#[path = "w03_discriminant.rs"]
pub mod positive;
use positive::variant_count_width;
use vstd::prelude::*;
verus! {
fn incorrect_shrink_at_256(n: usize) -> (w: usize)
    ensures variant_count_width(n,w),
 {
    if n < 256 {
        1
    } else if n <= 65536 {
        2
    } else {
        4
    }
}

fn incorrect_shrink_at_65536(n: usize) -> (w: usize)
    ensures variant_count_width(n,w),
 {
    if n <= 256 {
        1
    } else if n < 65536 {
        2
    } else {
        4
    }
}

fn incorrect_widest_tag(n: usize) -> (w: usize)
    ensures variant_count_width(n,w),
 {
    if n <= 256 {
        1
    } else if n <= 65536 {
        2
    } else {
        2
    }
}
} // verus!
