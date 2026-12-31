//! Independent f32/f64 bit-pattern, ordered comparison and NaN projection.
//! Full rounded arithmetic and numeric conversions are separate obligations.
#[path = "wasm_atomic_semantics.rs"]
pub mod wasm_atomic_semantics;
use vstd::prelude::*;
use wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::*;
use wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub ghost enum FloatFormat { F32, F64 }
pub ghost enum FloatBits { F32(u32), F64(u64) }
pub ghost enum FloatProfile { Ordinary, Deterministic }
pub ghost enum FloatCompare { Eq, Ne, Lt, Le, Gt, Ge }
pub ghost enum FloatMinMax { Min, Max }
pub ghost enum FloatOperand { Int(Value), Float(FloatBits), Ref(FuncRef) }

pub ghost struct FloatFrame {
    pub pc: nat,
    pub locals: Seq<FloatOperand>,
    pub stack: Seq<FloatOperand>,
    pub store: TableExtendedStore,
}

pub ghost enum FloatOp {
    Const(FloatBits), Abs(FloatFormat), Neg(FloatFormat), CopySign(FloatFormat),
    Compare(FloatFormat, FloatCompare), MinMax(FloatFormat, FloatMinMax),
    ReinterpretToInt(FloatFormat), ReinterpretFromInt(FloatFormat), Select(FloatFormat),
    Load(FloatFormat, MemArg), Store(FloatFormat, MemArg),
}

pub ghost enum FloatTransition {
    Next(FloatFrame), Trap(TrapKind, TableExtendedStore), Invalid,
    // An explicitly proposed nondeterministic NaN output is not permitted.
    // This is not a source runtime trap or invalid validated instruction.
    RejectedChoice,
}

pub open spec fn float_format(v: FloatBits) -> FloatFormat {
    match v { FloatBits::F32(_)=>FloatFormat::F32, FloatBits::F64(_)=>FloatFormat::F64 }
}

pub open spec fn float_raw(v: FloatBits) -> u64 {
    match v { FloatBits::F32(bits)=>bits as u64, FloatBits::F64(bits)=>bits }
}

pub open spec fn float_from_raw(fmt: FloatFormat, raw: u64) -> FloatBits {
    match fmt {FloatFormat::F32=>FloatBits::F32(raw as u32),FloatFormat::F64=>FloatBits::F64(raw)}
}

pub open spec fn float_width(fmt: FloatFormat) -> nat { match fmt { FloatFormat::F32=>4,FloatFormat::F64=>8 } }

pub open spec fn float_sign(v: FloatBits) -> bool {
    match v {FloatBits::F32(x)=>x&0x8000_0000u32!=0,FloatBits::F64(x)=>x&0x8000_0000_0000_0000u64!=0}
}

pub open spec fn float_magnitude(v: FloatBits) -> u64 {
    match v {FloatBits::F32(x)=>(x&0x7fff_ffffu32) as u64,FloatBits::F64(x)=>x&0x7fff_ffff_ffff_ffffu64}
}

pub open spec fn infinity_magnitude(fmt: FloatFormat) -> u64 {
    match fmt { FloatFormat::F32=>0x7f80_0000,FloatFormat::F64=>0x7ff0_0000_0000_0000 }
}

pub open spec fn canonical_nan_magnitude(fmt: FloatFormat) -> u64 {
    match fmt { FloatFormat::F32=>0x7fc0_0000,FloatFormat::F64=>0x7ff8_0000_0000_0000 }
}

pub open spec fn float_zero(v: FloatBits) -> bool { float_magnitude(v)==0 }
pub open spec fn float_inf(v: FloatBits) -> bool { float_magnitude(v)==infinity_magnitude(float_format(v)) }
pub open spec fn float_nan(v: FloatBits) -> bool { float_magnitude(v)>infinity_magnitude(float_format(v)) }
pub open spec fn canonical_nan(v: FloatBits) -> bool { float_magnitude(v)==canonical_nan_magnitude(float_format(v)) }
pub open spec fn arithmetic_nan(v: FloatBits) -> bool { float_magnitude(v)>=canonical_nan_magnitude(float_format(v)) }

pub open spec fn signed_zero(fmt: FloatFormat, negative: bool) -> FloatBits {
    match fmt {
        FloatFormat::F32=>FloatBits::F32(if negative {0x8000_0000} else {0}),
        FloatFormat::F64=>FloatBits::F64(if negative {0x8000_0000_0000_0000} else {0}),
    }
}

pub open spec fn positive_canonical_nan(fmt: FloatFormat) -> FloatBits {
    float_from_raw(fmt,canonical_nan_magnitude(fmt))
}

// These sign-bit operations are exempt from arithmetic NaN canonicalization.
pub open spec fn float_abs(v: FloatBits) -> FloatBits {
    match v { FloatBits::F32(x)=>FloatBits::F32(x&0x7fff_ffff),FloatBits::F64(x)=>FloatBits::F64(x&0x7fff_ffff_ffff_ffff) }
}

