//! Semantic model of the versioned copy facts used by fold::copies, not BTreeMap refinement.
#[path="wasm_copy_elision.rs"] pub mod copy;
use copy::wasm::*;
use vstd::prelude::*;
verus! {
pub ghost struct Row {pub ver:nat,pub key:Option<(int,nat)>}
pub open spec fn row_ok(v:Seq<Value>,r:Seq<Row>,clock:nat,i:int)->bool {
   v.len()==r.len() && 0<=i<r.len() && r[i].ver<=clock && match r[i].key {
       None=>true,Some((j,stamp))=> 0<=j<r.len() && stamp<=clock &&
         (r[j].ver==stamp ==> v[i]==v[j]),
   }
}
pub open spec fn facts_ok(v:Seq<Value>,r:Seq<Row>,clock:nat)->bool {
   v.len()==r.len() && forall|i:int| 0<=i<r.len() ==> #[trigger] row_ok(v,r,clock,i)
}
pub open spec fn cleared(n:nat)->Seq<Row>{Seq::new(n,|_:int| Row{ver:0,key:None})}
pub proof fn barrier(v:Seq<Value>,clock:nat)
    ensures facts_ok(v,cleared(v.len()),clock),
{assert forall|i:int| 0<=i<v.len() implies #[trigger] row_ok(v,cleared(v.len()),clock,i) by {}}
pub open spec fn resolved(r:Seq<Row>,i:int)->int
    recommends 0<=i<r.len(),
{match r[i].key {Some((j,k))=>if 0<=j<r.len() && r[j].ver==k {j} else {i},None=>i}}
pub proof fn read_value(v:Seq<Value>,r:Seq<Row>,clock:nat,i:int)
    requires facts_ok(v,r,clock),0<=i<r.len(),
    ensures 0<=resolved(r,i)<r.len(),v[i]==v[resolved(r,i)],
{assert(row_ok(v,r,clock,i));}
pub open spec fn fresh_row(r:Seq<Row>,dst:int,clock:nat,key:Option<(int,nat)>)->Seq<Row>
   recommends 0<=dst<r.len(),
{r.update(dst,Row{ver:clock+1,key})}
pub open spec fn new_key_ok(v:Seq<Value>,r:Seq<Row>,dst:int,x:Value,key:Option<(int,nat)>)->bool{
   match key {None=>true,Some((j,k))=>0<=j<r.len() && j!=dst && k==r[j].ver && x==v[j]}
}
// An old incoming fact either has a different source, or cannot match the new stamp.
// No other entry has to be visited or removed by the abstract update.
pub proof fn write(v:Seq<Value>,r:Seq<Row>,clock:nat,dst:int,x:Value,key:Option<(int,nat)>)
    requires facts_ok(v,r,clock),0<=dst<r.len(),new_key_ok(v,r,dst,x,key),
    ensures facts_ok(v.update(dst,x),fresh_row(r,dst,clock,key),clock+1),
      forall|i:int| 0<=i<r.len() && i!=dst ==> #[trigger] fresh_row(r,dst,clock,key)[i]==r[i],
{
    let v2=v.update(dst,x);let r2=fresh_row(r,dst,clock,key);
    assert forall|i:int| 0<=i<r.len() implies #[trigger] row_ok(v2,r2,clock+1,i) by {
        assert(row_ok(v,r,clock,i));
        if i==dst {if let Some((j,k))=key {assert(row_ok(v,r,clock,j));assert(v2[j]==v[j]);}}
        else if let Some((j,k))=r[i].key {
            if j==dst {assert(k<=clock && r2[j].ver==clock+1);}
            else {assert(r2[j]==r[j] && v2[j]==v[j]);}
        }
    }
}
pub proof fn later_clock(v:Seq<Value>,r:Seq<Row>,old_clock:nat,new_clock:nat)
    requires facts_ok(v,r,old_clock),old_clock<=new_clock,
    ensures facts_ok(v,r,new_clock),
{
    assert forall|i:int| 0<=i<r.len() implies #[trigger] row_ok(v,r,new_clock,i) by {
        assert(row_ok(v,r,old_clock,i));
    }
}
pub proof fn write_at_fresh_ordinal(v:Seq<Value>,r:Seq<Row>,clock:nat,dst:int,x:Value,key:Option<(int,nat)>,fresh:nat)
    requires facts_ok(v,r,clock),0<=dst<r.len(),new_key_ok(v,r,dst,x,key),clock<fresh,
    ensures facts_ok(v.update(dst,x),r.update(dst,Row{ver:fresh,key}),fresh),
{
    later_clock(v,r,clock,(fresh-1) as nat);write(v,r,(fresh-1) as nat,dst,x,key);
}
pub proof fn copy_write(v:Seq<Value>,r:Seq<Row>,clock:nat,dst:int,src:int)
    requires facts_ok(v,r,clock),0<=dst<r.len(),0<=src<r.len(),dst!=src,
    ensures facts_ok(v.update(dst,v[src]),fresh_row(r,dst,clock,Some((src,r[src].ver))),clock+1),
{write(v,r,clock,dst,v[src],Some((src,r[src].ver)));}
pub open spec fn remap(f:Function,p:nat,j:int)->Function
    recommends p<f.code.len(), j>=0,
{Function{code:f.code.update(p as int,Instr::LocalGet(j as nat)),..f}}
pub proof fn substitute_get(f:Function,s:Frame,r:Seq<Row>,clock:nat,i:int)
    requires facts_ok(s.locals,r,clock),0<=i<r.len(),s.pc<f.code.len(),
      f.code[s.pc as int]==Instr::LocalGet(i as nat),f.local_types.len()==s.locals.len(),
      forall|k:int| 0<=k<s.locals.len() ==> value_type(#[trigger] s.locals[k])==f.local_types[k],
    ensures wasm_step(f,s)==wasm_step(remap(f,s.pc,resolved(r,i)),s),
      wasm_step(f,s)==Transition::Next(Frame{pc:s.pc+1,stack:s.stack.push(s.locals[i]),..s}),
{
    read_value(s.locals,r,clock,i);
    let j=resolved(r,i);assert(value_type(s.locals[i])==f.local_types[i]);
    assert(value_type(s.locals[j])==f.local_types[j]);
}
pub proof fn cancel_live(f:Function,s:Frame,r:Seq<Row>,clock:nat,src:nat,dst:nat,tee:bool)
    requires facts_ok(s.locals,r,clock),copy::original(f,s,src,dst,tee),copy::typed(f,s,src,dst),
      src==dst || r[dst as int].key==Some((src as int,r[src as int].ver)),
    ensures eval_steps(f,s,2)==eval_steps(copy::rewritten(f,s.pc,tee),s,2),
{
    assert(row_ok(s.locals,r,clock,dst as int));
    copy::equal_copy_elimination(f,s,src,dst,tee);
}

// An abstract straight-line trace: this captures local values and alias facts, not the operand stack/PC.
pub ghost struct Env {pub v:Seq<Value>,pub r:Seq<Row>,pub clock:nat}
pub ghost enum Ev {Barrier,Gap(nat),Plain(int,Value),Copy(int,int)}
pub open spec fn allowed(e:Env,i:int)->bool {0<=i<e.r.len()}
pub open spec fn advance(e:Env,ev:Ev)->Option<Env>{
    match ev {
      Ev::Gap(n)=>if e.clock<=n {Some(Env{clock:n,..e})} else {None},
      Ev::Barrier=>Some(Env{r:cleared(e.v.len()),..e}),
      Ev::Plain(dst,x)=>if allowed(e,dst) {
        Some(Env{v:e.v.update(dst,x),r:fresh_row(e.r,dst,e.clock,None),clock:e.clock+1})
      } else {None},
      Ev::Copy(dst,i)=>if allowed(e,dst) && allowed(e,i) {
        let j=resolved(e.r,i);
        if !allowed(e,j) {None}
        else if j==dst || e.r[dst].key==Some((j,e.r[j].ver)) {Some(e)}
        else {Some(Env{v:e.v.update(dst,e.v[j]),r:fresh_row(e.r,dst,e.clock,Some((j,e.r[j].ver))),clock:e.clock+1})}
      } else {None},
    }
}
pub proof fn one_event(e:Env,ev:Ev)
    requires facts_ok(e.v,e.r,e.clock),
    ensures match advance(e,ev){None=>true,Some(u)=>facts_ok(u.v,u.r,u.clock) && match ev {
        Ev::Gap(_)=>u.v==e.v,Ev::Barrier=>u.v==e.v, Ev::Plain(i,x)=>u.v==e.v.update(i,x),
        Ev::Copy(d,i)=>u.v==e.v.update(d,e.v[i]),
    }},
{
    match ev {
      Ev::Gap(n)=>{if e.clock<=n {later_clock(e.v,e.r,e.clock,n);}}
      Ev::Barrier=>barrier(e.v,e.clock),
      Ev::Plain(d,x)=>{if allowed(e,d) {write(e.v,e.r,e.clock,d,x,None);}}
      Ev::Copy(d,i)=>{if allowed(e,d)&&allowed(e,i) {
        read_value(e.v,e.r,e.clock,i);let j=resolved(e.r,i);
        if j==d || e.r[d].key==Some((j,e.r[j].ver)) {
            assert(row_ok(e.v,e.r,e.clock,d));assert(e.v.update(d,e.v[i]) =~= e.v);
        } else {copy_write(e.v,e.r,e.clock,d,j);}
      }}
    }
}
pub open spec fn run(e:Env,es:Seq<Ev>)->Option<Env>
    decreases es.len(),
{
    if es.len()==0 {Some(e)} else {
      match advance(e,es[0]) {None=>None,Some(u)=>run(u,es.subrange(1,es.len() as int))}
    }
}
pub proof fn every_admitted_trace(e:Env,es:Seq<Ev>)
    requires facts_ok(e.v,e.r,e.clock),
    ensures match run(e,es){None=>true,Some(u)=>facts_ok(u.v,u.r,u.clock)},
    decreases es.len(),
{
    if es.len()>0 {
        one_event(e,es[0]);
        if let Some(u)=advance(e,es[0]) {every_admitted_trace(u,es.subrange(1,es.len() as int));}
    }
}

pub open spec fn example_values()->Seq<Value>{seq![Value::I32(5),Value::I32(5)]}
pub open spec fn example_rows()->Seq<Row>{seq![Row{ver:0,key:None},Row{ver:1,key:Some((0int,0nat))}]}
pub proof fn stale_example()
    ensures facts_ok(example_values(),example_rows(),1),resolved(example_rows(),1)==0,
     resolved(fresh_row(example_rows(),0,1,None),1)==1,
     facts_ok(example_values().update(0,Value::I32(9)),fresh_row(example_rows(),0,1,None),2),
{
    let v=example_values();let r=example_rows();
    assert forall|i:int| 0<=i<2 implies #[trigger] row_ok(v,r,1,i) by {if i==0 {} else {assert(i==1);}}
    write(v,r,1,0,Value::I32(9),None);
}
} // verus!
