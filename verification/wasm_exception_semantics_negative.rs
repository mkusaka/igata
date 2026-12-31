//! Deliberately incorrect resolved tag/handler/payload/exnref source contracts.
mod wasm_exception_semantics;
use vstd::prelude::*;
use wasm_exception_semantics::*;
use wasm_exception_semantics::wasm_semantics::*;
verus! {
pub open spec fn object()->ExnObject{ExnObject{tag:0,payload:seq![Value::I32(7)]}}
pub open spec fn target(kind:CatchKind,act:nat,keep:nat)->CatchTarget{
    CatchTarget{kind,activation:act,target_pc:55,stack_base:1,remaining_from:keep}
}
pub open spec fn frame(pc:nat,stack:Seq<ExnOperand>)->ExnFrame{ExnFrame{pc,stack,locals:Seq::empty()}}
pub open spec fn caught_sample()->ExnState{
    ExnState{frames:seq![frame(1,seq![ExnOperand::Scalar(Value::I32(11))]),
        frame(2,seq![ExnOperand::Scalar(Value::I32(22)),ExnOperand::Scalar(Value::I32(33))]),
        frame(3,seq![ExnOperand::Scalar(Value::I32(44))])],
        handlers:seq![target(CatchKind::TagRef(0),1,1),target(CatchKind::All,0,2)],
        tags:seq![seq![ValueType::I32],seq![ValueType::I32]],objects:seq![object()],
        store:Store{memories:seq![seq![1u8]],globals:seq![Global{value:Value::I32(9),mutable:true}]}}
}
pub open spec fn throwing(stack:Seq<ExnOperand>)->ExnState{
    ExnState{frames:seq![frame(0,stack)],handlers:Seq::empty(),tags:seq![seq![ValueType::I32]],
        objects:seq![object()],store:Store{memories:seq![seq![9u8]],globals:Seq::empty()}}
}
proof fn incorrect_same_signature_matches_other_tag()
    ensures catch_matches(CatchKind::Tag(1),object()),
{lemma_resolved_tag_identity(1,0,object().payload);}
proof fn incorrect_later_specific_overrides_earlier_catch_all()
    ensures first_catch(seq![target(CatchKind::All,0,1),target(CatchKind::Tag(0),0,2)],object())==Some(1nat),
{}
proof fn incorrect_mismatching_inner_handler_catches()
    ensures first_catch(seq![target(CatchKind::Tag(1),1,1),target(CatchKind::Tag(0),0,2)],object())==Some(0nat),
{}
proof fn incorrect_catch_all_retains_typed_payload()
    ensures caught_operands(CatchKind::All,object(),0).len()==1,
{}
proof fn incorrect_catch_ref_loses_exception_identity()
    ensures caught_operands(CatchKind::TagRef(0),object(),0).last()==ExnOperand::Scalar(Value::I32(7)),
{}
proof fn incorrect_caught_exception_does_not_unwind_frame()
    ensures match dispatch_exception(caught_sample(),0){ExnTransition::Next(next)=>next.frames.len()==3,_=>false},
{
    let s=caught_sample();assert(object_valid(s,object()));
    lemma_dispatch_first_catch(s,0,0);
}
proof fn incorrect_destination_frame_retains_discarded_suffix()
    ensures match dispatch_exception(caught_sample(),0){ExnTransition::Next(next)=>next.frames.last().stack[1]==ExnOperand::Scalar(Value::I32(33)),_=>false},
{
    let s=caught_sample();assert(object_valid(s,object()));lemma_dispatch_first_catch(s,0,0);
}
proof fn incorrect_null_exception_ref_uncaught_not_trap()
    ensures throw_ref(throwing(seq![ExnOperand::Ref(ExnRef::Null)]))!=ExnTransition::Trap(ExnTrap::NullExceptionReference,throwing(seq![ExnOperand::Ref(ExnRef::Null)]).objects,throwing(seq![ExnOperand::Ref(ExnRef::Null)]).store),
{lemma_null_exception_ref_traps(throwing(seq![ExnOperand::Ref(ExnRef::Null)]));}
proof fn incorrect_throw_new_reuses_old_object_id()
    ensures ({
        let s=throwing(seq![ExnOperand::Scalar(Value::I32(8))]);
        match throw_new(s,0){ExnTransition::Uncaught(ExnRef::Address(id),_,_)=>id==0,_=>false}
    }),
{
    let s=throwing(seq![ExnOperand::Scalar(Value::I32(8))]);let payload=seq![Value::I32(8)];
    let stack=s.frames.last().stack;
    assert(stack.len()==1&&stack[0]==ExnOperand::Scalar(Value::I32(8)));
    assert forall |i:nat|i<1 implies match #[trigger] stack[i as int]{ExnOperand::Scalar(_)=>true,_=>false} by{
        assert(i==0);
    }
    let extracted=Seq::new(1,|i:int|scalar_value(stack[i]));
    assert(extracted =~= payload) by{assert(extracted[0]==Value::I32(8));}
    assert(scalar_run(stack,0,1)==Some(extracted));
    assert(scalar_run(stack,0,1)==Some(payload));
    lemma_throw_new_allocates_exact_payload(s,0,payload);
    let a=allocated_throw(s,0,payload,Seq::empty());
    assert(object_valid(a,a.objects[1]));lemma_uncaught_is_not_trap(a,1);
}
proof fn incorrect_throw_ref_allocates_fresh_object()
    ensures ({
        let s=throwing(seq![ExnOperand::Ref(ExnRef::Address(0))]);
        match throw_ref(s){ExnTransition::Uncaught(ExnRef::Address(id),objects,_)=>id==1||objects.len()==2,_=>false}
    }),
{
    let s=throwing(seq![ExnOperand::Ref(ExnRef::Address(0))]);
    lemma_throw_ref_reuses_object(s,0);
    let a=replace_top_stack(s,Seq::empty());
    assert(object_valid(a,a.objects[0]));lemma_uncaught_is_not_trap(a,0);
}
}
