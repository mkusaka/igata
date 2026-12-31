use vstd::prelude::*;
verus! {
pub enum Pure { Literal(u64),Copy(int),Add32(int,int),Add64(int,int) }
pub type Instruction=(int,Pure);
pub type Ssa=(Seq<u64>,Seq<int>,Seq<bool>); // immutable values, slot->version, touched slots
pub type Context=(u64,int,bool); // external precharged fuel, PC, barrier marker; abstract unchanged

pub open spec fn low32_add(a:u64,b:u64)->u64 {
    ((a as int + b as int) % 4294967296) as u64
}
pub open spec fn wrap64_add(a:u64,b:u64)->u64 {
    ((a as int + b as int) % 18446744073709551616) as u64
}
pub open spec fn valid_expr(e:Pure,n:nat)->bool {
    match e {
        Pure::Literal(_) => true,
        Pure::Copy(i) => 0<=i<n,
        Pure::Add32(i,j) | Pure::Add64(i,j) => 0<=i<n && 0<=j<n,
    }
}
pub open spec fn valid_instruction(ins:Instruction,n:nat)->bool {
    0<=ins.0<n && valid_expr(ins.1,n)
}
pub open spec fn eval(frame:Seq<u64>,e:Pure)->u64 {
    match e {
        Pure::Literal(x) => x,
        Pure::Copy(i) => frame[i],
        Pure::Add32(i,j) => low32_add(frame[i],frame[j]),
        Pure::Add64(i,j) => wrap64_add(frame[i],frame[j]),
    }
}
pub open spec fn sequential(frame:Seq<u64>,ops:Seq<Instruction>,k:nat)->Seq<u64>
    decreases k
{
    if k==0 { frame }
    else {
        let old=sequential(frame,ops,(k-1) as nat);
        let ins=ops[(k-1) as int];old.update(ins.0,eval(old,ins.1))
    }
}
pub open spec fn initial(frame:Seq<u64>)->Ssa {
    (frame,Seq::new(frame.len(),|i:int| i),Seq::new(frame.len(),|i:int| false))
}
pub open spec fn valid_version(s:Ssa,i:int)->bool { 0<=s.1[i]<s.0.len() }
pub open spec fn read(s:Ssa,i:int)->u64 { s.0[s.1[i]] }
pub open spec fn same_read(s:Ssa,frame:Seq<u64>,i:int)->bool {
    valid_version(s,i) && read(s,i)==frame[i]
}
pub open spec fn state_ok(s:Ssa,frame:Seq<u64>)->bool {
    s.1.len()==frame.len() && s.2.len()==frame.len() &&
    (forall|i:int| 0<=i<frame.len() ==> #[trigger] same_read(s,frame,i))
}
pub open spec fn unmarked(s:Ssa,i:int)->bool { !s.2[i] }
pub proof fn lemma_initial(frame:Seq<u64>)
    ensures state_ok(initial(frame),frame),
        forall|i:int| 0<=i<frame.len() ==> #[trigger] unmarked(initial(frame),i)
{
    let s=initial(frame);
    assert forall|i:int| 0<=i<frame.len() implies #[trigger] same_read(s,frame,i) by {
        assert(s.1[i]==i);
    }
    assert forall|i:int| 0<=i<frame.len() implies #[trigger] unmarked(s,i) by {
        assert(s.2[i]==false);
    }
}
pub open spec fn eval_versioned(s:Ssa,e:Pure)->u64 {
    match e {
        Pure::Literal(x) => x,
        Pure::Copy(i) => read(s,i),
        Pure::Add32(i,j) => low32_add(read(s,i),read(s,j)),
        Pure::Add64(i,j) => wrap64_add(read(s,i),read(s,j)),
    }
}
pub proof fn lemma_eval(s:Ssa,frame:Seq<u64>,e:Pure)
    requires state_ok(s,frame),valid_expr(e,frame.len())
    ensures eval_versioned(s,e)==eval(frame,e)
{
    match e {
        Pure::Literal(_) => {}
        Pure::Copy(i) => { assert(same_read(s,frame,i)); }
        Pure::Add32(i,j) | Pure::Add64(i,j) => {
            assert(same_read(s,frame,i));assert(same_read(s,frame,j));
        }
    }
}
pub open spec fn advance(s:Ssa,ins:Instruction)->Ssa {
    (s.0.push(eval_versioned(s,ins.1)),s.1.update(ins.0,s.0.len() as int),s.2.update(ins.0,true))
}
pub open spec fn old_version(a:Ssa,b:Ssa,i:int)->bool { a.0[i]==b.0[i] }
pub proof fn lemma_step(s:Ssa,frame:Seq<u64>,ins:Instruction)
    requires state_ok(s,frame),valid_instruction(ins,frame.len())
    ensures state_ok(advance(s,ins),frame.update(ins.0,eval(frame,ins.1))),
        advance(s,ins).0.len()==s.0.len()+1,
        forall|i:int| 0<=i<s.0.len() ==> #[trigger] old_version(s,advance(s,ins),i)
{
    lemma_eval(s,frame,ins.1);
    let next=advance(s,ins);let target=frame.update(ins.0,eval(frame,ins.1));
    assert forall|i:int| 0<=i<frame.len() implies #[trigger] same_read(next,target,i) by {
        if i==ins.0 {
            assert(next.1[i]==s.0.len());assert(next.0[next.1[i]]==eval_versioned(s,ins.1));
        } else {
            assert(same_read(s,frame,i));assert(next.1[i]==s.1[i]);
            assert(next.0[next.1[i]]==s.0[s.1[i]]);
        }
    }
    assert forall|i:int| 0<=i<s.0.len() implies #[trigger] old_version(s,next,i) by {}
}
pub open spec fn touched(ops:Seq<Instruction>,k:nat,i:int)->bool
    decreases k
{
    if k==0 { false } else { touched(ops,(k-1) as nat,i) || ops[(k-1) as int].0==i }
}
pub open spec fn touch_match(s:Ssa,ops:Seq<Instruction>,k:nat,i:int)->bool {
    s.2[i]==touched(ops,k,i)
}
pub open spec fn versioned(frame:Seq<u64>,ops:Seq<Instruction>,k:nat)->Ssa
    decreases k
{
    if k==0 { initial(frame) }
    else { advance(versioned(frame,ops,(k-1) as nat),ops[(k-1) as int]) }
}
pub open spec fn untouched_equiv(frame:Seq<u64>,ops:Seq<Instruction>,k:nat,i:int)->bool {
    !touched(ops,k,i) ==> sequential(frame,ops,k)[i]==frame[i]
}
pub proof fn lemma_run(frame:Seq<u64>,ops:Seq<Instruction>,k:nat)
    requires k<=ops.len(),ops.len()<=16,
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_instruction(ops[i],frame.len())
    ensures sequential(frame,ops,k).len()==frame.len(),
        state_ok(versioned(frame,ops,k),sequential(frame,ops,k)),
        versioned(frame,ops,k).0.len()==frame.len()+k,
        forall|i:int| 0<=i<frame.len() ==> #[trigger] touch_match(versioned(frame,ops,k),ops,k,i),
        forall|i:int| 0<=i<frame.len() ==> #[trigger] untouched_equiv(frame,ops,k,i)
    decreases k
{
    if k==0 {
        lemma_initial(frame);
        assert forall|i:int| 0<=i<frame.len() implies #[trigger] touch_match(initial(frame),ops,k,i) by {
            assert(initial(frame).2[i]==false);
        }
        assert forall|i:int| 0<=i<frame.len() implies #[trigger] untouched_equiv(frame,ops,k,i) by {}
    } else {
        let p=(k-1) as nat;lemma_run(frame,ops,p);let ins=ops[p as int];
        let old=versioned(frame,ops,p);let next=versioned(frame,ops,k);
        assert(valid_instruction(ins,frame.len()));
        lemma_step(old,sequential(frame,ops,p),ins);
        assert forall|i:int| 0<=i<frame.len() implies #[trigger] touch_match(next,ops,k,i) by {
            assert(touch_match(old,ops,p,i));
            if i==ins.0 { assert(next.2[i]); } else { assert(next.2[i]==old.2[i]); }
        }
        assert forall|i:int| 0<=i<frame.len() implies #[trigger] untouched_equiv(frame,ops,k,i) by {
            if !touched(ops,k,i) {
                assert(!touched(ops,p,i) && ins.0!=i);
                assert(untouched_equiv(frame,ops,p,i));
                assert(sequential(frame,ops,k)[i]==sequential(frame,ops,p)[i]);
            }
        }
    }
}
pub proof fn lemma_versions_frozen(frame:Seq<u64>,ops:Seq<Instruction>,p:nat,k:nat)
    requires p<=k<=ops.len(),ops.len()<=16,
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_instruction(ops[i],frame.len())
    ensures forall|i:int| 0<=i<versioned(frame,ops,p).0.len() ==> #[trigger] old_version(versioned(frame,ops,p),versioned(frame,ops,k),i)
    decreases k-p
{
    if p<k {
        let prev=(k-1) as nat;
        lemma_versions_frozen(frame,ops,p,prev);
        lemma_run(frame,ops,p);lemma_run(frame,ops,prev);
        assert(valid_instruction(ops[prev as int],frame.len()));
        let mid=versioned(frame,ops,prev);let next=versioned(frame,ops,k);
        lemma_step(mid,sequential(frame,ops,prev),ops[prev as int]);
        assert forall|i:int| 0<=i<versioned(frame,ops,p).0.len() implies #[trigger] old_version(versioned(frame,ops,p),next,i) by {
            assert(old_version(versioned(frame,ops,p),mid,i));assert(old_version(mid,next,i));
        }
    }
}
pub open spec fn materialize(frame:Seq<u64>,s:Ssa)->Seq<u64> {
    Seq::new(frame.len(),|i:int| if s.2[i] { read(s,i) } else { frame[i] })
}
pub open spec fn execute_region(frame:Seq<u64>,ops:Seq<Instruction>,ctx:Context)->(Seq<u64>,Context) {
    (materialize(frame,versioned(frame,ops,ops.len())),ctx)
}
pub proof fn lemma_finalize(frame:Seq<u64>,ops:Seq<Instruction>,ctx:Context)
    requires ops.len()<=16,
        forall|i:int| 0<=i<ops.len() ==> #[trigger] valid_instruction(ops[i],frame.len())
    ensures execute_region(frame,ops,ctx)==(sequential(frame,ops,ops.len()),ctx)
{
    lemma_run(frame,ops,ops.len());
    let s=versioned(frame,ops,ops.len());let seq=sequential(frame,ops,ops.len());
    let result=materialize(frame,s);
    assert(result =~= seq) by {
        assert forall|i:int| 0<=i<frame.len() implies #[trigger] result[i]==seq[i] by {
            assert(touch_match(s,ops,ops.len(),i));
            if s.2[i] { assert(same_read(s,seq,i)); }
            else { assert(untouched_equiv(frame,ops,ops.len(),i)); }
        }
    }
}
pub open spec fn example_frame()->Seq<u64> { seq![10u64,20u64,0u64] }
pub open spec fn example_ops()->Seq<Instruction> {
    seq![(2int,Pure::Copy(0)),(0int,Pure::Literal(99u64)),(1int,Pure::Copy(0))]
}
pub open spec fn high_frame()->Seq<u64> { seq![4294967296u64,2u64,0u64] }
pub open spec fn high_ops()->Seq<Instruction> { seq![(2int,Pure::Add32(0,1))] }
pub proof fn lemma_concrete()
    ensures execute_region(example_frame(),example_ops(),(5,9,true)).0==seq![99u64,99u64,10u64],
        execute_region(high_frame(),high_ops(),(5,9,true)).0==seq![4294967296u64,2u64,2u64],
        versioned(example_frame(),example_ops(),example_ops().len()).0[0]==10u64
{
    reveal_with_fuel(versioned,4);reveal_with_fuel(sequential,4);
    assert(materialize(example_frame(),versioned(example_frame(),example_ops(),3)) =~= seq![99u64,99u64,10u64]);
    assert(materialize(high_frame(),versioned(high_frame(),high_ops(),1)) =~= seq![4294967296u64,2u64,2u64]);
}
} // verus
