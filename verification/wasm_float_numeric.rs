//! Independent exact dyadic interpretation of finite IEEE binary floats.
//! Integer-scaled magnitude in minimum subnormal units avoids native float
//! operations and supplies a mathematical bridge for the bit-order model.
#[path = "wasm_float_bits.rs"]
pub mod wasm_float_bits;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_div_pos_is_pos, lemma_mod_pos_bound, lemma_fundamental_div_mod_converse};
use wasm_float_bits::*;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::TableExtendedStore;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn two_power(exp:nat)->int decreases exp {
    if exp==0 {1} else {2*two_power((exp-1) as nat)}
}

pub open spec fn fraction_unit(fmt:FloatFormat)->int {
    match fmt {FloatFormat::F32=>8388608,FloatFormat::F64=>4503599627370496}
}

pub open spec fn min_subnormal_scale(fmt:FloatFormat)->nat {
    match fmt {FloatFormat::F32=>149,FloatFormat::F64=>1074}
}

pub open spec fn exponent_field(v:FloatBits)->nat {
    ((float_magnitude(v) as int)/fraction_unit(float_format(v))) as nat
}

pub open spec fn fraction_field(v:FloatBits)->int {
    (float_magnitude(v) as int)%fraction_unit(float_format(v))
}

pub open spec fn finite(v:FloatBits)->bool { !float_nan(v)&&!float_inf(v) }

// The exact finite magnitude in units of 2^-149 (binary32) or 2^-1074
// (binary64). Subnormals/zero have exponent field zero; normals add the
// implicit leading one and shift by exponent-field minus one. This is an
// integer representation of the exact dyadic value, not rounded arithmetic.
pub open spec fn scaled_magnitude(v:FloatBits)->int {
    if exponent_field(v)==0 {fraction_field(v)}
    else { (fraction_unit(float_format(v))+fraction_field(v))*two_power((exponent_field(v)-1) as nat) }
}

pub open spec fn scaled_signed(v:FloatBits)->int {
    if float_sign(v) {-scaled_magnitude(v)} else {scaled_magnitude(v)}
}

pub proof fn lemma_two_power_positive(exp:nat)
    ensures two_power(exp)>0,
    decreases exp,
{
    if exp>0 {lemma_two_power_positive((exp-1) as nat);}
}

pub proof fn lemma_two_power_gap(a:nat,b:nat)
    requires a<b,
    ensures 2*two_power(a)<=two_power(b),
    decreases b,
{
    let k=(b-1) as nat;
    lemma_two_power_positive(k);
    if a==k {} else {
        lemma_two_power_gap(a,k);
        assert(two_power(b)==2*two_power(k));
    }
}

pub proof fn lemma_float_magnitude_decomposes(v:FloatBits)
    ensures 0<fraction_unit(float_format(v)),0<=fraction_field(v)<fraction_unit(float_format(v)),
        (float_magnitude(v) as int)==(exponent_field(v) as int)*fraction_unit(float_format(v))+fraction_field(v),
{
    let m=float_magnitude(v) as int;
    match float_format(v) {
        FloatFormat::F32=>{assert(m==(m/8388608)*8388608+m%8388608);},
        FloatFormat::F64=>{assert(m==(m/4503599627370496)*4503599627370496+m%4503599627370496);},
    }
}

pub proof fn lemma_scaled_magnitude_nonnegative(v:FloatBits)
    ensures scaled_magnitude(v)>=0,
        scaled_magnitude(v)==0 <==> float_magnitude(v)==0,
{
    lemma_float_magnitude_decomposes(v);
    if exponent_field(v)>0 {
        lemma_two_power_positive((exponent_field(v)-1) as nat);
        let e=exponent_field(v) as int;let unit=fraction_unit(float_format(v));
        let f=fraction_field(v);let p=two_power((exponent_field(v)-1) as nat);
        assert((unit+f)*p>0) by(nonlinear_arith) requires unit+f>0,p>0;
        assert(e*unit+f>0) by(nonlinear_arith) requires e>=1,unit>0,f>=0;
    }
}