pub open spec fn float_neg(v: FloatBits) -> FloatBits {
    match v { FloatBits::F32(x)=>FloatBits::F32(x^0x8000_0000),FloatBits::F64(x)=>FloatBits::F64(x^0x8000_0000_0000_0000) }
}

pub open spec fn float_copy_sign(magnitude: FloatBits, sign: FloatBits) -> Option<FloatBits> {
    match (magnitude,sign) {
        (FloatBits::F32(x),FloatBits::F32(y))=>Some(FloatBits::F32((x&0x7fff_ffff)|(y&0x8000_0000))),
        (FloatBits::F64(x),FloatBits::F64(y))=>Some(FloatBits::F64((x&0x7fff_ffff_ffff_ffff)|(y&0x8000_0000_0000_0000))),
        _=>None,
    }
}

// For same-format non-NaN IEEE binary values, exponent/fraction magnitude
// ordering is monotone. Negative sign reverses magnitude order; both signed
// zeros compare equal, infinities order with their signs. NaN is unordered.
pub open spec fn float_eq(a: FloatBits,b: FloatBits)->bool {
    float_format(a)==float_format(b) && !float_nan(a) && !float_nan(b) && (a==b || (float_zero(a)&&float_zero(b)))
}

pub open spec fn float_lt(a: FloatBits,b: FloatBits)->bool {
    if float_format(a)!=float_format(b) || float_nan(a) || float_nan(b) || (float_zero(a)&&float_zero(b)) { false }
    else if float_sign(a)!=float_sign(b) { float_sign(a) }
    else if float_sign(a) { float_magnitude(a)>float_magnitude(b) }
    else { float_magnitude(a)<float_magnitude(b) }
}

pub open spec fn float_compare(op:FloatCompare,a:FloatBits,b:FloatBits)->Option<u32> {
    if float_format(a)!=float_format(b) { None }
    else { Some((match op {
        FloatCompare::Eq=>float_eq(a,b),FloatCompare::Ne=>!float_eq(a,b),FloatCompare::Lt=>float_lt(a,b),
        FloatCompare::Le=>float_lt(a,b)||float_eq(a,b),FloatCompare::Gt=>float_lt(b,a),FloatCompare::Ge=>float_lt(b,a)||float_eq(a,b),
    }) as u32) }
}

// Core NaN propagation in the ordinary profile: all canonical NaN inputs
// (or none) require canonical payload with arbitrary sign; any other NaN
// input allows any arithmetic quiet NaN. Deterministic profile selects only
// positive canonical NaN. Sign-only operations do not use this relation.
pub open spec fn nan_result_allowed(profile:FloatProfile,a:FloatBits,b:FloatBits,out:FloatBits)->bool {
    float_format(a)==float_format(b) && float_format(out)==float_format(a)
        && match profile {
            FloatProfile::Deterministic=>out==positive_canonical_nan(float_format(a)),
            FloatProfile::Ordinary=>if (!float_nan(a)||canonical_nan(a)) && (!float_nan(b)||canonical_nan(b)) {
                canonical_nan(out)
            } else { arithmetic_nan(out) },
        }
}

pub open spec fn non_nan_minmax(op:FloatMinMax,a:FloatBits,b:FloatBits)->Option<FloatBits> {
    if float_format(a)!=float_format(b)||float_nan(a)||float_nan(b) {None}
    else if float_zero(a)&&float_zero(b) {
        Some(signed_zero(float_format(a), match op { FloatMinMax::Min=>float_sign(a)||float_sign(b),FloatMinMax::Max=>float_sign(a)&&float_sign(b) }))
    } else { Some(match op {FloatMinMax::Min=>if float_lt(b,a) {b}else{a},FloatMinMax::Max=>if float_lt(a,b) {b}else{a}}) }
}

pub open spec fn minmax_result_allowed(profile:FloatProfile,op:FloatMinMax,a:FloatBits,b:FloatBits,out:FloatBits)->bool {
    if float_format(a)!=float_format(b) {false}
    else if float_nan(a)||float_nan(b) {nan_result_allowed(profile,a,b,out)}
    else {non_nan_minmax(op,a,b)==Some(out)}
}

pub open spec fn float_reinterpret_to_int(v:FloatBits)->Value {
    match v {FloatBits::F32(x)=>Value::I32(x),FloatBits::F64(x)=>Value::I64(x)}
}

pub open spec fn float_reinterpret_from_int(fmt:FloatFormat,v:Value)->Option<FloatBits> {
    match (fmt,v) {(FloatFormat::F32,Value::I32(x))=>Some(FloatBits::F32(x)),(FloatFormat::F64,Value::I64(x))=>Some(FloatBits::F64(x)),_=>None}
}

