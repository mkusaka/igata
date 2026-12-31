//! General rational nearest-even totality and uniqueness for IEEE binary32/64.
//! The finite candidate search is a ghost well-founded specification, not a
//! runtime algorithm or an enumeration executed by the verifier.
#[path="wasm_float_rounding.rs"]
pub mod wasm_float_rounding;
use vstd::prelude::*;
use wasm_float_rounding::*;
use wasm_float_rounding::wasm_float_numeric::*;
use wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;

verus! {

pub open spec fn max_finite_index(fmt:FloatFormat)->nat {
    (infinity_magnitude(fmt) as nat-1) as nat
}
pub open spec fn positive_index(fmt:FloatFormat,i:nat)->FloatBits {
    float_from_raw(fmt,i as u64)
}
pub open spec fn index_distance(fmt:FloatFormat,x:ExactMagnitude,i:nat)->int {
    round_distance(x,positive_index(fmt,i))
}
pub open spec fn index_even(i:nat)->bool {i%2==0}

pub proof fn lemma_positive_index(fmt:FloatFormat,i:nat)
    requires i<=max_finite_index(fmt),
    ensures float_format(positive_index(fmt,i))==fmt,finite(positive_index(fmt,i)),
        !float_sign(positive_index(fmt,i)),float_magnitude(positive_index(fmt,i)) as nat==i,
        even_significand(positive_index(fmt,i))==index_even(i),
{
    match fmt{
        FloatFormat::F32=>{
            assert(i<=0x7f7f_ffff);
            let bits=i as u32;
            assert(bits as nat==i);
            assert(bits<=0x7f7f_ffffu32);
            assert(bits<=0x7f7f_ffffu32 ==> (bits&0x7fff_ffffu32)==bits&&(bits&0x8000_0000u32)==0)by(bit_vector);
        },
        FloatFormat::F64=>{
            assert(i<=0x7fef_ffff_ffff_ffff);
            let bits=i as u64;
            assert(bits as nat==i);
            assert(bits<=0x7fef_ffff_ffff_ffffu64);
            assert(bits<=0x7fef_ffff_ffff_ffffu64 ==> (bits&0x7fff_ffff_ffff_ffffu64)==bits&&(bits&0x8000_0000_0000_0000u64)==0)by(bit_vector);
        },
    }
}
pub proof fn lemma_finite_index(v:FloatBits,x:ExactMagnitude)
    requires finite(v),
    ensures ({
        let fmt=float_format(v);let i=float_magnitude(v) as nat;
        i<=max_finite_index(fmt)&&scaled_magnitude(positive_index(fmt,i))==scaled_magnitude(v)
        &&index_distance(fmt,x,i)==round_distance(x,v)&&index_even(i)==even_significand(v)
    }),
{
    let fmt=float_format(v);let i=float_magnitude(v) as nat;
    assert(i<=max_finite_index(fmt));
    lemma_positive_index(fmt,i);
}
pub proof fn lemma_index_strictly_increasing(fmt:FloatFormat,i:nat,j:nat)
    requires i<j<=max_finite_index(fmt),
    ensures scaled_magnitude(positive_index(fmt,i))<scaled_magnitude(positive_index(fmt,j)),
{
    lemma_positive_index(fmt,i);lemma_positive_index(fmt,j);
    lemma_bit_magnitude_equals_dyadic_order(positive_index(fmt,i),positive_index(fmt,j));
}

// Ghost argmin over the finite prefix: select the smaller distance,
// preferring an even index whenever equal distance is encountered.
#[verifier::opaque]
pub open spec fn best_index(fmt:FloatFormat,x:ExactMagnitude,b:nat)->nat decreases b {
    if b==0{0}else{
        let prev=best_index(fmt,x,(b-1) as nat);
        let db=index_distance(fmt,x,b);
        let dp=index_distance(fmt,x,prev);
        if db<dp||(db==dp&&index_even(b)){b}else{prev}
    }
}

pub proof fn lemma_best_index_minimum(fmt:FloatFormat,x:ExactMagnitude,b:nat)
    requires b<=max_finite_index(fmt),exact_well_formed(x),
    ensures best_index(fmt,x,b)<=b,
        forall |i:nat| i<=b ==> index_distance(fmt,x,best_index(fmt,x,b))<=#[trigger] index_distance(fmt,x,i),
        forall |i:nat| i<=b&&index_even(i)&&#[trigger] index_distance(fmt,x,i)==index_distance(fmt,x,best_index(fmt,x,b))
            ==>index_even(best_index(fmt,x,b)),
    decreases b,
{
    reveal(best_index);
    if b>0{
        let previous=(b-1) as nat;lemma_best_index_minimum(fmt,x,previous);
        let prev=best_index(fmt,x,previous);
        let best=best_index(fmt,x,b);
        let db=index_distance(fmt,x,b);let dp=index_distance(fmt,x,prev);
        assert(best==b||best==prev);
        assert forall |i:nat| i<=b implies index_distance(fmt,x,best)<=#[trigger] index_distance(fmt,x,i) by {
            if i<b {assert(index_distance(fmt,x,prev)<=index_distance(fmt,x,i));}
        }
        assert forall |i:nat| i<=b&&index_even(i)&&#[trigger] index_distance(fmt,x,i)==index_distance(fmt,x,best)
            implies index_even(best) by {
            if best==b {
                if !index_even(b){
                    assert(db<dp);
                    if i<b {assert(dp<=index_distance(fmt,x,i));}
                    else{assert(i==b);}
                }
            }else{
                assert(best==prev);
                if i<b {assert(index_even(prev));}
                else {assert(i==b);assert(db==dp&&index_even(b));}
            }
        }
    }
}

