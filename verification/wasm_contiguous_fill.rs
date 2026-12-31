//! Exact normalized WAT instructions of the fill export in tests/fixtures/contiguous.wat.
#[path="wasm_semantics.rs"] pub mod wasm;
use wasm::*;use vstd::prelude::*;
verus! {
pub open spec fn arg()->MemArg {MemArg{memory:0,offset:0,address_type:ValueType::I32}}
pub open spec fn lab()->Label {Label{target:0,base:0,types:Seq::empty()}}
pub open spec fn f()->Function {Function{local_types:seq![ValueType::I32,ValueType::I32,ValueType::I32,ValueType::I32],
    results:seq![ValueType::I32],code:seq![Instr::LocalGet(0),Instr::LocalGet(1),Instr::IntegerStore(IntegerStoreKind::I32Store8,arg()),
    Instr::LocalGet(0),Instr::I32Const(1),Instr::I32Add,Instr::LocalSet(0),
    Instr::LocalGet(2),Instr::I32Const(1),Instr::I32Sub,Instr::ExtraControl(ExtraControlOp::LocalTee(2)),Instr::BrIf(lab()),
    Instr::LocalGet(0),Instr::End]}}
pub open spec fn fr(pc:nat,d:u32,v:u32,n:u32,u:u32,st:Store)->Frame {Frame{pc,locals:seq![Value::I32(d),Value::I32(v),Value::I32(n),Value::I32(u)],stack:Seq::empty(),store:st}}
pub open spec fn legal(st:Store)->bool {st.memories.len()>0 && st.memories[0].len()<=4294967296}
pub open spec fn byte_write(st:Store,i:nat,v:u32)->Store recommends legal(st),i<st.memories[0].len() {
    Store{memories:st.memories.update(0,st.memories[0].update(i as int,v as u8)),..st}
}
pub proof fn before(s:Frame,t:Frame,k:nat,out:Transition)
    requires wasm_step(f(),s)==Transition::Next(t),eval_steps(f(),t,k)==out,
    ensures eval_steps(f(),s,k+1)==out,
{assert(((k+1)-1) as nat==k);}
pub proof fn entry_store(d:u32,v:u32,n:u32,u:u32,st:Store)
    requires legal(st),
    ensures eval_steps(f(),fr(0,d,v,n,u,st),3)==if (d as nat)>=st.memories[0].len() {Transition::Trap(TrapKind::MemoryOutOfBounds,st)}
       else {Transition::Next(fr(3,d,v,n,u,byte_write(st,d as nat,v)))},
{
    let s=fr(0,d,v,n,u,st);let a=Frame{pc:1,stack:seq![Value::I32(d)],..s};
    let b=Frame{pc:2,stack:seq![Value::I32(d),Value::I32(v)],..s};
    assert(s.stack.push(Value::I32(d)) =~= a.stack);assert(a.stack.push(Value::I32(v)) =~= b.stack);
    assert(wasm_step(f(),s)==Transition::Next(a));assert(wasm_step(f(),a)==Transition::Next(b));
    if d as nat>=st.memories[0].len(){
        lemma_integer_store_oob(b,IntegerStoreKind::I32Store8,arg(),d as nat,v as u64);
        let err=Transition::Trap(TrapKind::MemoryOutOfBounds,st);
        assert(wasm_step(f(),b)==err);assert(eval_steps(f(),b,1)==err);before(a,b,1,err);before(s,a,2,err);
    } else {
        let mem=st.memories[0];let new=byte_write(st,d as nat,v);let end=fr(3,d,v,n,u,new);
        reveal(execute_integer_store);
        assert(((v as u64)>>0u64) as u8==v as u8) by(bit_vector);
        assert(store_le_width(mem,d as nat,1,v as u64).unwrap() =~= mem.update(d as int,v as u8)) by {
            let actual=store_le_width(mem,d as nat,1,v as u64).unwrap();
            assert forall|i:int| 0<=i<mem.len() implies #[trigger] actual[i]==mem.update(d as int,v as u8)[i] by {
                if i==d {assert(word_byte(v as u64,0)==v as u8);}
            }
        }
        assert(b.stack.subrange(0,0) =~= end.stack);assert(wasm_step(f(),b)==Transition::Next(end));
        assert(eval_steps(f(),end,0)==Transition::Next(end));before(b,end,0,Transition::Next(end));
        before(a,b,1,Transition::Next(end));before(s,a,2,Transition::Next(end));
    }
}
pub proof fn bump(d:u32,v:u32,n:u32,u:u32,st:Store)
    ensures eval_steps(f(),fr(3,d,v,n,u,st),4)==Transition::Next(fr(7,i32_add(d,1),v,n,u,st)),
{
    let s=fr(3,d,v,n,u,st);let a=Frame{pc:4,stack:seq![Value::I32(d)],..s};
    let b=Frame{pc:5,stack:seq![Value::I32(d),Value::I32(1)],..s};
    let c=Frame{pc:6,stack:seq![Value::I32(i32_add(d,1))],..s};let e=fr(7,i32_add(d,1),v,n,u,st);
    assert(s.stack.push(Value::I32(d)) =~= a.stack);assert(a.stack.push(Value::I32(1)) =~= b.stack);
    assert(b.stack.subrange(0,0).push(Value::I32(i32_add(d,1))) =~= c.stack);
    assert(c.stack.subrange(0,0) =~= e.stack);assert(s.locals.update(0,Value::I32(i32_add(d,1))) =~= e.locals);
    assert(eval_steps(f(),e,0)==Transition::Next(e));before(c,e,0,Transition::Next(e));before(b,c,1,Transition::Next(e));before(a,b,2,Transition::Next(e));before(s,a,3,Transition::Next(e));
}
pub proof fn tail(d:u32,v:u32,n:u32,u:u32,st:Store)
    ensures eval_steps(f(),fr(7,d,v,n,u,st),5)==Transition::Next(fr(if i32_sub(n,1)==0{12}else{0},d,v,i32_sub(n,1),u,st)),
{
    let s=fr(7,d,v,n,u,st);let k=i32_sub(n,1);let a=Frame{pc:8,stack:seq![Value::I32(n)],..s};
    let b=Frame{pc:9,stack:seq![Value::I32(n),Value::I32(1)],..s};let c=Frame{pc:10,stack:seq![Value::I32(k)],..s};
    let t=fr(11,d,v,k,u,st);let x=Frame{stack:seq![Value::I32(k)],..t};let end=fr(if k==0{12}else{0},d,v,k,u,st);
    assert(s.stack.push(Value::I32(n)) =~= a.stack);assert(a.stack.push(Value::I32(1)) =~= b.stack);
    assert(b.stack.subrange(0,0).push(Value::I32(k)) =~= c.stack);assert(c.locals.update(2,Value::I32(k)) =~= x.locals);
    lemma_local_tee_transition(f(),c,2);lemma_br_if_control(f(),x,lab(),k);
    assert(x.stack.subrange(0,0) =~= end.stack);
    if k!=0 {
        let pop=Frame{stack:Seq::empty(),..x};assert(x.stack.subrange(0,0) =~= pop.stack);
        assert(pop.stack.subrange(0,0) =~= pop.stack);assert(typed_values(pop.stack,lab().types));
        lemma_branch_transfer(pop,lab(),f().code.len());
        assert(pop.stack.subrange(0,0)+pop.stack.subrange(0,0) =~= end.stack);
        assert(branch(pop,lab(),f().code.len())==Transition::Next(end));
    }
    assert(wasm_step(f(),x)==Transition::Next(end));assert(eval_steps(f(),end,0)==Transition::Next(end));
    before(x,end,0,Transition::Next(end));before(c,x,1,Transition::Next(end));before(b,c,2,Transition::Next(end));before(a,b,3,Transition::Next(end));before(s,a,4,Transition::Next(end));
}
pub proof fn iteration(d:u32,v:u32,n:u32,u:u32,st:Store)
    requires legal(st),(d as nat)<st.memories[0].len(),
    ensures eval_steps(f(),fr(0,d,v,n,u,st),12)==Transition::Next(fr(if i32_sub(n,1)==0{12}else{0},
      i32_add(d,1),v,i32_sub(n,1),u,byte_write(st,d as nat,v))),
{
    entry_store(d,v,n,u,st);let next=byte_write(st,d as nat,v);bump(d,v,n,u,next);tail(i32_add(d,1),v,n,u,next);
    let s=fr(0,d,v,n,u,st);lemma_eval_concat(f(),s,3,4);lemma_eval_concat(f(),s,7,5);
}
pub open spec fn need(n:u32)->nat {if n==0{4294967296}else{n as nat}}
pub open spec fn after_count(n:u32,k:nat)->u32 recommends k<=need(n) {((need(n)-k)%4294967296) as u32}
pub open spec fn filled(st:Store,d:nat,k:nat,v:u32)->Store recommends legal(st) {
    Store{memories:st.memories.update(0,Seq::new(st.memories[0].len(),|i:int|
      if d<=i<d+k {v as u8}else{st.memories[0][i]})),..st}
}
pub proof fn filled_zero(st:Store,d:nat,v:u32)
    requires legal(st),
    ensures filled(st,d,0,v)==st,
{
    assert(filled(st,d,0,v).memories[0] =~= st.memories[0]);assert(filled(st,d,0,v).memories =~= st.memories);
}
pub proof fn append(st:Store,d:nat,k:nat,v:u32)
    requires legal(st),d+k<st.memories[0].len(),
    ensures legal(filled(st,d,k,v)),byte_write(filled(st,d,k,v),d+k,v)==filled(st,d,k+1,v),
{
    let a=filled(st,d,k,v);let b=byte_write(a,d+k,v);let c=filled(st,d,k+1,v);
    assert(b.memories[0] =~= c.memories[0]) by {assert forall|i:int| 0<=i<b.memories[0].len() implies #[trigger] b.memories[0][i]==c.memories[0][i] by {if i==d+k {} else if d<=i<d+k {} }}
    assert(b.memories =~= c.memories);
}
pub proof fn count_math(n:u32,k:nat)
    requires k<need(n),
    ensures i32_sub(after_count(n,k),1)==after_count(n,k+1),
      (i32_sub(after_count(n,k),1)==0)==(k+1==need(n)),
{
    if n==0 && k==0 {assert(after_count(n,0)==0u32);assert(after_count(n,1)==4294967295u32);}
    else {assert(0<need(n)-k<4294967296);assert(0<=need(n)-k-1<4294967296);}
}
pub proof fn reach(d:u32,v:u32,n:u32,u:u32,st:Store,k:nat)
    requires legal(st),k<=need(n),(d as nat)+k<=st.memories[0].len(),(d as nat)+k<=4294967295,
    ensures eval_steps(f(),fr(0,d,v,n,u,st),12*k)==Transition::Next(
       fr(if k==need(n){12}else{0},((d as nat)+k) as u32,v,after_count(n,k),u,filled(st,d as nat,k,v))),
    decreases k,
{
    if k==0 {filled_zero(st,d as nat,v);if n==0 {} else {} assert(after_count(n,0)==n);}
    else {
        let j=(k-1) as nat;reach(d,v,n,u,st,j);let prev=filled(st,d as nat,j,v);let a=((d as nat)+j) as u32;
        append(st,d as nat,j,v);count_math(n,j);
        assert((a as nat)==(d as nat)+j);assert(i32_add(a,1)==((d as nat)+k) as u32);
        iteration(a,v,after_count(n,j),u,prev);
        lemma_eval_concat(f(),fr(0,d,v,n,u,st),12*j,12);
        assert(12*j+12==12*k);
    }
}
pub proof fn returned(d:u32,v:u32,n:u32,u:u32,st:Store)
    requires legal(st),(d as nat)+need(n)<=st.memories[0].len(),(d as nat)+need(n)<=4294967295,
    ensures eval_steps(f(),fr(0,d,v,n,u,st),12*need(n)+2)==Transition::Return(
      seq![Value::I32(((d as nat)+need(n)) as u32)],filled(st,d as nat,need(n),v)),
{
    let k=need(n);reach(d,v,n,u,st,k);let a=((d as nat)+k) as u32;let out=filled(st,d as nat,k,v);
    let s=fr(12,a,v,0,u,out);let x=Frame{pc:13,stack:seq![Value::I32(a)],..s};let result=Transition::Return(x.stack,out);
    assert(after_count(n,k)==0u32);assert(s.stack.push(Value::I32(a)) =~= x.stack);
    assert(typed_values(x.stack,f().results));assert(wasm_step(f(),x)==result);
    assert(eval_steps(f(),x,1)==result);before(s,x,1,result);lemma_eval_concat(f(),fr(0,d,v,n,u,st),12*k,2);
}
pub proof fn first_oob(d:u32,v:u32,n:u32,u:u32,st:Store,k:nat)
    requires legal(st),k<need(n),(d as nat)+k==st.memories[0].len(),(d as nat)+k<=4294967295,
    ensures eval_steps(f(),fr(0,d,v,n,u,st),12*k+3)==Transition::Trap(TrapKind::MemoryOutOfBounds,filled(st,d as nat,k,v)),
{
    reach(d,v,n,u,st,k);let a=((d as nat)+k) as u32;let prev=filled(st,d as nat,k,v);
    assert(legal(prev));entry_store(a,v,after_count(n,k),u,prev);lemma_eval_concat(f(),fr(0,d,v,n,u,st),12*k,3);
}
pub proof fn outside(st:Store,d:nat,k:nat,v:u32)
    requires legal(st),d+k<=st.memories[0].len(),
    ensures filled(st,d,k,v).globals==st.globals,filled(st,d,k,v).memories.len()==st.memories.len(),
      forall|i:int| 0<=i<st.memories[0].len() ==> #[trigger] filled(st,d,k,v).memories[0][i]==
        (if d<=i<d+k{v as u8}else{st.memories[0][i]}),
      forall|m:int| 0<m<st.memories.len() ==> #[trigger] filled(st,d,k,v).memories[m]==st.memories[m],
{}
pub open spec fn sample()->Store {Store{memories:seq![seq![5u8,6u8],seq![7u8]],globals:seq![Global{value:Value::I32(8),mutable:true}]}}
pub proof fn sample_facts()
    ensures eval_steps(f(),fr(0,1,0x1234,0,73,sample()),12)==Transition::Next(fr(0,2,0x1234,0xffffffff,73,filled(sample(),1,1,0x1234))),
      eval_steps(f(),fr(0,1,0x1234,0,73,sample()),15)==Transition::Trap(TrapKind::MemoryOutOfBounds,filled(sample(),1,1,0x1234)),
      filled(sample(),1,1,0x1234).memories[0][0]==5u8,filled(sample(),1,1,0x1234).memories[0][1]==0x34u8,
      filled(sample(),1,1,0x1234).memories[1]==sample().memories[1],filled(sample(),1,1,0x1234).globals==sample().globals,
      eval_steps(f(),fr(0,1,0x1234,1,73,sample()),12)==Transition::Next(fr(12,2,0x1234,0,73,filled(sample(),1,1,0x1234))),
{
    reach(1,0x1234,0,73,sample(),1);first_oob(1,0x1234,0,73,sample(),1);outside(sample(),1,1,0x1234);
    reach(1,0x1234,1,73,sample(),1);assert(0x1234u32 as u8==0x34u8) by(bit_vector);
}
} // verus!