pub open spec fn advance_float(s:FloatFrame,stack:Seq<FloatOperand>)->FloatFrame {FloatFrame {pc:s.pc+1,stack,..s}}

pub open spec fn float_memory_view(s:FloatFrame)->MemoryFrame {
    MemoryFrame {frame:Frame {pc:s.pc,locals:Seq::empty(),stack:Seq::empty(),store:s.store.core.core},data:s.store.core.data,memory_types:s.store.core.memory_types}
}

pub open spec fn float_memarg_valid(s:FloatFrame,arg:MemArg)->bool {
    valid_memory(float_memory_view(s),arg.memory) && s.store.core.memory_types[arg.memory as int].address_type==arg.address_type
        && arg.offset < (if arg.address_type==ValueType::I32 {4294967296nat}else{18446744073709551616nat})
}

pub open spec fn float_address(operand:FloatOperand,ty:ValueType)->Option<nat> {
    match operand {FloatOperand::Int(v)=>address_value(v,ty),_=>None}
}

pub open spec fn float_update_memory(s:FloatFrame,memory:nat,bytes:Seq<u8>,stack:Seq<FloatOperand>)->FloatFrame {
    FloatFrame {pc:s.pc+1,stack,store:TableExtendedStore {core:ExtendedStore {
        core:Store {memories:s.store.core.core.memories.update(memory as int,bytes),..s.store.core.core},..s.store.core},..s.store},..s}
}

#[verifier::opaque]
pub open spec fn float_step(s:FloatFrame, op:FloatOp, profile:FloatProfile, proposed:Option<FloatBits>)->FloatTransition {
    let h=s.stack.len();
    match op {
        FloatOp::Const(v)=>FloatTransition::Next(advance_float(s,s.stack.push(FloatOperand::Float(v)))),
        FloatOp::Abs(fmt)|FloatOp::Neg(fmt)=>if h==0 { FloatTransition::Invalid } else { match s.stack.last() {
            FloatOperand::Float(v)=>if float_format(v)==fmt {
                let result=if op==FloatOp::Abs(fmt) {float_abs(v)}else{float_neg(v)};
                FloatTransition::Next(advance_float(s,s.stack.subrange(0,(h-1) as int).push(FloatOperand::Float(result))))
            }else{FloatTransition::Invalid},_=>FloatTransition::Invalid,
        }},
        FloatOp::CopySign(fmt)|FloatOp::Compare(fmt,_)|FloatOp::MinMax(fmt,_)=>if h<2 {FloatTransition::Invalid}
            else {match(s.stack[(h-2) as int],s.stack.last()) {
                (FloatOperand::Float(a),FloatOperand::Float(b))=>if float_format(a)!=fmt||float_format(b)!=fmt {FloatTransition::Invalid}
                    else {let prefix=s.stack.subrange(0,(h-2) as int);match op {
                        FloatOp::CopySign(_)=>FloatTransition::Next(advance_float(s,prefix.push(FloatOperand::Float(float_copy_sign(a,b).unwrap())))),
                        FloatOp::Compare(_,rel)=>FloatTransition::Next(advance_float(s,prefix.push(FloatOperand::Int(Value::I32(float_compare(rel,a,b).unwrap()))))),
                        FloatOp::MinMax(_,kind)=>if float_nan(a)||float_nan(b) {match proposed {
                            Some(out)=>if minmax_result_allowed(profile,kind,a,b,out) {FloatTransition::Next(advance_float(s,prefix.push(FloatOperand::Float(out))))}
                                else{FloatTransition::RejectedChoice},
                            None=>FloatTransition::RejectedChoice,
                        }}else{FloatTransition::Next(advance_float(s,prefix.push(FloatOperand::Float(non_nan_minmax(kind,a,b).unwrap()))))},
                        _=>FloatTransition::Invalid,
                    }},_=>FloatTransition::Invalid,
            }},
        FloatOp::ReinterpretToInt(fmt)=>if h==0 {FloatTransition::Invalid}else{match s.stack.last() {
            FloatOperand::Float(v)=>if float_format(v)==fmt {FloatTransition::Next(advance_float(s,s.stack.subrange(0,(h-1) as int).push(FloatOperand::Int(float_reinterpret_to_int(v)))))}
                else{FloatTransition::Invalid},_=>FloatTransition::Invalid,
        }},
        FloatOp::ReinterpretFromInt(fmt)=>if h==0 {FloatTransition::Invalid}else{match s.stack.last() {
            FloatOperand::Int(v)=>match float_reinterpret_from_int(fmt,v) {Some(out)=>FloatTransition::Next(advance_float(s,s.stack.subrange(0,(h-1) as int).push(FloatOperand::Float(out)))),None=>FloatTransition::Invalid},
            _=>FloatTransition::Invalid,
        }},
        FloatOp::Select(fmt)=>if h<3 {FloatTransition::Invalid}else{match(s.stack[(h-3) as int],s.stack[(h-2) as int],s.stack.last()) {
            (FloatOperand::Float(a),FloatOperand::Float(b),FloatOperand::Int(Value::I32(c)))=>if float_format(a)==fmt&&float_format(b)==fmt {
                FloatTransition::Next(advance_float(s,s.stack.subrange(0,(h-3) as int).push(FloatOperand::Float(if c!=0{a}else{b}))))
            }else{FloatTransition::Invalid},_=>FloatTransition::Invalid,
        }},
        FloatOp::Load(fmt,arg)=>if h==0||!float_memarg_valid(s,arg) {FloatTransition::Invalid}else{match float_address(s.stack.last(),arg.address_type) {
            Some(base)=>match load_le_width(s.store.core.core.memories[arg.memory as int],base+arg.offset,float_width(fmt)) {
                Some(raw)=>FloatTransition::Next(advance_float(s,s.stack.subrange(0,(h-1) as int).push(FloatOperand::Float(float_from_raw(fmt,raw))))),
                None=>FloatTransition::Trap(TrapKind::MemoryOutOfBounds,s.store),
            },None=>FloatTransition::Invalid,
        }},
        FloatOp::Store(fmt,arg)=>if h<2||!float_memarg_valid(s,arg) {FloatTransition::Invalid}else{match(float_address(s.stack[(h-2) as int],arg.address_type),s.stack.last()) {
            (Some(base),FloatOperand::Float(v))=>if float_format(v)!=fmt {FloatTransition::Invalid}else{match store_le_width(s.store.core.core.memories[arg.memory as int],base+arg.offset,float_width(fmt),float_raw(v)) {
                Some(written)=>FloatTransition::Next(float_update_memory(s,arg.memory,written,s.stack.subrange(0,(h-2) as int))),
                None=>FloatTransition::Trap(TrapKind::MemoryOutOfBounds,s.store),
            }},_=>FloatTransition::Invalid,
        }},
    }
}

