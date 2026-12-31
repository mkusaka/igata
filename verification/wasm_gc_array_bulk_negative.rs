mod wasm_gc_array_bulk;
use vstd::prelude::*;
use wasm_gc_array_bulk::*;
use wasm_gc_array_bulk::wasm_gc_heap::*;
use wasm_gc_array_bulk::wasm_gc_heap::wasm_gc_refs::*;
verus! {
proof fn incorrect_null_len_is_zero(s:GcHeapState)
    ensures array_len(s,GcRef::Null)==HeapOutcome::Read(GcValue::I32(0)),
{lemma_null_array_bulk(s,GcRef::Null,0,0,0,GcValue::I32(0));}
proof fn incorrect_copy_oob_is_invalid(s:GcHeapState,di:nat,ri:nat,d:u32,r:u32,n:u32,dd:FieldDecl,rd:FieldDecl)
    requires array_copy_types(s,di,ri,dd,rd),!array_span_ok(s,di,d,n)||!array_span_ok(s,ri,r,n),
    ensures array_copy(s,GcRef::Object(di),d,GcRef::Object(ri),r,n)==HeapOutcome::Invalid,
{lemma_array_copy_oob(s,di,ri,d,r,n,dd,rd);}
proof fn incorrect_fill_wraps_out_of_bounds(s:GcHeapState,i:nat,v:GcValue,decl:FieldDecl)
    requires array_decl(s,i)==Some(decl),decl.mutable,field_input_ok(s.heap,decl,v),s.fields[i as int].len()<=u32::MAX as nat,
    ensures array_fill(s,GcRef::Object(i),u32::MAX,2,v)!=HeapOutcome::Trap(HeapTrap::ArrayBounds,s),
{lemma_array_fill_oob(s,i,u32::MAX,2,v,decl);}
proof fn incorrect_overlap_copy_reads_mutated_destination()
    ensures copied_array(seq![GcValue::I32(1),GcValue::I32(2),GcValue::I32(3)],seq![GcValue::I32(1),GcValue::I32(2),GcValue::I32(3)],1,0,2)[2]==GcValue::I32(1),
{}
proof fn incorrect_fill_changes_outside_span(s:GcHeapState,i:nat,start:u32,count:u32,v:GcValue,decl:FieldDecl,j:int)
    requires array_decl(s,i)==Some(decl),decl.mutable,field_input_ok(s.heap,decl,v),array_span_ok(s,i,start,count),
        0<=j<s.fields[i as int].len(),!(start<=j<(start as nat)+(count as nat)),
    ensures match array_fill(s,GcRef::Object(i),start,count,v){HeapOutcome::Write(out)=>out.fields[i as int][j]!=s.fields[i as int][j],_=>false},
{lemma_array_fill_scope(s,i,start,count,v,decl);}
proof fn incorrect_copy_modifies_other_object(s:GcHeapState,di:nat,ri:nat,d:u32,r:u32,n:u32,dd:FieldDecl,rd:FieldDecl,k:int)
    requires array_copy_types(s,di,ri,dd,rd),array_span_ok(s,di,d,n),array_span_ok(s,ri,r,n),0<=k<s.fields.len(),k!=di,
    ensures match array_copy(s,GcRef::Object(di),d,GcRef::Object(ri),r,n){HeapOutcome::Write(out)=>out.fields[k]!=s.fields[k],_=>false},
{lemma_array_copy_snapshot(s,di,ri,d,r,n,dd,rd);}
proof fn incorrect_zero_copy_mutates(s:GcHeapState,di:nat,ri:nat,d:u32,r:u32,dd:FieldDecl,rd:FieldDecl)
    requires array_copy_types(s,di,ri,dd,rd),array_span_ok(s,di,d,0),array_span_ok(s,ri,r,0),
    ensures array_copy(s,GcRef::Object(di),d,GcRef::Object(ri),r,0)!=HeapOutcome::Write(s),
{lemma_array_copy_zero(s,di,ri,d,r,dd,rd);}
proof fn incorrect_null_source_copy_is_invalid(s:GcHeapState,dst:GcRef,d:u32,r:u32,n:u32)
    ensures array_copy(s,dst,d,GcRef::Null,r,n)==HeapOutcome::Invalid,
{lemma_null_array_bulk(s,dst,d,r,n,GcValue::I32(0));}
}
