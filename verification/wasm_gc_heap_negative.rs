//! False contracts for exact-layout heap access/allocation projection.
mod wasm_gc_heap;
use vstd::prelude::*;
use wasm_gc_heap::*;
use wasm_gc_heap::wasm_gc_refs::*;
verus! {
proof fn incorrect_null_struct_read_is_invalid(s:GcHeapState)
    ensures heap_get(s,GcRef::Null,GcAccess::StructField(0),FieldRead::Plain)==HeapOutcome::Invalid,
{lemma_null_heap_access(s,GcAccess::StructField(0),FieldRead::Plain,GcValue::I32(0));}
proof fn incorrect_null_array_write_is_invalid(s:GcHeapState,v:GcValue)
    ensures heap_set(s,GcRef::Null,GcAccess::ArrayIndex(0),v)==HeapOutcome::Invalid,
{lemma_null_heap_access(s,GcAccess::ArrayIndex(0),FieldRead::Plain,v);}
proof fn incorrect_oob_array_read_does_not_trap(s:GcHeapState,i:nat,index:u32,decl:FieldDecl)
    requires cell_decl(s,i,GcAccess::ArrayIndex(index))==Some(decl),index>=s.fields[i as int].len(),
    ensures heap_get(s,GcRef::Object(i),GcAccess::ArrayIndex(index),FieldRead::Plain)!=HeapOutcome::Trap(HeapTrap::ArrayBounds,s),
{lemma_array_oob_heap_access(s,i,index,decl,FieldRead::Plain,GcValue::I32(0));}
proof fn incorrect_oob_array_write_does_not_trap(s:GcHeapState,i:nat,index:u32,decl:FieldDecl,v:GcValue)
    requires cell_decl(s,i,GcAccess::ArrayIndex(index))==Some(decl),index>=s.fields[i as int].len(),
    ensures heap_set(s,GcRef::Object(i),GcAccess::ArrayIndex(index),v)!=HeapOutcome::Trap(HeapTrap::ArrayBounds,s),
{lemma_array_oob_heap_access(s,i,index,decl,FieldRead::Plain,v);}
proof fn incorrect_packed8_keeps_high_bits()
    ensures encode_field(FieldDecl{kind:FieldKind::Packed8,mutable:true},GcValue::I32(0x1234))==GcValue::I32(0x1234),
{assert((0x1234u32&0xffu32)==0x34u32)by(bit_vector);}
proof fn incorrect_packed16_signed_reads_unsigned()
    ensures read_field(FieldDecl{kind:FieldKind::Packed16,mutable:true},GcValue::I32(0x8000),FieldRead::Signed)==Some(GcValue::I32(0x8000)),
{assert((0x8000u32|0xffff_0000u32)==0xffff_8000u32)by(bit_vector);}
proof fn incorrect_valid_write_changes_heap_metadata(s:GcHeapState,i:nat,a:GcAccess,v:GcValue,decl:FieldDecl)
    requires cell_decl(s,i,a)==Some(decl),access_index(a)<s.fields[i as int].len(),decl.mutable,field_input_ok(s.heap,decl,v),
    ensures match heap_set(s,GcRef::Object(i),a,v){HeapOutcome::Write(out)=>out.heap!=s.heap,_=>false},
{lemma_heap_write_scope(s,i,a,v,decl);}
proof fn incorrect_valid_write_changes_other_object(s:GcHeapState,i:nat,a:GcAccess,v:GcValue,decl:FieldDecl,k:int)
    requires cell_decl(s,i,a)==Some(decl),access_index(a)<s.fields[i as int].len(),decl.mutable,field_input_ok(s.heap,decl,v),0<=k<s.fields.len(),k!=i,
    ensures match heap_set(s,GcRef::Object(i),a,v){HeapOutcome::Write(out)=>out.fields[k]!=s.fields[k],_=>false},
{lemma_heap_write_scope(s,i,a,v,decl);}
proof fn incorrect_allocation_reuses_existing_id(s:GcHeapState,t:nat,values:Seq<GcValue>)
    requires allocation_input_ok(s,t,values),s.heap.objects.len()>0,
    ensures match allocate_object(s,t,values){HeapOutcome::Allocated(GcRef::Object(i),_)=>i<s.heap.objects.len(),_=>false},
{lemma_allocate_identity(s,t,values);}
proof fn incorrect_allocation_changes_existing_field(s:GcHeapState,t:nat,values:Seq<GcValue>,k:int)
    requires allocation_input_ok(s,t,values),0<=k<s.fields.len(),
    ensures match allocate_object(s,t,values){HeapOutcome::Allocated(_,out)=>out.fields[k]!=s.fields[k],_=>false},
{lemma_allocate_identity(s,t,values);}
}
