//! Finite witness differentiating both fixed relaxed FMA choices: a largest
//! finite input times two plus its negative is representable if fused, yet
//! the separately rounded multiplication overflows to infinity. Both f32/f64.
#[path="wasm_simd_float_relaxed_fma_finite.rs"]
pub mod wasm_simd_float_relaxed_fma_finite;
use vstd::prelude::*;
use wasm_simd_float_relaxed_fma_finite::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding_total::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_simd_float_relaxed_fma_finite::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub open spec fn exact_two(fmt:FloatFormat)->FloatBits{
    if fmt==FloatFormat::F32{FloatBits::F32(0x4000_0000)}else{FloatBits::F64(0x4000_0000_0000_0000)}
}
pub proof fn lemma_exact_two(fmt:FloatFormat)
    ensures finite(exact_two(fmt)),float_format(exact_two(fmt))==fmt,!float_sign(exact_two(fmt)),
        scaled_magnitude(exact_two(fmt))==2*two_power(min_subnormal_scale(fmt)),
{
    lemma_fraction_unit_powers();let v=exact_two(fmt);
    match fmt{
        FloatFormat::F32=>{
            assert((0x4000_0000u32&0x7fff_ffffu32)==0x4000_0000u32&&(0x4000_0000u32&0x8000_0000u32)==0)by(bit_vector);
            assert(0x4000_0000int/8388608==128&&0x4000_0000int%8388608==0)by(compute_only);
            assert(exponent_field(v)==128&&fraction_field(v)==0);
            lemma_two_power_add(23,127);lemma_two_power_add(149,1);
        },FloatFormat::F64=>{
            assert((0x4000_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x4000_0000_0000_0000u64&&(0x4000_0000_0000_0000u64&0x8000_0000_0000_0000u64)==0)by(bit_vector);
            assert(0x4000_0000_0000_0000int/4503599627370496==1024&&0x4000_0000_0000_0000int%4503599627370496==0)by(compute_only);
            assert(exponent_field(v)==1024&&fraction_field(v)==0);
            lemma_two_power_add(52,1023);lemma_two_power_add(1074,1);
        }
    }
}
pub proof fn lemma_fma_overflow_cancel_diff(fmt:FloatFormat)
    ensures finite_fma_supported(max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt))),
        finite_relaxed_fma(FloatProfile::Ordinary,true,RelaxedFmaOp::Madd,max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt)))==max_finite(fmt),
        finite_relaxed_fma(FloatProfile::Ordinary,false,RelaxedFmaOp::Madd,max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt)))==signed_infinity(fmt,false),
        finite_relaxed_fma(FloatProfile::Ordinary,true,RelaxedFmaOp::Madd,max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt)))!=
            finite_relaxed_fma(FloatProfile::Ordinary,false,RelaxedFmaOp::Madd,max_finite(fmt),exact_two(fmt),float_neg(max_finite(fmt))),
{
    let a=max_finite(fmt);let b=exact_two(fmt);let c=float_neg(a);let m=scaled_magnitude(a);let unit=two_power(min_subnormal_scale(fmt));let ulp=finite_max_ulp(fmt);
    lemma_max_finite(fmt);lemma_exact_two(fmt);lemma_neg_scaled(a);lemma_float_sign_ops(a,a);lemma_fraction_unit_powers();
    lemma_two_power_positive(min_subnormal_scale(fmt));lemma_signed_infinity_format(fmt,false);
    assert(m>=ulp)by(nonlinear_arith)requires ulp>0,m==(2*fraction_unit(fmt)-1)*ulp,fraction_unit(fmt)>=1;
    assert(m>0&&unit>0);let op=RelaxedFmaOp::Madd;
    assert(finite_fma_numerator(op,a,b,c)==m*unit)by(nonlinear_arith)requires
        finite_fma_numerator(op,a,b,c)==m*(2*unit)+(-m)*unit;
    assert(m*unit>0)by(nonlinear_arith)requires m>0,unit>0;
    assert(finite_fma_exact(op,a,b,c)==ExactMagnitude{negative:false,numerator:m*unit,denominator:unit});
    lemma_round_exact_value(a,unit);lemma_finite_fused_fma(op,a,b,c);
    assert(finite_fused_fma(op,a,b,c)==a);
    let x=exact_finite_binary(FloatArithmetic::Mul,a,b).unwrap();
    assert(x==ExactMagnitude{negative:false,numerator:m*(2*unit),denominator:unit});
    assert(2*x.numerator>=(2*m+ulp)*x.denominator)by(nonlinear_arith)requires
        x.numerator==m*(2*unit),x.denominator==unit,m>=ulp,m>0,unit>0;
    assert(round_overflows(fmt,x));lemma_exact_binary_well_formed(FloatArithmetic::Mul,a,b);
    lemma_round_rational_total_unique(fmt,x);reveal(round_ties_even);
    assert(arithmetic_witness(FloatArithmetic::Mul,a,b)==signed_infinity(fmt,false));
    assert(finite_unfused_fma(op,a,b,c)==signed_infinity(fmt,false));
}
pub open spec fn repeated_float(fmt:FloatFormat,v:FloatBits)->Seq<u8>{pack_float_values(fmt,|i:nat|v)}
pub proof fn lemma_vec_fma_overflow_cancel_diff(fmt:FloatFormat)
    ensures vec_finite_relaxed_fma_supported(fmt,repeated_float(fmt,max_finite(fmt)),repeated_float(fmt,exact_two(fmt)),repeated_float(fmt,float_neg(max_finite(fmt)))),
        vec_finite_relaxed_fma(FloatProfile::Ordinary,true,fmt,RelaxedFmaOp::Madd,repeated_float(fmt,max_finite(fmt)),repeated_float(fmt,exact_two(fmt)),repeated_float(fmt,float_neg(max_finite(fmt))))!=
            vec_finite_relaxed_fma(FloatProfile::Ordinary,false,fmt,RelaxedFmaOp::Madd,repeated_float(fmt,max_finite(fmt)),repeated_float(fmt,exact_two(fmt)),repeated_float(fmt,float_neg(max_finite(fmt)))),
{
    let p=FloatProfile::Ordinary;let op=RelaxedFmaOp::Madd;let x=max_finite(fmt);let y=exact_two(fmt);let z=float_neg(x);
    let a=repeated_float(fmt,x);let b=repeated_float(fmt,y);let c=repeated_float(fmt,z);
    lemma_fma_overflow_cancel_diff(fmt);lemma_pack_float_value(fmt,|i:nat|x,0);lemma_pack_float_value(fmt,|i:nat|y,0);lemma_pack_float_value(fmt,|i:nat|z,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies #[trigger] finite_fma_supported(float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(c,fmt,i)) by{
        lemma_pack_float_value(fmt,|j:nat|x,i);lemma_pack_float_value(fmt,|j:nat|y,i);lemma_pack_float_value(fmt,|j:nat|z,i);
    }
    lemma_vec_finite_relaxed_fma_lane(p,true,fmt,op,a,b,c,0);lemma_vec_finite_relaxed_fma_lane(p,false,fmt,op,a,b,c,0);
}
}
