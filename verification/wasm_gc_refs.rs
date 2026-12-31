//! Independent resolved GC reference identity/subtyping and i31 source cut.
//! Function/extern refs, typed heap fields and module subtype validation
//! are separate obligations.
use vstd::prelude::*;
use vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse;
verus! {
pub ghost enum GcTypeKind{Struct,Array}
pub ghost struct GcTypeDef{pub kind:GcTypeKind,pub shared:bool,pub resolved_supertypes:Set<nat>}
pub ghost struct GcObject{pub type_index:nat}
pub ghost struct GcHeap{pub types:Seq<GcTypeDef>,pub objects:Seq<GcObject>}
pub ghost enum GcRef{Null,I31{bits:u32,shared:bool},Object(nat)}
pub ghost enum GcHeapKind{Any,Eq,I31,Struct,Array,Typed(nat)}
pub ghost struct GcRefType{pub nullable:bool,pub shared:bool,pub kind:GcHeapKind}
pub ghost enum GcTrap{NullReference,CastFailure}
pub ghost enum GcIntOutcome{Value(u32),Trap(GcTrap),Invalid}
pub ghost enum GcCastOutcome{Value(GcRef),Trap(GcTrap),Invalid}
pub open spec fn gc_ref_valid(heap:GcHeap,r:GcRef)->bool{
    match r{
        GcRef::Null=>true,
        GcRef::I31{bits,..}=>bits<=0x7fff_ffffu32,
        GcRef::Object(i)=>i<heap.objects.len()&&heap.objects[i as int].type_index<heap.types.len(),
    }
}
pub open spec fn gc_ref_type_valid(heap:GcHeap,ty:GcRefType)->bool{
    match ty.kind{GcHeapKind::Typed(t)=>t<heap.types.len()&&heap.types[t as int].shared==ty.shared,_=>true}
}
pub open spec fn resolved_subtype(heap:GcHeap,actual:nat,expected:nat)->bool{
    actual<heap.types.len()&&expected<heap.types.len()&&heap.types[actual as int].shared==heap.types[expected as int].shared
      &&(actual==expected||heap.types[actual as int].resolved_supertypes.contains(expected))
}
pub open spec fn gc_matches(heap:GcHeap,r:GcRef,ty:GcRefType)->bool{
    if !gc_ref_valid(heap,r)||!gc_ref_type_valid(heap,ty){false}else{
        match r{
            GcRef::Null=>ty.nullable,
            GcRef::I31{shared,..}=>shared==ty.shared&&match ty.kind{GcHeapKind::Any|GcHeapKind::Eq|GcHeapKind::I31=>true,_=>false},
            GcRef::Object(i)=>{
                let t=heap.objects[i as int].type_index;let d=heap.types[t as int];
                d.shared==ty.shared&&match ty.kind{
                    GcHeapKind::Any|GcHeapKind::Eq=>true,
                    GcHeapKind::Struct=>d.kind==GcTypeKind::Struct,
                    GcHeapKind::Array=>d.kind==GcTypeKind::Array,
                    GcHeapKind::Typed(expected)=>resolved_subtype(heap,t,expected),
                    GcHeapKind::I31=>false,
                }
            },
        }
    }
}
pub open spec fn gc_ref_test(heap:GcHeap,r:GcRef,ty:GcRefType)->GcIntOutcome{
    if !gc_ref_valid(heap,r)||!gc_ref_type_valid(heap,ty){GcIntOutcome::Invalid}
    else{GcIntOutcome::Value(if gc_matches(heap,r,ty){1}else{0})}
}
pub open spec fn gc_ref_cast(heap:GcHeap,r:GcRef,ty:GcRefType)->GcCastOutcome{
    if !gc_ref_valid(heap,r)||!gc_ref_type_valid(heap,ty){GcCastOutcome::Invalid}
    else if gc_matches(heap,r,ty){GcCastOutcome::Value(r)}else{GcCastOutcome::Trap(GcTrap::CastFailure)}
}
pub open spec fn i31_new(raw:u32,shared:bool)->GcRef{GcRef::I31{bits:raw&0x7fff_ffffu32,shared}}
pub open spec fn i31_signed(bits:u32)->u32{
    if bits<0x4000_0000u32{bits}else{bits|0x8000_0000u32}
}
pub open spec fn i31_get(r:GcRef,signed:bool)->GcIntOutcome{
    match r{
        GcRef::Null=>GcIntOutcome::Trap(GcTrap::NullReference),
        GcRef::I31{bits,..}=>if bits>0x7fff_ffffu32{GcIntOutcome::Invalid}
            else{GcIntOutcome::Value(if signed{i31_signed(bits)}else{bits})},
        _=>GcIntOutcome::Invalid,
    }
}
pub proof fn lemma_i31_mask(raw:u32,shared:bool,heap:GcHeap)
    ensures gc_ref_valid(heap,i31_new(raw,shared)),
        i31_get(i31_new(raw,shared),false)==GcIntOutcome::Value(raw&0x7fff_ffffu32),
        i31_get(i31_new(raw,shared),true)==GcIntOutcome::Value(if raw&0x4000_0000u32==0{raw&0x7fff_ffffu32}else{raw|0x8000_0000u32}),
{
    assert((raw&0x7fff_ffffu32)<=0x7fff_ffffu32)by(bit_vector);
    assert(((raw&0x7fff_ffffu32)<0x4000_0000u32)==(raw&0x4000_0000u32==0))by(bit_vector);
    // Sign extension copies bit 30 into bit 31; any original bit 31 is
    // irrelevant to the unsigned i31 storage representation.
    assert(((raw&0x7fff_ffffu32)|0x8000_0000u32)==(raw|0x8000_0000u32))by(bit_vector);
}
pub proof fn lemma_i31_signed_math(bits:u32)
    requires bits<=0x7fff_ffffu32,
    ensures i31_signed(bits) as int==(if bits<0x4000_0000u32{bits as int}else{(bits as int)-2147483648})%4294967296,
{
    if bits>=0x4000_0000u32{
        assert((bits|0x8000_0000u32)==bits.wrapping_add(0x8000_0000u32))
            by(bit_vector)requires bits<=0x7fff_ffffu32;
        assert(bits as int+2147483648<4294967296);
        assert((bits|0x8000_0000u32) as int==bits as int+2147483648);
        lemma_fundamental_div_mod_converse((bits as int)-2147483648,4294967296,-1,(bits as int)+2147483648);
    }else{
        lemma_fundamental_div_mod_converse(bits as int,4294967296,0,bits as int);
    }
}
pub proof fn lemma_i31_null_traps()
    ensures i31_get(GcRef::Null,true)==GcIntOutcome::Trap(GcTrap::NullReference),
        i31_get(GcRef::Null,false)==GcIntOutcome::Trap(GcTrap::NullReference),
{}
pub proof fn lemma_ref_test_cast(heap:GcHeap,r:GcRef,ty:GcRefType)
    requires gc_ref_valid(heap,r),gc_ref_type_valid(heap,ty),
    ensures gc_ref_test(heap,r,ty)==GcIntOutcome::Value(if gc_matches(heap,r,ty){1}else{0}),
        gc_ref_cast(heap,r,ty)==if gc_matches(heap,r,ty){GcCastOutcome::Value(r)}else{GcCastOutcome::Trap(GcTrap::CastFailure)},
{}
pub proof fn lemma_nullable_cast(heap:GcHeap,ty:GcRefType)
    requires gc_ref_type_valid(heap,ty),
    ensures gc_ref_test(heap,GcRef::Null,ty)==GcIntOutcome::Value(if ty.nullable{1}else{0}),
        gc_ref_cast(heap,GcRef::Null,ty)==if ty.nullable{GcCastOutcome::Value(GcRef::Null)}else{GcCastOutcome::Trap(GcTrap::CastFailure)},
{}
pub proof fn lemma_i31_shared_type(heap:GcHeap,raw:u32,shared:bool,ty:GcRefType)
    requires gc_ref_type_valid(heap,ty),
    ensures gc_matches(heap,i31_new(raw,shared),ty)==(shared==ty.shared&&match ty.kind{
        GcHeapKind::Any|GcHeapKind::Eq|GcHeapKind::I31=>true,_=>false}),
{
    lemma_i31_mask(raw,shared,heap);
}
pub proof fn lemma_typed_object_cast(heap:GcHeap,i:nat,t:nat)
    requires gc_ref_valid(heap,GcRef::Object(i)),t<heap.types.len(),
    ensures gc_matches(heap,GcRef::Object(i),GcRefType{nullable:false,shared:heap.types[t as int].shared,kind:GcHeapKind::Typed(t)})
        ==resolved_subtype(heap,heap.objects[i as int].type_index,t),
{}
pub proof fn lemma_resolved_identity_no_implicit_shape_alias(heap:GcHeap,i:nat,t:nat)
    requires gc_ref_valid(heap,GcRef::Object(i)),t<heap.types.len(),heap.objects[i as int].type_index!=t,
        !heap.types[heap.objects[i as int].type_index as int].resolved_supertypes.contains(t),
    ensures gc_ref_cast(heap,GcRef::Object(i),GcRefType{nullable:false,shared:heap.types[t as int].shared,kind:GcHeapKind::Typed(t)})
        ==GcCastOutcome::Trap(GcTrap::CastFailure),
{
    lemma_typed_object_cast(heap,i,t);
}
}
