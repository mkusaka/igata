//! Each false client targets one property of the inferred recurrence or its interpretation.
#[path="wasm_countdown_derived.rs"] mod generated;
use generated::*;use generated::wasm::*;use vstd::prelude::*;
verus! {
proof fn incorrect_invariant_ignores_increment(store:Store)
    ensures inv(3u32,2u32,0u32),
{distinctions(store);}
proof fn incorrect_rank_increases(store:Store)
    ensures rank(2u32)>rank(3u32),
{distinctions(store);}
proof fn incorrect_one_step_count(store:Store)
    ensures eval_steps(decoded(),countdown_head(3u32,0u32,store),12)==Transition::Next(countdown_head(2u32,0u32,store)),
{distinctions(store);assert(countdown_head(2u32,0u32,store).locals[1]!=countdown_head(2u32,1u32,store).locals[1]);}
proof fn incorrect_exit_result(store:Store)
    ensures eval_steps(decoded(),countdown_initial(3u32,store),43)==Transition::Return(seq![Value::I32(0u32)],store),
{distinctions(store);assert(seq![Value::I32(3u32)][0]!=seq![Value::I32(0u32)][0]);}
} // verus!
