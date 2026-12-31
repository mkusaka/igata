use vstd::prelude::*;
#[path = "ordinal.rs"]
mod ordinal;
use self::ordinal::*;
verus! {
pub open spec fn subtraction_gate(limit:u64,start:u64,len:u64) -> bool {
    start<=limit && (len as int) <= (limit as int - start as int)
}
pub proof fn lemma_range_gate(limit:u64,start:u64,len:u64)
    ensures subtraction_gate(limit,start,len) <==> (start as int + len as int <= limit as int)
{
}
pub proof fn lemma_accepted_end(limit:u64,start:u64,len:u64)
    requires subtraction_gate(limit,start,len)
    ensures 0<=start as int + len as int<=u64::MAX as int,
            ((start as int + len as int) as u64) as int == start as int + len as int,
            (start as int + len as int) as u64 <= limit
{
    lemma_range_gate(limit,start,len);
}
pub open spec fn prefix_of(old:Seq<u8>,new:Seq<u8>)->bool {
    old.len()<=new.len() && old == new.subrange(0,old.len() as int)
}
pub proof fn lemma_concat_is_extension(old:Seq<u8>,tail:Seq<u8>)
    ensures prefix_of(old,old+tail)
{
    assert((old+tail).subrange(0,old.len() as int) =~= old);
}
pub proof fn lemma_retained_span(old:Seq<u8>,new:Seq<u8>,start:int,len:int)
    requires prefix_of(old,new), 0<=start, 0<=len, start+len<=old.len()
    ensures start+len<=new.len(),
            old.subrange(start,start+len)==new.subrange(start,start+len)
{
    let a=old.subrange(start,start+len);
    let b=new.subrange(start,start+len);
    assert(a.len()==b.len());
    assert forall|i:int| 0<=i<a.len() implies #[trigger] a[i]==#[trigger] b[i] by {
        assert(a[i]==old[start+i]);
        assert(b[i]==new[start+i]);
        assert(old[start+i]==new.subrange(0,old.len() as int)[start+i]);
        assert(new.subrange(0,old.len() as int)[start+i]==new[start+i]);
    }
    assert(a =~= b);
}
pub proof fn lemma_split_spans(sp:Seq<u8>,start:int,left:int,right:int)
    requires 0<=start,0<=left,0<=right,start+left+right<=sp.len()
    ensures sp.subrange(start,start+left)+sp.subrange(start+left,start+left+right)
            == sp.subrange(start,start+left+right)
{
    let a=sp.subrange(start,start+left)+sp.subrange(start+left,start+left+right);
    let b=sp.subrange(start,start+left+right);
    assert(a.len()==b.len());
    assert forall|i:int| 0<=i<a.len() implies #[trigger] a[i]==#[trigger] b[i] by {
        if i<left {
            assert(a[i]==sp.subrange(start,start+left)[i]);
            assert(a[i]==sp[start+i]);
        } else {
            assert(a[i]==sp.subrange(start+left,start+left+right)[i-left]);
            assert(a[i]==sp[start+i]);
        }
        assert(b[i]==sp[start+i]);
    }
    assert(a =~= b);
}
pub open spec fn stable_spool_index(old:Seq<Seq<u8>>,new:Seq<Seq<u8>>,w:int)->bool {
    0<=w<old.len() && w<new.len() && prefix_of(old[w],new[w])
}
pub open spec fn extend_only(old:Seq<Seq<u8>>,new:Seq<Seq<u8>>)->bool {
    old.len()==new.len() &&
    forall|w:int| 0<=w<old.len() ==> #[trigger] stable_spool_index(old,new,w)
}
pub proof fn lemma_extended_row(refs:Seq<Seq<u8>>,old:Seq<Seq<u8>>,new:Seq<Seq<u8>>,ds:Seq<Descriptor>,j:int)
    requires extend_only(old,new),row_ok(refs,old,ds,j)
    ensures row_ok(refs,new,ds,j),
            payload(old,ds[j]) == payload(new,ds[j])
{
    let d=ds[j];
    assert(stable_spool_index(old,new,d.1));
    lemma_retained_span(old[d.1],new[d.1],d.2,d.3);
    assert(in_bounds(new,d));
}
pub proof fn lemma_retain_valid_and_output(refs:Seq<Seq<u8>>,old:Seq<Seq<u8>>,new:Seq<Seq<u8>>,ds:Seq<Descriptor>)
    requires valid(refs,old,ds),extend_only(old,new)
    ensures valid(refs,new,ds),
            assembled_prefix(old,ds,refs.len())==assembled_prefix(new,ds,refs.len())
{
    assert forall|j:int| 0<=j<ds.len() implies #[trigger] row_ok(refs,new,ds,j) by {
        assert(row_ok(refs,old,ds,j));
        lemma_extended_row(refs,old,new,ds,j);
    }
    assert(valid(refs,new,ds));
    lemma_schedule_independent(refs,old,ds,new,ds);
}
pub proof fn lemma_range_nonvacuity()
    ensures subtraction_gate(10u64,7u64,3u64),
            subtraction_gate(u64::MAX,u64::MAX,0u64),
            !subtraction_gate(u64::MAX,u64::MAX,1u64),
            seq![3u8,4u8].subrange(1,2)==seq![3u8,4u8,5u8].subrange(1,2)
{
    assert(prefix_of(seq![3u8,4u8],seq![3u8,4u8,5u8])) by {
        lemma_concat_is_extension(seq![3u8,4u8],seq![5u8]);
        assert(seq![3u8,4u8]+seq![5u8] =~= seq![3u8,4u8,5u8]);
    }
    lemma_retained_span(seq![3u8,4u8],seq![3u8,4u8,5u8],1,1);
}
} // verus
