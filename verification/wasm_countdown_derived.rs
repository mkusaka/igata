//! Generated proof of an induction invariant inferred from the accepted countdown WAT. No emitted guest is reconstructed.
#[path="wasm_semantics.rs"] pub mod wasm;
use wasm::*;use vstd::prelude::*;
verus! {
pub open spec fn decoded()->Function {
    Function{local_types:seq![ValueType::I32,ValueType::I32],results:seq![ValueType::I32],code:seq![
        Instr::I32Const(0u32),
        Instr::LocalSet(1),
        Instr::LocalGet(0),
        Instr::I32Eqz,
        Instr::BrIf(Label{target:14,base:0,types:Seq::empty()}),
        Instr::LocalGet(1),
        Instr::I32Const(1u32),
        Instr::I32Add,
        Instr::LocalSet(1),
        Instr::LocalGet(0),
        Instr::I32Const(1u32),
        Instr::I32Sub,
        Instr::LocalSet(0),
        Instr::Br(Label{target:2,base:0,types:Seq::empty()}),
        Instr::LocalGet(1),
        Instr::End
    ]}
}
pub open spec fn inv(initial:u32,r:u32,c:u32)->bool { 1*(r as int) + 1*(c as int)==initial as int }
pub open spec fn rank(r:u32)->nat {r as nat}
pub proof fn identified()
    ensures decoded()==countdown_function(),
{assert(decoded().code =~= countdown_function().code);}
pub proof fn iteration(initial:u32,r:u32,c:u32,store:Store)
    requires inv(initial,r,c),r>0u32,
    ensures c<0xffff_ffffu32,inv(initial,((r as int)-1) as u32,((c as int)+1) as u32),
       rank(((r as int)-1) as u32)<rank(r),
       eval_steps(decoded(),countdown_head(r,c,store),12)==Transition::Next(
         countdown_head(((r as int)-1) as u32,((c as int)+1) as u32,store)),
{identified();lemma_countdown_iteration(r,c,store);}
pub proof fn prefix(initial:u32,k:nat,store:Store)
    requires k<=initial as nat,
    ensures eval_steps(decoded(),countdown_head(initial,0u32,store),12*k)==
        Transition::Next(countdown_head(((initial as int)-k) as u32,k as u32,store)),
    decreases k,
{
    if k==0 {assert(eval_steps(decoded(),countdown_head(initial,0u32,store),0)==Transition::Next(countdown_head(initial,0u32,store)));}
    else {
        let j=(k-1) as nat;prefix(initial,j,store);let r=((initial as int)-j) as u32;let c=j as u32;
        assert(inv(initial,r,c));iteration(initial,r,c,store);
        lemma_eval_concat(decoded(),countdown_head(initial,0u32,store),12*j,12);
        assert(12*j+12==12*k);
    }
}
// A verification-only executable reference loop with generated invariant, variant and proof call; not the historical Rust dispatcher.
pub fn induction_loop(input:u32)->(result:u32)
    ensures result==input,
{
    let mut r=input;let mut c=0u32;
    let ghost store=Store{memories:Seq::empty(),globals:Seq::empty()};
    while r!=0u32
        invariant inv(input,r,c),
        decreases rank(r),
    {
        proof{iteration(input,r,c,store);}
        c+=1u32;r-=1u32;
    }
    c
}
pub proof fn finish(initial:u32,store:Store)
    ensures eval_steps(decoded(),countdown_initial(initial,store),12*(initial as nat)+7)==
        Transition::Return(seq![Value::I32(initial)],store),
{identified();lemma_countdown_transition(initial,store);}
pub proof fn distinctions(store:Store)
    ensures !inv(3u32,2u32,0u32),!(rank(2u32)>rank(3u32)),
      eval_steps(decoded(),countdown_head(3u32,0u32,store),12)==Transition::Next(countdown_head(2u32,1u32,store)),
      eval_steps(decoded(),countdown_initial(3u32,store),12*3+7)==Transition::Return(seq![Value::I32(3u32)],store),
{prefix(3u32,1,store);finish(3u32,store);}
} // verus!
