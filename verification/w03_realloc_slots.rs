//! Exact arithmetic assignments from one historical WAT translation, no runtime model.
#[path="wasm_semantics.rs"] pub mod wasm;
use vstd::prelude::*;
use wasm::*;
verus! {
pub open spec fn program()->Function {
    Function{code:seq![Instr::LocalGet(2),Instr::I32Const(1),Instr::I32Sub,Instr::I32Add,Instr::I32Const(0),Instr::LocalGet(2),Instr::I32Sub,Instr::I32And,Instr::ExtraControl(ExtraControlOp::LocalTee(4)),Instr::LocalGet(3),Instr::I32Add],
      local_types:seq![ValueType::I32,ValueType::I32,ValueType::I32,ValueType::I32,ValueType::I32],results:Seq::empty()}
}
pub open spec fn pointer(top:u32,a:u32)->u32 {
    i32_and(i32_add(top,i32_sub(a,1)),i32_sub(0,a))
}
pub open spec fn entry(loc:Seq<Value>,store:Store,top:u32)->Frame {
    Frame{pc:0,locals:loc,stack:seq![Value::I32(top)],store}
}
pub open spec fn exit(loc:Seq<Value>,store:Store,p:u32,end:u32)->Frame {
    Frame{pc:11,locals:loc.update(4,Value::I32(p)),stack:seq![Value::I32(end)],store}
}
pub ghost struct Q {pub loc:Seq<Value>,pub store:Store,pub top:u32,pub a:u32,pub b:u32}
pub open spec fn admitted(q:Q)->bool {q.loc.len()==5 && q.loc[2]==Value::I32(q.a) && q.loc[3]==Value::I32(q.b)}
#[verifier::opaque]
pub open spec fn at(q:Q,k:nat)->Frame {
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    Frame{pc:k,locals:if k<9 {q.loc} else {q.loc.update(4,Value::I32(p))},store:q.store,
      stack:if k==0 {seq![Value::I32(top)]} else if k==1 {seq![Value::I32(top),Value::I32(a)]} else if k==2 {seq![Value::I32(top),Value::I32(a),Value::I32(1u32)]} else if k==3 {seq![Value::I32(top),Value::I32(m)]} else if k==4 {seq![Value::I32(bump)]} else if k==5 {seq![Value::I32(bump),Value::I32(0u32)]} else if k==6 {seq![Value::I32(bump),Value::I32(0u32),Value::I32(a)]} else if k==7 {seq![Value::I32(bump),Value::I32(neg)]} else if k==8 {seq![Value::I32(p)]} else if k==9 {seq![Value::I32(p)]} else if k==10 {seq![Value::I32(p),Value::I32(b)]} else if k==11 {seq![Value::I32(end)]} else {Seq::empty()}}
}
#[verifier::opaque]
pub open spec fn reach(f:Function,s:Frame,n:nat,t:Frame)->bool {eval_steps(f,s,n)==Transition::Next(t)}
pub proof fn one(f:Function,s:Frame,t:Frame)
    requires wasm_step(f,s)==Transition::Next(t),ensures reach(f,s,1,t),
{
    reveal(reach);reveal_with_fuel(eval_steps,2);
    assert(eval_steps(f,t,0)==Transition::Next(t));
    assert(eval_steps(f,s,1)==eval_steps(f,t,0));
}
pub proof fn glue(f:Function,s:Frame,n:nat,t:Frame,u:Frame)
    requires reach(f,s,n,t),reach(f,t,1,u),ensures reach(f,s,n+1,u),
{reveal(reach);lemma_eval_concat(f,s,n,1);}
proof fn step0(q:Q)
    requires admitted(q),ensures reach(program(),at(q,0),1,at(q,1)),
{
    reveal(at);let f=program();let s0=at(q,0);let s1=at(q,1);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[0]==Instr::LocalGet(2));
    assert(f.local_types[2]==ValueType::I32 && s0.locals[2]==Value::I32(a));
    assert(s0.stack.push(Value::I32(a)) =~= s1.stack);
    assert(wasm_step(f,s0)==Transition::Next(s1));
    one(f,s0,s1);
}
proof fn step1(q:Q)
    requires admitted(q),ensures reach(program(),at(q,1),1,at(q,2)),
{
    reveal(at);let f=program();let s1=at(q,1);let s2=at(q,2);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[1]==Instr::I32Const(1));
    assert(s1.stack.push(Value::I32(1u32)) =~= s2.stack);
    assert(wasm_step(f,s1)==Transition::Next(s2));
    one(f,s1,s2);
}
proof fn step2(q:Q)
    requires admitted(q),ensures reach(program(),at(q,2),1,at(q,3)),
{
    reveal(at);let f=program();let s2=at(q,2);let s3=at(q,3);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[2]==Instr::I32Sub);
    assert(s2.stack.subrange(0,1).push(Value::I32(m)) =~= s3.stack);
    assert(wasm_step(f,s2)==Transition::Next(s3));
    one(f,s2,s3);
}
proof fn step3(q:Q)
    requires admitted(q),ensures reach(program(),at(q,3),1,at(q,4)),
{
    reveal(at);let f=program();let s3=at(q,3);let s4=at(q,4);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[3]==Instr::I32Add);
    assert(s3.stack.subrange(0,0).push(Value::I32(bump)) =~= s4.stack);
    assert(wasm_step(f,s3)==Transition::Next(s4));
    one(f,s3,s4);
}
proof fn step4(q:Q)
    requires admitted(q),ensures reach(program(),at(q,4),1,at(q,5)),
{
    reveal(at);let f=program();let s4=at(q,4);let s5=at(q,5);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[4]==Instr::I32Const(0));
    assert(s4.stack.push(Value::I32(0u32)) =~= s5.stack);
    assert(wasm_step(f,s4)==Transition::Next(s5));
    one(f,s4,s5);
}
proof fn step5(q:Q)
    requires admitted(q),ensures reach(program(),at(q,5),1,at(q,6)),
{
    reveal(at);let f=program();let s5=at(q,5);let s6=at(q,6);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[5]==Instr::LocalGet(2));
    assert(f.local_types[2]==ValueType::I32 && s5.locals[2]==Value::I32(a));
    assert(s5.stack.push(Value::I32(a)) =~= s6.stack);
    assert(wasm_step(f,s5)==Transition::Next(s6));
    one(f,s5,s6);
}
proof fn step6(q:Q)
    requires admitted(q),ensures reach(program(),at(q,6),1,at(q,7)),
{
    reveal(at);let f=program();let s6=at(q,6);let s7=at(q,7);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[6]==Instr::I32Sub);
    assert(s6.stack.subrange(0,1).push(Value::I32(neg)) =~= s7.stack);
    assert(wasm_step(f,s6)==Transition::Next(s7));
    one(f,s6,s7);
}
proof fn step7(q:Q)
    requires admitted(q),ensures reach(program(),at(q,7),1,at(q,8)),
{
    reveal(at);let f=program();let s7=at(q,7);let s8=at(q,8);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[7]==Instr::I32And);
    assert(s7.stack.subrange(0,0).push(Value::I32(p)) =~= s8.stack);
    assert(wasm_step(f,s7)==Transition::Next(s8));
    one(f,s7,s8);
}
proof fn step8(q:Q)
    requires admitted(q),ensures reach(program(),at(q,8),1,at(q,9)),
{
    reveal(at);let f=program();let s8=at(q,8);let s9=at(q,9);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[8]==Instr::ExtraControl(ExtraControlOp::LocalTee(4)));
    lemma_local_tee_transition(f,s8,4); assert(s8.stack.last()==Value::I32(p));
    assert(wasm_step(f,s8)==Transition::Next(s9));
    one(f,s8,s9);
}
proof fn step9(q:Q)
    requires admitted(q),ensures reach(program(),at(q,9),1,at(q,10)),
{
    reveal(at);let f=program();let s9=at(q,9);let s10=at(q,10);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[9]==Instr::LocalGet(3));
    assert(f.local_types[3]==ValueType::I32 && s9.locals[3]==Value::I32(b));
    assert(s9.stack.push(Value::I32(b)) =~= s10.stack);
    assert(wasm_step(f,s9)==Transition::Next(s10));
    one(f,s9,s10);
}
proof fn step10(q:Q)
    requires admitted(q),ensures reach(program(),at(q,10),1,at(q,11)),
{
    reveal(at);let f=program();let s10=at(q,10);let s11=at(q,11);
    let top=q.top;let a=q.a;let b=q.b;let m=i32_sub(a,1);let bump=i32_add(top,m);
    let neg=i32_sub(0,a);let p=i32_and(bump,neg);let end=i32_add(p,b);
    assert(f.code[10]==Instr::I32Add);
    assert(s10.stack.subrange(0,0).push(Value::I32(end)) =~= s11.stack);
    assert(wasm_step(f,s10)==Transition::Next(s11));
    one(f,s10,s11);
}
proof fn path(q:Q,k:nat)
    requires admitted(q),k<=11,ensures reach(program(),at(q,0),k,at(q,k)),
    decreases k,
{
    if k==0 {reveal(reach);} else {
        path(q,(k-1) as nat);
        if k==1 {step0(q);} else if k==2 {step1(q);} else if k==3 {step2(q);} else if k==4 {step3(q);} else if k==5 {step4(q);} else if k==6 {step5(q);} else if k==7 {step6(q);} else if k==8 {step7(q);} else if k==9 {step8(q);} else if k==10 {step9(q);} else if k==11 {step10(q);}
        glue(program(),at(q,0),(k-1) as nat,at(q,(k-1) as nat),at(q,k));
    }
}
pub proof fn source11(loc:Seq<Value>,store:Store,top:u32,a:u32,b:u32)
    requires loc.len()==5,loc[2]==Value::I32(a),loc[3]==Value::I32(b),
    ensures eval_steps(program(),entry(loc,store,top),11)==Transition::Next(exit(loc,store,pointer(top,a),i32_add(pointer(top,a),b))),
{
    let q=Q{loc,store,top,a,b};path(q,11);reveal(reach);reveal(at);
}
pub open spec fn slots(before:Seq<u64>,after:Seq<u64>)->bool {
    before.len()>5 && {
      let p=pointer(before[5] as u32,before[2] as u32);
      after==before.update(4,p as u64).update(5,i32_add(p,before[3] as u32) as u64)
    }
}
pub proof fn wrap32(a:u32,b:u32)
    ensures a.wrapping_add(b)==i32_add(a,b), a.wrapping_sub(b)==i32_sub(a,b),
{
    use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
    let sum=a as int+b as int;let dif=a as int-b as int;
    if sum>=4294967296 {lemma_fundamental_div_mod_converse(sum,4294967296,1,sum-4294967296);}
    else {lemma_fundamental_div_mod_converse(sum,4294967296,0,sum);}
    if dif<0 {lemma_fundamental_div_mod_converse(dif,4294967296,-1,dif+4294967296);}
    else {lemma_fundamental_div_mod_converse(dif,4294967296,0,dif);}
}
pub proof fn mask32(b:u32,n:u32)
    ensures (((b as u64 & n as u64) as u32) as u64)==((b&n) as u64),
{assert((((b as u64 & n as u64) as u32) as u64)==((b&n) as u64)) by(bit_vector);}
pub proof fn arithmetic(top:u32,a:u32,b:u32)
    ensures pointer(top,a)==(top.wrapping_add(a.wrapping_sub(1)) & 0u32.wrapping_sub(a)),
      i32_add(pointer(top,a),b)==pointer(top,a).wrapping_add(b),
{
    wrap32(a,1);wrap32(0,a);wrap32(top,a.wrapping_sub(1));wrap32(pointer(top,a),b);
    mask32(top.wrapping_add(a.wrapping_sub(1)),0u32.wrapping_sub(a));
}
pub fn emitted(x:&mut [u64])
    requires old(x)@.len()>5,
    ensures slots(old(x)@,final(x)@),
{
    proof {arithmetic(x[5] as u32,x[2] as u32,x[3] as u32);
      mask32((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1)),0u32.wrapping_sub(x[2] as u32));}
// BEGIN EXACT 213 BYTES
x[4]=(((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1u64 as u32) as u64 as u32) as u64&(0u64 as u32).wrapping_sub(x[2] as u32) as u64) as u32) as u64;
x[5]=(x[4] as u32).wrapping_add(x[3] as u32) as u64;
// END EXACT 213 BYTES
}
pub proof fn translation(before:Seq<u64>,after:Seq<u64>,loc:Seq<Value>,store:Store)
    requires slots(before,after),loc.len()==5,loc[2]==Value::I32(before[2] as u32),loc[3]==Value::I32(before[3] as u32),
    ensures eval_steps(program(),entry(loc,store,before[5] as u32),11)==Transition::Next(exit(loc,store,after[4] as u32,after[5] as u32)),
      after[4]<=0xffff_ffffu64 && after[5]<=0xffff_ffffu64,
      forall|i:int| 0<=i<before.len() && i!=4 && i!=5 ==> #[trigger] after[i]==before[i],
{
    source11(loc,store,before[5] as u32,before[2] as u32,before[3] as u32);
}
} // verus!
