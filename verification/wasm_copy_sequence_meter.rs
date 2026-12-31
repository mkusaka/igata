//! F24 uses the same shared schedule kernel, compiled against its own independent interpreter import.
#[path="wasm_copy_sequence.rs"] pub mod copy_seq;
pub use copy_seq::version::copy::wasm;
#[path="wasm_meter_schedule.rs"] pub mod meter;
use wasm::*;use meter::*;use vstd::prelude::*;
verus! {
pub ghost struct Batch {pub ms:Seq<copy_seq::Meta>,pub pairs:Seq<copy_seq::Pair>}
pub open spec fn structure(a:Block,b:Block,s:Frame,t:Frame,q:Batch)->bool {
    matching(a,b) && all_live(a) && a.slots.len()==2*q.pairs.len() && q.ms.len()==q.pairs.len()+1 &&
      copy_seq::typed_frame(a.code,s) && copy_seq::version::facts_ok(s.locals,q.ms[0].rows,q.ms[0].clock) &&
      t==copy_seq::prefix(s,q.pairs,q.pairs.len()) &&
      forall|k:int| 0<=k<q.pairs.len() ==> #[trigger] copy_seq::line(a.code,b.code,s.pc,q.ms,q.pairs,k)
}
pub proof fn endpoints(a:Block,b:Block,s:Frame,t:Frame,q:Batch)
    requires structure(a,b,s,t,q),
    ensures eval_steps(a.code,s,a.slots.len())==Transition::Next(t),
      eval_steps(b.code,s,b.slots.len())==Transition::Next(t),
      charge(a.slots,a.slots.len())==2*q.pairs.len(), charge(b.slots,b.slots.len())==2*q.pairs.len(),
{copy_seq::sequence(a.code,b.code,s,q.ms,q.pairs,q.pairs.len());all_slots_count(a,a.slots.len());}
pub open spec fn line(a:Seq<Block>,b:Seq<Block>,frames:Seq<Frame>,qs:Seq<Batch>,i:int)->bool {
    0<=i<a.len() && i<b.len() && i<qs.len() && i+1<frames.len() && structure(a[i],b[i],frames[i],frames[i+1],qs[i])
}
pub proof fn trace(a:Seq<Block>,b:Seq<Block>,frames:Seq<Frame>,qs:Seq<Batch>,fuel:nat)
    requires a.len()==b.len(),a.len()==qs.len(),frames.len()==a.len()+1,
      forall|i:int| 0<=i<a.len() ==> #[trigger] line(a,b,frames,qs,i),
    ensures metered(a,0,frames[0],fuel)==prediction(a,0,frames,fuel),
      metered(b,0,frames[0],fuel)==prediction(a,0,frames,fuel),
{
    assert forall|i:int| 0<=i<a.len() implies #[trigger] certified(a,b,frames,i) by {
        assert(line(a,b,frames,qs,i));endpoints(a[i],b[i],frames[i],frames[i+1],qs[i]);
    }
    checkpoint_trace(a,b,frames,0,fuel);
}
pub open spec fn six(f:Function,c:bool,d:bool)->Block {
    Block{code:f,slots:Seq::new(6,|i:int|Slot{starts:i==0,live:true}),cancel:c,expired:d}
}
pub proof fn six_live(x:u32,y:u32,store:Store,fuel:nat,c:bool,d:bool)
    ensures metered(seq![six(copy_seq::source(),c,d)],0,copy_seq::entry(x,y,store),fuel)==
      metered(seq![six(copy_seq::target(),c,d)],0,copy_seq::entry(x,y,store),fuel),
{
    let a=six(copy_seq::source(),c,d);let b=six(copy_seq::target(),c,d);let s=copy_seq::entry(x,y,store);
    let t=Frame{pc:6,locals:seq![Value::I32(x),Value::I32(x)],stack:seq![Value::I64(3),Value::I32(x)],store};
    copy_seq::witness(x,y,store);let frames=seq![s,t];
    assert forall|i:int| 0<=i<a.slots.len() implies (#[trigger] a.slots[i]).starts==(i==0) by {}
    assert forall|i:int| 0<=i<1 implies #[trigger] certified(seq![a],seq![b],frames,i) by {assert(i==0);}
    checkpoint_trace(seq![a],seq![b],frames,0,fuel);
}
} // verus!
