//! Independent typed source projection of standard v128 bitwise instructions.
#[path="wasm_simd_bitwise.rs"]
pub mod wasm_simd_bitwise;
use vstd::prelude::*;
use wasm_simd_bitwise::*;
use wasm_simd_bitwise::wasm_simd_bytes::*;
verus! {
pub ghost enum BitwiseInstruction{Not,Binary(StdBitwise)}
pub open spec fn bitwise_arity(op:BitwiseInstruction)->nat{match op{BitwiseInstruction::Not=>1,_=>2}}
pub open spec fn bitwise_step_output(s:SimdFrame,op:BitwiseInstruction)->Option<Seq<u8>>{
    let n=bitwise_arity(op);
    if s.stack.len()<n{None}else{match op{
        BitwiseInstruction::Not=>match s.stack.last(){SimdOperand::Vector(a)=>std_vector_not(a),_=>None},
        BitwiseInstruction::Binary(bop)=>match (s.stack[(s.stack.len()-2) as int],s.stack.last()){
            (SimdOperand::Vector(a),SimdOperand::Vector(b))=>std_vector_bitwise(bop,a,b),_=>None,
        },
    }}
}
pub open spec fn bitwise_next(s:SimdFrame,op:BitwiseInstruction,out:Seq<u8>)->SimdFrame{
    simd_advance(s,s.stack.subrange(0,(s.stack.len()-bitwise_arity(op)) as int).push(SimdOperand::Vector(out)))
}
pub open spec fn bitwise_step(s:SimdFrame,op:BitwiseInstruction)->SimdTransition{
    match bitwise_step_output(s,op){None=>SimdTransition::Invalid,Some(out)=>SimdTransition::Next(bitwise_next(s,op,out))}
}
pub proof fn lemma_bitwise_output_valid(s:SimdFrame,op:BitwiseInstruction)
    ensures bitwise_step_output(s,op).is_some()==>vector_valid(bitwise_step_output(s,op).unwrap())&&s.stack.len()>=bitwise_arity(op),
{}
pub proof fn lemma_bitwise_success(s:SimdFrame,op:BitwiseInstruction,out:Seq<u8>)
    requires bitwise_step_output(s,op)==Some(out),
    ensures bitwise_step(s,op)==SimdTransition::Next(bitwise_next(s,op,out)),vector_valid(out),
        ({let next=bitwise_next(s,op,out);let n=bitwise_arity(op);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-n+1&&
            next.stack.last()==SimdOperand::Vector(out)&&forall |i:int|0<=i<s.stack.len()-n==>#[trigger] next.stack[i]==s.stack[i]}),
{
    lemma_bitwise_output_valid(s,op);let n=bitwise_arity(op);let next=bitwise_next(s,op,out);let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);
    assert forall |i:int|0<=i<s.stack.len()-n implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_bitwise_not_step(s:SimdFrame,a:Seq<u8>)
    requires s.stack.len()>0,s.stack.last()==SimdOperand::Vector(a),vector_valid(a),
    ensures bitwise_step(s,BitwiseInstruction::Not)==SimdTransition::Next(bitwise_next(s,BitwiseInstruction::Not,std_vector_not(a).unwrap())),
{
    lemma_std_vector_not(a);lemma_bitwise_success(s,BitwiseInstruction::Not,std_vector_not(a).unwrap());
}
pub proof fn lemma_bitwise_binary_step(s:SimdFrame,op:StdBitwise,a:Seq<u8>,b:Seq<u8>)
    requires s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),vector_valid(a),vector_valid(b),
    ensures bitwise_step(s,BitwiseInstruction::Binary(op))==SimdTransition::Next(bitwise_next(s,BitwiseInstruction::Binary(op),std_vector_bitwise(op,a,b).unwrap())),
{
    lemma_std_vector_bitwise(op,a,b);lemma_bitwise_success(s,BitwiseInstruction::Binary(op),std_vector_bitwise(op,a,b).unwrap());
}
pub proof fn lemma_bitwise_invalid(s:SimdFrame,op:BitwiseInstruction)
    requires bitwise_step_output(s,op).is_none(),
    ensures bitwise_step(s,op)==SimdTransition::Invalid,
{}
}
