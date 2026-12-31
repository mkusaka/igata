//! Independent standard SIMD width-change operations: extend_low/high, extmul,
//! extadd_pairwise, narrow_sat. Unsigned narrow still reads signed input.
#[path="wasm_simd_relaxed_dot_pair.rs"]
pub mod wasm_simd_relaxed_dot_pair;
use vstd::prelude::*;
use wasm_simd_relaxed_dot_pair::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::low_memory_word;
verus! {
pub ghost enum StdWidenOp{Extend,ExtMul,PairwiseAdd}
pub open spec fn width_change_valid(w:nat)->bool{w==1||w==2||w==4}
pub open spec fn width_pairwise_valid(w:nat)->bool{w==1||w==2}
pub open spec fn width_narrow_valid(w:nat)->bool{w==1||w==2}
pub open spec fn width_widen_math(w:nat,signed:bool,a:u64)->int{if signed{lane_signed(w,a)}else{lane_unsigned(w,a)}}
pub open spec fn width_widen_word(w:nat,signed:bool,a:u64)->u64{lane_encode(2*w,width_widen_math(w,signed,a))}
pub open spec fn width_extmul_word(w:nat,signed:bool,a:u64,b:u64)->u64{lane_encode(2*w,width_widen_math(w,signed,a)*width_widen_math(w,signed,b))}
pub open spec fn width_pairadd_word(w:nat,signed:bool,a:u64,b:u64)->u64{lane_encode(2*w,width_widen_math(w,signed,a)+width_widen_math(w,signed,b))}
pub open spec fn width_narrow_math(w:nat,signed_output:bool,a:u64)->int{
    let s=lane_signed(2*w,a);
    if signed_output{clamp(s,wasm_simd_integer::signed_min(w),wasm_simd_integer::signed_max(w))}else{clamp(s,0,lane_modulus(w)-1)}
}
pub open spec fn width_narrow_word(w:nat,signed_output:bool,a:u64)->u64{lane_encode(w,width_narrow_math(w,signed_output,a))}
pub proof fn lemma_width_widen_exact(w:nat,signed:bool,a:u64)
    requires width_change_valid(w),
    ensures low_memory_word(width_widen_word(w,signed,a),2*w)==width_widen_word(w,signed,a),
        signed==>lane_signed(2*w,width_widen_word(w,signed,a))==width_widen_math(w,signed,a),
        !signed==>lane_unsigned(2*w,width_widen_word(w,signed,a))==width_widen_math(w,signed,a),
{
    lemma_lane_range(w,a);let n=width_widen_math(w,signed,a);lemma_lane_encoded(2*w,n);
    if signed{lemma_signed_encode(2*w,n);}else{lemma_unsigned_encode(2*w,n);}
}
pub proof fn lemma_width_pairadd_exact(w:nat,signed:bool,a:u64,b:u64)
    requires width_pairwise_valid(w),
    ensures low_memory_word(width_pairadd_word(w,signed,a,b),2*w)==width_pairadd_word(w,signed,a,b),
        signed==>lane_signed(2*w,width_pairadd_word(w,signed,a,b))==width_widen_math(w,signed,a)+width_widen_math(w,signed,b),
        !signed==>lane_unsigned(2*w,width_pairadd_word(w,signed,a,b))==width_widen_math(w,signed,a)+width_widen_math(w,signed,b),
{
    lemma_lane_range(w,a);lemma_lane_range(w,b);let n=width_widen_math(w,signed,a)+width_widen_math(w,signed,b);lemma_lane_encoded(2*w,n);
    if signed{lemma_signed_encode(2*w,n);}else{lemma_unsigned_encode(2*w,n);}
}
pub proof fn lemma_width_narrow_exact(w:nat,signed_output:bool,a:u64)
    requires width_narrow_valid(w),
    ensures low_memory_word(width_narrow_word(w,signed_output,a),w)==width_narrow_word(w,signed_output,a),
        signed_output==>lane_signed(w,width_narrow_word(w,signed_output,a))==width_narrow_math(w,signed_output,a),
        !signed_output==>lane_unsigned(w,width_narrow_word(w,signed_output,a))==width_narrow_math(w,signed_output,a),
{
    lemma_lane_range(2*w,a);let n=width_narrow_math(w,signed_output,a);lemma_lane_encoded(w,n);
    if signed_output{lemma_signed_encode(w,n);}else{lemma_unsigned_encode(w,n);}
}
pub proof fn lemma_width_extmul_exact_bits(w:nat,signed:bool,a:u64,b:u64)
    requires width_change_valid(w),
    ensures low_memory_word(width_extmul_word(w,signed,a,b),2*w)==width_extmul_word(w,signed,a,b),
        width_extmul_word(w,signed,a,b) as int==(width_widen_math(w,signed,a)*width_widen_math(w,signed,b))%lane_modulus(2*w),
{lemma_lane_encoded(2*w,width_widen_math(w,signed,a)*width_widen_math(w,signed,b));}
pub open spec fn width_half_index(w:nat,high:bool,i:nat)->nat{if high{i+8nat/w}else{i}}
pub open spec fn vec_width_extend(w:nat,signed:bool,high:bool,a:Seq<u8>)->Option<Seq<u8>>{
    if !width_change_valid(w)||!vector_valid(a){None}else{Some(pack_int_words(2*w,|i:nat|width_widen_word(w,signed,lane_extract(a,w,width_half_index(w,high,i)).unwrap())))}
}
pub open spec fn vec_width_extmul(w:nat,signed:bool,high:bool,a:Seq<u8>,b:Seq<u8>)->Option<Seq<u8>>{
    if !width_change_valid(w)||!vector_valid(a)||!vector_valid(b){None}else{Some(pack_int_words(2*w,|i:nat|width_extmul_word(w,signed,lane_extract(a,w,width_half_index(w,high,i)).unwrap(),lane_extract(b,w,width_half_index(w,high,i)).unwrap())))}
}
pub open spec fn vec_width_pairadd(w:nat,signed:bool,a:Seq<u8>)->Option<Seq<u8>>{
    if !width_pairwise_valid(w)||!vector_valid(a){None}else{Some(pack_int_words(2*w,|i:nat|width_pairadd_word(w,signed,lane_extract(a,w,2*i).unwrap(),lane_extract(a,w,2*i+1).unwrap())))}
}
pub open spec fn narrow_source(w:nat,a:Seq<u8>,b:Seq<u8>,i:nat)->u64{
    let n=8nat/w;if i<n{lane_extract(a,2*w,i).unwrap()}else{lane_extract(b,2*w,(i-n) as nat).unwrap()}
}
pub open spec fn vec_width_narrow(w:nat,signed_output:bool,a:Seq<u8>,b:Seq<u8>)->Option<Seq<u8>>{
    if !width_narrow_valid(w)||!vector_valid(a)||!vector_valid(b){None}else{Some(pack_int_words(w,|i:nat|width_narrow_word(w,signed_output,narrow_source(w,a,b,i))))}
}
pub proof fn lemma_width_half_index(w:nat,high:bool,i:nat)
    requires width_change_valid(w),(i+1)*(2*w)<=16,
    ensures (width_half_index(w,high,i)+1)*w<=16,
{
    let n=8nat/w;if w==1{assert(n==8&&n*w==8);}else if w==2{assert(n==4&&n*w==8);}else{assert(w==4&&n==2&&n*w==8);}
    assert((i+1)*w<=8)by(nonlinear_arith)requires (i+1)*(2*w)<=16;
    assert((i+n+1)*w<=16)by(nonlinear_arith)requires (i+1)*w<=8,n*w==8;
}
pub proof fn lemma_vec_width_extend_lane(w:nat,signed:bool,high:bool,a:Seq<u8>,i:nat)
    requires width_change_valid(w),vector_valid(a),(i+1)*(2*w)<=16,
    ensures vector_valid(vec_width_extend(w,signed,high,a).unwrap()),lane_extract(vec_width_extend(w,signed,high,a).unwrap(),2*w,i)==Some(width_widen_word(w,signed,lane_extract(a,w,width_half_index(w,high,i)).unwrap())),
{
    lemma_width_half_index(w,high,i);lemma_width_widen_exact(w,signed,lane_extract(a,w,width_half_index(w,high,i)).unwrap());
    lemma_pack_int_word(2*w,|j:nat|width_widen_word(w,signed,lane_extract(a,w,width_half_index(w,high,j)).unwrap()),i);
}
pub proof fn lemma_vec_width_extmul_lane(w:nat,signed:bool,high:bool,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires width_change_valid(w),vector_valid(a),vector_valid(b),(i+1)*(2*w)<=16,
    ensures vector_valid(vec_width_extmul(w,signed,high,a,b).unwrap()),lane_extract(vec_width_extmul(w,signed,high,a,b).unwrap(),2*w,i)==Some(width_extmul_word(w,signed,lane_extract(a,w,width_half_index(w,high,i)).unwrap(),lane_extract(b,w,width_half_index(w,high,i)).unwrap())),
{
    lemma_width_half_index(w,high,i);lemma_width_extmul_exact_bits(w,signed,lane_extract(a,w,width_half_index(w,high,i)).unwrap(),lane_extract(b,w,width_half_index(w,high,i)).unwrap());
    lemma_pack_int_word(2*w,|j:nat|width_extmul_word(w,signed,lane_extract(a,w,width_half_index(w,high,j)).unwrap(),lane_extract(b,w,width_half_index(w,high,j)).unwrap()),i);
}
pub proof fn lemma_vec_width_pairadd_lane(w:nat,signed:bool,a:Seq<u8>,i:nat)
    requires width_pairwise_valid(w),vector_valid(a),(i+1)*(2*w)<=16,
    ensures vector_valid(vec_width_pairadd(w,signed,a).unwrap()),lane_extract(vec_width_pairadd(w,signed,a).unwrap(),2*w,i)==Some(width_pairadd_word(w,signed,lane_extract(a,w,2*i).unwrap(),lane_extract(a,w,2*i+1).unwrap())),
{
    assert((2*i+1)*w<=16&&(2*i+2)*w<=16)by(nonlinear_arith)requires (i+1)*(2*w)<=16,w>0;
    lemma_width_pairadd_exact(w,signed,lane_extract(a,w,2*i).unwrap(),lane_extract(a,w,2*i+1).unwrap());
    lemma_pack_int_word(2*w,|j:nat|width_pairadd_word(w,signed,lane_extract(a,w,2*j).unwrap(),lane_extract(a,w,2*j+1).unwrap()),i);
}
pub proof fn lemma_vec_width_narrow_lane(w:nat,signed_output:bool,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires width_narrow_valid(w),vector_valid(a),vector_valid(b),(i+1)*w<=16,
    ensures vector_valid(vec_width_narrow(w,signed_output,a,b).unwrap()),lane_extract(vec_width_narrow(w,signed_output,a,b).unwrap(),w,i)==Some(width_narrow_word(w,signed_output,narrow_source(w,a,b,i))),
{
    let n=8nat/w;if w==1{assert(n==8&&n*w==8);}else if w==2{assert(n==4&&n*w==8);}else{assert(w==4&&n==2&&n*w==8);}
    if i<n{assert((i+1)*(2*w)<=16)by(nonlinear_arith)requires i<n,n*w==8,w>0;}
    else{assert(((i-n)+1)*(2*w)<=16)by(nonlinear_arith)requires i>=n,(i+1)*w<=16,n*w==8,w>0;}
    lemma_width_narrow_exact(w,signed_output,narrow_source(w,a,b,i));
    lemma_pack_int_word(w,|j:nat|width_narrow_word(w,signed_output,narrow_source(w,a,b,j)),i);
}
}
