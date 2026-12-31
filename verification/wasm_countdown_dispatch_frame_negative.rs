#[path="wasm_countdown_dispatch_frame.rs"] mod verified;
use verified::*;use vstd::prelude::*;
verus! {
pub fn incorrect_early_fuel(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64])
    requires old(x)@==seq![2u64,99u64,17u64,48u64],old(rt).limits.fuel==8u64,
    ensures final(rt).limits.fuel==4u64,
{let _=verify_countdown(rt,x,hi,0);}
pub fn incorrect_early_high_half(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64])
    requires old(x)@==seq![4294967297u64,9u64,17u64,8u64],old(rt).limits.fuel==4u64,
    ensures final(x)@[0]==1u64,
{let _=verify_countdown(rt,x,hi,0);}
pub fn incorrect_exit_slot(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64])
    requires old(x)@==seq![0u64,9u64,17u64,8u64],old(rt).limits.fuel==7u64,
    ensures final(x)@[2]==0u64,
{let _=verify_countdown(rt,x,hi,0);}
} // verus!
