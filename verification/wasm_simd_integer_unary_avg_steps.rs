//! Independent typed projection for standard integer SIMD unary/rounded average.
#[path="wasm_simd_integer_unary_avg.rs"]
pub mod wasm_simd_integer_unary_avg;
use vstd::prelude::*;
use wasm_simd_integer_unary_avg::*;
use wasm_simd_integer_unary_avg::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
pub ghost enum UnaryAvgInstruction{Unary{w:nat,op:StdLaneUnary},Avg{w:nat}}
pub open spec fn unary_avg_arity(op:UnaryAvgInstruction)->nat{match op{UnaryAvgInstruction::Unary{..}=>1,_=>2}}
pub open spec fn unary_avg_output(s:SimdFrame,op:UnaryAvgInstruction)->Option<Seq<u8>>{
    if s.stack.len()<unary_avg_arity(op){None}else{match op{
        UnaryAvgInstruction::Unary{w,op:uop}=>match s.stack.last(){SimdOperand::Vector(a)=>vec_std_unary(w,uop,a),_=>None},
        UnaryAvgInstruction::Avg{w}=>match(s.stack[(s.stack.len()-2) as int],s.stack.last()){
            (SimdOperand::Vector(a),SimdOperand::Vector(b))=>vec_std_avg(w,a,b),_=>None},
    }}
}
pub open spec fn unary_avg_next(s:SimdFrame,op:UnaryAvgInstruction,out:Seq<u8>)->SimdFrame{
    simd_advance(s,s.stack.subrange(0,(s.stack.len()-unary_avg_arity(op)) as int).push(SimdOperand::Vector(out)))
}
pub open spec fn unary_avg_step(s:SimdFrame,op:UnaryAvgInstruction)->SimdTransition{
    match unary_avg_output(s,op){None=>SimdTransition::Invalid,Some(out)=>SimdTransition::Next(unary_avg_next(s,op,out))}
}
pub proof fn lemma_unary_avg_output_valid(s:SimdFrame,op:UnaryAvgInstruction)
    ensures unary_avg_output(s,op).is_some()==>s.stack.len()>=unary_avg_arity(op)&&vector_valid(unary_avg_output(s,op).unwrap()),
{}
pub proof fn lemma_unary_avg_success(s:SimdFrame,op:UnaryAvgInstruction,out:Seq<u8>)
    requires unary_avg_output(s,op)==Some(out),
    ensures unary_avg_step(s,op)==SimdTransition::Next(unary_avg_next(s,op,out)),vector_valid(out),
        ({let next=unary_avg_next(s,op,out);let n=unary_avg_arity(op);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-n+1&&next.stack.last()==SimdOperand::Vector(out)&&forall |i:int|0<=i<s.stack.len()-n==>#[trigger] next.stack[i]==s.stack[i]}),
{
    lemma_unary_avg_output_valid(s,op);let n=unary_avg_arity(op);let next=unary_avg_next(s,op,out);let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);
    assert forall |i:int|0<=i<s.stack.len()-n implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_unary_step(s:SimdFrame,w:nat,op:StdLaneUnary,a:Seq<u8>)
    requires std_lane_unary_valid(w,op),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(a),vector_valid(a),
    ensures unary_avg_step(s,UnaryAvgInstruction::Unary{w,op})==SimdTransition::Next(unary_avg_next(s,UnaryAvgInstruction::Unary{w,op},vec_std_unary(w,op,a).unwrap())),
{lemma_vec_std_unary_total(w,op,a);lemma_unary_avg_success(s,UnaryAvgInstruction::Unary{w,op},vec_std_unary(w,op,a).unwrap());}
pub proof fn lemma_avg_step(s:SimdFrame,w:nat,a:Seq<u8>,b:Seq<u8>)
    requires w==1||w==2,s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),vector_valid(a),vector_valid(b),
    ensures unary_avg_step(s,UnaryAvgInstruction::Avg{w})==SimdTransition::Next(unary_avg_next(s,UnaryAvgInstruction::Avg{w},vec_std_avg(w,a,b).unwrap())),
{lemma_vec_std_avg_total(w,a,b);lemma_unary_avg_success(s,UnaryAvgInstruction::Avg{w},vec_std_avg(w,a,b).unwrap());}
pub proof fn lemma_unary_avg_invalid(s:SimdFrame,op:UnaryAvgInstruction)
    requires unary_avg_output(s,op).is_none(),
    ensures unary_avg_step(s,op)==SimdTransition::Invalid,
{}
}
