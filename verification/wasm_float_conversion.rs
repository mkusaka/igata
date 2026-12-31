//! Integer-to-float and f32/f64 width conversions in the independent exact
//! rational rounding model. No actual hardware or compiler code is executed.
#[path="wasm_float_rounding_total.rs"]
pub mod wasm_float_rounding_total;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
use wasm_float_rounding_total::*;
use wasm_float_rounding_total::wasm_float_rounding::*;
use wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
use wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn int_to_float_exact(v:Value,signed:bool,fmt:FloatFormat)->ExactMagnitude {
    let n=decode_integer(v,signed);
    ExactMagnitude{negative:n<0,numerator:int_abs(n)*two_power(min_subnormal_scale(fmt)),denominator:1}
}
pub open spec fn int_to_float(v:Value,signed:bool,fmt:FloatFormat)->FloatBits{
    rounded_rational(fmt,int_to_float_exact(v,signed,fmt))
}

pub proof fn lemma_decode_range(v:Value,signed:bool)
    ensures integer_minimum(value_type(v),signed)<=decode_integer(v,signed)<=integer_maximum(value_type(v),signed),
        0<=int_abs(decode_integer(v,signed))<18446744073709551616,
{
}
pub proof fn lemma_integer_to_float_no_overflow(v:Value,signed:bool,fmt:FloatFormat)
    ensures exact_well_formed(int_to_float_exact(v,signed,fmt)),!round_overflows(fmt,int_to_float_exact(v,signed,fmt)),
{
    lemma_decode_range(v,signed);lemma_max_finite(fmt);
    let scale=min_subnormal_scale(fmt);let d=two_power(scale);
    let n=int_abs(decode_integer(v,signed));
    lemma_two_power_positive(scale);
    assert(n*d>=0)by(nonlinear_arith)requires n>=0,d>0;
    assert(two_power(64)==18446744073709551616)by(compute_only);
    lemma_two_power_add(64,scale);
    let big=two_power(64+scale);
    assert(n*d<big)by(nonlinear_arith)requires n<18446744073709551616,d>0,big==18446744073709551616*d;
    let exp=(2*exponent_bias(fmt)-1) as nat;
    assert(64+scale<exp);
    lemma_two_power_gap(64+scale,exp);lemma_two_power_positive(64+scale);
    let ulp=finite_max_ulp(fmt);let unit=fraction_unit(fmt);let max=scaled_magnitude(max_finite(fmt));
    assert(max>=ulp)by(nonlinear_arith)requires ulp>0,unit>=1,max==(2*unit-1)*ulp;
    assert(n*d<max);
}
pub proof fn lemma_integer_to_float_total(v:Value,signed:bool,fmt:FloatFormat)
    ensures round_ties_even(fmt,int_to_float_exact(v,signed,fmt),int_to_float(v,signed,fmt)),
        float_format(int_to_float(v,signed,fmt))==fmt,finite(int_to_float(v,signed,fmt)),
        float_sign(int_to_float(v,signed,fmt))==(decode_integer(v,signed)<0),
        forall |out:FloatBits| #[trigger] round_ties_even(fmt,int_to_float_exact(v,signed,fmt),out)
            ==>out==int_to_float(v,signed,fmt),
{
    lemma_integer_to_float_no_overflow(v,signed,fmt);
    lemma_round_rational_total_unique(fmt,int_to_float_exact(v,signed,fmt));
    reveal(round_ties_even);
}
pub proof fn lemma_integer_to_float_exact_value(v:Value,signed:bool,fmt:FloatFormat,out:FloatBits)
    requires float_format(out)==fmt,finite(out),float_sign(out)==(decode_integer(v,signed)<0),
        scaled_magnitude(out)==int_to_float_exact(v,signed,fmt).numerator,
    ensures int_to_float(v,signed,fmt)==out,
{
    lemma_round_exact_value(out,1);lemma_integer_to_float_total(v,signed,fmt);
}
pub proof fn lemma_integer_zero_positive_float(v:Value,signed:bool,fmt:FloatFormat)
    requires decode_integer(v,signed)==0,
    ensures int_to_float(v,signed,fmt)==signed_zero(fmt,false),
{
    lemma_round_signed_zero(fmt,false,1);lemma_integer_to_float_total(v,signed,fmt);
}