pub proof fn lemma_lower_exponent_orders_magnitude(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b), exponent_field(a)<exponent_field(b),
    ensures float_magnitude(a)<float_magnitude(b),scaled_magnitude(a)<scaled_magnitude(b),
{
    lemma_float_magnitude_decomposes(a);lemma_float_magnitude_decomposes(b);
    let unit=fraction_unit(float_format(a));let ea=exponent_field(a);let eb=exponent_field(b);
    let fa=fraction_field(a);let fb=fraction_field(b);
    assert((ea as int)*unit+fa < (eb as int)*unit+fb) by(nonlinear_arith) requires ea+1<=eb,0<=fa<unit,0<=fb<unit,unit>0;
    let q=two_power((eb-1) as nat);lemma_two_power_positive((eb-1) as nat);
    if ea==0 {
        assert(fa < (unit+fb)*q) by(nonlinear_arith) requires 0<=fa<unit,fb>=0,q>=1,unit>0;
    } else {
        let p=two_power((ea-1) as nat);lemma_two_power_positive((ea-1) as nat);
        lemma_two_power_gap((ea-1) as nat,(eb-1) as nat);
        assert((unit+fa)*p < (2*unit)*p) by(nonlinear_arith) requires fa<unit,p>0;
        assert((2*unit)*p <= unit*q) by(nonlinear_arith) requires unit>0,2*p<=q;
        assert(unit*q <= (unit+fb)*q) by(nonlinear_arith) requires fb>=0,q>0;
    }
}

pub proof fn lemma_equal_exponent_orders_fraction(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),exponent_field(a)==exponent_field(b),
    ensures (float_magnitude(a)<float_magnitude(b)) <==> (scaled_magnitude(a)<scaled_magnitude(b)),
        (float_magnitude(a)==float_magnitude(b)) <==> (scaled_magnitude(a)==scaled_magnitude(b)),
{
    lemma_float_magnitude_decomposes(a);lemma_float_magnitude_decomposes(b);
    let ea=exponent_field(a);let unit=fraction_unit(float_format(a));let fa=fraction_field(a);let fb=fraction_field(b);
    assert((float_magnitude(a)<float_magnitude(b)) <==> (fa<fb));
    assert((float_magnitude(a)==float_magnitude(b)) <==> (fa==fb));
    if ea>0 {
        let p=two_power((ea-1) as nat);lemma_two_power_positive((ea-1) as nat);
        if fa<fb {assert((unit+fa)*p < (unit+fb)*p) by(nonlinear_arith) requires fa<fb,p>0;}
        else if fa>fb {assert((unit+fa)*p > (unit+fb)*p) by(nonlinear_arith) requires fa>fb,p>0;}
    }
}

pub proof fn lemma_bit_magnitude_equals_dyadic_order(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),finite(a),finite(b),
    ensures (float_magnitude(a)<float_magnitude(b)) <==> (scaled_magnitude(a)<scaled_magnitude(b)),
        (float_magnitude(a)==float_magnitude(b)) <==> (scaled_magnitude(a)==scaled_magnitude(b)),
{
    if exponent_field(a)<exponent_field(b) {lemma_lower_exponent_orders_magnitude(a,b);}
    else if exponent_field(b)<exponent_field(a) {lemma_lower_exponent_orders_magnitude(b,a);}
    else {lemma_equal_exponent_orders_fraction(a,b);}
}

pub proof fn lemma_finite_comparison_numeric_bridge(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),finite(a),finite(b),
    ensures float_eq(a,b) <==> scaled_signed(a)==scaled_signed(b),
        float_lt(a,b) <==> scaled_signed(a)<scaled_signed(b),
        float_compare(FloatCompare::Eq,a,b)==Some((scaled_signed(a)==scaled_signed(b)) as u32),
        float_compare(FloatCompare::Ne,a,b)==Some((scaled_signed(a)!=scaled_signed(b)) as u32),
        float_compare(FloatCompare::Lt,a,b)==Some((scaled_signed(a)<scaled_signed(b)) as u32),
        float_compare(FloatCompare::Le,a,b)==Some((scaled_signed(a)<=scaled_signed(b)) as u32),
        float_compare(FloatCompare::Gt,a,b)==Some((scaled_signed(a)>scaled_signed(b)) as u32),
        float_compare(FloatCompare::Ge,a,b)==Some((scaled_signed(a)>=scaled_signed(b)) as u32),
{
    lemma_scaled_magnitude_nonnegative(a);lemma_scaled_magnitude_nonnegative(b);
    lemma_bit_magnitude_equals_dyadic_order(a,b);lemma_bit_magnitude_equals_dyadic_order(b,a);
    if float_sign(a)==float_sign(b)&&float_magnitude(a)==float_magnitude(b) {lemma_sign_magnitude_identity(a,b);}
}


