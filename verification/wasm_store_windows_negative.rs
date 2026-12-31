//! All six clients intentionally assert the opposite of concrete semantic observations.
#[path="wasm_store_windows.rs"] mod window;
use window::*;use window::copy;use copy::wasm::*;use vstd::prelude::*;
verus! {
proof fn incorrect_get_index()
    ensures steps(copy::write(0,false),Instr::LocalGet(1))==steps(copy::write(0,true),copy::nop()),
{witness();}
proof fn incorrect_set_to_nop()
    ensures steps(copy::write(0,false),copy::write(0,false))==steps(copy::nop(),copy::write(0,false)),
{witness();}
proof fn incorrect_tee_to_drop()
    ensures steps(copy::write(0,true),copy::write(0,false))==steps(Instr::Drop,copy::write(0,false)),
{witness();}
proof fn incorrect_other_destination_overwrites()
    ensures steps(copy::write(0,false),copy::write(1,false))==steps(Instr::Drop,copy::write(1,false)),
{witness();}
proof fn incorrect_side_entry_allowed()
    ensures wasm_step(fixture(copy::write(0,false),Instr::LocalGet(0)),Frame{pc:1,..start()})==
        wasm_step(fixture(copy::write(0,true),copy::nop()),Frame{pc:1,..start()}),
{witness();}
proof fn incorrect_intermediate_observation()
    ensures wasm_step(fixture(copy::write(0,false),copy::write(0,false)),start())==
        wasm_step(fixture(Instr::Drop,copy::write(0,false)),start()),
{witness();}
} // verus!
