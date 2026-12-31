//! False checkpoint equivalences. The unchanged positive wrapper proves concrete distinguishing observations.
#[path="wasm_store_window_meter.rs"] mod windows;
use windows::wasm::*;use windows::meter::*;use windows::*;use vstd::prelude::*;
verus! {
proof fn incorrect_discount_noop()
    ensures metered(seq![fixed2(quiet(),true,false,false)],0,window::start(),1)==
        metered(seq![fixed2(quiet(),false,false,false)],0,window::start(),1),
{wrong_examples();}
proof fn incorrect_charge_all_up_front()
    ensures metered(seq![fixed2(quiet(),true,false,false),fixed2(quiet(),true,false,false)],0,window::start(),2)==
        (Transition::Trap(TrapKind::FuelExhausted,window::start().store),2nat),
{wrong_examples();}
proof fn incorrect_delay_interrupt()
    ensures metered(seq![fixed2(quiet(),true,true,false),fixed2(quiet(),true,false,false)],0,window::start(),6)==
        metered(seq![fixed2(quiet(),true,false,false),fixed2(quiet(),true,true,false)],0,window::start(),6),
{wrong_examples();}
proof fn incorrect_mutate_global_before_cancel()
    ensures metered(seq![fixed2(global_fn(),true,true,true)],0,global_frame(),4)==
        (Transition::Trap(TrapKind::Cancelled,advanced(global_frame()).store),4nat),
{wrong_examples();}
proof fn incorrect_deadline_before_cancel()
    ensures metered(seq![fixed2(global_fn(),true,true,true)],0,global_frame(),0)==
        (Transition::Trap(TrapKind::DeadlineExceeded,global_frame().store),0nat),
{stop_before_effects(fixed2(global_fn(),true,true,true),global_frame(),0);}
} // verus!
