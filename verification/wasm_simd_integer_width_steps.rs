//! Independent typed source projection for standard SIMD integer width changes.
#[path="wasm_simd_integer_width_ops.rs"]
pub mod wasm_simd_integer_width_ops;
use vstd::prelude::*;
use wasm_simd_integer_width_ops::*;
use wasm_simd_integer_width_ops::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
pub ghost enum WidthInstruction{Extend{w:nat,signed:bool,high:bool},ExtMul{w:nat,signed:bool,high:bool},PairAdd{w:nat,signed:bool},Narrow{w:nat,signed_output:bool}}
pub open spec fn width_instruction_arity(op:WidthInstruction)->nat{match op{WidthInstruction::Extend{..}|WidthInstruction::PairAdd{..}=>1,_=>2}}
pub open spec fn width_instruction_output(s:SimdFrame,op:WidthInstruction)->Option<Seq<u8>>{
    if s.stack.len()<width_instruction_arity(op){None}else{match op{
        WidthInstruction::Extend{w,signed,high}=>match s.stack.last(){SimdOperand::Vector(a)=>vec_width_extend(w,signed,high,a),_=>None},
        WidthInstruction::PairAdd{w,signed}=>match s.stack.last(){SimdOperand::Vector(a)=>vec_width_pairadd(w,signed,a),_=>None},
        WidthInstruction::ExtMul{w,signed,high}=>match(s.stack[(s.stack.len()-2) as int],s.stack.last()){
            (SimdOperand::Vector(a),SimdOperand::Vector(b))=>vec_width_extmul(w,signed,high,a,b),_=>None},
        WidthInstruction::Narrow{w,signed_output}=>match(s.stack[(s.stack.len()-2) as int],s.stack.last()){
            (SimdOperand::Vector(a),SimdOperand::Vector(b))=>vec_width_narrow(w,signed_output,a,b),_=>None},
    }}
}
pub open spec fn width_instruction_next(s:SimdFrame,op:WidthInstruction,out:Seq<u8>)->SimdFrame{
    simd_advance(s,s.stack.subrange(0,(s.stack.len()-width_instruction_arity(op)) as int).push(SimdOperand::Vector(out)))
}
pub open spec fn width_instruction_step(s:SimdFrame,op:WidthInstruction)->SimdTransition{
    match width_instruction_output(s,op){None=>SimdTransition::Invalid,Some(out)=>SimdTransition::Next(width_instruction_next(s,op,out))}
}
pub proof fn lemma_width_instruction_output_valid(s:SimdFrame,op:WidthInstruction)
    ensures width_instruction_output(s,op).is_some()==>s.stack.len()>=width_instruction_arity(op)&&vector_valid(width_instruction_output(s,op).unwrap()),
{}
pub proof fn lemma_width_instruction_success(s:SimdFrame,op:WidthInstruction,out:Seq<u8>)
    requires width_instruction_output(s,op)==Some(out),
    ensures width_instruction_step(s,op)==SimdTransition::Next(width_instruction_next(s,op,out)),vector_valid(out),
        ({let next=width_instruction_next(s,op,out);let n=width_instruction_arity(op);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-n+1&&next.stack.last()==SimdOperand::Vector(out)&&forall |i:int|0<=i<s.stack.len()-n==>#[trigger] next.stack[i]==s.stack[i]}),
{
    lemma_width_instruction_output_valid(s,op);let n=width_instruction_arity(op);let next=width_instruction_next(s,op,out);let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);
    assert forall |i:int|0<=i<s.stack.len()-n implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_width_extend_step(s:SimdFrame,w:nat,signed:bool,high:bool,a:Seq<u8>)
    requires width_change_valid(w),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(a),vector_valid(a),
    ensures width_instruction_step(s,WidthInstruction::Extend{w,signed,high})==SimdTransition::Next(width_instruction_next(s,WidthInstruction::Extend{w,signed,high},vec_width_extend(w,signed,high,a).unwrap())),
{lemma_vec_width_extend_lane(w,signed,high,a,0);lemma_width_instruction_success(s,WidthInstruction::Extend{w,signed,high},vec_width_extend(w,signed,high,a).unwrap());}
pub proof fn lemma_width_pairadd_step(s:SimdFrame,w:nat,signed:bool,a:Seq<u8>)
    requires width_pairwise_valid(w),s.stack.len()>0,s.stack.last()==SimdOperand::Vector(a),vector_valid(a),
    ensures width_instruction_step(s,WidthInstruction::PairAdd{w,signed})==SimdTransition::Next(width_instruction_next(s,WidthInstruction::PairAdd{w,signed},vec_width_pairadd(w,signed,a).unwrap())),
{lemma_vec_width_pairadd_lane(w,signed,a,0);lemma_width_instruction_success(s,WidthInstruction::PairAdd{w,signed},vec_width_pairadd(w,signed,a).unwrap());}
pub proof fn lemma_width_extmul_step(s:SimdFrame,w:nat,signed:bool,high:bool,a:Seq<u8>,b:Seq<u8>)
    requires width_change_valid(w),s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),vector_valid(a),vector_valid(b),
    ensures width_instruction_step(s,WidthInstruction::ExtMul{w,signed,high})==SimdTransition::Next(width_instruction_next(s,WidthInstruction::ExtMul{w,signed,high},vec_width_extmul(w,signed,high,a,b).unwrap())),
{lemma_vec_width_extmul_lane(w,signed,high,a,b,0);lemma_width_instruction_success(s,WidthInstruction::ExtMul{w,signed,high},vec_width_extmul(w,signed,high,a,b).unwrap());}
pub proof fn lemma_width_narrow_step(s:SimdFrame,w:nat,signed_output:bool,a:Seq<u8>,b:Seq<u8>)
    requires width_narrow_valid(w),s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),vector_valid(a),vector_valid(b),
    ensures width_instruction_step(s,WidthInstruction::Narrow{w,signed_output})==SimdTransition::Next(width_instruction_next(s,WidthInstruction::Narrow{w,signed_output},vec_width_narrow(w,signed_output,a,b).unwrap())),
{lemma_vec_width_narrow_lane(w,signed_output,a,b,0);lemma_width_instruction_success(s,WidthInstruction::Narrow{w,signed_output},vec_width_narrow(w,signed_output,a,b).unwrap());}
pub proof fn lemma_width_instruction_invalid(s:SimdFrame,op:WidthInstruction)
    requires width_instruction_output(s,op).is_none(),
    ensures width_instruction_step(s,op)==SimdTransition::Invalid,
{}
}
