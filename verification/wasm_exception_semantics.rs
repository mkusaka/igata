//! Independent resolved-tag exception dispatch, catch order, reference and
//! payload projection. Validator/CFG handler-table extraction is separate.
#[path="wasm_semantics.rs"]
pub mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;
verus! {
pub ghost enum ExnRef{Null,Address(nat)}
pub ghost enum ExnOperand{Scalar(Value),Ref(ExnRef)}
pub ghost enum ExnTrap{NullExceptionReference}
pub ghost struct ExnObject{pub tag:nat,pub payload:Seq<Value>}
pub ghost enum CatchKind{Tag(nat),TagRef(nat),All,AllRef}
pub ghost struct CatchTarget{
    pub kind:CatchKind,pub activation:nat,pub target_pc:nat,pub stack_base:nat,
    // Already resolved validated branch target also specifies how many inner
    // dynamically enclosing handler alternatives are exited.
    pub remaining_from:nat,
}
pub ghost struct ExnFrame{pub pc:nat,pub locals:Seq<ExnOperand>,pub stack:Seq<ExnOperand>}
pub ghost struct ExnState{
    pub frames:Seq<ExnFrame>,
    // Innermost first, in source clause order; frames outermost first.
    pub handlers:Seq<CatchTarget>,pub tags:Seq<Seq<ValueType>>,pub objects:Seq<ExnObject>,
    pub store:Store,
}
pub ghost enum ExnTransition{Next(ExnState),Trap(ExnTrap,Seq<ExnObject>,Store),Uncaught(ExnRef,Seq<ExnObject>,Store),Invalid}

pub open spec fn object_valid(s:ExnState,obj:ExnObject)->bool{
    obj.tag<s.tags.len()&&typed_values(obj.payload,s.tags[obj.tag as int])
}
pub open spec fn catch_matches(kind:CatchKind,obj:ExnObject)->bool{
    match kind{CatchKind::Tag(tag)|CatchKind::TagRef(tag)=>tag==obj.tag,_=>true}
}
pub open spec fn first_catch(handlers:Seq<CatchTarget>,obj:ExnObject)->Option<nat> decreases handlers.len(){
    if handlers.len()==0{None}
    else if catch_matches(handlers[0].kind,obj){Some(0)}
    else{match first_catch(handlers.subrange(1,handlers.len() as int),obj){Some(i)=>Some(i+1),None=>None}}
}
pub proof fn lemma_first_catch(handlers:Seq<CatchTarget>,obj:ExnObject)
    ensures match first_catch(handlers,obj){
        Some(i)=>i<handlers.len()&&catch_matches(handlers[i as int].kind,obj)
             &&(forall |j:int|0<=j<i ==> !catch_matches(#[trigger] handlers[j].kind,obj)),
        None=>forall |j:int|0<=j<handlers.len()==>!catch_matches(#[trigger] handlers[j].kind,obj),
    },
    decreases handlers.len(),
{
    if handlers.len()>0&&!catch_matches(handlers[0].kind,obj){
        let tail=handlers.subrange(1,handlers.len() as int);
        lemma_first_catch(tail,obj);
        match first_catch(tail,obj){
            Some(i)=>{
                assert(handlers[(i+1) as int]==tail[i as int]);
                assert forall |j:int| 0<=j<i+1 implies !catch_matches(#[trigger] handlers[j].kind,obj) by{
                    if j>0{assert(handlers[j]==tail[j-1]);}
                }
            },
            None=>{
                assert forall |j:int| 0<=j<handlers.len() implies !catch_matches(#[trigger] handlers[j].kind,obj) by{
                    if j>0{assert(handlers[j]==tail[j-1]);}
                }
            },
        }
    }
}
pub open spec fn caught_operands(kind:CatchKind,obj:ExnObject,id:nat)->Seq<ExnOperand>{
    let payload=Seq::new(obj.payload.len(),|i:int|ExnOperand::Scalar(obj.payload[i]));
    match kind{
        CatchKind::Tag(_)=>payload,
        CatchKind::TagRef(_)=>payload.push(ExnOperand::Ref(ExnRef::Address(id))),
        CatchKind::All=>Seq::empty(),
        CatchKind::AllRef=>seq![ExnOperand::Ref(ExnRef::Address(id))],
    }
}
pub open spec fn target_valid(s:ExnState,i:nat,h:CatchTarget)->bool{
    h.activation<s.frames.len()&&h.stack_base<=s.frames[h.activation as int].stack.len()
    && i+1<=h.remaining_from<=s.handlers.len()
}
pub open spec fn caught_state(s:ExnState,i:nat,obj:ExnObject,id:nat)->ExnState{
    let h=s.handlers[i as int];let f=s.frames[h.activation as int];
    let resumed=ExnFrame{pc:h.target_pc,stack:f.stack.subrange(0,h.stack_base as int)+caught_operands(h.kind,obj,id),..f};
    ExnState{frames:s.frames.subrange(0,(h.activation+1) as int).update(h.activation as int,resumed),
        handlers:s.handlers.subrange(h.remaining_from as int,s.handlers.len() as int),..s}
}
#[verifier::opaque]
pub open spec fn dispatch_exception(s:ExnState,id:nat)->ExnTransition{
    if id>=s.objects.len(){ExnTransition::Invalid}else{
        let obj=s.objects[id as int];
        if !object_valid(s,obj){ExnTransition::Invalid}else{
            match first_catch(s.handlers,obj){
                None=>ExnTransition::Uncaught(ExnRef::Address(id),s.objects,s.store),
                Some(i)=>{let h=s.handlers[i as int];
                    if !target_valid(s,i,h){ExnTransition::Invalid}else{ExnTransition::Next(caught_state(s,i,obj,id))}
                },
            }
        }
    }
}
pub proof fn lemma_dispatch_first_catch(s:ExnState,id:nat,i:nat)
    requires id<s.objects.len(),object_valid(s,s.objects[id as int]),first_catch(s.handlers,s.objects[id as int])==Some(i),
        target_valid(s,i,s.handlers[i as int]),
    ensures dispatch_exception(s,id)==ExnTransition::Next(caught_state(s,i,s.objects[id as int],id)),
        caught_state(s,i,s.objects[id as int],id).store==s.store,
        caught_state(s,i,s.objects[id as int],id).objects==s.objects,
        caught_state(s,i,s.objects[id as int],id).frames.len()==s.handlers[i as int].activation+1,
        caught_state(s,i,s.objects[id as int],id).frames.last().pc==s.handlers[i as int].target_pc,
        forall |j:int|0<=j<s.handlers[i as int].activation ==> #[trigger] caught_state(s,i,s.objects[id as int],id).frames[j]==s.frames[j],
{
    let obj=s.objects[id as int];let h=s.handlers[i as int];
    lemma_first_catch(s.handlers,obj);
    reveal(dispatch_exception);
    let out=caught_state(s,i,obj,id);
    assert(out.frames.last()==out.frames[h.activation as int]);
}
pub proof fn lemma_uncaught_is_not_trap(s:ExnState,id:nat)
    requires id<s.objects.len(),object_valid(s,s.objects[id as int]),first_catch(s.handlers,s.objects[id as int])==None,
    ensures dispatch_exception(s,id)==ExnTransition::Uncaught(ExnRef::Address(id),s.objects,s.store),
{
    reveal(dispatch_exception);
}
pub proof fn lemma_resolved_tag_identity(a:nat,b:nat,payload:Seq<Value>)
    requires a!=b,
    ensures !catch_matches(CatchKind::Tag(a),ExnObject{tag:b,payload}),
        !catch_matches(CatchKind::TagRef(a),ExnObject{tag:b,payload}),
        catch_matches(CatchKind::All,ExnObject{tag:b,payload}),
{
}

pub open spec fn scalar_value(v:ExnOperand)->Value{match v{ExnOperand::Scalar(value)=>value,_=>Value::I32(0)}}
pub open spec fn scalar_run(s:Seq<ExnOperand>,start:nat,count:nat)->Option<Seq<Value>>{
    if start+count>s.len() || !(forall |i:nat| i<count==>match #[trigger] s[(start+i) as int]{ExnOperand::Scalar(_)=>true,_=>false}){
        None
    }else{Some(Seq::new(count,|i:int|scalar_value(s[start as int+i])))}
}
pub open spec fn replace_top_stack(s:ExnState,new_stack:Seq<ExnOperand>)->ExnState{
    let index=(s.frames.len()-1) as int;let f=s.frames[index];
    ExnState{frames:s.frames.update(index,ExnFrame{stack:new_stack,..f}),..s}
}
pub open spec fn allocated_throw(s:ExnState,tag:nat,values:Seq<Value>,prefix:Seq<ExnOperand>)->ExnState{
    let after=replace_top_stack(s,prefix);
    ExnState{objects:s.objects.push(ExnObject{tag,payload:values}),..after}
}
#[verifier::opaque]
pub open spec fn throw_new(s:ExnState,tag:nat)->ExnTransition{
    if s.frames.len()==0||tag>=s.tags.len(){ExnTransition::Invalid}else{
        let stack=s.frames.last().stack;let count=s.tags[tag as int].len();
        if stack.len()<count{ExnTransition::Invalid}else{
            let start=(stack.len()-count) as nat;
            match scalar_run(stack,start,count){
                Some(values)=>if !typed_values(values,s.tags[tag as int]){ExnTransition::Invalid}else{
                    dispatch_exception(allocated_throw(s,tag,values,stack.subrange(0,start as int)),s.objects.len())
                },None=>ExnTransition::Invalid,
            }
        }
    }
}
#[verifier::opaque]
pub open spec fn throw_ref(s:ExnState)->ExnTransition{
    if s.frames.len()==0||s.frames.last().stack.len()==0{ExnTransition::Invalid}else{
        let stack=s.frames.last().stack;
        match stack.last(){
            ExnOperand::Ref(ExnRef::Null)=>ExnTransition::Trap(ExnTrap::NullExceptionReference,s.objects,s.store),
            ExnOperand::Ref(ExnRef::Address(id))=>dispatch_exception(replace_top_stack(s,stack.subrange(0,(stack.len()-1) as int)),id),
            _=>ExnTransition::Invalid,
        }
    }
}
pub proof fn lemma_throw_new_allocates_exact_payload(s:ExnState,tag:nat,values:Seq<Value>)
    requires s.frames.len()>0,tag<s.tags.len(),s.frames.last().stack.len()>=s.tags[tag as int].len(),
        scalar_run(s.frames.last().stack,(s.frames.last().stack.len()-s.tags[tag as int].len()) as nat,s.tags[tag as int].len())==Some(values),
        typed_values(values,s.tags[tag as int]),
    ensures ({
        let stk=s.frames.last().stack;let start=(stk.len()-s.tags[tag as int].len()) as int;
        let allocated=allocated_throw(s,tag,values,stk.subrange(0,start));
        allocated.objects.len()==s.objects.len()+1&&allocated.objects.last()==ExnObject{tag,payload:values}
        &&allocated.store==s.store
        &&throw_new(s,tag)==dispatch_exception(allocated,s.objects.len())
    }),
{
    reveal(throw_new);
}
pub proof fn lemma_throw_ref_reuses_object(s:ExnState,id:nat)
    requires s.frames.len()>0,s.frames.last().stack.len()>0,s.frames.last().stack.last()==ExnOperand::Ref(ExnRef::Address(id)),
    ensures ({
        let after=replace_top_stack(s,s.frames.last().stack.subrange(0,(s.frames.last().stack.len()-1) as int));
        after.objects==s.objects&&after.store==s.store&&throw_ref(s)==dispatch_exception(after,id)
    }),
{reveal(throw_ref);}
pub proof fn lemma_null_exception_ref_traps(s:ExnState)
    requires s.frames.len()>0,s.frames.last().stack.len()>0,s.frames.last().stack.last()==ExnOperand::Ref(ExnRef::Null),
    ensures throw_ref(s)==ExnTransition::Trap(ExnTrap::NullExceptionReference,s.objects,s.store),
{reveal(throw_ref);}
}
