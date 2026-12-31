//! Independent ordinary/deterministic SIMD float lane arithmetic, compare,
//! min/max and sign-bit operations over 16-byte vectors. Relaxed SIMD and
//! fused operations remain separate.
#[path="wasm_float_arithmetic_total.rs"]
pub mod wasm_float_arithmetic_total;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
use wasm_float_arithmetic_total::*;
use wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::TableExtendedStore;
use wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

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

pub open spec fn vec_arithmetic(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|arithmetic_witness(op,float_lane(a,fmt,i),float_lane(b,fmt,i)))
}
pub open spec fn vec_arithmetic_allowed(profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(b)&&float_vec_valid(out)&&
        forall |i:nat|(i+1)*float_width(fmt)<=16==>
            #[trigger] arithmetic_result_allowed(profile,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(out,fmt,i))
}
pub proof fn lemma_vec_arithmetic_lane(profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_lane_valid(b,fmt,i),
    ensures float_lane(vec_arithmetic(fmt,op,a,b),fmt,i)==arithmetic_witness(op,float_lane(a,fmt,i),float_lane(b,fmt,i)),
        arithmetic_result_allowed(profile,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(vec_arithmetic(fmt,op,a,b),fmt,i)),
        float_vec_valid(vec_arithmetic(fmt,op,a,b)),
{
    let x=float_lane(a,fmt,i);let y=float_lane(b,fmt,i);
    assert(float_format(x)==fmt&&float_format(y)==fmt);
    lemma_arithmetic_total(profile,op,x,y);
    reveal(arithmetic_result_allowed);
    let res=arithmetic_witness(op,x,y);
    assert(float_format(res)==fmt);
    lemma_pack_float_value(fmt,|j:nat|arithmetic_witness(op,float_lane(a,fmt,j),float_lane(b,fmt,j)),i);
}
pub proof fn lemma_vec_arithmetic_total(profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
    ensures vec_arithmetic_allowed(profile,fmt,op,a,b,vec_arithmetic(fmt,op,a,b)),
{
    let out=vec_arithmetic(fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] arithmetic_result_allowed(profile,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(out,fmt,i)) by{
        lemma_vec_arithmetic_lane(profile,fmt,op,a,b,i);
    }
}
pub proof fn lemma_vec_arithmetic_lane_unique(profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>,i:nat)
    requires vec_arithmetic_allowed(profile,fmt,op,a,b,out),float_lane_valid(a,fmt,i),
        profile==FloatProfile::Deterministic||!arithmetic_nan_case(op,float_lane(a,fmt,i),float_lane(b,fmt,i)),
    ensures float_lane(out,fmt,i)==float_lane(vec_arithmetic(fmt,op,a,b),fmt,i),
{
    let x=float_lane(a,fmt,i);let y=float_lane(b,fmt,i);
    lemma_vec_arithmetic_lane(profile,fmt,op,a,b,i);lemma_arithmetic_total(profile,op,x,y);
    assert((i+1)*float_width(fmt)<=16);
    assert(arithmetic_result_allowed(profile,op,x,y,float_lane(out,fmt,i)));
    assert(float_lane(out,fmt,i)==arithmetic_witness(op,x,y));
}
pub ghost enum FloatVecSign{Abs,Neg}
pub open spec fn sign_lane(op:FloatVecSign,v:FloatBits)->FloatBits{
    if op==FloatVecSign::Abs{float_abs(v)}else{float_neg(v)}
}
pub open spec fn vec_sign(fmt:FloatFormat,op:FloatVecSign,a:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|sign_lane(op,float_lane(a,fmt,i)))
}
pub proof fn lemma_vec_sign_lane(fmt:FloatFormat,op:FloatVecSign,a:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),
    ensures float_lane(vec_sign(fmt,op,a),fmt,i)==sign_lane(op,float_lane(a,fmt,i)),
        float_magnitude(float_lane(vec_sign(fmt,op,a),fmt,i))==float_magnitude(float_lane(a,fmt,i)),
{
    let v=float_lane(a,fmt,i);lemma_float_sign_ops(v,v);
    lemma_pack_float_value(fmt,|j:nat|sign_lane(op,float_lane(a,fmt,j)),i);
}
pub open spec fn float_lane_compare_mask(fmt:FloatFormat,op:FloatCompare,a:FloatBits,b:FloatBits)->u64{
    if float_compare(op,a,b)==Some(1u32){if fmt==FloatFormat::F32{0xffff_ffffu64}else{u64::MAX}}else{0u64}
}
pub open spec fn vec_float_compare(fmt:FloatFormat,op:FloatCompare,a:Seq<u8>,b:Seq<u8>)->Seq<u8>{
    pack_float_words(fmt,|i:nat|float_lane_compare_mask(fmt,op,float_lane(a,fmt,i),float_lane(b,fmt,i)))
}
pub proof fn lemma_vec_float_compare_lane(fmt:FloatFormat,op:FloatCompare,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_lane_valid(b,fmt,i),
    ensures load_le_width(vec_float_compare(fmt,op,a,b),i*float_width(fmt),float_width(fmt))==
        Some(float_lane_compare_mask(fmt,op,float_lane(a,fmt,i),float_lane(b,fmt,i))),
{
    let x=float_lane(a,fmt,i);let y=float_lane(b,fmt,i);
    assert((0xffff_ffffu64&0xffff_ffffu64)==0xffff_ffffu64&&(0u64&0xffff_ffffu64)==0u64)by(bit_vector);
    assert(low_memory_word(float_lane_compare_mask(fmt,op,x,y),float_width(fmt))==float_lane_compare_mask(fmt,op,x,y));
    lemma_pack_float_word(fmt,|j:nat|float_lane_compare_mask(fmt,op,float_lane(a,fmt,j),float_lane(b,fmt,j)),i);
}
pub open spec fn minmax_witness(op:FloatMinMax,a:FloatBits,b:FloatBits)->FloatBits{
    if float_nan(a)||float_nan(b){positive_canonical_nan(float_format(a))}
    else{non_nan_minmax(op,a,b).unwrap()}
}
pub open spec fn vec_minmax(fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|minmax_witness(op,float_lane(a,fmt,i),float_lane(b,fmt,i)))
}
pub proof fn lemma_vec_minmax_lane(profile:FloatProfile,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_lane_valid(b,fmt,i),
    ensures minmax_result_allowed(profile,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(vec_minmax(fmt,op,a,b),fmt,i)),
{
    let x=float_lane(a,fmt,i);let y=float_lane(b,fmt,i);let out=minmax_witness(op,x,y);
    if float_nan(x)||float_nan(y){lemma_nan_result_profile(profile,x,y,out);}
    else{lemma_non_nan_minmax(x,y);}
    assert(minmax_result_allowed(profile,op,x,y,out));
    assert(float_format(out)==fmt);
    lemma_pack_float_value(fmt,|j:nat|minmax_witness(op,float_lane(a,fmt,j),float_lane(b,fmt,j)),i);
}
pub ghost struct FloatVecFrame{pub pc:nat,pub locals:Seq<Seq<u8>>,pub stack:Seq<Seq<u8>>,pub store:TableExtendedStore}
pub ghost enum FloatVecStep{Next(FloatVecFrame),Invalid,RejectedChoice}
#[verifier::opaque]
pub open spec fn vec_arithmetic_step(s:FloatVecFrame,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,out:Seq<u8>)->FloatVecStep{
    let n=s.stack.len();
    if n<2{FloatVecStep::Invalid}else{
        let a=s.stack[(n-2) as int];let b=s.stack.last();
        if !float_vec_valid(a)||!float_vec_valid(b){FloatVecStep::Invalid}
        else if !vec_arithmetic_allowed(profile,fmt,op,a,b,out){FloatVecStep::RejectedChoice}
        else{FloatVecStep::Next(FloatVecFrame{pc:s.pc+1,stack:s.stack.subrange(0,(n-2) as int).push(out),..s})}
    }
}
pub proof fn lemma_vec_arithmetic_step(s:FloatVecFrame,profile:FloatProfile,fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==a,s.stack.last()==b,float_vec_valid(a),float_vec_valid(b),
    ensures vec_arithmetic_step(s,profile,fmt,op,vec_arithmetic(fmt,op,a,b))==
        FloatVecStep::Next(FloatVecFrame{pc:s.pc+1,stack:s.stack.subrange(0,(s.stack.len()-2) as int).push(vec_arithmetic(fmt,op,a,b)),..s}),
{
    lemma_vec_arithmetic_total(profile,fmt,op,a,b);reveal(vec_arithmetic_step);
}
}
