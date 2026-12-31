//! False projected-relation controls (not production runtime mutants).
mod wasm_simd_relaxed_int_steps;
use vstd::prelude::*;
use wasm_simd_relaxed_int_steps::*;
use wasm_simd_relaxed_int_steps::wasm_simd_standard_dot::wasm_simd_relaxed_dot_add::wasm_simd_relaxed_dot_pair::wasm_simd_relaxed_q15::wasm_simd_integer::wasm_simd_bytes::*;
verus! {
proof fn incorrect_three_args_reversed(s:SimdFrame,a:Seq<u8>,b:Seq<u8>,c:Seq<u8>)
    requires s.stack.len()>=3,s.stack[(s.stack.len()-3) as int]==SimdOperand::Vector(a),s.stack[(s.stack.len()-2) as int]==SimdOperand::Vector(b),s.stack.last()==SimdOperand::Vector(c),
        vector_valid(a),vector_valid(b),vector_valid(c),a!=c,
    ensures simd_pure_args(s,3)==Some(seq![c,b,a]),
{lemma_simd_three_args_exact(s,a,b,c);assert(seq![a,b,c][0]==a&&seq![c,b,a][0]==c);}
proof fn incorrect_relation_success_keeps_pc(s:SimdFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires simd_pure_shape(s,n),vector_valid(out),r(simd_pure_args(s,n).unwrap(),out),
    ensures match simd_pure_apply(s,n,r,out){PureSimdRelationStep::Next(next)=>next.pc==s.pc,_=>false},
{lemma_simd_pure_success(s,n,r,out);}
proof fn incorrect_relation_success_changes_store(s:SimdFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires simd_pure_shape(s,n),vector_valid(out),r(simd_pure_args(s,n).unwrap(),out),
    ensures match simd_pure_apply(s,n,r,out){PureSimdRelationStep::Next(next)=>next.store!=s.store,_=>false},
{lemma_simd_pure_success(s,n,r,out);}
proof fn incorrect_relation_success_changes_locals(s:SimdFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires simd_pure_shape(s,n),vector_valid(out),r(simd_pure_args(s,n).unwrap(),out),
    ensures match simd_pure_apply(s,n,r,out){PureSimdRelationStep::Next(next)=>next.locals!=s.locals,_=>false},
{lemma_simd_pure_success(s,n,r,out);}
proof fn incorrect_relation_success_discards_prefix(s:SimdFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>,i:int)
    requires simd_pure_shape(s,n),vector_valid(out),r(simd_pure_args(s,n).unwrap(),out),0<=i<s.stack.len()-n,
    ensures match simd_pure_apply(s,n,r,out){PureSimdRelationStep::Next(next)=>next.stack[i]!=s.stack[i],_=>false},
{lemma_simd_pure_success(s,n,r,out);}
proof fn incorrect_relation_invalid_shape_is_rejected_output(s:SimdFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires n==0||n>3||s.stack.len()<n,
    ensures simd_pure_apply(s,n,r,out)==PureSimdRelationStep::RejectedOutput,
{lemma_simd_pure_wrong_arity(s,n,r,out);}
proof fn incorrect_relation_wrong_operand_not_invalid(s:SimdFrame,n:nat,i:int,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires 1<=n<=3,s.stack.len()>=n,0<=i<n,!valid_vector_operand(s.stack[(s.stack.len()-n) as int+i]),
    ensures simd_pure_apply(s,n,r,out)!=PureSimdRelationStep::InvalidShape,
{lemma_simd_pure_wrong_operand(s,n,i,r,out);}
proof fn incorrect_relation_rejected_output_is_invalid_shape(s:SimdFrame,n:nat,r:spec_fn(Seq<Seq<u8>>,Seq<u8>)->bool,out:Seq<u8>)
    requires simd_pure_shape(s,n),!vector_valid(out)||!r(simd_pure_args(s,n).unwrap(),out),
    ensures simd_pure_apply(s,n,r,out)==PureSimdRelationStep::InvalidShape,
{lemma_simd_pure_reject_output(s,n,r,out);}
}
