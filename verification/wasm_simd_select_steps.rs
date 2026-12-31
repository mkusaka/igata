//! Independent typed vector const, integer splat, shuffle/swizzle and select projection.
#[path="wasm_simd_relaxed_select.rs"]
pub mod wasm_simd_relaxed_select;
use vstd::prelude::*;
use wasm_simd_relaxed_select::*;
use wasm_simd_relaxed_select::wasm_simd_bytes::*;
use wasm_simd_relaxed_select::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub ghost enum SelectInstruction{Const(Seq<u8>),Splat(nat),Shuffle(Seq<u8>),Swizzle,RelaxedSwizzle{det:bool,cfg:RelaxedSelectConfig},BitSelect,RelaxedLaneSelect{det:bool,cfg:RelaxedSelectConfig,w:nat}}
pub open spec fn select_arity(op:SelectInstruction)->nat{match op{SelectInstruction::Const(_)=>0,SelectInstruction::Splat(_)=>1,SelectInstruction::BitSelect|SelectInstruction::RelaxedLaneSelect{..}=>3,_=>2}}
pub open spec fn select_binary_value(op:SelectInstruction,a:Seq<u8>,b:Seq<u8>)->Option<Seq<u8>>{match op{
    SelectInstruction::Shuffle(indices)=>shuffle(a,b,indices),SelectInstruction::Swizzle=>swizzle(a,b),SelectInstruction::RelaxedSwizzle{det,cfg}=>relaxed_swizzle(det,cfg,a,b),_=>None,
}}
pub open spec fn select_ternary_value(op:SelectInstruction,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)->Option<Seq<u8>>{match op{
    SelectInstruction::BitSelect=>bitselect(a,b,c),SelectInstruction::RelaxedLaneSelect{det,cfg,w}=>relaxed_laneselect(det,cfg,w,a,b,c),_=>None,
}}
pub open spec fn select_output(s:SimdFrame,op:SelectInstruction)->Option<Seq<u8>>{
    let n=select_arity(op);let l=s.stack.len();
    if l<n{None}else{match op{
        SelectInstruction::Const(v)=>if vector_valid(v){Some(v)}else{None},
        SelectInstruction::Splat(w)=>if !valid_integer_memory_width(w){None}else{match s.stack.last(){SimdOperand::Int(x)=>match simd_scalar_bits(x,w){Some(raw)=>Some(lane_splat(w,raw)),None=>None},_=>None}},
        SelectInstruction::BitSelect|SelectInstruction::RelaxedLaneSelect{..}=>match(s.stack[(l-3) as int],s.stack[(l-2) as int],s.stack.last()){
            (SimdOperand::Vector(a),SimdOperand::Vector(b),SimdOperand::Vector(c))=>select_ternary_value(op,a,b,c),_=>None},
        _=>match(s.stack[(l-2) as int],s.stack.last()){
            (SimdOperand::Vector(a),SimdOperand::Vector(b))=>select_binary_value(op,a,b),_=>None},
    }}
}
pub open spec fn select_next(s:SimdFrame,op:SelectInstruction,out:Seq<u8>)->SimdFrame{
    simd_advance(s,s.stack.subrange(0,(s.stack.len()-select_arity(op)) as int).push(SimdOperand::Vector(out)))
}
pub open spec fn select_step(s:SimdFrame,op:SelectInstruction)->SimdTransition{
    match select_output(s,op){None=>SimdTransition::Invalid,Some(out)=>SimdTransition::Next(select_next(s,op,out))}
}
pub proof fn lemma_select_output_valid(s:SimdFrame,op:SelectInstruction)
    ensures select_output(s,op).is_some()==>s.stack.len()>=select_arity(op)&&vector_valid(select_output(s,op).unwrap()),
{}
pub proof fn lemma_select_success(s:SimdFrame,op:SelectInstruction,out:Seq<u8>)
    requires select_output(s,op)==Some(out),
    ensures select_step(s,op)==SimdTransition::Next(select_next(s,op,out)),vector_valid(out),
        ({let next=select_next(s,op,out);let n=select_arity(op);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()-n+1&&next.stack.last()==SimdOperand::Vector(out)&&forall |i:int|0<=i<s.stack.len()-n==>#[trigger] next.stack[i]==s.stack[i]}),
{
    lemma_select_output_valid(s,op);let n=select_arity(op);let next=select_next(s,op,out);let prefix=s.stack.subrange(0,(s.stack.len()-n) as int);
    assert forall |i:int|0<=i<s.stack.len()-n implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_select_const_step(s:SimdFrame,v:Seq<u8>)
    requires vector_valid(v),
    ensures select_step(s,SelectInstruction::Const(v))==SimdTransition::Next(select_next(s,SelectInstruction::Const(v),v)),
{lemma_select_success(s,SelectInstruction::Const(v),v);}
pub proof fn lemma_select_splat_step(s:SimdFrame,w:nat,value:Value)
    requires valid_integer_memory_width(w),s.stack.len()>0,s.stack.last()==SimdOperand::Int(value),value_type(value)==simd_scalar_type(w),
    ensures select_step(s,SelectInstruction::Splat(w))==SimdTransition::Next(select_next(s,SelectInstruction::Splat(w),lane_splat(w,simd_scalar_bits(value,w).unwrap()))),
{
    assert(simd_scalar_bits(value,w).is_some());lemma_splat_lane(w,simd_scalar_bits(value,w).unwrap(),0);
    lemma_select_success(s,SelectInstruction::Splat(w),lane_splat(w,simd_scalar_bits(value,w).unwrap()));
}
pub proof fn lemma_select_binary_step(s:SimdFrame,op:SelectInstruction,a:Seq<u8>,b:Seq<u8>,out:Seq<u8>)
    requires select_arity(op)==2,s.stack.len()>=2,s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(a),s.stack.last()==SimdOperand::Vector(b),select_binary_value(op,a,b)==Some(out),
    ensures select_step(s,op)==SimdTransition::Next(select_next(s,op,out)),
{lemma_select_success(s,op,out);}
pub proof fn lemma_select_ternary_step(s:SimdFrame,op:SelectInstruction,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>,out:Seq<u8>)
    requires select_arity(op)==3,s.stack.len()>=3,s.stack[(s.stack.len()-3) as int]==SimdOperand::Vector(a),s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(b),s.stack.last()==SimdOperand::Vector(c),select_ternary_value(op,a,b,c)==Some(out),
    ensures select_step(s,op)==SimdTransition::Next(select_next(s,op,out)),
{lemma_select_success(s,op,out);}
pub proof fn lemma_select_invalid(s:SimdFrame,op:SelectInstruction)
    requires select_output(s,op).is_none(),
    ensures select_step(s,op)==SimdTransition::Invalid,
{}
}
