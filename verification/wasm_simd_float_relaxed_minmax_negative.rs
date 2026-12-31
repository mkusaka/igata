mod wasm_simd_float_relaxed_minmax;
use vstd::prelude::*;
use wasm_simd_float_relaxed_minmax::*;
use wasm_simd_float_relaxed_minmax::wasm_simd_float_misc_whole::*;
use wasm_simd_float_relaxed_minmax::wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_relaxed_minmax::wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_deterministic_relaxed_differs(cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
    ensures vec_relaxed_minmax(FloatProfile::Deterministic,cfg,fmt,op,a,b)!=vec_minmax(fmt,op,a,b),
{lemma_vec_relaxed_deterministic_witness(cfg,fmt,op,a,b);}
proof fn incorrect_rzero_relation_differs(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),effective_minmax_choice(profile,cfg,op)==RelaxedMinMaxChoice::Standard,
    ensures vec_relaxed_minmax_allowed(profile,cfg,fmt,op,a,b,out)!=vec_minmax_allowed(profile,fmt,op,a,b,out),
{lemma_vec_relaxed_standard_is_standard(profile,cfg,fmt,op,a,b,out);}
proof fn incorrect_fixed_relaxed_vector_can_differ(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_relaxed_minmax_allowed(profile,cfg,fmt,op,a,b,out),
        profile==FloatProfile::Deterministic||forall |i:nat|(i+1)*float_width(fmt)<=16==>!float_nan(#[trigger] float_lane(a,fmt,i))&&!float_nan(float_lane(b,fmt,i)),
    ensures out!=vec_relaxed_minmax(profile,cfg,fmt,op,a,b),
{lemma_vec_relaxed_minmax_unique(profile,cfg,fmt,op,a,b,out);}
proof fn incorrect_relaxed_left_right_choices_same(fmt:FloatFormat,op:FloatMinMax)
    ensures vec_relaxed_minmax(FloatProfile::Ordinary,repeated_choice(RelaxedMinMaxChoice::Left),fmt,op,vec_zero(fmt,false),vec_zero(fmt,true))==
        vec_relaxed_minmax(FloatProfile::Ordinary,repeated_choice(RelaxedMinMaxChoice::Right),fmt,op,vec_zero(fmt,false),vec_zero(fmt,true)),
{lemma_relaxed_opposite_zero_choices_differ(fmt,op);}
proof fn incorrect_ordinary_nonstandard_nan_is_supported(cfg:RelaxedMinMaxConfig,op:FloatMinMax,a:FloatBits,b:FloatBits)
    requires float_format(a)==float_format(b),float_nan(a)||float_nan(b),effective_minmax_choice(FloatProfile::Ordinary,cfg,op)!=RelaxedMinMaxChoice::Standard,
    ensures relaxed_minmax_supported(FloatProfile::Ordinary,cfg,op,a,b),
{}
proof fn incorrect_fixed_left_choice_discards_left_zero(fmt:FloatFormat,op:FloatMinMax,negative_left:bool)
    ensures vec_relaxed_minmax(FloatProfile::Ordinary,repeated_choice(RelaxedMinMaxChoice::Left),fmt,op,vec_zero(fmt,negative_left),vec_zero(fmt,!negative_left))!=vec_zero(fmt,negative_left),
{lemma_vec_relaxed_ordinary_zero_choice(fmt,op,negative_left,RelaxedMinMaxChoice::Left);}
proof fn incorrect_ordinary_min_max_choice_must_equal(cfg:RelaxedMinMaxConfig)
    requires cfg.min!=cfg.max,
    ensures effective_minmax_choice(FloatProfile::Ordinary,cfg,FloatMinMax::Min)==effective_minmax_choice(FloatProfile::Ordinary,cfg,FloatMinMax::Max),
{}
}
