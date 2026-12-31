//! Independent GC reference identity, null and cast-control projection.
//! Static reference typing/label transfer and shared concurrent runtime are
//! separate; successful branch/fallthrough preserves reference identity.
#[path="wasm_gc_refs.rs"]
pub mod wasm_gc_refs;
use vstd::prelude::*;
use wasm_gc_refs::*;
verus! {
pub open spec fn gc_eq_input(heap:GcHeap,r:GcRef,shared:bool)->bool{
    gc_matches(heap,r,GcRefType{nullable:true,shared,kind:GcHeapKind::Eq})
}
pub open spec fn gc_ref_eq(heap:GcHeap,a:GcRef,b:GcRef,shared:bool)->GcIntOutcome{
    if !gc_eq_input(heap,a,shared)||!gc_eq_input(heap,b,shared){GcIntOutcome::Invalid}
    else{GcIntOutcome::Value(if a==b{1}else{0})}
}
pub open spec fn gc_ref_is_null(heap:GcHeap,r:GcRef)->GcIntOutcome{
    if !gc_ref_valid(heap,r){GcIntOutcome::Invalid}
    else{GcIntOutcome::Value(if r==GcRef::Null{1}else{0})}
}
pub open spec fn gc_ref_as_non_null(heap:GcHeap,r:GcRef)->GcCastOutcome{
    if !gc_ref_valid(heap,r){GcCastOutcome::Invalid}
    else if r==GcRef::Null{GcCastOutcome::Trap(GcTrap::NullReference)}
    else{GcCastOutcome::Value(r)}
}
pub ghost enum CastBranchOutcome{Branch(GcRef),Fallthrough(GcRef),Invalid}
pub open spec fn gc_br_on_cast(heap:GcHeap,r:GcRef,target:GcRefType,branch_on_fail:bool)->CastBranchOutcome{
    if !gc_ref_valid(heap,r)||!gc_ref_type_valid(heap,target){CastBranchOutcome::Invalid}
    else if gc_matches(heap,r,target)!=branch_on_fail{CastBranchOutcome::Branch(r)}
    else{CastBranchOutcome::Fallthrough(r)}
}
pub proof fn lemma_gc_eq_i31(heap:GcHeap,a:u32,b:u32,shared:bool)
    ensures gc_ref_eq(heap,i31_new(a,shared),i31_new(b,shared),shared)==GcIntOutcome::Value(
        if a&0x7fff_ffffu32==b&0x7fff_ffffu32{1}else{0}),
{
    let ty=GcRefType{nullable:true,shared,kind:GcHeapKind::Eq};
    lemma_i31_shared_type(heap,a,shared,ty);lemma_i31_shared_type(heap,b,shared,ty);
}
pub proof fn lemma_gc_eq_objects(heap:GcHeap,a:nat,b:nat,shared:bool)
    requires gc_eq_input(heap,GcRef::Object(a),shared),gc_eq_input(heap,GcRef::Object(b),shared),
    ensures gc_ref_eq(heap,GcRef::Object(a),GcRef::Object(b),shared)==GcIntOutcome::Value(if a==b{1}else{0}),
{}
pub proof fn lemma_gc_null_identity(heap:GcHeap,r:GcRef,shared:bool)
    requires gc_eq_input(heap,r,shared),
    ensures gc_ref_eq(heap,r,GcRef::Null,shared)==GcIntOutcome::Value(if r==GcRef::Null{1}else{0}),
        gc_ref_eq(heap,GcRef::Null,r,shared)==GcIntOutcome::Value(if r==GcRef::Null{1}else{0}),
{}
pub proof fn lemma_gc_non_null(heap:GcHeap,r:GcRef)
    requires gc_ref_valid(heap,r),
    ensures gc_ref_is_null(heap,r)==GcIntOutcome::Value(if r==GcRef::Null{1}else{0}),
        gc_ref_as_non_null(heap,r)==if r==GcRef::Null{GcCastOutcome::Trap(GcTrap::NullReference)}else{GcCastOutcome::Value(r)},
{}
pub proof fn lemma_cast_branch_complement(heap:GcHeap,r:GcRef,target:GcRefType)
    requires gc_ref_valid(heap,r),gc_ref_type_valid(heap,target),
    ensures if gc_matches(heap,r,target){
        gc_br_on_cast(heap,r,target,false)==CastBranchOutcome::Branch(r)
        &&gc_br_on_cast(heap,r,target,true)==CastBranchOutcome::Fallthrough(r)
    }else{
        gc_br_on_cast(heap,r,target,false)==CastBranchOutcome::Fallthrough(r)
        &&gc_br_on_cast(heap,r,target,true)==CastBranchOutcome::Branch(r)
    },
{}
pub proof fn lemma_null_cast_branch(heap:GcHeap,target:GcRefType)
    requires gc_ref_type_valid(heap,target),
    ensures gc_br_on_cast(heap,GcRef::Null,target,false)==(if target.nullable{CastBranchOutcome::Branch(GcRef::Null)}else{CastBranchOutcome::Fallthrough(GcRef::Null)}),
        gc_br_on_cast(heap,GcRef::Null,target,true)==(if target.nullable{CastBranchOutcome::Fallthrough(GcRef::Null)}else{CastBranchOutcome::Branch(GcRef::Null)}),
{lemma_cast_branch_complement(heap,GcRef::Null,target);}
}
