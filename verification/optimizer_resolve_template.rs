//! Exact executable Reduction::resolve body over projected Value tokens.
use vstd::prelude::*;
verus! {

#[derive(Clone,Copy)]
enum Value {Slot(usize), Word(usize), Bits(u64), Term(u64), Choice(u64), WordChoice(u64)}
#[derive(Clone,Copy)]
enum Reduction {Constant(u64), Pass{right:bool,word:bool}}

spec fn valid_value(v:Value,slots:Seq<u64>)->bool {
    match v {Value::Slot(i)|Value::Word(i)=>i<slots.len(),_=>true}
}
spec fn word(v:u64)->u64 {v as u32 as u64}
spec fn value_eval(v:Value,slots:Seq<u64>,token:spec_fn(u64)->u64)->u64 {
    match v {
        Value::Slot(i)=>slots[i as int],Value::Word(i)=>word(slots[i as int]),
        Value::Bits(n)=>n,Value::Term(n)|Value::Choice(n)=>token(n),Value::WordChoice(n)=>word(token(n)),
    }
}
// Read sets of text tokens are supplied explicitly by the separately
// established pure-term/source correspondence.
spec fn value_reads(v:Value,reads:spec_fn(u64)->Set<nat>)->Set<nat> {
    match v {
       Value::Slot(i)|Value::Word(i)=>Set::<nat>::empty().insert(i as nat),
       Value::Bits(_)=>Set::<nat>::empty(),
       Value::Term(n)|Value::Choice(n)|Value::WordChoice(n)=>reads(n),
    }
}
spec fn resolve_reads(r:Reduction,lhs:Value,rhs:Value,reads:spec_fn(u64)->Set<nat>)->Set<nat> {
    match r {Reduction::Constant(_)=>Set::<nat>::empty(),Reduction::Pass{right,..}=>value_reads(if right{rhs}else{lhs},reads)}
}
spec fn term_word_precondition(r:Reduction,lhs:Value,rhs:Value,token:spec_fn(u64)->u64)->bool {
    match r {
        Reduction::Pass{right,word:true}=>match if right{rhs}else{lhs}{
            Value::Term(n)=>token(n)==word(token(n)),_=>true,
        },_=>true
    }
}
spec fn resolve_eval(r:Reduction,lhs:Value,rhs:Value,slots:Seq<u64>,token:spec_fn(u64)->u64)->u64 {
    match r {Reduction::Constant(n)=>n,Reduction::Pass{right,word:w}=>{
        let v=value_eval(if right{rhs}else{lhs},slots,token);
        if w{word(v)}else{v}
    }}
}

impl Reduction {
    fn resolve(self,lhs:Value,rhs:Value,Ghost(slots):Ghost<Seq<u64>>,Ghost(token):Ghost<spec_fn(u64)->u64>,Ghost(reads):Ghost<spec_fn(u64)->Set<nat>>)->(out:Value)
        requires valid_value(lhs,slots),valid_value(rhs,slots),term_word_precondition(self,lhs,rhs,token),
        ensures valid_value(out,slots),value_eval(out,slots,token)==resolve_eval(self,lhs,rhs,slots,token),
            value_reads(out,reads)==resolve_reads(self,lhs,rhs,reads),
    @BODY@
}

}
