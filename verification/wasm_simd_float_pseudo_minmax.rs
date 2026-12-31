//! Independent standard SIMD pmin/pmax (not min/max or relaxed_min/max).
//! Wasm 3.0 numerics fpmin/fpmax: choose the second operand on the matching
//! strict comparison; otherwise retain the first operand's exact bits.
#[path="wasm_simd_float_unique.rs"]
pub mod wasm_simd_float_unique;
use vstd::prelude::*;
use wasm_simd_float_unique::*;
use wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub open spec fn pseudo_minmax_choose_rhs(op:FloatMinMax,a:FloatBits,b:FloatBits)->bool{
    if op==FloatMinMax::Min{float_lt(b,a)}else{float_lt(a,b)}
}
pub open spec fn pseudo_minmax(op:FloatMinMax,a:FloatBits,b:FloatBits)->FloatBits{
    if pseudo_minmax_choose_rhs(op,a,b){b}else{a}
}
pub proof fn lemma_pseudo_minmax_lane(op:FloatMinMax,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),
    ensures float_format(pseudo_minmax(op,a,b))==float_format(a),
        pseudo_minmax(op,a,b)==a||pseudo_minmax(op,a,b)==b,
        pseudo_minmax_choose_rhs(op,a,b)==>pseudo_minmax(op,a,b)==b,
        !pseudo_minmax_choose_rhs(op,a,b)==>pseudo_minmax(op,a,b)==a,
        float_nan(a)||float_nan(b)||float_eq(a,b)==>pseudo_minmax(op,a,b)==a,
{
    if !float_nan(a)&&!float_nan(b){lemma_non_nan_order_total(a,b);}
}
pub open spec fn vec_pseudo_minmax(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|pseudo_minmax(op,float_lane(a,fmt,i),float_lane(b,fmt,i)))
}
pub open spec fn vec_pseudo_minmax_allowed(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(b)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16 ==>
        #[trigger] float_lane(out,fmt,i)==if pseudo_minmax_choose_rhs(op,float_lane(a,fmt,i),float_lane(b,fmt,i)){
            float_lane(b,fmt,i)}else{float_lane(a,fmt,i)}
}
pub proof fn lemma_vec_pseudo_minmax_lane(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_lane_valid(b,fmt,i),
    ensures float_vec_valid(vec_pseudo_minmax(fmt,op,a,b)),
       float_lane(vec_pseudo_minmax(fmt,op,a,b),fmt,i)==pseudo_minmax(op,float_lane(a,fmt,i),float_lane(b,fmt,i)),
       float_nan(float_lane(a,fmt,i))||float_nan(float_lane(b,fmt,i))||float_eq(float_lane(a,fmt,i),float_lane(b,fmt,i))
           ==>float_lane(vec_pseudo_minmax(fmt,op,a,b),fmt,i)==float_lane(a,fmt,i),
{
    lemma_pseudo_minmax_lane(op,float_lane(a,fmt,i),float_lane(b,fmt,i));
    lemma_pack_float_value(fmt,|j:nat|pseudo_minmax(op,float_lane(a,fmt,j),float_lane(b,fmt,j)),i);
}
pub proof fn lemma_vec_pseudo_minmax_total(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
    ensures vec_pseudo_minmax_allowed(fmt,op,a,b,vec_pseudo_minmax(fmt,op,a,b)),
{
    let z=vec_pseudo_minmax(fmt,op,a,b);lemma_vec_pseudo_minmax_lane(fmt,op,a,b,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] float_lane(z,fmt,i)==if pseudo_minmax_choose_rhs(op,float_lane(a,fmt,i),float_lane(b,fmt,i)){
            float_lane(b,fmt,i)}else{float_lane(a,fmt,i)} by{
        lemma_vec_pseudo_minmax_lane(fmt,op,a,b,i);
    }
}
pub proof fn lemma_vec_pseudo_minmax_unique(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_pseudo_minmax_allowed(fmt,op,a,b,out),
    ensures out==vec_pseudo_minmax(fmt,op,a,b),
{
    let z=vec_pseudo_minmax(fmt,op,a,b);lemma_vec_pseudo_minmax_total(fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        lemma_vec_pseudo_minmax_lane(fmt,op,a,b,i);
        assert(float_lane(out,fmt,i)==if pseudo_minmax_choose_rhs(op,float_lane(a,fmt,i),float_lane(b,fmt,i)){
            float_lane(b,fmt,i)}else{float_lane(a,fmt,i)});
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
pub proof fn lemma_vec_pseudo_unordered_or_tied_retains_left(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
        forall |i:nat|(i+1)*float_width(fmt)<=16==>float_nan(#[trigger] float_lane(a,fmt,i))||
            float_nan(float_lane(b,fmt,i))||float_eq(float_lane(a,fmt,i),float_lane(b,fmt,i)),
    ensures vec_pseudo_minmax(fmt,op,a,b)==a,
{
    let z=vec_pseudo_minmax(fmt,op,a,b);lemma_vec_pseudo_minmax_total(fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(z,fmt,i)==#[trigger] float_lane(a,fmt,i) by{
        lemma_vec_pseudo_minmax_lane(fmt,op,a,b,i);
        assert(float_nan(float_lane(a,fmt,i))||float_nan(float_lane(b,fmt,i))||float_eq(float_lane(a,fmt,i),float_lane(b,fmt,i)));
    }
    lemma_float_lane_extensionality(z,a,fmt);
}
pub open spec fn pseudo_zero_vec(fmt:FloatFormat,negative:bool)->Seq<u8>{pack_float_values(fmt,|i:nat|signed_zero(fmt,negative))}
pub proof fn lemma_vec_pseudo_opposite_zero(fmt:FloatFormat,op:FloatMinMax,negative_left:bool)
    ensures vec_pseudo_minmax(fmt,op,pseudo_zero_vec(fmt,negative_left),pseudo_zero_vec(fmt,!negative_left))==pseudo_zero_vec(fmt,negative_left),
{
    let a=pseudo_zero_vec(fmt,negative_left);let b=pseudo_zero_vec(fmt,!negative_left);lemma_signed_zero_order(fmt);
    lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,negative_left),0);lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,!negative_left),0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_nan(#[trigger] float_lane(a,fmt,i))||
        float_nan(float_lane(b,fmt,i))||float_eq(float_lane(a,fmt,i),float_lane(b,fmt,i)) by{
        lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,negative_left),i);lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,!negative_left),i);
    }
    lemma_vec_pseudo_unordered_or_tied_retains_left(fmt,op,a,b);
}
pub proof fn lemma_vec_pseudo_left_nan_bits(fmt:FloatFormat,op:FloatMinMax,v:FloatBits,b:Seq<u8>)
    requires float_format(v)==fmt,float_nan(v),float_vec_valid(b),
    ensures vec_pseudo_minmax(fmt,op,pack_float_values(fmt,|i:nat|v),b)==pack_float_values(fmt,|i:nat|v),
{
    let a=pack_float_values(fmt,|i:nat|v);lemma_pack_float_value(fmt,|i:nat|v,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_nan(#[trigger] float_lane(a,fmt,i))||
        float_nan(float_lane(b,fmt,i))||float_eq(float_lane(a,fmt,i),float_lane(b,fmt,i)) by{
        lemma_pack_float_value(fmt,|j:nat|v,i);
    }
    lemma_vec_pseudo_unordered_or_tied_retains_left(fmt,op,a,b);
}
}
