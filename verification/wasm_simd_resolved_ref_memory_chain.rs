//! Independent finite composition of resolved typed-ref and mixed SIMD memory
//! source instructions, preserving completed writes up to first trap/invalid.
//! No actual Wasm compiler/native validation/Instance/resource semantics.
#[path="wasm_simd_mixed_typed_ref_steps.rs"]
pub mod wasm_simd_mixed_typed_ref_steps;
use vstd::prelude::*;
use wasm_simd_mixed_typed_ref_steps::*;
use wasm_simd_mixed_typed_ref_steps::wasm_gc_refs::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::*;
use wasm_simd_mixed_typed_ref_steps::wasm_simd_mixed_memory_steps::wasm_simd_memory::wasm_simd_bytes::wasm_semantics::*;
verus! {
pub ghost enum ResolvedSourceInstruction{Memory{arg:MemArg,mode:SimdMemMode},Reference(MixedRefInstruction)}
pub ghost enum ResolvedSourceStep{Next(ResolvedMixedRefState),MemoryTrap(TrapKind,Store,GcHeap),ReferenceTrap(GcTrap,Store,GcHeap),Invalid}
pub ghost enum ResolvedSourceChain{Done(ResolvedMixedRefState),MemoryTrap{at:nat,before:ResolvedMixedRefState,memory_kind:TrapKind,store:Store,heap:GcHeap},ReferenceTrap{at:nat,before:ResolvedMixedRefState,ref_kind:GcTrap,store:Store,heap:GcHeap},Invalid{at:nat,before:ResolvedMixedRefState}}
pub open spec fn resolved_source_arity(op:ResolvedSourceInstruction)->nat{match op{ResolvedSourceInstruction::Memory{mode,..}=>mixed_mem_count(mode),ResolvedSourceInstruction::Reference(_)=>1}}
pub open spec fn resolved_source_delta(op:ResolvedSourceInstruction)->int{match op{ResolvedSourceInstruction::Memory{mode,..}=>(if simd_mem_stores(mode){0int}else{1int})-mixed_mem_count(mode) as int,ResolvedSourceInstruction::Reference(_)=>0int}}
pub open spec fn resolved_source_step(s:ResolvedMixedRefState,op:ResolvedSourceInstruction)->ResolvedSourceStep{
    match op{
        ResolvedSourceInstruction::Memory{arg,mode}=>match resolved_mixed_memory_step(s,arg,mode){ResolvedMixedMemStep::Next(m)=>ResolvedSourceStep::Next(m),ResolvedMixedMemStep::Trap(kind,store,heap)=>ResolvedSourceStep::MemoryTrap(kind,store,heap),ResolvedMixedMemStep::Invalid=>ResolvedSourceStep::Invalid},
        ResolvedSourceInstruction::Reference(op)=>match resolved_ref_step(s,op){MixedRefStep::Next(m)=>ResolvedSourceStep::Next(m),MixedRefStep::Trap(kind,store,heap)=>ResolvedSourceStep::ReferenceTrap(kind,store,heap),MixedRefStep::Invalid=>ResolvedSourceStep::Invalid},
    }
}
pub proof fn lemma_source_memory_next(s:ResolvedMixedRefState,arg:MemArg,mode:SimdMemMode,t:ResolvedMixedRefState)
    requires resolved_mixed_ref_wf(s),resolved_mixed_memory_step(s,arg,mode)==ResolvedMixedMemStep::Next(t),
    ensures resolved_mixed_ref_wf(t),t.heap==s.heap,t.frame.locals==s.frame.locals,t.frame.pc==s.frame.pc+1,
        t.frame.stack.len() as int==s.frame.stack.len() as int+(if simd_mem_stores(mode){0int}else{1int})-mixed_mem_count(mode) as int,
        forall |k:int|0<=k<s.frame.stack.len()-mixed_mem_count(mode)==>#[trigger] t.frame.stack[k]==s.frame.stack[k],
{
    let p=project_mixed_mem(s.frame,mode).unwrap();assert(project_mixed_mem(s.frame,mode).is_some());
    match simd_memory_step(p,arg,mode){SimdMemTransition::Next(next)=>{
        lemma_resolved_refs_memory_preserved(s,arg,mode,p,next);lemma_mixed_mem_next(s.frame,arg,mode,p,next);
    },_=>{assert(false);}}
}
pub proof fn lemma_source_ref_next(s:ResolvedMixedRefState,op:MixedRefInstruction,t:ResolvedMixedRefState)
    requires resolved_mixed_ref_wf(s),resolved_ref_step(s,op)==MixedRefStep::Next(t),
    ensures resolved_mixed_ref_wf(t),t.heap==s.heap,t.frame.store==s.frame.store,t.frame.locals==s.frame.locals,t.frame.pc==s.frame.pc+1,t.frame.stack.len()==s.frame.stack.len(),
        forall |k:int|0<=k<s.frame.stack.len()-1==>#[trigger] t.frame.stack[k]==s.frame.stack[k],
{
    assert(s.frame.stack.len()>0);
    match s.frame.stack.last(){MixedMemValue::Opaque(slot)=>{
        assert(gc_matches(s.heap,slot.reference,slot.ty));
        match op{MixedRefInstruction::Test(target)=>{
            assert(gc_ref_type_valid(s.heap,target));lemma_resolved_ref_test(s,slot,target);
            let v=if gc_matches(s.heap,slot.reference,target){1u32}else{0u32};lemma_resolved_ref_next_wf(s,MixedMemValue::Int(Value::I32(v)));
        },MixedRefInstruction::Cast(target)=>{
            assert(gc_matches(s.heap,slot.reference,target));lemma_resolved_ref_cast(s,slot,target);
            lemma_resolved_ref_next_wf(s,MixedMemValue::Opaque(ResolvedRefSlot{reference:slot.reference,ty:target}));
        }}
    },_=>{assert(false);}}
}
pub proof fn lemma_source_next(s:ResolvedMixedRefState,op:ResolvedSourceInstruction,t:ResolvedMixedRefState)
    requires resolved_mixed_ref_wf(s),resolved_source_step(s,op)==ResolvedSourceStep::Next(t),
    ensures resolved_mixed_ref_wf(t),t.heap==s.heap,t.frame.locals==s.frame.locals,t.frame.pc==s.frame.pc+1,
        t.frame.stack.len() as int==s.frame.stack.len() as int+resolved_source_delta(op),
        forall |k:int|0<=k<s.frame.stack.len()-resolved_source_arity(op)==>#[trigger] t.frame.stack[k]==s.frame.stack[k],
        matches!(op,ResolvedSourceInstruction::Reference(_))==>t.frame.store==s.frame.store,
{
    match op{ResolvedSourceInstruction::Memory{arg,mode}=>{lemma_source_memory_next(s,arg,mode,t);},ResolvedSourceInstruction::Reference(r)=>{lemma_source_ref_next(s,r,t);}}
}
pub proof fn lemma_source_memory_trap(s:ResolvedMixedRefState,op:ResolvedSourceInstruction,kind:TrapKind,store:Store,heap:GcHeap)
    requires resolved_source_step(s,op)==ResolvedSourceStep::MemoryTrap(kind,store,heap),
    ensures kind==TrapKind::MemoryOutOfBounds,store==s.frame.store,heap==s.heap,
{
    match op{ResolvedSourceInstruction::Memory{arg,mode}=>{
        let p=project_mixed_mem(s.frame,mode).unwrap();assert(project_mixed_mem(s.frame,mode).is_some());
        reveal(simd_memory_step);let input=decode_simd_mem(p,arg,mode).unwrap();assert(decode_simd_mem(p,arg,mode).is_some());
        assert(input.base+arg.offset+simd_mem_width(mode)>p.store.memories[arg.memory as int].len());lemma_resolved_refs_memory_oob(s,arg,mode,p,input);
    },_=>{assert(false);}}
}
pub proof fn lemma_source_ref_trap(s:ResolvedMixedRefState,op:ResolvedSourceInstruction,kind:GcTrap,store:Store,heap:GcHeap)
    requires resolved_source_step(s,op)==ResolvedSourceStep::ReferenceTrap(kind,store,heap),
    ensures kind==GcTrap::CastFailure,store==s.frame.store,heap==s.heap,
{}
pub open spec fn resolved_source_chain(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat)->ResolvedSourceChain
    decreases ops.len(),
{
    if ops.len()==0{ResolvedSourceChain::Done(s)}else{match resolved_source_step(s,ops[0]){
        ResolvedSourceStep::Next(t)=>resolved_source_chain(t,ops.subrange(1,ops.len() as int),index+1),
        ResolvedSourceStep::MemoryTrap(kind,store,heap)=>ResolvedSourceChain::MemoryTrap{at:index,before:s,memory_kind:kind,store,heap},
        ResolvedSourceStep::ReferenceTrap(kind,store,heap)=>ResolvedSourceChain::ReferenceTrap{at:index,before:s,ref_kind:kind,store,heap},
        ResolvedSourceStep::Invalid=>ResolvedSourceChain::Invalid{at:index,before:s},
    }}
}
pub open spec fn resolved_chain_delta(ops:Seq<ResolvedSourceInstruction>)->int
    decreases ops.len(),
{if ops.len()==0{0}else{resolved_source_delta(ops[0])+resolved_chain_delta(ops.subrange(1,ops.len() as int))}}
pub open spec fn resolved_chain_only_refs(ops:Seq<ResolvedSourceInstruction>)->bool{
    forall |k:int|0<=k<ops.len()==>match #[trigger] ops[k]{ResolvedSourceInstruction::Reference(_)=>true,_=>false}
}
pub proof fn lemma_resolved_chain_success(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,t:ResolvedMixedRefState)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==ResolvedSourceChain::Done(t),
    ensures resolved_mixed_ref_wf(t),t.heap==s.heap,t.frame.locals==s.frame.locals,t.frame.pc==s.frame.pc+ops.len(),t.frame.stack.len() as int==s.frame.stack.len() as int+resolved_chain_delta(ops),resolved_chain_only_refs(ops)==>t.frame.store==s.frame.store,
    decreases ops.len(),
{
    if ops.len()==0{assert(t==s);}else{
        let op=ops[0];let tail=ops.subrange(1,ops.len() as int);
        match resolved_source_step(s,op){ResolvedSourceStep::Next(mid)=>{
            lemma_source_next(s,op,mid);lemma_resolved_chain_success(mid,tail,index+1,t);
            if resolved_chain_only_refs(ops){assert(matches!(op,ResolvedSourceInstruction::Reference(_)));assert forall |k:int|0<=k<tail.len() implies match #[trigger] tail[k]{ResolvedSourceInstruction::Reference(_)=>true,_=>false} by{assert(tail[k]==ops[k+1]);}}
        },_=>{assert(false);}}
    }
}
pub open spec fn resolved_chain_prefix_safe(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,prefix:nat)->bool
    decreases ops.len(),
{
    prefix<=s.frame.stack.len()&&(ops.len()==0||match resolved_source_step(s,ops[0]){
        ResolvedSourceStep::Next(t)=>prefix+resolved_source_arity(ops[0])<=s.frame.stack.len()&&resolved_chain_prefix_safe(t,ops.subrange(1,ops.len() as int),prefix),_=>false,
    })
}
pub proof fn lemma_resolved_chain_prefix(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,t:ResolvedMixedRefState,prefix:nat)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==ResolvedSourceChain::Done(t),resolved_chain_prefix_safe(s,ops,prefix),
    ensures prefix<=t.frame.stack.len(),forall |k:int|0<=k<prefix==>#[trigger] t.frame.stack[k]==s.frame.stack[k],
    decreases ops.len(),
{
    if ops.len()==0{assert(t==s);}else{let op=ops[0];let tail=ops.subrange(1,ops.len() as int);
        match resolved_source_step(s,op){ResolvedSourceStep::Next(mid)=>{
            lemma_source_next(s,op,mid);lemma_resolved_chain_prefix(mid,tail,index+1,t,prefix);
            assert forall |k:int|0<=k<prefix implies #[trigger] t.frame.stack[k]==s.frame.stack[k] by{assert(t.frame.stack[k]==mid.frame.stack[k]);assert(mid.frame.stack[k]==s.frame.stack[k]);}
        },_=>{assert(false);}}
    }
}
pub open spec fn resolved_chain_failure(r:ResolvedSourceChain)->Option<(nat,ResolvedMixedRefState)>{
    match r{ResolvedSourceChain::MemoryTrap{at,before,..}|ResolvedSourceChain::ReferenceTrap{at,before,..}|ResolvedSourceChain::Invalid{at,before}=>Some((at,before)),_=>None}
}
pub proof fn lemma_resolved_chain_failure_prefix(s:ResolvedMixedRefState,ops:Seq<ResolvedSourceInstruction>,index:nat,r:ResolvedSourceChain)
    requires resolved_mixed_ref_wf(s),resolved_source_chain(s,ops,index)==r,resolved_chain_failure(r).is_some(),
    ensures ({let pair=resolved_chain_failure(r).unwrap();let at=pair.0;let before=pair.1;index<=at<index+ops.len()&&resolved_mixed_ref_wf(before)&&before.heap==s.heap&&before.frame.locals==s.frame.locals&&before.frame.pc==s.frame.pc+at-index&&resolved_source_chain(s,ops.subrange(0,(at-index) as int),index)==ResolvedSourceChain::Done(before)&&
        match r{ResolvedSourceChain::MemoryTrap{store,heap,..}|ResolvedSourceChain::ReferenceTrap{store,heap,..}=>store==before.frame.store&&heap==before.heap,_=>true}}),
    decreases ops.len(),
{
    assert(ops.len()>0);let op=ops[0];let tail=ops.subrange(1,ops.len() as int);let pair=resolved_chain_failure(r).unwrap();let at=pair.0;let before=pair.1;
    match resolved_source_step(s,op){
        ResolvedSourceStep::Next(mid)=>{
            lemma_source_next(s,op,mid);lemma_resolved_chain_failure_prefix(mid,tail,index+1,r);
            let k=(at-index) as int;let pre=ops.subrange(0,k);let tailpre=tail.subrange(0,k-1);
            assert(0<k<ops.len());assert(pre[0]==op);assert(pre.subrange(1,pre.len() as int) =~= tailpre);
            assert(resolved_source_chain(s,pre,index)==resolved_source_chain(mid,tailpre,index+1));
        },
        ResolvedSourceStep::MemoryTrap(kind,store,heap)=>{lemma_source_memory_trap(s,op,kind,store,heap);assert(at==index&&before==s);assert(ops.subrange(0,0) =~= Seq::<ResolvedSourceInstruction>::empty());},
        ResolvedSourceStep::ReferenceTrap(kind,store,heap)=>{lemma_source_ref_trap(s,op,kind,store,heap);assert(at==index&&before==s);assert(ops.subrange(0,0) =~= Seq::<ResolvedSourceInstruction>::empty());},
        ResolvedSourceStep::Invalid=>{assert(at==index&&before==s);assert(ops.subrange(0,0) =~= Seq::<ResolvedSourceInstruction>::empty());},
    }
}
// Concrete admitted source trace: a full v128 write succeeds, then a
// resolved nullable null reference cast to nonnullable fails. The first write
// must already be visible in the trap's before-state Store.
pub open spec fn chain_witness_heap()->GcHeap{GcHeap{types:Seq::empty(),objects:Seq::empty()}}
pub open spec fn chain_witness_slot()->ResolvedRefSlot{ResolvedRefSlot{reference:GcRef::Null,ty:GcRefType{nullable:true,shared:false,kind:GcHeapKind::Any}}}
pub open spec fn chain_witness_target()->GcRefType{GcRefType{nullable:false,shared:false,kind:GcHeapKind::Any}}
pub open spec fn chain_witness_bytes()->Seq<u8>{Seq::new(16,|k:int|90u8)}
pub open spec fn chain_witness_arg()->MemArg{MemArg{memory:0,offset:0,address_type:ValueType::I32}}
pub open spec fn chain_witness_start()->ResolvedMixedRefState{
    let slot=chain_witness_slot();ResolvedMixedRefState{frame:MixedMemFrame{pc:10,locals:seq![MixedMemValue::Opaque(slot)],stack:seq![MixedMemValue::Opaque(slot),MixedMemValue::Int(Value::I32(0)),MixedMemValue::Vector(chain_witness_bytes())],store:Store{memories:seq![Seq::new(16,|k:int|0u8)],globals:seq![Global{value:Value::I32(7),mutable:true}]}},heap:chain_witness_heap()}
}
pub open spec fn chain_witness_before()->ResolvedMixedRefState{
    let s=chain_witness_start();ResolvedMixedRefState{frame:MixedMemFrame{pc:s.frame.pc+1,stack:seq![MixedMemValue::Opaque(chain_witness_slot())],store:Store{memories:seq![chain_witness_bytes()],..s.frame.store},..s.frame},heap:s.heap}
}
pub open spec fn chain_witness_ops()->Seq<ResolvedSourceInstruction>{
    seq![ResolvedSourceInstruction::Memory{arg:chain_witness_arg(),mode:SimdMemMode::Store128},ResolvedSourceInstruction::Reference(MixedRefInstruction::Cast(chain_witness_target()))]
}
pub proof fn lemma_chain_earlier_write_witness()
    ensures resolved_mixed_ref_wf(chain_witness_start()),resolved_mixed_ref_wf(chain_witness_before()),chain_witness_before().frame.store!=chain_witness_start().frame.store,
        resolved_source_chain(chain_witness_start(),chain_witness_ops(),0)==(ResolvedSourceChain::ReferenceTrap{at:1,before:chain_witness_before(),ref_kind:GcTrap::CastFailure,store:chain_witness_before().frame.store,heap:chain_witness_start().heap}),
        resolved_source_chain(chain_witness_start(),chain_witness_ops().subrange(0,1),0)==ResolvedSourceChain::Done(chain_witness_before()),
{
    let s=chain_witness_start();let mid=chain_witness_before();let v=chain_witness_bytes();let slot=chain_witness_slot();let target=chain_witness_target();let arg=chain_witness_arg();let mode=SimdMemMode::Store128;
    assert(gc_matches(s.heap,slot.reference,slot.ty)&&gc_ref_type_valid(s.heap,target)&&!gc_matches(s.heap,slot.reference,target));
    assert forall |k:int|0<=k<s.frame.stack.len() implies resolved_slot_matches(s.heap,#[trigger] s.frame.stack[k]) by{if k==0{}else if k==1{}else{assert(k==2);}}
    assert forall |k:int|0<=k<s.frame.locals.len() implies resolved_slot_matches(s.heap,#[trigger] s.frame.locals[k]) by{assert(k==0);}
    let p=SimdFrame{pc:s.frame.pc,locals:Seq::empty(),stack:seq![SimdOperand::Int(Value::I32(0)),SimdOperand::Vector(v)],store:s.frame.store};let input=SimdMemInputs{base:0,vector:Some(v),prefix:Seq::empty()};
    assert(project_mixed_mem(s.frame,mode)==Some(p));
    assert(p.stack.len()==2&&p.stack[0]==SimdOperand::Int(Value::I32(0))&&p.stack.last()==SimdOperand::Vector(v));
    assert(arg.memory==0&&p.store.memories.len()==1&&p.store.memories[0].len()==16&&valid_memory_arg(p.store.memories[0],arg));
    assert(address_value(Value::I32(0),arg.address_type)==Some(0nat)&&simd_mem_mode_valid(mode)&&simd_mem_dual(mode)&&vector_valid(v));
    assert(p.stack.subrange(0,0) =~= Seq::<SimdOperand>::empty());assert(decode_simd_mem(p,arg,mode)==Some(input));
    lemma_mixed_mem_store_exact(s.frame,arg,mode,p,input);
    let written=store_vector128(s.frame.store.memories[0],0,v).unwrap();assert(written =~= v);
    assert(s.frame.store.memories.update(0,written) =~= seq![v]);assert(mixed_mem_prefix(s.frame,mode) =~= seq![MixedMemValue::Opaque(slot)]);
    assert(mixed_mem_step(s.frame,arg,mode)==MixedMemStep::Next(mid.frame));
    assert(resolved_source_step(s,chain_witness_ops()[0])==ResolvedSourceStep::Next(mid));lemma_source_next(s,chain_witness_ops()[0],mid);
    lemma_resolved_ref_cast_failure(mid,slot,target);assert(resolved_source_step(mid,chain_witness_ops()[1])==ResolvedSourceStep::ReferenceTrap(GcTrap::CastFailure,mid.frame.store,mid.heap));
    assert(mid.frame.store.memories[0][0]==90u8&&s.frame.store.memories[0][0]==0u8);
    assert(chain_witness_ops().subrange(0,1) =~= seq![chain_witness_ops()[0]]);
    assert(chain_witness_ops().subrange(1,2) =~= seq![chain_witness_ops()[1]]);
    reveal_with_fuel(resolved_source_chain,3);
}
}