pub ghost enum WidthConversion {Promote,Demote}
pub open spec fn width_src(op:WidthConversion)->FloatFormat {
    if op==WidthConversion::Promote{FloatFormat::F32}else{FloatFormat::F64}
}
pub open spec fn width_dst(op:WidthConversion)->FloatFormat {
    if op==WidthConversion::Promote{FloatFormat::F64}else{FloatFormat::F32}
}
pub open spec fn width_ratio(op:WidthConversion,v:FloatBits)->ExactMagnitude{
    let m=scaled_magnitude(v);let k=two_power(925);
    if op==WidthConversion::Promote{ExactMagnitude{negative:float_sign(v),numerator:m*k,denominator:1}}
    else{ExactMagnitude{negative:float_sign(v),numerator:m,denominator:k}}
}
pub open spec fn width_nan_allowed(profile:FloatProfile,v:FloatBits,fmt:FloatFormat,out:FloatBits)->bool{
    float_format(out)==fmt&&float_nan(v)&&
        if profile==FloatProfile::Deterministic{out==positive_canonical_nan(fmt)}
        else if canonical_nan(v){canonical_nan(out)}else{arithmetic_nan(out)}
}
pub open spec fn width_result_allowed(profile:FloatProfile,op:WidthConversion,v:FloatBits,out:FloatBits)->bool{
    float_format(v)==width_src(op)&&float_format(out)==width_dst(op)&&
      if float_nan(v){width_nan_allowed(profile,v,width_dst(op),out)}
      else if float_inf(v){out==signed_infinity(width_dst(op),float_sign(v))}
      else{round_ties_even(width_dst(op),width_ratio(op,v),out)}
}
pub open spec fn width_finite_result(op:WidthConversion,v:FloatBits)->FloatBits {
    rounded_rational(width_dst(op),width_ratio(op,v))
}
pub proof fn lemma_width_ratio_wellformed(op:WidthConversion,v:FloatBits)
    requires finite(v),float_format(v)==width_src(op),
    ensures exact_well_formed(width_ratio(op,v)),
{
    lemma_two_power_positive(925);lemma_scaled_magnitude_nonnegative(v);
    let m=scaled_magnitude(v);let k=two_power(925);
    assert(m*k>=0)by(nonlinear_arith)requires m>=0,k>0;
}
pub proof fn lemma_finite_width_total(profile:FloatProfile,op:WidthConversion,v:FloatBits)
    requires finite(v),float_format(v)==width_src(op),
    ensures width_result_allowed(profile,op,v,width_finite_result(op,v)),
        forall |out:FloatBits| #[trigger] width_result_allowed(profile,op,v,out)==>out==width_finite_result(op,v),
{
    lemma_width_ratio_wellformed(op,v);
    lemma_round_rational_total_unique(width_dst(op),width_ratio(op,v));
    reveal(round_ties_even);
}
pub proof fn lemma_width_zero(profile:FloatProfile,op:WidthConversion,negative:bool)
    ensures width_result_allowed(profile,op,signed_zero(width_src(op),negative),signed_zero(width_dst(op),negative)),
        forall |out:FloatBits| #[trigger] width_result_allowed(profile,op,signed_zero(width_src(op),negative),out)==>out==signed_zero(width_dst(op),negative),
{
    let v=signed_zero(width_src(op),negative);let fmt=width_dst(op);
    lemma_signed_zero_order(width_src(op));lemma_signed_zero_order(fmt);lemma_scaled_magnitude_nonnegative(v);
    lemma_two_power_positive(925);
    let m=scaled_magnitude(v);let k=two_power(925);
    assert(m==0);assert(m*k==0)by(nonlinear_arith)requires m==0;
    let d=if op==WidthConversion::Promote{1}else{k};
    lemma_round_signed_zero(fmt,negative,d);
}
pub proof fn lemma_width_special_nan(profile:FloatProfile,op:WidthConversion,v:FloatBits,out:FloatBits)
    requires float_format(v)==width_src(op),float_nan(v),
    ensures width_result_allowed(profile,op,v,positive_canonical_nan(width_dst(op))),
        width_result_allowed(profile,op,v,out)==>arithmetic_nan(out)&&float_nan(out),
        width_result_allowed(profile,op,v,out)&&profile==FloatProfile::Deterministic
          ==>out==positive_canonical_nan(width_dst(op)),
{
    let fmt=width_dst(op);let canonical=positive_canonical_nan(fmt);
    match fmt{
        FloatFormat::F32=>{assert((0x7fc0_0000u32&0x7fff_ffffu32)==0x7fc0_0000u32)by(bit_vector);},
        FloatFormat::F64=>{assert((0x7ff8_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff8_0000_0000_0000u64)by(bit_vector);},
    }
}
pub proof fn lemma_width_special_infinity(profile:FloatProfile,op:WidthConversion,v:FloatBits)
    requires float_format(v)==width_src(op),float_inf(v),
    ensures width_result_allowed(profile,op,v,signed_infinity(width_dst(op),float_sign(v))),
        forall |out:FloatBits| #[trigger] width_result_allowed(profile,op,v,out)==>out==signed_infinity(width_dst(op),float_sign(v)),
{
    let pos=float_from_raw(width_dst(op),infinity_magnitude(width_dst(op)));
    lemma_float_sign_ops(pos,pos);
}

// Exact value correspondence of an admitted promotion proves the symmetric
// demotion back to the identical original binary32 encoding, not just a
// mathematical equality ignoring zero sign.
pub proof fn lemma_exact_width_roundtrip(profile:FloatProfile,v:FloatBits,w:FloatBits)
    requires float_format(v)==FloatFormat::F32,float_format(w)==FloatFormat::F64,finite(v),finite(w),
        float_sign(v)==float_sign(w),scaled_magnitude(w)==scaled_magnitude(v)*two_power(925),
    ensures width_result_allowed(profile,WidthConversion::Promote,v,w),width_finite_result(WidthConversion::Promote,v)==w,
        width_result_allowed(profile,WidthConversion::Demote,w,v),width_finite_result(WidthConversion::Demote,w)==v,
{
    lemma_two_power_positive(925);
    lemma_round_exact_value(w,1);lemma_round_exact_value(v,two_power(925));
    lemma_finite_width_total(profile,WidthConversion::Promote,v);
    lemma_finite_width_total(profile,WidthConversion::Demote,w);
}

// Normal binary32 fields become normal binary64 fields by exact re-bias
// (+896) and significand widening (*2^29).
pub proof fn lemma_normal_promote_fields(v:FloatBits,w:FloatBits)
    requires float_format(v)==FloatFormat::F32,float_format(w)==FloatFormat::F64,finite(v),finite(w),
        exponent_field(v)>0,exponent_field(w)==exponent_field(v)+896,
        fraction_field(w)==fraction_field(v)*two_power(29),
    ensures scaled_magnitude(w)==scaled_magnitude(v)*two_power(925),
{
    let e=exponent_field(v);let f=fraction_field(v);let p=two_power((e-1) as nat);let q=two_power((e+895) as nat);
    let a=two_power(29);let b=two_power(896);let k=two_power(925);
    lemma_fraction_unit_powers();lemma_two_power_add(23,29);lemma_two_power_add((e-1) as nat,896);lemma_two_power_add(29,896);
    assert(fraction_unit(FloatFormat::F64)==fraction_unit(FloatFormat::F32)*a);
    assert(q==p*b&&k==a*b);
    let u=fraction_unit(FloatFormat::F32);
    assert(fraction_unit(FloatFormat::F64)+fraction_field(w)==(u+f)*a)by(nonlinear_arith)
        requires fraction_unit(FloatFormat::F64)==u*a,fraction_field(w)==f*a;
    assert(((u+f)*a)*(p*b)==((u+f)*p)*(a*b))by(nonlinear_arith);
}

// A positive binary32 subnormal is normalized by its highest set bit k.
// The widened significand is exactly f*2^(52-k); e64=k+874.
pub proof fn lemma_subnormal_promote_fields(v:FloatBits,w:FloatBits,k:nat)
    requires float_format(v)==FloatFormat::F32,float_format(w)==FloatFormat::F64,finite(v),finite(w),
        exponent_field(v)==0,k<23,two_power(k)<=fraction_field(v)<two_power(k+1),
        exponent_field(w)==k+874,fraction_field(w)==(fraction_field(v)-two_power(k))*two_power((52-k) as nat),
    ensures scaled_magnitude(w)==scaled_magnitude(v)*two_power(925),
{
    let f=fraction_field(v);let a=two_power(k);let b=two_power((52-k) as nat);let c=two_power(k+873);
    lemma_fraction_unit_powers();lemma_two_power_add(k,(52-k) as nat);
    lemma_two_power_add((52-k) as nat,k+873);
    assert(fraction_unit(FloatFormat::F64)==a*b&&two_power(925)==b*c);
    assert(fraction_unit(FloatFormat::F64)+fraction_field(w)==f*b)by(nonlinear_arith)
        requires fraction_unit(FloatFormat::F64)==a*b,fraction_field(w)==(f-a)*b;
    assert((f*b)*c==f*(b*c))by(nonlinear_arith);
}

#[verifier::opaque]
pub open spec fn floor_power(f:int,b:nat)->nat decreases b {
    if b==0||f>=two_power(b){b}else{floor_power(f,(b-1) as nat)}
}
pub proof fn lemma_floor_power(f:int,b:nat)
    requires 1<=f<two_power(b+1),
    ensures floor_power(f,b)<=b,two_power(floor_power(f,b))<=f<two_power(floor_power(f,b)+1),
    decreases b,
{
    reveal(floor_power);
    if b>0&&f<two_power(b){lemma_floor_power(f,(b-1) as nat);}
}

pub open spec fn encode_promote_index(v:FloatBits)->nat {
    let f=fraction_field(v);let e=exponent_field(v);let u=fraction_unit(FloatFormat::F64);
    if e>0{((e as int+896)*u+f*two_power(29)) as nat}
    else if f==0{0}
    else{
        let k=floor_power(f,22);
        ((k as int+874)*u+(f-two_power(k))*two_power((52-k) as nat)) as nat
    }
}
pub open spec fn exact_promote(v:FloatBits)->FloatBits {
    let p=positive_index(FloatFormat::F64,encode_promote_index(v));
    if float_sign(v){float_neg(p)}else{p}
}

pub proof fn lemma_promote_index_fields(e:nat,f:int,negative:bool)
    requires 0<e<2047,0<=f<fraction_unit(FloatFormat::F64),
    ensures ({
        let i=((e as int)*fraction_unit(FloatFormat::F64)+f) as nat;
        let p=positive_index(FloatFormat::F64,i);
        let out=if negative{float_neg(p)}else{p};
        i<=max_finite_index(FloatFormat::F64)&&float_format(out)==FloatFormat::F64&&finite(out)
        &&float_sign(out)==negative&&exponent_field(out)==e&&fraction_field(out)==f
    }),
{
    let u=fraction_unit(FloatFormat::F64);let i=((e as int)*u+f) as nat;
    assert(0<e<2047&&0<=f<u);
    assert(i<=max_finite_index(FloatFormat::F64));
    let p=positive_index(FloatFormat::F64,i);
    lemma_positive_index(FloatFormat::F64,i);lemma_float_sign_ops(p,p);
    let out=if negative{float_neg(p)}else{p};
    assert(float_magnitude(out) as nat==i);
    lemma_fundamental_div_mod_converse(i as int,u,e as int,f);
}
pub proof fn lemma_all_finite_promote_exact(profile:FloatProfile,v:FloatBits)
    requires float_format(v)==FloatFormat::F32,finite(v),
    ensures finite(exact_promote(v)),float_format(exact_promote(v))==FloatFormat::F64,float_sign(exact_promote(v))==float_sign(v),
        scaled_magnitude(exact_promote(v))==scaled_magnitude(v)*two_power(925),
        width_result_allowed(profile,WidthConversion::Promote,v,exact_promote(v)),
        width_finite_result(WidthConversion::Promote,v)==exact_promote(v),
        width_result_allowed(profile,WidthConversion::Demote,exact_promote(v),v),
        width_finite_result(WidthConversion::Demote,exact_promote(v))==v,
{
    let e=exponent_field(v);let f=fraction_field(v);let u=fraction_unit(FloatFormat::F32);let w=exact_promote(v);
    lemma_float_magnitude_decomposes(v);
    assert(e<255);
    if e>0{
        lemma_fraction_unit_powers();lemma_two_power_add(23,29);lemma_two_power_positive(29);
        let a=two_power(29);
        let f64=f*a;
        assert(0<=f64<fraction_unit(FloatFormat::F64))by(nonlinear_arith)
            requires 0<=f<u,a>0,f64==f*a,fraction_unit(FloatFormat::F64)==u*a;
        lemma_promote_index_fields(e+896,f64,float_sign(v));
        lemma_normal_promote_fields(v,w);
    }else if f==0{
        lemma_positive_index(FloatFormat::F64,0);
        let p=positive_index(FloatFormat::F64,0);lemma_float_sign_ops(p,p);
        lemma_scaled_magnitude_nonnegative(w);
        assert(scaled_magnitude(w)==0&&scaled_magnitude(v)==0);
    }else{
        lemma_fraction_unit_powers();lemma_floor_power(f,22);
        let k=floor_power(f,22);let a=two_power(k);let b=two_power((52-k) as nat);
        lemma_two_power_positive((52-k) as nat);lemma_two_power_add(k,(52-k) as nat);
        assert(two_power(k+1)==2*a);
        let f64=(f-a)*b;
        assert(0<=f64<fraction_unit(FloatFormat::F64))by(nonlinear_arith)
            requires a<=f<2*a,b>0,f64==(f-a)*b,fraction_unit(FloatFormat::F64)==a*b;
        lemma_promote_index_fields(k+874,f64,float_sign(v));
        lemma_subnormal_promote_fields(v,w,k);
    }
    lemma_exact_width_roundtrip(profile,v,w);
}

}
