//! Deliberate incorrect ordinary and deterministic NaN output relations.
mod wasm_float_bits;
use vstd::prelude::*;
use wasm_float_bits::*;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::*;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::*;
use wasm_float_bits::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn canonical() -> FloatBits {FloatBits::F32(0x7fc0_0000)}
pub open spec fn other_quiet() -> FloatBits {FloatBits::F32(0x7fc0_0001)}
pub open spec fn signaling() -> FloatBits {FloatBits::F32(0x7f80_0001)}
pub open spec fn negative_canon() -> FloatBits {FloatBits::F32(0xffc0_0000)}
pub open spec fn one() -> FloatBits {FloatBits::F32(0x3f80_0000)}

pub proof fn lemma_nan_examples()
    ensures canonical_nan(canonical()),float_nan(canonical()),canonical_nan(negative_canon()),float_sign(negative_canon()),
        float_nan(other_quiet()),!canonical_nan(other_quiet()),arithmetic_nan(other_quiet()),
        float_nan(signaling()),!canonical_nan(signaling()),!arithmetic_nan(signaling()),!float_nan(one()),
{
    assert((0x7fc0_0000u32&0x7fff_ffffu32)==0x7fc0_0000u32 && (0xffc0_0000u32&0x7fff_ffffu32)==0x7fc0_0000u32
        && (0xffc0_0000u32&0x8000_0000u32)!=0 && (0x7fc0_0001u32&0x7fff_ffffu32)==0x7fc0_0001u32
        && (0x7f80_0001u32&0x7fff_ffffu32)==0x7f80_0001u32 && (0x3f80_0000u32&0x7fff_ffffu32)==0x3f80_0000u32) by(bit_vector);
}

proof fn incorrect_all_canonical_nan_inputs_allow_extra_payload()
    ensures nan_result_allowed(FloatProfile::Ordinary,canonical(),one(),other_quiet()),
{
    lemma_nan_examples();lemma_nan_result_profile(FloatProfile::Ordinary,canonical(),one(),other_quiet());
}

proof fn incorrect_noncanonical_nan_input_requires_canonical_only()
    ensures !nan_result_allowed(FloatProfile::Ordinary,signaling(),one(),other_quiet()),
{ lemma_nan_examples(); }

proof fn incorrect_deterministic_profile_accepts_negative_nan_sign()
    ensures nan_result_allowed(FloatProfile::Deterministic,signaling(),one(),negative_canon()),
{
    lemma_nan_examples();lemma_nan_result_profile(FloatProfile::Deterministic,signaling(),one(),negative_canon());
}

proof fn incorrect_ordinary_output_allows_signaling_nan()
    ensures nan_result_allowed(FloatProfile::Ordinary,signaling(),one(),signaling()),
{
    lemma_nan_examples();lemma_nan_result_profile(FloatProfile::Ordinary,signaling(),one(),signaling());
}

proof fn incorrect_min_nan_returns_finite_operand()
    ensures minmax_result_allowed(FloatProfile::Ordinary,FloatMinMax::Min,canonical(),one(),one()),
{
    lemma_nan_examples();lemma_nan_result_profile(FloatProfile::Ordinary,canonical(),one(),one());
}

pub open spec fn sample(a:FloatBits,b:FloatBits)->FloatFrame {
    FloatFrame {pc:0,locals:Seq::empty(),stack:seq![FloatOperand::Float(a),FloatOperand::Float(b)],store:TableExtendedStore {
        core:ExtendedStore {core:Store {memories:Seq::empty(),globals:Seq::empty()},data:Seq::empty(),memory_types:Seq::empty()},
        environment:TableEnvironment {tables:Seq::empty(),table_types:Seq::empty(),elements:Seq::empty()} } }
}

proof fn incorrect_disallowed_nan_choice_is_accepted_by_step()
    ensures float_step(sample(signaling(),one()),FloatOp::MinMax(FloatFormat::F32,FloatMinMax::Max),FloatProfile::Deterministic,Some(negative_canon()))
        != FloatTransition::RejectedChoice,
{
    let s=sample(signaling(),one());lemma_nan_examples();
    lemma_float_step_minmax(s,FloatFormat::F32,signaling(),one(),FloatMinMax::Max,FloatProfile::Deterministic,negative_canon());
}

proof fn incorrect_ordinary_profile_requires_positive_nan_sign()
    ensures !minmax_result_allowed(FloatProfile::Ordinary,FloatMinMax::Max,canonical(),one(),negative_canon()),
{ lemma_nan_examples(); }

}
