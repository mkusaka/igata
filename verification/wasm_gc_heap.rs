//! Independent GC projected heap cell semantics: exact layout identity,
//! packed field widths, nullable/array bounds traps and preservation.
//! Nominal subtype layout derivation, host/float/v128 field types,
//! allocation failure and shared concurrent object access are separate.
#[path="wasm_gc_refs.rs"]
pub mod wasm_gc_refs;
#[path="wasm_semantics.rs"]
pub mod wasm_semantics;
use vstd::prelude::*;
use wasm_gc_refs::*;
use wasm_semantics::Store;
verus! {
pub ghost enum GcValue{I32(u32),I64(u64),Ref(GcRef)}
pub ghost enum FieldKind{I32,I64,Ref(GcRefType),Packed8,Packed16}
pub ghost struct FieldDecl{pub kind:FieldKind,pub mutable:bool}
pub ghost enum GcLayout{Struct(Seq<FieldDecl>),Array(FieldDecl)}
pub ghost enum FieldRead{Plain,Signed,Unsigned}
pub ghost enum GcAccess{StructField(nat),ArrayIndex(u32)}
pub ghost enum HeapTrap{NullReference,ArrayBounds}
pub ghost struct GcHeapState{
    pub heap:GcHeap,pub layouts:Seq<GcLayout>,pub fields:Seq<Seq<GcValue>>,pub store:Store,
}
pub ghost enum HeapOutcome{
    Read(GcValue),Write(GcHeapState),Allocated(GcRef,GcHeapState),Trap(HeapTrap,GcHeapState),Invalid,
}
pub open spec fn field_input_ok(heap:GcHeap,decl:FieldDecl,v:GcValue)->bool{
    match(decl.kind,v){
        (FieldKind::I32,GcValue::I32(_))|(FieldKind::Packed8,GcValue::I32(_))|(FieldKind::Packed16,GcValue::I32(_))
        |(FieldKind::I64,GcValue::I64(_))=>true,
        (FieldKind::Ref(ty),GcValue::Ref(r))=>gc_matches(heap,r,ty),_=>false,
    }
}
pub open spec fn field_store_ok(heap:GcHeap,decl:FieldDecl,v:GcValue)->bool{
    field_input_ok(heap,decl,v)&&match(decl.kind,v){
        (FieldKind::Packed8,GcValue::I32(n))=>n<256,
        (FieldKind::Packed16,GcValue::I32(n))=>n<65536,
        _=>true,
    }
}
pub open spec fn encode_field(decl:FieldDecl,v:GcValue)->GcValue{
    match(decl.kind,v){
        (FieldKind::Packed8,GcValue::I32(n))=>GcValue::I32(n&0xffu32),
        (FieldKind::Packed16,GcValue::I32(n))=>GcValue::I32(n&0xffffu32),
        _=>v,
    }
}
pub open spec fn read_field(decl:FieldDecl,v:GcValue,read:FieldRead)->Option<GcValue>{
    match(decl.kind,v){
        (FieldKind::Packed8,GcValue::I32(n))=>
            if read==FieldRead::Plain{None}else{Some(GcValue::I32(if read==FieldRead::Signed&&n>=128{n|0xffff_ff00u32}else{n}))},
        (FieldKind::Packed16,GcValue::I32(n))=>
            if read==FieldRead::Plain{None}else{Some(GcValue::I32(if read==FieldRead::Signed&&n>=32768{n|0xffff_0000u32}else{n}))},
        (FieldKind::Packed8,_)|(FieldKind::Packed16,_)=>None,
        _=>if read==FieldRead::Plain{Some(v)}else{None},
    }
}
pub proof fn lemma_encode_field_valid(heap:GcHeap,decl:FieldDecl,v:GcValue)
    requires field_input_ok(heap,decl,v),
    ensures field_store_ok(heap,decl,encode_field(decl,v)),
{
    match v{
        GcValue::I32(n)=>{assert((n&0xffu32)<256u32&&(n&0xffffu32)<65536u32)by(bit_vector);},_=>{},
    }
}

pub open spec fn layout_valid(s:GcHeapState,t:nat)->bool{
    t<s.heap.types.len()&&t<s.layouts.len()&&match s.layouts[t as int]{
        GcLayout::Struct(_)=>s.heap.types[t as int].kind==GcTypeKind::Struct,
        GcLayout::Array(_)=>s.heap.types[t as int].kind==GcTypeKind::Array,
    }
}
pub open spec fn object_layout_ok(s:GcHeapState,i:nat)->bool{
    gc_ref_valid(s.heap,GcRef::Object(i))&&i<s.fields.len()&&layout_valid(s,s.heap.objects[i as int].type_index)
    &&match s.layouts[s.heap.objects[i as int].type_index as int]{
        GcLayout::Struct(decls)=>decls.len()==s.fields[i as int].len(),
        GcLayout::Array(_)=>true,
    }
}
pub open spec fn access_index(a:GcAccess)->nat{
    match a{GcAccess::StructField(i)=>i,GcAccess::ArrayIndex(i)=>i as nat}
}
pub open spec fn cell_decl(s:GcHeapState,i:nat,a:GcAccess)->Option<FieldDecl>{
    if !object_layout_ok(s,i){None}else{
        let layout=s.layouts[s.heap.objects[i as int].type_index as int];
        match(layout,a){
            (GcLayout::Struct(decls),GcAccess::StructField(j))=>if j<decls.len(){Some(decls[j as int])}else{None},
            (GcLayout::Array(decl),GcAccess::ArrayIndex(_))=>Some(decl),_=>None,
        }
    }
}
#[verifier::opaque]
pub open spec fn heap_get(s:GcHeapState,r:GcRef,a:GcAccess,mode:FieldRead)->HeapOutcome{
    match r{
        GcRef::Null=>HeapOutcome::Trap(HeapTrap::NullReference,s),
        GcRef::Object(i)=>match cell_decl(s,i,a){
            None=>HeapOutcome::Invalid,
            Some(decl)=>{let j=access_index(a);
                if j>=s.fields[i as int].len(){HeapOutcome::Trap(HeapTrap::ArrayBounds,s)}
                else{let v=s.fields[i as int][j as int];
                    if !field_store_ok(s.heap,decl,v){HeapOutcome::Invalid}
                    else{match read_field(decl,v,mode){Some(out)=>HeapOutcome::Read(out),None=>HeapOutcome::Invalid}}
                }
            },
        },
        _=>HeapOutcome::Invalid,
    }
}
#[verifier::opaque]
pub open spec fn heap_set(s:GcHeapState,r:GcRef,a:GcAccess,v:GcValue)->HeapOutcome{
    match r{
        GcRef::Null=>HeapOutcome::Trap(HeapTrap::NullReference,s),
        GcRef::Object(i)=>match cell_decl(s,i,a){
            None=>HeapOutcome::Invalid,
            Some(decl)=>{let j=access_index(a);
                if j>=s.fields[i as int].len(){HeapOutcome::Trap(HeapTrap::ArrayBounds,s)}
                else if !decl.mutable||!field_input_ok(s.heap,decl,v){HeapOutcome::Invalid}
                else{HeapOutcome::Write(GcHeapState{fields:s.fields.update(i as int,s.fields[i as int].update(j as int,encode_field(decl,v))),..s})}
            },
        },
        _=>HeapOutcome::Invalid,
    }
}
pub proof fn lemma_heap_write_scope(s:GcHeapState,i:nat,a:GcAccess,v:GcValue,decl:FieldDecl)
    requires cell_decl(s,i,a)==Some(decl),access_index(a)<s.fields[i as int].len(),decl.mutable,field_input_ok(s.heap,decl,v),
    ensures ({
        let j=access_index(a);
        let out=GcHeapState{fields:s.fields.update(i as int,s.fields[i as int].update(j as int,encode_field(decl,v))),..s};
        heap_set(s,GcRef::Object(i),a,v)==HeapOutcome::Write(out)
        &&out.heap==s.heap&&out.layouts==s.layouts&&out.store==s.store
        &&out.fields[i as int][j as int]==encode_field(decl,v)
        &&field_store_ok(s.heap,decl,out.fields[i as int][j as int])
        &&(forall |k:int|0<=k<s.fields.len()&&k!=i==>#[trigger] out.fields[k]==s.fields[k])
        &&(forall |k:int|0<=k<s.fields[i as int].len()&&k!=j==>#[trigger] out.fields[i as int][k]==s.fields[i as int][k])
    }),
{
    lemma_encode_field_valid(s.heap,decl,v);reveal(heap_set);
}
pub proof fn lemma_heap_get_value(s:GcHeapState,i:nat,a:GcAccess,decl:FieldDecl,mode:FieldRead)
    requires cell_decl(s,i,a)==Some(decl),access_index(a)<s.fields[i as int].len(),
        field_store_ok(s.heap,decl,s.fields[i as int][access_index(a) as int]),
        read_field(decl,s.fields[i as int][access_index(a) as int],mode).is_some(),
    ensures heap_get(s,GcRef::Object(i),a,mode)==HeapOutcome::Read(read_field(decl,s.fields[i as int][access_index(a) as int],mode).unwrap()),
{reveal(heap_get);}
pub proof fn lemma_null_heap_access(s:GcHeapState,a:GcAccess,mode:FieldRead,v:GcValue)
    ensures heap_get(s,GcRef::Null,a,mode)==HeapOutcome::Trap(HeapTrap::NullReference,s),
        heap_set(s,GcRef::Null,a,v)==HeapOutcome::Trap(HeapTrap::NullReference,s),
{reveal(heap_get);reveal(heap_set);}
pub proof fn lemma_array_oob_heap_access(s:GcHeapState,i:nat,index:u32,decl:FieldDecl,mode:FieldRead,v:GcValue)
    requires cell_decl(s,i,GcAccess::ArrayIndex(index))==Some(decl),index>=s.fields[i as int].len(),
    ensures heap_get(s,GcRef::Object(i),GcAccess::ArrayIndex(index),mode)==HeapOutcome::Trap(HeapTrap::ArrayBounds,s),
        heap_set(s,GcRef::Object(i),GcAccess::ArrayIndex(index),v)==HeapOutcome::Trap(HeapTrap::ArrayBounds,s),
{reveal(heap_get);reveal(heap_set);}

pub open spec fn allocation_input_ok(s:GcHeapState,t:nat,values:Seq<GcValue>)->bool{
    layout_valid(s,t)&&s.fields.len()==s.heap.objects.len()&&match s.layouts[t as int]{
        GcLayout::Struct(decls)=>values.len()==decls.len()&&forall |i:int|0<=i<values.len()==>field_input_ok(s.heap,#[trigger] decls[i],values[i]),
        GcLayout::Array(decl)=>forall |i:int|0<=i<values.len()==>field_input_ok(s.heap,decl,#[trigger] values[i]),
    }
}
pub open spec fn allocation_fields(s:GcHeapState,t:nat,values:Seq<GcValue>)->Seq<GcValue>{
    match s.layouts[t as int]{
        GcLayout::Struct(decls)=>Seq::new(values.len(),|i:int|encode_field(decls[i],values[i])),
        GcLayout::Array(decl)=>Seq::new(values.len(),|i:int|encode_field(decl,values[i])),
    }
}
#[verifier::opaque]
pub open spec fn allocate_object(s:GcHeapState,t:nat,values:Seq<GcValue>)->HeapOutcome{
    if !allocation_input_ok(s,t,values){HeapOutcome::Invalid}else{
        let id=s.heap.objects.len();
        HeapOutcome::Allocated(GcRef::Object(id),
          GcHeapState{heap:GcHeap{objects:s.heap.objects.push(GcObject{type_index:t}),..s.heap},
              fields:s.fields.push(allocation_fields(s,t,values)),..s})
    }
}
pub proof fn lemma_allocate_identity(s:GcHeapState,t:nat,values:Seq<GcValue>)
    requires allocation_input_ok(s,t,values),
    ensures ({
        let id=s.heap.objects.len();
        let out=GcHeapState{heap:GcHeap{objects:s.heap.objects.push(GcObject{type_index:t}),..s.heap},
                fields:s.fields.push(allocation_fields(s,t,values)),..s};
        allocate_object(s,t,values)==HeapOutcome::Allocated(GcRef::Object(id),out)
        &&gc_ref_valid(out.heap,GcRef::Object(id))&&out.heap.objects.len()==id+1
        &&out.fields.len()==id+1&&out.store==s.store&&out.layouts==s.layouts
        &&(forall |k:int|0<=k<id==>#[trigger] out.heap.objects[k]==s.heap.objects[k]&&#[trigger] out.fields[k]==s.fields[k])
    }),
{
    reveal(allocate_object);
    let out=GcHeapState{heap:GcHeap{objects:s.heap.objects.push(GcObject{type_index:t}),..s.heap},
                fields:s.fields.push(allocation_fields(s,t,values)),..s};
    assert(out.heap.objects[s.heap.objects.len() as int]==GcObject{type_index:t});
}
}
