//! Independent exact-layout GC array length/fill/copy projection. Copy reads
//! from the old source snapshot even if the same destination array overlaps.
//! The dynamic type graph and storage-subtyping validation are external.
#[path="wasm_gc_heap.rs"]
pub mod wasm_gc_heap;
use vstd::prelude::*;
use wasm_gc_heap::*;
use wasm_gc_heap::wasm_gc_refs::*;
verus! {
pub open spec fn array_decl(s:GcHeapState,i:nat)->Option<FieldDecl>{
    cell_decl(s,i,GcAccess::ArrayIndex(0))
}
pub open spec fn array_span_ok(s:GcHeapState,i:nat,start:u32,count:u32)->bool{
    i<s.fields.len()&&(start as nat)+(count as nat)<=s.fields[i as int].len()
}
#[verifier::opaque]
pub open spec fn array_len(s:GcHeapState,r:GcRef)->HeapOutcome{
    match r{
        GcRef::Null=>HeapOutcome::Trap(HeapTrap::NullReference,s),
        GcRef::Object(i)=>if array_decl(s,i).is_some()&&s.fields[i as int].len()<=u32::MAX as nat{
            HeapOutcome::Read(GcValue::I32(s.fields[i as int].len() as u32))
        }else{HeapOutcome::Invalid},
        _=>HeapOutcome::Invalid,
    }
}
pub open spec fn filled_array(old:Seq<GcValue>,start:u32,count:u32,v:GcValue)->Seq<GcValue>{
    Seq::new(old.len(),|j:int|if start<=j<(start as nat)+(count as nat){v}else{old[j]})
}
pub open spec fn copied_array(dst:Seq<GcValue>,src:Seq<GcValue>,d:u32,r:u32,n:u32)->Seq<GcValue>{
    Seq::new(dst.len(),|j:int|if d<=j<(d as nat)+(n as nat){src[(r as int)+(j-d as int)]}else{dst[j]})
}
#[verifier::opaque]
pub open spec fn array_fill(s:GcHeapState,r:GcRef,start:u32,count:u32,v:GcValue)->HeapOutcome{
    match r{
        GcRef::Null=>HeapOutcome::Trap(HeapTrap::NullReference,s),
        GcRef::Object(i)=>match array_decl(s,i){
            None=>HeapOutcome::Invalid,
            Some(decl)=>if !decl.mutable||!field_input_ok(s.heap,decl,v){HeapOutcome::Invalid}
                else if !array_span_ok(s,i,start,count){HeapOutcome::Trap(HeapTrap::ArrayBounds,s)}
                else{HeapOutcome::Write(GcHeapState{fields:s.fields.update(i as int,filled_array(s.fields[i as int],start,count,encode_field(decl,v))),..s})},
        },
        _=>HeapOutcome::Invalid,
    }
}
// Conservative exact-storage-kind projection. Nominal subtype-derived
// compatibility for covariant reference arrays needs a separate proof.
pub open spec fn array_copy_types(s:GcHeapState,d:nat,r:nat,dd:FieldDecl,rd:FieldDecl)->bool{
    array_decl(s,d)==Some(dd)&&array_decl(s,r)==Some(rd)&&dd.mutable&&dd.kind==rd.kind
}
#[verifier::opaque]
pub open spec fn array_copy(s:GcHeapState,dst:GcRef,d:u32,src:GcRef,r:u32,n:u32)->HeapOutcome{
    match(dst,src){
        (GcRef::Null,_)|(_,GcRef::Null)=>HeapOutcome::Trap(HeapTrap::NullReference,s),
        (GcRef::Object(di),GcRef::Object(ri))=>match(array_decl(s,di),array_decl(s,ri)){
            (Some(dd),Some(rd))=>if !array_copy_types(s,di,ri,dd,rd){HeapOutcome::Invalid}
                else if !array_span_ok(s,di,d,n)||!array_span_ok(s,ri,r,n){HeapOutcome::Trap(HeapTrap::ArrayBounds,s)}
                else{HeapOutcome::Write(GcHeapState{fields:s.fields.update(di as int,copied_array(s.fields[di as int],s.fields[ri as int],d,r,n)),..s})},
            _=>HeapOutcome::Invalid,
        },_=>HeapOutcome::Invalid,
    }
}
pub proof fn lemma_array_len(s:GcHeapState,i:nat,decl:FieldDecl)
    requires array_decl(s,i)==Some(decl),s.fields[i as int].len()<=u32::MAX as nat,
    ensures array_len(s,GcRef::Object(i))==HeapOutcome::Read(GcValue::I32(s.fields[i as int].len() as u32)),
{reveal(array_len);}
pub proof fn lemma_array_fill_scope(s:GcHeapState,i:nat,start:u32,count:u32,v:GcValue,decl:FieldDecl)
    requires array_decl(s,i)==Some(decl),decl.mutable,field_input_ok(s.heap,decl,v),array_span_ok(s,i,start,count),
    ensures ({
        let updated=filled_array(s.fields[i as int],start,count,encode_field(decl,v));
        let out=GcHeapState{fields:s.fields.update(i as int,updated),..s};
        array_fill(s,GcRef::Object(i),start,count,v)==HeapOutcome::Write(out)
        &&out.heap==s.heap&&out.store==s.store&&out.layouts==s.layouts
        &&updated.len()==s.fields[i as int].len()
        &&(forall |j:int|0<=j<updated.len()==>#[trigger] updated[j]==
            if start<=j<(start as nat)+(count as nat){encode_field(decl,v)}else{s.fields[i as int][j]})
        &&(forall |j:int|0<=j<s.fields.len()&&j!=i==>#[trigger] out.fields[j]==s.fields[j])
    }),
{
    reveal(array_fill);lemma_encode_field_valid(s.heap,decl,v);
}
pub proof fn lemma_array_copy_snapshot(s:GcHeapState,di:nat,ri:nat,d:u32,r:u32,n:u32,dd:FieldDecl,rd:FieldDecl)
    requires array_copy_types(s,di,ri,dd,rd),array_span_ok(s,di,d,n),array_span_ok(s,ri,r,n),
    ensures ({
        let updated=copied_array(s.fields[di as int],s.fields[ri as int],d,r,n);
        let out=GcHeapState{fields:s.fields.update(di as int,updated),..s};
        array_copy(s,GcRef::Object(di),d,GcRef::Object(ri),r,n)==HeapOutcome::Write(out)
        &&out.heap==s.heap&&out.store==s.store&&out.layouts==s.layouts
        &&updated.len()==s.fields[di as int].len()
        &&(forall |j:int|0<=j<updated.len()==>#[trigger] updated[j]==
          if d<=j<(d as nat)+(n as nat){s.fields[ri as int][r as int+j-d as int]}else{s.fields[di as int][j]})
        &&(forall |j:int|0<=j<s.fields.len()&&j!=di==>#[trigger] out.fields[j]==s.fields[j])
    }),
{reveal(array_copy);}
pub proof fn lemma_array_copy_zero(s:GcHeapState,di:nat,ri:nat,d:u32,r:u32,dd:FieldDecl,rd:FieldDecl)
    requires array_copy_types(s,di,ri,dd,rd),array_span_ok(s,di,d,0),array_span_ok(s,ri,r,0),
    ensures array_copy(s,GcRef::Object(di),d,GcRef::Object(ri),r,0)==HeapOutcome::Write(s),
{
    lemma_array_copy_snapshot(s,di,ri,d,r,0,dd,rd);
    assert(copied_array(s.fields[di as int],s.fields[ri as int],d,r,0) =~= s.fields[di as int]);
    assert(s.fields.update(di as int,s.fields[di as int]) =~= s.fields);
}
pub proof fn lemma_array_copy_oob(s:GcHeapState,di:nat,ri:nat,d:u32,r:u32,n:u32,dd:FieldDecl,rd:FieldDecl)
    requires array_copy_types(s,di,ri,dd,rd),!array_span_ok(s,di,d,n)||!array_span_ok(s,ri,r,n),
    ensures array_copy(s,GcRef::Object(di),d,GcRef::Object(ri),r,n)==HeapOutcome::Trap(HeapTrap::ArrayBounds,s),
{reveal(array_copy);}
pub proof fn lemma_array_fill_oob(s:GcHeapState,i:nat,start:u32,count:u32,v:GcValue,decl:FieldDecl)
    requires array_decl(s,i)==Some(decl),decl.mutable,field_input_ok(s.heap,decl,v),!array_span_ok(s,i,start,count),
    ensures array_fill(s,GcRef::Object(i),start,count,v)==HeapOutcome::Trap(HeapTrap::ArrayBounds,s),
{reveal(array_fill);}
pub proof fn lemma_null_array_bulk(s:GcHeapState,other:GcRef,d:u32,r:u32,n:u32,v:GcValue)
    ensures array_len(s,GcRef::Null)==HeapOutcome::Trap(HeapTrap::NullReference,s),
        array_fill(s,GcRef::Null,d,n,v)==HeapOutcome::Trap(HeapTrap::NullReference,s),
        array_copy(s,GcRef::Null,d,other,r,n)==HeapOutcome::Trap(HeapTrap::NullReference,s),
        array_copy(s,other,d,GcRef::Null,r,n)==HeapOutcome::Trap(HeapTrap::NullReference,s),
{reveal(array_len);reveal(array_fill);reveal(array_copy);}
}
