use vstd::prelude::*;
verus! {
pub type Bytes = Seq<u8>;
pub type Payload=(nat,Bytes,Option<Bytes>,Seq<Bytes>); // slots, function, optional shared leaf, groups (zero lengths retained)
pub type Shape=(nat,nat,Option<nat>,Seq<nat>);
pub type Desc=(nat,nat,nat,Shape,nat); // ordinal, group, offset, shape, encoded byte len

pub open spec fn flat(gs:Seq<Bytes>)->Bytes
    decreases gs.len()
{
    if gs.len()==0 {Seq::empty()} else {gs[0]+flat(gs.drop_first())}
}
pub open spec fn lens(gs:Seq<Bytes>)->Seq<nat>
    decreases gs.len()
{
    if gs.len()==0 {Seq::empty()} else {seq![gs[0].len()]+lens(gs.drop_first())}
}
pub open spec fn sum_len(ls:Seq<nat>)->nat
    decreases ls.len()
{
    if ls.len()==0 {0} else {ls[0]+sum_len(ls.drop_first())}
}
pub open spec fn shared_data(x:Option<Bytes>)->Bytes {
    match x {Some(b)=>b,None=>Seq::empty()}
}
pub open spec fn shared_len(x:Option<nat>)->nat {
    match x {Some(n)=>n,None=>0}
}
pub open spec fn shape(p:Payload)->Shape {
    (p.0,p.1.len(),match p.2 {Some(b)=>Some(b.len()),None=>None},lens(p.3))
}
pub open spec fn shape_len(s:Shape)->nat {s.1+shared_len(s.2)+sum_len(s.3)}
pub open spec fn encode(p:Payload)->Bytes {p.1+(shared_data(p.2)+flat(p.3))}
pub open spec fn decode_groups(data:Bytes,ls:Seq<nat>)->Seq<Bytes>
    decreases ls.len()
{
    if ls.len()==0 || ls[0]>data.len() {Seq::empty()}
    else {
        let n=ls[0] as int;
        seq![data.subrange(0,n)]+decode_groups(data.subrange(n,data.len() as int),ls.drop_first())
    }
}
pub open spec fn decode(s:Shape,data:Bytes)->Option<Payload> {
    if data.len()!=shape_len(s) {None}
    else {
        let whole=data.len() as int;
        let func=data.subrange(0,s.1 as int);
        let tail=data.subrange(s.1 as int,whole);
        let shared=match s.2 {Some(n)=>Some(tail.subrange(0,n as int)),None=>None};
        Some((s.0,func,shared,decode_groups(tail.subrange(shared_len(s.2) as int,tail.len() as int),s.3)))
    }
}
pub proof fn lemma_split(a:Bytes,b:Bytes)
    ensures (a+b).subrange(0,a.len() as int)==a,
        (a+b).subrange(a.len() as int,(a.len()+b.len()) as int)==b
{
    assert((a+b).subrange(0,a.len() as int)=~=a);
    assert((a+b).subrange(a.len() as int,(a.len()+b.len()) as int)=~=b);
}
pub proof fn lemma_group_roundtrip(gs:Seq<Bytes>)
    ensures sum_len(lens(gs))==flat(gs).len(),lens(gs).len()==gs.len(),
        decode_groups(flat(gs),lens(gs))==gs
    decreases gs.len()
{
    if gs.len()>0 {
        let t=gs.drop_first();
        lemma_group_roundtrip(t);
        let a=gs[0];let b=flat(t);
        lemma_split(a,b);
        assert(lens(gs)[0]==a.len());
        assert(lens(gs).drop_first()=~=lens(t));
        assert(flat(gs)==a+b);
        assert(gs=~=seq![a]+t);
    } else {
        assert(gs=~=Seq::<Bytes>::empty());
    }
}
pub proof fn lemma_payload_roundtrip(p:Payload)
    ensures shape_len(shape(p))==encode(p).len(),decode(shape(p),encode(p))==Some(p)
{
    lemma_group_roundtrip(p.3);
    let a=p.1;let b=shared_data(p.2);let g=flat(p.3);
    lemma_split(a,b+g);
    lemma_split(b,g);
    match p.2 {
        Some(v)=>{assert(b==v);},
        None=>{assert(b=~=Seq::<u8>::empty());}
    }
}
pub open spec fn desc_ok(data:Bytes,d:Desc)->bool {
    d.2+d.4<=data.len() && d.4==shape_len(d.3)
}
pub open spec fn recover(data:Bytes,d:Desc)->Option<Payload> {
    if desc_ok(data,d) {decode(d.3,data.subrange(d.2 as int,(d.2+d.4) as int))}
    else {None}
}
pub open spec fn appended_desc(old:Bytes,p:Payload,ordinal:nat,group:nat)->Desc {
    (ordinal,group,old.len(),shape(p),encode(p).len())
}
pub proof fn lemma_prior_range(a:Bytes,b:Bytes,start:nat,n:nat)
    requires start+n<=a.len()
    ensures (a+b).subrange(start as int,(start+n) as int)==a.subrange(start as int,(start+n) as int)
{
    assert((a+b).subrange(start as int,(start+n) as int)=~=a.subrange(start as int,(start+n) as int));
}
pub proof fn lemma_append(old:Bytes,p:Payload,ordinal:nat,group:nat)
    ensures desc_ok(old+encode(p),appended_desc(old,p,ordinal,group)),
        recover(old+encode(p),appended_desc(old,p,ordinal,group))==Some(p),
        appended_desc(old,p,ordinal,group).2==old.len(),
        forall|prior:Desc| desc_ok(old,prior) ==> #[trigger] recover(old+encode(p),prior)==recover(old,prior)
{
    lemma_payload_roundtrip(p);
    lemma_split(old,encode(p));
    assert forall|prior:Desc| desc_ok(old,prior) implies #[trigger] recover(old+encode(p),prior)==recover(old,prior) by {
        lemma_prior_range(old,encode(p),prior.2,prior.4);
        assert(desc_ok(old+encode(p),prior));
    }
}
pub open spec fn selection_ok(descs:Seq<Desc>,ord:Seq<int>)->bool {
    descs.len()==ord.len() &&
    (forall|i:int| 0<=i<ord.len() ==> #[trigger] ord[i]>=0 && ord[i]<descs.len() && descs[ord[i]].0==i as nat)
}
pub open spec fn restored(files:Seq<Bytes>,descs:Seq<Desc>,ord:Seq<int>)->Seq<Option<Payload>> {
    Seq::new(ord.len(),|i:int| {
        let d=descs[ord[i]];
        recover(files[d.1 as int],d)
    })
}
pub proof fn lemma_restore_order(files:Seq<Bytes>,descs:Seq<Desc>,ord:Seq<int>,old:Seq<Payload>)
    requires selection_ok(descs,ord),old.len()==descs.len(),
        forall|j:int| 0<=j<descs.len() ==> (#[trigger] descs[j]).1<files.len() && descs[j].0<old.len()
             && recover(files[descs[j].1 as int],descs[j])==Some(old[descs[j].0 as int])
    ensures restored(files,descs,ord)==Seq::new(old.len(),|i:int| Some(old[i])),
        forall|i:int,j:int| 0<=i<j<ord.len() ==> #[trigger] ord[i] != #[trigger] ord[j]
{
    assert forall|i:int| 0<=i<ord.len() implies #[trigger] restored(files,descs,ord)[i]==Some(old[i]) by {
        let j=ord[i];let d=descs[j];
        assert(0<=j<descs.len());assert(d.0==i as nat);
        assert(d.1<files.len());assert(recover(files[d.1 as int],d)==Some(old[d.0 as int]));
    }
    assert(restored(files,descs,ord)=~=Seq::new(old.len(),|i:int| Some(old[i])));
    assert forall|i:int,j:int| 0<=i<j<ord.len() implies #[trigger] ord[i] != #[trigger] ord[j] by {
        assert(descs[ord[i]].0==i as nat);
        assert(descs[ord[j]].0==j as nat);
    }
}
pub type Token=(nat,Seq<u8>); // ordinal, opaque error bytes
pub open spec fn first_error(es:Seq<Option<Seq<u8>>>,start:nat)->Option<Token>
    decreases es.len()
{
    if es.len()==0 {None}
    else {
        match es[0] {
            Some(e)=>Some((start,e)),
            None=>first_error(es.drop_first(),start+1)
        }
    }
}
pub open spec fn select_error(lower:Seq<Option<Seq<u8>>>,spool:Seq<Option<Seq<u8>>>)->Option<(bool,Token)> {
    match first_error(lower,0) {
        Some(e)=>Some((true,e)),
        None=>match first_error(spool,0) {Some(e)=>Some((false,e)),None=>None}
    }
}
pub proof fn lemma_first_error(es:Seq<Option<Seq<u8>>>,start:nat)
    ensures
        first_error(es,start).is_none() ==> (forall|j:int| 0<=j<es.len() ==> (#[trigger] es[j]).is_none()),
        first_error(es,start).is_some() ==> {
            let t=first_error(es,start).unwrap();
            &&& start<=t.0 && t.0<start+es.len()
            &&& es[(t.0-start) as int]==Some(t.1)
            &&& forall|j:int| 0<=j<(t.0-start) as int ==> (#[trigger] es[j]).is_none()
        }
    decreases es.len()
{
    if es.len()>0 && es[0].is_none() {
        let tail=es.drop_first();
        lemma_first_error(tail,start+1);
        if first_error(tail,start+1).is_none() {
            assert forall|j:int| 0<=j<es.len() implies (#[trigger] es[j]).is_none() by {
                if j>0 {assert(tail[j-1]==es[j]);assert(tail[j-1].is_none());}
            }
        } else {
            let t=first_error(tail,start+1).unwrap();
            let off=(t.0-start) as int;
            assert(0<off<es.len());
            assert(tail[off-1]==es[off]);
            assert forall|j:int| 0<=j<off implies (#[trigger] es[j]).is_none() by {
                if j>0 {assert(tail[j-1]==es[j]);assert(tail[j-1].is_none());}
            }
        }
    }
}
pub proof fn lemma_lower_priority(lower:Seq<Option<Seq<u8>>>,spool:Seq<Option<Seq<u8>>>)
    ensures first_error(lower,0).is_some() ==> select_error(lower,spool)==Some((true,first_error(lower,0).unwrap())),
        first_error(lower,0).is_none() && first_error(spool,0).is_some() ==> select_error(lower,spool)==Some((false,first_error(spool,0).unwrap())),
        select_error(lower,spool).is_none() <==> first_error(lower,0).is_none() && first_error(spool,0).is_none()
{}
pub open spec fn sample_payload()->Payload {
    (4nat,seq![1u8],Some(Seq::<u8>::empty()),seq![Seq::<u8>::empty(),seq![2u8]])
}
pub open spec fn two_fields()->Payload {
    (3nat,seq![7u8],Some(seq![8u8]),Seq::<Bytes>::empty())
}
}
