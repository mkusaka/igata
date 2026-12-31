//! Independent correctly-rounded square-root relation, without assuming a
//! real-valued sqrt operator: compare exact squared adjacent midpoints.
#[path="wasm_float_rounding_total.rs"]
pub mod wasm_float_rounding_total;
use vstd::prelude::*;
use wasm_float_rounding_total::*;
use wasm_float_rounding_total::wasm_float_rounding::*;
use wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_rounding_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {
pub open spec fn sqrt_mag(fmt:FloatFormat,i:nat)->int{scaled_magnitude(positive_index(fmt,i))}
pub open spec fn square(x:int)->int{x*x}
pub open spec fn sqrt_rad(v:FloatBits)->int{scaled_magnitude(v)*two_power(min_subnormal_scale(float_format(v)))}
pub open spec fn midpoint_squared(fmt:FloatFormat,i:nat)->int{square(sqrt_mag(fmt,i)+sqrt_mag(fmt,i+1))}
pub proof fn lemma_square_nondecreasing(a:int,b:int)
    requires 0<=a<=b,
    ensures square(a)<=square(b),
{assert(a*a<=b*b)by(nonlinear_arith)requires 0<=a<=b;}
pub proof fn lemma_square_strict(a:int,b:int)
    requires 0<=a<b,
    ensures square(a)<square(b),
{assert(a*a<b*b)by(nonlinear_arith)requires 0<=a<b;}
pub proof fn lemma_sqrt_mag_valid(fmt:FloatFormat,i:nat)
    requires i<=max_finite_index(fmt),
    ensures sqrt_mag(fmt,i)>=0,
{
    lemma_positive_index(fmt,i);lemma_scaled_magnitude_nonnegative(positive_index(fmt,i));
}
pub proof fn lemma_sqrt_mag_zero(fmt:FloatFormat)
    ensures sqrt_mag(fmt,0)==0,
{lemma_positive_index(fmt,0);lemma_scaled_magnitude_nonnegative(positive_index(fmt,0));}

#[verifier::opaque]
pub open spec fn floor_sqrt_index(fmt:FloatFormat,rad:int,b:nat)->nat decreases b {
    if b==0||square(sqrt_mag(fmt,b))<=rad{b}else{floor_sqrt_index(fmt,rad,(b-1) as nat)}
}
pub proof fn lemma_floor_sqrt_index(fmt:FloatFormat,rad:int,b:nat)
    requires 0<=rad,b<=max_finite_index(fmt),
    ensures floor_sqrt_index(fmt,rad,b)<=b,
        square(sqrt_mag(fmt,floor_sqrt_index(fmt,rad,b)))<=rad,
        forall |j:nat|floor_sqrt_index(fmt,rad,b)<j<=b==>
            #[trigger] square(sqrt_mag(fmt,j))>rad,
    decreases b,
{
    reveal(floor_sqrt_index);
    if b==0{lemma_sqrt_mag_zero(fmt);}
    else if square(sqrt_mag(fmt,b))>rad{
        let prev=(b-1) as nat;lemma_floor_sqrt_index(fmt,rad,prev);
        assert forall |j:nat|floor_sqrt_index(fmt,rad,b)<j<=b implies
            #[trigger] square(sqrt_mag(fmt,j))>rad by{
            if j<b{assert(j<=prev);assert(square(sqrt_mag(fmt,j))>rad);}else{assert(j==b);}
        }
    }
}
// For a positive representable result, compare its exact adjacent midpoints
// to sqrt(rad) by squaring (all quantities nonnegative). The ties are even.
pub open spec fn sqrt_index_allowed(fmt:FloatFormat,rad:int,i:nat)->bool{
    i<=max_finite_index(fmt)&&0<=rad
    &&(i==0||4*rad>midpoint_squared(fmt,(i-1) as nat)
        ||4*rad==midpoint_squared(fmt,(i-1) as nat)&&index_even(i))
    &&(i==max_finite_index(fmt)||4*rad<midpoint_squared(fmt,i)
        ||4*rad==midpoint_squared(fmt,i)&&index_even(i))
}
pub open spec fn sqrt_rounded_index(fmt:FloatFormat,rad:int)->nat{
    let lo=floor_sqrt_index(fmt,rad,max_finite_index(fmt));
    if lo==max_finite_index(fmt)||4*rad<midpoint_squared(fmt,lo)
      ||4*rad==midpoint_squared(fmt,lo)&&index_even(lo){lo}else{lo+1}
}
pub proof fn lemma_sqrt_index_unique(fmt:FloatFormat,rad:int,i:nat,j:nat)
    requires sqrt_index_allowed(fmt,rad,i),sqrt_index_allowed(fmt,rad,j),
    ensures i==j,
{
    let a=if i<j{i}else{j};let b=if i<j{j}else{i};
    if a<b{
        let mid_a=midpoint_squared(fmt,a);let mid_b=midpoint_squared(fmt,(b-1) as nat);
        assert(4*rad<=mid_a&&4*rad>=mid_b);
        if b==a+1{
            assert(mid_a==mid_b&&4*rad==mid_a);
            assert(index_even(a)&&index_even(b));
            lemma_adjacent_parity(a,b);
        }else{
            lemma_index_strictly_increasing(fmt,a,(b-1) as nat);
            lemma_index_strictly_increasing(fmt,a+1,b);
            lemma_sqrt_mag_valid(fmt,a);lemma_sqrt_mag_valid(fmt,a+1);
            assert(0<=sqrt_mag(fmt,a)+sqrt_mag(fmt,a+1)
              <sqrt_mag(fmt,(b-1) as nat)+sqrt_mag(fmt,b));
            lemma_square_strict(sqrt_mag(fmt,a)+sqrt_mag(fmt,a+1),sqrt_mag(fmt,(b-1) as nat)+sqrt_mag(fmt,b));
            assert(mid_a<mid_b);
        }
    }
}
pub proof fn lemma_sqrt_index_total(fmt:FloatFormat,rad:int)
    requires 0<=rad,rad<=square(sqrt_mag(fmt,max_finite_index(fmt))),
    ensures sqrt_index_allowed(fmt,rad,sqrt_rounded_index(fmt,rad)),
        forall |i:nat|#[trigger] sqrt_index_allowed(fmt,rad,i)==>i==sqrt_rounded_index(fmt,rad),
{
    let max=max_finite_index(fmt);lemma_floor_sqrt_index(fmt,rad,max);
    let lo=floor_sqrt_index(fmt,rad,max);let z=sqrt_rounded_index(fmt,rad);
    let m=sqrt_mag(fmt,lo);lemma_sqrt_mag_valid(fmt,lo);
    if z==lo{
        if lo>0{
            let p=sqrt_mag(fmt,(lo-1) as nat);lemma_sqrt_mag_valid(fmt,(lo-1) as nat);
            lemma_index_strictly_increasing(fmt,(lo-1) as nat,lo);
            lemma_square_strict(p+m,2*m);
            assert(square(2*m)==4*square(m))by(nonlinear_arith);
            assert(midpoint_squared(fmt,(lo-1) as nat)<4*rad);
        }
    }else{
        assert(z==lo+1<=max&&lo<max);
        let q=sqrt_mag(fmt,z);lemma_sqrt_mag_valid(fmt,z);
        assert(square(q)>rad);
        if 4*rad==midpoint_squared(fmt,lo){
            assert(!index_even(lo));lemma_adjacent_parity(lo,z);
        }
        if z<max{
            let next=sqrt_mag(fmt,z+1);
            lemma_index_strictly_increasing(fmt,z,z+1);
            lemma_square_strict(2*q,q+next);
            assert(square(2*q)==4*square(q))by(nonlinear_arith);
            assert(4*rad<midpoint_squared(fmt,z));
        }
    }
    assert(sqrt_index_allowed(fmt,rad,z));
    assert forall |i:nat|#[trigger] sqrt_index_allowed(fmt,rad,i) implies i==z by{
        lemma_sqrt_index_unique(fmt,rad,i,z);
    }
}
pub proof fn lemma_sqrt_rad_bound(v:FloatBits)
    requires finite(v),
    ensures 0<=sqrt_rad(v)<=square(sqrt_mag(float_format(v),max_finite_index(float_format(v)))),
{
    let fmt=float_format(v);let idx=float_magnitude(v) as nat;let max_idx=max_finite_index(fmt);
    lemma_finite_index(v,ExactMagnitude{negative:false,numerator:0,denominator:1});
    lemma_max_finite(fmt);lemma_scaled_magnitude_nonnegative(v);
    assert(positive_index(fmt,max_idx)==max_finite(fmt));
    if idx<max_idx{lemma_index_strictly_increasing(fmt,idx,max_idx);}
    let m=scaled_magnitude(v);let max=scaled_magnitude(max_finite(fmt));
    let scale=min_subnormal_scale(fmt);let e=(2*exponent_bias(fmt)-1) as nat;
    lemma_two_power_positive(scale);lemma_two_power_gap(scale,e);
    let unit=two_power(scale);let ulp=finite_max_ulp(fmt);let frac=fraction_unit(fmt);
    assert(frac>=1&&m<=max&&0<unit<ulp);
    assert(max>=ulp)by(nonlinear_arith)requires frac>=1,ulp>0,max==(2*frac-1)*ulp;
    assert(0<=m*unit<=max*max)by(nonlinear_arith)requires 0<=m<=max,0<unit<=max;
}
pub open spec fn sqrt_nan_case(v:FloatBits)->bool{float_nan(v)||float_sign(v)&&!float_zero(v)}
pub open spec fn sqrt_witness(v:FloatBits)->FloatBits{
    let fmt=float_format(v);
    if sqrt_nan_case(v){positive_canonical_nan(fmt)}
    else if float_zero(v)||float_inf(v){v}
    else{positive_index(fmt,sqrt_rounded_index(fmt,sqrt_rad(v)))}
}
pub open spec fn sqrt_allowed(profile:FloatProfile,v:FloatBits,out:FloatBits)->bool{
    float_format(v)==float_format(out)&&
    if sqrt_nan_case(v){nan_result_allowed(profile,v,v,out)}
    else if float_zero(v)||float_inf(v){out==v}
    else{finite(out)&&!float_sign(out)&&sqrt_index_allowed(float_format(v),sqrt_rad(v),float_magnitude(out) as nat)}
}
pub proof fn lemma_sqrt_total(profile:FloatProfile,v:FloatBits)
    ensures sqrt_allowed(profile,v,sqrt_witness(v)),
        forall |out:FloatBits|#[trigger] sqrt_allowed(profile,v,out)&&(!sqrt_nan_case(v)||profile==FloatProfile::Deterministic)
            ==>out==sqrt_witness(v),
{
    let fmt=float_format(v);let z=sqrt_witness(v);
    if sqrt_nan_case(v){lemma_nan_result_profile(profile,v,v,z);}
    else if !float_zero(v)&&!float_inf(v){
        assert(finite(v));
        lemma_sqrt_rad_bound(v);let rad=sqrt_rad(v);let j=sqrt_rounded_index(fmt,rad);
        lemma_sqrt_index_total(fmt,rad);lemma_positive_index(fmt,j);
        assert forall |out:FloatBits|#[trigger] sqrt_allowed(profile,v,out) implies out==z by{
            let i=float_magnitude(out) as nat;
            lemma_sqrt_index_unique(fmt,rad,i,j);
            lemma_sign_magnitude_identity(out,z);
        }
    }
}
pub proof fn lemma_sqrt_exact_square_index(fmt:FloatFormat,i:nat)
    requires i<=max_finite_index(fmt),
    ensures sqrt_rounded_index(fmt,square(sqrt_mag(fmt,i)))==i,
{
    let b=max_finite_index(fmt);let m=sqrt_mag(fmt,i);let r=square(m);
    lemma_sqrt_mag_valid(fmt,i);lemma_sqrt_mag_valid(fmt,b);
    if i<b{lemma_index_strictly_increasing(fmt,i,b);}
    lemma_square_nondecreasing(m,sqrt_mag(fmt,b));
    assert(r==m*m);
    assert(r>=0)by(nonlinear_arith)requires r==m*m,m>=0;
    assert(square(2*m)==4*square(m))by(nonlinear_arith);
    assert(square(2*m)==4*r);
    if i>0{
        let p=sqrt_mag(fmt,(i-1) as nat);
        lemma_sqrt_mag_valid(fmt,(i-1) as nat);lemma_index_strictly_increasing(fmt,(i-1) as nat,i);
        lemma_square_strict(p+m,2*m);
    }
    if i<b{
        let n=sqrt_mag(fmt,i+1);lemma_index_strictly_increasing(fmt,i,i+1);
        lemma_square_strict(2*m,m+n);
    }
    assert(sqrt_index_allowed(fmt,r,i));
    lemma_sqrt_index_total(fmt,r);lemma_sqrt_index_unique(fmt,r,i,sqrt_rounded_index(fmt,r));
}
}
