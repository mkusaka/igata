//! Independent f32x4/f64x2 sqrt projection. The exact prior SIMD packing
//! prefix is reused with the scalar sqrt model's shared FloatBits types.
#[path="wasm_float_sqrt.rs"]
pub mod wasm_float_sqrt;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
use wasm_float_sqrt::*;
use wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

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

pub open spec fn vec_sqrt(fmt:FloatFormat,a:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|sqrt_witness(float_lane(a,fmt,i)))
}
pub open spec fn vec_sqrt_allowed(profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] sqrt_allowed(profile,float_lane(a,fmt,i),float_lane(out,fmt,i))
}
pub proof fn lemma_vec_sqrt_lane(profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),
    ensures float_lane(vec_sqrt(fmt,a),fmt,i)==sqrt_witness(float_lane(a,fmt,i)),
        sqrt_allowed(profile,float_lane(a,fmt,i),float_lane(vec_sqrt(fmt,a),fmt,i)),
        float_vec_valid(vec_sqrt(fmt,a)),
{
    let v=float_lane(a,fmt,i);lemma_sqrt_total(profile,v);
    lemma_pack_float_value(fmt,|j:nat|sqrt_witness(float_lane(a,fmt,j)),i);
}
pub proof fn lemma_vec_sqrt_total(profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>)
    requires float_vec_valid(a),
    ensures vec_sqrt_allowed(profile,fmt,a,vec_sqrt(fmt,a)),
{
    let out=vec_sqrt(fmt,a);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] sqrt_allowed(profile,float_lane(a,fmt,i),float_lane(out,fmt,i)) by{lemma_vec_sqrt_lane(profile,fmt,a,i);}
}
pub proof fn lemma_vec_sqrt_lane_unique(profile:FloatProfile,fmt:FloatFormat,a:Seq<u8>,out:Seq<u8>,i:nat)
    requires vec_sqrt_allowed(profile,fmt,a,out),float_lane_valid(a,fmt,i),
        profile==FloatProfile::Deterministic||!sqrt_nan_case(float_lane(a,fmt,i)),
    ensures float_lane(out,fmt,i)==float_lane(vec_sqrt(fmt,a),fmt,i),
{
    let v=float_lane(a,fmt,i);lemma_vec_sqrt_lane(profile,fmt,a,i);lemma_sqrt_total(profile,v);
    assert(sqrt_allowed(profile,v,float_lane(out,fmt,i)));
}
}
