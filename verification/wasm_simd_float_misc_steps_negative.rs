//! False float SIMD projected source frame/domain/choice contracts.
mod wasm_simd_float_misc_steps;
use vstd::prelude::*;
use wasm_simd_float_misc_steps::*;
use wasm_simd_float_misc_steps::wasm_simd_float_relaxed_minmax::wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::*;
verus! {
proof fn incorrect_float_misc_step_keeps_pc(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),float_vec_valid(out),float_misc_allowed(op,args,out),
    ensures float_misc_next(s,op,out).pc==s.pc,
{lemma_float_misc_success(s,op,out,args);}
proof fn incorrect_float_misc_step_changes_store(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),float_vec_valid(out),float_misc_allowed(op,args,out),
    ensures float_misc_next(s,op,out).store!=s.store,
{lemma_float_misc_success(s,op,out,args);}
proof fn incorrect_float_misc_step_changes_locals(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),float_vec_valid(out),float_misc_allowed(op,args,out),
    ensures float_misc_next(s,op,out).locals!=s.locals,
{lemma_float_misc_success(s,op,out,args);}
proof fn incorrect_float_misc_step_discards_prefix(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>,i:int)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),float_vec_valid(out),float_misc_allowed(op,args,out),0<=i<s.stack.len()-float_misc_arity(op),
    ensures float_misc_next(s,op,out).stack[i]!=s.stack[i],
{lemma_float_misc_success(s,op,out,args);}
proof fn incorrect_float_misc_outside_is_invalid(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),!float_misc_supported(op,args),
    ensures float_misc_step(s,op,out)==FloatMiscStep::InvalidShape,
{lemma_float_misc_outside(s,op,out,args);}
proof fn incorrect_float_misc_outside_is_rejected(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),!float_misc_supported(op,args),
    ensures float_misc_step(s,op,out)==FloatMiscStep::RejectedChoice,
{lemma_float_misc_outside(s,op,out,args);}
proof fn incorrect_float_misc_rejected_is_outside(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),!float_vec_valid(out)||!float_misc_allowed(op,args,out),
    ensures float_misc_step(s,op,out)==FloatMiscStep::OutsideProvenDomain,
{lemma_float_misc_rejected(s,op,out,args);}
proof fn incorrect_float_misc_invalid_not_invalid(s:FloatVecFrame,op:FloatMiscInstruction,out:Seq<u8>)
    requires float_misc_args(s,op).is_none(),
    ensures float_misc_step(s,op,out)!=FloatMiscStep::InvalidShape,
{lemma_float_misc_invalid(s,op,out);}
proof fn incorrect_float_misc_erases_distinct_choices(s:FloatVecFrame,op:FloatMiscInstruction,x:Seq<u8>,y:Seq<u8>,args:Seq<Seq<u8>>)
    requires float_misc_args(s,op)==Some(args),float_misc_supported(op,args),float_vec_valid(x),float_vec_valid(y),x!=y,float_misc_allowed(op,args,x),float_misc_allowed(op,args,y),
    ensures float_misc_step(s,op,x)==float_misc_step(s,op,y),
{lemma_float_misc_distinct(s,op,x,y,args);}
}
