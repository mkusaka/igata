#[path="wasm_countdown_batch_fragment.rs"] mod actual;
use actual::*;use actual::inferred::*;use actual::inferred::wasm::*;use vstd::prelude::*;
verus! {
pub fn incorrect_short_batch(rt:&mut Meter,x:&mut [u64],Ghost(s):Ghost<Store>)
    requires old(x)@.len()==4,old(x)@[0]==64u64,old(x)@[1]==0u64,old(rt).limits.fuel==756u64,low(old(x)@)>0u32,
        (low(old(x)@) as int)+(old(x)@[1] as int)<=0xffff_ffffint,
    ensures ({let a=old(x)@;let t=1+extra_of(a,old(rt).limits.fuel);
        final(x)@.len()==4 && final(x)@[0] as int==low(a) as int-t && final(x)@[1] as int==a[1] as int+t
        && final(x)@[2]==a[2] && final(x)@[3]==a[3] && final(rt).limits.fuel as int == old(rt).limits.fuel as int-12*(t-1)
        && eval_steps(decoded(),countdown_head(low(a),a[1] as u32,s),12*t)==
           Transition::Next(countdown_head(final(x)@[0] as u32,final(x)@[1] as u32,s))}),
{let ghost ent=x@;let ghost f0=rt.limits.fuel;let ghost init=initial(ent);
proof{assert(inv(init,low(ent),ent[1] as u32));}
let extra=(x[0] as u32 as u64).wrapping_sub(1).min(62).min(rt.limits.fuel/12);proof{
    assert(extra as nat==extra_of(ent,f0));
    assert(0<=(extra as int)<(low(ent) as int));
    assert(extra<=63 && extra as int<=f0 as int/12);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(f0 as int,12);
    assert((f0 as int)%12>=0);assert(12*(extra as int)<=f0 as int);
}
        rt.limits.fuel-=extra*12;proof{
    assert(rt.limits.fuel as int==f0 as int-12*(extra as int));
    assert(eval_steps(decoded(),countdown_head(low(ent),ent[1] as u32,s),0)==Transition::Next(countdown_head(low(ent),ent[1] as u32,s)));
}
        for _ in it: 0..=extra
    invariant ent==old(x)@,ent.len()==4,x@.len()==4,x@[0]<=u32::MAX as u64,x@[2]==ent[2],x@[3]==ent[3],f0==old(rt).limits.fuel,
        init==initial(ent),low(ent)>0u32,extra as nat==extra_of(ent,f0),(extra as int)<(low(ent) as int),extra<=63,
        it.seq().len()==extra as int+1,0<=it.index()<=it.seq().len(),
        (x@[0] as u32) as int==low(ent) as int-it.index(),
        it.index()>0 ==> x@[0]<=u32::MAX as u64,
        x@[1] as int==ent[1] as int+it.index(),x@[1]<=u32::MAX as u64,
        inv(init,x@[0] as u32,x@[1] as u32),
        rt.limits.fuel as int==f0 as int-12*(extra as int),
        eval_steps(decoded(),countdown_head(low(ent),ent[1] as u32,s),12*(it.index() as nat))==
            Transition::Next(countdown_head(x@[0] as u32,x@[1] as u32,s)),
    {let ghost r=x@[0] as u32;let ghost c=x@[1] as u32;let ghost j=it.index() as nat;
proof{
    assert(it.index()<=extra as int);assert(r>0u32);
    iteration(init,r,c,s);
    lemma_eval_concat(decoded(),countdown_head(low(ent),ent[1] as u32,s),12*j,12);
    assert(12*j+12==12*(j+1));
}x[1]=(x[1] as u32).wrapping_add(1u64 as u32) as u64;
x[0]=(x[0] as u32).wrapping_sub(1u64 as u32) as u64;
proof{
    assert(x@[0] as int==r as int-1);
    assert(x@[1] as int==c as int+1);
    assert(rank(x@[0] as u32)<rank(r));
}}}
pub fn incorrect_remaining_slot(rt:&mut Meter,x:&mut [u64],Ghost(s):Ghost<Store>)
    requires old(x)@.len()==4,old(x)@[0]==64u64,old(x)@[1]==0u64,old(rt).limits.fuel==756u64,low(old(x)@)>0u32,
        (low(old(x)@) as int)+(old(x)@[1] as int)<=0xffff_ffffint,
    ensures ({let a=old(x)@;let t=1+extra_of(a,old(rt).limits.fuel);
        final(x)@.len()==4 && final(x)@[0] as int==low(a) as int-t && final(x)@[1] as int==a[1] as int+t
        && final(x)@[2]==a[2] && final(x)@[3]==a[3] && final(rt).limits.fuel as int == old(rt).limits.fuel as int-12*(t-1)
        && eval_steps(decoded(),countdown_head(low(a),a[1] as u32,s),12*t)==
           Transition::Next(countdown_head(final(x)@[0] as u32,final(x)@[1] as u32,s))}),
{let ghost ent=x@;let ghost f0=rt.limits.fuel;let ghost init=initial(ent);
proof{assert(inv(init,low(ent),ent[1] as u32));}
let extra=(x[0] as u32 as u64).wrapping_sub(1).min(63).min(rt.limits.fuel/12);proof{
    assert(extra as nat==extra_of(ent,f0));
    assert(0<=(extra as int)<(low(ent) as int));
    assert(extra<=63 && extra as int<=f0 as int/12);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(f0 as int,12);
    assert((f0 as int)%12>=0);assert(12*(extra as int)<=f0 as int);
}
        rt.limits.fuel-=extra*12;proof{
    assert(rt.limits.fuel as int==f0 as int-12*(extra as int));
    assert(eval_steps(decoded(),countdown_head(low(ent),ent[1] as u32,s),0)==Transition::Next(countdown_head(low(ent),ent[1] as u32,s)));
}
        for _ in it: 0..=extra
    invariant ent==old(x)@,ent.len()==4,x@.len()==4,x@[0]<=u32::MAX as u64,x@[2]==ent[2],x@[3]==ent[3],f0==old(rt).limits.fuel,
        init==initial(ent),low(ent)>0u32,extra as nat==extra_of(ent,f0),(extra as int)<(low(ent) as int),extra<=63,
        it.seq().len()==extra as int+1,0<=it.index()<=it.seq().len(),
        (x@[0] as u32) as int==low(ent) as int-it.index(),
        it.index()>0 ==> x@[0]<=u32::MAX as u64,
        x@[1] as int==ent[1] as int+it.index(),x@[1]<=u32::MAX as u64,
        inv(init,x@[0] as u32,x@[1] as u32),
        rt.limits.fuel as int==f0 as int-12*(extra as int),
        eval_steps(decoded(),countdown_head(low(ent),ent[1] as u32,s),12*(it.index() as nat))==
            Transition::Next(countdown_head(x@[0] as u32,x@[1] as u32,s)),
    {let ghost r=x@[0] as u32;let ghost c=x@[1] as u32;let ghost j=it.index() as nat;
proof{
    assert(it.index()<=extra as int);assert(r>0u32);
    iteration(init,r,c,s);
    lemma_eval_concat(decoded(),countdown_head(low(ent),ent[1] as u32,s),12*j,12);
    assert(12*j+12==12*(j+1));
}x[1]=(x[1] as u32).wrapping_add(1u64 as u32) as u64;
x[0]=(x[0] as u32).wrapping_sub(0u64 as u32) as u64;
proof{
    assert(x@[0] as int==r as int-1);
    assert(x@[1] as int==c as int+1);
    assert(rank(x@[0] as u32)<rank(r));
}}}
pub fn incorrect_prepaid_charge(rt:&mut Meter,x:&mut [u64],Ghost(s):Ghost<Store>)
    requires old(x)@.len()==4,old(x)@[0]==64u64,old(x)@[1]==0u64,old(rt).limits.fuel==756u64,low(old(x)@)>0u32,
        (low(old(x)@) as int)+(old(x)@[1] as int)<=0xffff_ffffint,
    ensures ({let a=old(x)@;let t=1+extra_of(a,old(rt).limits.fuel);
        final(x)@.len()==4 && final(x)@[0] as int==low(a) as int-t && final(x)@[1] as int==a[1] as int+t
        && final(x)@[2]==a[2] && final(x)@[3]==a[3] && final(rt).limits.fuel as int == old(rt).limits.fuel as int-12*(t-1)
        && eval_steps(decoded(),countdown_head(low(a),a[1] as u32,s),12*t)==
           Transition::Next(countdown_head(final(x)@[0] as u32,final(x)@[1] as u32,s))}),
{let ghost ent=x@;let ghost f0=rt.limits.fuel;let ghost init=initial(ent);
proof{assert(inv(init,low(ent),ent[1] as u32));}
let extra=(x[0] as u32 as u64).wrapping_sub(1).min(63).min(rt.limits.fuel/12);proof{
    assert(extra as nat==extra_of(ent,f0));
    assert(0<=(extra as int)<(low(ent) as int));
    assert(extra<=63 && extra as int<=f0 as int/12);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(f0 as int,12);
    assert((f0 as int)%12>=0);assert(12*(extra as int)<=f0 as int);
}
        rt.limits.fuel-=extra*11;proof{
    assert(rt.limits.fuel as int==f0 as int-12*(extra as int));
    assert(eval_steps(decoded(),countdown_head(low(ent),ent[1] as u32,s),0)==Transition::Next(countdown_head(low(ent),ent[1] as u32,s)));
}
        for _ in it: 0..=extra
    invariant ent==old(x)@,ent.len()==4,x@.len()==4,x@[0]<=u32::MAX as u64,x@[2]==ent[2],x@[3]==ent[3],f0==old(rt).limits.fuel,
        init==initial(ent),low(ent)>0u32,extra as nat==extra_of(ent,f0),(extra as int)<(low(ent) as int),extra<=63,
        it.seq().len()==extra as int+1,0<=it.index()<=it.seq().len(),
        (x@[0] as u32) as int==low(ent) as int-it.index(),
        it.index()>0 ==> x@[0]<=u32::MAX as u64,
        x@[1] as int==ent[1] as int+it.index(),x@[1]<=u32::MAX as u64,
        inv(init,x@[0] as u32,x@[1] as u32),
        rt.limits.fuel as int==f0 as int-12*(extra as int),
        eval_steps(decoded(),countdown_head(low(ent),ent[1] as u32,s),12*(it.index() as nat))==
            Transition::Next(countdown_head(x@[0] as u32,x@[1] as u32,s)),
    {let ghost r=x@[0] as u32;let ghost c=x@[1] as u32;let ghost j=it.index() as nat;
proof{
    assert(it.index()<=extra as int);assert(r>0u32);
    iteration(init,r,c,s);
    lemma_eval_concat(decoded(),countdown_head(low(ent),ent[1] as u32,s),12*j,12);
    assert(12*j+12==12*(j+1));
}x[1]=(x[1] as u32).wrapping_add(1u64 as u32) as u64;
x[0]=(x[0] as u32).wrapping_sub(1u64 as u32) as u64;
proof{
    assert(x@[0] as int==r as int-1);
    assert(x@[1] as int==c as int+1);
    assert(rank(x@[0] as u32)<rank(r));
}}}
pub proof fn concrete_counterexample_is_admitted()
    ensures ({let a=seq![64u64,0u64,99u64,17u64]; a.len()==4 && low(a)==64u32 && a[1]==0u64
        && low(a) as int+a[1] as int<=0xffff_ffffint && extra_of(a,756u64)==63nat
        && 756int-12int*63int==0int && 756int-11int*63int==63int}),
    {assert(756int/12==63);}
} // verus!
