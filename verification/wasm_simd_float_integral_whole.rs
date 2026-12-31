//! Whole bytes equality for independent SIMD integral in the deterministic
//! or all non-NaN-result cut; reuses the proven lane-byte decomposition.
#[path="wasm_simd_float_integral.rs"]
pub mod wasm_simd_float_integral;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod,lemma_mod_bound};
use wasm_simd_float_integral::*;
use wasm_simd_float_integral::wasm_float_integral::*;
use wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_simd_float_integral::wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;
verus! {
pub proof fn lemma_float_lane_byte(v:Seq<u8>,fmt:FloatFormat,lane:nat,k:nat)
    requires float_lane_valid(v,fmt,lane),k<float_width(fmt),
    ensures word_byte(float_raw(float_lane(v,fmt,lane)),k)==v[(lane*float_width(fmt)+k) as int],
{
    let w=float_width(fmt);let s=lane*w;let j=k as u64;
    assert(s+w==(lane+1)*w)by(nonlinear_arith)requires s==lane*w;
    assert(w==4||w==8);assert(s+w<=v.len());
    assert(s+k<v.len());
    assert((8*k) as u64==8u64*j);
    let b0=v[s as int];let b1=v[(s+1) as int];let b2=v[(s+2) as int];let b3=v[(s+3) as int];
    assert(le_byte(v,s,0)==((b0 as u64)<<0u64));
    assert(((b0 as u64)<<0u64)==b0 as u64)by(bit_vector);
    assert(le_byte(v,s,1)==((b1 as u64)<<8u64));
    assert(le_byte(v,s,2)==((b2 as u64)<<16u64));
    assert(le_byte(v,s,3)==((b3 as u64)<<24u64));
    if w==4{
        let bits=(b0 as u64)|((b1 as u64)<<8u64)|((b2 as u64)<<16u64)|((b3 as u64)<<24u64);
        assert(load_le_width(v,s,w)==Some(bits));
        assert(bits as u32 as u64==bits)by(bit_vector)requires bits==(b0 as u64)|((b1 as u64)<<8u64)|((b2 as u64)<<16u64)|((b3 as u64)<<24u64);
        assert((bits>>(8u64*j))as u8==(if j==0{b0}else if j==1{b1}else if j==2{b2}else{b3}))
          by(bit_vector)requires j<4,bits==(b0 as u64)|((b1 as u64)<<8u64)|((b2 as u64)<<16u64)|((b3 as u64)<<24u64);
    }else{
        assert(w==8);
        let b4=v[(s+4) as int];let b5=v[(s+5) as int];let b6=v[(s+6) as int];let b7=v[(s+7) as int];
        assert(le_byte(v,s,4)==((b4 as u64)<<32u64));
        assert(le_byte(v,s,5)==((b5 as u64)<<40u64));
        assert(le_byte(v,s,6)==((b6 as u64)<<48u64));
        assert(le_byte(v,s,7)==((b7 as u64)<<56u64));
        let bits=(b0 as u64)|((b1 as u64)<<8u64)|((b2 as u64)<<16u64)|((b3 as u64)<<24u64)|((b4 as u64)<<32u64)|((b5 as u64)<<40u64)|((b6 as u64)<<48u64)|((b7 as u64)<<56u64);
        assert(load_le_width(v,s,w)==Some(bits));
        assert((bits>>(8u64*j))as u8==(if j==0{b0}else if j==1{b1}else if j==2{b2}else if j==3{b3}else if j==4{b4}else if j==5{b5}else if j==6{b6}else{b7}))
          by(bit_vector)requires j<8,bits==(b0 as u64)|((b1 as u64)<<8u64)|((b2 as u64)<<16u64)|((b3 as u64)<<24u64)|((b4 as u64)<<32u64)|((b5 as u64)<<40u64)|((b6 as u64)<<48u64)|((b7 as u64)<<56u64);
    }
}
pub proof fn lemma_float_lane_extensionality(a:Seq<u8>,b:Seq<u8>,fmt:FloatFormat)
    requires float_vec_valid(a),float_vec_valid(b),
        forall |i:nat|(i+1)*float_width(fmt)<=16 ==> float_lane(a,fmt,i)==#[trigger] float_lane(b,fmt,i),
    ensures a==b,
{
    let w=float_width(fmt);
    assert(a =~= b)by{
        assert forall |j:int|0<=j<16 implies a[j]==#[trigger] b[j] by{
            let i=((j as nat)/w) as nat;let k=((j as nat)%w) as nat;
            lemma_fundamental_div_mod(j,w as int);lemma_mod_bound(j,w as int);
            assert(j==i*w+k);
            match fmt{
                FloatFormat::F32=>{assert(i<4);assert((i+1)*w<=16);},
                FloatFormat::F64=>{assert(i<2);assert((i+1)*w<=16);},
            }
            assert(float_lane(a,fmt,i)==float_lane(b,fmt,i));
            lemma_float_lane_byte(a,fmt,i,k);lemma_float_lane_byte(b,fmt,i,k);
        }
    }
}
pub proof fn lemma_vec_integral_unique(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)
    requires vec_integral_allowed(profile,fmt,op,a,out),
        profile==FloatProfile::Deterministic||forall |i:nat|(i+1)*float_width(fmt)<=16 ==>
            !float_nan(#[trigger] float_lane(a,fmt,i)),
    ensures out==vec_integral(fmt,op,a),
{
    let z=vec_integral(fmt,op,a);
    lemma_vec_integral_total(profile,fmt,op,a);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        assert(profile==FloatProfile::Deterministic||!float_nan(float_lane(a,fmt,i)));
        lemma_vec_integral_lane_unique(profile,fmt,op,a,out,i);
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
#[verifier::opaque]
pub open spec fn vec_integral_unique_pre(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)->bool{
    vec_integral_allowed(profile,fmt,op,a,out)&&
        (profile==FloatProfile::Deterministic||forall |i:nat|(i+1)*float_width(fmt)<=16 ==>
            !float_nan(#[trigger] float_lane(a,fmt,i)))
}
#[verifier::opaque]
pub open spec fn vec_integral_unique_post(fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)->bool{
    out==vec_integral(fmt,op,a)
}
pub proof fn lemma_vec_integral_unique_pre_exact(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)
    ensures vec_integral_unique_pre(profile,fmt,op,a,out)==(vec_integral_allowed(profile,fmt,op,a,out)&&
        (profile==FloatProfile::Deterministic||forall |i:nat|(i+1)*float_width(fmt)<=16 ==>
            !float_nan(#[trigger] float_lane(a,fmt,i)))),
{reveal(vec_integral_unique_pre);}
pub proof fn lemma_vec_integral_unique_post_exact(fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)
    ensures vec_integral_unique_post(fmt,op,a,out)==(out==vec_integral(fmt,op,a)),
{reveal(vec_integral_unique_post);}
pub proof fn lemma_vec_integral_unique_wrapped(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>,out:Seq<u8>)
    requires vec_integral_unique_pre(profile,fmt,op,a,out),
    ensures vec_integral_unique_post(fmt,op,a,out),
{
    reveal(vec_integral_unique_pre);reveal(vec_integral_unique_post);
    lemma_vec_integral_unique(profile,fmt,op,a,out);
}
pub proof fn lemma_vec_integral_unique_witness(profile:FloatProfile,fmt:FloatFormat,op:IntegralRound,a:Seq<u8>)
    requires float_vec_valid(a),profile==FloatProfile::Deterministic||forall |i:nat|(i+1)*float_width(fmt)<=16 ==>
        !float_nan(#[trigger] float_lane(a,fmt,i)),
    ensures vec_integral_unique_pre(profile,fmt,op,a,vec_integral(fmt,op,a)),
{lemma_vec_integral_total(profile,fmt,op,a);reveal(vec_integral_unique_pre);}
pub open spec fn vec_integral_zero_input(fmt:FloatFormat)->Seq<u8>{pack_float_values(fmt,|i:nat|signed_zero(fmt,false))}
pub proof fn lemma_vec_integral_unique_ordinary_zero(fmt:FloatFormat,op:IntegralRound)
    ensures vec_integral_unique_pre(FloatProfile::Ordinary,fmt,op,vec_integral_zero_input(fmt),vec_integral(fmt,op,vec_integral_zero_input(fmt))),
{
    let a=vec_integral_zero_input(fmt);lemma_signed_zero_order(fmt);
    lemma_pack_float_value(fmt,|i:nat|signed_zero(fmt,false),0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies !float_nan(#[trigger] float_lane(a,fmt,i)) by{
        lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,false),i);
    }
    lemma_vec_integral_unique_witness(FloatProfile::Ordinary,fmt,op,a);
}
}