pub proof fn lemma_float_raw_roundtrip(v:FloatBits)
    ensures float_from_raw(float_format(v),float_raw(v))==v,
        low_memory_word(float_raw(v),float_width(float_format(v)))==float_raw(v),
        float_reinterpret_from_int(float_format(v),float_reinterpret_to_int(v))==Some(v),
{
    match v {
        FloatBits::F32(x)=>{assert((x as u64)&0xffff_ffffu64==x as u64) by(bit_vector);},
        _=>{},
    }
}

pub proof fn lemma_sign_magnitude_identity(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),float_sign(a)==float_sign(b),float_magnitude(a)==float_magnitude(b),
    ensures a==b,
{
    match(a,b) {
        (FloatBits::F32(x),FloatBits::F32(y))=>{
            assert((x&0x7fff_ffffu32)==(y&0x7fff_ffffu32));
            assert((x&0x8000_0000u32)!=0 <==> (y&0x8000_0000u32)!=0);
            assert(((x&0x7fff_ffffu32)==(y&0x7fff_ffffu32) && ((x&0x8000_0000u32)!=0 <==> (y&0x8000_0000u32)!=0)) ==> x==y) by(bit_vector);
        },
        (FloatBits::F64(x),FloatBits::F64(y))=>{
            assert((x&0x7fff_ffff_ffff_ffffu64)==(y&0x7fff_ffff_ffff_ffffu64));
            assert((x&0x8000_0000_0000_0000u64)!=0 <==> (y&0x8000_0000_0000_0000u64)!=0);
            assert(((x&0x7fff_ffff_ffff_ffffu64)==(y&0x7fff_ffff_ffff_ffffu64) && ((x&0x8000_0000_0000_0000u64)!=0 <==> (y&0x8000_0000_0000_0000u64)!=0)) ==> x==y) by(bit_vector);
        },_=>{},
    }
}

