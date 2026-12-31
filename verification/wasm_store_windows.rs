//! Two local-store optimizer windows on the independent small-step interpreter. No runtime replacement.
#[path="wasm_copy_elision.rs"] pub mod copy;
use copy::wasm::*;
use vstd::prelude::*;
verus! {
pub open spec fn ready(f:Function,s:Frame,j:nat)->bool {
    j<s.locals.len() && j<f.local_types.len() && s.stack.len()>0
    && value_type(s.stack.last())==f.local_types[j as int]
}
pub open spec fn mid(s:Frame,j:nat,tee:bool,live:bool)->Frame
    recommends j<s.locals.len(), s.stack.len()>0,
{
    Frame{pc:s.pc+1,stack:if tee{s.stack}else{s.stack.subrange(0,(s.stack.len()-1) as int)},
      locals:if live{s.locals.update(j as int,s.stack.last())}else{s.locals},..s}
}
pub open spec fn discard(tee:bool)->Instr {if tee {copy::nop()} else {Instr::Drop}}
pub open spec fn pair(f:Function,pc:nat,first:Instr,second:Instr)->bool {
    pc+1<f.code.len() && f.code[pc as int]==first && f.code[(pc+1) as int]==second
}
pub open spec fn replac(f:Function,pc:nat,a:Instr,b:Instr)->Function recommends pc+1<f.code.len() {
    Function{code:f.code.update(pc as int,a).update((pc+1) as int,b),..f}
}
pub proof fn stable_layout(f:Function,p:nat,a:Instr,b:Instr)
    requires p+1<f.code.len(),
    ensures replac(f,p,a,b).code.len()==f.code.len(),
      replac(f,p,a,b).local_types==f.local_types,replac(f,p,a,b).results==f.results,
      forall|k:int| 0<=k<f.code.len() && k!=p && k!=p+1 ==> #[trigger] replac(f,p,a,b).code[k]==f.code[k],
{}
pub proof fn one(f:Function,s:Frame,j:nat,tee:bool,live:bool)
    requires ready(f,s,j),s.pc<f.code.len(),f.code[s.pc as int]==(if live{copy::write(j,tee)}else{discard(tee)}),
    ensures wasm_step(f,s)==Transition::Next(mid(s,j,tee,live)),
{
    if live && tee {lemma_local_tee_transition(f,s,j);}
    if !live && tee {lemma_nop_transition(f,s);}
}
pub proof fn two(f:Function,s:Frame,m:Frame,t:Frame)
    requires wasm_step(f,s)==Transition::Next(m),wasm_step(f,m)==Transition::Next(t),
    ensures eval_steps(f,s,2)==Transition::Next(t),
{
    reveal_with_fuel(eval_steps,3);
    assert(eval_steps(f,t,0)==Transition::Next(t));assert(eval_steps(f,m,1)==eval_steps(f,t,0));
}
pub open spec fn fuse(f:Function,pc:nat,j:nat)->Function recommends pc+1<f.code.len() {
    replac(f,pc,copy::write(j,true),copy::nop())
}
// The two-step callsite starts at set, never at the second slot via another control-flow edge.
pub proof fn fusion(f:Function,s:Frame,j:nat)
    requires ready(f,s,j),pair(f,s.pc,copy::write(j,false),Instr::LocalGet(j)),
    ensures eval_steps(f,s,2)==eval_steps(fuse(f,s.pc,j),s,2),
      eval_steps(f,s,2)==Transition::Next(Frame{pc:s.pc+2,locals:s.locals.update(j as int,s.stack.last()),..s}),
      wasm_step(f,s)!=wasm_step(fuse(f,s.pc,j),s),
{
    let g=fuse(f,s.pc,j);let a=mid(s,j,false,true);let b=mid(s,j,true,true);
    let t=Frame{pc:s.pc+2,locals:s.locals.update(j as int,s.stack.last()),..s};
    one(f,s,j,false,true);one(g,s,j,true,true);
    assert(a.stack.push(s.stack.last()) =~= s.stack);
    assert(wasm_step(f,a)==Transition::Next(t));lemma_nop_transition(g,b);
    two(f,s,a,t);two(g,s,b,t);assert(a.stack.len()+1==b.stack.len());
}
pub open spec fn erase(f:Function,pc:nat,j:nat,t1:bool,t2:bool)->Function recommends pc+1<f.code.len() {
    replac(f,pc,discard(t1),copy::write(j,t2))
}
// No intervening instruction: following write consumes the identical top and overwrites precisely j.
pub proof fn dead(f:Function,s:Frame,j:nat,t1:bool,t2:bool)
    requires ready(f,s,j),pair(f,s.pc,copy::write(j,t1),copy::write(j,t2)),ready(f,mid(s,j,t1,false),j),
    ensures eval_steps(f,s,2)==eval_steps(erase(f,s.pc,j,t1,t2),s,2),
      eval_steps(f,s,2)==Transition::Next(mid(mid(s,j,t1,false),j,t2,true)),
      mid(mid(s,j,t1,false),j,t2,true).store==s.store,
      wasm_step(f,s)==Transition::Next(mid(s,j,t1,true)),
      wasm_step(erase(f,s.pc,j,t1,t2),s)==Transition::Next(mid(s,j,t1,false)),
      (s.locals[j as int]!=s.stack.last() ==> wasm_step(f,s)!=wasm_step(erase(f,s.pc,j,t1,t2),s)),
{
    let g=erase(f,s.pc,j,t1,t2);let a=mid(s,j,t1,true);let b=mid(s,j,t1,false);
    one(f,s,j,t1,true);one(g,s,j,t1,false);one(f,a,j,t2,true);one(g,b,j,t2,true);
    let x=mid(a,j,t2,true);let y=mid(b,j,t2,true);
    assert(x.locals =~= y.locals);two(f,s,a,x);two(g,s,b,y);
}
pub open spec fn start()->Frame {
    Frame{pc:0,locals:seq![Value::I32(4),Value::I32(1)],stack:seq![Value::I32(6),Value::I32(9)],
      store:Store{memories:seq![seq![7u8,5u8]],globals:Seq::empty()}}
}
pub open spec fn fixture(a:Instr,b:Instr)->Function {
    Function{code:seq![a,b],local_types:seq![ValueType::I32,ValueType::I32],results:Seq::empty()}
}
pub proof fn examples()
    ensures forall|a:bool,b:bool| #[trigger] eval_steps(fixture(copy::write(0,a),copy::write(0,b)),start(),2)==
       eval_steps(erase(fixture(copy::write(0,a),copy::write(0,b)),0,0,a,b),start(),2),
      eval_steps(fixture(copy::write(0,false),Instr::LocalGet(0)),start(),2)==
       eval_steps(fixture(copy::write(0,true),copy::nop()),start(),2),
{
    assert forall|a:bool,b:bool| #[trigger] eval_steps(fixture(copy::write(0,a),copy::write(0,b)),start(),2)==
       eval_steps(erase(fixture(copy::write(0,a),copy::write(0,b)),0,0,a,b),start(),2) by {
        let f=fixture(copy::write(0,a),copy::write(0,b)); if a {} else {}
        dead(f,start(),0,a,b);
    }
    let f=fixture(copy::write(0,false),Instr::LocalGet(0));
    assert(fuse(f,0,0).code =~= fixture(copy::write(0,true),copy::nop()).code);
    fusion(f,start(),0);
}
pub open spec fn steps(a:Instr,b:Instr)->Transition { eval_steps(fixture(a,b),start(),2) }
pub proof fn observe_two(j:nat,k:nat,t1:bool,t2:bool,live:bool)
    requires j<2,k<2,
    ensures steps(if live {copy::write(j,t1)} else {discard(t1)},copy::write(k,t2))==
       Transition::Next(mid(mid(start(),j,t1,live),k,t2,true)),
{
    let f=fixture(if live {copy::write(j,t1)} else {discard(t1)},copy::write(k,t2));
    let s=start();let m=mid(s,j,t1,live);if j==0 {} else {assert(j==1);}if k==0 {} else {assert(k==1);}
    one(f,s,j,t1,live);if !t1 {assert(m.stack =~= seq![Value::I32(6)]);}
    one(f,m,k,t2,true);two(f,s,m,mid(m,k,t2,true));
}
pub proof fn witness()
    ensures steps(copy::write(0,false),Instr::LocalGet(1))!=steps(copy::write(0,true),copy::nop()),
      steps(copy::write(0,false),copy::write(0,false))!=steps(copy::nop(),copy::write(0,false)),
      steps(copy::write(0,true),copy::write(0,false))!=steps(Instr::Drop,copy::write(0,false)),
      steps(copy::write(0,false),copy::write(1,false))!=steps(Instr::Drop,copy::write(1,false)),
      wasm_step(fixture(copy::write(0,false),Instr::LocalGet(0)),Frame{pc:1,..start()})!=
        wasm_step(fixture(copy::write(0,true),copy::nop()),Frame{pc:1,..start()}),
      wasm_step(fixture(copy::write(0,false),copy::write(0,false)),start())!=
        wasm_step(fixture(Instr::Drop,copy::write(0,false)),start()),
{
    let s=start();let valid=fixture(copy::write(0,false),Instr::LocalGet(0));
    let wrong=fixture(copy::write(0,false),Instr::LocalGet(1));let m=mid(s,0,false,true);
    let good=fixture(copy::write(0,true),copy::nop());fusion(valid,s,0);
    assert(fuse(valid,0,0).code =~= good.code);
    assert(m.locals.len()==2 && m.stack.len()==1);
    let t=Frame{pc:2,stack:m.stack.push(m.locals[1]),..m};
    assert(t.stack.len()==2);
    one(wrong,s,0,false,true);assert(wasm_step(wrong,m)==Transition::Next(t));two(wrong,s,m,t);
    assert(t.stack[1]==Value::I32(1));assert(s.stack[1]==Value::I32(9));
    observe_two(0,0,false,false,true);observe_two(0,0,true,false,false);
    observe_two(0,0,true,false,true);observe_two(0,0,false,false,false);
    observe_two(0,1,false,false,true);observe_two(0,1,false,false,false);
    let preserved=mid(s,0,false,true);let omitted=mid(s,0,false,false);
    assert(preserved.locals.len()==2 && omitted.locals.len()==2);
    assert(preserved.locals[0]==Value::I32(9));assert(omitted.locals[0]==Value::I32(4));
    let kept=mid(preserved,1,false,true);let lost=mid(omitted,1,false,true);
    assert(kept.locals.len()==2 && lost.locals.len()==2);
    assert(kept.locals[0]==Value::I32(9));assert(lost.locals[0]==Value::I32(4));
    assert(kept!=lost);
    let e=Frame{pc:1,..s};lemma_nop_transition(good,e);
    assert(wasm_step(valid,e)==Transition::Next(Frame{pc:2,stack:s.stack.push(s.locals[0]),..e}));
    let e1=fixture(copy::write(0,false),copy::write(0,false));
    let e2=fixture(Instr::Drop,copy::write(0,false));one(e1,s,0,false,true);one(e2,s,0,false,false);
}
} // verus!