// Strictly increasing finite magnitudes mean distinct equal-distance
// minima cannot skip an intervening representable magnitude.
pub proof fn lemma_equal_minima_adjacent(fmt:FloatFormat,x:ExactMagnitude,i:nat,j:nat)
    requires exact_well_formed(x),i<j<=max_finite_index(fmt),
        index_distance(fmt,x,i)==index_distance(fmt,x,j),
        forall |k:nat| i<=k<=j ==> index_distance(fmt,x,i)<=#[trigger] index_distance(fmt,x,k),
    ensures j==i+1,
{
    if j>i+1{
        let k=i+1;
        lemma_index_strictly_increasing(fmt,i,k);lemma_index_strictly_increasing(fmt,k,j);
        let a=scaled_magnitude(positive_index(fmt,i));let mid=scaled_magnitude(positive_index(fmt,k));let b=scaled_magnitude(positive_index(fmt,j));
        let n=x.numerator;let d=x.denominator;
        assert(a*d<mid*d)by(nonlinear_arith)requires a<mid,d>0;
        assert(mid*d<b*d)by(nonlinear_arith)requires mid<b,d>0;
        let u=a*d-n;let v=mid*d-n;let w=b*d-n;
        assert(u<v<w);
        assert(int_abs(u)==int_abs(w));
        assert(u<0&&w>0);
        assert(int_abs(v)<int_abs(u));
        assert(index_distance(fmt,x,i)<=index_distance(fmt,x,k));
    }
}

pub proof fn lemma_adjacent_parity(i:nat,j:nat)
    requires j==i+1,
    ensures index_even(i)!=index_even(j),
{
    assert((i as int)%2==0 || (i as int)%2==1);
    assert(((i as int)+1)%2!=((i as int)%2));
}

pub proof fn lemma_best_tie_even(fmt:FloatFormat,x:ExactMagnitude,i:nat)
    requires exact_well_formed(x),i<=max_finite_index(fmt),i!=best_index(fmt,x,max_finite_index(fmt)),
        index_distance(fmt,x,i)==index_distance(fmt,x,best_index(fmt,x,max_finite_index(fmt))),
    ensures index_even(best_index(fmt,x,max_finite_index(fmt))),
{
    let bound=max_finite_index(fmt);let best=best_index(fmt,x,bound);
    lemma_best_index_minimum(fmt,x,bound);
    if i<best{
        assert forall |k:nat| i<=k<=best implies index_distance(fmt,x,i)<=#[trigger] index_distance(fmt,x,k) by{}
        lemma_equal_minima_adjacent(fmt,x,i,best);lemma_adjacent_parity(i,best);
    }else{
        assert forall |k:nat| best<=k<=i implies index_distance(fmt,x,best)<=#[trigger] index_distance(fmt,x,k) by{}
        lemma_equal_minima_adjacent(fmt,x,best,i);lemma_adjacent_parity(best,i);
    }
    if !index_even(best){assert(index_even(i));assert(index_even(best));}
}

