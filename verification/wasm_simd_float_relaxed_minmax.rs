//! Independent restricted standard-3.0 relaxed_min/max mathematical model.
//! Fixed min and max choices are distinct global-policy inputs. Every lane
//! in a vector uses the same selected choice. Ordinary choices 1..3 with
//! NaN operands are deliberately outside this model's supported domain.
#[path="wasm_simd_float_misc_whole.rs"]
pub mod wasm_simd_float_misc_whole;
use vstd::prelude::*;
use wasm_simd_float_misc_whole::*;
use wasm_simd_float_misc_whole::wasm_simd_float_unique::*;
use wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::*;
use wasm_simd_float_misc_whole::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
pub ghost enum RelaxedMinMaxChoice{Standard,Left,Right,PreferredZero}
pub ghost struct RelaxedMinMaxConfig{pub min:RelaxedMinMaxChoice,pub max:RelaxedMinMaxChoice}
pub open spec fn effective_minmax_choice(profile:FloatProfile,cfg:RelaxedMinMaxConfig,op:FloatMinMax)->RelaxedMinMaxChoice{
    if profile==FloatProfile::Deterministic{RelaxedMinMaxChoice::Standard}
    else if op==FloatMinMax::Min{cfg.min}else{cfg.max}
}
pub open spec fn relaxed_minmax_supported(profile:FloatProfile,cfg:RelaxedMinMaxConfig,op:FloatMinMax,a:FloatBits,b:FloatBits)->bool{
    float_format(a)==float_format(b)&&(effective_minmax_choice(profile,cfg,op)==RelaxedMinMaxChoice::Standard||!float_nan(a)&&!float_nan(b))
}
pub open spec fn opposite_zeros(a:FloatBits,b:FloatBits)->bool{float_zero(a)&&float_zero(b)&&float_sign(a)!=float_sign(b)}
pub open spec fn relaxed_minmax_witness(profile:FloatProfile,cfg:RelaxedMinMaxConfig,op:FloatMinMax,a:FloatBits,b:FloatBits)->FloatBits{
    if opposite_zeros(a,b){match effective_minmax_choice(profile,cfg,op){
        RelaxedMinMaxChoice::Left=>a,RelaxedMinMaxChoice::Right=>b,
        RelaxedMinMaxChoice::Standard|RelaxedMinMaxChoice::PreferredZero=>minmax_witness(op,a,b),
    }}else{minmax_witness(op,a,b)}
}
pub open spec fn relaxed_minmax_allowed(profile:FloatProfile,cfg:RelaxedMinMaxConfig,op:FloatMinMax,a:FloatBits,b:FloatBits,out:FloatBits)->bool{
    relaxed_minmax_supported(profile,cfg,op,a,b)&&
    if opposite_zeros(a,b){match effective_minmax_choice(profile,cfg,op){
        RelaxedMinMaxChoice::Left=>out==a,RelaxedMinMaxChoice::Right=>out==b,
        RelaxedMinMaxChoice::Standard|RelaxedMinMaxChoice::PreferredZero=>minmax_result_allowed(profile,op,a,b,out),
    }}else{minmax_result_allowed(profile,op,a,b,out)}
}
pub proof fn lemma_relaxed_minmax_witness(profile:FloatProfile,cfg:RelaxedMinMaxConfig,op:FloatMinMax,a:FloatBits,b:FloatBits)
    requires relaxed_minmax_supported(profile,cfg,op,a,b),
    ensures relaxed_minmax_allowed(profile,cfg,op,a,b,relaxed_minmax_witness(profile,cfg,op,a,b)),
        float_format(relaxed_minmax_witness(profile,cfg,op,a,b))==float_format(a),
        forall |out:FloatBits| #[trigger] relaxed_minmax_allowed(profile,cfg,op,a,b,out)&&
            (profile==FloatProfile::Deterministic||!float_nan(a)&&!float_nan(b))==>out==relaxed_minmax_witness(profile,cfg,op,a,b),
{
    let out=minmax_witness(op,a,b);
    if float_nan(a)||float_nan(b){lemma_nan_result_profile(profile,a,b,out);}
    else{lemma_non_nan_minmax(a,b);}
}
pub open spec fn vec_relaxed_minmax_supported(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)->bool{
    float_vec_valid(a)&&float_vec_valid(b)&&forall |i:nat|(i+1)*float_width(fmt)<=16==>
        #[trigger] relaxed_minmax_supported(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i))
}
pub open spec fn vec_relaxed_minmax(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)->Seq<u8>{
    pack_float_values(fmt,|i:nat|relaxed_minmax_witness(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i)))
}
pub open spec fn vec_relaxed_minmax_allowed(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)->bool{
    vec_relaxed_minmax_supported(profile,cfg,fmt,op,a,b)&&float_vec_valid(out)&&forall |i:nat|(i+1)*float_width(fmt)<=16 ==>
        #[trigger] relaxed_minmax_allowed(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(out,fmt,i))
}
pub proof fn lemma_vec_relaxed_minmax_lane(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,i:nat)
    requires float_lane_valid(a,fmt,i),float_lane_valid(b,fmt,i),relaxed_minmax_supported(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i)),
    ensures float_vec_valid(vec_relaxed_minmax(profile,cfg,fmt,op,a,b)),
        float_lane(vec_relaxed_minmax(profile,cfg,fmt,op,a,b),fmt,i)==relaxed_minmax_witness(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i)),
        relaxed_minmax_allowed(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(vec_relaxed_minmax(profile,cfg,fmt,op,a,b),fmt,i)),
{
    lemma_relaxed_minmax_witness(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i));
    lemma_pack_float_value(fmt,|j:nat|relaxed_minmax_witness(profile,cfg,op,float_lane(a,fmt,j),float_lane(b,fmt,j)),i);
}
pub proof fn lemma_vec_relaxed_minmax_total(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)
    requires vec_relaxed_minmax_supported(profile,cfg,fmt,op,a,b),
    ensures vec_relaxed_minmax_allowed(profile,cfg,fmt,op,a,b,vec_relaxed_minmax(profile,cfg,fmt,op,a,b)),
{
    let z=vec_relaxed_minmax(profile,cfg,fmt,op,a,b);
    assert(relaxed_minmax_supported(profile,cfg,op,float_lane(a,fmt,0),float_lane(b,fmt,0)));
    lemma_vec_relaxed_minmax_lane(profile,cfg,fmt,op,a,b,0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
        #[trigger] relaxed_minmax_allowed(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(z,fmt,i)) by{
        assert(relaxed_minmax_supported(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i)));
        lemma_vec_relaxed_minmax_lane(profile,cfg,fmt,op,a,b,i);
    }
}
pub proof fn lemma_vec_relaxed_minmax_unique(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires vec_relaxed_minmax_allowed(profile,cfg,fmt,op,a,b,out),
        profile==FloatProfile::Deterministic||forall |i:nat|(i+1)*float_width(fmt)<=16==>!float_nan(#[trigger] float_lane(a,fmt,i))&&!float_nan(float_lane(b,fmt,i)),
    ensures out==vec_relaxed_minmax(profile,cfg,fmt,op,a,b),
{
    let z=vec_relaxed_minmax(profile,cfg,fmt,op,a,b);lemma_vec_relaxed_minmax_total(profile,cfg,fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(out,fmt,i)==#[trigger] float_lane(z,fmt,i) by{
        let x=float_lane(a,fmt,i);let y=float_lane(b,fmt,i);let o=float_lane(out,fmt,i);
        assert(relaxed_minmax_allowed(profile,cfg,op,x,y,o));
        assert(profile==FloatProfile::Deterministic||!float_nan(x)&&!float_nan(y));
        lemma_relaxed_minmax_witness(profile,cfg,op,x,y);lemma_vec_relaxed_minmax_lane(profile,cfg,fmt,op,a,b,i);
    }
    lemma_float_lane_extensionality(out,z,fmt);
}
pub proof fn lemma_vec_relaxed_standard_is_standard(profile:FloatProfile,cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),effective_minmax_choice(profile,cfg,op)==RelaxedMinMaxChoice::Standard,
    ensures vec_relaxed_minmax_supported(profile,cfg,fmt,op,a,b),
        vec_relaxed_minmax_allowed(profile,cfg,fmt,op,a,b,out)==vec_minmax_allowed(profile,fmt,op,a,b,out),
{
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies #[trigger] relaxed_minmax_supported(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i)) by{};
    assert(vec_relaxed_minmax_supported(profile,cfg,fmt,op,a,b));
    if vec_relaxed_minmax_allowed(profile,cfg,fmt,op,a,b,out){
        assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
            #[trigger] minmax_result_allowed(profile,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(out,fmt,i)) by{
            assert(relaxed_minmax_allowed(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(out,fmt,i)));
        }
        assert(vec_minmax_allowed(profile,fmt,op,a,b,out));
    }
    if vec_minmax_allowed(profile,fmt,op,a,b,out){
        assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies
            #[trigger] relaxed_minmax_allowed(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(out,fmt,i)) by{
            assert(minmax_result_allowed(profile,op,float_lane(a,fmt,i),float_lane(b,fmt,i),float_lane(out,fmt,i)));
            assert(relaxed_minmax_supported(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i)));
        }
        assert(vec_relaxed_minmax_allowed(profile,cfg,fmt,op,a,b,out));
    }
}
pub proof fn lemma_vec_relaxed_deterministic_witness(cfg:RelaxedMinMaxConfig,fmt:FloatFormat,op:FloatMinMax,a:Seq<u8>,b:Seq<u8>)
    requires float_vec_valid(a),float_vec_valid(b),
    ensures vec_relaxed_minmax(FloatProfile::Deterministic,cfg,fmt,op,a,b)==vec_minmax(fmt,op,a,b),
{
    let z=vec_relaxed_minmax(FloatProfile::Deterministic,cfg,fmt,op,a,b);
    lemma_vec_relaxed_standard_is_standard(FloatProfile::Deterministic,cfg,fmt,op,a,b,z);
    lemma_vec_relaxed_minmax_total(FloatProfile::Deterministic,cfg,fmt,op,a,b);
    lemma_vec_minmax_unique(FloatProfile::Deterministic,fmt,op,a,b,z);
}
pub open spec fn repeated_choice(choice:RelaxedMinMaxChoice)->RelaxedMinMaxConfig{RelaxedMinMaxConfig{min:choice,max:choice}}
pub proof fn lemma_vec_relaxed_ordinary_zero_choice(fmt:FloatFormat,op:FloatMinMax,negative_left:bool,choice:RelaxedMinMaxChoice)
    ensures vec_relaxed_minmax(FloatProfile::Ordinary,repeated_choice(choice),fmt,op,vec_zero(fmt,negative_left),vec_zero(fmt,!negative_left))==
        vec_zero(fmt,if choice==RelaxedMinMaxChoice::Left{negative_left}else if choice==RelaxedMinMaxChoice::Right{!negative_left}else{op==FloatMinMax::Min}),
{
    let profile=FloatProfile::Ordinary;let cfg=repeated_choice(choice);
    let a=vec_zero(fmt,negative_left);let b=vec_zero(fmt,!negative_left);let z=vec_relaxed_minmax(profile,cfg,fmt,op,a,b);
    let sign=if choice==RelaxedMinMaxChoice::Left{negative_left}else if choice==RelaxedMinMaxChoice::Right{!negative_left}else{op==FloatMinMax::Min};
    let expected=vec_zero(fmt,sign);lemma_signed_zero_order(fmt);
    lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,negative_left),0);lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,!negative_left),0);
    lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,sign),0);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies #[trigger] relaxed_minmax_supported(profile,cfg,op,float_lane(a,fmt,i),float_lane(b,fmt,i)) by{
        lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,negative_left),i);lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,!negative_left),i);
    }
    lemma_vec_relaxed_minmax_total(profile,cfg,fmt,op,a,b);
    assert forall |i:nat|(i+1)*float_width(fmt)<=16 implies float_lane(z,fmt,i)==#[trigger] float_lane(expected,fmt,i) by{
        lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,negative_left),i);lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,!negative_left),i);
        lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,sign),i);
        lemma_vec_relaxed_minmax_lane(profile,cfg,fmt,op,a,b,i);
    }
    lemma_float_lane_extensionality(z,expected,fmt);
}
pub proof fn lemma_relaxed_opposite_zero_choices_differ(fmt:FloatFormat,op:FloatMinMax)
    ensures vec_relaxed_minmax(FloatProfile::Ordinary,repeated_choice(RelaxedMinMaxChoice::Left),fmt,op,vec_zero(fmt,false),vec_zero(fmt,true))!=
        vec_relaxed_minmax(FloatProfile::Ordinary,repeated_choice(RelaxedMinMaxChoice::Right),fmt,op,vec_zero(fmt,false),vec_zero(fmt,true)),
{
    lemma_vec_relaxed_ordinary_zero_choice(fmt,op,false,RelaxedMinMaxChoice::Left);
    lemma_vec_relaxed_ordinary_zero_choice(fmt,op,false,RelaxedMinMaxChoice::Right);
    lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,false),0);lemma_pack_float_value(fmt,|j:nat|signed_zero(fmt,true),0);lemma_signed_zero_order(fmt);
    assert(vec_zero(fmt,false)!=vec_zero(fmt,true));
}
}
