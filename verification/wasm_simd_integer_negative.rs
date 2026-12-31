//! Deliberately incorrect SIMD lane arithmetic and mask contracts.
mod wasm_simd_integer;
use vstd::prelude::*;
use wasm_simd_integer::*;
use wasm_simd_integer::wasm_simd_bytes::*;
use wasm_simd_integer::wasm_simd_bytes::wasm_semantics::*;
verus! {
proof fn incorrect_signed_sat_add_wraps_positive_max()
    ensures lane_binary(1,LaneBinary::SatAddS,127,1)==Some(128u64),
{
    lemma_lane_saturation(1,127,1);lemma_signed_encode(1,127);
}
proof fn incorrect_signed_sat_sub_wraps_negative_min()
    ensures lane_binary(1,LaneBinary::SatSubS,128,1)==Some(127u64),
{
    lemma_lane_saturation(1,128,1);lemma_signed_encode(1,-128);
}
proof fn incorrect_unsigned_sat_sub_underflows()
    ensures lane_binary(1,LaneBinary::SatSubU,0,1)==Some(255u64),
{lemma_lane_saturation(1,0,1);}
proof fn incorrect_unsigned_sat_add_wraps()
    ensures lane_binary(2,LaneBinary::SatAddU,65535,1)==Some(0u64),
{lemma_lane_saturation(2,65535,1);}
proof fn incorrect_mul_overflow_saturates_instead_of_wrapping()
    ensures lane_binary(2,LaneBinary::Mul,65535,2)==Some(65535u64),
{lemma_lane_binary_range(2,LaneBinary::Mul,65535,2);}
proof fn incorrect_true_comparison_returns_scalar_one()
    ensures lane_binary(8,LaneBinary::Eq,9,9)==Some(1u64),
{lemma_lane_comparison_masks(8,9,9);}
proof fn incorrect_signed_cmp_treats_high_bit_as_unsigned()
    ensures lane_binary(1,LaneBinary::LtS,255,1)==Some(0u64),
{lemma_lane_comparison_masks(1,255,1);}
proof fn incorrect_wasm_has_i64x2_unsigned_less_than()
    ensures lane_binary(8,LaneBinary::LtU,1,2).is_some(),
{}
proof fn incorrect_wasm_has_i8x16_mul()
    ensures lane_binary(1,LaneBinary::Mul,1,2).is_some(),
{}
proof fn incorrect_wrapping_add_carries_into_neighbor_lane()
    ensures ({
        let a=lane_splat(1,255);let b=lane_replace(lane_splat(1,0),1,0,1).unwrap();
        lane_extract(vector_lane_binary(a,b,1,LaneBinary::Add).unwrap(),1,1)==Some(0u64)
    }),
{
    let a=lane_splat(1,255);let z=lane_splat(1,0);
    lemma_splat_lane(1,255,1);lemma_splat_lane(1,0,1);
    lemma_lane_replace_extract(z,1,0,1);lemma_other_lane_unchanged(z,1,0,1,1);
    let b=lane_replace(z,1,0,1).unwrap();lemma_vector_lane_binary(a,b,1,LaneBinary::Add,1);
}
}
