mod wasm_simd_float_unique_ordinary;
use vstd::prelude::*;
use wasm_simd_float_unique_ordinary::*;
use wasm_simd_float_unique_ordinary::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::*;
use wasm_simd_float_unique_ordinary::wasm_simd_float_unique::wasm_simd_float::wasm_float_arithmetic_total::wasm_float_rounding::wasm_float_numeric::wasm_float_bits::*;
verus! {
proof fn incorrect_ordinary_non_nan_whole_vector_can_differ(fmt:FloatFormat,op:FloatArithmetic,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires ordinary_unique_pre(fmt,op,a,b,out),
    ensures !ordinary_unique_eq(fmt,op,a,b,out),
{
    lemma_ordinary_unique_wrapped(fmt,op,a,b,out);
}
}
