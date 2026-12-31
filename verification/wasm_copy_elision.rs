//! Local semantic obligation for the two adjacent instructions eliminated in fold::copies.
#[path="wasm_semantics.rs"] pub mod wasm;
use vstd::prelude::*;
use wasm::*;
verus! {
pub open spec fn nop()->Instr {Instr::ExtraControl(ExtraControlOp::Nop)}
pub open spec fn write(dst:nat,tee:bool)->Instr {
    if tee {Instr::ExtraControl(ExtraControlOp::LocalTee(dst))} else {Instr::LocalSet(dst)}
}
pub open spec fn original(f:Function,s:Frame,src:nat,dst:nat,tee:bool)->bool {
    s.pc+1<f.code.len() && f.code[s.pc as int]==Instr::LocalGet(src) &&
      f.code[(s.pc+1) as int]==write(dst,tee)
}
pub open spec fn typed(f:Function,s:Frame,src:nat,dst:nat)->bool {
    src<s.locals.len() && dst<s.locals.len() && src<f.local_types.len() && dst<f.local_types.len()
      && value_type(s.locals[src as int])==f.local_types[src as int]
      && value_type(s.locals[dst as int])==f.local_types[dst as int]
      && f.local_types[src as int]==f.local_types[dst as int]
}
pub open spec fn rewritten(f:Function,pc:nat,tee:bool)->Function
    recommends pc+1<f.code.len(),
{
    Function {code:if tee {f.code.update((pc+1) as int,nop())} else {
      f.code.update(pc as int,nop()).update((pc+1) as int,nop())},..f}
}
pub open spec fn entry_get(s:Frame,src:nat)->Frame recommends src<s.locals.len() {
    Frame{pc:s.pc+1,stack:s.stack.push(s.locals[src as int]),..s}
}
pub open spec fn final_state(s:Frame,src:nat,dst:nat,tee:bool,stores_value:bool)->Frame
    recommends src<s.locals.len(),dst<s.locals.len(),
{
    Frame{pc:s.pc+2,stack:if tee{s.stack.push(s.locals[src as int])}else{s.stack},
      locals:if stores_value{s.locals.update(dst as int,s.locals[src as int])}else{s.locals},..s}
}
// Compose exactly two successful source steps. No guest-fuel model is implied.
proof fn advance_two(f:Function,s:Frame,m:Frame,t:Frame)
    requires wasm_step(f,s)==Transition::Next(m),wasm_step(f,m)==Transition::Next(t),
    ensures eval_steps(f,s,2)==Transition::Next(t),
{
    reveal_with_fuel(eval_steps,3);
    assert(eval_steps(f,t,0)==Transition::Next(t));
    assert(eval_steps(f,m,1)==eval_steps(f,t,0));
    assert(eval_steps(f,s,2)==eval_steps(f,m,1));
}
// This holds even for two different values; equality is needed only for elimination.
pub proof fn two_results(f:Function,s:Frame,src:nat,dst:nat,tee:bool)
    requires original(f,s,src,dst,tee),typed(f,s,src,dst),
    ensures eval_steps(f,s,2)==Transition::Next(final_state(s,src,dst,tee,true)),
      eval_steps(rewritten(f,s.pc,tee),s,2)==Transition::Next(final_state(s,src,dst,tee,false)),
      wasm_step(f,s)==Transition::Next(entry_get(s,src)),
      wasm_step(rewritten(f,s.pc,tee),s)==Transition::Next(if tee {entry_get(s,src)} else {Frame{pc:s.pc+1,..s}}),
{
    let g=rewritten(f,s.pc,tee);let s1=entry_get(s,src);
    assert(wasm_step(f,s)==Transition::Next(s1));
    assert(s1.stack.last()==s.locals[src as int]);
    if tee {
        lemma_local_tee_transition(f,s1,dst);
        assert(wasm_step(g,s)==Transition::Next(s1));
        lemma_nop_transition(g,s1);
        assert(wasm_step(g,s1)==Transition::Next(final_state(s,src,dst,tee,false)));
        advance_two(g,s,s1,final_state(s,src,dst,tee,false));
    } else {
        let u=Frame{pc:s.pc+1,..s};lemma_nop_transition(g,s);lemma_nop_transition(g,u);
        assert(s1.stack.subrange(0,s.stack.len() as int) =~= s.stack);
        assert(wasm_step(g,u)==Transition::Next(final_state(s,src,dst,tee,false)));
        advance_two(g,s,u,final_state(s,src,dst,tee,false));
    }
    assert(wasm_step(f,s1)==Transition::Next(final_state(s,src,dst,tee,true)));
    advance_two(f,s,s1,final_state(s,src,dst,tee,true));
}
pub proof fn equal_copy_elimination(f:Function,s:Frame,src:nat,dst:nat,tee:bool)
    requires original(f,s,src,dst,tee),typed(f,s,src,dst),s.locals[src as int]==s.locals[dst as int],
    ensures eval_steps(f,s,2)==eval_steps(rewritten(f,s.pc,tee),s,2),
      eval_steps(f,s,2)==Transition::Next(Frame{pc:s.pc+2,stack:if tee{s.stack.push(s.locals[src as int])}else{s.stack},..s}),
      rewritten(f,s.pc,tee).code.len()==f.code.len(),
      forall|k:int| 0<=k<f.code.len() && k!=s.pc && k!=s.pc+1 ==> #[trigger] rewritten(f,s.pc,tee).code[k]==f.code[k],
{
    two_results(f,s,src,dst,tee);
    assert(s.locals.update(dst as int,s.locals[src as int]) =~= s.locals);
}
pub proof fn self_copy(f:Function,s:Frame,i:nat,tee:bool)
    requires original(f,s,i,i,tee),typed(f,s,i,i),
    ensures eval_steps(f,s,2)==eval_steps(rewritten(f,s.pc,tee),s,2),
{equal_copy_elimination(f,s,i,i,tee);}
// Both checkpoints still exist; this theorem does not claim equality of the intermediate stacks.
pub proof fn intermediate_set_stack_diff(f:Function,s:Frame,src:nat,dst:nat)
    requires original(f,s,src,dst,false),typed(f,s,src,dst),
    ensures wasm_step(f,s)!=wasm_step(rewritten(f,s.pc,false),s),
{
    two_results(f,s,src,dst,false);assert(entry_get(s,src).stack.len()==s.stack.len()+1);
}
pub open spec fn sample(tee:bool)->Function {
    Function{code:seq![Instr::LocalGet(0),write(1,tee)],local_types:seq![ValueType::I32,ValueType::I32],results:Seq::empty()}
}
pub open spec fn sample_frame(x:u32,y:u32)->Frame {
    Frame{pc:0,locals:seq![Value::I32(x),Value::I32(y)],stack:seq![Value::I64(9)],
      store:Store{memories:seq![seq![3u8,4u8]],globals:Seq::empty()}}
}
pub proof fn stale_witness(tee:bool)
    ensures eval_steps(sample(tee),sample_frame(1,2),2)!=eval_steps(rewritten(sample(tee),0,tee),sample_frame(1,2),2),
{
    let s=sample_frame(1,2);two_results(sample(tee),s,0,1,tee);
    assert(final_state(s,0,1,tee,true).locals[1]!=final_state(s,0,1,tee,false).locals[1]);
}
pub proof fn valid_witness(tee:bool)
    ensures eval_steps(sample(tee),sample_frame(7,7),2)==eval_steps(rewritten(sample(tee),0,tee),sample_frame(7,7),2),
{equal_copy_elimination(sample(tee),sample_frame(7,7),0,1,tee);}
} // verus!
