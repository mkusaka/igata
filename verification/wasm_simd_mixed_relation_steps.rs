//! Independent mixed scalar/vector source frame lift for pure vector relations.
//! Includes a concrete source-level float scalar splat -> vector arithmetic
//! composition. Not a native/actual shared runtime frame or resource proof.
#[path="wasm_simd_float_scalar_steps.rs"]
pub mod wasm_simd_float_scalar_steps;
use vstd::prelude::*;
use wasm_simd_float_scalar_steps::*;
use wasm_simd_float_scalar_steps::wasm_simd_float::*;
use wasm_simd_float_scalar_steps::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_scalar_steps::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub ghost enum MixedRelationStep<S>{Next(MixedFloatFrame<S>),InvalidShape,OutsideProvenDomain,RejectedChoice}
pub open spec fn mixed_valid_vec(x:MixedFloatValue)->bool{match x{MixedFloatValue::Vector(v)=>float_vec_valid(v),_=>false}}
pub open spec fn mixed_vec_value(x:MixedFloatValue)->Seq<u8>{match x{MixedFloatValue::Vector(v)=>v,_=>Seq::empty()}}
pub open spec fn mixed_relation_shape<S>(s:MixedFloatFrame<S>,n:nat)->bool{
    1<=n<=3&&s.stack.len()>=n&&forall |i:int|0<=i<n==>mixed_valid_vec(#[trigger] s.stack[(s.stack.len()-n) as int+i])
}
pub open spec fn mixed_relation_args<S>(s:MixedFloatFrame<S>,n:nat)->Option<Seq<Seq<u8>>>{
    if !mixed_relation_shape(s,n){None}else{Some(Seq::new(n,|i:int|mixed_vec_value(s.stack[(s.stack.len()-n) as int+i])))}
}
pub open spec fn mixed_relation_next<S>(s:MixedFloatFrame<S>,n:nat,out:Seq<u8>)->MixedFloatFrame<S>{
    MixedFloatFrame{pc:s.pc+1,stack:s.stack.subrange(0,(s.stack.len()-n) as int).push(MixedFloatValue::Vector(out)),..s}
}
pub open spec fn mixed_relation_apply<S>(s:MixedFloatFrame<S>,n:nat,supported:spec_fn(Seq<Seq<u8>>)->bool,allowed:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)->MixedRelationStep<S>{
    match mixed_relation_args(s,n){None=>MixedRelationStep::InvalidShape,Some(args)=>{
        if !supported(args){MixedRelationStep::OutsideProvenDomain}
        else if !float_vec_valid(out)||!allowed(args,out){MixedRelationStep::RejectedChoice}
        else{MixedRelationStep::Next(mixed_relation_next(s,n,out))}
    }}
}
pub proof fn lemma_mixed_relation_pair_args<S>(s:MixedFloatFrame<S>,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==MixedFloatValue::Vector(a),s.stack.last()==MixedFloatValue::Vector(b),float_vec_valid(a),float_vec_valid(b),
    ensures mixed_relation_shape(s,2),mixed_relation_args(s,2)==Some(seq![a,b]),
{
    assert forall |i:int|0<=i<2 implies mixed_valid_vec(#[trigger] s.stack[(s.stack.len()-2) as int+i]) by{if i==0{}else{assert(i==1);}}
    let args=mixed_relation_args(s,2).unwrap();assert(args =~= seq![a,b])by{assert forall |i:int|0<=i<2 implies #[trigger] args[i]==seq![a,b][i] by{if i==0{}else{assert(i==1);}}}
}
pub proof fn lemma_mixed_relation_success<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,out:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),p(args),float_vec_valid(out),r(args,out),
    ensures mixed_relation_apply(s,n,p,r,out)==MixedRelationStep::Next(mixed_relation_next(s,n,out)),
        ({let next=mixed_relation_next(s,n,out);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-n+1&&next.stack.last()==MixedFloatValue::Vector(out)&&forall |k:int|0<=k<s.stack.len()-n==>#[trigger] next.stack[k]==s.stack[k]}),
{
    let next=mixed_relation_next(s,n,out);let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);
    assert forall |k:int|0<=k<s.stack.len()-n implies #[trigger] next.stack[k]==s.stack[k] by{assert(next.stack[k]==prefix[k]);}
}
pub proof fn lemma_mixed_relation_distinct<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,x:Seq<u8>,y:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),p(args),float_vec_valid(x),float_vec_valid(y),x!=y,r(args,x),r(args,y),
    ensures mixed_relation_apply(s,n,p,r,x)!=mixed_relation_apply(s,n,p,r,y),
{
    lemma_mixed_relation_success(s,n,p,r,args,x);lemma_mixed_relation_success(s,n,p,r,args,y);
    assert(mixed_relation_next(s,n,x).stack.last()!=mixed_relation_next(s,n,y).stack.last());
}
pub proof fn lemma_mixed_relation_invalid<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires mixed_relation_args(s,n).is_none(),
    ensures mixed_relation_apply(s,n,p,r,out)==MixedRelationStep::InvalidShape,
{}
pub proof fn lemma_mixed_relation_outside<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,out:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),!p(args),
    ensures mixed_relation_apply(s,n,p,r,out)==MixedRelationStep::OutsideProvenDomain,
{}
pub proof fn lemma_mixed_relation_rejected<S>(s:MixedFloatFrame<S>,n:nat,p:spec_fn(Seq<Seq<u8>>)->bool,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,args:Seq<Seq<u8>>,out:Seq<u8>)
    requires mixed_relation_args(s,n)==Some(args),p(args),!float_vec_valid(out)||!r(args,out),
    ensures mixed_relation_apply(s,n,p,r,out)==MixedRelationStep::RejectedChoice,
{}
pub open spec fn mixed_arithmetic_relation(profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic)->spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool{
    |args:Seq<Seq<u8>>,out:Seq<u8>|args.len()==2&&vec_arithmetic_allowed(profile,fmt,op,args[0],args[1],out)
}
pub open spec fn mixed_arithmetic_supported()->spec_fn(Seq<Seq<u8>>)->bool{|args:Seq<Seq<u8>>|true}
pub open spec fn mixed_arithmetic_step<S>(s:MixedFloatFrame<S>,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,out:Seq<u8>)->MixedRelationStep<S>{
    mixed_relation_apply(s,2,mixed_arithmetic_supported(),mixed_arithmetic_relation(profile,fmt,op),out)
}
pub proof fn lemma_mixed_arithmetic_step<S>(s:MixedFloatFrame<S>,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==MixedFloatValue::Vector(a),s.stack.last()==MixedFloatValue::Vector(b),float_vec_valid(a),float_vec_valid(b),
    ensures mixed_arithmetic_step(s,profile,fmt,op,vec_arithmetic(fmt,op,a,b))==MixedRelationStep::Next(mixed_relation_next(s,2,vec_arithmetic(fmt,op,a,b))),
{
    lemma_mixed_relation_pair_args(s,a,b);lemma_vec_arithmetic_total(profile,fmt,op,a,b);
    lemma_mixed_relation_success(s,2,mixed_arithmetic_supported(),mixed_arithmetic_relation(profile,fmt,op),seq![a,b],vec_arithmetic(fmt,op,a,b));
}
pub proof fn lemma_mixed_splat_arithmetic_composition<S>(s:MixedFloatFrame<S>,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,v:FloatBits)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==MixedFloatValue::Vector(a),s.stack.last()==MixedFloatValue::Float(v),float_vec_valid(a),float_format(v)==fmt,
    ensures ({let b=float_scalar_splat(v);let out=vec_arithmetic(fmt,op,a,b);let inst=MixedFloatInstruction::Splat{fmt};let mid=mixed_float_next(s,inst,MixedFloatValue::Vector(b));let next=mixed_relation_next(mid,2,out);
        mixed_float_step(s,inst)==MixedFloatStep::Next(mid)&&mixed_arithmetic_step(mid,profile,fmt,op,out)==MixedRelationStep::Next(next)&&next.pc==s.pc+2&&next.store==s.store&&next.locals==s.locals&&next.stack.len()==s.stack.len()-1&&next.stack.last()==MixedFloatValue::Vector(out)&&forall |k:int|0<=k<s.stack.len()-2==>#[trigger] next.stack[k]==s.stack[k]}),
{
    let b=float_scalar_splat(v);let out=vec_arithmetic(fmt,op,a,b);let inst=MixedFloatInstruction::Splat{fmt};let mid=mixed_float_next(s,inst,MixedFloatValue::Vector(b));let next=mixed_relation_next(mid,2,out);
    lemma_float_scalar_splat(v);lemma_mixed_float_splat_step(s,fmt,v);lemma_mixed_float_success(s,inst,MixedFloatValue::Vector(b));
    assert(mid.stack[(mid.stack.len()-2) as int]==MixedFloatValue::Vector(a));
    lemma_mixed_arithmetic_step(mid,profile,fmt,op,a,b);
    lemma_mixed_relation_pair_args(mid,a,b);lemma_vec_arithmetic_total(profile,fmt,op,a,b);
    lemma_mixed_relation_success(mid,2,mixed_arithmetic_supported(),mixed_arithmetic_relation(profile,fmt,op),seq![a,b],out);
    assert forall |k:int|0<=k<s.stack.len()-2 implies #[trigger] next.stack[k]==s.stack[k] by{assert(next.stack[k]==mid.stack[k]);assert(mid.stack[k]==s.stack[k]);}
}
}