pub proof fn lemma_float_sign_ops(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),
    ensures float_format(float_abs(a))==float_format(a),float_magnitude(float_abs(a))==float_magnitude(a),!float_sign(float_abs(a)),
        float_format(float_neg(a))==float_format(a),float_magnitude(float_neg(a))==float_magnitude(a),float_sign(float_neg(a))!=float_sign(a),
        float_neg(float_neg(a))==a,
        float_nan(float_abs(a))==float_nan(a),float_nan(float_neg(a))==float_nan(a),canonical_nan(float_abs(a))==canonical_nan(a),canonical_nan(float_neg(a))==canonical_nan(a),
        ({let out=float_copy_sign(a,b).unwrap();float_copy_sign(a,b).is_some()&&float_format(out)==float_format(a)&&float_magnitude(out)==float_magnitude(a)&&float_sign(out)==float_sign(b)&&float_nan(out)==float_nan(a)&&canonical_nan(out)==canonical_nan(a)}),
{
    match(a,b){
        (FloatBits::F32(x),FloatBits::F32(y))=>{
            assert(((x&0x7fff_ffffu32)&0x7fff_ffffu32)==(x&0x7fff_ffffu32)
                && ((x&0x7fff_ffffu32)&0x8000_0000u32)==0
                && ((x^0x8000_0000u32)&0x7fff_ffffu32)==(x&0x7fff_ffffu32)
                && (((x^0x8000_0000u32)&0x8000_0000u32)!=0 <==> (x&0x8000_0000u32)==0)
                && ((x^0x8000_0000u32)^0x8000_0000u32)==x) by(bit_vector);
            assert((((x&0x7fff_ffffu32)|(y&0x8000_0000u32))&0x7fff_ffffu32)==(x&0x7fff_ffffu32)
                && (((x&0x7fff_ffffu32)|(y&0x8000_0000u32))&0x8000_0000u32)==(y&0x8000_0000u32)) by(bit_vector);
        },
        (FloatBits::F64(x),FloatBits::F64(y))=>{
            assert(((x&0x7fff_ffff_ffff_ffffu64)&0x7fff_ffff_ffff_ffffu64)==(x&0x7fff_ffff_ffff_ffffu64)
                && ((x&0x7fff_ffff_ffff_ffffu64)&0x8000_0000_0000_0000u64)==0
                && ((x^0x8000_0000_0000_0000u64)&0x7fff_ffff_ffff_ffffu64)==(x&0x7fff_ffff_ffff_ffffu64)
                && (((x^0x8000_0000_0000_0000u64)&0x8000_0000_0000_0000u64)!=0 <==> (x&0x8000_0000_0000_0000u64)==0)
                && ((x^0x8000_0000_0000_0000u64)^0x8000_0000_0000_0000u64)==x) by(bit_vector);
            assert((((x&0x7fff_ffff_ffff_ffffu64)|(y&0x8000_0000_0000_0000u64))&0x7fff_ffff_ffff_ffffu64)==(x&0x7fff_ffff_ffff_ffffu64)
                && (((x&0x7fff_ffff_ffff_ffffu64)|(y&0x8000_0000_0000_0000u64))&0x8000_0000_0000_0000u64)==(y&0x8000_0000_0000_0000u64)) by(bit_vector);
        },_=>{},
    }
}

pub proof fn lemma_float_compare_nan(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),float_nan(a)||float_nan(b),
    ensures float_compare(FloatCompare::Eq,a,b)==Some(0),float_compare(FloatCompare::Ne,a,b)==Some(1),
        float_compare(FloatCompare::Lt,a,b)==Some(0),float_compare(FloatCompare::Le,a,b)==Some(0),
        float_compare(FloatCompare::Gt,a,b)==Some(0),float_compare(FloatCompare::Ge,a,b)==Some(0),
{
}

pub proof fn lemma_non_nan_order_total(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),!float_nan(a),!float_nan(b),
    ensures float_eq(a,b)||float_lt(a,b)||float_lt(b,a),
        float_eq(a,b)==float_eq(b,a),float_eq(a,b)==(!float_lt(a,b)&&!float_lt(b,a)),
        !(float_lt(a,b)&&float_lt(b,a)),
{
    if float_sign(a)==float_sign(b)&&float_magnitude(a)==float_magnitude(b) {lemma_sign_magnitude_identity(a,b);}
}

