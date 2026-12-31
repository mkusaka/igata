//! Deliberately incorrect projected optimizer state transformations.
mod optimizer_state;
use vstd::prelude::*;
use optimizer_state::*;
use optimizer_state::optimizer_pending::*;

verus! {
pub open spec fn sample(top:u64)->PendingState {
    PendingState{slots:seq![9u64,5u64,8u64,0u64,0u64],height:4,locals:1,
        pending:seq![Pending{dst:2,term:slot_term(0)},Pending{dst:3,term:literal_term(top)}]}
}
pub proof fn lemma_sample(top:u64)
    ensures state_sound(sample(top)),observation(sample(top))==seq![9u64,5u64,9u64,top],
{
    let s=sample(top);
    lemma_slot_term_sound(0,5);lemma_literal_term_sound(top,5);
    assert(s.pending[0].dst==2&&s.pending[1].dst==3);
    assert(!s.pending[1].term.reads.contains(2));
    assert(pending_sound(s.pending,s.slots.len()));
    assert(pending_suffix_shape(s.pending,s.height));
    lemma_flush_snapshot(s.pending,s.slots);
    assert(observation(s) =~= seq![9u64,5u64,9u64,top]);
}
proof fn incorrect_pop_preserves_stack_height()
    ensures observation(after_pop(sample(7))).len()==4,
{lemma_sample(7);lemma_state_pop(sample(7));}
proof fn incorrect_take_reads_stale_materialized_top()
    ensures (pop_term(sample(7)).evaluate)(sample(7).slots)==0u64,
{lemma_sample(7);lemma_state_pop(sample(7));}
proof fn incorrect_unary_forgets_new_value()
    ensures observation(defer_unary(sample(7),|a:u64|if a==7{18u64}else{0u64})).last()==7u64,
{lemma_sample(7);lemma_defer_unary(sample(7),|a:u64|if a==7{18u64}else{0u64});}
proof fn incorrect_binary_reverses_operand_order()
    ensures observation(defer_binary(sample(7),|a:u64,b:u64|if a==9&&b==7{123u64}else{0u64})).last()==0u64,
{lemma_sample(7);lemma_defer_binary(sample(7),|a:u64,b:u64|if a==9&&b==7{123u64}else{0u64});}
proof fn incorrect_select_tests_high_bits_of_i32()
    ensures observation(defer_select(sample(0x1_0000_0000))).last()==5u64,
{lemma_sample(0x1_0000_0000);lemma_defer_select(sample(0x1_0000_0000));}
proof fn incorrect_local_write_retroactively_changes_alias()
    ensures observation(defer_local_write(sample(7),0,false))[2]==7u64,
{lemma_sample(7);lemma_defer_local_write(sample(7),0,false);}
proof fn incorrect_local_tee_uses_old_value()
    ensures observation(defer_local_write(sample(7),0,true)).last()==9u64,
{lemma_sample(7);lemma_defer_local_write(sample(7),0,true);}
proof fn incorrect_materialization_discards_pending_observation()
    ensures observation(materialize(sample(7)))==sample(7).slots.subrange(0,4),
{lemma_sample(7);lemma_materialize_state(sample(7));}
}
