//! A checked memory32 list<string> placement plan. Actual graph/allocator not modeled.
#[path="w03_utf8_text.rs"]
pub mod text_spec;
use text_spec::{valid_text,byte_count,rendered,decode_text,text_roundtrip};
use text_spec::memory_spec::{pair_word,projected_ptr,projected_len,splice,outside};
use text_spec::memory_spec::seed_spec::{le,roundtrip_word};
use vstd::prelude::*;
verus! {

pub struct Region { pub at:int, pub size:nat }
pub open spec fn separated(a:Region,b:Region) -> bool {
    a.size==0 || b.size==0 || a.at+a.size<=b.at || b.at+b.size<=a.at
}
pub open spec fn regions_ok(max:nat, r:Seq<Region>) -> bool {
    (forall|i:int| 0<=i<r.len() ==> 0<=#[trigger] r[i].at && r[i].at+r[i].size<=max)
    && (forall|i:int,j:int| 0<=i<j<r.len() ==> separated(#[trigger] r[i],#[trigger] r[j]))
}
pub open spec fn payloads_fit(r:Seq<Region>,v:Seq<Seq<u8>>) -> bool {
    r.len()==v.len() && forall|i:int| 0<=i<r.len() ==> #[trigger] v[i].len()==r[i].size
}

// Sequentially apply k disjoint updates, not an oracle that selects desired final bytes.
pub open spec fn applied(m:Seq<u8>,r:Seq<Region>,v:Seq<Seq<u8>>,k:nat) -> Seq<u8>
    decreases k,
{
    if k==0 || k>r.len() || k>v.len(){m}
    else { splice(applied(m,r,v,(k-1) as nat),r[k-1].at,v[k-1]) }
}

proof fn splice_frame(m:Seq<u8>,p:int,b:Seq<u8>)
    requires 0<=p,p+b.len()<=m.len(),
    ensures splice(m,p,b).len()==m.len(), splice(m,p,b).subrange(p,p+b.len())==b,
        forall|i:int| 0<=i<m.len() && outside(i,p,b.len()) ==> #[trigger] splice(m,p,b)[i]==m[i],
{
    let x=splice(m,p,b);
    assert(x.subrange(p,p+b.len()) =~= b);
    assert forall|i:int| 0<=i<m.len() && outside(i,p,b.len())
      implies #[trigger] x[i]==m[i] by {
        if i<p { assert(m.subrange(0,p)[i]==m[i]); }
        else { assert(m.subrange(p+b.len(),m.len() as int)[i-p-b.len()]==m[i]); }
    }
}

pub proof fn frame_batch(m:Seq<u8>,r:Seq<Region>,v:Seq<Seq<u8>>,k:nat)
    requires k<=r.len(), regions_ok(m.len(),r), payloads_fit(r,v),
    ensures
        applied(m,r,v,k).len()==m.len(),
        forall|j:int| 0<=j<k ==> #[trigger] applied(m,r,v,k).subrange(r[j].at,r[j].at+r[j].size)==v[j],
        forall|x:int| 0<=x<m.len() &&
            (forall|i:int| 0<=i<k ==> outside(x,#[trigger] r[i].at,r[i].size))
            ==> #[trigger] applied(m,r,v,k)[x]==m[x],
    decreases k,
{
    if k>0 {
        let last=(k-1) as nat; let z=r[last as int]; let b=v[last as int];
        let prev=applied(m,r,v,last); let out=applied(m,r,v,k);
        frame_batch(m,r,v,last);
        assert(z.size==b.len()); assert(0<=z.at && z.at+z.size<=m.len());
        splice_frame(prev,z.at,b);
        assert forall|j:int| 0<=j<k implies
            #[trigger] out.subrange(r[j].at,r[j].at+r[j].size)==v[j] by {
            if j<last {
                let a=r[j];
                assert(separated(a,z)); assert(a.size==v[j].len());
                assert(prev.subrange(a.at,a.at+a.size)==v[j]);
                assert forall|q:int| 0<=q<a.size implies
                    #[trigger] out.subrange(a.at,a.at+a.size)[q]==v[j][q] by {
                    assert(outside(a.at+q,z.at,z.size));
                    assert(out[a.at+q]==prev[a.at+q]);
                    assert(prev.subrange(a.at,a.at+a.size)[q]==prev[a.at+q]);
                }
                assert(out.subrange(a.at,a.at+a.size) =~= v[j]);
            }
        }
        assert forall|x:int| 0<=x<m.len() &&
            (forall|i:int| 0<=i<k ==> outside(x,#[trigger] r[i].at,r[i].size))
            implies #[trigger] out[x]==m[x] by {
            assert(outside(x,z.at,z.size));
            assert forall|i:int| 0<=i<last implies outside(x,#[trigger] r[i].at,r[i].size) by {}
            assert(out[x]==prev[x]); assert(prev[x]==m[x]);
        }
    }
}

// Index 0 is the outer descriptor. Next n slots are adjacent inner descriptors;
// the final n slots are the separately placed string payloads.
pub struct Layout { pub d:int, pub table:u32, pub ptrs:Seq<u32>, pub texts:Seq<Seq<u32>> }
pub open spec fn regions(a:Layout) -> Seq<Region> {
    let n=a.texts.len();
    Seq::new(1+2*n,|j:int| if j==0 { Region{at:a.d,size:8} }
        else if j<=n { Region{at:(a.table as int)+8*(j-1),size:8} }
        else { let i=j-1-n; Region{at:a.ptrs[i] as int,size:byte_count(a.texts[i])} })
}
pub open spec fn values(a:Layout) -> Seq<Seq<u8>> {
    let n=a.texts.len();
    Seq::new(1+2*n,|j:int| if j==0 { le(pair_word(a.table,n as u32)) }
        else if j<=n { let i=j-1; le(pair_word(a.ptrs[i],byte_count(a.texts[i]) as u32)) }
        else { rendered(a.texts[j-1-n]) })
}
pub open spec fn admissible(m:Seq<u8>, a:Layout) -> bool {
    let n=a.texts.len();
    m.len()<=4294967296 && n<4294967296 && a.ptrs.len()==n
      && 0<=a.d && a.d%4==0 && (a.table as int)%4==0
      && (a.table as int)+8*n<=m.len()
      && (forall|i:int| 0<=i<n ==> valid_text(#[trigger] a.texts[i]) && byte_count(a.texts[i])<4294967296)
      && regions_ok(m.len(),regions(a))
}
pub open spec fn list_memory(m:Seq<u8>,a:Layout) -> Seq<u8> {
    applied(m,regions(a),values(a),regions(a).len())
}

proof fn project_pair(m:Seq<u8>,d:int,p:u32,n:u32)
    requires 0<=d, d+8<=m.len(), m.subrange(d,d+8)==le(pair_word(p,n)),
    ensures projected_ptr(m,d)==p, projected_len(m,d)==n,
{
    roundtrip_word(pair_word(p,n));
    assert(((((p as u64)|((n as u64)<<32u64)) as u32))==p) by(bit_vector);
    assert((((((p as u64)|((n as u64)<<32u64))>>32u64) as u32))==n) by(bit_vector);
}

pub proof fn get_arguments_layout(m:Seq<u8>,a:Layout)
    requires admissible(m,a),
    ensures
        list_memory(m,a).len()==m.len(),
        projected_ptr(list_memory(m,a),a.d)==a.table,
        projected_len(list_memory(m,a),a.d) as int==a.texts.len(),
        forall|i:int| 0<=i<a.texts.len() ==>
            (#[trigger] projected_ptr(list_memory(m,a),(a.table as int)+8*i)==a.ptrs[i] &&
             projected_len(list_memory(m,a),(a.table as int)+8*i) as int==byte_count(a.texts[i]) &&
             decode_text(list_memory(m,a).subrange(a.ptrs[i] as int,a.ptrs[i] as int+byte_count(a.texts[i])))
                == Some(a.texts[i])),
        forall|x:int| 0<=x<m.len() && (forall|i:int| 0<=i<regions(a).len() ==>
            outside(x,#[trigger] regions(a)[i].at,regions(a)[i].size))
            ==> #[trigger] list_memory(m,a)[x]==m[x],
{
    let r=regions(a); let v=values(a); let n=a.texts.len();
    assert forall|j:int| 0<=j<r.len() implies #[trigger] v[j].len()==r[j].size by {
        if j==0 { roundtrip_word(pair_word(a.table,n as u32)); }
        else if j<=n { roundtrip_word(pair_word(a.ptrs[j-1],byte_count(a.texts[j-1]) as u32)); }
        else { text_roundtrip(a.texts[j-1-n]); }
    }
    assert(payloads_fit(r,v));
    frame_batch(m,r,v,r.len());
    let out=list_memory(m,a);
    assert(r[0].at==a.d && r[0].size==8);
    assert(out.subrange(r[0].at,r[0].at+r[0].size)==v[0]);
    project_pair(out,a.d,a.table,n as u32);
    assert forall|i:int| 0<=i<n implies
        (#[trigger] projected_ptr(out,(a.table as int)+8*i)==a.ptrs[i] &&
         projected_len(out,(a.table as int)+8*i) as int==byte_count(a.texts[i]) &&
         decode_text(out.subrange(a.ptrs[i] as int,a.ptrs[i] as int+byte_count(a.texts[i])))==Some(a.texts[i])) by {
        let j=i+1; let k=i+1+n; let slot=(a.table as int)+8*i;
        assert(0<=j<r.len() && 0<=k<r.len());
        assert(r[j].at==slot && r[j].size==8);
        assert(out.subrange(r[j].at,r[j].at+r[j].size)==v[j]);
        project_pair(out,slot,a.ptrs[i],byte_count(a.texts[i]) as u32);
        text_roundtrip(a.texts[i]);
        assert(r[k].at==a.ptrs[i] as int && r[k].size==byte_count(a.texts[i]));
        assert(out.subrange(r[k].at,r[k].at+r[k].size)==v[k]);
    }
}

} // verus!
