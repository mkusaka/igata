//! Independent f32x4/f64x2 round-to-integral projection. Packing lemmas
//! are the exact prior SIMD float prefix, retargeted to shared integral types.
#[path="wasm_float_integral.rs"]
pub mod wasm_float_integral;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
use wasm_float_integral::*;
use wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {
pub open spec fn float_vec_valid(v:Seq<u8>)->bool{v.len()==16}
pub open spec fn float_lane_valid(v:Seq<u8>,fmt:FloatFormat,i:nat)->bool{
    float_vec_valid(v)&&(i+1)*float_width(fmt)<=16
}
pub open spec fn float_lane(v:Seq<u8>,fmt:FloatFormat,i:nat)->FloatBits{
    float_from_raw(fmt,load_le_width(v,i*float_width(fmt),float_width(fmt)).unwrap())
}
pub open spec fn pack_float_words(fmt:FloatFormat,f:spec_fn(nat)->u64)->Seq<u8>{
    let w=float_width(fmt);
    Seq::new(16,|j:int|word_byte(f(((j as nat)/w) as nat),((j as nat)%w) as nat))
}
pub proof fn lemma_float_load_equal_span(a:Seq<u8>,b:Seq<u8>,start:nat,w:nat)
    requires w==4||w==8,start+w<=a.len(),start+w<=b.len(),
        forall |j:nat|start<=j<start+w==>a[j as int]==#[trigger] b[j as int],
    ensures load_le_width(a,start,w)==load_le_width(b,start,w),
{
    assert forall |k:nat|k<w implies #[trigger] le_byte(a,start,k)==le_byte(b,start,k) by{
        assert(a[(start+k) as int]==b[(start+k) as int]);
    }
    assert(le_byte(a,start,0)==le_byte(b,start,0)&&le_byte(a,start,1)==le_byte(b,start,1)
        &&le_byte(a,start,2)==le_byte(b,start,2)&&le_byte(a,start,3)==le_byte(b,start,3));
    if w==8{assert(le_byte(a,start,4)==le_byte(b,start,4)&&le_byte(a,start,5)==le_byte(b,start,5)
        &&le_byte(a,start,6)==le_byte(b,start,6)&&le_byte(a,start,7)==le_byte(b,start,7));}
}
pub proof fn lemma_pack_float_word(fmt:FloatFormat,f:spec_fn(nat)->u64,i:nat)
    requires (i+1)*float_width(fmt)<=16,
    ensures float_vec_valid(pack_float_words(fmt,f)),
        load_le_width(pack_float_words(fmt,f),i*float_width(fmt),float_width(fmt))==Some(low_memory_word(f(i),float_width(fmt))),
{
    let w=float_width(fmt);let start=i*w;assert(i*w+w==(i+1)*w)by(nonlinear_arith);
    let out=pack_float_words(fmt,f);let z=Seq::new(16,|j:int|0u8);let n=f(i);
    let wrote=store_le_width(z,start,w,n).unwrap();
    lemma_le_width_roundtrip(z,start,w,n);
    assert forall |j:nat|start<=j<start+w implies out[j as int]==#[trigger] wrote[j as int] by{
        let k=(j-start) as nat;
        lemma_fundamental_div_mod_converse(j as int,w as int,i as int,k as int);
        assert(out[j as int]==word_byte(n,k));
    }
    lemma_float_load_equal_span(out,wrote,start,w);
}
pub open spec fn pack_float_values(fmt:FloatFormat,f:spec_fn(nat)->FloatBits)->Seq<u8>{
    pack_float_words(fmt,|i:nat|float_raw(f(i)))
}
pub proof fn lemma_pack_float_value(fmt:FloatFormat,f:spec_fn(nat)->FloatBits,i:nat)
    requires (i+1)*float_width(fmt)<=16,float_format(f(i))==fmt,
    ensures float_lane(pack_float_values(fmt,f),fmt,i)==f(i),float_vec_valid(pack_float_values(fmt,f)),
{
    lemma_float_raw_roundtrip(f(i));
    lemma_pack_float_word(fmt,|j:nat|float_raw(f(j)),i);
}

pub open spec fn integral_witness(v:FloatBits,op:IntegralRound)->FloatBits{
    if float_nan(v){positive_canonical_nan(float_format(v))}
    else if float_inf(v){v}
    else{rounded_integral_finite(v,op)}
}
pub proof fn lemma_integral_witness(profile:FloatProfile,v:FloatBits,op:IntegralRound)
    ensures integral_round_allowed(profile,op,v,integral_witness(v,op)),
        float_format(integral_witness(v,op))==float_format(v),
        forall |out:FloatBits|#[trigger] integral_round_allowed(profile,op,v,out)&&(!float_nan(v)||profile==FloatProfile::Deterministic)
            ==>out==integral_witness(v,op),
{
    let w=integral_witness(v,op);
    if float_nan(v){lemma_nan_result_profile(profile,v,v,w);}
    else if !float_inf(v){lemma_integral_round_exact(v,op);}
}
pub open spec fn vec_integral(fmt:FloatFormat,op:IntegralRound,a:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|integral_witness(float_lane(a,fmt,i),op))
}
pub open spec fn vec_integral_allowed(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(out)&&
        forall |i:nat|(i+1)*float_width(fmt)<=16==>
            #[trigger] integral_round_allowed(profile,op,float_lane(a,fmt,i),float_lane(out,fmt,i))
}
pub proof fn lemma_vec_integral_lane(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),
    ensures float_lane(vec_integral(fmt,op,a),fmt,i)==integral_witness(float_lane(a,fmt,i),op),
        integral_round_allowed(profile,op,float_lane(a,fmt,i),float_lane(vec_integral(fmt,op,a),fmt,i)),
        float_vec_valid(vec_integral(fmt,op,a)),
{
    let v=float_lane(a,fmt,i);lemma_integral_witness(profile,v,op);
    lemma_pack_float_value(fmt,|j:nat|integral_witness(float_lane(a,fmt,j),op),i);
}
pub proof fn lemma_vec_integral_total(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_integral_allowed(profile,fmt,op,a,vec_integral(fmt,op,a)),
{
    let out=vec_integral(fmt,op,a);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] integral_round_allowed(profile,op,float_lane(a,fmt,i),float_lane(out,fmt,i)) by{
        lemma_vec_integral_lane(profile,fmt,op,a,i);
    }
}
pub proof fn lemma_vec_integral_lane_unique(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>,i:nat)
    requires vec_integral_allowed(profile,fmt,op,a,out),float_lane_valid(a,fmt,i),
        profile==FloatProfile::Deterministic||!float_nan(float_lane(a,fmt,i)),
    ensures float_lane(out,fmt,i)==float_lane(vec_integral(fmt,op,a),fmt,i),
{
    let x=float_lane(a,fmt,i);
    lemma_vec_integral_lane(profile,fmt,op,a,i);lemma_integral_witness(profile,x,op);
    assert(integral_round_allowed(profile,op,x,float_lane(out,fmt,i)));
}
}