pub open spec fn rounded_rational(fmt:FloatFormat,x:ExactMagnitude)->FloatBits {
    if round_overflows(fmt,x){signed_infinity(fmt,x.negative)}else{
        let p=positive_index(fmt,best_index(fmt,x,max_finite_index(fmt)));
        if x.negative{float_neg(p)}else{p}
    }
}

pub proof fn lemma_round_rational_total_unique(fmt:FloatFormat,x:ExactMagnitude)
    requires exact_well_formed(x),
    ensures round_ties_even(fmt,x,rounded_rational(fmt,x)),
        forall |out:FloatBits| #[trigger] round_ties_even(fmt,x,out) ==>out==rounded_rational(fmt,x),
{
    reveal(round_ties_even);
    if round_overflows(fmt,x){
        let p=float_from_raw(fmt,infinity_magnitude(fmt));
        lemma_float_sign_ops(p,p);
        assert(float_format(p)==fmt);
        assert(float_format(signed_infinity(fmt,x.negative))==fmt);
    }else{
        let bound=max_finite_index(fmt);let best=best_index(fmt,x,bound);
        lemma_best_index_minimum(fmt,x,bound);
        let positive=positive_index(fmt,best);lemma_positive_index(fmt,best);
        lemma_float_sign_ops(positive,positive);
        let result=rounded_rational(fmt,x);
        assert(finite(result)&&float_format(result)==fmt&&float_sign(result)==x.negative);
        assert(float_magnitude(result) as nat==best);
        lemma_finite_index(result,x);
        assert forall |other:FloatBits| #![trigger round_distance(x,other)] float_format(other)==fmt&&finite(other)
            implies round_distance(x,result)<=round_distance(x,other)
             &&(round_distance(x,result)==round_distance(x,other)&&scaled_magnitude(result)!=scaled_magnitude(other)==>even_significand(result)) by {
            lemma_finite_index(other,x);let j=float_magnitude(other) as nat;
            assert(index_distance(fmt,x,best)<=index_distance(fmt,x,j));
            if round_distance(x,result)==round_distance(x,other)&&scaled_magnitude(result)!=scaled_magnitude(other){
                assert(j!=best);
                lemma_best_tie_even(fmt,x,j);
            }
        }
        assert(round_ties_even(fmt,x,result));
        assert forall |out:FloatBits| #[trigger] round_ties_even(fmt,x,out) implies out==result by {
            lemma_finite_index(out,x);
            let j=float_magnitude(out) as nat;
            assert(round_distance(x,out)<=round_distance(x,result));
            assert(index_distance(fmt,x,best)<=index_distance(fmt,x,j));
            assert(index_distance(fmt,x,best)==index_distance(fmt,x,j));
            if j!=best{
                lemma_bit_magnitude_equals_dyadic_order(result,out);
                assert(scaled_magnitude(result)!=scaled_magnitude(out));
                assert(even_significand(result)&&even_significand(out));
                assert(index_even(best)&&index_even(j));
                if j<best{
                    assert forall |k:nat| j<=k<=best implies index_distance(fmt,x,j)<=#[trigger] index_distance(fmt,x,k) by{}
                    lemma_equal_minima_adjacent(fmt,x,j,best);lemma_adjacent_parity(j,best);
                }else{
                    assert forall |k:nat| best<=k<=j implies index_distance(fmt,x,best)<=#[trigger] index_distance(fmt,x,k) by{}
                    lemma_equal_minima_adjacent(fmt,x,best,j);lemma_adjacent_parity(best,j);
                }
            }
            assert(float_magnitude(out)==float_magnitude(result));
            lemma_sign_magnitude_identity(out,result);
        }
    }
}
}
