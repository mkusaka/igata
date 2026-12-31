//! Actual structural adapters for local-store windows; every block's endpoint certificate is discharged.
#[path="wasm_store_windows.rs"] pub mod window;
pub use window::copy::wasm;
#[path="wasm_meter_schedule.rs"] pub mod meter;
use wasm::*;use meter::*;use vstd::prelude::*;
verus! {
pub ghost enum Rule { Fuse(nat), Dead(nat,bool,bool) }
pub open spec fn structural(a:Block,b:Block,s:Frame,t:Frame,r:Rule)->bool {
    matching(a,b) && a.slots.len()==2 && all_live(a) && match r {
        Rule::Fuse(j)=>window::ready(a.code,s,j) && window::pair(a.code,s.pc,window::copy::write(j,false),Instr::LocalGet(j))
          && b.code==window::fuse(a.code,s.pc,j)
          && t==Frame{pc:s.pc+2,locals:s.locals.update(j as int,s.stack.last()),..s},
        Rule::Dead(j,u,v)=>window::ready(a.code,s,j) && window::pair(a.code,s.pc,window::copy::write(j,u),window::copy::write(j,v))
          && window::ready(a.code,window::mid(s,j,u,false),j) && b.code==window::erase(a.code,s.pc,j,u,v)
          && t==window::mid(window::mid(s,j,u,false),j,v,true),
    }
}
pub proof fn relation(a:Block,b:Block,s:Frame,t:Frame,r:Rule)
    requires structural(a,b,s,t,r),
    ensures eval_steps(a.code,s,2)==Transition::Next(t),eval_steps(b.code,s,2)==Transition::Next(t),
      charge(a.slots,2)==2 && charge(b.slots,2)==2,
{
    all_slots_count(a,2);match r{Rule::Fuse(j)=>window::fusion(a.code,s,j),Rule::Dead(j,u,v)=>window::dead(a.code,s,j,u,v),}
}
pub open spec fn row(a:Seq<Block>,b:Seq<Block>,frames:Seq<Frame>,rules:Seq<Rule>,i:int)->bool {
    0<=i<a.len() && i<b.len() && i<rules.len() && i+1<frames.len() &&
    structural(a[i],b[i],frames[i],frames[i+1],rules[i])
}
pub proof fn trace(a:Seq<Block>,b:Seq<Block>,frames:Seq<Frame>,rules:Seq<Rule>,fuel:nat)
    requires a.len()==b.len(),a.len()==rules.len(),frames.len()==a.len()+1,
      forall|i:int| 0<=i<a.len() ==> #[trigger] row(a,b,frames,rules,i),
    ensures metered(a,0,frames[0],fuel)==prediction(a,0,frames,fuel),
      metered(b,0,frames[0],fuel)==prediction(a,0,frames,fuel),
{
    assert forall|i:int| 0<=i<a.len() implies #[trigger] certified(a,b,frames,i) by {
        assert(row(a,b,frames,rules,i));relation(a[i],b[i],frames[i],frames[i+1],rules[i]);
    }
    checkpoint_trace(a,b,frames,0,fuel);
}
// A real single pair with nonempty frames/stack; cancel/deadline are independent sampled flags.
pub proof fn fused_example(fuel:nat,c:bool,d:bool)
    ensures metered(seq![fixed2(window::fixture(window::copy::write(0,false),Instr::LocalGet(0)),true,c,d)],0,window::start(),fuel)==
      metered(seq![fixed2(window::fixture(window::copy::write(0,true),window::copy::nop()),true,c,d)],0,window::start(),fuel),
{
    let s=window::start();let f=window::fixture(window::copy::write(0,false),Instr::LocalGet(0));
    let g=window::fixture(window::copy::write(0,true),window::copy::nop());assert(window::fuse(f,0,0).code =~= g.code);
    let a=fixed2(f,true,c,d);let b=fixed2(g,true,c,d);charges2(f,c,d);
    assert forall|i:int| 0<=i<a.slots.len() implies #[trigger] a.slots[i].live by {if i!=0{assert(i==1);}}
    let t=Frame{pc:2,locals:s.locals.update(0,s.stack.last()),..s};let frames=seq![s,t];let rules=seq![Rule::Fuse(0)];
    assert forall|i:int| 0<=i<1 implies #[trigger] row(seq![a],seq![b],frames,rules,i) by {assert(i==0);}
    trace(seq![a],seq![b],frames,rules,fuel);
}
pub open spec fn quiet()->Function {let nop=window::copy::nop();Function{code:seq![nop,nop,nop,nop],..window::fixture(nop,nop)}}
pub proof fn two_nops(pc:nat,s:Frame)
    requires s.pc==pc,pc+1<4,
    ensures eval_steps(quiet(),s,2)==Transition::Next(Frame{pc:pc+2,..s}),
{
    let f=quiet();let m=Frame{pc:pc+1,..s};
    if pc==0 {} else if pc==1{} else{assert(pc==2);}
    lemma_nop_transition(f,s);lemma_nop_transition(f,m);window::two(f,s,m,Frame{pc:pc+2,..s});
}
pub open spec fn global_frame()->Frame {
    Frame{store:Store{globals:seq![Global{value:Value::I32(1),mutable:true}],..window::start().store},..window::start()}
}
pub open spec fn global_fn()->Function {window::fixture(Instr::GlobalSet(0),window::copy::nop())}
pub open spec fn advanced(s:Frame)->Frame recommends s.stack.len()==2,s.store.globals.len()>0 {
    Frame{pc:s.pc+1,stack:s.stack.subrange(0,1),store:Store{globals:s.store.globals.update(0,Global{value:s.stack.last(),mutable:true}),..s.store},..s}
}
// All costly positions count even if the emitted operation is a no-op. Fail before effects, not after.
pub proof fn wrong_examples()
    ensures metered(seq![fixed2(quiet(),true,false,false)],0,window::start(),1)!=
        metered(seq![fixed2(quiet(),false,false,false)],0,window::start(),1),
      metered(seq![fixed2(quiet(),true,false,false),fixed2(quiet(),true,false,false)],0,window::start(),2)==
        (Transition::Trap(TrapKind::FuelExhausted,window::start().store),0nat),
      metered(seq![fixed2(quiet(),true,true,false),fixed2(quiet(),true,false,false)],0,window::start(),6)!=
        metered(seq![fixed2(quiet(),true,false,false),fixed2(quiet(),true,true,false)],0,window::start(),6),
      wasm_step(global_fn(),global_frame())==Transition::Next(advanced(global_frame())),
      metered(seq![fixed2(global_fn(),true,true,true)],0,global_frame(),4)!=
        (Transition::Trap(TrapKind::Cancelled,advanced(global_frame()).store),4nat),
{
    let f=quiet();let s=window::start();let mid=Frame{pc:2,..s};
    let good=fixed2(f,true,false,false);let low=fixed2(f,false,false,false);let stop=fixed2(f,true,true,false);
    charges2(f,false,false);charges2(f,true,false);two_nops(0,s);two_nops(2,mid);
    assert(metered(seq![good],1,mid,0)==(Transition::Next(mid),0nat));
    assert(metered(seq![low],1,mid,0)==(Transition::Next(mid),0nat));
    assert(metered(seq![good,good],1,mid,0)==(Transition::Trap(TrapKind::FuelExhausted,s.store),0nat));
    assert(metered(seq![good,stop],1,mid,4)==(Transition::Trap(TrapKind::Cancelled,s.store),4nat));
    let g=global_frame();let z=advanced(g);
    assert(g.stack.last()==Value::I32(9));assert(z.store.globals[0].value!=g.store.globals[0].value);
    assert(wasm_step(global_fn(),g)==Transition::Next(z));stop_before_effects(fixed2(global_fn(),true,true,true),g,4);
}
} // verus!
