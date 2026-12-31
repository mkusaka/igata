//! Incorrect closed forms, all tested on finite symbolic store shapes; no 4GiB allocation occurs.
#[path="wasm_contiguous_fill_wrap.rs"] mod closed;
use closed::*;use closed::linear::*;use closed::linear::wasm::*;use vstd::prelude::*;
verus! {
proof fn incorrect_wrap_traps_after_last_address()
    ensures written(full(),0xffffffffu32,2)==1,
{examples();}
proof fn incorrect_wrap_omits_address_zero()
    ensures bytes_after(full(),0xffffffffu32,2,0x1234).memories[0][0]==9u8,
{examples();}
proof fn incorrect_wrap_overwrites_neighbor()
    ensures bytes_after(full(),0xffffffffu32,2,0x1234).memories[0][1]==0x34u8,
{examples();}
proof fn incorrect_zero_count_zero_iterations()
    ensures written(full(),3,0)==0,
{examples();}
proof fn incorrect_outside_start_succeeds()
    ensures outcome(sample(),100,0,4)==Transition::Return(seq![Value::I32(100)],sample()),
{examples();}
} // verus!
