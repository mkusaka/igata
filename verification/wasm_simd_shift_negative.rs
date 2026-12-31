//! Incorrect SIMD lane shift rules.
mod wasm_simd_shift;
use vstd::prelude::*;
use wasm_simd_shift::*;
use wasm_simd_shift::wasm_simd_integer::*;
use wasm_simd_shift::wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_shift::wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_i8_count_8_not_masked()
    ensures lane_shift(1,LaneShift::Left,3,8)==Some(0u64),
{lemma_lane_shift_zero(1,LaneShift::Left,3,8);lemma_lane_shift_count(1,8);}
proof fn incorrect_i16_count_32_not_masked()
    ensures lane_shift(2,LaneShift::RightU,0x1234,32)==Some(0u64),
{lemma_lane_shift_zero(2,LaneShift::RightU,0x1234,32);lemma_lane_shift_count(2,32);}
proof fn incorrect_i64_count_64_not_masked()
    ensures lane_shift(8,LaneShift::RightS,0x8000_0000_0000_0000,64)==Some(u64::MAX),
{lemma_lane_shift_zero(8,LaneShift::RightS,0x8000_0000_0000_0000,64);lemma_lane_shift_count(8,64);}
proof fn incorrect_i8_signed_shift_is_unsigned()
    ensures lane_shift(1,LaneShift::RightS,0x80,1)==Some(0x40u64),
{lemma_lane_shift_examples();}
proof fn incorrect_i16_unsigned_shift_sign_extends()
    ensures lane_shift(2,LaneShift::RightU,0x8000,1)==Some(0xc000u64),
{lemma_lane_shift_examples();}
proof fn incorrect_i64_signed_shift_does_not_fill()
    ensures lane_shift(8,LaneShift::RightS,0x8000_0000_0000_0000,1)==Some(0x4000_0000_0000_0000u64),
{lemma_lane_shift_examples();}
proof fn incorrect_vector_shift_writes_cross_lane_bits()
    ensures lane_extract(vector_lane_shift(lane_replace(lane_splat(1,0),1,0,0x80).unwrap(),1,LaneShift::Left,1).unwrap(),1,1)==Some(1u64),
{
    let z=lane_splat(1,0);lemma_splat_lane(1,0,1);lemma_lane_replace_extract(z,1,0,0x80);
    lemma_other_lane_unchanged(z,1,0,1,0x80);
    let a=lane_replace(z,1,0,0x80).unwrap();
    lemma_vector_lane_shift(a,1,LaneShift::Left,1,1);lemma_lane_shift_zero(1,LaneShift::Left,0,1);
}
proof fn incorrect_vector_shift_accepts_i64_scalar_count()
    ensures simd_shift_step(SimdFrame{pc:0,locals:Seq::empty(),stack:seq![SimdOperand::Vector(lane_splat(1,0)),SimdOperand::Int(Value::I64(1))],store:Store{memories:Seq::empty(),globals:Seq::empty()}},1,LaneShift::Left)!=SimdTransition::Invalid,
{reveal(simd_shift_step);}
}