pub ghost enum IntegerConversionTrap { InvalidConversionToInteger, IntegerOverflow }
pub ghost enum IntegerConversionOutcome { Value(Value), Trap(IntegerConversionTrap) }
pub ghost enum IntegerConversionStep { Next(FloatFrame), Trap(IntegerConversionTrap, TableExtendedStore), Invalid }
pub ghost struct TruncKind { pub dest:ValueType, pub signed:bool, pub saturating:bool }

pub open spec fn trunc_magnitude(v:FloatBits)->int {
    scaled_magnitude(v)/two_power(min_subnormal_scale(float_format(v)))
}

pub open spec fn trunc_integer(v:FloatBits)->int {
    if float_sign(v) {-trunc_magnitude(v)}else{trunc_magnitude(v)}
}

pub open spec fn integer_minimum(dest:ValueType,signed:bool)->int {
    if !signed {0}else{match dest {ValueType::I32=>-2147483648,ValueType::I64=>-9223372036854775808}}
}

pub open spec fn integer_maximum(dest:ValueType,signed:bool)->int {
    match(dest,signed) {(ValueType::I32,true)=>2147483647,(ValueType::I32,false)=>4294967295,
        (ValueType::I64,true)=>9223372036854775807,(ValueType::I64,false)=>18446744073709551615}
}

pub open spec fn encode_integer(dest:ValueType,n:int)->Value {
    match dest {ValueType::I32=>Value::I32((n%4294967296) as u32),ValueType::I64=>Value::I64((n%18446744073709551616) as u64)}
}

pub open spec fn decode_integer(v:Value,signed:bool)->int {
    match(v,signed) {(Value::I32(x),true)=>signed_i32(x),(Value::I64(x),true)=>signed_i64(x),
        (Value::I32(x),false)=>x as int,(Value::I64(x),false)=>x as int}
}

pub open spec fn clamp_integer(dest:ValueType,signed:bool,n:int)->int {
    if n<integer_minimum(dest,signed){integer_minimum(dest,signed)}
    else if n>integer_maximum(dest,signed){integer_maximum(dest,signed)}else{n}
}

pub open spec fn float_trunc(v:FloatBits,kind:TruncKind)->IntegerConversionOutcome {
    if float_nan(v) {
        if kind.saturating{IntegerConversionOutcome::Value(encode_integer(kind.dest,0))}
        else{IntegerConversionOutcome::Trap(IntegerConversionTrap::InvalidConversionToInteger)}
    }else if float_inf(v){
        if kind.saturating{IntegerConversionOutcome::Value(encode_integer(kind.dest,
            if float_sign(v){integer_minimum(kind.dest,kind.signed)}else{integer_maximum(kind.dest,kind.signed)}))}
        else{IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)}
    }else{
        let n=trunc_integer(v);
        if kind.saturating{IntegerConversionOutcome::Value(encode_integer(kind.dest,clamp_integer(kind.dest,kind.signed,n)))}
        else if integer_minimum(kind.dest,kind.signed)<=n<=integer_maximum(kind.dest,kind.signed){IntegerConversionOutcome::Value(encode_integer(kind.dest,n))}
        else{IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)}
    }
}

#[verifier::opaque]
pub open spec fn trunc_source_step(s:FloatFrame,fmt:FloatFormat,kind:TruncKind)->IntegerConversionStep {
    if s.stack.len()==0{IntegerConversionStep::Invalid}else{match s.stack.last(){
        FloatOperand::Float(v)=>if float_format(v)!=fmt{IntegerConversionStep::Invalid}else{match float_trunc(v,kind){
            IntegerConversionOutcome::Value(value)=>IntegerConversionStep::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-1) as int).push(FloatOperand::Int(value)))),
            IntegerConversionOutcome::Trap(trap)=>IntegerConversionStep::Trap(trap,s.store),
        }},_=>IntegerConversionStep::Invalid,
    }}
}