pub proof fn lemma_signed_zero_order(fmt:FloatFormat)
    ensures float_zero(signed_zero(fmt,false)),float_zero(signed_zero(fmt,true)),
        !float_sign(signed_zero(fmt,false)),float_sign(signed_zero(fmt,true)),
        float_compare(FloatCompare::Eq,signed_zero(fmt,false),signed_zero(fmt,true))==Some(1),
        float_compare(FloatCompare::Ne,signed_zero(fmt,false),signed_zero(fmt,true))==Some(0),
        float_compare(FloatCompare::Lt,signed_zero(fmt,false),signed_zero(fmt,true))==Some(0),
        float_compare(FloatCompare::Gt,signed_zero(fmt,false),signed_zero(fmt,true))==Some(0),
        non_nan_minmax(FloatMinMax::Min,signed_zero(fmt,false),signed_zero(fmt,true))==Some(signed_zero(fmt,true)),
        non_nan_minmax(FloatMinMax::Max,signed_zero(fmt,false),signed_zero(fmt,true))==Some(signed_zero(fmt,false)),
{
    assert((0x8000_0000u32&0x7fff_ffffu32)==0 && (0x8000_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0) by(bit_vector);
    assert((0x8000_0000u32&0x8000_0000u32)!=0 && (0x8000_0000_0000_0000u64&0x8000_0000_0000_0000u64)!=0) by(bit_vector);
    assert((0u32&0x7fff_ffffu32)==0&&(0u64&0x7fff_ffff_ffff_ffffu64)==0&&(0u32&0x8000_0000u32)==0&&(0u64&0x8000_0000_0000_0000u64)==0) by(bit_vector);
}

pub proof fn lemma_non_nan_minmax(a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),!float_nan(a),!float_nan(b),
    ensures non_nan_minmax(FloatMinMax::Min,a,b).is_some(),non_nan_minmax(FloatMinMax::Max,a,b).is_some(),
        ({let lo=non_nan_minmax(FloatMinMax::Min,a,b).unwrap();let hi=non_nan_minmax(FloatMinMax::Max,a,b).unwrap();
            (lo==a||lo==b)&&(hi==a||hi==b)&&!float_lt(a,lo)&&!float_lt(b,lo)&&!float_lt(hi,a)&&!float_lt(hi,b)}),
{
    lemma_non_nan_order_total(a,b);
    if float_zero(a)&&float_zero(b) {
        lemma_signed_zero_order(float_format(a));
        lemma_sign_magnitude_identity(a,signed_zero(float_format(a),float_sign(a)));
        lemma_sign_magnitude_identity(b,signed_zero(float_format(b),float_sign(b)));
    }
}

pub proof fn lemma_nan_result_profile(profile:FloatProfile,a:FloatBits,b:FloatBits,out:FloatBits)
    requires float_format(a)==float_format(b),
    ensures nan_result_allowed(profile,a,b,positive_canonical_nan(float_format(a))),
        nan_result_allowed(profile,a,b,out) ==> float_nan(out)&&arithmetic_nan(out),
        nan_result_allowed(profile,a,b,out)&&profile==FloatProfile::Deterministic ==> canonical_nan(out)&&!float_sign(out),
        nan_result_allowed(profile,a,b,out)&&profile==FloatProfile::Ordinary
            && (!float_nan(a)||canonical_nan(a))&&(!float_nan(b)||canonical_nan(b)) ==> canonical_nan(out),
{
    assert((0x7fc0_0000u32&0x7fff_ffffu32)==0x7fc0_0000u32 && (0x7fc0_0000u32&0x8000_0000u32)==0) by(bit_vector);
    assert((0x7ff8_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff8_0000_0000_0000u64
        && (0x7ff8_0000_0000_0000u64&0x8000_0000_0000_0000u64)==0) by(bit_vector);
}

pub proof fn lemma_float_step_sign(s:FloatFrame,fmt:FloatFormat,a:FloatBits,b:FloatBits)
    requires float_format(a)==fmt,float_format(b)==fmt,s.stack.len()>=2,
        s.stack[(s.stack.len()-2) as int]==FloatOperand::Float(a),s.stack.last()==FloatOperand::Float(b),
    ensures float_step(s,FloatOp::Abs(fmt),FloatProfile::Deterministic,None)==FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-1) as int).push(FloatOperand::Float(float_abs(b))))),
        float_step(s,FloatOp::Neg(fmt),FloatProfile::Deterministic,None)==FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-1) as int).push(FloatOperand::Float(float_neg(b))))),
        float_step(s,FloatOp::CopySign(fmt),FloatProfile::Deterministic,None)==FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-2) as int).push(FloatOperand::Float(float_copy_sign(a,b).unwrap())))),
{
    reveal(float_step);
}

pub proof fn lemma_float_step_compare(s:FloatFrame,fmt:FloatFormat,a:FloatBits,b:FloatBits,op:FloatCompare)
    requires float_format(a)==fmt,float_format(b)==fmt,s.stack.len()>=2,
        s.stack[(s.stack.len()-2) as int]==FloatOperand::Float(a),s.stack.last()==FloatOperand::Float(b),
    ensures float_step(s,FloatOp::Compare(fmt,op),FloatProfile::Ordinary,None)==FloatTransition::Next(advance_float(s,
        s.stack.subrange(0,(s.stack.len()-2) as int).push(FloatOperand::Int(Value::I32(float_compare(op,a,b).unwrap()))))),
{
    reveal(float_step);
}

pub proof fn lemma_float_step_minmax(s:FloatFrame,fmt:FloatFormat,a:FloatBits,b:FloatBits,op:FloatMinMax,profile:FloatProfile,out:FloatBits)
    requires float_format(a)==fmt,float_format(b)==fmt,s.stack.len()>=2,
        s.stack[(s.stack.len()-2) as int]==FloatOperand::Float(a),s.stack.last()==FloatOperand::Float(b),
    ensures minmax_result_allowed(profile,op,a,b,out)==>float_step(s,FloatOp::MinMax(fmt,op),profile,Some(out))==FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-2) as int).push(FloatOperand::Float(out)))),
        (float_nan(a)||float_nan(b))&&!minmax_result_allowed(profile,op,a,b,out)==>float_step(s,FloatOp::MinMax(fmt,op),profile,Some(out))==FloatTransition::RejectedChoice,
        (float_nan(a)||float_nan(b))==>float_step(s,FloatOp::MinMax(fmt,op),profile,None)==FloatTransition::RejectedChoice,
{
    reveal(float_step);
}

