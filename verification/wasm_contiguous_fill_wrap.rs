//! Complete closed form for the memory32 post-tested fill, including a full wrap. No executable allocation.
#[path="wasm_contiguous_fill.rs"] pub mod linear;
use linear::*;use linear::wasm::*;use vstd::prelude::*;
verus! {
pub open spec fn modulus()->nat {4294967296}
pub open spec fn next_ptr(d:u32,k:nat)->u32 {(((d as nat)+k)%modulus()) as u32}
pub open spec fn before_wrap(d:u32)->nat {(modulus()-d as nat) as nat}
pub open spec fn fits(st:Store,d:u32,k:nat)->bool {
    legal(st) && (k==0 || st.memories[0].len()==modulus() || (d as nat)+k<=st.memories[0].len())
}
pub open spec fn bytes_after(st:Store,d:u32,k:nat,v:u32)->Store recommends legal(st),k<=modulus() {
    let h=before_wrap(d);
    if k<h {filled(st,d as nat,k,v)} else {filled(filled(st,d as nat,h,v),0,(k-h) as nat,v)}
}
pub open spec fn endpoint(d:u32,n:u32,v:u32,u:u32,st:Store,k:nat)->Frame recommends legal(st),k<=need(n) {
    fr(if k==need(n){12}else{0},next_ptr(d,k),v,after_count(n,k),u,bytes_after(st,d,k,v))
}
pub proof fn wrapped(d:u32,n:u32,v:u32,u:u32,st:Store,k:nat)
    requires legal(st),st.memories[0].len()==modulus(),before_wrap(d)<=k<=need(n),
    ensures eval_steps(f(),fr(0,d,v,n,u,st),12*k)==Transition::Next(endpoint(d,n,v,u,st,k)),
{
    let m=modulus();let h=before_wrap(d);let j=(h-1) as nat;let left=(k-h) as nat;let rem=(need(n)-h) as nat;
    assert(h>0 && h<=m && h<=need(n) && need(n)<=m);assert((d as nat)+j==4294967295);assert((d as nat)+h==m);
    reach(d,v,n,u,st,j);let first=filled(st,d as nat,j,v);let second=filled(st,d as nat,h,v);
    append(st,d as nat,j,v);count_math(n,j);assert(legal(first));
    assert(i32_add(0xffffffffu32,1u32)==0u32) by(compute_only);
    iteration(0xffffffffu32,v,after_count(n,j),u,first);
    let s=fr(0,d,v,n,u,st);lemma_eval_concat(f(),s,12*j,12);assert(12*j+12==12*h);
    assert(0<=rem<m);assert(after_count(n,h)==rem as u32);
    let crossed=fr(if rem==0{12}else{0},0,v,rem as u32,u,second);
    assert(eval_steps(f(),s,12*h)==Transition::Next(crossed));
    assert(left<m);assert(next_ptr(d,k)==left as u32);
    if rem==0 {
        assert(left==0 && k==need(n));filled_zero(second,0,v);
    } else {
        assert(need(rem as u32)==rem);assert(legal(second));assert(second.memories[0].len()==m);
        reach(0,v,rem as u32,u,second,left);
        assert(after_count(rem as u32,left)==after_count(n,k));
        lemma_eval_concat(f(),s,12*h,12*left);assert(12*h+12*left==12*k);
    }
}
pub proof fn prefix(d:u32,n:u32,v:u32,u:u32,st:Store,k:nat)
    requires fits(st,d,k),k<=need(n),
    ensures eval_steps(f(),fr(0,d,v,n,u,st),12*k)==Transition::Next(endpoint(d,n,v,u,st,k)),
{
    if k==0 {filled_zero(st,d as nat,v);if n==0{}else{}assert(after_count(n,0)==n);}
    else if before_wrap(d)<=k {assert(st.memories[0].len()==modulus());wrapped(d,n,v,u,st,k);}
    else {
        assert((d as nat)+k<modulus());assert(next_ptr(d,k)==((d as nat)+k) as u32);
        reach(d,v,n,u,st,k);
    }
}
pub open spec fn available(st:Store,d:u32)->nat recommends legal(st) {
    if st.memories[0].len()<=d as nat{0}else{(st.memories[0].len()-d as nat) as nat}
}
pub open spec fn written(st:Store,d:u32,n:u32)->nat recommends legal(st) {
    let count=need(n);let space=available(st,d);
    if st.memories[0].len()==modulus() || count<=space{count}else{space}
}
pub open spec fn bounds(st:Store,d:u32,n:u32)->nat recommends legal(st) {
    let w=written(st,d,n);12*w+if w==need(n){2nat}else{3nat}
}
pub open spec fn outcome(st:Store,d:u32,n:u32,v:u32)->Transition recommends legal(st) {
    let w=written(st,d,n);let updated=bytes_after(st,d,w,v);
    if w==need(n){Transition::Return(seq![Value::I32(next_ptr(d,w))],updated)}else{Transition::Trap(TrapKind::MemoryOutOfBounds,updated)}
}
pub proof fn return_tail(d:u32,v:u32,u:u32,st:Store)
    ensures eval_steps(f(),fr(12,d,v,0,u,st),2)==Transition::Return(seq![Value::I32(d)],st),
{
    let s=fr(12,d,v,0,u,st);let x=Frame{pc:13,stack:seq![Value::I32(d)],..s};let result=Transition::Return(x.stack,st);
    assert(s.stack.push(Value::I32(d)) =~= x.stack);assert(typed_values(x.stack,f().results));assert(wasm_step(f(),x)==result);
    assert(eval_steps(f(),x,1)==result);before(s,x,1,result);
}
pub proof fn complete(st:Store,d:u32,n:u32,v:u32,u:u32)
    requires legal(st),
    ensures eval_steps(f(),fr(0,d,v,n,u,st),bounds(st,d,n))==outcome(st,d,n,v),
{
    let w=written(st,d,n);let count=need(n);let size=st.memories[0].len();let s=fr(0,d,v,n,u,st);
    assert(w<=count<=modulus());assert(fits(st,d,w));prefix(d,n,v,u,st,w);
    let updated=bytes_after(st,d,w,v);let dest=next_ptr(d,w);
    if w==count {
        assert(after_count(n,w)==0);return_tail(dest,v,u,updated);lemma_eval_concat(f(),s,12*w,2);
    } else {
        assert(size<modulus());assert(w<before_wrap(d));assert(legal(updated));assert(updated.memories[0].len()==size);
        if d as nat>=size {assert(w==0);} else {assert((d as nat)+w==size);}
        assert(dest as nat>=size);entry_store(dest,v,after_count(n,w),u,updated);lemma_eval_concat(f(),s,12*w,3);
    }
}
pub open spec fn touched(d:u32,k:nat,i:int)->bool {
    let h=before_wrap(d);
    if k<h {d as int<=i<(d as nat)+k} else {i>=d as int || (0<=i<k-h)}
}
pub proof fn frames(st:Store,d:u32,k:nat,v:u32)
    requires fits(st,d,k),k<=modulus(),
    ensures bytes_after(st,d,k,v).globals==st.globals,bytes_after(st,d,k,v).memories.len()==st.memories.len(),
      forall|j:int| 0<j<st.memories.len() ==> #[trigger] bytes_after(st,d,k,v).memories[j]==st.memories[j],
      forall|i:int| 0<=i<st.memories[0].len() ==> #[trigger] bytes_after(st,d,k,v).memories[0][i]==
         (if touched(d,k,i){v as u8}else{st.memories[0][i]}),
{
    let h=before_wrap(d);if k<h {
        if k==0{filled_zero(st,d as nat,v);}else{outside(st,d as nat,k,v);}
    }else{
        assert(st.memories[0].len()==modulus());let mid=filled(st,d as nat,h,v);outside(st,d as nat,h,v);
        assert(legal(mid));outside(mid,0,(k-h) as nat,v);
    }
}
pub proof fn distinct_address(d:u32,i:nat,j:nat)
    requires i<j<modulus(),
    ensures next_ptr(d,i)!=next_ptr(d,j),
{
    let a=(d as nat)+i;let b=(d as nat)+j;let m=modulus();assert(a<b<2*m);
    if a>=m {assert(a%m==a-m);assert(b%m==b-m);}
    else if b>=m {assert(a%m==a);assert(b%m==b-m);assert(b-m<a);}
    else {assert(a%m==a);assert(b%m==b);}
}
pub open spec fn visit(d:u32,address:u32)->nat {
    if address>=d{(address as int-d as int) as nat}else{(modulus()-d as int+address as int) as nat}
}
pub proof fn full_cycle_once(d:u32,address:u32)
    ensures visit(d,address)<modulus(),next_ptr(d,visit(d,address))==address,
      forall|j:nat| j<modulus() && j!=visit(d,address) ==> #[trigger] next_ptr(d,j)!=address,
{
    let i=visit(d,address);let m=modulus();if address<d {assert((d as nat)+i==m+address as nat);}
    assert(i<m);assert(next_ptr(d,i)==address);
    assert forall|j:nat| j<m && j!=i implies #[trigger] next_ptr(d,j)!=address by {
        if j<i {distinct_address(d,j,i);} else {distinct_address(d,i,j);}
    }
}
pub open spec fn full()->Store {Store{memories:seq![Seq::new(modulus(),|_:int|9u8),seq![3u8]],globals:Seq::empty()}}
pub proof fn examples()
    ensures written(full(),0xffffffffu32,2)==2,next_ptr(0xffffffffu32,2)==1,
      bytes_after(full(),0xffffffffu32,2,0x1234).memories[0][0]==0x34u8,
      bytes_after(full(),0xffffffffu32,2,0x1234).memories[0][4294967295]==0x34u8,
      bytes_after(full(),0xffffffffu32,2,0x1234).memories[0][1]==9u8,
      written(full(),3,0)==modulus(),next_ptr(3,modulus())==3,
      forall|i:int| 0<=i<modulus() ==> #[trigger] bytes_after(full(),3,modulus(),5).memories[0][i]==5u8,
      written(sample(),100,0)==0, outcome(sample(),100,0,4)==Transition::Trap(TrapKind::MemoryOutOfBounds,sample()),
{
    assert(legal(full()));frames(full(),0xffffffffu32,2,0x1234);frames(full(),3,modulus(),5);
    let w=bytes_after(full(),0xffffffffu32,2,0x1234);
    assert(full().memories.len()==2 && full().memories[0].len()==modulus());
    assert(before_wrap(0xffffffffu32)==1);
    assert(touched(0xffffffffu32,2,0));assert(touched(0xffffffffu32,2,4294967295));assert(!touched(0xffffffffu32,2,1));
    assert(0x1234u32 as u8==0x34u8) by(bit_vector);
    assert(w.memories[0][0]==0x1234u32 as u8);assert(w.memories[0][4294967295]==0x1234u32 as u8);
    assert(w.memories[0][1]==full().memories[0][1]);

    assert forall|i:int| 0<=i<modulus() implies #[trigger] bytes_after(full(),3,modulus(),5).memories[0][i]==5u8 by {
        assert(touched(3,modulus(),i));
    }
    filled_zero(sample(),100,4);
}
} // verus!
