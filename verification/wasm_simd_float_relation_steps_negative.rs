//! False source-only pure float vector state/relation controls.
mod wasm_simd_float_relation_steps;
use vstd::prelude::*;
use wasm_simd_float_relation_steps::*;
use wasm_simd_float_relation_steps::wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_relation_steps::wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_relation_steps::wasm_simd_float_relaxed_fma_full::wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_float_ternary_args_reverse(s:FloatVecFrame,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires s.stack.len()>=3,s.stack[(s.stack.len()-3) as int]==a,s.stack[(s.stack.len()-2) as int]==b,s.stack.last()==c,float_vec_valid(a),float_vec_valid(b),float_vec_valid(c),a!=c,
    ensures float_vec_pure_args(s,3)==Some(seq![c,b,a]),
{lemma_float_vec_ternary_args(s,a,b,c);assert(seq![a,b,c][0]==a&&seq![c,b,a][0]==c);}
proof fn incorrect_float_pure_success_keeps_pc(s:FloatVecFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires float_vec_pure_shape(s,n),float_vec_valid(out),r(float_vec_pure_args(s,n).unwrap(),out),
    ensures match float_vec_pure_apply(s,n,r,out){FloatVecStep::Next(next)=>next.pc==s.pc,_=>false},
{lemma_float_vec_pure_success(s,n,r,out);}
proof fn incorrect_float_pure_success_changes_store(s:FloatVecFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires float_vec_pure_shape(s,n),float_vec_valid(out),r(float_vec_pure_args(s,n).unwrap(),out),
    ensures match float_vec_pure_apply(s,n,r,out){FloatVecStep::Next(next)=>next.store!=s.store,_=>false},
{lemma_float_vec_pure_success(s,n,r,out);}
proof fn incorrect_float_pure_success_changes_locals(s:FloatVecFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires float_vec_pure_shape(s,n),float_vec_valid(out),r(float_vec_pure_args(s,n).unwrap(),out),
    ensures match float_vec_pure_apply(s,n,r,out){FloatVecStep::Next(next)=>next.locals!=s.locals,_=>false},
{lemma_float_vec_pure_success(s,n,r,out);}
proof fn incorrect_float_pure_success_discards_prefix(s:FloatVecFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>,i:int)
    requires float_vec_pure_shape(s,n),float_vec_valid(out),r(float_vec_pure_args(s,n).unwrap(),out),0<=i<s.stack.len()-n,
    ensures match float_vec_pure_apply(s,n,r,out){FloatVecStep::Next(next)=>next.stack[i]!=s.stack[i],_=>false},
{lemma_float_vec_pure_success(s,n,r,out);}
proof fn incorrect_float_pure_invalid_arity_rejected_choice(s:FloatVecFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires n==0||n>3||s.stack.len()<n,
    ensures float_vec_pure_apply(s,n,r,out)==FloatVecStep::RejectedChoice,
{lemma_float_vec_pure_invalid_arity(s,n,r,out);}
proof fn incorrect_float_pure_bad_vector_not_invalid(s:FloatVecFrame,n:nat,i:int,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires 1<=n<=3,s.stack.len()>=n,0<=i<n,!float_vec_valid(s.stack[(s.stack.len()-n) as int+i]),
    ensures float_vec_pure_apply(s,n,r,out)!=FloatVecStep::Invalid,
{lemma_float_vec_pure_invalid_vector(s,n,i,r,out);}
proof fn incorrect_float_pure_rejected_choice_is_invalid(s:FloatVecFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires float_vec_pure_shape(s,n),!float_vec_valid(out)||!r(float_vec_pure_args(s,n).unwrap(),out),
    ensures float_vec_pure_apply(s,n,r,out)==FloatVecStep::Invalid,
{lemma_float_vec_pure_reject(s,n,r,out);}
proof fn incorrect_float_pure_erases_distinct_choices(s:FloatVecFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,x:Seq<u8>,y:Seq<u8>)
    requires float_vec_pure_shape(s,n),float_vec_valid(x),float_vec_valid(y),x!=y,
        r(float_vec_pure_args(s,n).unwrap(),x),r(float_vec_pure_args(s,n).unwrap(),y),
    ensures float_vec_pure_apply(s,n,r,x)==float_vec_pure_apply(s,n,r,y),
{lemma_float_vec_pure_distinct_choices(s,n,r,x,y);}
proof fn incorrect_float_projection_changes_arithmetic(s:FloatVecFrame,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,out:Seq<u8>)
    ensures float_vec_pure_apply(s,2,projected_float_arithmetic_relation(profile,fmt,op),out)!=vec_arithmetic_step(s,profile,fmt,op,out),
{lemma_projected_arithmetic_equivalent(s,profile,fmt,op,out);}
}