pub proof fn lemma_float_reinterpret_step(s:FloatFrame,v:FloatBits)
    requires s.stack.len()>0,s.stack.last()==FloatOperand::Float(v),
    ensures match float_step(s,FloatOp::ReinterpretToInt(float_format(v)),FloatProfile::Ordinary,None) {
        FloatTransition::Next(next)=>next.stack.last()==FloatOperand::Int(float_reinterpret_to_int(v))&&next.store==s.store
            && float_step(next,FloatOp::ReinterpretFromInt(float_format(v)),FloatProfile::Ordinary,None)==FloatTransition::Next(FloatFrame {pc:s.pc+2,..s}),
        _=>false,
    },
{
    reveal(float_step);
    lemma_float_raw_roundtrip(v);
    let prefix=s.stack.subrange(0,(s.stack.len()-1) as int);
    let next=advance_float(s,prefix.push(FloatOperand::Int(float_reinterpret_to_int(v))));
    assert(float_step(s,FloatOp::ReinterpretToInt(float_format(v)),FloatProfile::Ordinary,None)==FloatTransition::Next(next));
    assert(next.stack.last()==FloatOperand::Int(float_reinterpret_to_int(v)));
    assert(next.stack.subrange(0,(next.stack.len()-1) as int) =~= prefix);
    assert(prefix.push(FloatOperand::Float(v)) =~= s.stack);
}

pub proof fn lemma_float_select(s:FloatFrame,fmt:FloatFormat,a:FloatBits,b:FloatBits,c:u32)
    requires float_format(a)==fmt,float_format(b)==fmt,s.stack.len()>=3,
        s.stack[(s.stack.len()-3) as int]==FloatOperand::Float(a),s.stack[(s.stack.len()-2) as int]==FloatOperand::Float(b),s.stack.last()==FloatOperand::Int(Value::I32(c)),
    ensures float_step(s,FloatOp::Select(fmt),FloatProfile::Deterministic,None)==FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-3) as int).push(FloatOperand::Float(if c!=0 {a}else{b})))),
{
    reveal(float_step);
}

pub proof fn lemma_float_load(s:FloatFrame,fmt:FloatFormat,arg:MemArg,base:nat)
    requires float_memarg_valid(s,arg),s.stack.len()>0,float_address(s.stack.last(),arg.address_type)==Some(base),
    ensures if base+arg.offset+float_width(fmt)<=s.store.core.core.memories[arg.memory as int].len() {
        float_step(s,FloatOp::Load(fmt,arg),FloatProfile::Ordinary,None)==FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-1) as int)
            .push(FloatOperand::Float(float_from_raw(fmt,load_le_width(s.store.core.core.memories[arg.memory as int],base+arg.offset,float_width(fmt)).unwrap())))))
    } else {float_step(s,FloatOp::Load(fmt,arg),FloatProfile::Ordinary,None)==FloatTransition::Trap(TrapKind::MemoryOutOfBounds,s.store)},
{
    reveal(float_step);
}

