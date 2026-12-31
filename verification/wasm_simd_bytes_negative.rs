//! Deliberately incorrect v128 byte/lane/source transition contracts.
mod wasm_simd_bytes;
use vstd::prelude::*;
use wasm_simd_bytes::*;
use wasm_simd_bytes::wasm_semantics::*;
verus! {

pub open spec fn sample()->Seq<u8>{Seq::new(16,|i:int|i as u8)}
pub open spec fn ones()->Seq<u8>{Seq::new(16,|i:int|1u8)}
pub open spec fn twos()->Seq<u8>{Seq::new(16,|i:int|2u8)}
proof fn incorrect_lane_replace_destroys_adjacent_byte()
    ensures lane_replace(sample(),1,3,255).unwrap()[4]==255u8,
{
    assert(lane_valid(sample(),1,3));
    lemma_lane_replace_extract(sample(),1,3,255);
}
proof fn incorrect_lane_replace_does_not_truncate_low_byte()
    ensures lane_extract(lane_replace(sample(),1,3,0x100).unwrap(),1,3)==Some(0x100u64),
{
    assert(lane_valid(sample(),1,3));lemma_lane_replace_extract(sample(),1,3,0x100);
}
proof fn incorrect_splat_omits_last_lane()
    ensures lane_extract(lane_splat(2,0x1234),2,7)!=Some(0x1234u64),
{lemma_splat_lane(2,0x1234,7);}
proof fn incorrect_half_pack_swaps_low_high()
    ensures vector_halves(halves_to_vector(0x1234,0x5678))==Some((0x5678u64,0x1234u64)),
{lemma_halves_roundtrip(0x1234,0x5678);}
proof fn incorrect_shuffle_second_half_selects_first_input()
    ensures shuffle(ones(),twos(),Seq::new(16,|i:int|(16+i) as u8))==Some(ones()),
{lemma_shuffle_identity(ones(),twos());assert(ones()[0]!=twos()[0]);}
proof fn incorrect_swizzle_out_of_range_wraps_to_input()
    ensures swizzle(ones(),Seq::new(16,|i:int|255u8))==Some(ones()),
{lemma_shuffle_identity(ones(),twos());}
proof fn incorrect_bitselect_zero_chooses_first()
    ensures bitselect(ones(),twos(),Seq::new(16,|i:int|0u8))==Some(ones()),
{lemma_bitselect_uniform(ones(),twos());assert(ones()[0]!=twos()[0]);}
proof fn incorrect_bitselect_allones_chooses_second()
    ensures bitselect(ones(),twos(),Seq::new(16,|i:int|255u8))==Some(twos()),
{lemma_bitselect_uniform(ones(),twos());assert(ones()[0]!=twos()[0]);}
proof fn incorrect_signed_i8_lane_extract_zero_extends()
    ensures simd_extract_result(1,true,255)==Value::I32(255),
{
    assert(255int%256==255);
    assert(signed_low(255,256)==-1);
}
proof fn incorrect_out_of_range_lane_is_accepted()
    ensures lane_extract(sample(),2,8).is_some(),
{}
}
