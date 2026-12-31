//! Independent unary SIMD integral and i32-conversion relation projection.
//! Abstract store S is preserved exactly; this is not a native/mixed frame.
//! Unsupported ordinary relaxed-trunc exceptional cases are outside proof domain.
#[path="wasm_simd_float_relaxed_trunc.rs"]
pub mod wasm_simd_float_relaxed_trunc;
use vstd::prelude::*;
use wasm_simd_float_relaxed_trunc::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::*;
use wasm_simd_float_relaxed_trunc::wasm_simd_float_int_convert::wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub ghost struct NumericVecFrame<S>{pub pc:nat,pub locals:Seq<Seq<u8>>,pub stack:Seq<Seq<u8>>,pub store:S}
pub ghost enum NumericVecTransition<S>{Next(NumericVecFrame<S>),InvalidShape,OutsideProvenDomain,RejectedChoice}
pub ghost enum NumericVecInstruction{Integral{profile:FloatProfile,fmt:FloatFormat,round:IntegralRound},TruncSat{fmt:FloatFormat,signed:bool},ConvertI32{fmt:FloatFormat,signed:bool},RelaxedTrunc{profile:FloatProfile,cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool}}
pub open spec fn numeric_vec_arg<S>(s:NumericVecFrame<S>)->Option<Seq<u8>>{
    if s.stack.len()==0||!float_vec_valid(s.stack.last()){None}else{Some(s.stack.last())}
}
pub open spec fn numeric_vec_supported(op:NumericVecInstruction,a:Seq<u8>)->bool{
    match op{NumericVecInstruction::RelaxedTrunc{profile,cfg,fmt,signed}=>vec_relaxed_trunc_supported(profile,cfg,fmt,signed,a),_=>true}
}
pub open spec fn numeric_vec_allowed(op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)->bool{
    match op{
        NumericVecInstruction::Integral{profile,fmt,round}=>vec_integral_allowed(profile,fmt,round,a,out),
        NumericVecInstruction::TruncSat{fmt,signed}=>vec_trunc_sat_i32_allowed(fmt,signed,a,out),
        NumericVecInstruction::ConvertI32{fmt,signed}=>vec_convert_i32_allowed(fmt,signed,a,out),
        NumericVecInstruction::RelaxedTrunc{profile,cfg,fmt,signed}=>vec_relaxed_trunc_allowed(profile,cfg,fmt,signed,a,out),
    }
}
pub open spec fn numeric_vec_next<S>(s:NumericVecFrame<S>,out:Seq<u8>)->NumericVecFrame<S>{
    NumericVecFrame{pc:s.pc+1,stack:s.stack.subrange(0,(s.stack.len()-1) as int).push(out),..s}
}
pub open spec fn numeric_vec_step<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,out:Seq<u8>)->NumericVecTransition<S>{
    match numeric_vec_arg(s){None=>NumericVecTransition::InvalidShape,Some(a)=>{
        if !numeric_vec_supported(op,a){NumericVecTransition::OutsideProvenDomain}
        else if !float_vec_valid(out)||!numeric_vec_allowed(op,a,out){NumericVecTransition::RejectedChoice}
        else{NumericVecTransition::Next(numeric_vec_next(s,out))}
    }}
}
pub proof fn lemma_numeric_vec_success<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),float_vec_valid(out),numeric_vec_allowed(op,a,out),
    ensures numeric_vec_step(s,op,out)==NumericVecTransition::Next(numeric_vec_next(s,out)),
        ({let next=numeric_vec_next(s,out);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()&&next.stack.last()==out&&forall |i:int|0<=i<s.stack.len()-1==>#[trigger] next.stack[i]==s.stack[i]}),
{
    let next=numeric_vec_next(s,out);let prefix=s.stack.subrange(0,(s.stack.len()-1) as int);
    assert forall |i:int|0<=i<s.stack.len()-1 implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_numeric_vec_invalid<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,out:Seq<u8>)
    requires numeric_vec_arg(s).is_none(),
    ensures numeric_vec_step(s,op,out)==NumericVecTransition::InvalidShape,
{}
pub proof fn lemma_numeric_vec_outside<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),!numeric_vec_supported(op,a),
    ensures numeric_vec_step(s,op,out)==NumericVecTransition::OutsideProvenDomain,
{}
pub proof fn lemma_numeric_vec_rejected<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),!float_vec_valid(out)||!numeric_vec_allowed(op,a,out),
    ensures numeric_vec_step(s,op,out)==NumericVecTransition::RejectedChoice,
{}
pub proof fn lemma_numeric_vec_distinct<S>(s:NumericVecFrame<S>,op:NumericVecInstruction,a:Seq<u8>,x:Seq<u8>,y:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),numeric_vec_supported(op,a),float_vec_valid(x),float_vec_valid(y),x!=y,numeric_vec_allowed(op,a,x),numeric_vec_allowed(op,a,y),
    ensures numeric_vec_step(s,op,x)!=numeric_vec_step(s,op,y),
{
    lemma_numeric_vec_success(s,op,a,x);lemma_numeric_vec_success(s,op,a,y);assert(numeric_vec_next(s,x).stack.last()!=numeric_vec_next(s,y).stack.last());
}
pub proof fn lemma_numeric_integral_step<S>(s:NumericVecFrame<S>,profile:FloatProfile,fmt:FloatFormat,round:IntegralRound,a:Seq<u8>,out:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),vec_integral_allowed(profile,fmt,round,a,out),
    ensures numeric_vec_step(s,NumericVecInstruction::Integral{profile,fmt,round},out)==NumericVecTransition::Next(numeric_vec_next(s,out)),
{lemma_numeric_vec_success(s,NumericVecInstruction::Integral{profile,fmt,round},a,out);}
pub proof fn lemma_numeric_trunc_sat_step<S>(s:NumericVecFrame<S>,fmt:FloatFormat,signed:bool,a:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),
    ensures numeric_vec_step(s,NumericVecInstruction::TruncSat{fmt,signed},vec_trunc_sat_i32(fmt,signed,a))==NumericVecTransition::Next(numeric_vec_next(s,vec_trunc_sat_i32(fmt,signed,a))),
{lemma_vec_trunc_sat_i32_total(fmt,signed,a);lemma_numeric_vec_success(s,NumericVecInstruction::TruncSat{fmt,signed},a,vec_trunc_sat_i32(fmt,signed,a));}
pub proof fn lemma_numeric_convert_step<S>(s:NumericVecFrame<S>,fmt:FloatFormat,signed:bool,a:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),
    ensures numeric_vec_step(s,NumericVecInstruction::ConvertI32{fmt,signed},vec_convert_i32(fmt,signed,a))==NumericVecTransition::Next(numeric_vec_next(s,vec_convert_i32(fmt,signed,a))),
{lemma_vec_convert_i32_total(fmt,signed,a);lemma_numeric_vec_success(s,NumericVecInstruction::ConvertI32{fmt,signed},a,vec_convert_i32(fmt,signed,a));}
pub proof fn lemma_numeric_relaxed_trunc_step<S>(s:NumericVecFrame<S>,profile:FloatProfile,cfg:RelaxedTruncConfig,fmt:FloatFormat,signed:bool,a:Seq<u8>)
    requires numeric_vec_arg(s)==Some(a),vec_relaxed_trunc_supported(profile,cfg,fmt,signed,a),
    ensures numeric_vec_step(s,NumericVecInstruction::RelaxedTrunc{profile,cfg,fmt,signed},vec_trunc_sat_i32(fmt,signed,a))==NumericVecTransition::Next(numeric_vec_next(s,vec_trunc_sat_i32(fmt,signed,a))),
{lemma_vec_relaxed_trunc_total_unique(profile,cfg,fmt,signed,a);lemma_numeric_vec_success(s,NumericVecInstruction::RelaxedTrunc{profile,cfg,fmt,signed},a,vec_trunc_sat_i32(fmt,signed,a));}
}
