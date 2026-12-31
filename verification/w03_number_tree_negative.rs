//! Intentionally false canonical-layout claims on concrete, well-defined integer inputs.
mod w03_number_tree;
use w03_number_tree::*;
use vstd::prelude::*;
verus! {
proof fn incorrect_product_can_skip_alignment()
    ensures pad(1,4,1),
{}
proof fn incorrect_waste_full_alignment_unit()
    ensures pad(8,8,16),
{}
proof fn incorrect_sum_tag_width_for_257()
    ensures tag_bytes(257)==1,
{}
proof fn incorrect_complete_descriptor_is_a_numeric_scalar()
    ensures site(Node{kind:Kind::Pair,size:16,al:8},8,Read::Scalar,0,16),
{}
proof fn incorrect_tail_starts_at_zero()
    ensures site(Node{kind:Kind::Pair,size:8,al:4},4,Read::Tail,0,4),
{}
proof fn incorrect_selected_arm_starts_on_tag()
    ensures edge(example(),2,1,1,0),
{ example_path(); }
proof fn incorrect_second_product_field_skips_padding()
    ensures edge(example(),3,1,2,1),
{ example_path(); }
} // verus!
