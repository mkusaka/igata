//! Independent vector-only float SIMD sign/compare/minmax relation projection.
//! Unsupported relaxed ordinary NaN domains are not invalid Wasm operations:
//! they are explicitly outside this proof cut, distinct from rejected output.
#[path="wasm_simd_float_relaxed_minmax.rs"]
pub mod wasm_simd_float_relaxed_minmax;
use vstd::prelude::*;
use wasm_simd_float_relaxed_minmax::*;
use wasm_simd_float_relaxed_minmax::wasm_simd_float_misc_whole::*;
use wasm_simd_float_relaxed_minmax::wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_relaxed_minmax::wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub ghost enum FloatMiscInstruction{Sign{fmt:FloatFormat,sign_op:FloatVecSign},Compare{fmt:FloatFormat,compare_op:FloatCompare},MinMax{profile:FloatProfile,fmt:FloatFormat,op:FloatMinMax},RelaxedMinMax{profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax}}
pub ghost enum FloatMiscStep{Next(FloatVecFrame),InvalidShape,OutsideProvenDomain,RejectedChoice}
pub open spec fn float_misc_arity(op:FloatMiscInstruction)->nat{match op{FloatMiscInstruction::Sign{..}=>1,_=>2}}
pub open spec fn float_misc_args(s:FloatVecFrame,op:FloatMiscInstruction)->Option<Seq<Seq<u8>>>{
    let n=float_misc_arity(op);let l=s.stack.len();
    if l<n{None}else if n==1{let a=s.stack.last();if float_vec_valid(a){Some(seq![a])}else{None}}
    else{let a=s.stack[(l-2) as int];let b=s.stack.last();if float_vec_valid(a)&&float_vec_valid(b){Some(seq![a,b])}else{None}}
}
pub open spec fn float_misc_supported(op:FloatMiscInstruction,args:Seq<Seq<u8>>)->bool{
    match op{FloatMiscInstruction::RelaxedMinMax{profile,cfg,fmt,op:r}=>args.len()==2&&vec_relaxed_minmax_supported(profile,cfg,fmt,r,args[0],args[1]),_=>true}
}
pub open spec fn float_misc_allowed(op:FloatMiscInstruction,args:Seq<Seq<u8>>,out:Seq<u8>)->bool{
    match op{
        FloatMiscInstruction::Sign{fmt,sign_op:r}=>args.len()==1&&vec_sign_allowed(fmt,r,args[0],out),
        FloatMiscInstruction::Compare{fmt,compare_op:r}=>args.len()==2&&vec_float_compare_allowed(fmt,r,args[0],args[1],out),
        FloatMiscInstruction::MinMax{profile,fmt,op:r}=>args.len()==2&&vec_minmax_allowed(profile,fmt,r,args[0],args[1],out),
        FloatMiscInstruction::RelaxedMinMax{profile,cfg,fmt,op:r}=>args.len()==2&&vec_relaxed_minmax_allowed(profile,cfg,fmt,r,args[0],args[1],out),
    }
}
pub open spec fn float_misc_next(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>)->FloatVecFrame{
    FloatVecFrame{pc:s.pc+1,stack:s.stack.subrange(0,(s.stack.len()-float_misc_arity(op)) as int).push(out),..s}
}
pub open spec fn float_misc_step(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>)->FloatMiscStep{
    match float_misc_args(s,op){None=>FloatMiscStep::InvalidShape,Some(args)=>{
        if !float_misc_supported(op,args){FloatMiscStep::OutsideProvenDomain}
        else if !float_vec_valid(out)||!float_misc_allowed(op,args,out){FloatMiscStep::RejectedChoice}
        else{FloatMiscStep::Next(float_misc_next(s,op,out))}
    }}
}
pub proof fn lemma_float_misc_success(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),float_vec_valid(out),float_misc_allowed(op,args,out),
    ensures float_misc_step(s,op,out)==FloatMiscStep::Next(float_misc_next(s,op,out)),
        ({let n=float_misc_arity(op);let next=float_misc_next(s,op,out);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-n+1&&next.stack.last()==out&&forall |i:int|0<=i<s.stack.len()-n==>#[trigger] next.stack[i]==s.stack[i]}),
{
    let n=float_misc_arity(op);let next=float_misc_next(s,op,out);let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);
    assert forall |i:int|0<=i<s.stack.len()-n implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_float_misc_invalid(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>)
    requires float_misc_args(s,op).is_none(),
    ensures float_misc_step(s,op,out)==FloatMiscStep::InvalidShape,
{}
pub proof fn lemma_float_misc_outside(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),!float_misc_supported(op,args),
    ensures float_misc_step(s,op,out)==FloatMiscStep::OutsideProvenDomain,
{}
pub proof fn lemma_float_misc_rejected(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),!float_vec_valid(out)||!float_misc_allowed(op,args,out),
    ensures float_misc_step(s,op,out)==FloatMiscStep::RejectedChoice,
{}
pub proof fn lemma_float_misc_distinct(s:FloatVecFrame,op:FloatMiscInstruction,x:Seq<u8>,y:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),float_vec_valid(x),float_vec_valid(y),x!=y,float_misc_allowed(op,args,x),float_misc_allowed(op,args,y),
    ensures float_misc_step(s,op,x)!=float_misc_step(s,op,y),
{
    lemma_float_misc_success(s,op,x,args);lemma_float_misc_success(s,op,y,args);
    assert(float_misc_next(s,op,x).stack.last()!=float_misc_next(s,op,y).stack.last());
}
pub proof fn lemma_float_sign_step(s:FloatVecFrame,fmt:FloatFormat,op:FloatVecSign,a:Seq<u8>)
    requires s.stack.len()>0,s.stack.last()==a,float_vec_valid(a),
    ensures float_misc_step(s,FloatMiscInstruction::Sign{fmt,sign_op:op},vec_sign(fmt,op,a))==FloatMiscStep::Next(float_misc_next(s,FloatMiscInstruction::Sign{fmt,sign_op:op},vec_sign(fmt,op,a))),
{lemma_vec_sign_total(fmt,op,a);lemma_float_misc_success(s,FloatMiscInstruction::Sign{fmt,sign_op:op},vec_sign(fmt,op,a),seq![a]);}
pub proof fn lemma_float_compare_step(s:FloatVecFrame,fmt:FloatFormat,op:FloatCompare,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),
    ensures float_misc_step(s,FloatMiscInstruction::Compare{fmt,compare_op:op},vec_float_compare(fmt,op,a,b))==FloatMiscStep::Next(float_misc_next(s,FloatMiscInstruction::Compare{fmt,compare_op:op},vec_float_compare(fmt,op,a,b))),
{lemma_vec_float_compare_total(fmt,op,a,b);lemma_float_misc_success(s,FloatMiscInstruction::Compare{fmt,compare_op:op},vec_float_compare(fmt,op,a,b),seq![a,b]);}
pub proof fn lemma_float_minmax_step(s:FloatVecFrame,profile:FloatProfile,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,vec_minmax_allowed(profile,fmt,op,a,b,out),
    ensures float_misc_step(s,FloatMiscInstruction::MinMax{profile,fmt,op},out)==FloatMiscStep::Next(float_misc_next(s,FloatMiscInstruction::MinMax{profile,fmt,op},out)),
{lemma_float_misc_success(s,FloatMiscInstruction::MinMax{profile,fmt,op},out,seq![a,b]);}
pub proof fn lemma_float_relaxed_minmax_step(s:FloatVecFrame,profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,vec_relaxed_minmax_allowed(profile,cfg,fmt,op,a,b,out),
    ensures float_misc_step(s,FloatMiscInstruction::RelaxedMinMax{profile,cfg,fmt,op},out)==FloatMiscStep::Next(float_misc_next(s,FloatMiscInstruction::RelaxedMinMax{profile,cfg,fmt,op},out)),
{lemma_float_misc_success(s,FloatMiscInstruction::RelaxedMinMax{profile,cfg,fmt,op},out,seq![a,b]);}
pub proof fn lemma_float_relaxed_minmax_outside(s:FloatVecFrame,profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),!vec_relaxed_minmax_supported(profile,cfg,fmt,op,a,b),
    ensures float_misc_step(s,FloatMiscInstruction::RelaxedMinMax{profile,cfg,fmt,op},out)==FloatMiscStep::OutsideProvenDomain,
{lemma_float_misc_outside(s,FloatMiscInstruction::RelaxedMinMax{profile,cfg,fmt,op},out,seq![a,b]);}
}
