//! Semantics of a certificate-checked, straight-line sequence of layout-preserving local copy rewrites.
#[path="wasm_copy_versions.rs"] pub mod version;
use version::copy;
use copy::wasm::*;
use vstd::prelude::*;
verus! {
pub ghost struct Meta {pub rows:Seq<version::Row>,pub clock:nat}
pub ghost struct Pair {pub src:int,pub dst:int,pub tee:bool,pub reset_before:bool}
pub open spec fn enter(m:Meta,q:Pair)->Meta {
    if q.reset_before {Meta{rows:version::cleared(m.rows.len()),..m}} else {m}
}
pub open spec fn ids(m:Meta,q:Pair)->bool {0<=q.src<m.rows.len() && 0<=q.dst<m.rows.len()}
pub open spec fn selected(m:Meta,q:Pair)->int recommends ids(m,q) {version::resolved(m.rows,q.src)}
pub open spec fn skip(m:Meta,q:Pair,j:int)->bool recommends 0<=j<m.rows.len(),ids(m,q) {
    j==q.dst || m.rows[q.dst].key==Some((j,m.rows[j].ver))
}
// Emission and metadata depend only on indices, stamps, opcodes and the barrier bit, never runtime values.
pub open spec fn next(m:Meta,q:Pair,j:int)->Meta recommends 0<=j<m.rows.len(),ids(m,q) {
    if skip(m,q,j) {m} else {Meta{rows:version::fresh_row(m.rows,q.dst,m.clock,Some((j,m.rows[j].ver))),clock:m.clock+1}}
}
pub open spec fn pair_code(f:Function,g:Function,pc:nat,before:Meta,q:Pair,after:Meta)->bool {
    let m=enter(before,q); if !ids(m,q) {false} else {let j=selected(m,q);
    0<=j<m.rows.len() && pc+1<f.code.len() && g.code.len()==f.code.len() &&
      f.local_types==g.local_types && f.results==g.results && f.local_types.len()==m.rows.len() &&
      f.local_types[q.src]==f.local_types[q.dst] &&
      f.code[pc as int]==Instr::LocalGet(q.src as nat) && f.code[(pc+1) as int]==copy::write(q.dst as nat,q.tee) &&
      after==next(m,q,j) &&
      g.code[pc as int]==(if skip(m,q,j) && !q.tee {copy::nop()} else {Instr::LocalGet(j as nat)}) &&
      g.code[(pc+1) as int]==(if skip(m,q,j) {copy::nop()} else {copy::write(q.dst as nat,q.tee)})}
}
pub open spec fn typed_frame(f:Function,s:Frame)->bool {
    f.local_types.len()==s.locals.len() && forall|i:int| 0<=i<s.locals.len() ==> value_type(#[trigger] s.locals[i])==f.local_types[i]
}
pub open spec fn result(s:Frame,q:Pair)->Frame {
    if 0<=q.src<s.locals.len() && 0<=q.dst<s.locals.len() {copy::final_state(s,q.src as nat,q.dst as nat,q.tee,true)} else {s}
}
pub proof fn two(f:Function,s:Frame,m:Frame,t:Frame)
    requires wasm_step(f,s)==Transition::Next(m),wasm_step(f,m)==Transition::Next(t),
    ensures eval_steps(f,s,2)==Transition::Next(t),
{
    reveal_with_fuel(eval_steps,3);
    assert(eval_steps(f,t,0)==Transition::Next(t));assert(eval_steps(f,m,1)==eval_steps(f,t,0));
    assert(eval_steps(f,s,2)==eval_steps(f,m,1));
}
pub proof fn elided_code(g:Function,s:Frame,j:nat,d:nat,tee:bool)
    requires s.pc+1<g.code.len(),copy::typed(g,s,j,d),
      g.code[s.pc as int]==(if tee {Instr::LocalGet(j)} else {copy::nop()}),
      g.code[(s.pc+1) as int]==copy::nop(),
    ensures eval_steps(g,s,2)==Transition::Next(copy::final_state(s,j,d,tee,false)),
{
    let t=copy::final_state(s,j,d,tee,false);
    if tee {let m=copy::entry_get(s,j);assert(wasm_step(g,s)==Transition::Next(m));lemma_nop_transition(g,m);two(g,s,m,t);}
    else {let m=Frame{pc:s.pc+1,..s};lemma_nop_transition(g,s);lemma_nop_transition(g,m);two(g,s,m,t);}
}
pub proof fn pair_endpoint(f:Function,g:Function,s:Frame,before:Meta,q:Pair,after:Meta)
    requires typed_frame(f,s),version::facts_ok(s.locals,before.rows,before.clock),
      pair_code(f,g,s.pc,before,q,after),
    ensures eval_steps(f,s,2)==Transition::Next(result(s,q)),
      eval_steps(g,s,2)==Transition::Next(result(s,q)),
      typed_frame(f,result(s,q)),version::facts_ok(result(s,q).locals,after.rows,after.clock),
{
    let m=enter(before,q);let j=selected(m,q);let t=result(s,q);
    if q.reset_before {version::barrier(s.locals,before.clock);}
    version::read_value(s.locals,m.rows,m.clock,q.src);
    assert(value_type(s.locals[q.src])==f.local_types[q.src]);
    assert(value_type(s.locals[q.dst])==f.local_types[q.dst]);
    assert(value_type(s.locals[j])==f.local_types[j]);
    copy::two_results(f,s,q.src as nat,q.dst as nat,q.tee);
    let e=version::Env{v:s.locals,r:m.rows,clock:m.clock};
    version::one_event(e,version::Ev::Copy(q.dst,q.src));
    if skip(m,q,j) {
        assert(version::row_ok(s.locals,m.rows,m.clock,q.dst));
        assert(s.locals.update(q.dst,s.locals[q.src]) =~= s.locals);
        elided_code(g,s,j as nat,q.dst as nat,q.tee);
        assert(copy::final_state(s,j as nat,q.dst as nat,q.tee,false)==t);
    } else {
        copy::two_results(g,s,j as nat,q.dst as nat,q.tee);
        assert(copy::final_state(s,j as nat,q.dst as nat,q.tee,true)==t);
    }
    assert forall|i:int| 0<=i<t.locals.len() implies value_type(#[trigger] t.locals[i])==f.local_types[i] by {
        if i!=q.dst {assert(t.locals[i]==s.locals[i]);assert(value_type(s.locals[i])==f.local_types[i]);}
    }
}
pub open spec fn line(f:Function,g:Function,start:nat,ms:Seq<Meta>,qs:Seq<Pair>,k:int)->bool {
    0<=k<qs.len() && k+1<ms.len() && pair_code(f,g,(start+2*k) as nat,ms[k],qs[k],ms[k+1])
}
pub open spec fn prefix(s:Frame,qs:Seq<Pair>,k:nat)->Frame
    recommends k<=qs.len(),
    decreases k,
{ if k==0 {s} else {result(prefix(s,qs,(k-1) as nat),qs[(k-1) as int])} }
pub proof fn sequence(f:Function,g:Function,s:Frame,ms:Seq<Meta>,qs:Seq<Pair>,k:nat)
    requires typed_frame(f,s),ms.len()==qs.len()+1,version::facts_ok(s.locals,ms[0].rows,ms[0].clock),
      k<=qs.len(), forall|i:int| 0<=i<qs.len() ==> #[trigger] line(f,g,s.pc,ms,qs,i),
    ensures eval_steps(f,s,2*k)==Transition::Next(prefix(s,qs,k)),
      eval_steps(g,s,2*k)==Transition::Next(prefix(s,qs,k)),
      prefix(s,qs,k).pc==s.pc+2*k,prefix(s,qs,k).store==s.store,typed_frame(f,prefix(s,qs,k)),
      version::facts_ok(prefix(s,qs,k).locals,ms[k as int].rows,ms[k as int].clock),
    decreases k,
{
    if k>0 {
        let n=(k-1) as nat;sequence(f,g,s,ms,qs,n);let t=prefix(s,qs,n);let q=qs[n as int];
        assert(line(f,g,s.pc,ms,qs,n as int));pair_endpoint(f,g,t,ms[n as int],q,ms[k as int]);
        lemma_eval_concat(f,s,2*n,2);lemma_eval_concat(g,s,2*n,2);
        assert(2*n+2==2*k);
    }
}

// Concrete 6-op witness with a real redirection and cancellation, followed by fact reset.
pub open spec fn pairs()->Seq<Pair> {seq![
    Pair{src:0,dst:1,tee:false,reset_before:false},Pair{src:1,dst:0,tee:true,reset_before:false},
    Pair{src:1,dst:0,tee:false,reset_before:true}]}
pub open spec fn metas()->Seq<Meta> {
    let empty=version::cleared(2);
    let first=Meta{rows:empty,clock:0};let second=Meta{rows:version::fresh_row(empty,1,0,Some((0int,0nat))),clock:1};
    seq![first,second,second,Meta{rows:version::fresh_row(empty,0,1,Some((1int,0nat))),clock:2}]
}
pub open spec fn source()->Function {
    Function{code:seq![Instr::LocalGet(0),Instr::LocalSet(1),
      Instr::LocalGet(1),copy::write(0,true),Instr::LocalGet(1),Instr::LocalSet(0)],
      local_types:seq![ValueType::I32,ValueType::I32],results:Seq::empty()}
}
pub open spec fn target()->Function {Function{code:seq![Instr::LocalGet(0),Instr::LocalSet(1),
      Instr::LocalGet(0),copy::nop(),Instr::LocalGet(1),Instr::LocalSet(0)],..source()}}
pub proof fn witness_lines()
    ensures forall|k:int| 0<=k<3 ==> #[trigger] line(source(),target(),0,metas(),pairs(),k),
{
    assert forall|k:int| 0<=k<3 implies #[trigger] line(source(),target(),0,metas(),pairs(),k) by {
        if k==0 {} else if k==1 {} else {assert(k==2);}
    }
}
pub open spec fn entry(x:u32,y:u32,store:Store)->Frame {
    Frame{pc:0,locals:seq![Value::I32(x),Value::I32(y)],stack:seq![Value::I64(3)],store}
}
pub proof fn witness(x:u32,y:u32,store:Store)
    ensures eval_steps(source(),entry(x,y,store),6)==eval_steps(target(),entry(x,y,store),6),
      eval_steps(target(),entry(x,y,store),6)==Transition::Next(Frame{pc:6,
        locals:seq![Value::I32(x),Value::I32(x)],stack:seq![Value::I64(3),Value::I32(x)],store}),
{
    let s=entry(x,y,store);let ps=pairs();let ms=metas();witness_lines();version::barrier(s.locals,0);
    assert(typed_frame(source(),s)) by {assert forall|i:int| 0<=i<s.locals.len() implies value_type(#[trigger] s.locals[i])==source().local_types[i] by {if i==0 {} else {assert(i==1);}}}
    sequence(source(),target(),s,ms,ps,3);
    let a=result(s,ps[0]);let b=result(a,ps[1]);let c=result(b,ps[2]);
    assert(prefix(s,ps,0)==s);assert(prefix(s,ps,1)==a);assert(prefix(s,ps,2)==b);assert(prefix(s,ps,3)==c);
    assert(c.locals =~= seq![Value::I32(x),Value::I32(x)]);
    assert(c.stack =~= seq![Value::I64(3),Value::I32(x)]);
}
} // verus!
