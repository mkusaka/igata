//! Independent f32/f64 ceil, floor, trunc and nearest-to-integral result.
//! Construct exact representable integer encodings, preserving zero sign.
#[path="wasm_float_conversion.rs"]
pub mod wasm_float_conversion;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod,lemma_fundamental_div_mod_converse,lemma_mod_bound};
use wasm_float_conversion::*;
use wasm_float_conversion::wasm_float_rounding_total::*;
use wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::*;
use wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_conversion::wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {
pub ghost enum IntegralRound{Ceil,Floor,Trunc,Nearest}
pub open spec fn integral_unit(v:FloatBits)->int{two_power(min_subnormal_scale(float_format(v)))}
pub open spec fn integral_remainder(v:FloatBits)->int{scaled_magnitude(v)%integral_unit(v)}
pub open spec fn round_integral_magnitude(v:FloatBits,op:IntegralRound)->int{
    let q=trunc_magnitude(v);let r=integral_remainder(v);let d=integral_unit(v);
    match op{
        IntegralRound::Trunc=>q,
        IntegralRound::Ceil=>if !float_sign(v)&&r>0{q+1}else{q},
        IntegralRound::Floor=>if float_sign(v)&&r>0{q+1}else{q},
        IntegralRound::Nearest=>if 2*r>d||(2*r==d&&q%2!=0){q+1}else{q},
    }
}
pub open spec fn integral_exact(v:FloatBits,op:IntegralRound)->ExactMagnitude{
    ExactMagnitude{negative:float_sign(v),numerator:round_integral_magnitude(v,op)*integral_unit(v),denominator:1}
}
pub open spec fn rounded_integral_finite(v:FloatBits,op:IntegralRound)->FloatBits{
    rounded_rational(float_format(v),integral_exact(v,op))
}

pub proof fn lemma_small_integer_fields(fmt:FloatFormat,e:nat,f:int,negative:bool)
    requires 0<e<2*exponent_bias(fmt)+1,0<=f<fraction_unit(fmt),
    ensures ({
        let i=((e as int)*fraction_unit(fmt)+f) as nat;
        let p=positive_index(fmt,i);let v=if negative{float_neg(p)}else{p};
        i<=max_finite_index(fmt)&&finite(v)&&float_format(v)==fmt&&float_sign(v)==negative&&exponent_field(v)==e&&fraction_field(v)==f
    }),
{
    let u=fraction_unit(fmt);let i=((e as int)*u+f) as nat;
    match fmt{
        FloatFormat::F32=>{assert(e<255&&i<=0x7f7f_ffff);},
        FloatFormat::F64=>{assert(e<2047&&i<=0x7fef_ffff_ffff_ffff);},
    }
    lemma_positive_index(fmt,i);let p=positive_index(fmt,i);lemma_float_sign_ops(p,p);
    let v=if negative{float_neg(p)}else{p};
    assert(float_magnitude(v) as nat==i);
    lemma_fundamental_div_mod_converse(i as int,u,e as int,f);
}

pub open spec fn integer_exact_index(fmt:FloatFormat,n:int)->nat{
    if n==0{0}else{
        let bits=fraction_bits(fmt);let k=floor_power(n,bits);
        let e=exponent_bias(fmt)+k;let f=(n-two_power(k))*two_power((bits-k) as nat);
        ((e as int)*fraction_unit(fmt)+f) as nat
    }
}
pub open spec fn small_integer_encoding(fmt:FloatFormat,n:int,neg:bool)->FloatBits{
    let p=positive_index(fmt,integer_exact_index(fmt,n));
    if neg{float_neg(p)}else{p}
}
pub proof fn lemma_small_integer_encoding(fmt:FloatFormat,n:int,neg:bool)
    requires 0<=n<=fraction_unit(fmt),
    ensures finite(small_integer_encoding(fmt,n,neg)),float_format(small_integer_encoding(fmt,n,neg))==fmt,
        float_sign(small_integer_encoding(fmt,n,neg))==neg,
        scaled_magnitude(small_integer_encoding(fmt,n,neg))==n*two_power(min_subnormal_scale(fmt)),
{
    let v=small_integer_encoding(fmt,n,neg);let pbits=fraction_bits(fmt);let bias=exponent_bias(fmt);let scale=min_subnormal_scale(fmt);
    let u=fraction_unit(fmt);lemma_fraction_unit_powers();lemma_two_power_positive(pbits);
    if n==0{
        let p=positive_index(fmt,0);lemma_positive_index(fmt,0);lemma_float_sign_ops(p,p);
        lemma_scaled_magnitude_nonnegative(v);
        assert(scaled_magnitude(v)==0);
    }else{
        lemma_two_power_gap(pbits,pbits+1);
        assert(1<=n<two_power(pbits+1));
        lemma_floor_power(n,pbits);let k=floor_power(n,pbits);
        let a=two_power(k);let b=two_power((pbits-k) as nat);let c=two_power((bias+k-1) as nat);
        lemma_two_power_positive((pbits-k) as nat);
        lemma_two_power_add(k,(pbits-k) as nat);
        lemma_two_power_add((pbits-k) as nat,(bias+k-1) as nat);
        assert(u==a*b&&two_power(scale)==b*c);
        assert(two_power(k+1)==2*a);
        let f=(n-a)*b;
        assert(0<=f<u)by(nonlinear_arith)requires a<=n<2*a,b>0,f==(n-a)*b,u==a*b;
        lemma_small_integer_fields(fmt,bias+k,f,neg);
        assert(u+f==n*b)by(nonlinear_arith)requires u==a*b,f==(n-a)*b;
        assert((n*b)*c==n*(b*c))by(nonlinear_arith);
    }
}

pub proof fn lemma_nonintegral_small(v:FloatBits)
    requires finite(v),integral_remainder(v)>0,
    ensures trunc_magnitude(v)<fraction_unit(float_format(v)),
{
    let fmt=float_format(v);let scale=min_subnormal_scale(fmt);let e=exponent_field(v);let f=fraction_field(v);
    let u=fraction_unit(fmt);let m=scaled_magnitude(v);let d=integral_unit(v);
    lemma_float_magnitude_decomposes(v);lemma_two_power_positive(scale);lemma_trunc_toward_zero(v);
    if e>scale{
        let k=(e-1-scale) as nat;
        lemma_two_power_add(scale,k);
        let q=(u+f)*two_power(k);
        assert(m==q*d)by(nonlinear_arith)requires m==(u+f)*two_power((e-1) as nat),two_power((e-1) as nat)==d*two_power(k),q==(u+f)*two_power(k);
        lemma_fundamental_div_mod_converse(m,d,q,0);
        assert(integral_remainder(v)==0);
    }else if e==0{
        assert(m<u*d)by(nonlinear_arith)requires m==f,0<=f<u,d>=1;
    }else{
        let p=two_power((e-1) as nat);lemma_two_power_positive((e-1) as nat);
        if e<scale{lemma_two_power_gap(e,scale);}
        assert(2*p==two_power(e));
        assert(two_power(e)<=d);
        assert(m<u*d)by(nonlinear_arith)requires m==(u+f)*p,0<=f<u,p>0,2*p<=d,u>0;
    }
    let q=trunc_magnitude(v);
    if q>=u{
        assert(q*d>=u*d)by(nonlinear_arith)requires q>=u,d>0;
    }
}
pub proof fn lemma_integral_round_exact(v:FloatBits,op:IntegralRound)
    requires finite(v),
    ensures ({
        let out=rounded_integral_finite(v,op);
        finite(out)&&float_format(out)==float_format(v)&&float_sign(out)==float_sign(v)
        &&scaled_magnitude(out)==round_integral_magnitude(v,op)*integral_unit(v)
        &&round_ties_even(float_format(v),integral_exact(v,op),out)
        &&(forall |other:FloatBits|#[trigger] round_ties_even(float_format(v),integral_exact(v,op),other)==>other==out)
    }),
{
    let fmt=float_format(v);let d=integral_unit(v);let m=scaled_magnitude(v);let q=trunc_magnitude(v);let r=integral_remainder(v);
    lemma_scaled_magnitude_nonnegative(v);lemma_two_power_positive(min_subnormal_scale(fmt));lemma_trunc_toward_zero(v);
    lemma_fundamental_div_mod(m,d);lemma_mod_bound(m,d);
    assert(q>=0&&0<=r<d);
    let n=round_integral_magnitude(v,op);
    assert(q<=n<=q+1);
    assert(n*d>=0)by(nonlinear_arith)requires n>=0,d>0;
    if r==0{
        assert(n==q);assert(m==q*d);
        lemma_round_exact_value(v,1);lemma_round_rational_total_unique(fmt,integral_exact(v,op));
        assert(rounded_integral_finite(v,op)==v);
    }else{
        lemma_nonintegral_small(v);
        assert(0<=n<=fraction_unit(fmt));
        lemma_small_integer_encoding(fmt,n,float_sign(v));let out=small_integer_encoding(fmt,n,float_sign(v));
        lemma_round_exact_value(out,1);lemma_round_rational_total_unique(fmt,integral_exact(v,op));
        assert(rounded_integral_finite(v,op)==out);
    }
}

pub open spec fn integral_round_allowed(profile:FloatProfile,op:IntegralRound,v:FloatBits,out:FloatBits)->bool{
    float_format(out)==float_format(v)&&
        if float_nan(v){nan_result_allowed(profile,v,v,out)}
        else if float_inf(v){out==v}
        else{out==rounded_integral_finite(v,op)}
}
pub proof fn lemma_integral_round_total(profile:FloatProfile,op:IntegralRound,v:FloatBits)
    ensures exists |out:FloatBits|#[trigger] integral_round_allowed(profile,op,v,out),
{
    if float_nan(v){
        let out=positive_canonical_nan(float_format(v));
        lemma_nan_result_profile(profile,v,v,out);
        assert(float_format(out)==float_format(v));
        assert(integral_round_allowed(profile,op,v,out));
    }else if float_inf(v){
        assert(integral_round_allowed(profile,op,v,v));
    }else{
        lemma_integral_round_exact(v,op);
        let out=rounded_integral_finite(v,op);
        assert(integral_round_allowed(profile,op,v,out));
    }
}

}
