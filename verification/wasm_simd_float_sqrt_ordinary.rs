//! Exact logical isolation of the verified ordinary non-NaN sqrt lane
//! equality, so the deliberate false property need not re-expand the solver
//! heavy squared-midpoint/quantifier relation.
#[path="wasm_simd_float_sqrt.rs"]
pub mod wasm_simd_float_sqrt;
use vstd::prelude::*;
use wasm_simd_float_sqrt::*;
use wasm_simd_float_sqrt::wasm_float_sqrt::*;
use wasm_simd_float_sqrt::wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
#[verifier::opaque]
pub open spec fn ordinary_sqrt_lane_pre(fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>,i:nat)->bool{
    vec_sqrt_allowed(FloatProfile::Ordinary,fmt,a,out)&&float_lane_valid(a,fmt,i)&&!sqrt_nan_case(float_lane(a,fmt,i))
}
#[verifier::opaque]
pub open spec fn ordinary_sqrt_lane_eq(fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>,i:nat)->bool{
    float_lane(out,fmt,i)==float_lane(vec_sqrt(fmt,a),fmt,i)
}
pub proof fn lemma_ordinary_sqrt_pre_exact(fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>,i:nat)
    ensures ordinary_sqrt_lane_pre(fmt,a,out,i)==
      (vec_sqrt_allowed(FloatProfile::Ordinary,fmt,a,out)&&float_lane_valid(a,fmt,i)&&!sqrt_nan_case(float_lane(a,fmt,i))),
{reveal(ordinary_sqrt_lane_pre);}
pub proof fn lemma_ordinary_sqrt_eq_exact(fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>,i:nat)
    ensures ordinary_sqrt_lane_eq(fmt,a,out,i)==(float_lane(out,fmt,i)==float_lane(vec_sqrt(fmt,a),fmt,i)),
{reveal(ordinary_sqrt_lane_eq);}
pub proof fn lemma_ordinary_sqrt_lane_wrapped(fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>,i:nat)
    requires ordinary_sqrt_lane_pre(fmt,a,out,i),
    ensures ordinary_sqrt_lane_eq(fmt,a,out,i),
{
    reveal(ordinary_sqrt_lane_pre);reveal(ordinary_sqrt_lane_eq);
    lemma_vec_sqrt_lane_unique(FloatProfile::Ordinary,fmt,a,out,i);
}
pub proof fn lemma_ordinary_sqrt_lane_witness(fmt:FloatFormat,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),!sqrt_nan_case(float_lane(a,fmt,i)),
    ensures ordinary_sqrt_lane_pre(fmt,a,vec_sqrt(fmt,a),i),
{
    lemma_vec_sqrt_total(FloatProfile::Ordinary,fmt,a);reveal(ordinary_sqrt_lane_pre);
}
pub open spec fn ordinary_sqrt_zero_vector(fmt:FloatFormat)->Seq<u8>{
    pack_float_values(fmt,|j:nat|signed_zero(fmt,false))
}
pub proof fn lemma_ordinary_sqrt_zero_lane_witness(fmt:FloatFormat)
    ensures ordinary_sqrt_lane_pre(fmt,ordinary_sqrt_zero_vector(fmt),vec_sqrt(fmt,ordinary_sqrt_zero_vector(fmt)),0),
{
    let a=ordinary_sqrt_zero_vector(fmt);
    lemma_signed_zero_order(fmt);
    lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,false),0);
    lemma_ordinary_sqrt_lane_witness(fmt,a,0);
}
}
