use vstd::prelude::*;
verus! {
pub type Descriptor = (int, int, int, int); // ordinal, spool, start, length

pub open spec fn in_bounds(sp: Seq<Seq<u8>>, d: Descriptor) -> bool {
    0 <= d.1 < sp.len() && 0 <= d.2 && 0 <= d.3 &&
    d.2 + d.3 <= sp[d.1].len()
}
pub open spec fn payload(sp: Seq<Seq<u8>>, d: Descriptor) -> Seq<u8> {
    sp[d.1].subrange(d.2, d.2 + d.3)
}
pub open spec fn row_ok(refs: Seq<Seq<u8>>, sp: Seq<Seq<u8>>, ds: Seq<Descriptor>, j:int) -> bool {
    0 <= j < ds.len() &&
    0 <= ds[j].0 < refs.len() &&
    in_bounds(sp, ds[j]) &&
    payload(sp, ds[j]) == refs[ds[j].0]
}
pub open spec fn has_ordinal(ds: Seq<Descriptor>, o:int, j:int) -> bool {
    0 <= j < ds.len() && ds[j].0 == o
}

pub open spec fn covered(ds: Seq<Descriptor>, o:int) -> bool {
    exists|j:int| #[trigger] has_ordinal(ds,o,j)
}

pub open spec fn valid(refs: Seq<Seq<u8>>, sp: Seq<Seq<u8>>, ds: Seq<Descriptor>) -> bool {
    (forall|j:int| 0 <= j < ds.len() ==> #[trigger] row_ok(refs,sp,ds,j)) &&
    (forall|o:int| 0 <= o < refs.len() ==> #[trigger] covered(ds,o)) &&
    (forall|o:int, j:int, k:int| #![trigger has_ordinal(ds,o,j), has_ordinal(ds,o,k)] has_ordinal(ds,o,j) && has_ordinal(ds,o,k) ==> j == k)
}

pub open spec fn lookup(ds: Seq<Descriptor>, o:int) -> int {
    choose|j:int| #[trigger] has_ordinal(ds,o,j)
}
pub proof fn lemma_lookup(refs: Seq<Seq<u8>>, sp: Seq<Seq<u8>>, ds: Seq<Descriptor>, o:int)
    requires valid(refs,sp,ds), 0 <= o < refs.len()
    ensures has_ordinal(ds,o,lookup(ds,o)),
            row_ok(refs,sp,ds,lookup(ds,o)),
            forall|j:int| #[trigger] has_ordinal(ds,o,j) ==> j==lookup(ds,o),
            in_bounds(sp,ds[lookup(ds,o)]),
            payload(sp,ds[lookup(ds,o)]) == refs[o]
{
    assert(covered(ds,o));
    assert(exists|j:int| #[trigger] has_ordinal(ds,o,j));
    let j = lookup(ds,o);
    assert(has_ordinal(ds,o,j));
    assert(row_ok(refs,sp,ds,j));
}
pub open spec fn reference_prefix(refs: Seq<Seq<u8>>, n:nat) -> Seq<u8>
    decreases n
{
    if n == 0 { Seq::empty() }
    else { reference_prefix(refs,(n-1) as nat) + refs[(n-1) as int] }
}
pub open spec fn assembled_prefix(sp: Seq<Seq<u8>>, ds: Seq<Descriptor>, n:nat) -> Seq<u8>
    decreases n
{
    if n == 0 { Seq::empty() }
    else { assembled_prefix(sp,ds,(n-1) as nat) + payload(sp,ds[lookup(ds,(n-1) as int)]) }
}
pub proof fn lemma_prefix(refs: Seq<Seq<u8>>, sp: Seq<Seq<u8>>, ds: Seq<Descriptor>, n:nat)
    requires valid(refs,sp,ds), n <= refs.len()
    ensures assembled_prefix(sp,ds,n) == reference_prefix(refs,n)
    decreases n
{
    if n > 0 {
        lemma_prefix(refs,sp,ds,(n-1) as nat);
        lemma_lookup(refs,sp,ds,(n-1) as int);
    }
}
pub proof fn lemma_schedule_independent(refs: Seq<Seq<u8>>, sp0: Seq<Seq<u8>>, ds0: Seq<Descriptor>,
                                       sp1: Seq<Seq<u8>>, ds1: Seq<Descriptor>)
    requires valid(refs,sp0,ds0), valid(refs,sp1,ds1)
    ensures assembled_prefix(sp0,ds0,refs.len()) == assembled_prefix(sp1,ds1,refs.len())
{
    lemma_prefix(refs,sp0,ds0,refs.len());
    lemma_prefix(refs,sp1,ds1,refs.len());
}
pub proof fn lemma_empty_slice(sp: Seq<Seq<u8>>, d: Descriptor)
    requires in_bounds(sp,d), d.3 == 0
    ensures payload(sp,d) == Seq::<u8>::empty()
{
    assert(payload(sp,d).len() == 0);
    assert(payload(sp,d) =~= Seq::<u8>::empty());
}
pub proof fn lemma_duplicate_rejected(refs: Seq<Seq<u8>>, sp: Seq<Seq<u8>>, ds: Seq<Descriptor>, o:int,j:int,k:int)
    requires has_ordinal(ds,o,j), has_ordinal(ds,o,k), j != k
    ensures !valid(refs,sp,ds)
{
    if valid(refs,sp,ds) { assert(j == k); }
}
pub proof fn lemma_missing_rejected(refs: Seq<Seq<u8>>, sp: Seq<Seq<u8>>, ds: Seq<Descriptor>, o:int)
    requires 0 <= o < refs.len(), forall|j:int| !#[trigger] has_ordinal(ds,o,j)
    ensures !valid(refs,sp,ds)
{
    if valid(refs,sp,ds) {
        assert(covered(ds,o));
    assert(exists|j:int| #[trigger] has_ordinal(ds,o,j));
        let j = lookup(ds,o);
        assert(has_ordinal(ds,o,j));
    }
}
pub proof fn lemma_bad_range_rejected(refs: Seq<Seq<u8>>, sp: Seq<Seq<u8>>, ds: Seq<Descriptor>, j:int)
    requires 0 <= j < ds.len(), !in_bounds(sp,ds[j])
    ensures !valid(refs,sp,ds)
{
    if valid(refs,sp,ds) { assert(row_ok(refs,sp,ds,j)); }
}
pub proof fn lemma_wrong_payload_rejected(refs: Seq<Seq<u8>>, sp: Seq<Seq<u8>>, ds: Seq<Descriptor>, j:int)
    requires 0 <= j < ds.len(), 0 <= ds[j].0 < refs.len(),
             in_bounds(sp,ds[j]), payload(sp,ds[j]) != refs[ds[j].0]
    ensures !valid(refs,sp,ds)
{
    if valid(refs,sp,ds) { assert(row_ok(refs,sp,ds,j)); }
}
pub proof fn lemma_concrete_reversed_arrivals()
    ensures assembled_prefix(seq![seq![7u8],seq![9u8]],seq![(1int,1int,0int,1int),(0int,0int,0int,1int)],2)==seq![7u8,9u8]
{
    let refs = seq![seq![7u8],seq![9u8]];
    let sp = seq![seq![7u8],seq![9u8]];
    let ds = seq![(1int,1int,0int,1int),(0int,0int,0int,1int)];
    assert forall|j:int| 0<=j<ds.len() implies #[trigger] row_ok(refs,sp,ds,j) by {
        if j==0 {
            assert(payload(sp,ds[j]) =~= seq![9u8]);
        } else {
            assert(j==1);
            assert(payload(sp,ds[j]) =~= seq![7u8]);
        }
    }
    assert forall|o:int| 0<=o<refs.len() implies #[trigger] covered(ds,o) by {
        if o==0 { assert(has_ordinal(ds,o,1)); }
        else { assert(o==1); assert(has_ordinal(ds,o,0)); }
    }
    assert forall|o:int,j:int,k:int| #![trigger has_ordinal(ds,o,j), has_ordinal(ds,o,k)]
        has_ordinal(ds,o,j) && has_ordinal(ds,o,k) implies j==k by {
        if j==0 { assert(o==1); assert(k==0); }
        else { assert(j==1); assert(o==0); assert(k==1); }
    }
    assert(valid(refs,sp,ds));
    lemma_prefix(refs,sp,ds,2);
    reveal_with_fuel(reference_prefix,3);
    assert(reference_prefix(refs,2) =~= seq![7u8,9u8]);
}
} // verus
