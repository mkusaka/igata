//! Shared proof module. Parent binds the independent Wasm semantics so the adapters have one model per crate.
use super::wasm::*;
use vstd::prelude::*;
verus! {
pub ghost struct Slot {pub starts:bool,pub live:bool}
pub ghost struct Block {pub code:Function,pub slots:Seq<Slot>,pub cancel:bool,pub expired:bool}
pub open spec fn charge(slots:Seq<Slot>,n:nat)->nat
    recommends n<=slots.len(), decreases n,
{if n==0{0}else{charge(slots,(n-1) as nat)+(if slots[(n-1) as int].live{1nat}else{0nat})}}
pub open spec fn original_block(b:Block)->bool {
    b.slots.len()>0 && forall|i:int| 0<=i<b.slots.len() ==> (#[trigger] b.slots[i]).starts==(i==0)
}
pub open spec fn matching(a:Block,b:Block)->bool {
    original_block(a) && original_block(b) && a.slots==b.slots && a.cancel==b.cancel && a.expired==b.expired
}
pub open spec fn all_live(b:Block)->bool {forall|i:int| 0<=i<b.slots.len() ==> #[trigger] b.slots[i].live}
pub proof fn all_slots_count(b:Block,n:nat)
    requires n<=b.slots.len(),all_live(b), ensures charge(b.slots,n)==n, decreases n,
{ if n>0 {all_slots_count(b,(n-1) as nat);assert(b.slots[(n-1) as int].live);} }
pub open spec fn metered(bs:Seq<Block>,i:nat,s:Frame,fuel:nat)->(Transition,nat)
    decreases bs.len()-i,
{
    if i>=bs.len() {(Transition::Next(s),fuel)} else {
        let b=bs[i as int];let n=b.slots.len();match checkpoint(fuel,charge(b.slots,n),b.cancel,b.expired) {
            MeterResult::Trap(k,r)=>(Transition::Trap(k,s.store),r),
            MeterResult::Ok(r)=>match eval_steps(b.code,s,n) {
                Transition::Next(next)=>metered(bs,i+1,next,r),v=>(v,r),
            }
        }
    }
}
pub open spec fn certified(a:Seq<Block>,b:Seq<Block>,frames:Seq<Frame>,i:int)->bool {
    0<=i<a.len() && i<b.len() && i+1<frames.len() && matching(a[i],b[i]) &&
    eval_steps(a[i].code,frames[i],a[i].slots.len())==Transition::Next(frames[i+1]) &&
    eval_steps(b[i].code,frames[i],b[i].slots.len())==Transition::Next(frames[i+1])
}
pub open spec fn prediction(a:Seq<Block>,i:nat,frames:Seq<Frame>,fuel:nat)->(Transition,nat)
    recommends frames.len()==a.len()+1,i<=a.len(), decreases a.len()-i,
{
    if i>=a.len(){(Transition::Next(frames[a.len() as int]),fuel)} else {
        let b=a[i as int];match checkpoint(fuel,charge(b.slots,b.slots.len()),b.cancel,b.expired){
            MeterResult::Trap(k,r)=>(Transition::Trap(k,frames[i as int].store),r),
            MeterResult::Ok(r)=>prediction(a,i+1,frames,r),
        }
    }
}
// Not just success/failure: for every entry fuel and observation trace, pre-effect store, priority and residual fuel.
pub proof fn checkpoint_trace(a:Seq<Block>,b:Seq<Block>,frames:Seq<Frame>,i:nat,fuel:nat)
    requires frames.len()==a.len()+1,a.len()==b.len(),i<=a.len(),
      forall|j:int| i<=j<a.len() ==> #[trigger] certified(a,b,frames,j),
    ensures metered(a,i,frames[i as int],fuel)==prediction(a,i,frames,fuel),
      metered(b,i,frames[i as int],fuel)==prediction(a,i,frames,fuel),
    decreases a.len()-i,
{
    if i<a.len() {
        assert(certified(a,b,frames,i as int));
        let x=a[i as int];let y=b[i as int];let n=x.slots.len();
        match checkpoint(fuel,charge(x.slots,n),x.cancel,x.expired) {
            MeterResult::Trap(k,r)=>{},MeterResult::Ok(r)=>checkpoint_trace(a,b,frames,i+1,r),
        }
    }
}
pub proof fn stop_before_effects(b:Block,s:Frame,fuel:nat)
    ensures b.cancel ==> metered(seq![b],0,s,fuel)==(Transition::Trap(TrapKind::Cancelled,s.store),fuel),
      (!b.cancel && b.expired) ==> metered(seq![b],0,s,fuel)==(Transition::Trap(TrapKind::DeadlineExceeded,s.store),fuel),
      (!b.cancel && !b.expired && fuel<charge(b.slots,b.slots.len())) ==>
       metered(seq![b],0,s,fuel)==(Transition::Trap(TrapKind::FuelExhausted,s.store),fuel),
{lemma_checkpoint_priority(fuel,charge(b.slots,b.slots.len()));}
pub open spec fn fixed2(f:Function,charge_second:bool,c:bool,d:bool)->Block {
    Block{code:f,slots:seq![Slot{starts:true,live:true},Slot{starts:false,live:charge_second}],cancel:c,expired:d}
}
pub proof fn charges2(f:Function,c:bool,d:bool)
    ensures charge(fixed2(f,true,c,d).slots,2)==2,charge(fixed2(f,false,c,d).slots,2)==1,
      original_block(fixed2(f,true,c,d)),!matching(fixed2(f,true,c,d),fixed2(f,false,c,d)),
{
    let x=fixed2(f,true,c,d); let y=fixed2(f,false,c,d);
    assert(charge(x.slots,0)==0);assert(charge(x.slots,1)==1);assert(charge(x.slots,2)==2);
    assert(charge(y.slots,0)==0);assert(charge(y.slots,1)==1);assert(charge(y.slots,2)==1);
    assert forall|i:int| 0<=i<x.slots.len() implies (#[trigger] x.slots[i]).starts==(i==0) by { if i!=0{assert(i==1);} }
    assert(x.slots[1].live!=y.slots[1].live);
}
} // verus!
