//! Exact opaque equivalence to the prior universal double-negation identity.
//! Used only to isolate a deliberately false query which hit solver rlimit.
#[path="wasm_simd_float_misc_whole.rs"]
pub mod wasm_simd_float_misc_whole;
use vstd::prelude::*;
use wasm_simd_float_misc_whole::*;
use wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
#[verifier::opaque]
pub open spec fn vec_neg_involution_post(fmt:FloatFormat,a:Seq<u8>)->bool{
    vec_sign(fmt,FloatVecSign::Neg,vec_sign(fmt,FloatVecSign::Neg,a))==a
}
pub proof fn lemma_vec_neg_involution_post_exact(fmt:FloatFormat,a:Seq<u8>)
    ensures vec_neg_involution_post(fmt,a)==(vec_sign(fmt,FloatVecSign::Neg,vec_sign(fmt,FloatVecSign::Neg,a))==a),
{reveal(vec_neg_involution_post);}
pub proof fn lemma_vec_neg_involution_wrapped(fmt:FloatFormat,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_neg_involution_post(fmt,a),
{reveal(vec_neg_involution_post);lemma_vec_neg_involution(fmt,a);}
pub proof fn lemma_vec_neg_involution_zero_witness(fmt:FloatFormat)
    ensures float_vec_valid(vec_zero(fmt,false)),vec_neg_involution_post(fmt,vec_zero(fmt,false)),
{
    lemma_pack_float_value(fmt,|i:nat|signed_zero(fmt,false),0);
    lemma_vec_neg_involution_wrapped(fmt,vec_zero(fmt,false));
}
}