pub proof fn lemma_trunc_toward_zero(v:FloatBits)
    requires finite(v),
    ensures trunc_magnitude(v)>=0,
        trunc_magnitude(v)*two_power(min_subnormal_scale(float_format(v)))<=scaled_magnitude(v),
        scaled_magnitude(v)<(trunc_magnitude(v)+1)*two_power(min_subnormal_scale(float_format(v))),
        float_sign(v)==>trunc_integer(v)==-trunc_magnitude(v),
        !float_sign(v)==>trunc_integer(v)==trunc_magnitude(v),
{
    lemma_scaled_magnitude_nonnegative(v);lemma_two_power_positive(min_subnormal_scale(float_format(v)));
    let a=scaled_magnitude(v);let d=two_power(min_subnormal_scale(float_format(v)));
    lemma_fundamental_div_mod(a,d);
    lemma_div_pos_is_pos(a,d);
    lemma_mod_pos_bound(a,d);
    let q=a/d;let r=a%d;
    assert(q*d<=a && a<(q+1)*d) by(nonlinear_arith) requires a==q*d+r,0<=r<d,d>0;
}

pub proof fn lemma_encode_integer_exact(dest:ValueType,signed:bool,n:int)
    requires integer_minimum(dest,signed)<=n<=integer_maximum(dest,signed),
    ensures value_type(encode_integer(dest,n))==dest,decode_integer(encode_integer(dest,n),signed)==n,
{
    match dest{
        ValueType::I32=>{
            if n>=0{assert(n%4294967296==n);}else{assert(n%4294967296==n+4294967296);}
        },
        ValueType::I64=>{
            if n>=0{assert(n%18446744073709551616==n);}else{assert(n%18446744073709551616==n+18446744073709551616);}
        },
    }
}

pub proof fn lemma_trunc_finite(v:FloatBits,kind:TruncKind)
    requires finite(v),
    ensures if kind.saturating{
        ({let n=clamp_integer(kind.dest,kind.signed,trunc_integer(v));let out=encode_integer(kind.dest,n);
            float_trunc(v,kind)==IntegerConversionOutcome::Value(out)&&value_type(out)==kind.dest&&decode_integer(out,kind.signed)==n})
    }else if integer_minimum(kind.dest,kind.signed)<=trunc_integer(v)<=integer_maximum(kind.dest,kind.signed){
        ({let out=encode_integer(kind.dest,trunc_integer(v));float_trunc(v,kind)==IntegerConversionOutcome::Value(out)
            && value_type(out)==kind.dest&&decode_integer(out,kind.signed)==trunc_integer(v)})
    }else{float_trunc(v,kind)==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)},
{
    let n=trunc_integer(v);
    if kind.saturating{lemma_encode_integer_exact(kind.dest,kind.signed,clamp_integer(kind.dest,kind.signed,n));}
    else if integer_minimum(kind.dest,kind.signed)<=n<=integer_maximum(kind.dest,kind.signed){lemma_encode_integer_exact(kind.dest,kind.signed,n);}
}

pub proof fn lemma_trunc_special(v:FloatBits,kind:TruncKind)
    ensures float_nan(v)==>float_trunc(v,kind)==if kind.saturating{IntegerConversionOutcome::Value(encode_integer(kind.dest,0))}else{IntegerConversionOutcome::Trap(IntegerConversionTrap::InvalidConversionToInteger)},
        float_inf(v)==>float_trunc(v,kind)==if kind.saturating{IntegerConversionOutcome::Value(encode_integer(kind.dest,if float_sign(v){integer_minimum(kind.dest,kind.signed)}else{integer_maximum(kind.dest,kind.signed)}))}else{IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)},
        float_zero(v)==>float_trunc(v,kind)==IntegerConversionOutcome::Value(encode_integer(kind.dest,0)),
{
    if float_zero(v){
        lemma_scaled_magnitude_nonnegative(v);lemma_two_power_positive(min_subnormal_scale(float_format(v)));
        assert(scaled_magnitude(v)==0);assert(trunc_integer(v)==0);
    }
}

