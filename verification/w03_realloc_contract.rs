//! Generated from a checked WAT slice and two emitted slot assignments. Do not hand-edit.
#[path="w03_realloc_slots.rs"] pub mod reference;
use vstd::prelude::*;
use reference::wasm::{Value,Store,Transition,eval_steps};
verus! {
pub open spec fn contract(before:Seq<u64>,after:Seq<u64>)->bool {
    before.len()>=6 && after==before.update(4,(reference::wasm::i32_and(reference::wasm::i32_add(before[5] as u32,reference::wasm::i32_sub(before[2] as u32,1u32)),reference::wasm::i32_sub(0u32,before[2] as u32))) as u64).update(5,(reference::wasm::i32_add(reference::wasm::i32_and(reference::wasm::i32_add(before[5] as u32,reference::wasm::i32_sub(before[2] as u32,1u32)),reference::wasm::i32_sub(0u32,before[2] as u32)),before[3] as u32)) as u64)
}
pub fn run(x:&mut [u64])
    requires old(x)@.len()>=6,
    ensures contract(old(x)@,final(x)@),
{
    proof {
       reference::arithmetic(x[5] as u32,x[2] as u32,x[3] as u32);
       reference::mask32((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1)),0u32.wrapping_sub(x[2] as u32));
    }
// BEGIN EXACT EMISSION
x[4]=(((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1u64 as u32) as u64 as u32) as u64&(0u64 as u32).wrapping_sub(x[2] as u32) as u64) as u32) as u64;
x[5]=(x[4] as u32).wrapping_add(x[3] as u32) as u64;
// END EXACT EMISSION
}
pub proof fn source(before:Seq<u64>,after:Seq<u64>,loc:Seq<Value>,store:Store)
    requires contract(before,after),loc.len()==5,loc[2]==Value::I32(before[2] as u32),loc[3]==Value::I32(before[3] as u32),
    ensures eval_steps(reference::program(),reference::entry(loc,store,before[5] as u32),11)==
      Transition::Next(reference::exit(loc,store,after[4] as u32,after[5] as u32)),
      after.len()==before.len(),forall|k:int| 0<=k<before.len() && k!=4 && k!=5 ==> #[trigger] after[k]==before[k],
{
    reference::translation(before,after,loc,store);
}
} // verus!
