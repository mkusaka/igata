//! Intentionally false conditions on caller layout. No arbitrary native guest is executed.
mod w03_number_callers;
use w03_number_callers::*;
use vstd::prelude::*;
verus! {
proof fn incorrect_unsized_tail_always_safe()
    ensures valid(Seq::new(17,|i:int| 0u8),8,9),
{}
proof fn incorrect_valid_word_makes_short_prefix_safe()
    ensures valid(Seq::new(3,|i:int| 0u8),0,4),
{}
proof fn incorrect_small_tag_has_four_byte_width()
    ensures f7::variant_count_width(256,4),
{}
proof fn incorrect_scalar_layout_accepts_wide_copy()
    ensures scalar(16),
{}
} // verus!