pub proof fn lemma_trunc_small_magnitude(v:FloatBits,kind:TruncKind)
    requires finite(v),scaled_magnitude(v)<two_power(min_subnormal_scale(float_format(v))),
    ensures trunc_integer(v)==0,float_trunc(v,kind)==IntegerConversionOutcome::Value(encode_integer(kind.dest,0)),
{
    lemma_trunc_toward_zero(v);lemma_scaled_magnitude_nonnegative(v);lemma_two_power_positive(min_subnormal_scale(float_format(v)));
    let a=scaled_magnitude(v);let d=two_power(min_subnormal_scale(float_format(v)));
    let q=a/d;if q>0 {assert(q*d>=d) by(nonlinear_arith) requires q>=1,d>0;}
    assert(a/d==0);
}

pub proof fn lemma_trunc_source_step(s:FloatFrame,fmt:FloatFormat,v:FloatBits,kind:TruncKind)
    requires s.stack.len()>0,s.stack.last()==FloatOperand::Float(v),float_format(v)==fmt,
    ensures trunc_source_step(s,fmt,kind)==match float_trunc(v,kind){
        IntegerConversionOutcome::Value(value)=>IntegerConversionStep::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-1) as int).push(FloatOperand::Int(value)))),
        IntegerConversionOutcome::Trap(trap)=>IntegerConversionStep::Trap(trap,s.store),
    },
{
    reveal(trunc_source_step);
}

pub proof fn lemma_two_power_add(a:nat,b:nat)
    ensures two_power(a+b)==two_power(a)*two_power(b),
    decreases b,
{
    if b>0 {
        lemma_two_power_add(a,(b-1) as nat);
        assert(two_power(a+b)==2*two_power((a+b-1) as nat));
        assert(two_power(b)==2*two_power((b-1) as nat));
        let p=two_power(a);let q=two_power((b-1) as nat);
        assert(2*(p*q)==p*(2*q)) by(nonlinear_arith);
    }else{
        assert(two_power(0)==1);
    }
}

pub proof fn lemma_fraction_unit_powers()
    ensures two_power(23)==fraction_unit(FloatFormat::F32),two_power(52)==fraction_unit(FloatFormat::F64),
{
    assert(two_power(23)==8388608) by(compute_only);
    assert(two_power(52)==4503599627370496) by(compute_only);
}

