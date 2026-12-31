//! Incorrect integral rounding sign, tie and exactness contracts.
mod wasm_float_integral;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
use wasm_float_integral::*;
use wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_integral::wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {
pub proof fn lemma_integral_fraction_examples()
    ensures round_integral_magnitude(FloatBits::F32(0xbf00_0000),IntegralRound::Ceil)==0,
        round_integral_magnitude(FloatBits::F32(0xbf00_0000),IntegralRound::Floor)==1,
        round_integral_magnitude(FloatBits::F32(0xbf00_0000),IntegralRound::Nearest)==0,
        round_integral_magnitude(FloatBits::F32(0xbfc0_0000),IntegralRound::Trunc)==1,
        round_integral_magnitude(FloatBits::F32(0xbfc0_0000),IntegralRound::Nearest)==2,
        round_integral_magnitude(FloatBits::F32(0x4020_0000),IntegralRound::Nearest)==2,
{
    let half=FloatBits::F32(0xbf00_0000);let onehalf=FloatBits::F32(0xbfc0_0000);let twohalf=FloatBits::F32(0x4020_0000);
    assert((0xbf00_0000u32&0x7fff_ffffu32)==0x3f00_0000u32&&(0xbf00_0000u32&0x8000_0000u32)!=0
      &&(0xbfc0_0000u32&0x7fff_ffffu32)==0x3fc0_0000u32&&(0xbfc0_0000u32&0x8000_0000u32)!=0
      &&(0x4020_0000u32&0x7fff_ffffu32)==0x4020_0000u32&&(0x4020_0000u32&0x8000_0000u32)==0)by(bit_vector);
    assert(0x3f00_0000int/8388608==126&&0x3f00_0000int%8388608==0
      &&0x3fc0_0000int/8388608==127&&0x3fc0_0000int%8388608==4194304
      &&0x4020_0000int/8388608==128&&0x4020_0000int%8388608==2097152)by(compute_only);
    lemma_fraction_unit_powers();lemma_two_power_add(23,125);lemma_two_power_add(23,126);lemma_two_power_add(23,127);
    assert(two_power(149)==2*two_power(148));lemma_two_power_positive(148);
    let p=two_power(148);let d=two_power(149);
    assert(scaled_magnitude(half)==p);
    lemma_two_power_add(22,126);lemma_two_power_add(21,127);
    assert(two_power(22)==4194304&&two_power(21)==2097152)by(compute_only);
    assert(exponent_field(onehalf)==127&&fraction_field(onehalf)==4194304);
    assert(exponent_field(twohalf)==128&&fraction_field(twohalf)==2097152);
    let u=two_power(126);let w=two_power(127);
    assert(p==4194304*u&&p==2097152*w);
    assert(scaled_magnitude(onehalf)==12582912*u);
    assert(scaled_magnitude(twohalf)==10485760*w);
    assert(scaled_magnitude(onehalf)==3*p)by(nonlinear_arith)
        requires scaled_magnitude(onehalf)==12582912*u,p==4194304*u;
    assert(scaled_magnitude(twohalf)==5*p)by(nonlinear_arith)
        requires scaled_magnitude(twohalf)==10485760*w,p==2097152*w;
    lemma_fundamental_div_mod_converse(p,d,0,p);
    lemma_fundamental_div_mod_converse(3*p,d,1,p);
    lemma_fundamental_div_mod_converse(5*p,d,2,p);
}
proof fn incorrect_ceil_negative_half_loses_zero_sign()
    ensures rounded_integral_finite(FloatBits::F32(0xbf00_0000),IntegralRound::Ceil)==signed_zero(FloatFormat::F32,false),
{
    let v=FloatBits::F32(0xbf00_0000);
    assert((0xbf00_0000u32&0x7fff_ffffu32)==0x3f00_0000u32&&(0xbf00_0000u32&0x8000_0000u32)!=0)by(bit_vector);
    lemma_integral_round_exact(v,IntegralRound::Ceil);lemma_signed_zero_order(FloatFormat::F32);
}
proof fn incorrect_floor_negative_half_rounds_to_zero()
    ensures scaled_magnitude(rounded_integral_finite(FloatBits::F32(0xbf00_0000),IntegralRound::Floor))==0,
{
    let v=FloatBits::F32(0xbf00_0000);assert((0xbf00_0000u32&0x7fff_ffffu32)==0x3f00_0000u32)by(bit_vector);
    lemma_integral_fraction_examples();lemma_integral_round_exact(v,IntegralRound::Floor);lemma_two_power_positive(149);
}
proof fn incorrect_nearest_half_rounds_away()
    ensures round_integral_magnitude(FloatBits::F32(0xbf00_0000),IntegralRound::Nearest)==1,
{lemma_integral_fraction_examples();}
proof fn incorrect_trunc_negative_fraction_floors()
    ensures round_integral_magnitude(FloatBits::F32(0xbfc0_0000),IntegralRound::Trunc)==2,
{lemma_integral_fraction_examples();}
proof fn incorrect_nearest_odd_tie_down()
    ensures round_integral_magnitude(FloatBits::F32(0xbfc0_0000),IntegralRound::Nearest)==1,
{lemma_integral_fraction_examples();}
proof fn incorrect_nearest_even_tie_up()
    ensures round_integral_magnitude(FloatBits::F32(0x4020_0000),IntegralRound::Nearest)==3,
{lemma_integral_fraction_examples();}
proof fn incorrect_integral_round_infinity_to_zero()
    ensures integral_round_allowed(FloatProfile::Ordinary,IntegralRound::Floor,FloatBits::F64(0x7ff0_0000_0000_0000),FloatBits::F64(0)),
{
    assert((0x7ff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0000u64)by(bit_vector);
}
proof fn incorrect_integral_round_deterministic_negative_nan()
    ensures integral_round_allowed(FloatProfile::Deterministic,IntegralRound::Nearest,FloatBits::F32(0x7fc0_0001),FloatBits::F32(0xffc0_0000)),
{
    assert((0x7fc0_0001u32&0x7fff_ffffu32)==0x7fc0_0001u32)by(bit_vector);
}
}
