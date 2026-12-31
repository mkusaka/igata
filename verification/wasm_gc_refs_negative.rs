//! Incorrect GC reference identity, i31 and null/shared cast contracts.
mod wasm_gc_refs;
use vstd::prelude::*;
use wasm_gc_refs::*;
verus! {
pub open spec fn empty_heap()->GcHeap{GcHeap{types:Seq::empty(),objects:Seq::empty()}}
pub open spec fn heap()->GcHeap{
    GcHeap{types:seq![GcTypeDef{kind:GcTypeKind::Struct,shared:false,resolved_supertypes:Set::empty()},
        GcTypeDef{kind:GcTypeKind::Struct,shared:false,resolved_supertypes:Set::empty()},
        GcTypeDef{kind:GcTypeKind::Struct,shared:false,resolved_supertypes:Set::<nat>::empty().insert(0)}],
        objects:seq![GcObject{type_index:1},GcObject{type_index:2}]}
}
pub open spec fn typed(t:nat)->GcRefType{GcRefType{nullable:false,shared:false,kind:GcHeapKind::Typed(t)}}
proof fn incorrect_i31_unsigned_keeps_original_bit31()
    ensures i31_get(i31_new(0xffff_ffffu32,false),false)==GcIntOutcome::Value(0xffff_ffffu32),
{lemma_i31_mask(0xffff_ffffu32,false,empty_heap());}
proof fn incorrect_i31_signed_uses_bit31_instead_of_bit30()
    ensures i31_get(i31_new(0x4000_0000u32,false),true)==GcIntOutcome::Value(0x4000_0000u32),
{lemma_i31_mask(0x4000_0000u32,false,empty_heap());}
proof fn incorrect_null_i31_get_returns_zero()
    ensures i31_get(GcRef::Null,true)==GcIntOutcome::Value(0),
{lemma_i31_null_traps();}
proof fn incorrect_nullable_null_cast_traps()
    ensures gc_ref_cast(empty_heap(),GcRef::Null,GcRefType{nullable:true,shared:false,kind:GcHeapKind::Eq})==GcCastOutcome::Trap(GcTrap::CastFailure),
{lemma_nullable_cast(empty_heap(),GcRefType{nullable:true,shared:false,kind:GcHeapKind::Eq});}
proof fn incorrect_nonnullable_null_cast_succeeds()
    ensures gc_ref_cast(empty_heap(),GcRef::Null,GcRefType{nullable:false,shared:true,kind:GcHeapKind::Any})==GcCastOutcome::Value(GcRef::Null),
{lemma_nullable_cast(empty_heap(),GcRefType{nullable:false,shared:true,kind:GcHeapKind::Any});}
proof fn incorrect_shared_i31_matches_unshared_eq()
    ensures gc_matches(empty_heap(),i31_new(7,true),GcRefType{nullable:false,shared:false,kind:GcHeapKind::Eq}),
{lemma_i31_shared_type(empty_heap(),7,true,GcRefType{nullable:false,shared:false,kind:GcHeapKind::Eq});}
proof fn incorrect_same_struct_shape_aliases_distinct_resolved_types()
    ensures gc_ref_cast(heap(),GcRef::Object(0),typed(0))==GcCastOutcome::Value(GcRef::Object(0)),
{
    assert(gc_ref_valid(heap(),GcRef::Object(0)));
    lemma_resolved_identity_no_implicit_shape_alias(heap(),0,0);
}
proof fn incorrect_valid_resolved_subtype_rejected()
    ensures gc_ref_cast(heap(),GcRef::Object(1),typed(0))==GcCastOutcome::Trap(GcTrap::CastFailure),
{
    assert(resolved_subtype(heap(),2,0));lemma_typed_object_cast(heap(),1,0);
    lemma_ref_test_cast(heap(),GcRef::Object(1),typed(0));
}
proof fn incorrect_successful_cast_changes_reference_identity()
    ensures gc_ref_cast(heap(),GcRef::Object(1),typed(0))==GcCastOutcome::Value(GcRef::Object(0)),
{
    assert(resolved_subtype(heap(),2,0));lemma_typed_object_cast(heap(),1,0);
    lemma_ref_test_cast(heap(),GcRef::Object(1),typed(0));
}
}
