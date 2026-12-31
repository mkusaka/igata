//! A well-formedness invariant for the independent exact-layout GC heap
//! projection. Type graph layout/field derivation and native GC are external.
#[path="wasm_gc_heap.rs"]
pub mod wasm_gc_heap;
use vstd::prelude::*;
use wasm_gc_heap::*;
use wasm_gc_heap::wasm_gc_refs::*;
verus! {
pub open spec fn field_decl_at(s:GcHeapState,i:nat,j:nat)->FieldDecl{
    match s.layouts[s.heap.objects[i as int].type_index as int]{
        GcLayout::Struct(decls)=>decls[j as int],
        GcLayout::Array(decl)=>decl,
    }
}
pub open spec fn allocated_field_count_ok(s:GcHeapState,i:nat)->bool{
    object_layout_ok(s,i)&&s.fields[i as int].len()<=u32::MAX as nat
}
pub open spec fn gc_heap_well_formed(s:GcHeapState)->bool{
    s.heap.types.len()==s.layouts.len()&&s.heap.objects.len()==s.fields.len()
    &&(forall |t:nat|t<s.heap.types.len()==>#[trigger] layout_valid(s,t))
    &&(forall |i:nat|i<s.heap.objects.len()==>#[trigger] allocated_field_count_ok(s,i))
    &&(forall |i:nat,j:nat|i<s.heap.objects.len()&&j<s.fields[i as int].len()==>
        #[trigger] field_store_ok(s.heap,field_decl_at(s,i,j),s.fields[i as int][j as int]))
}
pub proof fn lemma_cell_decl_field_at(s:GcHeapState,i:nat,a:GcAccess,decl:FieldDecl)
    requires cell_decl(s,i,a)==Some(decl),access_index(a)<s.fields[i as int].len(),
    ensures decl==field_decl_at(s,i,access_index(a)),
{}
pub proof fn lemma_heap_write_preserves_invariant(s:GcHeapState,i:nat,a:GcAccess,v:GcValue,decl:FieldDecl)
    requires gc_heap_well_formed(s),cell_decl(s,i,a)==Some(decl),access_index(a)<s.fields[i as int].len(),
        decl.mutable,field_input_ok(s.heap,decl,v),
    ensures match heap_set(s,GcRef::Object(i),a,v){HeapOutcome::Write(out)=>gc_heap_well_formed(out),_=>false},
{
    let j=access_index(a);
    let out=GcHeapState{fields:s.fields.update(i as int,s.fields[i as int].update(j as int,encode_field(decl,v))),..s};
    lemma_heap_write_scope(s,i,a,v,decl);lemma_cell_decl_field_at(s,i,a,decl);
    assert(out.fields.len()==s.fields.len());
    assert forall |t:nat|t<out.heap.types.len() implies #[trigger] layout_valid(out,t) by{assert(layout_valid(s,t));}
    assert forall |k:nat|k<out.heap.objects.len() implies #[trigger] allocated_field_count_ok(out,k) by{
        assert(allocated_field_count_ok(s,k));
        if k!=i{assert(out.fields[k as int]==s.fields[k as int]);}
        else{assert(out.fields[i as int].len()==s.fields[i as int].len());}
    }
    assert forall |k:nat,l:nat| k<out.heap.objects.len()&&l<out.fields[k as int].len() implies
        #[trigger] field_store_ok(out.heap,field_decl_at(out,k,l),out.fields[k as int][l as int]) by{
        assert(allocated_field_count_ok(out,k));
        assert(out.fields[k as int].len()==s.fields[k as int].len());
        assert(field_decl_at(out,k,l)==field_decl_at(s,k,l));
        if k==i&&l==j{
            assert(field_decl_at(out,k,l)==decl);lemma_encode_field_valid(s.heap,decl,v);
        }else{
            assert(out.fields[k as int][l as int]==s.fields[k as int][l as int]);
            assert(field_store_ok(s.heap,field_decl_at(s,k,l),s.fields[k as int][l as int]));
        }
    }
}
pub open spec fn append_object(heap:GcHeap,t:nat)->GcHeap{
    GcHeap{objects:heap.objects.push(GcObject{type_index:t}),..heap}
}
pub proof fn lemma_existing_ref_unchanged_after_append(heap:GcHeap,t:nat,r:GcRef,ty:GcRefType)
    requires gc_ref_valid(heap,r),
    ensures gc_ref_valid(append_object(heap,t),r),
        gc_ref_type_valid(append_object(heap,t),ty)==gc_ref_type_valid(heap,ty),
        gc_matches(append_object(heap,t),r,ty)==gc_matches(heap,r,ty),
{
    if let GcRef::Object(i)=r{assert(append_object(heap,t).objects[i as int]==heap.objects[i as int]);}
}
pub proof fn lemma_field_valid_after_append(heap:GcHeap,t:nat,decl:FieldDecl,v:GcValue)
    requires field_store_ok(heap,decl,v),
    ensures field_store_ok(append_object(heap,t),decl,v),
{
    match(decl.kind,v){
        (FieldKind::Ref(ty),GcValue::Ref(r))=>{assert(gc_ref_valid(heap,r));lemma_existing_ref_unchanged_after_append(heap,t,r,ty);},_=>{},
    }
}
pub proof fn lemma_allocation_preserves_invariant(s:GcHeapState,t:nat,values:Seq<GcValue>)
    requires gc_heap_well_formed(s),allocation_input_ok(s,t,values),values.len()<=u32::MAX as nat,
    ensures match allocate_object(s,t,values){HeapOutcome::Allocated(r,out)=>gc_heap_well_formed(out)&&gc_ref_valid(out.heap,r),_=>false},
{
    let id=s.heap.objects.len();let out=GcHeapState{heap:append_object(s.heap,t),fields:s.fields.push(allocation_fields(s,t,values)),..s};
    lemma_allocate_identity(s,t,values);
    assert forall |x:nat|x<out.heap.types.len() implies #[trigger] layout_valid(out,x) by{assert(layout_valid(s,x));}
    assert forall |i:nat|i<out.heap.objects.len() implies #[trigger] allocated_field_count_ok(out,i) by{
        if i<id{
            assert(allocated_field_count_ok(s,i));
            assert(out.heap.objects[i as int]==s.heap.objects[i as int]&&out.fields[i as int]==s.fields[i as int]);
        }else{
            assert(i==id);
            assert(out.heap.objects[i as int].type_index==t&&out.fields[i as int]==allocation_fields(s,t,values));
            assert(layout_valid(s,t)&&out.fields[i as int].len()==values.len());
        }
    }
    assert forall |i:nat,j:nat|i<out.heap.objects.len()&&j<out.fields[i as int].len() implies
        #[trigger] field_store_ok(out.heap,field_decl_at(out,i,j),out.fields[i as int][j as int]) by{
        if i<id{
            assert(out.heap.objects[i as int]==s.heap.objects[i as int]&&out.fields[i as int]==s.fields[i as int]);
            let decl=field_decl_at(s,i,j);let v=s.fields[i as int][j as int];
            assert(field_store_ok(s.heap,decl,v));lemma_field_valid_after_append(s.heap,t,decl,v);
        }else{
            assert(i==id&&out.heap.objects[i as int].type_index==t);
            let decl=field_decl_at(out,i,j);let v=values[j as int];
            assert(out.fields[i as int]==allocation_fields(s,t,values)&&j<values.len());
            match s.layouts[t as int]{
                GcLayout::Struct(decls)=>{assert(decl==decls[j as int]);assert(field_input_ok(s.heap,decls[j as int],v));},
                GcLayout::Array(d)=>{assert(decl==d);assert(field_input_ok(s.heap,d,v));},
            }
            assert(out.fields[i as int][j as int]==encode_field(decl,v));
            lemma_encode_field_valid(s.heap,decl,v);lemma_field_valid_after_append(s.heap,t,decl,encode_field(decl,v));
        }
    }
}
}
