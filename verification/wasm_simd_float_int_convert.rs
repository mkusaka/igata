//! Independent standard SIMD float/i32 conversions. A 16-byte vector has
//! four i32 words; f64x2 trunc_sat zeros its upper two output i32 lanes,
//! while f64x2.convert_low reads only the lower two source i32 words.
#[path="wasm_simd_float_integral_whole.rs"]
pub mod wasm_simd_float_integral_whole;
use vstd::prelude::*;
use wasm_simd_float_integral_whole::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_integral_whole::wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
pub open spec fn i32_vector_lane(a:Seq<u8>,i:nat)->u32 {
    load_le_width(a,4*i,4).unwrap() as u32
}
pub open spec fn sat_i32_kind(signed:bool)->TruncKind {
    TruncKind{dest:ValueType::I32,signed,saturating:true}
}
pub open spec fn sat_i32_word(v:FloatBits,signed:bool)->u32 {
    match float_trunc(v,sat_i32_kind(signed)) {
        IntegerConversionOutcome::Value(Value::I32(x))=>x,_=>0,
    }
}
pub proof fn lemma_sat_i32_word_total(v:FloatBits,signed:bool)
    ensures float_trunc(v,sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(sat_i32_word(v,signed))),
{
    if float_nan(v)||float_inf(v){lemma_trunc_special(v,sat_i32_kind(signed));}
    else{lemma_trunc_finite(v,sat_i32_kind(signed));}
}
pub open spec fn trunc_sat_result_word(fmt:FloatFormat,signed:bool,a:Seq<u8>,i:nat)->u32 {
    if (i+1)*float_width(fmt)<=16{sat_i32_word(float_lane(a,fmt,i),signed)}else{0}
}
pub open spec fn vec_trunc_sat_i32(fmt:FloatFormat,signed:bool,a:Seq<u8>)->Seq<u8>{
    pack_float_words(FloatFormat::F32,|i:nat|trunc_sat_result_word(fmt,signed,a,i) as u64)
}
pub open spec fn vec_trunc_sat_i32_allowed(fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(out)&&forall |i:nat|i<4==>
        if (i+1)*float_width(fmt)<=16 {
            float_trunc(float_lane(a,fmt,i),sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(#[trigger] i32_vector_lane(out,i)))
        }else{i32_vector_lane(out,i)==0}
}
pub proof fn lemma_vec_trunc_sat_i32_lane(fmt:FloatFormat,signed:bool,a:Seq<u8>,i:nat)
    requires float_vec_valid(a),i<4,
    ensures float_vec_valid(vec_trunc_sat_i32(fmt,signed,a)),
        i32_vector_lane(vec_trunc_sat_i32(fmt,signed,a),i)==trunc_sat_result_word(fmt,signed,a,i),
        if (i+1)*float_width(fmt)<=16 {float_trunc(float_lane(a,fmt,i),sat_i32_kind(signed))==
            IntegerConversionOutcome::Value(Value::I32(i32_vector_lane(vec_trunc_sat_i32(fmt,signed,a),i)))}
        else{i32_vector_lane(vec_trunc_sat_i32(fmt,signed,a),i)==0},
{
    lemma_pack_float_word(FloatFormat::F32,|j:nat|trunc_sat_result_word(fmt,signed,a,j) as u64,i);
    let x=trunc_sat_result_word(fmt,signed,a,i);assert(low_memory_word(x as u64,4)==x as u64)by(bit_vector);
    if (i+1)*float_width(fmt)<=16{lemma_sat_i32_word_total(float_lane(a,fmt,i),signed);}
}
pub proof fn lemma_vec_trunc_sat_i32_total(fmt:FloatFormat,signed:bool,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_trunc_sat_i32_allowed(fmt,signed,a,vec_trunc_sat_i32(fmt,signed,a)),
{
    let out=vec_trunc_sat_i32(fmt,signed,a);lemma_vec_trunc_sat_i32_lane(fmt,signed,a,0);
    assert forall |i:nat|i<4 implies
        if (i+1)*float_width(fmt)<=16 {
            float_trunc(float_lane(a,fmt,i),sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(#[trigger] i32_vector_lane(out,i)))
        }else{i32_vector_lane(out,i)==0} by{lemma_vec_trunc_sat_i32_lane(fmt,signed,a,i);}
}
pub proof fn lemma_vec_trunc_sat_i32_unique(fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires vec_trunc_sat_i32_allowed(fmt,signed,a,out),
    ensures out==vec_trunc_sat_i32(fmt,signed,a),
{
    let z=vec_trunc_sat_i32(fmt,signed,a);lemma_vec_trunc_sat_i32_total(fmt,signed,a);
    assert forall |i:nat|(i+1)*float_width(FloatFormat::F32)<=16 implies
        float_lane(out,FloatFormat::F32,i)==#[trigger] float_lane(z,FloatFormat::F32,i) by{
        assert(i<4);lemma_vec_trunc_sat_i32_lane(fmt,signed,a,i);
        assert(if (i+1)*float_width(fmt)<=16 {float_trunc(float_lane(a,fmt,i),sat_i32_kind(signed))==IntegerConversionOutcome::Value(Value::I32(i32_vector_lane(out,i)))}else{i32_vector_lane(out,i)==0});
        assert(i32_vector_lane(out,i)==i32_vector_lane(z,i));
        assert(float_lane(out,FloatFormat::F32,i)==FloatBits::F32(i32_vector_lane(out,i)));
        assert(float_lane(z,FloatFormat::F32,i)==FloatBits::F32(i32_vector_lane(z,i)));
    }
    lemma_float_lane_extensionality(out,z,FloatFormat::F32);
}
pub proof fn lemma_vec_trunc_sat_f64_zero_upper(signed:bool,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures i32_vector_lane(vec_trunc_sat_i32(FloatFormat::F64,signed,a),2)==0,
        i32_vector_lane(vec_trunc_sat_i32(FloatFormat::F64,signed,a),3)==0,
{
    lemma_vec_trunc_sat_i32_lane(FloatFormat::F64,signed,a,2);
    lemma_vec_trunc_sat_i32_lane(FloatFormat::F64,signed,a,3);
}
pub open spec fn vec_convert_i32(fmt:FloatFormat,signed:bool,a:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|int_to_float(Value::I32(i32_vector_lane(a,i)),signed,fmt))
}
pub open spec fn vec_convert_i32_allowed(fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] round_ties_even(fmt,int_to_float_exact(Value::I32(i32_vector_lane(a,i)),signed,fmt),float_lane(out,fmt,i))
}
pub proof fn lemma_vec_convert_i32_lane(fmt:FloatFormat,signed:bool,a:Seq<u8>,i:nat)
    requires float_vec_valid(a),(i+1)*float_width(fmt)<=16,
    ensures float_vec_valid(vec_convert_i32(fmt,signed,a)),
        float_lane(vec_convert_i32(fmt,signed,a),fmt,i)==int_to_float(Value::I32(i32_vector_lane(a,i)),signed,fmt),
        round_ties_even(fmt,int_to_float_exact(Value::I32(i32_vector_lane(a,i)),signed,fmt),float_lane(vec_convert_i32(fmt,signed,a),fmt,i)),
        finite(float_lane(vec_convert_i32(fmt,signed,a),fmt,i)),
        float_sign(float_lane(vec_convert_i32(fmt,signed,a),fmt,i))==(decode_integer(Value::I32(i32_vector_lane(a,i)),signed)<0),
{
    let v=Value::I32(i32_vector_lane(a,i));lemma_integer_to_float_total(v,signed,fmt);
    lemma_pack_float_value(fmt,|j:nat|int_to_float(Value::I32(i32_vector_lane(a,j)),signed,fmt),i);
}
pub proof fn lemma_vec_convert_i32_total(fmt:FloatFormat,signed:bool,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_convert_i32_allowed(fmt,signed,a,vec_convert_i32(fmt,signed,a)),
{
    let out=vec_convert_i32(fmt,signed,a);lemma_vec_convert_i32_lane(fmt,signed,a,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] round_ties_even(fmt,int_to_float_exact(Value::I32(i32_vector_lane(a,i)),signed,fmt),float_lane(out,fmt,i)) by{
        lemma_vec_convert_i32_lane(fmt,signed,a,i);
    }
}
pub proof fn lemma_vec_convert_i32_unique(fmt:FloatFormat,signed:bool,a:Seq<u8>,out:Seq<u8>)
    requires vec_convert_i32_allowed(fmt,signed,a,out),
    ensures out==vec_convert_i32(fmt,signed,a),
{
    let z=vec_convert_i32(fmt,signed,a);lemma_vec_convert_i32_total(fmt,signed,a);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        let v=Value::I32(i32_vector_lane(a,i));lemma_integer_to_float_total(v,signed,fmt);
        lemma_vec_convert_i32_lane(fmt,signed,a,i);
        assert(round_ties_even(fmt,int_to_float_exact(v,signed,fmt),float_lane(out,fmt,i)));
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
pub proof fn lemma_convert_low_ignores_upper(signed:bool,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),i32_vector_lane(a,0)==i32_vector_lane(b,0),i32_vector_lane(a,1)==i32_vector_lane(b,1),
    ensures vec_convert_i32(FloatFormat::F64,signed,a)==vec_convert_i32(FloatFormat::F64,signed,b),
{
    let fmt=FloatFormat::F64;let x=vec_convert_i32(fmt,signed,a);let y=vec_convert_i32(fmt,signed,b);
    lemma_vec_convert_i32_lane(fmt,signed,a,0);lemma_vec_convert_i32_lane(fmt,signed,b,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(x,fmt,i)==#[trigger] float_lane(y,fmt,i) by{
        assert(i==0||i==1);lemma_vec_convert_i32_lane(fmt,signed,a,i);lemma_vec_convert_i32_lane(fmt,signed,b,i);
    }
    lemma_float_lane_extensionality(x,y,fmt);
}
}