pub proof fn lemma_float_store(s:FloatFrame,fmt:FloatFormat,arg:MemArg,base:nat,v:FloatBits)
    requires float_memarg_valid(s,arg),s.stack.len()>=2,float_format(v)==fmt,
        float_address(s.stack[(s.stack.len()-2) as int],arg.address_type)==Some(base),s.stack.last()==FloatOperand::Float(v),
    ensures if base+arg.offset+float_width(fmt)<=s.store.core.core.memories[arg.memory as int].len() {
        match float_step(s,FloatOp::Store(fmt,arg),FloatProfile::Ordinary,None) {
            FloatTransition::Next(next)=>{let ea=base+arg.offset;let bytes=s.store.core.core.memories[arg.memory as int];
                next.pc==s.pc+1&&next.locals==s.locals&&next.stack==s.stack.subrange(0,(s.stack.len()-2) as int)
                &&next.store.environment==s.store.environment&&next.store.core.data==s.store.core.data&&next.store.core.memory_types==s.store.core.memory_types&&next.store.core.core.globals==s.store.core.core.globals
                &&load_le_width(next.store.core.core.memories[arg.memory as int],ea,float_width(fmt))==Some(float_raw(v))
                &&next.store.core.core.memories[arg.memory as int].len()==bytes.len()
                &&(forall |i:int|0<=i<bytes.len()&&(i<ea||i>=ea+float_width(fmt))==>#[trigger] next.store.core.core.memories[arg.memory as int][i]==bytes[i])
                &&(forall |i:int|0<=i<s.store.core.core.memories.len()&&i!=arg.memory==>#[trigger] next.store.core.core.memories[i]==s.store.core.core.memories[i])},_=>false,
        }
    } else {float_step(s,FloatOp::Store(fmt,arg),FloatProfile::Ordinary,None)==FloatTransition::Trap(TrapKind::MemoryOutOfBounds,s.store)},
{
    reveal(float_step);
    let bytes=s.store.core.core.memories[arg.memory as int];let ea=base+arg.offset;
    if ea+float_width(fmt)<=bytes.len() {
        lemma_float_raw_roundtrip(v);lemma_le_width_roundtrip(bytes,ea,float_width(fmt),float_raw(v));
        let written=store_le_width(bytes,ea,float_width(fmt),float_raw(v)).unwrap();let memories=s.store.core.core.memories.update(arg.memory as int,written);
        assert forall |i:int|0<=i<memories.len()&&i!=arg.memory implies #[trigger] memories[i]==s.store.core.core.memories[i] by {}
    }
}


pub proof fn lemma_float_store_load_roundtrip(s:FloatFrame,fmt:FloatFormat,arg:MemArg,base:nat,v:FloatBits)
    requires float_memarg_valid(s,arg),s.stack.len()>=2,float_format(v)==fmt,
        float_address(s.stack[(s.stack.len()-2) as int],arg.address_type)==Some(base),s.stack.last()==FloatOperand::Float(v),
        base+arg.offset+float_width(fmt)<=s.store.core.core.memories[arg.memory as int].len(),
    ensures match float_step(s,FloatOp::Store(fmt,arg),FloatProfile::Ordinary,None) {
        FloatTransition::Next(written)=>{
            let reload=FloatFrame { stack:written.stack.push(s.stack[(s.stack.len()-2) as int]),..written };
            float_step(reload,FloatOp::Load(fmt,arg),FloatProfile::Ordinary,None)==FloatTransition::Next(FloatFrame {
                pc:s.pc+2,stack:s.stack.subrange(0,(s.stack.len()-2) as int).push(FloatOperand::Float(v)),..written })
        },_=>false,
    },
{
    lemma_float_store(s,fmt,arg,base,v);
    lemma_float_raw_roundtrip(v);
    if let FloatTransition::Next(written)=float_step(s,FloatOp::Store(fmt,arg),FloatProfile::Ordinary,None) {
        reveal(float_step);
        let reload=FloatFrame { stack:written.stack.push(s.stack[(s.stack.len()-2) as int]),..written };
        assert(float_memarg_valid(reload,arg));
        assert(float_address(reload.stack.last(),arg.address_type)==Some(base));
        lemma_float_load(reload,fmt,arg,base);
        assert(reload.stack.subrange(0,(reload.stack.len()-1) as int) =~= written.stack);
    }
}

pub proof fn lemma_wrong_binary_float_width(s:FloatFrame,fmt:FloatFormat,a:FloatBits,b:FloatBits,op:FloatCompare,kind:FloatMinMax)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==FloatOperand::Float(a),s.stack.last()==FloatOperand::Float(b),
        float_format(a)!=fmt||float_format(b)!=fmt,
    ensures float_step(s,FloatOp::CopySign(fmt),FloatProfile::Ordinary,None)==FloatTransition::Invalid,
        float_step(s,FloatOp::Compare(fmt,op),FloatProfile::Ordinary,None)==FloatTransition::Invalid,
        float_step(s,FloatOp::MinMax(fmt,kind),FloatProfile::Ordinary,None)==FloatTransition::Invalid,
{
    reveal(float_step);
}

pub proof fn lemma_float_infinities_bound_finite(v:FloatBits)
    requires !float_nan(v),!float_inf(v),
    ensures ({let pos=float_from_raw(float_format(v),infinity_magnitude(float_format(v)));let neg=float_neg(pos);
        float_inf(pos)&&float_inf(neg)&&!float_nan(pos)&&!float_nan(neg)&&!float_sign(pos)&&float_sign(neg)
        &&float_lt(neg,v)&&float_lt(v,pos)&&float_lt(neg,pos)}),
{
    let pos=float_from_raw(float_format(v),infinity_magnitude(float_format(v)));
    assert((0x7f80_0000u32&0x7fff_ffffu32)==0x7f80_0000u32 && (0x7f80_0000u32&0x8000_0000u32)==0) by(bit_vector);
    assert((0x7ff0_0000_0000_0000u64&0x7fff_ffff_ffff_ffffu64)==0x7ff0_0000_0000_0000u64
        && (0x7ff0_0000_0000_0000u64&0x8000_0000_0000_0000u64)==0) by(bit_vector);
    lemma_float_sign_ops(pos,pos);
}

}
