mod wasm_gc_ref_control;
use vstd::prelude::*;
use wasm_gc_ref_control::*;
use wasm_gc_ref_control::wasm_gc_refs::*;
verus! {
proof fn incorrect_i31_high_bit_part_of_equality(h:GcHeap,shared:bool)
    ensures gc_ref_eq(h,i31_new(1,shared),i31_new(0x8000_0001,shared),shared)==GcIntOutcome::Value(0),
{
    assert((1u32&0x7fff_ffffu32)==(0x8000_0001u32&0x7fff_ffffu32))by(bit_vector);
    lemma_gc_eq_i31(h,1,0x8000_0001,shared);
}
proof fn incorrect_distinct_objects_compare_equal(h:GcHeap,a:nat,b:nat,shared:bool)
    requires a!=b,gc_eq_input(h,GcRef::Object(a),shared),gc_eq_input(h,GcRef::Object(b),shared),
    ensures gc_ref_eq(h,GcRef::Object(a),GcRef::Object(b),shared)==GcIntOutcome::Value(1),
{lemma_gc_eq_objects(h,a,b,shared);}
proof fn incorrect_null_equals_non_null(h:GcHeap,r:GcRef,shared:bool)
    requires gc_eq_input(h,r,shared),r!=GcRef::Null,
    ensures gc_ref_eq(h,r,GcRef::Null,shared)==GcIntOutcome::Value(1),
{lemma_gc_null_identity(h,r,shared);}
proof fn incorrect_as_non_null_keeps_null(h:GcHeap)
    ensures gc_ref_as_non_null(h,GcRef::Null)==GcCastOutcome::Value(GcRef::Null),
{lemma_gc_non_null(h,GcRef::Null);}
proof fn incorrect_ref_as_non_null_can_change_identity(h:GcHeap,r:GcRef)
    requires gc_ref_valid(h,r),r!=GcRef::Null,
    ensures gc_ref_as_non_null(h,r)!=GcCastOutcome::Value(r),
{lemma_gc_non_null(h,r);}
proof fn incorrect_br_on_cast_fail_same_as_success(h:GcHeap,r:GcRef,target:GcRefType)
    requires gc_ref_valid(h,r),gc_ref_type_valid(h,target),
    ensures gc_br_on_cast(h,r,target,false)==gc_br_on_cast(h,r,target,true),
{lemma_cast_branch_complement(h,r,target);}
proof fn incorrect_nullable_cast_branch_falls_through_null(h:GcHeap,target:GcRefType)
    requires gc_ref_type_valid(h,target),target.nullable,
    ensures gc_br_on_cast(h,GcRef::Null,target,false)==CastBranchOutcome::Fallthrough(GcRef::Null),
{lemma_null_cast_branch(h,target);}
}
