//! False reusable generic unary-relation projection contracts.
mod wasm_simd_unary_relation_projection;
use vstd::prelude::*;
use wasm_simd_unary_relation_projection::*;
verus! {
proof fn incorrect_unary_relation_keeps_pc<S>(s:UnaryRelationFrame<S>,p:spec_fn(Seq<u8>)->bool,r:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),p(a),out.len()==16,r(a,out),
    ensures unary_relation_next(s,out).pc==s.pc,
{lemma_unary_relation_success(s,p,r,a,out);}
proof fn incorrect_unary_relation_changes_store<S>(s:UnaryRelationFrame<S>,p:spec_fn(Seq<u8>)->bool,r:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),p(a),out.len()==16,r(a,out),
    ensures unary_relation_next(s,out).store!=s.store,
{lemma_unary_relation_success(s,p,r,a,out);}
proof fn incorrect_unary_relation_changes_locals<S>(s:UnaryRelationFrame<S>,p:spec_fn(Seq<u8>)->bool,r:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),p(a),out.len()==16,r(a,out),
    ensures unary_relation_next(s,out).locals!=s.locals,
{lemma_unary_relation_success(s,p,r,a,out);}
proof fn incorrect_unary_relation_discards_prefix<S>(s:UnaryRelationFrame<S>,p:spec_fn(Seq<u8>)->bool,r:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>,i:int)
    requires unary_relation_arg(s)==Some(a),p(a),out.len()==16,r(a,out),0<=i<s.stack.len()-1,
    ensures unary_relation_next(s,out).stack[i]!=s.stack[i],
{lemma_unary_relation_success(s,p,r,a,out);}
proof fn incorrect_unary_relation_outside_is_invalid<S>(s:UnaryRelationFrame<S>,p:spec_fn(Seq<u8>)->bool,r:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),!p(a),
    ensures unary_relation_apply(s,p,r,out)==UnaryRelationStep::InvalidShape,
{lemma_unary_relation_outside(s,p,r,a,out);}
proof fn incorrect_unary_relation_rejected_is_outside<S>(s:UnaryRelationFrame<S>,p:spec_fn(Seq<u8>)->bool,r:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),p(a),out.len()!=16||!r(a,out),
    ensures unary_relation_apply(s,p,r,out)==UnaryRelationStep::OutsideProvenDomain,
{lemma_unary_relation_rejected(s,p,r,a,out);}
proof fn incorrect_unary_relation_invalid_is_rejected<S>(s:UnaryRelationFrame<S>,p:spec_fn(Seq<u8>)->bool,r:spec_fn(Seq<u8>,Seq<u8>)->bool,out:Seq<u8>)
    requires unary_relation_arg(s).is_none(),
    ensures unary_relation_apply(s,p,r,out)==UnaryRelationStep::RejectedChoice,
{lemma_unary_relation_invalid(s,p,r,out);}
proof fn incorrect_unary_relation_erases_choices<S>(s:UnaryRelationFrame<S>,p:spec_fn(Seq<u8>)->bool,r:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,x:Seq<u8>,y:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),p(a),x.len()==16,y.len()==16,x!=y,r(a,x),r(a,y),
    ensures unary_relation_apply(s,p,r,x)==unary_relation_apply(s,p,r,y),
{lemma_unary_relation_distinct(s,p,r,a,x,y);}
}
