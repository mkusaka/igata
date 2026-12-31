//! Deliberate false claims about stale keys, recycled stamps, barriers and unresolved indices.
mod wasm_copy_versions;
use wasm_copy_versions::*;
use wasm_copy_versions::copy::wasm::Value;
use vstd::prelude::*;
verus! {
proof fn incorrect_stale_alias_still_redirects()
    ensures resolved(fresh_row(example_rows(),0,1,None),1)==0,
{stale_example();}
proof fn incorrect_version_reuse_preserves_invariant()
    ensures facts_ok(example_values().update(0,Value::I32(9)),example_rows(),2),
{
    let v=example_values().update(0,Value::I32(9));let r=example_rows();
    assert(!row_ok(v,r,2,1));if facts_ok(v,r,2) {assert(row_ok(v,r,2,1));}
}
proof fn incorrect_barrier_keeps_prior_key()
    ensures resolved(cleared(2),1)==0,
{}
proof fn incorrect_invalid_source_is_well_formed()
    ensures row_ok(seq![Value::I32(0)],seq![Row{ver:0,key:Some((5int,0nat))}],0,0),
{}
proof fn incorrect_plain_write_keeps_outgoing_key()
    ensures fresh_row(example_rows(),1,1,None)[1].key==Some((0int,0nat)),
{}
} // verus!
