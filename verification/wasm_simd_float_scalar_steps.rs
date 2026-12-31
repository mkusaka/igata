//! Independent mixed float-scalar/vector source projection of float SIMD lane ops.
//! No actual mixed native frame, refs, dispatcher mapping, or resource claim.
#[path="wasm_simd_float.rs"]
pub mod wasm_simd_float;
use vstd::prelude::*;
use wasm_simd_float::*;
use wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
pub open spec fn float_scalar_splat(v:FloatBits)->Seq<u8>{pack_float_values(float_format(v),|i:nat|v)}
pub proof fn lemma_float_scalar_splat(v:FloatBits)
    ensures float_vec_valid(float_scalar_splat(v)),
        forall |i:nat|(i+1)*float_width(float_format(v))<=16==>#[trigger] float_lane(float_scalar_splat(v),float_format(v),i)==v,
{
    let fmt=float_format(v);lemma_pack_float_value(fmt,|j:nat|v,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies #[trigger] float_lane(float_scalar_splat(v),fmt,i)==v by{lemma_pack_float_value(fmt,|j:nat|v,i);}
}
pub open spec fn float_scalar_replace(a:Seq<u8>,fmt:FloatFormat,i:nat,v:FloatBits)->Option<Seq<u8>>{
    if !float_lane_valid(a,fmt,i)||float_format(v)!=fmt{None}else{store_le_width(a,i*float_width(fmt),float_width(fmt),float_raw(v))}
}
pub proof fn lemma_float_scalar_replace_exact(a:Seq<u8>,fmt:FloatFormat,i:nat,v:FloatBits)
    requires float_lane_valid(a,fmt,i),float_format(v)==fmt,
    ensures float_scalar_replace(a,fmt,i,v).is_some(),float_vec_valid(float_scalar_replace(a,fmt,i,v).unwrap()),float_lane(float_scalar_replace(a,fmt,i,v).unwrap(),fmt,i)==v,
        forall |k:int|0<=k<16&&(k<i*float_width(fmt)||k>=(i+1)*float_width(fmt))==>#[trigger] float_scalar_replace(a,fmt,i,v).unwrap()[k]==a[k],
{
    let w=float_width(fmt);let start=i*w;assert(start+w==(i+1)*w)by(nonlinear_arith)requires start==i*w;lemma_le_width_roundtrip(a,start,w,float_raw(v));lemma_float_raw_roundtrip(v);
}
pub proof fn lemma_float_scalar_replace_other_lane(a:Seq<u8>,fmt:FloatFormat,i:nat,j:nat,v:FloatBits)
    requires float_lane_valid(a,fmt,i),float_lane_valid(a,fmt,j),i!=j,float_format(v)==fmt,
    ensures float_lane(float_scalar_replace(a,fmt,i,v).unwrap(),fmt,j)==float_lane(a,fmt,j),
{
    lemma_float_scalar_replace_exact(a,fmt,i,v);let out=float_scalar_replace(a,fmt,i,v).unwrap();let w=float_width(fmt);let start=j*w;
    assert(start+w==(j+1)*w)by(nonlinear_arith)requires start==j*w;
    if j<i{assert(start+w<=i*w)by(nonlinear_arith)requires j<i,w>0,start==j*w;}
    else{assert(start>=(i+1)*w)by(nonlinear_arith)requires j>i,w>0,start==j*w;}
    assert forall |k:nat|start<=k<start+w implies a[k as int]==#[trigger] out[k as int] by{assert(k<i*w||k>=(i+1)*w);}
    lemma_float_load_equal_span(a,out,start,w);
}
pub ghost enum MixedFloatValue{Int(Value),Float(FloatBits),Vector(Seq<u8>)}
pub ghost struct MixedFloatFrame<S>{pub pc:nat,pub locals:Seq<MixedFloatValue>,pub stack:Seq<MixedFloatValue>,pub store:S}
pub ghost enum MixedFloatInstruction{Splat{fmt:FloatFormat},Extract{fmt:FloatFormat,i:nat},Replace{fmt:FloatFormat,i:nat}}
pub ghost enum MixedFloatStep<S>{Next(MixedFloatFrame<S>),Invalid}
pub open spec fn mixed_float_arity(op:MixedFloatInstruction)->nat{match op{MixedFloatInstruction::Replace{..}=>2,_=>1}}
pub open spec fn mixed_float_output<S>(s:MixedFloatFrame<S>,op:MixedFloatInstruction)->Option<MixedFloatValue>{
    if s.stack.len()<mixed_float_arity(op){None}else{match op{
        MixedFloatInstruction::Splat{fmt}=>match s.stack.last(){MixedFloatValue::Float(v)=>if float_format(v)==fmt{Some(MixedFloatValue::Vector(float_scalar_splat(v)))}else{None},_=>None},
        MixedFloatInstruction::Extract{fmt,i}=>match s.stack.last(){MixedFloatValue::Vector(a)=>if float_lane_valid(a,fmt,i){Some(MixedFloatValue::Float(float_lane(a,fmt,i)))}else{None},_=>None},
        MixedFloatInstruction::Replace{fmt,i}=>match(s.stack[(s.stack.len()-2) as int],s.stack.last()){
            (MixedFloatValue::Vector(a),MixedFloatValue::Float(v))=>match float_scalar_replace(a,fmt,i,v){Some(out)=>Some(MixedFloatValue::Vector(out)),None=>None},_=>None,
        },
    }}
}
pub open spec fn mixed_float_next<S>(s:MixedFloatFrame<S>,op:MixedFloatInstruction,out:MixedFloatValue)->MixedFloatFrame<S>{
    MixedFloatFrame{pc:s.pc+1,stack:s.stack.subrange(0,(s.stack.len()-mixed_float_arity(op)) as int).push(out),..s}
}
pub open spec fn mixed_float_step<S>(s:MixedFloatFrame<S>,op:MixedFloatInstruction)->MixedFloatStep<S>{
    match mixed_float_output(s,op){None=>MixedFloatStep::Invalid,Some(out)=>MixedFloatStep::Next(mixed_float_next(s,op,out))}
}
pub proof fn lemma_mixed_float_success<S>(s:MixedFloatFrame<S>,op:MixedFloatInstruction,out:MixedFloatValue)
    requires mixed_float_output(s,op)==Some(out),
    ensures mixed_float_step(s,op)==MixedFloatStep::Next(mixed_float_next(s,op,out)),
        ({let n=mixed_float_arity(op);let next=mixed_float_next(s,op,out);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-n+1&&next.stack.last()==out&&forall |k:int|0<=k<s.stack.len()-n==>#[trigger] next.stack[k]==s.stack[k]}),
{
    let n=mixed_float_arity(op);let next=mixed_float_next(s,op,out);let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);
    assert forall |k:int|0<=k<s.stack.len()-n implies #[trigger] next.stack[k]==s.stack[k] by{assert(next.stack[k]==prefix[k]);}
}
pub proof fn lemma_mixed_float_splat_step<S>(s:MixedFloatFrame<S>,fmt:FloatFormat,v:FloatBits)
    requires s.stack.len()>0,s.stack.last()==MixedFloatValue::Float(v),float_format(v)==fmt,
    ensures mixed_float_step(s,MixedFloatInstruction::Splat{fmt})==MixedFloatStep::Next(mixed_float_next(s,MixedFloatInstruction::Splat{fmt},MixedFloatValue::Vector(float_scalar_splat(v)))),
{lemma_float_scalar_splat(v);lemma_mixed_float_success(s,MixedFloatInstruction::Splat{fmt},MixedFloatValue::Vector(float_scalar_splat(v)));}
pub proof fn lemma_mixed_float_extract_step<S>(s:MixedFloatFrame<S>,fmt:FloatFormat,i:nat,a:Seq<u8>)
    requires s.stack.len()>0,s.stack.last()==MixedFloatValue::Vector(a),float_lane_valid(a,fmt,i),
    ensures mixed_float_step(s,MixedFloatInstruction::Extract{fmt,i})==MixedFloatStep::Next(mixed_float_next(s,MixedFloatInstruction::Extract{fmt,i},MixedFloatValue::Float(float_lane(a,fmt,i)))),
{lemma_mixed_float_success(s,MixedFloatInstruction::Extract{fmt,i},MixedFloatValue::Float(float_lane(a,fmt,i)));}
pub proof fn lemma_mixed_float_replace_step<S>(s:MixedFloatFrame<S>,fmt:FloatFormat,i:nat,a:Seq<u8>,v:FloatBits)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==MixedFloatValue::Vector(a),s.stack.last()==MixedFloatValue::Float(v),float_lane_valid(a,fmt,i),float_format(v)==fmt,
    ensures mixed_float_step(s,MixedFloatInstruction::Replace{fmt,i})==MixedFloatStep::Next(mixed_float_next(s,MixedFloatInstruction::Replace{fmt,i},MixedFloatValue::Vector(float_scalar_replace(a,fmt,i,v).unwrap()))),
{lemma_float_scalar_replace_exact(a,fmt,i,v);lemma_mixed_float_success(s,MixedFloatInstruction::Replace{fmt,i},MixedFloatValue::Vector(float_scalar_replace(a,fmt,i,v).unwrap()));}
pub proof fn lemma_mixed_float_invalid<S>(s:MixedFloatFrame<S>,op:MixedFloatInstruction)
    requires mixed_float_output(s,op).is_none(),
    ensures mixed_float_step(s,op)==MixedFloatStep::Invalid,
{}
}
