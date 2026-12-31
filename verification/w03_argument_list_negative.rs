//! Exact false postconditions for one memory32 list<string> layout and one alias.
mod w03_argument_list;
use w03_argument_list::*;
use vstd::prelude::*;
verus! {

pub open spec fn m() -> Seq<u8> { Seq::new(32,|i:int|0xa5u8) }
pub open spec fn one() -> Layout {
    Layout{d:0,table:8,ptrs:seq![24u32],texts:seq![seq![0x3bbu32]]}
}
proof fn planned_one_is_valid()
    ensures admissible(m(),one()), text_spec::byte_count(one().texts[0])==2,
{
    let a=one(); let cs=a.texts[0]; let r=regions(a);
    assert(cs.len()==1 && cs[0]==0x3bbu32);
    let empty=text_spec::tail(cs);
    assert(empty.len()==0);
    reveal_with_fuel(text_spec::valid_text, 2);
    reveal_with_fuel(text_spec::byte_count, 2);
    assert(text_spec::valid_text(empty) && text_spec::byte_count(empty)==0);
    assert(text_spec::scalar_spec::scalar(cs[0]) && text_spec::scalar_spec::width(cs[0])==2);
    assert(text_spec::valid_text(cs)); assert(text_spec::byte_count(cs)==2);
    assert(r.len()==3);
    assert(r[0].at==0 && r[0].size==8);
    assert(r[1].at==8 && r[1].size==8);
    assert(r[2].at==24 && r[2].size==2);
    assert forall|i:int| 0<=i<r.len() implies 0<=#[trigger] r[i].at && r[i].at+r[i].size<=m().len() by {
        if i==0 {} else if i==1 {} else {assert(i==2);}
    }
    assert forall|i:int,j:int| 0<=i<j<r.len() implies separated(#[trigger] r[i],#[trigger] r[j]) by {
        if i==0 && j==1 {} else if i==0 && j==2 {} else {assert(i==1 && j==2);}
    }
}

proof fn incorrect_outer_counts_utf8_bytes()
    ensures text_spec::memory_spec::projected_len(list_memory(m(),one()),0)==2,
{
    planned_one_is_valid(); get_arguments_layout(m(),one());
}

proof fn incorrect_inner_counts_scalars()
    ensures text_spec::memory_spec::projected_len(list_memory(m(),one()),8)==1,
{
    planned_one_is_valid(); get_arguments_layout(m(),one());
    checked_element(m(),one(),0);
    assert(text_spec::memory_spec::projected_ptr(list_memory(m(),one()),8)==24);
    assert(text_spec::memory_spec::projected_len(list_memory(m(),one()),8)==2);
}

proof fn incorrect_overlap_is_admissible()
    ensures admissible(m(),Layout{d:8,table:8,ptrs:one().ptrs,texts:one().texts}),
{
    let a=Layout{d:8,table:8,ptrs:one().ptrs,texts:one().texts};
    let r=regions(a);
    assert(r.len()==3 && r[0].at==8 && r[1].at==8 && r[0].size==8 && r[1].size==8);
    assert(!separated(r[0],r[1])); assert(!regions_ok(m().len(),r));
}

proof fn checked_element(mem:Seq<u8>,a:Layout,i:int)
    requires admissible(mem,a), 0<=i<a.texts.len(),
    ensures text_spec::memory_spec::projected_ptr(list_memory(mem,a),(a.table as int)+8*i)==a.ptrs[i],
        text_spec::memory_spec::projected_len(list_memory(mem,a),(a.table as int)+8*i) as int
            ==text_spec::byte_count(a.texts[i]),
{
    get_arguments_layout(mem,a);
}

} // verus!