pub proof fn lemma_negative_half_and_fraction()
    ensures trunc_integer(FloatBits::F32(0xbf00_0000))==0,
        trunc_integer(FloatBits::F64(0xbfe0_0000_0000_0000))==0,
        trunc_integer(FloatBits::F32(0xbfc0_0000))==-1,
{
    lemma_fraction_unit_powers();
    let half32=FloatBits::F32(0xbf00_0000);let half64=FloatBits::F64(0xbfe0_0000_0000_0000);let num=FloatBits::F32(0xbfc0_0000);
    assert((0xbf00_0000u32&0x7fff_ffffu32)==0x3f00_0000u32&&(0xbf00_0000u32&0x8000_0000u32)!=0
        &&(0xbfc0_0000u32&0x7fff_ffffu32)==0x3fc0_0000u32&&(0xbfc0_0000u32&0x8000_0000u32)!=0)by(bit_vector);
    assert((0xbfe0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x3fe0_0000_0000_0000u64
        &&(0xbfe0_0000_0000_0000u64&0x8000_0000_0000_0000u64)!=0)by(bit_vector);
    assert(float_magnitude(half32)==0x3f00_0000u64 && float_magnitude(half64)==0x3fe0_0000_0000_0000u64 && float_magnitude(num)==0x3fc0_0000u64);
    assert(0x3f00_0000int /8388608==126 && 0x3f00_0000int %8388608==0
           && 0x3fe0_0000_0000_0000int /4503599627370496==1022 && 0x3fe0_0000_0000_0000int %4503599627370496==0) by(compute_only);
    assert(exponent_field(half32)==126&&fraction_field(half32)==0&&exponent_field(half64)==1022&&fraction_field(half64)==0);
    lemma_two_power_add(23,125);lemma_two_power_add(52,1021);lemma_two_power_gap(148,149);lemma_two_power_gap(1073,1074);
    lemma_two_power_positive(148);lemma_two_power_positive(1073);
    assert(scaled_magnitude(half32)==two_power(148)&&scaled_magnitude(half64)==two_power(1073));
    let unsigned=TruncKind {dest:ValueType::I32,signed:false,saturating:false};
    lemma_trunc_small_magnitude(half32,unsigned);lemma_trunc_small_magnitude(half64,unsigned);
    assert(0x3fc0_0000int /8388608==127 && 0x3fc0_0000int %8388608==4194304) by(compute_only);
    assert(exponent_field(num)==127&&fraction_field(num)==4194304);
    lemma_two_power_add(23,126);lemma_two_power_positive(126);
    let d=two_power(149);let m=scaled_magnitude(num);let p=two_power(126);
    assert(d==8388608*p&&m==12582912*p);
    assert(8388608*p<=12582912*p && 12582912*p<2*8388608*p)by(nonlinear_arith) requires p>0;
    assert(d<=m<2*d);
    lemma_two_power_positive(149);
    let r=m-d;
    assert(0<=r<d);
    lemma_fundamental_div_mod_converse(m,d,1,r);
    assert(trunc_magnitude(num)==1);
}

pub open spec fn exponent_bias(fmt:FloatFormat)->nat {
    match fmt {FloatFormat::F32=>127,FloatFormat::F64=>1023}
}
pub open spec fn fraction_bits(fmt:FloatFormat)->nat {
    match fmt {FloatFormat::F32=>23,FloatFormat::F64=>52}
}

// Any finite positive-magnitude normal with zero fractional field is an
// exact power of two. The quotient lemma does not unfold 1074 recursive
// multiplications; it follows from the power-addition identity.
pub proof fn lemma_trunc_power_of_two(v:FloatBits)
    requires finite(v),exponent_field(v)>0,fraction_field(v)==0,
    ensures trunc_magnitude(v)==if exponent_field(v)<exponent_bias(float_format(v)){0}
        else{two_power((exponent_field(v)-exponent_bias(float_format(v))) as nat)},
{
    lemma_fraction_unit_powers();
    let fmt=float_format(v);let e=exponent_field(v);let n=fraction_bits(fmt);
    let bias=exponent_bias(fmt);let scale=min_subnormal_scale(fmt);
    lemma_two_power_add(n,(e-1) as nat);
    assert(scaled_magnitude(v)==two_power((n+e-1) as nat));
    if e<bias{
        lemma_two_power_gap((n+e-1) as nat,scale);
        lemma_two_power_positive((n+e-1) as nat);
        lemma_trunc_small_magnitude(v,TruncKind{dest:ValueType::I32,signed:false,saturating:false});
        lemma_trunc_toward_zero(v);
        assert(trunc_magnitude(v)==0);
    }else{
        let k=(e-bias) as nat;
        lemma_two_power_add(scale,k);lemma_two_power_positive(scale);
        let d=two_power(scale);let q=two_power(k);let m=scaled_magnitude(v);
        assert(m==q*d);
        lemma_fundamental_div_mod_converse(m,d,q,0);
    }
}

pub proof fn lemma_signed_unsigned_power_boundaries32()
    ensures ({
        let pos=FloatBits::F32(0x4f00_0000);let neg=FloatBits::F32(0xcf00_0000);let large=FloatBits::F32(0x4f80_0000);
        let signed=TruncKind{dest:ValueType::I32,signed:true,saturating:false};
        let unsigned=TruncKind{dest:ValueType::I32,signed:false,saturating:false};
        let sat=TruncKind{dest:ValueType::I32,signed:true,saturating:true};
        float_trunc(pos,signed)==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)
        &&float_trunc(neg,signed)==IntegerConversionOutcome::Value(Value::I32(0x8000_0000))
        &&float_trunc(pos,unsigned)==IntegerConversionOutcome::Value(Value::I32(0x8000_0000))
        &&float_trunc(large,unsigned)==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)
        &&float_trunc(neg,unsigned)==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)
        &&float_trunc(pos,sat)==IntegerConversionOutcome::Value(Value::I32(0x7fff_ffff))
    }),
{
    let pos=FloatBits::F32(0x4f00_0000);let neg=FloatBits::F32(0xcf00_0000);let large=FloatBits::F32(0x4f80_0000);
    assert((0x4f00_0000u32&0x7fff_ffffu32)==0x4f00_0000u32&&(0x4f00_0000u32&0x8000_0000u32)==0
           &&(0xcf00_0000u32&0x7fff_ffffu32)==0x4f00_0000u32&&(0xcf00_0000u32&0x8000_0000u32)!=0
           &&(0x4f80_0000u32&0x7fff_ffffu32)==0x4f80_0000u32&&(0x4f80_0000u32&0x8000_0000u32)==0)by(bit_vector);
    assert(0x4f00_0000int/8388608==158&&0x4f00_0000int%8388608==0
           &&0x4f80_0000int/8388608==159&&0x4f80_0000int%8388608==0)by(compute_only);
    assert(two_power(31)==2147483648&&two_power(32)==4294967296)by(compute_only);
    lemma_trunc_power_of_two(pos);lemma_trunc_power_of_two(neg);lemma_trunc_power_of_two(large);
    assert(trunc_integer(pos)==2147483648&&trunc_integer(neg)==-2147483648&&trunc_integer(large)==4294967296);
}

