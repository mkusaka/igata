mod wasm_gc_array_preservation;
use vstd::prelude::*;
use wasm_gc_array_preservation::*;
use wasm_gc_array_preservation::wasm_gc_array_bulk::*;
use wasm_gc_array_preservation::wasm_gc_heap::*;
use wasm_gc_array_preservation::wasm_gc_heap::wasm_gc_refs::*;
verus! {
proof fn incorrect_good_fill_breaks_heap_invariant(s:GcHeapState,i:nat,start:u32,count:u32,v:GcValue,decl:FieldDecl)
    requires gc_heap_well_formed(s),array_decl(s,i)==Some(decl),decl.mutable,field_input_ok(s.heap,decl,v),array_span_ok(s,i,start,count),
    ensures match array_fill(s,GcRef::Object(i),start,count,v){HeapOutcome::Write(out)=>!gc_heap_well_formed(out),_=>false},
{lemma_array_fill_preservation(s,i,start,count,v,decl);}
proof fn incorrect_good_copy_breaks_heap_invariant(s:GcHeapState,di:nat,ri:nat,d:u32,r:u32,n:u32,dd:FieldDecl,rd:FieldDecl)
    requires gc_heap_well_formed(s),array_copy_types(s,di,ri,dd,rd),array_span_ok(s,di,d,n),array_span_ok(s,ri,r,n),
    ensures match array_copy(s,GcRef::Object(di),d,GcRef::Object(ri),r,n){HeapOutcome::Write(out)=>!gc_heap_well_formed(out),_=>false},
{lemma_array_copy_preservation(s,di,ri,d,r,n,dd,rd);}
proof fn incorrect_good_overlap_breaks_heap_invariant(s:GcHeapState,i:nat,d:u32,r:u32,n:u32,dd:FieldDecl,rd:FieldDecl)
    requires gc_heap_well_formed(s),array_copy_types(s,i,i,dd,rd),array_span_ok(s,i,d,n),array_span_ok(s,i,r,n),
        d<r<(d as nat)+(n as nat),
    ensures match array_copy(s,GcRef::Object(i),d,GcRef::Object(i),r,n){HeapOutcome::Write(out)=>!gc_heap_well_formed(out),_=>false},
{lemma_array_copy_preservation(s,i,i,d,r,n,dd,rd);}
}
