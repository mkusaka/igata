//! Abstract child-to-memory resolution and a guarded disjoint byte-frame theorem.
//! The child map is input, not a model of actual component linker or allocator.
#[path = "w03_string_frame.rs"]
pub mod string_spec;
use string_spec::{valid_view, put_string, string_frame, projected_ptr, projected_len};
use vstd::prelude::*;

verus! {

pub enum Decision {
    InvalidIdentity, Aliased, InvalidWindow, Written(Seq<Seq<u8>>),
}

pub open spec fn resolves(m: Seq<Seq<u8>>, ids:Seq<int>, c:int) -> bool {
    0 <= c < ids.len() && 0 <= ids[c] < m.len()
}

// Update one already-resolved memory. A second child name may denote this same identity.
pub open spec fn direct(m:Seq<Seq<u8>>, id:int, d:int, ptr:u32, b:Seq<u8>) -> Seq<Seq<u8>>
    recommends 0 <= id < m.len(), valid_view(m[id],d,ptr,b),
{
    m.update(id,put_string(m[id],d,ptr,b))
}

pub open spec fn guarded(m:Seq<Seq<u8>>, ids:Seq<int>, c:int, other:int, d:int, ptr:u32, b:Seq<u8>) -> Decision {
    if !resolves(m,ids,c) || !resolves(m,ids,other) { Decision::InvalidIdentity }
    else if ids[c] == ids[other] { Decision::Aliased }
    else if !valid_view(m[ids[c]],d,ptr,b) { Decision::InvalidWindow }
    else { Decision::Written(direct(m,ids[c],d,ptr,b)) }
}

pub proof fn disjoint_capture(m:Seq<Seq<u8>>, ids:Seq<int>, c:int, other:int, d:int, ptr:u32, b:Seq<u8>)
    requires resolves(m,ids,c), resolves(m,ids,other), ids[c] != ids[other],
        valid_view(m[ids[c]],d,ptr,b),
    ensures guarded(m,ids,c,other,d,ptr,b) == Decision::Written(direct(m,ids[c],d,ptr,b)),
        direct(m,ids[c],d,ptr,b).len() == m.len(),
        direct(m,ids[c],d,ptr,b)[ids[c]] == put_string(m[ids[c]],d,ptr,b),
        projected_ptr(direct(m,ids[c],d,ptr,b)[ids[c]],d) == ptr,
        projected_len(direct(m,ids[c],d,ptr,b)[ids[c]],d) as int == b.len(),
        direct(m,ids[c],d,ptr,b)[ids[c]].subrange(ptr as int,ptr as int+b.len()) == b,
        direct(m,ids[c],d,ptr,b)[ids[other]] == m[ids[other]],
        forall|j:int| 0 <= j < m.len() && j != ids[c] ==>
            #[trigger] direct(m,ids[c],d,ptr,b)[j] == m[j],
{
    string_frame(m[ids[c]],d,ptr,b);
}

pub proof fn resolved_writes_commute(m:Seq<Seq<u8>>, ids:Seq<int>, c:int, other:int,
    d:int, ptr:u32, b:Seq<u8>, e:int, q:u32, t:Seq<u8>)
    requires resolves(m,ids,c), resolves(m,ids,other), ids[c] != ids[other],
        valid_view(m[ids[c]],d,ptr,b), valid_view(m[ids[other]],e,q,t),
    ensures
        guarded(direct(m,ids[c],d,ptr,b),ids,other,c,e,q,t) ==
            Decision::Written(direct(direct(m,ids[c],d,ptr,b),ids[other],e,q,t)),
        guarded(direct(m,ids[other],e,q,t),ids,c,other,d,ptr,b) ==
            Decision::Written(direct(direct(m,ids[other],e,q,t),ids[c],d,ptr,b)),
        direct(direct(m,ids[c],d,ptr,b),ids[other],e,q,t) ==
            direct(direct(m,ids[other],e,q,t),ids[c],d,ptr,b),
{
    let first = direct(m,ids[c],d,ptr,b);
    let other_first = direct(m,ids[other],e,q,t);
    disjoint_capture(m,ids,c,other,d,ptr,b);
    disjoint_capture(m,ids,other,c,e,q,t);
    disjoint_capture(first,ids,other,c,e,q,t);
    disjoint_capture(other_first,ids,c,other,d,ptr,b);
    assert(direct(first,ids[other],e,q,t) =~= direct(other_first,ids[c],d,ptr,b));
}

pub proof fn alias_is_not_private(m:Seq<Seq<u8>>, ids:Seq<int>, c:int, other:int, d:int, ptr:u32, b:Seq<u8>)
    requires resolves(m,ids,c), resolves(m,ids,other), ids[c] == ids[other],
    ensures guarded(m,ids,c,other,d,ptr,b) == Decision::Aliased,
{}

pub open spec fn witness_mem() -> Seq<Seq<u8>> { seq![Seq::new(32, |i:int| 0u8)] }
pub open spec fn alias_map() -> Seq<int> { seq![0int,0int] }
pub open spec fn witness_bytes() -> Seq<u8> { seq![0x61u8] }

// Constructively show why checking child names alone would be insufficient.
pub proof fn alias_witness()
    ensures
        guarded(witness_mem(),alias_map(),0,1,4,24,witness_bytes()) == Decision::Aliased,
        witness_mem()[alias_map()[1]][24] == 0u8,
        direct(witness_mem(),alias_map()[0],4,24,witness_bytes())[alias_map()[1]][24] == 0x61u8,
{
    let m=witness_mem();
    let b=witness_bytes();
    assert(valid_view(m[0],4,24,b));
    alias_is_not_private(m,alias_map(),0,1,4,24,b);
    string_frame(m[0],4,24,b);
    let after=put_string(m[0],4,24,b);
    assert(after.subrange(24,25)[0] == after[24]);
}

} // verus!
