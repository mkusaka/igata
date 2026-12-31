//! Generic independent finite first-failure source fold.
//! State, operation, and failure are abstract; no native/FS/runtime claim.
use vstd::prelude::*;
verus! {
pub ghost enum GenericStep<S,E>{Next(S),Fail(E)}
pub ghost enum GenericRun<S,E>{Done(S),Failure{at:nat,before:S,reason:E}}
pub open spec fn generic_run<S,O,E>(step:spec_fn(S,O)->GenericStep<S,E>,s:S,ops:Seq<O>,index:nat)->GenericRun<S,E>
    decreases ops.len(),
{
    if ops.len()==0{GenericRun::Done(s)}else{match step(s,ops[0]){
        GenericStep::Next(t)=>generic_run(step,t,ops.subrange(1,ops.len() as int),index+1),
        GenericStep::Fail(reason)=>GenericRun::Failure{at:index,before:s,reason},
    }}
}
pub open spec fn generic_continue<S,O,E>(step:spec_fn(S,O)->GenericStep<S,E>,r:GenericRun<S,E>,right:Seq<O>,next:nat)->GenericRun<S,E>{
    match r{GenericRun::Done(t)=>generic_run(step,t,right,next),_=>r}
}
pub open spec fn generic_shift<S,E>(r:GenericRun<S,E>,delta:nat)->GenericRun<S,E>{
    match r{GenericRun::Done(_)=>r,GenericRun::Failure{at,before,reason}=>GenericRun::Failure{at:at+delta,before,reason}}
}
pub proof fn lemma_generic_shift<S,O,E>(step:spec_fn(S,O)->GenericStep<S,E>,s:S,ops:Seq<O>,index:nat,delta:nat)
    ensures generic_run(step,s,ops,index+delta)==generic_shift(generic_run(step,s,ops,index),delta),
    decreases ops.len(),
{
    if ops.len()>0{match step(s,ops[0]){
        GenericStep::Next(t)=>{lemma_generic_shift(step,t,ops.subrange(1,ops.len() as int),index+1,delta);},
        _=>{},
    }}
}
pub proof fn lemma_generic_concat<S,O,E>(step:spec_fn(S,O)->GenericStep<S,E>,s:S,left:Seq<O>,right:Seq<O>,index:nat)
    ensures generic_run(step,s,left+right,index)==generic_continue(step,generic_run(step,s,left,index),right,index+left.len()),
    decreases left.len(),
{
    let all=left+right;
    if left.len()==0{assert(all =~= right);}else{
        let tail=left.subrange(1,left.len() as int);
        assert(all[0]==left[0]);
        assert(all.subrange(1,all.len() as int) =~= tail+right);
        match step(s,left[0]){
            GenericStep::Next(t)=>{
                lemma_generic_concat(step,t,tail,right,index+1);
                assert(index+1+tail.len()==index+left.len());
            },_=>{},
        }
    }
}
pub proof fn lemma_generic_failure_exact<S,O,E>(step:spec_fn(S,O)->GenericStep<S,E>,s:S,ops:Seq<O>,index:nat,at:nat,before:S,reason:E)
    requires generic_run(step,s,ops,index)==(GenericRun::Failure{at,before,reason}),
    ensures index<=at<index+ops.len(),
        generic_run(step,s,ops.subrange(0,(at-index) as int),index)==GenericRun::Done(before),
        step(before,ops[(at-index) as int])==GenericStep::Fail(reason),
    decreases ops.len(),
{
    assert(ops.len()>0);let op=ops[0];let tail=ops.subrange(1,ops.len() as int);
    match step(s,op){
        GenericStep::Next(mid)=>{
            lemma_generic_failure_exact(step,mid,tail,index+1,at,before,reason);
            let k=(at-index) as int;
            assert(0<k<ops.len());
            let pre=ops.subrange(0,k);let tailpre=tail.subrange(0,k-1);
            assert(pre[0]==op);
            assert(pre.subrange(1,pre.len() as int) =~= tailpre);
            assert(generic_run(step,s,pre,index)==generic_run(step,mid,tailpre,index+1));
            assert(tail[k-1]==ops[k]);
        },
        GenericStep::Fail(r)=>{
            assert(at==index&&before==s&&reason==r);
            assert(ops.subrange(0,0) =~= Seq::<O>::empty());
        },
    }
}
pub proof fn lemma_generic_right_failure<S,O,E>(step:spec_fn(S,O)->GenericStep<S,E>,s:S,left:Seq<O>,right:Seq<O>,index:nat,mid:S,at:nat,before:S,reason:E)
    requires generic_run(step,s,left,index)==GenericRun::Done(mid),generic_run(step,mid,right,0)==(GenericRun::Failure{at,before,reason}),
    ensures at<right.len(),
        generic_run(step,s,left+right,index)==(GenericRun::Failure{at:index+left.len()+at,before,reason}),
        generic_run(step,s,left+right.subrange(0,at as int),index)==GenericRun::Done(before),
        step(before,right[at as int])==GenericStep::Fail(reason),
{
    lemma_generic_failure_exact(step,mid,right,0,at,before,reason);
    lemma_generic_concat(step,s,left,right,index);
    lemma_generic_shift(step,mid,right,0,index+left.len());
    let pre=right.subrange(0,at as int);
    lemma_generic_concat(step,s,left,pre,index);
    lemma_generic_shift(step,mid,pre,0,index+left.len());
}
pub ghost enum ToyFoldOp{Add(nat),Stop(nat)}
pub open spec fn toy_fold_step(s:nat,op:ToyFoldOp)->GenericStep<nat,nat>{
    match op{ToyFoldOp::Add(v)=>GenericStep::Next(s+v),ToyFoldOp::Stop(r)=>GenericStep::Fail(r)}
}
pub open spec fn toy_fold_function()->spec_fn(nat,ToyFoldOp)->GenericStep<nat,nat>{|s:nat,o:ToyFoldOp|toy_fold_step(s,o)}
pub open spec fn toy_fold_left()->Seq<ToyFoldOp>{seq![ToyFoldOp::Add(7)]}
pub open spec fn toy_fold_right()->Seq<ToyFoldOp>{seq![ToyFoldOp::Stop(9)]}
pub open spec fn toy_fold_suffix()->Seq<ToyFoldOp>{seq![ToyFoldOp::Add(100)]}
pub proof fn lemma_toy_fold_witness()
    ensures generic_run(toy_fold_function(),3,toy_fold_left(),10)==GenericRun::<nat,nat>::Done(10),
        generic_run(toy_fold_function(),10,toy_fold_right(),0)==(GenericRun::<nat,nat>::Failure{at:0,before:10,reason:9}),
        generic_run(toy_fold_function(),3,toy_fold_left()+toy_fold_right(),10)==(GenericRun::<nat,nat>::Failure{at:11,before:10,reason:9}),
        generic_run(toy_fold_function(),3,(toy_fold_left()+toy_fold_right())+toy_fold_suffix(),10)==(GenericRun::<nat,nat>::Failure{at:11,before:10,reason:9}),
{
    let step=toy_fold_function();let l=toy_fold_left();let r=toy_fold_right();
    assert(l.subrange(1,1) =~= Seq::<ToyFoldOp>::empty());
    reveal_with_fuel(generic_run,2);
    lemma_generic_right_failure(step,3,l,r,10,10,0,10,9);
    lemma_generic_concat(step,3,l+r,toy_fold_suffix(),10);
}
}
