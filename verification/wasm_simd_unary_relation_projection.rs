//! Reusable proof-only, abstract-store unary vector relation projection.
//! Specific mathematical source operators instantiate supported and allowed.
use vstd::prelude::*;
verus! {
pub ghost struct UnaryRelationFrame<S>{pub pc:nat,pub locals:Seq<Seq<u8>>,pub stack:Seq<Seq<u8>>,pub store:S}
pub ghost enum UnaryRelationStep<S>{Next(UnaryRelationFrame<S>),InvalidShape,OutsideProvenDomain,RejectedChoice}
pub open spec fn unary_relation_arg<S>(s:UnaryRelationFrame<S>)->Option<Seq<u8>>{
    if s.stack.len()==0||s.stack.last().len()!=16{None}else{Some(s.stack.last())}
}
pub open spec fn unary_relation_next<S>(s:UnaryRelationFrame<S>,out:Seq<u8>)->UnaryRelationFrame<S>{
    UnaryRelationFrame{pc:s.pc+1,stack:s.stack.subrange(0,(s.stack.len()-1) as int).push(out),..s}
}
pub open spec fn unary_relation_apply<S>(s:UnaryRelationFrame<S>,supported:spec_fn(Seq<u8>)->bool,allowed:spec_fn(Seq<u8>,Seq<u8>)->bool,out:Seq<u8>)->UnaryRelationStep<S>{
    match unary_relation_arg(s){None=>UnaryRelationStep::InvalidShape,Some(a)=>{
        if !supported(a){UnaryRelationStep::OutsideProvenDomain}
        else if out.len()!=16||!allowed(a,out){UnaryRelationStep::RejectedChoice}
        else{UnaryRelationStep::Next(unary_relation_next(s,out))}
    }}
}
pub proof fn lemma_unary_relation_success<S>(s:UnaryRelationFrame<S>,supported:spec_fn(Seq<u8>)->bool,allowed:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),supported(a),out.len()==16,allowed(a,out),
    ensures unary_relation_apply(s,supported,allowed,out)==UnaryRelationStep::Next(unary_relation_next(s,out)),
        ({let next=unary_relation_next(s,out);next.pc==s.pc+1&&next.locals==s.locals&&next.store==s.store&&next.stack.len()==s.stack.len()&&next.stack.last()==out&&forall |i:int|0<=i<s.stack.len()-1==>#[trigger] next.stack[i]==s.stack[i]}),
{
    let next=unary_relation_next(s,out);let prefix=s.stack.subrange(0,(s.stack.len()-1) as int);
    assert forall |i:int|0<=i<s.stack.len()-1 implies #[trigger] next.stack[i]==s.stack[i] by{assert(next.stack[i]==prefix[i]);}
}
pub proof fn lemma_unary_relation_invalid<S>(s:UnaryRelationFrame<S>,supported:spec_fn(Seq<u8>)->bool,allowed:spec_fn(Seq<u8>,Seq<u8>)->bool,out:Seq<u8>)
    requires unary_relation_arg(s).is_none(),
    ensures unary_relation_apply(s,supported,allowed,out)==UnaryRelationStep::InvalidShape,
{}
pub proof fn lemma_unary_relation_outside<S>(s:UnaryRelationFrame<S>,supported:spec_fn(Seq<u8>)->bool,allowed:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),!supported(a),
    ensures unary_relation_apply(s,supported,allowed,out)==UnaryRelationStep::OutsideProvenDomain,
{}
pub proof fn lemma_unary_relation_rejected<S>(s:UnaryRelationFrame<S>,supported:spec_fn(Seq<u8>)->bool,allowed:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,out:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),supported(a),out.len()!=16||!allowed(a,out),
    ensures unary_relation_apply(s,supported,allowed,out)==UnaryRelationStep::RejectedChoice,
{}
pub proof fn lemma_unary_relation_distinct<S>(s:UnaryRelationFrame<S>,supported:spec_fn(Seq<u8>)->bool,allowed:spec_fn(Seq<u8>,Seq<u8>)->bool,a:Seq<u8>,x:Seq<u8>,y:Seq<u8>)
    requires unary_relation_arg(s)==Some(a),supported(a),x.len()==16,y.len()==16,x!=y,allowed(a,x),allowed(a,y),
    ensures unary_relation_apply(s,supported,allowed,x)!=unary_relation_apply(s,supported,allowed,y),
{
    lemma_unary_relation_success(s,supported,allowed,a,x);lemma_unary_relation_success(s,supported,allowed,a,y);
    assert(unary_relation_next(s,x).stack.last()!=unary_relation_next(s,y).stack.last());
}
}