pub proof fn lemma_signed_unsigned_power_boundaries64()
    ensures ({
        let pos=FloatBits::F64(0x43e0_0000_0000_0000);let neg=FloatBits::F64(0xc3e0_0000_0000_0000);let large=FloatBits::F64(0x43f0_0000_0000_0000);
        let signed=TruncKind{dest:ValueType::I64,signed:true,saturating:false};
        let unsigned=TruncKind{dest:ValueType::I64,signed:false,saturating:false};
        let sat=TruncKind{dest:ValueType::I64,signed:false,saturating:true};
        float_trunc(pos,signed)==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)
        &&float_trunc(neg,signed)==IntegerConversionOutcome::Value(Value::I64(0x8000_0000_0000_0000))
        &&float_trunc(pos,unsigned)==IntegerConversionOutcome::Value(Value::I64(0x8000_0000_0000_0000))
        &&float_trunc(large,unsigned)==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)
        &&float_trunc(neg,unsigned)==IntegerConversionOutcome::Trap(IntegerConversionTrap::IntegerOverflow)
        &&float_trunc(large,sat)==IntegerConversionOutcome::Value(Value::I64(0xffff_ffff_ffff_ffff))
        &&float_trunc(neg,sat)==IntegerConversionOutcome::Value(Value::I64(0))
    }),
{
    let pos=FloatBits::F64(0x43e0_0000_0000_0000);let neg=FloatBits::F64(0xc3e0_0000_0000_0000);let large=FloatBits::F64(0x43f0_0000_0000_0000);
    assert((0x43e0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x43e0_0000_0000_0000u64&&(0x43e0_0000_0000_0000u64&0x8000_0000_0000_0000u64)==0
           &&(0xc3e0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x43e0_0000_0000_0000u64&&(0xc3e0_0000_0000_0000u64&0x8000_0000_0000_0000u64)!=0
           &&(0x43f0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x43f0_0000_0000_0000u64&&(0x43f0_0000_0000_0000u64&0x8000_0000_0000_0000u64)==0)by(bit_vector);
    assert(0x43e0_0000_0000_0000int/4503599627370496==1086&&0x43e0_0000_0000_0000int%4503599627370496==0
           &&0x43f0_0000_0000_0000int/4503599627370496==1087&&0x43f0_0000_0000_0000int%4503599627370496==0)by(compute_only);
    assert(two_power(63)==9223372036854775808&&two_power(64)==18446744073709551616)by(compute_only);
    lemma_trunc_power_of_two(pos);lemma_trunc_power_of_two(neg);lemma_trunc_power_of_two(large);
    assert(trunc_integer(pos)==9223372036854775808&&trunc_integer(neg)==-9223372036854775808&&trunc_integer(large)==18446744073709551616);
}

pub proof fn lemma_invalid_trunc_source(s:FloatFrame,fmt:FloatFormat,kind:TruncKind)
    requires s.stack.len()==0 || match s.stack.last(){FloatOperand::Float(v)=>float_format(v)!=fmt,_=>true},
    ensures trunc_source_step(s,fmt,kind)==IntegerConversionStep::Invalid,
{
    reveal(trunc_source_step);
}

}
