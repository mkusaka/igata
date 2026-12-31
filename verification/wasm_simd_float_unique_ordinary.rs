//! Exact transparent/opaque bridge for the previously verified ordinary
//! all-non-NaN whole-vector theorem. Avoid reopening the quantifier-rich
//! antecedent in a deliberately false negative SAT check.
#[path="wasm_simd_float_unique.rs"]
pub mod wasm_simd_float_unique;
use vstd::prelude::*;
use wasm_simd_float_unique::*;
use wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
#[verifier::opaque]
pub open spec fn ordinary_unique_pre(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    vec_arithmetic_allowed(FloatProfile::Ordinary,fmt,op,a,b,out)
    &&(forall |i:nat|(i+1)*float_width(fmt)<=16 ==> !arithmetic_nan_case(op,#[trigger] float_lane(a,fmt,i),float_lane(b,fmt,i)))
}
#[verifier::opaque]
pub open spec fn ordinary_unique_eq(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    out==vec_arithmetic(fmt,op,a,b)
}
pub proof fn lemma_ordinary_pre_exact(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    ensures ordinary_unique_pre(fmt,op,a,b,out)==(vec_arithmetic_allowed(FloatProfile::Ordinary,fmt,op,a,b,out)
      &&(forall |i:nat|(i+1)*float_width(fmt)<=16 ==> !arithmetic_nan_case(op,#[trigger] float_lane(a,fmt,i),float_lane(b,fmt,i)))),
{reveal(ordinary_unique_pre);}
pub proof fn lemma_ordinary_eq_exact(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    ensures ordinary_unique_eq(fmt,op,a,b,out)==(out==vec_arithmetic(fmt,op,a,b)),
{reveal(ordinary_unique_eq);}
pub proof fn lemma_ordinary_unique_wrapped(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires ordinary_unique_pre(fmt,op,a,b,out),
    ensures ordinary_unique_eq(fmt,op,a,b,out),
{
    reveal(ordinary_unique_pre);reveal(ordinary_unique_eq);
    lemma_vec_arithmetic_unique(FloatProfile::Ordinary,fmt,op,a,b,out);
}
pub proof fn lemma_ordinary_admitted_witness(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
        forall |i:nat|(i+1)*float_width(fmt)<=16 ==> !arithmetic_nan_case(op,#[trigger] float_lane(a,fmt,i),float_lane(b,fmt,i)),
    ensures ordinary_unique_pre(fmt,op,a,b,vec_arithmetic(fmt,op,a,b)),
{
    lemma_vec_arithmetic_total(FloatProfile::Ordinary,fmt,op,a,b);
    reveal(ordinary_unique_pre);
}
pub open spec fn ordinary_zero_vector(fmt:FloatFormat)->Seq<u8>{
    pack_float_values(fmt,|i:nat|signed_zero(fmt,false))
}
pub proof fn lemma_ordinary_zero_add_witness(fmt:FloatFormat)
    ensures ordinary_unique_pre(fmt,FloatArithmetic::Add,ordinary_zero_vector(fmt),ordinary_zero_vector(fmt),
        vec_arithmetic(fmt,FloatArithmetic::Add,ordinary_zero_vector(fmt),ordinary_zero_vector(fmt))),
{
    let a=ordinary_zero_vector(fmt);
    lemma_signed_zero_order(fmt);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        !arithmetic_nan_case(FloatArithmetic::Add,#[trigger] float_lane(a,fmt,i),float_lane(a,fmt,i)) by{
        lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,false),i);
    }
    lemma_ordinary_admitted_witness(fmt,FloatArithmetic::Add,a,a);
}
}
