//! Independent standard v128 bitwise not/and/or/xor/andnot source values.
#[path="wasm_simd_bytes.rs"]
pub mod wasm_simd_bytes;
use vstd::prelude::*;
use wasm_simd_bytes::*;
verus! {
pub ghost enum StdBitwise{And,Or,Xor,AndNot}
pub open spec fn std_bitwise_byte(op:StdBitwise,a:u8,b:u8)->u8{
    match op{StdBitwise::And=>a&b,StdBitwise::Or=>a|b,StdBitwise::Xor=>a^b,StdBitwise::AndNot=>a&!b}
}
pub open spec fn std_vector_not(a:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a){None}else{Some(Seq::new(16,|j:int|!a[j]))}
}
pub open spec fn std_vector_bitwise(op:StdBitwise,a:Seq<u8>,b:Seq<u8>)->Option<Seq<u8>>{
    if !vector_valid(a)||!vector_valid(b){None}else{Some(Seq::new(16,|j:int|std_bitwise_byte(op,a[j],b[j])))}
}
pub proof fn lemma_std_vector_not(a:Seq<u8>)
    requires vector_valid(a),
    ensures std_vector_not(a).is_some(),vector_valid(std_vector_not(a).unwrap()),
        forall |j:int|0<=j<16==>#[trigger] std_vector_not(a).unwrap()[j]==!a[j],
        std_vector_not(std_vector_not(a).unwrap())==Some(a),
{
    let b=std_vector_not(a).unwrap();let c=std_vector_not(b).unwrap();
    assert(c =~= a)by{assert forall |j:int|0<=j<16 implies c[j]==#[trigger] a[j] by{
        let x=a[j];assert(b[j]==!x&&c[j]==!b[j]);assert(!(!x)==x)by(bit_vector);
    }}
}
pub proof fn lemma_std_vector_bitwise(op:StdBitwise,a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures std_vector_bitwise(op,a,b).is_some(),vector_valid(std_vector_bitwise(op,a,b).unwrap()),
        forall |j:int|0<=j<16==>#[trigger] std_vector_bitwise(op,a,b).unwrap()[j]==std_bitwise_byte(op,a[j],b[j]),
{}
pub proof fn lemma_std_andnot_composition(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures std_vector_bitwise(StdBitwise::AndNot,a,b)==std_vector_bitwise(StdBitwise::And,a,std_vector_not(b).unwrap()),
{
    lemma_std_vector_not(b);let neg=std_vector_not(b).unwrap();let x=std_vector_bitwise(StdBitwise::AndNot,a,b).unwrap();let y=std_vector_bitwise(StdBitwise::And,a,neg).unwrap();
    assert(x =~= y)by{assert forall |j:int|0<=j<16 implies x[j]==#[trigger] y[j] by{assert(neg[j]==!b[j]);}}
}
pub proof fn lemma_std_bitwise_self(a:Seq<u8>)
    requires vector_valid(a),
    ensures std_vector_bitwise(StdBitwise::And,a,a)==Some(a),std_vector_bitwise(StdBitwise::Or,a,a)==Some(a),
        std_vector_bitwise(StdBitwise::Xor,a,a)==Some(Seq::new(16,|j:int|0u8)),std_vector_bitwise(StdBitwise::AndNot,a,a)==Some(Seq::new(16,|j:int|0u8)),
{
    let p=std_vector_bitwise(StdBitwise::And,a,a).unwrap();let q=std_vector_bitwise(StdBitwise::Or,a,a).unwrap();
    let x=std_vector_bitwise(StdBitwise::Xor,a,a).unwrap();let y=std_vector_bitwise(StdBitwise::AndNot,a,a).unwrap();let z=Seq::new(16,|j:int|0u8);
    assert forall |j:int|0<=j<16 implies p[j]==#[trigger] a[j]&&q[j]==a[j]&&x[j]==0u8&&y[j]==0u8 by{
        let v=a[j];assert(v&v==v&&v|v==v&&v^v==0u8&&v&!v==0u8)by(bit_vector);
    }
    assert(p =~= a&&q =~= a&&x =~= z&&y =~= z);
}
pub proof fn lemma_std_bitwise_de_morgan(a:Seq<u8>,b:Seq<u8>)
    requires vector_valid(a),vector_valid(b),
    ensures std_vector_not(std_vector_bitwise(StdBitwise::And,a,b).unwrap())==std_vector_bitwise(StdBitwise::Or,std_vector_not(a).unwrap(),std_vector_not(b).unwrap()),
{
    let p=std_vector_not(std_vector_bitwise(StdBitwise::And,a,b).unwrap()).unwrap();
    let q=std_vector_bitwise(StdBitwise::Or,std_vector_not(a).unwrap(),std_vector_not(b).unwrap()).unwrap();
    assert(p =~= q)by{assert forall |j:int|0<=j<16 implies p[j]==#[trigger] q[j] by{
        let x=a[j];let y=b[j];assert(!(x&y)==(!x|!y))by(bit_vector);
    }}
}
}
