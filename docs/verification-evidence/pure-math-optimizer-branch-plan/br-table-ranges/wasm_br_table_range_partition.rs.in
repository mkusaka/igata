//! Proposed proof of the *abstract* non-default inclusive run partition.
//! No replay of Rust's parser/iterator/emitter or native execution is implied.
use vstd::prelude::*;
verus! {
pub struct Run { pub lo:nat, pub hi:nat, pub depth:u32 }
pub open spec fn drop1<T>(s:Seq<T>)->Seq<T> recommends s.len()>0 {
    s.subrange(1,s.len() as int)
}
pub open spec fn join(r:Run, rs:Seq<Run>)->Seq<Run> { seq![r]+rs }
pub open spec fn inside(r:Run, i:nat)->bool { r.lo<=i<=r.hi }
pub open spec fn normalized(rs:Seq<Run>,lo:nat,end:nat,d:u32)->bool
    decreases rs.len()
{
    if rs.len()==0 { true } else {
        let r=rs[0]; let rest=drop1(rs);
        lo<=r.lo<=r.hi<end && r.depth!=d
        && (rest.len()>0 && rest[0].lo==r.hi+1 ==> rest[0].depth!=r.depth)
        && normalized(rest,r.hi+1,end,d)
    }
}
pub open spec fn select(rs:Seq<Run>,i:nat,d:u32)->u32 decreases rs.len() {
    if rs.len()==0 {d} else if inside(rs[0],i) {rs[0].depth} else {select(drop1(rs),i,d)}
}
pub open spec fn expected(xs:Seq<u32>,off:nat,i:nat,d:u32)->u32 {
    if off<=i<off+xs.len() { xs[i as int-off as int] } else {d}
}
// Right-to-left construction deliberately differs from the forward Rust iterator.
// A default gap inhibits extension even when the next stored run has the same depth.
pub open spec fn compact(xs:Seq<u32>,off:nat,d:u32)->Seq<Run> decreases xs.len() {
    if xs.len()==0 {Seq::empty()} else {
        let x=xs[0]; let rs=compact(drop1(xs),off+1,d);
        if x==d { rs }
        else if rs.len()>0 && rs[0].lo==off+1 && rs[0].depth==x {
            join(Run{lo:off,hi:rs[0].hi,depth:x},drop1(rs))
        } else { join(Run{lo:off,hi:off,depth:x},rs) }
    }
}
proof fn shape_of_join(r:Run,rs:Seq<Run>)
    ensures join(r,rs).len()==1+rs.len(),join(r,rs)[0]==r,drop1(join(r,rs))==rs,
{
    assert(drop1(join(r,rs)) =~= rs);
}
proof fn relax_lower(rs:Seq<Run>,lo:nat,hi:nat,end:nat,d:u32)
    requires lo<=hi,normalized(rs,hi,end,d),
    ensures normalized(rs,lo,end,d),
{ if rs.len()>0 { let r=rs[0]; assert(lo<=r.lo); } }
pub proof fn correspondence(xs:Seq<u32>,off:nat,i:nat,d:u32)
    ensures normalized(compact(xs,off,d),off,off+xs.len(),d),
            select(compact(xs,off,d),i,d)==expected(xs,off,i,d),
    decreases xs.len(),
{
    if xs.len()==0 {return;}
    let x=xs[0];let rest=drop1(xs);let rs=compact(rest,off+1,d);
    correspondence(rest,off+1,i,d);
    assert(rest.len()+1==xs.len());
    if off+1<=i<off+xs.len() {
        let idx=i as int-off as int;
        assert(rest[idx-1]==xs[idx]);
    }
    assert(i!=off ==> expected(xs,off,i,d)==expected(rest,off+1,i,d));
    if x==d {
        relax_lower(rs,off,off+1,off+xs.len(),d);
    } else if rs.len()>0 && rs[0].lo==off+1 && rs[0].depth==x {
        let head=rs[0];let tail=drop1(rs);
        let merged=Run{lo:off,hi:head.hi,depth:x};
        shape_of_join(merged,tail);
        assert(normalized(tail,head.hi+1,off+xs.len(),d));
        assert(inside(merged,i)==(i==off || inside(head,i)));
        if i!=off {
            assert(select(join(merged,tail),i,d)==select(rs,i,d));
        }
    } else {
        let single=Run{lo:off,hi:off,depth:x};shape_of_join(single,rs);
        assert(inside(single,i)==(i==off));
    }
}
pub proof fn unsigned_selection(xs:Seq<u32>,selector:u32,d:u32)
    ensures select(compact(xs,0,d),selector as nat,d)
           ==if (selector as nat)<xs.len(){xs[selector as int]}else{d},
{ correspondence(xs,0,selector as nat,d); }
} // verus!
