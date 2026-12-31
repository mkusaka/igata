mod wasm_gc_heap_preservation;
use vstd::prelude::*;
use wasm_gc_heap_preservation::*;
use wasm_gc_heap_preservation::wasm_gc_heap::*;
use wasm_gc_heap_preservation::wasm_gc_heap::wasm_gc_refs::*;
verus! {
proof fn incorrect_valid_write_breaks_heap_invariant(s:GcHeapState,i:nat,a:GcAccess,v:GcValue,decl:FieldDecl)
    requires gc_heap_well_formed(s),cell_decl(s,i,a)==Some(decl),access_index(a)<s.fields[i as int].len(),
        decl.mutable,field_input_ok(s.heap,decl,v),
    ensures match heap_set(s,GcRef::Object(i),a,v){HeapOutcome::Write(out)=>!gc_heap_well_formed(out),_=>false},
{lemma_heap_write_preserves_invariant(s,i,a,v,decl);}
proof fn incorrect_append_invalidates_existing_ref(h:GcHeap,t:nat,r:GcRef,ty:GcRefType)
    requires gc_ref_valid(h,r),
    ensures !gc_ref_valid(append_object(h,t),r),
{lemma_existing_ref_unchanged_after_append(h,t,r,ty);}
proof fn incorrect_append_changes_existing_cast(h:GcHeap,t:nat,r:GcRef,ty:GcRefType)
    requires gc_ref_valid(h,r),
    ensures gc_matches(append_object(h,t),r,ty)!=gc_matches(h,r,ty),
{lemma_existing_ref_unchanged_after_append(h,t,r,ty);}
proof fn incorrect_allocation_invalidates_old_field(h:GcHeap,t:nat,decl:FieldDecl,v:GcValue)
    requires field_store_ok(h,decl,v),
    ensures !field_store_ok(append_object(h,t),decl,v),
{lemma_field_valid_after_append(h,t,decl,v);}
proof fn incorrect_good_allocation_breaks_heap_shape(s:GcHeapState,t:nat,v:Seq<GcValue>)
    requires gc_heap_well_formed(s),allocation_input_ok(s,t,v),v.len()<=u32::MAX as nat,
    ensures match allocate_object(s,t,v){HeapOutcome::Allocated(_,out)=>!gc_heap_well_formed(out),_=>false},
{lemma_allocation_preserves_invariant(s,t,v);}
}
