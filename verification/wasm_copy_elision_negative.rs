//! Intentionally false copy-elimination claims; the positive rule requires equal values and valid local types.
mod wasm_copy_elision;
use wasm_copy_elision::*;
use wasm_copy_elision::wasm::*;
use vstd::prelude::*;
verus! {
proof fn incorrect_stale_values_can_elide_set()
    ensures eval_steps(sample(false),sample_frame(1,2),2)==eval_steps(rewritten(sample(false),0,false),sample_frame(1,2),2),
{stale_witness(false);}
proof fn incorrect_stale_values_can_elide_tee()
    ensures eval_steps(sample(true),sample_frame(1,2),2)==eval_steps(rewritten(sample(true),0,true),sample_frame(1,2),2),
{stale_witness(true);}
proof fn incorrect_tee_discards_top()
    ensures eval_steps(rewritten(sample(true),0,true),sample_frame(7,7),2)==Transition::Next(Frame{pc:2,..sample_frame(7,7)}),
{let s=sample_frame(7,7);two_results(sample(true),s,0,1,true);assert(s.stack.push(s.locals[0]).len()>s.stack.len());}
proof fn incorrect_set_preserves_intermediate_stack()
    ensures wasm_step(sample(false),sample_frame(7,7))==wasm_step(rewritten(sample(false),0,false),sample_frame(7,7)),
{intermediate_set_stack_diff(sample(false),sample_frame(7,7),0,1);}
proof fn incorrect_missing_local_is_safe()
    ensures wasm_step(sample(false),Frame{locals:Seq::empty(),..sample_frame(7,7)})!=Transition::Invalid,
{}
} // verus!
