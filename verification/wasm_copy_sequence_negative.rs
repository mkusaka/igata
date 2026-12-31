//! False claims about the concrete sequence's selected effects, metadata and opcode positions.
mod wasm_copy_sequence;
use wasm_copy_sequence::*;
use wasm_copy_sequence::version::copy;
use wasm_copy_sequence::version::copy::wasm::*;
use vstd::prelude::*;
verus! {
pub open spec fn st()->Store {Store{memories:seq![seq![23u8]],globals:Seq::empty()}}
proof fn incorrect_tee_value_disappears_at_end()
    ensures eval_steps(target(),entry(1,7,st()),6)==Transition::Next(Frame{pc:6,
      locals:seq![Value::I32(1),Value::I32(1)],stack:seq![Value::I64(3)],store:st()}),
{witness(1,7,st());}
proof fn incorrect_old_destination_survives()
    ensures eval_steps(target(),entry(1,7,st()),6)==Transition::Next(Frame{pc:6,
      locals:seq![Value::I32(1),Value::I32(7)],stack:seq![Value::I64(3),Value::I32(1)],store:st()}),
{witness(1,7,st());}
proof fn incorrect_unequal_first_copy_can_disappear()
    ensures pair_code(source(),Function{code:target().code.update(0,copy::nop()).update(1,copy::nop()),..target()},
       0,metas()[0],pairs()[0],metas()[1]),
{}
proof fn incorrect_clear_boundary_can_reuse_old_alias()
    ensures pair_code(source(),Function{code:target().code.update(4,copy::nop()).update(5,copy::nop()),..target()},
       4,metas()[2],pairs()[2],metas()[3]),
{}
proof fn incorrect_stale_metadata_after_real_copy()
    ensures pair_code(source(),target(),0,metas()[0],pairs()[0],metas()[0]),
{}
proof fn incorrect_shorter_target_keeps_certificate()
    ensures pair_code(source(),Function{code:target().code.subrange(0,5),..target()},0,metas()[0],pairs()[0],metas()[1]),
{}
} // verus!
