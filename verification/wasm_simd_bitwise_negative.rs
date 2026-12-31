//! False standard v128 bytewise result contracts.
mod wasm_simd_bitwise;
use vstd::prelude::*;
use wasm_simd_bitwise::*;
use wasm_simd_bitwise::wasm_simd_bytes::*;
verus! {
proof fn incorrect_not_double_changes_value(a:Seq<u8>)
    requires vector_valid(a),
    ensures std_vector_not(std_vector_not(a).unwrap())!=Some(a),
{lemma_std_vector_not(a);}
proof fn incorrect_andnot_equals_and(a:Seq<u8>,b:Seq<u8>,i:int)
    requires vector_valid(a),vector_valid(b),0<=i<16,a[i]==255u8,b[i]==255u8,
    ensures std_vector_bitwise(StdBitwise::AndNot,a,b)==std_vector_bitwise(StdBitwise::And,a,b),
{lemma_std_vector_bitwise(StdBitwise::AndNot,a,b);lemma_std_vector_bitwise(StdBitwise::And,a,b);let x=a[i];let y=b[i];assert(x& !y==0u8&&x&y==255u8)by(bit_vector)requires x==255u8,y==255u8;}
proof fn incorrect_and_self_changes_value(a:Seq<u8>)
    requires vector_valid(a),
    ensures std_vector_bitwise(StdBitwise::And,a,a)!=Some(a),
{lemma_std_bitwise_self(a);}
proof fn incorrect_xor_self_keeps_nonzero(a:Seq<u8>,i:int)
    requires vector_valid(a),0<=i<16,a[i]!=0u8,
    ensures std_vector_bitwise(StdBitwise::Xor,a,a)==Some(a),
{lemma_std_bitwise_self(a);let z=Seq::new(16,|j:int|0u8);assert(z[i]==0u8);}
proof fn incorrect_de_morgan_violates_equivalence(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures std_vector_not(std_vector_bitwise(StdBitwise::And,a,b).unwrap())!=std_vector_bitwise(StdBitwise::Or,std_vector_not(a).unwrap(),std_vector_not(b).unwrap()),
{lemma_std_bitwise_de_morgan(a,b);}
proof fn incorrect_bitwise_invalid_size_accepted(a:Seq<u8>,b:Seq<u8>,op:StdBitwise)
    requires !vector_valid(a)||!vector_valid(b),
    ensures std_vector_bitwise(op,a,b).is_some(),
{}
}
