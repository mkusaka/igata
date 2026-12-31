mod wasm_float_sqrt;
use vstd::prelude::*;
use wasm_float_sqrt::*;
use wasm_float_sqrt::wasm_float_rounding_total::*;
use wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::*;
use wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_sqrt::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_valid_radicand_has_no_result(fmt:FloatFormat,rad:int)
    requires 0<=rad<=square(sqrt_mag(fmt,max_finite_index(fmt))),
    ensures !sqrt_index_allowed(fmt,rad,sqrt_rounded_index(fmt,rad)),
{lemma_sqrt_index_total(fmt,rad);}
proof fn incorrect_two_nearest_sqrt_indices(fmt:FloatFormat,rad:int,a:nat,b:nat)
    requires sqrt_index_allowed(fmt,rad,a),sqrt_index_allowed(fmt,rad,b),
    ensures a!=b,
{lemma_sqrt_index_unique(fmt,rad,a,b);}
proof fn incorrect_exact_square_rounds_elsewhere(fmt:FloatFormat,i:nat)
    requires i<=max_finite_index(fmt),
    ensures sqrt_rounded_index(fmt,square(sqrt_mag(fmt,i)))!=i,
{lemma_sqrt_exact_square_index(fmt,i);}
proof fn incorrect_midpoint_chooses_odd_low(fmt:FloatFormat,rad:int,i:nat)
    requires i<max_finite_index(fmt),!index_even(i),4*rad==midpoint_squared(fmt,i),
    ensures sqrt_index_allowed(fmt,rad,i),
{}
proof fn incorrect_negative_zero_sqrt_loses_sign(fmt:FloatFormat)
    ensures sqrt_witness(signed_zero(fmt,true))==signed_zero(fmt,false),
{lemma_signed_zero_order(fmt);lemma_sqrt_total(FloatProfile::Ordinary,signed_zero(fmt,true));}
proof fn incorrect_negative_nonzero_sqrt_is_not_nan()
    ensures sqrt_witness(FloatBits::F32(0xbf80_0000))!=positive_canonical_nan(FloatFormat::F32),
{
    assert((0xbf80_0000u32&0x8000_0000u32)!=0&&(0xbf80_0000u32&0x7fff_ffffu32)==0x3f80_0000u32)by(bit_vector);
    lemma_sqrt_total(FloatProfile::Deterministic,FloatBits::F32(0xbf80_0000));
}
proof fn incorrect_positive_finite_sqrt_can_overflow(v:FloatBits)
    requires finite(v),!float_sign(v),!float_zero(v),
    ensures float_inf(sqrt_witness(v)),
{
    let fmt=float_format(v);lemma_sqrt_rad_bound(v);
    lemma_sqrt_index_total(fmt,sqrt_rad(v));
    lemma_positive_index(fmt,sqrt_rounded_index(fmt,sqrt_rad(v)));
}
proof fn incorrect_positive_infinity_sqrt_zero()
    ensures sqrt_witness(FloatBits::F64(0x7ff0_0000_0000_0000))==FloatBits::F64(0),
{
    assert((0x7ff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0000u64&&(0x7ff0_0000_0000_0000u64&0x8000_0000_0000_0000u64)==0)by(bit_vector);
}
}
