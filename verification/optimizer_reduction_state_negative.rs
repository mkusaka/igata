//! Incorrect pure reduction state/term contracts.
mod optimizer_reduction_state;
use vstd::prelude::*;
use optimizer_reduction_state::*;
use optimizer_reduction_state::optimizer_state::*;
use optimizer_reduction_state::optimizer_state::optimizer_pending::*;
verus! {
pub open spec fn sample(top:u64)->PendingState{
    PendingState{slots:seq![9u64,5u64,8u64,0u64,0u64],height:4,locals:1,
        pending:seq![Pending{dst:2,term:slot_term(0)},Pending{dst:3,term:literal_term(top)}]}
}
pub proof fn lemma_sample(top:u64)
    ensures state_sound(sample(top)),observation(sample(top))==seq![9u64,5u64,9u64,top],
{
    let s=sample(top);lemma_slot_term_sound(0,5);lemma_literal_term_sound(top,5);
    assert(s.pending[0].dst==2&&s.pending[1].dst==3&&!s.pending[1].term.reads.contains(2));
    assert(pending_sound(s.pending,s.slots.len())&&pending_suffix_shape(s.pending,s.height));
    lemma_flush_snapshot(s.pending,s.slots);assert(observation(s) =~= seq![9u64,5u64,9u64,top]);
}
proof fn incorrect_pass_right_keeps_left_value()
    ensures observation(after_reduced_binary(sample(7),PureReduction::Pass{right:true,word:false})).last()==9u64,
{lemma_sample(7);lemma_reduced_binary_observes(sample(7),PureReduction::Pass{right:true,word:false});}
proof fn incorrect_word_pass_retains_high_bits()
    ensures observation(after_reduced_binary(sample(0x1234_5678_9abc_def0),PureReduction::Pass{right:true,word:true})).last()==0x1234_5678_9abc_def0u64,
{
    let s=sample(0x1234_5678_9abc_def0);
    lemma_sample(0x1234_5678_9abc_def0);
    lemma_reduced_binary_observes(s,PureReduction::Pass{right:true,word:true});
}
proof fn incorrect_constant_reduction_retains_read_dependencies()
    ensures reduced_term(PureReduction::Constant(0),slot_term(0),slot_term(1)).reads.contains(0),
{lemma_slot_term_sound(0,2);lemma_slot_term_sound(1,2);lemma_reduced_term_sound(PureReduction::Constant(0),slot_term(0),slot_term(1),2);}
proof fn incorrect_pass_left_drops_chosen_read_dependency()
    ensures !reduced_term(PureReduction::Pass{right:false,word:true},slot_term(0),slot_term(1)).reads.contains(0),
{lemma_slot_term_sound(0,2);lemma_slot_term_sound(1,2);lemma_reduced_term_sound(PureReduction::Pass{right:false,word:true},slot_term(0),slot_term(1),2);}
proof fn incorrect_constant_reduction_modifies_local_prefix()
    ensures observation(after_reduced_binary(sample(9),PureReduction::Constant(0)))[0]==0u64,
{lemma_sample(9);lemma_reduced_binary_observes(sample(9),PureReduction::Constant(0));}
proof fn incorrect_reduced_binary_does_not_replace_two_operands()
    ensures observation(after_reduced_binary(sample(9),PureReduction::Constant(0))).len()==4,
{lemma_sample(9);lemma_reduced_binary_observes(sample(9),PureReduction::Constant(0));}
proof fn incorrect_equivalent_reduction_observationally_differs()
    ensures observation(after_reduced_binary(sample(9),PureReduction::Constant(0)))!=observation(defer_binary(sample(9),|a:u64,b:u64|a^b)),
{lemma_sample(9);assert(9u64^9u64==0u64)by(bit_vector);lemma_reduced_binary_refines_total_operation(sample(9),PureReduction::Constant(0),|a:u64,b:u64|a^b);}
}
